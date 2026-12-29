//! Persists tracker state as JSON. Elapsed time is always derived from the
//! stored start moment, so nothing has to run in the background: reopening the
//! app just computes now - start. All times stored here come from the network
//! clock, never from the system clock.

mod log;

use std::collections::BTreeMap;
use std::fs::{self, OpenOptions};
use std::io::{self, ErrorKind, Write};
use std::path::{Path, PathBuf};
use std::{env, process};

use jiff::{SignedDuration, Timestamp};
use lastdose_core::{Ack, runs};
use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::secret::{self, Key};
pub use lastdose_core::{Event, EventKind, History};
pub use log::{Log, log_path};

/// A tracked bad habit.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Habit {
    Smoking,
    Alcohol,
    BadFood,
    Detox,
    Drugs,
    ShortVideos,
}

impl Habit {
    /// Supported habits in display order.
    pub const ALL: [Habit; 6] = [
        Habit::Smoking,
        Habit::Alcohol,
        Habit::BadFood,
        Habit::Detox,
        Habit::Drugs,
        Habit::ShortVideos,
    ];

    /// The name used in files. Changing one orphans saved counters.
    pub fn id(self) -> &'static str {
        match self {
            Habit::Smoking => "smoking",
            Habit::Alcohol => "alcohol",
            Habit::BadFood => "bad_food",
            Habit::Detox => "detox",
            Habit::Drugs => "drugs",
            Habit::ShortVideos => "short_videos",
        }
    }

    pub fn title(self) -> &'static str {
        match self {
            Habit::Smoking => "Smoking",
            Habit::Alcohol => "Alcohol",
            Habit::BadFood => "Bad Food",
            Habit::Detox => "Detox",
            Habit::Drugs => "Drugs",
            Habit::ShortVideos => "Short Videos",
        }
    }

    /// The phrase shown above the timer.
    pub fn free(self) -> &'static str {
        match self {
            Habit::Smoking => "Smoke-free for",
            Habit::Alcohol => "Alcohol-free for",
            Habit::BadFood => "Bad food-free for",
            Habit::Detox => "Detox for",
            Habit::Drugs => "Drug-free for",
            Habit::ShortVideos => "Free from short videos for",
        }
    }
}

/// The tracking state of one habit.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct HabitState {
    pub started_at: Timestamp,
    /// How many unlock popups the user has already seen.
    pub acknowledged: i64,
    pub final_shown: bool,
    /// Signs the habit and its start moment, so the start cannot be moved back
    /// by editing the file. Empty in builds without the release key.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub sig: String,
}

impl HabitState {
    pub fn started(at: Timestamp) -> Self {
        Self { started_at: at, ..Self::default() }
    }

    /// Time clean at `now`, never negative.
    pub fn elapsed(&self, now: Timestamp) -> SignedDuration {
        now.duration_since(self.started_at).max(SignedDuration::ZERO)
    }

    fn sig_data(&self, id: &str) -> String {
        format!("{id}|{}", self.started_at.as_nanosecond())
    }
}

/// Everything written to disk.
#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub struct State {
    pub timezone: String,
    /// By habit id. Ids from newer versions are kept untouched.
    #[serde(deserialize_with = "habits")]
    pub habits: BTreeMap<String, HabitState>,
    /// The last moment the app was known to be running.
    #[serde(serialize_with = "write_time", deserialize_with = "read_time")]
    pub last_seen: Option<Timestamp>,
}

fn habits<'de, D: Deserializer<'de>>(d: D) -> Result<BTreeMap<String, HabitState>, D::Error> {
    let map = Option::<BTreeMap<String, Option<HabitState>>>::deserialize(d)?.unwrap_or_default();
    Ok(map.into_iter().filter_map(|(k, v)| Some((k, v?))).collect())
}

/// "Never" is stored as year 1, as in files written by early versions.
const ZERO_TIME: &str = "0001-01-01T00:00:00Z";

fn write_time<S: Serializer>(t: &Option<Timestamp>, s: S) -> Result<S::Ok, S::Error> {
    match t {
        Some(t) => t.serialize(s),
        None => ZERO_TIME.serialize(s),
    }
}

fn read_time<'de, D: Deserializer<'de>>(d: D) -> Result<Option<Timestamp>, D::Error> {
    let t = Option::<Timestamp>::deserialize(d)?;
    Ok(t.filter(|t| *t != ZERO_TIME.parse().unwrap()))
}

impl State {
    pub fn habit(&self, h: Habit) -> Option<&HabitState> {
        self.habits.get(h.id())
    }

    pub fn habit_mut(&mut self, h: Habit) -> Option<&mut HabitState> {
        self.habits.get_mut(h.id())
    }
}

/// The state together with the file that backs it.
pub struct Store {
    path: PathBuf,
    state: State,
    /// Signs habits; `None` disables signing and verification.
    key: Option<Key>,
    tampered: Vec<Habit>,
    pub log: Log,
}

/// `$XDG_CONFIG_HOME/lastdose/state.json` (or the OS analogue).
pub fn default_path() -> Result<PathBuf, String> {
    let var = |name| env::var_os(name).filter(|v| !v.is_empty()).map(PathBuf::from);
    let dir = if cfg!(windows) {
        var("AppData")
    } else if cfg!(target_os = "macos") {
        var("HOME").map(|h| h.join("Library/Application Support"))
    } else {
        var("XDG_CONFIG_HOME").or_else(|| var("HOME").map(|h| h.join(".config")))
    };
    let dir = dir.ok_or("cannot find the configuration directory: HOME is not set")?;
    Ok(dir.join("lastdose").join("state.json"))
}

impl Store {
    /// Loads state from `path`; a missing file yields empty state. With a key,
    /// habits whose signature does not match are discarded, see [`Store::tampered`].
    pub fn open(path: &Path, key: Option<Key>) -> Result<Self, String> {
        let log = Log::open(&log_path(path)).map_err(|e| format!("event log: {e}"))?;
        let mut state = match fs::read(path) {
            Ok(b) => serde_json::from_slice(&b).map_err(|e| format!("parse {}: {e}", path.display()))?,
            Err(e) if e.kind() == ErrorKind::NotFound => State::default(),
            Err(e) => return Err(format!("{}: {e}", path.display())),
        };
        let mut tampered = vec![];
        if let Some(key) = &key {
            for h in Habit::ALL {
                let honest = |s: &HabitState| secret::verify(key, &s.sig_data(h.id()), &s.sig);
                if state.habit(h).is_some_and(|s| !honest(s)) {
                    state.habits.remove(h.id());
                    tampered.push(h);
                }
            }
        }
        Ok(Self { path: path.to_path_buf(), state, key, tampered, log })
    }

    /// Habits dropped on open because the file was edited by hand.
    pub fn tampered(&self) -> &[Habit] {
        &self.tampered
    }

    pub fn state(&self) -> &State {
        &self.state
    }

    /// Changes the state and saves it immediately.
    pub fn update(&mut self, f: impl FnOnce(&mut State)) -> io::Result<()> {
        f(&mut self.state);
        self.save()
    }

    /// Records `now` as the last moment the app was alive and saves.
    pub fn touch(&mut self, now: Timestamp) -> io::Result<()> {
        self.update(|s| s.last_seen = Some(now))
    }

    /// What this device tells the others.
    pub fn history(&self) -> History {
        let mut out = History::default();
        for h in Habit::ALL {
            let mut events = self.log.events(h);
            events.retain(|e| e.kind != EventKind::Badge);
            // The log is not signed, so only the state vouches for the start of
            // the running counter.
            let last_reset = events.iter().rev().find(|e| e.kind == EventKind::Reset).map(|e| e.time);
            events.retain(|e| e.kind != EventKind::Start || Some(e.time) < last_reset);
            out.events.extend(events.into_iter().cloned());
            if let Some(s) = self.state.habit(h) {
                out.events.push(Event::new(s.started_at, h.id(), EventKind::Start));
                let badges = s.acknowledged.clamp(0, 100) as u32;
                if badges > 0 {
                    out.acks.push(Ack { habit: h.id().into(), start: s.started_at, badges });
                }
            }
        }
        out
    }

    /// Takes over what other devices did and saves it.
    pub fn apply(&mut self, remote: &History) -> io::Result<()> {
        let mut all = self.history();
        all.merge(remote.clone());
        let mut changed = false;
        for h in Habit::ALL {
            let events = all.events.iter().filter(|e| e.habit == h.id());
            let Some(start) = runs(events).last().filter(|r| r.end.is_none()).map(|r| r.start) else {
                changed |= self.state.habits.remove(h.id()).is_some();
                continue;
            };
            let ack = all.acks.iter().find(|a| a.habit == h.id() && a.start == start);
            let badges = ack.map_or(0, |a| i64::from(a.badges));
            let s = self.state.habits.entry(h.id().into()).or_insert_with(|| {
                changed = true;
                HabitState::started(start)
            });
            if s.started_at != start {
                *s = HabitState::started(start);
                changed = true;
            }
            if s.acknowledged < badges {
                s.acknowledged = badges;
                changed = true;
            }
        }
        if changed {
            self.save()?;
        }
        self.log.record(all.events)
    }

    fn save(&mut self) -> io::Result<()> {
        if let Some(key) = &self.key {
            for h in Habit::ALL {
                if let Some(s) = self.state.habit_mut(h) {
                    s.sig = secret::sign(key, &s.sig_data(h.id()));
                }
            }
        }
        let dir = self.path.parent().unwrap_or(Path::new("."));
        fs::create_dir_all(dir)?;
        // Write-then-rename so a crash mid-write never corrupts the file.
        let tmp = dir.join(format!(".state-{}.json", process::id()));
        let result = write_private(&tmp, &serde_json::to_vec_pretty(&self.state)?)
            .and_then(|()| fs::rename(&tmp, &self.path));
        if result.is_err() {
            let _ = fs::remove_file(&tmp);
        }
        result
    }
}

pub(crate) fn write_private(path: &Path, data: &[u8]) -> io::Result<()> {
    let mut opts = OpenOptions::new();
    opts.write(true).create(true).truncate(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut opts, 0o600);
    let mut f = opts.open(path)?;
    f.write_all(data)?;
    f.sync_all()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ts(s: &str) -> Timestamp {
        s.parse().unwrap()
    }

    #[test]
    fn round_trip() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("sub/state.json");
        let start = ts("2026-01-02T03:04:05.000000006Z");
        let seen = ts("2026-01-02T04:04:05Z");
        let mut s = Store::open(&path, None).unwrap();
        s.update(|st| {
            st.timezone = "Europe/Moscow".into();
            let hs = HabitState { acknowledged: 2, ..HabitState::started(start) };
            st.habits.insert(Habit::Smoking.id().into(), hs);
        })
        .unwrap();
        assert!(fs::read_to_string(&path).unwrap().contains(ZERO_TIME));
        assert_eq!(Store::open(&path, None).unwrap().state().last_seen, None);
        s.touch(seen).unwrap();

        let s = Store::open(&path, None).unwrap();
        let h = s.state().habit(Habit::Smoking).unwrap();
        assert_eq!((h.started_at, h.acknowledged), (start, 2));
        assert_eq!((s.state().timezone.as_str(), s.state().last_seen), ("Europe/Moscow", Some(seen)));
        assert_eq!(fs::read_dir(path.parent().unwrap()).unwrap().count(), 1, "temp file left behind");
    }

    #[test]
    fn elapsed_never_negative() {
        let h = HabitState::started(ts("2030-01-01T00:00:00Z"));
        assert_eq!(h.elapsed(ts("2029-01-01T00:00:00Z")), SignedDuration::ZERO);
    }

    #[test]
    fn damaged_file_is_an_error_and_survives() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("state.json");
        fs::write(&path, "{\"habits\":").unwrap();
        assert!(Store::open(&path, None).is_err());
        assert_eq!(fs::read_to_string(&path).unwrap(), "{\"habits\":");
    }

    #[test]
    fn devices_agree_after_exchange() {
        let dir = tempfile::tempdir().unwrap();
        let open = |name: &str| Store::open(&dir.path().join(name), Some(secret::new_key())).unwrap();
        let t = |hour: i64| ts("2026-10-01T00:00:00Z") + SignedDuration::from_hours(hour);
        let id = Habit::Smoking.id();
        let start = |s: &mut Store, at| {
            s.update(|st| drop(st.habits.insert(id.into(), HabitState::started(at)))).unwrap();
            s.log.record([Event::new(at, id, EventKind::Start)]).unwrap();
        };
        let exchange = |a: &mut Store, b: &mut Store| {
            let mut server = a.history();
            server.merge(b.history());
            a.apply(&server).unwrap();
            b.apply(&server).unwrap();
            assert_eq!(a.history(), b.history());
        };
        let started = |s: &Store| s.state().habit(Habit::Smoking).map(|h| (h.started_at, h.acknowledged));

        // Both devices were used before they were connected: the older counter wins.
        let (mut a, mut b) = (open("a/state.json"), open("b/state.json"));
        start(&mut a, t(0));
        a.update(|st| st.habit_mut(Habit::Smoking).unwrap().acknowledged = 2).unwrap();
        start(&mut b, t(5));
        exchange(&mut a, &mut b);
        assert_eq!((started(&a), started(&b)), (Some((t(0), 2)), Some((t(0), 2))));

        // A relapse and a new start on one device reach the other.
        b.update(|st| drop(st.habits.remove(id))).unwrap();
        b.log.record([Event::reset(t(60), id, SignedDuration::from_hours(60))]).unwrap();
        exchange(&mut a, &mut b);
        assert_eq!((started(&a), started(&b)), (None, None));
        start(&mut b, t(61));
        exchange(&mut a, &mut b);
        assert_eq!(started(&a), Some((t(61), 0)));

        // An unsigned start written into the log by hand convinces nobody.
        a.log.record([Event::new(t(60), id, EventKind::Start)]).unwrap();
        exchange(&mut a, &mut b);
        assert_eq!(started(&a), Some((t(61), 0)));
    }

    #[test]
    fn hand_edited_start_is_discarded() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("state.json");
        let key = secret::new_key();
        let start = ts("2026-10-01T00:00:00Z");
        let mut s = Store::open(&path, Some(key)).unwrap();
        s.update(|st| {
            for h in [Habit::Smoking, Habit::Alcohol] {
                st.habits.insert(h.id().into(), HabitState::started(start));
            }
        })
        .unwrap();
        // An honest reopen keeps everything.
        assert!(Store::open(&path, Some(key)).unwrap().tampered().is_empty());

        // Move one start six years back by hand.
        let text = fs::read_to_string(&path).unwrap();
        let edited = text.replacen("2026-10-01", "2020-10-01", 1);
        assert_ne!(text, edited);
        fs::write(&path, edited).unwrap();
        let s = Store::open(&path, Some(key)).unwrap();
        assert_eq!(s.tampered().len(), 1);
        assert_eq!(s.state().habits.len(), 1, "edited habit must be discarded");

        // A different key (another build) cannot vouch for this file either.
        assert_eq!(Store::open(&path, Some(secret::new_key())).unwrap().tampered().len(), 2);
    }
}

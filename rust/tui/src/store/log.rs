use std::collections::HashSet;
use std::fs::{self, OpenOptions};
use std::io::{self, ErrorKind, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

use lastdose_core::{Event, EventId};

use super::Habit;

/// An append-only event history, one JSON object per line. Unlike the counters
/// it survives a relapse.
pub struct Log {
    path: PathBuf,
    events: Vec<Event>,
    seen: HashSet<EventId>,
    saved: usize, // events[..saved] are on disk
}

/// The event log that belongs to a state file: `state.json` has
/// `state.events.jsonl`.
pub fn log_path(state: &Path) -> PathBuf {
    state.with_extension("events.jsonl")
}

impl Log {
    /// Reads the log; a missing file is an empty log. Damaged lines, such as one
    /// cut short by a crash, are skipped.
    pub fn open(path: &Path) -> io::Result<Self> {
        let data = match fs::read(path) {
            Err(e) if e.kind() == ErrorKind::NotFound => vec![],
            other => other?,
        };
        let mut log = Self { path: path.into(), events: vec![], seen: HashSet::new(), saved: 0 };
        for line in data.split(|b| *b == b'\n') {
            if let Ok(e) = serde_json::from_slice(line) {
                log.add(e);
            }
        }
        log.saved = log.events.len();
        Ok(log)
    }

    fn add(&mut self, e: Event) {
        if self.seen.insert(e.id()) {
            self.events.push(e);
        }
    }

    /// Adds the events that are not in the log yet and saves them. After an
    /// error they stay in memory and the next call retries.
    pub fn record(&mut self, events: impl IntoIterator<Item = Event>) -> io::Result<()> {
        events.into_iter().for_each(|e| self.add(e));
        if self.saved < self.events.len() {
            self.flush()?;
        }
        Ok(())
    }

    fn flush(&mut self) -> io::Result<()> {
        if let Some(dir) = self.path.parent() {
            fs::create_dir_all(dir)?;
        }
        let mut opts = OpenOptions::new();
        opts.create(true).read(true).append(true);
        #[cfg(unix)]
        std::os::unix::fs::OpenOptionsExt::mode(&mut opts, 0o600);
        let mut f = opts.open(&self.path)?;

        let mut out = vec![];
        // Do not glue new events to a line that was cut short.
        if f.metadata()?.len() > 0 {
            let mut last = [0];
            f.seek(SeekFrom::End(-1))?;
            f.read_exact(&mut last)?;
            if last != *b"\n" {
                out.push(b'\n');
            }
        }
        for e in &self.events[self.saved..] {
            serde_json::to_writer(&mut out, e)?;
            out.push(b'\n');
        }
        f.write_all(&out)?;
        self.saved = self.events.len();
        Ok(())
    }

    /// The history of one habit, oldest first.
    pub fn events(&self, h: Habit) -> Vec<&Event> {
        let mut events: Vec<_> = self.events.iter().filter(|e| e.habit == h.id()).collect();
        // Events from other devices are written after newer local ones.
        events.sort_by_key(|e| (e.time, e.kind));
        events
    }
}

#[cfg(test)]
mod tests {
    use jiff::SignedDuration;
    use lastdose_core::EventKind;

    use super::*;

    fn start(h: Habit) -> Event {
        Event::new("2026-01-02T03:04:05.000000006Z".parse().unwrap(), h.id(), EventKind::Start)
    }

    #[test]
    fn keeps_events_once() {
        let dir = tempfile::tempdir().unwrap();
        let path = log_path(&dir.path().join("sub/state.json"));
        assert_eq!(path.file_name().unwrap(), "state.events.jsonl");
        let smoking = start(Habit::Smoking);
        let badge = Event::badge(smoking.time + SignedDuration::from_hours(24), Habit::Smoking.id(), "Day One");

        let mut log = Log::open(&path).unwrap();
        for _ in 0..2 {
            log.record([smoking.clone(), start(Habit::Alcohol)]).unwrap();
        }
        // A crash may leave half a line behind.
        let mut f = OpenOptions::new().append(true).open(&path).unwrap();
        f.write_all(br#"{"time":"2026-"#).unwrap();

        Log::open(&path).unwrap().record([smoking.clone(), badge.clone()]).unwrap();
        let log = Log::open(&path).unwrap();
        assert_eq!(log.events(Habit::Smoking), [&smoking, &badge]);
    }

    #[test]
    fn retries_after_error() {
        let dir = tempfile::tempdir().unwrap();
        let blocker = dir.path().join("sub");
        let mut log = Log::open(&blocker.join("x.jsonl")).unwrap();
        fs::write(&blocker, "").unwrap(); // a file where the directory should be
        assert!(log.record([start(Habit::Smoking)]).is_err());
        fs::remove_file(&blocker).unwrap();
        log.record([]).unwrap();
        assert_eq!(Log::open(&blocker.join("x.jsonl")).unwrap().events(Habit::Smoking).len(), 1);
    }
}

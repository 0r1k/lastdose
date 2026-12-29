use std::cell::Cell;
use std::fmt::Write;
use std::rc::Rc;
use std::sync::Mutex;
use std::{env, fs};

use jiff::SignedDuration;

use super::view::{MIN_H, MIN_W};
use super::*;
use crate::achievements::ALL;
use crate::netclock::Sample;
use crate::secret::{self, Key};

/// A fresh state directory with a fake network time server.
struct Env {
    dir: tempfile::TempDir,
    /// `None` is a network that is down.
    net: Arc<Mutex<Option<Timestamp>>>,
    clock: Arc<Clock>,
    key: Key,
    exchange: Option<Exchange>,
}

fn hours(h: i64) -> SignedDuration {
    SignedDuration::from_hours(h)
}

impl Env {
    fn new() -> Self {
        let net = Arc::new(Mutex::new(Some("2026-10-04T12:00:00Z".parse().unwrap())));
        let source = net.clone();
        let clock = Clock::new(vec![Arc::new(move || {
            let net = source.lock().unwrap().ok_or("offline")?;
            Ok(Sample { net, local: Instant::now(), precise: true })
        })]);
        let dir = tempfile::tempdir().unwrap();
        Self { dir, net, clock: Arc::new(clock), key: secret::new_key(), exchange: None }
    }

    fn now(&self) -> Timestamp {
        self.net.lock().unwrap().unwrap()
    }

    fn pass(&self, d: SignedDuration) {
        let t = self.now() + d;
        *self.net.lock().unwrap() = Some(t);
    }

    /// Starts the app like a fresh launch and feeds it the sync result.
    fn open(&self) -> Model {
        let mut m = Model::new(Options {
            store: Store::open(&self.dir.path().join("state.json"), Some(self.key)).unwrap(),
            clock: self.clock.clone(),
            lookup_tz: Arc::new(|| Some("Europe/Berlin".into())),
            final_message: Box::new(|| Ok("MY OWN TEXT".into())),
            exchange: self.exchange.clone(),
            demo: false,
        });
        sync(&mut m);
        m
    }

    /// The app with a smoking counter just started.
    fn started(&self) -> Model {
        let mut m = self.open();
        press(&mut m, "enter enter enter"); // tz, smoking, start
        assert_eq!(m.screen, Screen::Dashboard);
        m
    }
}

fn sync(m: &mut Model) {
    let result = m.sync_job()();
    assert_eq!(m.update(Msg::Synced(result)), Cmd::None);
    let _ = m.update(Msg::Tick);
}

fn press(m: &mut Model, keys: &str) {
    for k in keys.split(' ') {
        assert_eq!(m.update(Msg::Key(k)), Cmd::None, "{k}");
    }
}

fn resize(m: &mut Model, w: usize, h: usize) -> String {
    let _ = m.update(Msg::Resize(w, h));
    m.view().to_text()
}

#[test]
fn offline_blocks_start() {
    let e = Env::new();
    let net = e.net.lock().unwrap().take();
    let mut m = e.open();
    assert_eq!(m.screen, Screen::Sync);
    assert!(resize(&mut m, 100, 30).contains("could not reach any time server"));

    *e.net.lock().unwrap() = net;
    assert_eq!(m.update(Msg::Key("r")), Cmd::Sync);
    sync(&mut m);
    assert_eq!(m.screen, Screen::Zones);
    let first = m.zones.selected().unwrap();
    assert_eq!(first.name.as_deref(), Some("Europe/Berlin"));
    assert!(first.tag.starts_with("detected online"));
    assert!(m.zones.len() > 100);
}

#[test]
fn full_journey() {
    let e = Env::new();
    let mut m = e.open();
    press(&mut m, "enter");
    assert_eq!((m.screen, m.tz_name.as_str()), (Screen::Habits, "Europe/Berlin"));
    press(&mut m, "enter enter");
    assert_eq!((m.screen, m.active), (Screen::Dashboard, Habit::Smoking));
    let late = m.habit(Habit::Smoking).unwrap().started_at.duration_since(e.now());
    assert!(!late.is_negative() && late < SignedDuration::from_secs(1), "start must use network time");

    // Close the app; reopen 3 days later by network time.
    e.pass(hours(72) + SignedDuration::from_mins(1));
    let mut m = e.open();
    assert_eq!(m.screen, Screen::Dashboard);
    assert!(m.notice.contains("3d 0h ago"), "{}", m.notice);
    assert_eq!(m.popup(), Some((Habit::Smoking, 0)));
    press(&mut m, "enter enter");
    assert_eq!(m.popup(), None);

    // Jump past the last milestone: accept all, then the finale shows.
    e.pass(ALL[11].threshold());
    sync(&mut m);
    press(&mut m, "s");
    let _ = m.update(Msg::Tick);
    assert_eq!(m.finale, Some(Habit::Smoking));
    assert!(m.view().to_text().contains("MY OWN TEXT"));
    press(&mut m, "enter");
    let _ = m.update(Msg::Tick);
    assert_eq!(m.finale, None, "the finale must not reopen once shown");
}

#[test]
fn finale_cannot_be_forced() {
    let mut m = Env::new().started();
    let unsealed = Rc::new(Cell::new(false));
    let seen = unsealed.clone();
    m.final_message = Box::new(move || {
        seen.set(true);
        Ok("SECRET".into())
    });
    // Pretend every badge was seen, without the time actually passing.
    m.save(|s| s.habit_mut(Habit::Smoking).unwrap().acknowledged = 12);
    let _ = m.update(Msg::Tick);
    assert!(m.finale.is_none() && !unsealed.get());
}

#[test]
fn demo_never_reveals_message() {
    let e = Env::new();
    let mut m = e.started();
    m.demo = true;
    m.final_message = Box::new(|| Ok("SECRET".into()));
    e.pass(ALL[11].threshold() + hours(1));
    sync(&mut m);
    press(&mut m, "s");
    let v = m.view().to_text();
    assert!(m.finale.is_some() && v.contains("stays sealed") && !v.contains("SECRET"));
}

/// The message is shown once, so closing it unread must be impossible.
#[test]
fn finale_waits_for_readable_window() {
    let mut m = Env::new().started();
    m.finale = Some(Habit::Smoking);
    m.final_text = "A long line of congratulations for you.\n".repeat(12);
    assert!(resize(&mut m, 40, 12).contains("Enlarge"));
    press(&mut m, "enter");
    assert!(m.finale.is_some());
    resize(&mut m, 80, 24);
    press(&mut m, "enter");
    assert!(m.finale.is_none());
}

#[test]
fn relapse_wipes_everything_but_the_log() {
    let e = Env::new();
    let start = e.now();
    e.started();

    // Two badges are reached while the app is closed.
    e.pass(hours(50));
    let mut m = e.open();
    press(&mut m, "s");
    // Default answer is "no": a stray enter must not wipe anything.
    press(&mut m, "r enter");
    assert!(m.habit(Habit::Smoking).is_some() && m.screen == Screen::Dashboard);
    press(&mut m, "r y");
    assert!(m.habit(Habit::Smoking).is_none() && m.screen == Screen::Habits);
    assert!(m.view().to_text().contains("zero badges"));

    // The log survives a relapse and a restart; the counter does not.
    let mut m = e.open();
    let got: Vec<String> = m
        .store
        .log
        .events(Habit::Smoking)
        .into_iter()
        .map(|ev| {
            let at = ev.time.duration_since(start).as_secs_f64() / 3600.0;
            format!("{at:.1} {:?} {}", ev.kind, ev.badge)
        })
        .collect();
    assert_eq!(got, ["0.0 Start ", "24.0 Badge Day One", "48.0 Badge Second Wind", "50.0 Relapse ", "50.0 Reset "]);

    press(&mut m, "enter enter");
    let hs = m.habit(Habit::Smoking).unwrap();
    assert!(hs.elapsed(e.now()) < SignedDuration::from_secs(1) && hs.acknowledged == 0);
    assert_eq!(m.popup(), None);

    let v = resize(&mut m, 117, 50);
    let mut rest = v.as_str();
    for want in [
        "quit",
        "LOG",
        "Counter started",
        "Counter reset",
        "Relapsed",
        "Second Wind",
        "Oct 05, 2026 14:00:0",
        "Day One · 24 hours",
        "Counter started",
    ] {
        rest = rest.split_once(want).unwrap_or_else(|| panic!("{want:?} missing:\n{v}")).1;
    }
    assert!(resize(&mut m, 117, 31).contains("earlier"));
    assert!(!resize(&mut m, 80, 24).contains("LOG"));
    press(&mut m, "tab");
    assert!(!resize(&mut m, 117, 50).contains("Relapsed"), "events of another habit shown");
}

#[test]
fn tab_reaches_untracked_habits() {
    let mut m = Env::new().started();
    press(&mut m, "tab");
    assert_eq!(m.active, Habit::Alcohol);
    assert!(m.view().to_text().contains("Not tracking alcohol yet"));
    // Cancelling the start dialog comes back to the dashboard.
    press(&mut m, "enter n");
    assert_eq!(m.screen, Screen::Dashboard);
    press(&mut m, "enter enter");
    assert!(m.habit(Habit::Alcohol).is_some() && m.screen == Screen::Dashboard);
    for _ in 1..Habit::ALL.len() {
        press(&mut m, "tab");
    }
    assert_eq!(m.active, Habit::Smoking, "tab must wrap around");
    assert_eq!(m.update(Msg::Key("q")), Cmd::Quit);
}

#[test]
fn zone_search_and_manual_entry() {
    let mut m = Env::new().open();
    press(&mut m, "/ T o k y o enter enter");
    assert_eq!(m.tz_name, "Asia/Tokyo");

    // "q" is a letter while typing.
    press(&mut m, "t / q a t a r enter");
    assert_eq!(m.zones.selected().unwrap().name.as_deref(), Some("Asia/Qatar"));
    press(&mut m, "esc G enter M a r s enter");
    assert!(m.view().to_text().contains("Unknown time zone"));
    press(&mut m, "ctrl+u e u r o p e / k y i v enter");
    assert_eq!((m.tz_name.as_str(), m.screen), ("Europe/Kyiv", Screen::Habits));
}

#[test]
fn habit_grid_keys() {
    let mut m = Env::new().open();
    press(&mut m, "enter");
    for (w, h, cols) in [(140, 40, 3), (80, 24, 2), (40, 20, 1)] {
        resize(&mut m, w, h);
        assert_eq!(m.habit_cols(), cols, "{w}x{h}");
        press(&mut m, "j");
        assert_eq!(m.habit_cursor, cols);
        press(&mut m, "k");
        assert_eq!(m.habit_cursor, 0);
    }
}

/// Every screen must fit every window and keep its essential content.
#[test]
fn layout_adapts() {
    thread::scope(|s| (0..4).for_each(|part| drop(s.spawn(move || check_screens(MIN_W + 7 * part)))));
}

fn check_screens(from_w: usize) {
    let e = Env::new();
    let mut m = e.started();
    let last = Habit::ALL.len() - 1;
    m.notice = "Last opened Oct 01, 2026 10:00, 3d 2h ago. Every second of it counts.".into();
    m.flash = "Smoking counter wiped: zero time, zero badges. Start again when you're ready.".into();
    m.habit_cursor = last;
    m.gallery_cursor = ALL.len() - 1;
    let choice = format!("› {}", Habit::ALL[last].title());

    for w in (from_w..=220).step_by(28) {
        for h in (MIN_H..=32).chain([36, 40, 44, 45, 60]) {
            let check = |m: &mut Model, name: &str, want: &[&str]| {
                let v = resize(m, w, h);
                let t = m.view();
                assert!(t.width() <= w && t.height() == h, "{name} at {w}x{h} is {}x{}", t.width(), t.height());
                for s in want {
                    assert!(v.contains(s), "{name} at {w}x{h} lost {s:?}:\n{v}");
                }
            };
            for (screen, want) in [
                (Screen::Dashboard, &["Smoking", "SMOKE-FREE FOR", "NEXT", "quit"][..]),
                (Screen::Gallery, &["Badges", "Last Dose", "quit"]),
                (Screen::Habits, &[&choice, "quit"]),
                (Screen::ConfirmStart, &["Start", "cancel"]),
                (Screen::ConfirmRelapse, &["Relapsed?", "Yes", "No", "cancel"]),
                (Screen::Zones, &["Europe/Berlin", "quit"]),
                (Screen::ZoneInput, &["IANA", "> ", "save"]),
            ] {
                m.screen = screen;
                check(&mut m, &format!("{screen:?}"), want);
            }
            (m.screen, m.active) = (Screen::Dashboard, Habit::Alcohol);
            check(&mut m, "idle tab", &["Not tracking", "Start counter", "quit"]);
            (m.synced, m.syncing, m.screen) = (false, false, Screen::Sync);
            check(&mut m, "sync", &["could not reach", "retry", "quit"]);
            (m.synced, m.active) = (true, Habit::Smoking);
        }
    }
}

#[test]
fn tiny_windows() {
    let mut m = Env::new().started();
    for w in 1..MIN_W {
        for h in 1..MIN_H {
            resize(&mut m, w, h);
            assert!(m.view().fits(w, h), "overflow at {w}x{h}");
        }
    }
}

#[test]
fn popup_adapts() {
    let e = Env::new();
    let mut m = e.started();
    e.pass(hours(100));
    sync(&mut m);
    for w in (MIN_W..=160).step_by(7) {
        for h in MIN_H..=45 {
            let v = resize(&mut m, w, h);
            assert!(m.view().fits(w, h) && v.contains("Day One") && v.contains("accept all"), "{w}x{h}:\n{v}");
        }
    }
}

/// Writes every screen in many sizes to $LASTDOSE_SHOTS, for comparison with
/// another version.
#[test]
fn write_shots() {
    let Ok(path) = env::var("LASTDOSE_SHOTS") else { return };
    let e = Env::new();
    let mut m = e.started();
    let mut out = String::new();
    let mut shot = |m: &mut Model, name: &str| {
        for (w, h) in [(34, 10), (40, 20), (50, 20), (60, 14), (80, 24), (100, 30), (110, 16), (120, 34), (150, 46), (200, 60)] {
            writeln!(out, "=== {name} {w}x{h}\n{}", resize(m, w, h)).unwrap();
        }
    };
    let screens = [
        ("dash", Screen::Dashboard),
        ("gallery", Screen::Gallery),
        ("habits", Screen::Habits),
        ("start", Screen::ConfirmStart),
        ("relapse", Screen::ConfirmRelapse),
        ("zones", Screen::Zones),
        ("zone input", Screen::ZoneInput),
    ];
    for (name, screen) in screens {
        m.screen = screen;
        shot(&mut m, name);
    }
    (m.screen, m.active) = (Screen::Dashboard, Habit::Alcohol);
    shot(&mut m, "idle");
    m.active = Habit::Smoking;
    e.pass(hours(100));
    sync(&mut m);
    shot(&mut m, "popup");
    press(&mut m, "s");
    shot(&mut m, "dash 100h");
    m.screen = Screen::Gallery;
    shot(&mut m, "gallery 100h");
    e.pass(ALL[11].threshold());
    sync(&mut m);
    press(&mut m, "s");
    shot(&mut m, "finale");
    fs::write(path, out).unwrap();
}

/// A sync server in memory; `None` is unreachable.
type Server = Arc<Mutex<Option<(u64, History)>>>;

fn exchange_with(server: &Server) -> Exchange {
    let server = server.clone();
    Arc::new(move |req| {
        let mut guard = server.lock().unwrap();
        let (revision, history) = guard.as_mut().ok_or("the server is unreachable")?;
        let known = match req {
            Request::Send(h) => {
                *revision += u64::from(history.merge(h));
                false
            }
            Request::Poll { revision: r, .. } => r == *revision,
        };
        let history = (!known).then(|| history.clone());
        Ok(Reply { server_id: "test".into(), revision: *revision, now: Timestamp::now(), history })
    })
}

/// Runs an exchange as if it were due.
fn exchange(m: &mut Model) {
    let remote = m.remote.as_mut().unwrap();
    (remote.busy, remote.due) = (false, Instant::now());
    assert_eq!(m.update(Msg::Tick), Cmd::Exchange);
    let result = m.exchange_job().unwrap()();
    assert_eq!(m.update(Msg::Exchanged(result)), Cmd::None);
}

#[test]
fn two_devices_stay_in_sync() {
    let server: Server = Arc::new(Mutex::new(Some((0, History::default()))));
    let (mut e1, mut e2) = (Env::new(), Env::new());
    e1.exchange = Some(exchange_with(&server));
    e2.exchange = e1.exchange.clone();
    let mut a = e1.started();
    let start = a.habit(Habit::Smoking).unwrap().started_at;

    // A second device picks up the running counter instead of starting anew.
    let mut b = e2.open();
    press(&mut b, "enter enter");
    assert_eq!(b.screen, Screen::ConfirmStart);
    exchange(&mut a);
    exchange(&mut b);
    assert_eq!(b.screen, Screen::Dashboard);
    assert_eq!(b.habit(Habit::Smoking).unwrap().started_at, start);
    assert!(resize(&mut b, 100, 40).contains("synced"));

    // A relapse while the server is down is not lost.
    let saved = server.lock().unwrap().take();
    press(&mut b, "r y");
    exchange(&mut b);
    assert!(resize(&mut b, 100, 40).contains("Sync: the server is unreachable"));
    *server.lock().unwrap() = saved;
    exchange(&mut b);
    press(&mut a, "a");
    exchange(&mut a);
    assert!(a.habit(Habit::Smoking).is_none() && a.screen == Screen::Dashboard);
    assert!(resize(&mut a, 100, 50).contains("Relapsed"));

    // Nothing new: the server is only polled.
    let before = server.lock().unwrap().as_ref().unwrap().0;
    exchange(&mut a);
    exchange(&mut b);
    assert_eq!(server.lock().unwrap().as_ref().unwrap().0, before);
}

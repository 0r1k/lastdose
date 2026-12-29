//! The terminal interface of the tracker. [`Model`] holds all UI state; it only
//! reacts to messages, so it can be tested without a terminal.

mod format;
mod style;
mod tile;
mod view;
mod widgets;

#[cfg(test)]
mod tests;

use std::sync::Arc;
use std::time::{Duration, Instant};
use std::{io, thread};

use jiff::Timestamp;
use jiff::tz::TimeZone;
use lastdose_core::Reply;
use ratatui::Frame;
use ratatui::text::Text;

use crate::netclock::Clock;
use crate::store::{Event, EventKind, Habit, HabitState, History, Store};
use crate::sync::{Exchange, Request};
use crate::{achievements, tz};
pub use style::Colors;
use widgets::{Filter, TextInput, Zone, ZoneList};

/// The animation period.
pub const FRAME_EVERY: Duration = Duration::from_millis(125);
/// Bounds how stale last_seen can get if the process is killed. The timer never
/// depends on it: elapsed time is always now - started_at.
const SAVE_EVERY: i64 = 10;
/// The pause between failed attempts to reach time servers before the start.
const RETRY_EVERY: Duration = Duration::from_secs(10);
/// Corrects drift.
const RESYNC_EVERY: Duration = Duration::from_secs(600);
/// Throttles resyncs triggered by clock jumps, suspend or a failed attempt. It
/// is short because the network usually comes back a few seconds after waking.
const RESYNC_MIN: Duration = Duration::from_secs(10);

/// How often changes from other devices are looked for.
const EXCHANGE_EVERY: Duration = Duration::from_secs(20);

type Lookup = Arc<dyn Fn() -> Option<String> + Send + Sync>;
type FinalMessage = Box<dyn Fn() -> Result<String, String>>;

pub struct Options {
    pub store: Store,
    /// The only source of time; the system clock is never trusted.
    pub clock: Arc<Clock>,
    /// Detects the time zone online.
    pub lookup_tz: Lookup,
    /// Unseals the congratulation shown after the last badge. It is called only
    /// at that moment, never earlier.
    pub final_message: FinalMessage,
    /// Talks to the sync server; `None` keeps everything on this device.
    pub exchange: Option<Exchange>,
    /// Marks a throwaway state: the real final message is never shown.
    pub demo: bool,
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Screen {
    Sync,
    Zones,
    ZoneInput,
    Habits,
    ConfirmStart,
    ConfirmRelapse,
    Dashboard,
    Gallery,
}

pub enum Msg<'a> {
    Tick,
    Synced(SyncResult),
    Exchanged(ExchangeResult),
    /// A key name such as "enter", "ctrl+c" or "a".
    Key(&'a str),
    Resize(usize, usize),
}

/// What the event loop has to do after a message.
#[derive(Debug, PartialEq)]
#[must_use]
pub enum Cmd {
    None,
    /// Run [`Model::sync_job`] in the background.
    Sync,
    /// Run [`Model::exchange_job`] in the background.
    Exchange,
    Quit,
}

pub struct SyncResult {
    pub result: Result<(), String>,
    /// The zone detected online.
    pub zone: Option<String>,
}

pub type ExchangeResult = Result<Reply, String>;

/// The state of the exchange with the sync server.
struct Remote {
    exchange: Exchange,
    /// The last answer that had a history in it.
    known: Option<(Reply, History)>,
    busy: bool,
    due: Instant,
    /// Something changed here since the last exchange began.
    dirty: bool,
    err: String,
}

pub struct Model {
    store: Store,
    clock: Arc<Clock>,
    lookup_tz: Lookup,
    final_message: FinalMessage,
    demo: bool,
    remote: Option<Remote>,

    now: Timestamp,
    frame: usize,
    w: usize,
    h: usize,
    screen: Screen,
    /// Where the zone picker returns to; `None` on the first run.
    back: Option<Screen>,

    synced: bool,
    syncing: bool,
    offline: bool,
    retry_at: Instant,
    last_sync_try: Instant,

    tz_name: String,
    tz: TimeZone,
    zones: ZoneList,
    tz_default: String,
    tz_input: TextInput,
    tz_err: String,

    habit_cursor: usize,
    pending: Habit,
    /// Where cancelling the start dialog returns to.
    start_from: Screen,
    active: Habit,
    yes: bool,
    gallery_cursor: usize,

    /// The habit whose final modal is open, if any.
    finale: Option<Habit>,
    final_text: String,

    notice: String,
    flash: String,
    warn: String,
    save_err: String,
    log_err: String,
    last_save: Timestamp,
}

fn error_text(r: io::Result<()>) -> String {
    r.err().map(|e| e.to_string()).unwrap_or_default()
}

/// Moves a cursor one step in a ring of `n`.
fn step(cursor: usize, n: usize, back: bool) -> usize {
    (cursor + if back { n - 1 } else { 1 }) % n
}

impl Model {
    /// Nothing is shown or saved until the network clock syncs, because there is
    /// no trusted time before that. The caller starts the first sync.
    pub fn new(opt: Options) -> Self {
        Self {
            store: opt.store,
            clock: opt.clock,
            lookup_tz: opt.lookup_tz,
            final_message: opt.final_message,
            demo: opt.demo,
            remote: opt.exchange.map(|exchange| Remote {
                exchange,
                known: None,
                busy: false,
                due: Instant::now(),
                dirty: false,
                err: String::new(),
            }),
            now: Timestamp::UNIX_EPOCH,
            frame: 0,
            w: 80,
            h: 24,
            screen: Screen::Sync,
            back: None,
            synced: false,
            syncing: true,
            offline: false,
            retry_at: Instant::now(),
            last_sync_try: Instant::now(),
            tz_name: String::new(),
            tz: TimeZone::system(),
            zones: ZoneList::new(vec![]),
            tz_default: String::new(),
            tz_input: TextInput::default(),
            tz_err: String::new(),
            habit_cursor: 0,
            pending: Habit::Smoking,
            start_from: Screen::Habits,
            active: Habit::Smoking,
            yes: false,
            gallery_cursor: 0,
            finale: None,
            final_text: String::new(),
            notice: String::new(),
            flash: String::new(),
            warn: String::new(),
            save_err: String::new(),
            log_err: String::new(),
            last_save: Timestamp::UNIX_EPOCH,
        }
    }

    pub fn draw(&self, frame: &mut Frame, colors: Colors) {
        frame.render_widget(Text::from(colors.apply(self.view())), frame.area());
    }

    /// Work for a background thread: syncs the clock and, before the first
    /// success, also looks up the time zone online.
    pub fn sync_job(&self) -> impl FnOnce() -> SyncResult + Send + 'static {
        let clock = self.clock.clone();
        let lookup = (!self.synced).then(|| self.lookup_tz.clone());
        move || {
            let zone = lookup.map(|f| thread::spawn(move || f()));
            let result = clock.sync();
            SyncResult { result, zone: zone.and_then(|z| z.join().ok().flatten()) }
        }
    }

    /// Work for a background thread: sends local changes to the sync server or,
    /// if there are none, asks it for news.
    pub fn exchange_job(&self) -> Option<impl FnOnce() -> ExchangeResult + Send + 'static> {
        let remote = self.remote.as_ref()?;
        let local = self.store.history();
        let request = match &remote.known {
            Some((r, history)) if !history.clone().merge(local.clone()) => {
                Request::Poll { server_id: r.server_id.clone(), revision: r.revision }
            }
            _ => Request::Send(local),
        };
        let exchange = remote.exchange.clone();
        Some(move || exchange(request))
    }

    fn finish_exchange(&mut self, result: ExchangeResult) {
        let Some(remote) = &mut self.remote else { return };
        remote.busy = false;
        let soon = remote.dirty && result.is_ok();
        remote.due = Instant::now() + if soon { Duration::ZERO } else { EXCHANGE_EVERY };
        let mut reply = match result {
            Ok(reply) => reply,
            Err(e) => {
                remote.err = e;
                return;
            }
        };
        remote.err.clear();
        let Some(history) = reply.history.take() else { return };
        self.save_err = error_text(self.store.apply(&history));
        remote.known = Some((reply, history));
        self.sync_log();

        // The habit on screen may have been started or wiped elsewhere.
        let tracked = |h| self.habit(h).is_some();
        let gone = match self.screen {
            Screen::ConfirmStart => tracked(self.pending),
            Screen::ConfirmRelapse | Screen::Gallery => !tracked(self.active),
            _ => false,
        };
        if self.finale.is_some_and(|h| !tracked(h)) {
            self.finale = None;
        }
        if gone {
            self.screen = Screen::Dashboard;
        }
    }

    pub fn update(&mut self, msg: Msg) -> Cmd {
        match msg {
            Msg::Resize(w, h) => {
                (self.w, self.h) = (w, h);
                Cmd::None
            }
            Msg::Synced(r) => {
                self.finish_sync(r);
                Cmd::None
            }
            Msg::Exchanged(r) => {
                self.finish_exchange(r);
                Cmd::None
            }
            Msg::Tick => self.tick(),
            Msg::Key(k) => self.key(k),
        }
    }

    /// Saves the last moment the app was alive, with trusted time only.
    pub fn touch(&mut self) {
        if self.synced {
            self.now = self.trusted_now();
            self.last_save = self.now;
            self.save_err = error_text(self.store.touch(self.now));
        }
    }

    fn trusted_now(&self) -> Timestamp {
        self.clock.now().unwrap_or(self.now)
    }

    fn finish_sync(&mut self, r: SyncResult) {
        self.syncing = false;
        self.last_sync_try = Instant::now();
        if r.result.is_err() {
            // After the first sync, keep counting on the internal clock until
            // the network is back.
            self.offline = self.synced;
            self.retry_at = Instant::now() + RETRY_EVERY;
            return;
        }
        if self.offline && let Some(remote) = &mut self.remote {
            remote.due = Instant::now(); // the network is back
        }
        self.offline = false;
        if !self.synced {
            self.begin(r.zone);
        }
        self.now = self.trusted_now();
        self.sync_log();
    }

    /// Runs once, after the first network sync succeeded.
    fn begin(&mut self, online_zone: Option<String>) {
        self.synced = true;
        self.now = self.trusted_now();
        self.fill_zones(online_zone);

        self.tz_name = self.store.state().timezone.clone();
        if !self.tz_name.is_empty() {
            match tz::load(&self.tz_name) {
                Some(tz) => self.tz = tz,
                None => {
                    self.warn =
                        format!("Saved time zone {:?} is unknown, please pick one again.", self.tz_name);
                    self.tz_name.clear();
                }
            }
        }
        if let Some(seen) = self.store.state().last_seen {
            let away = self.now.duration_since(seen);
            if away.as_secs() >= 60 {
                self.notice = format!(
                    "Last opened {}, {} ago. Every second of it counts.",
                    format::date(seen, &self.tz, format::DATE_TIME),
                    format::short(away)
                );
            }
        }
        if !self.store.tampered().is_empty() {
            let names: Vec<_> = self.store.tampered().iter().map(|h| h.title()).collect();
            self.warn = format!(
                "state.json was edited by hand. Discarded: {}. Start the counter again.",
                names.join(", ")
            );
        }
        self.touch();
        self.screen = if self.tz_name.is_empty() { Screen::Zones } else { self.home() };
    }

    /// The first screen after the time zone is known.
    fn home(&mut self) -> Screen {
        let first = self.tracked().next();
        match first {
            Some(h) => {
                self.active = h;
                Screen::Dashboard
            }
            None => Screen::Habits,
        }
    }

    /// Fills the picker: the zone detected online first (the default), then the
    /// system zone, then every known zone, then manual entry.
    fn fill_zones(&mut self, online: Option<String>) {
        let system = tz::detect();
        let mut names: Vec<(String, &'static str)> = vec![];
        match online {
            Some(z) if z == system => names.push((z, "detected online, same as system")),
            Some(z) => names.extend([(z, "detected online"), (system, "system")]),
            None => names.push((system, "system")),
        }
        for z in tz::all() {
            if !names.iter().take(2).any(|(n, _)| *n == z) {
                names.push((z, ""));
            }
        }
        let mut zones: Vec<Zone> = names
            .into_iter()
            .filter_map(|(name, tag)| {
                let offset = tz::load(&name)?.to_offset(self.now).seconds();
                let sign = if offset < 0 { '-' } else { '+' };
                let (h, m) = (offset.abs() / 3600, offset.abs() % 3600 / 60);
                Some(Zone { name: Some(name), tag, offset: format!("UTC{sign}{h:02}:{m:02}") })
            })
            .collect();
        self.tz_default = zones[0].name.clone().unwrap_or_default();
        zones.push(Zone { name: None, tag: "", offset: String::new() });
        self.zones = ZoneList::new(zones);
    }

    fn tick(&mut self) -> Cmd {
        self.frame = self.frame.wrapping_add(1);
        if !self.synced {
            if !self.syncing && Instant::now() >= self.retry_at {
                self.syncing = true;
                return Cmd::Sync;
            }
            return Cmd::None;
        }
        self.now = self.trusted_now();
        if self.now.duration_since(self.last_save).as_secs().abs() >= SAVE_EVERY {
            self.touch();
            self.sync_log();
        }
        if self.overlays_allowed() {
            self.check_finale();
        }
        let since = self.last_sync_try.elapsed();
        let due = since >= RESYNC_EVERY || self.offline || self.clock.needs_resync();
        if !self.syncing && since >= RESYNC_MIN && due {
            self.syncing = true;
            return Cmd::Sync;
        }
        if let Some(remote) = &mut self.remote
            && !remote.busy
            && Instant::now() >= remote.due
        {
            (remote.busy, remote.dirty) = (true, false);
            return Cmd::Exchange;
        }
        Cmd::None
    }

    fn save(&mut self, f: impl FnOnce(&mut crate::store::State)) {
        self.save_err = error_text(self.store.update(f));
        if let Some(remote) = &mut self.remote {
            (remote.dirty, remote.due) = (true, Instant::now());
        }
    }

    fn habit(&self, h: Habit) -> Option<&HabitState> {
        self.store.state().habit(h)
    }

    /// Habits being tracked, in display order.
    fn tracked(&self) -> impl Iterator<Item = Habit> + '_ {
        Habit::ALL.into_iter().filter(|h| self.habit(*h).is_some())
    }

    /// Earned badges and how many of them the user has already seen.
    fn badges(&self, h: Habit) -> (usize, usize) {
        self.habit(h).map_or((0, 0), |s| {
            let seen = usize::try_from(s.acknowledged).unwrap_or(0);
            (achievements::unlocked(s.elapsed(self.now)), seen)
        })
    }

    /// The oldest earned badge the user has not seen yet.
    fn popup(&self) -> Option<(Habit, usize)> {
        self.tracked().find_map(|h| {
            let (earned, seen) = self.badges(h);
            (seen < earned).then_some((h, seen))
        })
    }

    fn pending_count(&self) -> usize {
        self.tracked().map(|h| self.badges(h)).map(|(earned, seen)| earned.saturating_sub(seen)).sum()
    }

    /// Opens the final modal for a habit that really reached the last badge (by
    /// network time, not by counters in the file) and has not seen the
    /// congratulation yet. Only then is the message unsealed.
    fn check_finale(&mut self) {
        let last = achievements::ALL.len();
        if self.finale.is_some() {
            return;
        }
        let done = self.tracked().find(|h| {
            let (earned, seen) = self.badges(*h);
            earned >= last && seen >= last && self.habit(*h).is_some_and(|s| !s.final_shown)
        });
        self.finale = done;
        if self.finale.is_some() {
            self.final_text = if self.demo {
                "This is a demo, so the real message stays sealed.\nIt opens only at the end of a real 2048-day journey.".into()
            } else {
                (self.final_message)().unwrap_or_else(|e| {
                    format!("This build cannot open the sealed message ({e}).\nOfficial releases reveal it.")
                })
            };
        }
    }

    fn overlays_allowed(&self) -> bool {
        matches!(self.screen, Screen::Dashboard | Screen::Gallery)
    }

    /// Records the start and the earned badges of every running counter. Known
    /// events are skipped, so this also fills in badges earned while the app was
    /// closed and counters started before the log existed.
    fn sync_log(&mut self) {
        let mut events = vec![];
        for h in self.tracked() {
            let Some(s) = self.habit(h) else { continue };
            events.push(Event::new(s.started_at, h.id(), EventKind::Start));
            for a in &achievements::ALL[..self.badges(h).0] {
                events.push(Event::badge(s.started_at + a.threshold(), h.id(), a.name));
            }
        }
        self.log_err = error_text(self.store.log.record(events));
    }

    // ---------- keys ----------

    fn key(&mut self, k: &str) -> Cmd {
        if k == "ctrl+c" {
            return Cmd::Quit;
        }
        if let Some(h) = self.finale {
            return self.key_finale(k, h);
        }
        if self.overlays_allowed()
            && let Some((h, badge)) = self.popup()
        {
            return self.key_popup(k, h, badge);
        }
        // While text is being typed, "q" is a letter.
        let typing = match self.screen {
            Screen::ZoneInput => true,
            Screen::Zones => self.zones.filter() == Filter::Typing,
            _ => false,
        };
        if k == "q" && !typing {
            return Cmd::Quit;
        }
        match self.screen {
            Screen::Sync => return self.key_sync(k),
            Screen::Zones => self.key_zones(k),
            Screen::ZoneInput => self.key_zone_input(k),
            Screen::Habits => self.key_habits(k),
            Screen::ConfirmStart | Screen::ConfirmRelapse => self.key_confirm(k),
            Screen::Dashboard => return self.key_dashboard(k),
            Screen::Gallery => self.key_gallery(k),
        }
        Cmd::None
    }

    fn key_sync(&mut self, k: &str) -> Cmd {
        match k {
            "r" if !self.syncing => {
                self.syncing = true;
                Cmd::Sync
            }
            "esc" => Cmd::Quit,
            _ => Cmd::None,
        }
    }

    fn key_finale(&mut self, k: &str, h: Habit) -> Cmd {
        match k {
            // A message that does not fit is not readable yet, so it must not
            // count as seen.
            "enter" | "esc" | " " if self.view_finale(h).is_some() => {
                self.save(|s| {
                    if let Some(hs) = s.habit_mut(h) {
                        hs.final_shown = true;
                    }
                });
                self.finale = None;
                self.final_text.clear();
            }
            "q" => return Cmd::Quit,
            _ => {}
        }
        Cmd::None
    }

    fn key_popup(&mut self, k: &str, h: Habit, badge: usize) -> Cmd {
        match k {
            "enter" | " " => self.save(|s| {
                if let Some(hs) = s.habit_mut(h) {
                    hs.acknowledged = badge as i64 + 1;
                }
            }),
            // Accept every pending badge at once, e.g. after a long absence.
            "s" => {
                let now = self.now;
                self.save(|s| {
                    for hs in s.habits.values_mut() {
                        let earned = achievements::unlocked(hs.elapsed(now)) as i64;
                        hs.acknowledged = hs.acknowledged.max(earned);
                    }
                });
            }
            "q" => return Cmd::Quit,
            _ => return Cmd::None,
        }
        self.active = h;
        self.check_finale();
        Cmd::None
    }

    fn key_zones(&mut self, k: &str) {
        match (k, self.zones.filter()) {
            ("enter", Filter::Off | Filter::Applied) => match self.zones.selected() {
                Some(Zone { name: Some(name), .. }) => {
                    let name = name.clone();
                    self.set_tz(&name);
                }
                Some(_) => {
                    self.tz_err.clear();
                    self.tz_input.clear();
                    self.screen = Screen::ZoneInput;
                }
                None => {}
            },
            ("esc", Filter::Off) => {
                if let Some(back) = self.back {
                    self.screen = back;
                }
            }
            _ => {
                let h = self.zone_list_height();
                self.zones.key(k, h);
            }
        }
    }

    fn key_zone_input(&mut self, k: &str) {
        match k {
            "enter" => {
                let typed = self.tz_input.value().trim().to_string();
                let name = if typed.is_empty() { self.tz_default.clone() } else { typed };
                self.set_tz(&name);
            }
            "esc" => {
                self.tz_err.clear();
                self.screen = Screen::Zones;
            }
            _ => {
                if self.tz_input.key(k) {
                    self.tz_err.clear();
                }
            }
        }
    }

    fn set_tz(&mut self, name: &str) {
        let Some(tz) = tz::load(name) else {
            self.tz_err = format!("Unknown time zone {name:?}");
            return;
        };
        self.tz_err.clear();
        // Typed names may differ in case; store the official spelling.
        self.tz_name = tz.iana_name().filter(|_| name != tz::LOCAL_NAME).unwrap_or(name).to_string();
        self.tz = tz;
        let name = self.tz_name.clone();
        self.save(|s| s.timezone = name);
        self.screen = match self.back {
            Some(back) => back,
            None => self.home(),
        };
    }

    fn open_zones(&mut self) {
        self.back = Some(self.screen);
        self.zones.select(&self.tz_name);
        self.screen = Screen::Zones;
    }

    fn key_habits(&mut self, k: &str) {
        let (n, cols) = (Habit::ALL.len(), self.habit_cols());
        let cur = self.habit_cursor;
        match k {
            "left" | "h" | "shift+tab" => self.habit_cursor = step(cur, n, true),
            "right" | "l" | "tab" => self.habit_cursor = step(cur, n, false),
            "up" | "k" if cols == 1 => self.habit_cursor = step(cur, n, true),
            "down" | "j" if cols == 1 => self.habit_cursor = step(cur, n, false),
            "up" | "k" if cur >= cols => self.habit_cursor -= cols,
            "down" | "j" if cur + cols < n => self.habit_cursor += cols,
            "enter" => {
                self.flash.clear();
                let h = Habit::ALL[cur];
                if self.habit(h).is_some() {
                    self.active = h;
                    self.screen = Screen::Dashboard;
                } else {
                    self.ask_start(h);
                }
            }
            "esc" if self.tracked().next().is_some() => {
                self.flash.clear();
                self.screen = Screen::Dashboard;
            }
            "t" => self.open_zones(),
            _ => {}
        }
    }

    fn ask_start(&mut self, h: Habit) {
        self.pending = h;
        self.yes = true;
        self.start_from = self.screen;
        self.screen = Screen::ConfirmStart;
    }

    fn key_confirm(&mut self, k: &str) {
        match k {
            "left" | "right" | "h" | "l" | "tab" | "shift+tab" => {
                self.yes = !self.yes;
                return;
            }
            "y" => self.yes = true,
            "n" | "esc" => self.yes = false,
            "enter" => {}
            _ => return,
        }
        match (self.screen, self.yes) {
            (Screen::ConfirmStart, false) => self.screen = self.start_from,
            (Screen::ConfirmStart, true) => {
                let h = self.pending;
                let now = self.event_time(h);
                self.save(|s| {
                    s.habits.insert(h.id().into(), HabitState::started(now));
                });
                self.sync_log();
                self.active = h;
                self.notice.clear();
                self.screen = Screen::Dashboard;
            }
            (_, true) => self.relapse(),
            (_, false) => self.screen = Screen::Dashboard,
        }
    }

    /// The time for a new event. Network time may step back a little between two
    /// syncs, but the order of events must stay as they happened.
    fn event_time(&self, h: Habit) -> Timestamp {
        self.store.log.events(h).last().map_or(self.now, |e| self.now.max(e.time + Duration::from_nanos(1)))
    }

    /// Wipes the habit completely: timer, badges, everything. Nothing is carried
    /// over except the event log; the counter starts again from scratch.
    fn relapse(&mut self) {
        let h = self.active;
        self.sync_log(); // badges earned in the last seconds belong before the relapse
        let now = self.event_time(h);
        let lasted = self.habit(h).map(|s| s.elapsed(now)).unwrap_or_default();
        self.save(|s| {
            s.habits.remove(h.id());
        });
        self.log_err = error_text(self.store.log.record([
            Event::new(now, h.id(), EventKind::Relapse),
            Event::reset(now, h.id(), lasted),
        ]));
        self.habit_cursor = Habit::ALL.iter().position(|x| *x == h).unwrap_or(0);
        self.notice.clear();
        self.flash = format!(
            "{} counter wiped: zero time, zero badges. Start again when you're ready.",
            h.title()
        );
        self.screen = Screen::Habits;
    }

    /// Tabs cover every habit, tracked or not; an untracked tab offers to start
    /// its counter.
    fn key_dashboard(&mut self, k: &str) -> Cmd {
        let cur = Habit::ALL.iter().position(|h| *h == self.active).unwrap_or(0);
        let tracked = self.habit(self.active).is_some();
        match k {
            "tab" | "right" | "l" => self.active = Habit::ALL[step(cur, Habit::ALL.len(), false)],
            "shift+tab" | "left" | "h" => self.active = Habit::ALL[step(cur, Habit::ALL.len(), true)],
            "enter" if !tracked => self.ask_start(self.active),
            "a" | "g" if tracked => {
                self.gallery_cursor = self.badges(self.active).0.min(achievements::ALL.len() - 1);
                self.screen = Screen::Gallery;
            }
            "t" => self.open_zones(),
            "r" if tracked => {
                self.yes = false;
                self.screen = Screen::ConfirmRelapse;
            }
            "esc" => return Cmd::Quit,
            _ => {}
        }
        Cmd::None
    }

    fn key_gallery(&mut self, k: &str) {
        let (n, cols) = (achievements::ALL.len(), self.gallery_cols());
        let cur = self.gallery_cursor;
        match k {
            "left" | "h" | "shift+tab" => self.gallery_cursor = step(cur, n, true),
            "right" | "l" | "tab" => self.gallery_cursor = step(cur, n, false),
            "up" | "k" if cur >= cols => self.gallery_cursor -= cols,
            "down" | "j" if cur + cols < n => self.gallery_cursor += cols,
            "home" => self.gallery_cursor = 0,
            "end" => self.gallery_cursor = n - 1,
            "esc" | "a" | "g" | "backspace" => self.screen = Screen::Dashboard,
            _ => {}
        }
    }
}

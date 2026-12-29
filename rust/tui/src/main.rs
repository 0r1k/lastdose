//! LastDose is a TUI counter of time spent free from a bad habit.

use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::{self, ExitCode};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::channel;
use std::sync::{Arc, LazyLock};
use std::time::Instant;
use std::{env, fs, thread};

use jiff::SignedDuration;
use lastdose::netclock::{self, Clock};
use lastdose::store::{self, Habit, HabitState, Store};
use lastdose::sync::{self, Code, Request};
use lastdose::ui::{Cmd, Colors, FRAME_EVERY, Model, Msg, Options};
use lastdose::{assets, tz};
use ratatui::DefaultTerminal;
use ratatui::crossterm::event::{self, Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers};

const USAGE: &str = "LastDose counts the time spent free from a bad habit.

Usage: lastdose [-data FILE] [-demo AGE | -connect | -disconnect]

  -data FILE  state file (default: lastdose/state.json in the config directory)
  -demo AGE   try the app on a throwaway state with a habit already this old,
              e.g. -demo 100h
  -connect    ask for a sync code and keep the counters in sync with a server
  -disconnect stop syncing; the counters stay on this device";

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            let _ = writeln!(io::stderr(), "lastdose: {e}");
            ExitCode::FAILURE
        }
    }
}

#[derive(Default)]
struct Args {
    data: Option<PathBuf>,
    demo: Option<SignedDuration>,
    connect: bool,
    disconnect: bool,
    help: bool,
}

/// Accepts `-flag value` and `-flag=value`, with one or two dashes.
fn parse_args(args: impl IntoIterator<Item = String>) -> Result<Args, String> {
    let mut out = Args::default();
    let mut args = args.into_iter();
    while let Some(arg) = args.next() {
        let flag = arg.trim_start_matches('-');
        if flag == arg {
            return Err(format!("unexpected argument {arg:?}, see -help"));
        }
        let (name, inline) = match flag.split_once('=') {
            Some((n, v)) => (n, Some(v.to_string())),
            None => (flag, None),
        };
        let mut value = || inline.clone().or_else(|| args.next()).ok_or(format!("-{name} needs a value"));
        match name {
            "data" => out.data = Some(value()?.into()),
            "demo" => {
                let v = value()?;
                let age = v.parse::<SignedDuration>().ok().filter(|d| d.is_positive());
                out.demo = Some(age.ok_or(format!("-demo: invalid duration {v:?}, want e.g. 100h"))?);
            }
            "connect" => out.connect = true,
            "disconnect" => out.disconnect = true,
            "h" | "help" => out.help = true,
            _ => return Err(format!("unknown flag -{name}, see -help")),
        }
    }
    Ok(out)
}

/// A temporary directory that is deleted at the end.
struct TempDir(PathBuf);

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn run() -> Result<(), String> {
    let args = parse_args(env::args().skip(1))?;
    if args.help {
        println!("{USAGE}");
        return Ok(());
    }
    let clock = Arc::new(Clock::new(netclock::default_sources()));
    let mut _demo_dir = None;
    let path = match (args.demo, args.data) {
        (Some(age), _) => {
            let dir = env::temp_dir().join(format!("lastdose-demo-{}", process::id()));
            fs::create_dir(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
            let path = dir.join("state.json");
            _demo_dir = Some(TempDir(dir));
            fill_demo(&path, &clock, age)?;
            path
        }
        (None, Some(path)) => path,
        (None, None) => store::default_path()?,
    };

    let code_path = sync::code_path(&path);
    if args.connect {
        return connect(&code_path);
    }
    if args.disconnect {
        return match fs::remove_file(&code_path) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => Err(format!("{}: {e}", code_path.display())),
            _ => {
                println!("Syncing is off.");
                Ok(())
            }
        };
    }
    // The demo directory never has a code, so a demo is never synced.
    let code = Code::load(&code_path)?;

    let mut model = Model::new(Options {
        store: Store::open(&path, assets::key())?,
        clock,
        lookup_tz: Arc::new(tz::online),
        final_message: Box::new(assets::final_message),
        exchange: code.map(sync::http),
        demo: args.demo.is_some(),
    });
    let stop = stop_signals().map_err(|e| e.to_string())?;
    let mut terminal = ratatui::try_init().map_err(|e| format!("cannot use this terminal: {e}"))?;
    let result = event_loop(&mut terminal, &mut model, &stop);
    // Save before touching the terminal again: it may be gone already.
    model.touch();
    if ratatui::try_restore().is_err() {
        // The terminal is gone, and dropping it would try to print about that.
        std::mem::forget(terminal);
    }
    match result {
        Err(e) if !stop.load(Ordering::Relaxed) => Err(e.to_string()),
        _ => Ok(()),
    }
}

/// Reads a sync code from the terminal, so that it stays out of the shell
/// history, and saves it if the server accepts it.
fn connect(path: &Path) -> Result<(), String> {
    println!("Paste the sync code (https://host/path#token) and press Enter:");
    let mut line = String::new();
    io::stdin().read_line(&mut line).map_err(|e| e.to_string())?;
    let code = Code::parse(&line)?;
    sync::http(code.clone())(Request::Poll { server_id: String::new(), revision: 0 })?;
    code.save(path).map_err(|e| format!("{}: {e}", path.display()))?;
    println!("Connected. The counters sync the next time LastDose starts.");
    Ok(())
}

/// Creates a state with smoking quit `age` ago, so badges and animations can be
/// explored without touching the real progress.
fn fill_demo(path: &Path, clock: &Clock, age: SignedDuration) -> Result<(), String> {
    clock.sync()?;
    let now = clock.now().ok_or("the clock is not synced")?;
    let start = now.checked_sub(age).map_err(|e| format!("-demo: {e}"))?;
    let mut store = Store::open(path, assets::key())?;
    store
        .update(|s| {
            s.timezone = tz::detect();
            s.habits.insert(Habit::Smoking.id().into(), HabitState::started(start));
        })
        .map_err(|e| e.to_string())
}

/// Set when the terminal closes or the process is asked to stop.
fn stop_signals() -> io::Result<Arc<AtomicBool>> {
    let stop = Arc::new(AtomicBool::new(false));
    #[cfg(unix)]
    {
        use signal_hook::consts::{SIGHUP, SIGINT, SIGQUIT, SIGTERM};
        for signal in [SIGHUP, SIGINT, SIGQUIT, SIGTERM] {
            signal_hook::flag::register(signal, stop.clone())?;
        }
    }
    Ok(stop)
}

/// What the threads around the event loop send to it.
enum Input {
    Terminal(Event),
    Done(Msg<'static>),
}

fn event_loop(terminal: &mut DefaultTerminal, model: &mut Model, stop: &AtomicBool) -> io::Result<()> {
    static COLORS: LazyLock<Colors> = LazyLock::new(Colors::detect);
    let (tx, rx) = channel();
    let start_sync = |model: &Model| {
        let (job, tx) = (model.sync_job(), tx.clone());
        thread::spawn(move || tx.send(Input::Done(Msg::Synced(job()))));
    };
    // A read from a closed terminal may never return, so it gets its own thread:
    // the loop must still see the stop signal and save.
    let keys = tx.clone();
    thread::spawn(move || {
        while let Ok(e) = event::read() {
            if keys.send(Input::Terminal(e)).is_err() {
                break;
            }
        }
    });

    let size = terminal.size()?;
    let _ = model.update(Msg::Resize(size.width.into(), size.height.into()));
    start_sync(model);
    let mut next_tick = Instant::now();
    while !stop.load(Ordering::Relaxed) {
        terminal.draw(|f| model.draw(f, *COLORS))?;

        let cmd = match rx.recv_timeout(next_tick.saturating_duration_since(Instant::now())) {
            Ok(Input::Terminal(Event::Key(k))) if k.kind != KeyEventKind::Release => match key_name(k) {
                Some(name) => model.update(Msg::Key(&name)),
                None => Cmd::None,
            },
            Ok(Input::Terminal(Event::Resize(w, h))) => model.update(Msg::Resize(w.into(), h.into())),
            Ok(Input::Terminal(_)) => Cmd::None,
            Ok(Input::Done(msg)) => model.update(msg),
            Err(_) => {
                next_tick = Instant::now() + FRAME_EVERY;
                model.update(Msg::Tick)
            }
        };
        match cmd {
            Cmd::None => {}
            Cmd::Sync => start_sync(model),
            Cmd::Exchange => {
                if let Some(job) = model.exchange_job() {
                    let tx = tx.clone();
                    thread::spawn(move || tx.send(Input::Done(Msg::Exchanged(job()))));
                }
            }
            Cmd::Quit => break,
        }
    }
    Ok(())
}

fn key_name(k: KeyEvent) -> Option<String> {
    let name = match k.code {
        KeyCode::Char(c) => {
            let ctrl = k.modifiers.contains(KeyModifiers::CONTROL);
            let alt = k.modifiers.contains(KeyModifiers::ALT);
            return Some(match (ctrl, alt) {
                (true, _) => format!("ctrl+{c}"),
                (_, true) => format!("alt+{c}"),
                _ => c.to_string(),
            });
        }
        KeyCode::Enter => "enter",
        KeyCode::Esc => "esc",
        KeyCode::Tab => "tab",
        KeyCode::BackTab => "shift+tab",
        KeyCode::Backspace => "backspace",
        KeyCode::Delete => "delete",
        KeyCode::Up => "up",
        KeyCode::Down => "down",
        KeyCode::Left => "left",
        KeyCode::Right => "right",
        KeyCode::Home => "home",
        KeyCode::End => "end",
        KeyCode::PageUp => "pgup",
        KeyCode::PageDown => "pgdown",
        _ => return None,
    };
    Some(name.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(args: &[&str]) -> Result<Args, String> {
        parse_args(args.iter().map(|s| s.to_string()))
    }

    #[test]
    fn flags() {
        let a = parse(&["-data", "x.json", "--demo=1h30m"]).unwrap();
        assert_eq!(a.data, Some("x.json".into()));
        assert_eq!(a.demo, Some(SignedDuration::from_mins(90)));
        assert_eq!(parse(&["-demo", "100h"]).unwrap().demo, Some(SignedDuration::from_hours(100)));
        assert!(parse(&["-help"]).unwrap().help);
        for bad in [&["-demo", "soon"][..], &["-demo", "-5h"], &["-data"], &["-x"], &["x"]] {
            assert!(parse(bad).is_err(), "{bad:?}");
        }
    }
}

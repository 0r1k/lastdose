//! The merged history in one JSON file.

use std::fs::{self, File};
use std::hash::{BuildHasher, RandomState};
use std::io::{self, ErrorKind, Write};
use std::path::{Path, PathBuf};

use jiff::{SignedDuration, Timestamp};
use lastdose_core::{EventKind, History};
use serde::{Deserialize, Serialize};

/// Far above what a person can produce.
const MAX_EVENTS: usize = 20_000;

#[derive(Clone, Serialize, Deserialize)]
pub struct Data {
    pub server_id: String,
    pub revision: u64,
    pub history: History,
}

pub struct Store {
    path: PathBuf,
    data: Data,
}

impl Store {
    /// A damaged file is an error: starting empty would hide the loss.
    pub fn open(path: &Path) -> io::Result<Self> {
        let data = match fs::read(path) {
            Ok(b) => serde_json::from_slice(&b)?,
            Err(e) if e.kind() == ErrorKind::NotFound => {
                let id = RandomState::new().hash_one(Timestamp::now().as_nanosecond());
                Data { server_id: format!("{id:016x}"), revision: 0, history: History::default() }
            }
            Err(e) => return Err(e),
        };
        let mut store = Self { path: path.into(), data };
        // Also proves at startup that the directory is writable.
        store.save(store.data.clone())?;
        Ok(store)
    }

    pub fn data(&self) -> &Data {
        &self.data
    }

    /// Merges what a client sent and saves it before reporting success.
    pub fn merge(&mut self, sent: History) -> io::Result<()> {
        let mut data = self.data.clone();
        if data.history.merge(sent) {
            data.revision += 1;
            self.save(data)?;
        }
        Ok(())
    }

    fn save(&mut self, data: Data) -> io::Result<()> {
        // Write-then-rename so a crash mid-write never corrupts the file.
        let tmp = self.path.with_extension("tmp");
        let mut f = File::create(&tmp)?;
        f.write_all(&serde_json::to_vec(&data)?)?;
        f.sync_all()?;
        fs::rename(&tmp, &self.path)?;
        self.data = data;
        Ok(())
    }
}

/// Refuses data that would spoil the history on every device. An event from the
/// future would beat all later ones, so a wrong clock must not get through.
pub fn check(sent: &History, now: Timestamp) -> Result<(), String> {
    if sent.events.len() > MAX_EVENTS || sent.acks.len() > MAX_EVENTS {
        return Err("too many events".into());
    }
    let latest = now + SignedDuration::from_mins(2);
    let earliest: Timestamp = "2020-01-01T00:00:00Z".parse().expect("valid constant");
    let habit_ok = |h: &str| {
        (1..=32).contains(&h.len()) && h.bytes().all(|b| b.is_ascii_lowercase() || b == b'_')
    };
    for e in &sent.events {
        if !(earliest..=latest).contains(&e.time) {
            return Err(format!("event time {} is out of range, now is {now}", e.time));
        }
        if !habit_ok(&e.habit) || e.kind == EventKind::Badge || !e.badge.is_empty() || e.lasted_ns < 0 {
            return Err("malformed event".into());
        }
    }
    let bad_ack = |a: &lastdose_core::Ack| !habit_ok(&a.habit) || a.badges > 100 || a.start > latest;
    if sent.acks.iter().any(bad_ack) {
        return Err("malformed ack".into());
    }
    Ok(())
}

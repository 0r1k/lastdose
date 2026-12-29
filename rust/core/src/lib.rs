//! The event history shared by LastDose clients and the sync server.
//!
//! Devices exchange sets of events. A merge is the union of two sets, so it
//! gives the same result in any order and nothing recorded offline is lost. The
//! counters are not sent: every device derives them from the events.

use std::collections::{BTreeMap, HashSet};

use jiff::{SignedDuration, Timestamp};
use serde::{Deserialize, Serialize};

/// What happened to a habit. The order decides between events of one moment.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum EventKind {
    /// A badge was earned. Derived from the others and never synced.
    Badge,
    /// The user reported a relapse.
    Relapse,
    /// The counter and badges were wiped.
    Reset,
    /// The counter was started.
    Start,
}

/// One line of the event history.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Event {
    pub time: Timestamp,
    /// Habit id, such as "smoking".
    pub habit: String,
    pub kind: EventKind,
    /// The badge name, for [`EventKind::Badge`].
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub badge: String,
    /// How long the wiped counter ran, for [`EventKind::Reset`].
    #[serde(default, skip_serializing_if = "is_zero")]
    pub lasted_ns: i64,
}

fn is_zero(n: &i64) -> bool {
    *n == 0
}

/// Events with equal ids are the same event.
pub type EventId = (Timestamp, String, EventKind, String);

impl Event {
    pub fn new(time: Timestamp, habit: &str, kind: EventKind) -> Self {
        Self { time, habit: habit.into(), kind, badge: String::new(), lasted_ns: 0 }
    }

    pub fn badge(time: Timestamp, habit: &str, name: &str) -> Self {
        Self { badge: name.into(), ..Self::new(time, habit, EventKind::Badge) }
    }

    pub fn reset(time: Timestamp, habit: &str, lasted: SignedDuration) -> Self {
        let lasted_ns = lasted.as_nanos().try_into().unwrap_or(i64::MAX);
        Self { lasted_ns, ..Self::new(time, habit, EventKind::Reset) }
    }

    pub fn lasted(&self) -> SignedDuration {
        SignedDuration::from_nanos(self.lasted_ns)
    }

    pub fn id(&self) -> EventId {
        (self.time, self.habit.clone(), self.kind, self.badge.clone())
    }
}

/// A period of counting; `end` is `None` while the counter runs.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Run {
    pub start: Timestamp,
    pub end: Option<Timestamp>,
}

/// The runs of one habit, oldest first. A start while the counter already runs
/// changes nothing: if two devices started it apart, the earlier start is true.
pub fn runs<'a>(events: impl IntoIterator<Item = &'a Event>) -> Vec<Run> {
    let mut events: Vec<&Event> = events.into_iter().collect();
    events.sort_by_key(|e| (e.time, e.kind));
    let mut runs: Vec<Run> = vec![];
    for e in events {
        let running = runs.last_mut().filter(|r| r.end.is_none());
        match (e.kind, running) {
            (EventKind::Start, None) => runs.push(Run { start: e.time, end: None }),
            (EventKind::Reset, Some(run)) => run.end = Some(e.time),
            _ => {}
        }
    }
    runs
}

/// How many badge popups were accepted in the run that began at `start`.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Ack {
    pub habit: String,
    pub start: Timestamp,
    pub badges: u32,
}

/// Everything devices share.
#[derive(Clone, PartialEq, Debug, Default, Serialize, Deserialize)]
pub struct History {
    pub events: Vec<Event>,
    #[serde(default)]
    pub acks: Vec<Ack>,
}

impl History {
    /// Adds what `other` knows; true if that changed anything. The result is
    /// sorted, so equal histories look equal.
    pub fn merge(&mut self, other: History) -> bool {
        let mut seen: HashSet<EventId> = self.events.iter().map(Event::id).collect();
        let before = self.events.len();
        self.events.extend(other.events.into_iter().filter(|e| seen.insert(e.id())));
        let mut changed = self.events.len() != before;
        self.events.sort_by(|a, b| (a.time, a.kind, &a.habit).cmp(&(b.time, b.kind, &b.habit)));

        let mut acks: BTreeMap<(String, Timestamp), u32> =
            self.acks.drain(..).map(|a| ((a.habit, a.start), a.badges)).collect();
        for a in other.acks {
            let badges = acks.entry((a.habit, a.start)).or_insert(0);
            if a.badges > *badges {
                *badges = a.badges;
                changed = true;
            }
        }
        self.acks =
            acks.into_iter().map(|((habit, start), badges)| Ack { habit, start, badges }).collect();
        changed
    }
}

/// The server's answer to every request.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Reply {
    /// Changes when the server lost its data; clients then send theirs again.
    pub server_id: String,
    /// Grows with every change.
    pub revision: u64,
    /// The server's clock.
    pub now: Timestamp,
    /// Absent when the client is up to date.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub history: Option<History>,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(hour: i64) -> Timestamp {
        Timestamp::from_second(1_800_000_000 + hour * 3600).unwrap()
    }

    fn ev(hour: i64, kind: EventKind) -> Event {
        Event::new(at(hour), "smoking", kind)
    }

    use EventKind::*;

    #[test]
    fn runs_from_events_in_any_order() {
        // Relapse and restart can share one moment.
        let events = [ev(9, Start), ev(5, Start), ev(5, Reset), ev(5, Relapse), ev(0, Start), ev(3, Start)];
        let want = [Run { start: at(0), end: Some(at(5)) }, Run { start: at(5), end: None }];
        assert_eq!(runs(&events), want);
        assert_eq!(runs(&[ev(1, Reset)]), []);
    }

    #[test]
    fn merge_is_a_union_in_any_order() {
        let ack = |badges| Ack { habit: "smoking".into(), start: at(0), badges };
        let a = History { events: vec![ev(0, Start), ev(5, Reset)], acks: vec![ack(1)] };
        let b = History { events: vec![ev(7, Start), ev(0, Start)], acks: vec![ack(3)] };
        let (mut ab, mut ba) = (a.clone(), b.clone());
        assert!(ab.merge(b.clone()) && ba.merge(a.clone()));
        assert_eq!(ab, ba);
        assert_eq!((ab.events.len(), ab.acks[0].badges), (3, 3));
        assert!(!ab.merge(a) && !ab.merge(b), "merging again changes nothing");
    }

    #[test]
    fn wire_format() {
        let json = r#"{"time":"2026-12-25T02:15:43.5Z","habit":"bad_food","kind":"reset","lasted_ns":5}"#;
        let e: Event = serde_json::from_str(json).unwrap();
        assert_eq!(serde_json::to_string(&e).unwrap(), json);
    }
}

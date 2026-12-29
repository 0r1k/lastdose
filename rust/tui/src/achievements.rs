//! The ladder of badges.

use jiff::SignedDuration;

pub struct Achievement {
    pub index: usize,
    pub name: &'static str,
    pub motto: &'static str,
}

impl Achievement {
    /// Clean time needed: 24 hours for the first badge, then each step doubles.
    pub const fn threshold(&self) -> SignedDuration {
        SignedDuration::from_hours(24 << self.index)
    }
}

const fn a(index: usize, name: &'static str, motto: &'static str) -> Achievement {
    Achievement { index, name, motto }
}

/// The full ladder. The last step is 2048 days (~5.6 years).
pub static ALL: [Achievement; 12] = [
    a(0, "Day One", "Not one day. Day one."),
    a(1, "Second Wind", "The hardest step is the one you take again."),
    a(2, "Through the Fog", "Clarity is not given. It is earned, hour by hour."),
    a(3, "Forged in Silence", "Discipline is quiet. Its results are loud."),
    a(4, "Master of Mornings", "Every morning is a vote for who you are becoming."),
    a(5, "One Moon Clean", "A full cycle of the moon. A full cycle of you."),
    a(6, "Roots Run Deep", "What grows slowly stands strong."),
    a(7, "The Quiet Strength", "Strength is not loud. It is steady."),
    a(8, "New Default", "It is no longer a fight. It is simply who you are."),
    a(9, "The Stranger I Was", "You barely remember the one who needed it."),
    a(10, "The Long Road Home", "Miles behind you. Home ahead."),
    a(11, "Last Dose", "The last one was the last one. Forever."),
];

/// How many achievements are reached after `elapsed`.
pub fn unlocked(elapsed: SignedDuration) -> usize {
    ALL.iter().filter(|a| elapsed >= a.threshold()).count()
}

/// The next locked achievement, if any.
pub fn next(elapsed: SignedDuration) -> Option<&'static Achievement> {
    ALL.get(unlocked(elapsed))
}

/// Progress from the previous milestone to the next one, 0 to 1.
pub fn progress(elapsed: SignedDuration) -> f64 {
    let n = unlocked(elapsed);
    let Some(next) = ALL.get(n) else { return 1.0 };
    let from = match n {
        0 => SignedDuration::ZERO,
        _ => ALL[n - 1].threshold(),
    };
    ((elapsed - from).as_secs_f64() / (next.threshold() - from).as_secs_f64()).max(0.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ladder_doubles_and_covers_five_years() {
        assert_eq!(ALL[0].threshold(), SignedDuration::from_hours(24));
        for (i, pair) in ALL.windows(2).enumerate() {
            assert_eq!(pair[1].threshold(), pair[0].threshold() * 2);
            assert_eq!(pair[1].index, i + 1);
        }
        assert!(ALL[11].threshold() >= SignedDuration::from_hours(5 * 1461 * 6));
    }

    #[test]
    fn unlocked_and_progress() {
        let h = SignedDuration::from_hours;
        for (elapsed, want) in [
            (h(0), 0),
            (h(24) - SignedDuration::from_secs(1), 0),
            (h(24), 1),
            (h(96), 3),
            (h(100_000), ALL.len()),
        ] {
            assert_eq!(unlocked(elapsed), want, "{elapsed}");
        }
        assert_eq!(progress(h(36)), 0.5);
        assert!(next(h(100_000)).is_none());
    }
}

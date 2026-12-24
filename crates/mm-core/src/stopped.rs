//! Shares that no longer trade: taken over, renamed, taken off the exchange, or halted for long.
//! Without a mark their last price looks like any other.

use serde::{Deserialize, Serialize};

const DAY: i64 = 86_400;
/// Yahoo must have said no for this long: one bad answer proves nothing.
const SURE: i64 = DAY;
/// Longer than any market's holidays; China's and Vietnam's new year come close to eleven days.
const QUIET: i64 = 14 * DAY;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Stopped {
    /// Never had a price: most likely a wrong ticker.
    Unknown,
    /// Had one, and Yahoo no longer knows it.
    Gone,
    /// Still listed, but without a trade for weeks.
    Quiet,
}

impl Stopped {
    /// Whether asking for its price is a waste of time.
    pub fn not_listed(self) -> bool {
        self != Stopped::Quiet
    }
}

/// `traded` is when its last price is from, `no_since` when Yahoo first said that it has no such
/// share, with no other answer since.
pub fn check(traded: Option<i64>, no_since: Option<i64>, now: i64) -> Option<Stopped> {
    match (traded, no_since) {
        (None, Some(_)) => Some(Stopped::Unknown),
        (Some(_), Some(since)) if now - since >= SURE => Some(Stopped::Gone),
        (Some(t), _) if now - t > QUIET => Some(Stopped::Quiet),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_stopped_share_is_told_from_a_bad_moment() {
        let now = 1_000 * DAY;
        assert_eq!(check(Some(now - 60), None, now), None);
        assert_eq!(check(Some(now - 3 * DAY), Some(now - 3600), now), None, "one refusal");
        assert_eq!(check(Some(now - 3 * DAY), Some(now - 2 * DAY), now), Some(Stopped::Gone));
        assert_eq!(check(None, Some(now), now), Some(Stopped::Unknown));
        assert_eq!(check(Some(now - 11 * DAY), None, now), None, "a long holiday");
        assert_eq!(check(Some(now - 20 * DAY), None, now), Some(Stopped::Quiet));
        assert_eq!(check(None, None, now), None, "not asked yet");
        assert_eq!([Stopped::Unknown, Stopped::Gone, Stopped::Quiet].map(Stopped::not_listed), [true, true, false]);
    }
}

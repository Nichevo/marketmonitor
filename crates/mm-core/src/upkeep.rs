//! Keeping an eye on the app itself: whether an outside source works, and how long to wait
//! before starting a crashed job again.

use serde::{Deserialize, Serialize};

/// What is known of a source: seconds since 1970, and how the last tries went.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Seen {
    pub last_ok: Option<i64>,
    pub last_fail: Option<i64>,
    /// Failures since it last worked, and when the first of them was.
    pub fails: u32,
    pub since: Option<i64>,
    /// The last failure in plain words; kept after it works again.
    pub why: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum State {
    /// Never asked.
    New,
    Ok,
    Failing,
}

/// A source asked often may miss now and then: this many in a row is no accident.
const IN_A_ROW: u32 = 3;
/// A source asked seldom: one failure counts once it hasn't worked for this long.
const STALE: i64 = 3600;

impl Seen {
    pub fn worked(&mut self, now: i64) {
        *self = Self { last_ok: Some(now), last_fail: self.last_fail, why: self.why.take(), ..Default::default() };
    }

    pub fn failed(&mut self, now: i64, why: String) {
        self.since.get_or_insert(now);
        self.fails += 1;
        self.last_fail = Some(now);
        self.why = Some(why);
    }

    pub fn state(&self) -> State {
        match (self.last_ok, self.last_fail) {
            (None, None) => State::New,
            (_, Some(f)) if self.fails > 0 && (self.fails >= IN_A_ROW || self.last_ok.is_none_or(|ok| f - ok > STALE)) => State::Failing,
            _ => State::Ok,
        }
    }
}

/// Seconds to wait before starting a job again that crashed after running for `ran` seconds:
/// half a minute at first, twice as long each time it crashes soon again, at most half an hour.
pub fn wait_after_crash(last_wait: Option<u64>, ran: u64) -> u64 {
    match last_wait {
        Some(w) if ran < 3600 => (w * 2).min(1800),
        _ => 30,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_miss_now_and_then_is_no_failure() {
        let mut s = Seen::default();
        assert_eq!(s.state(), State::New);
        s.worked(1000);
        s.failed(1030, "no answer in time".into());
        s.failed(1060, "no answer in time".into());
        assert_eq!(s.state(), State::Ok);
        s.failed(1090, "refused".into());
        assert_eq!((s.state(), s.since, s.fails), (State::Failing, Some(1030), 3));
        s.worked(1120);
        assert_eq!((s.state(), s.fails, s.since, s.last_fail), (State::Ok, 0, None, Some(1090)));
        assert_eq!(s.why.as_deref(), Some("refused"), "still there to read");
    }

    #[test]
    fn a_source_asked_daily_fails_at_once() {
        let mut s = Seen::default();
        s.worked(1000);
        s.failed(1000 + 86_400, "answered 500".into());
        assert_eq!(s.state(), State::Failing);
        // Never worked at all.
        let mut s = Seen::default();
        s.failed(5, "could not be reached".into());
        assert_eq!(s.state(), State::Failing);
    }

    #[test]
    fn crashes_slow_down() {
        assert_eq!(wait_after_crash(None, 2), 30);
        assert_eq!(wait_after_crash(Some(30), 2), 60);
        assert_eq!(wait_after_crash(Some(1200), 2), 1800);
        assert_eq!(wait_after_crash(Some(1800), 9000), 30, "it ran well for hours in between");
    }
}

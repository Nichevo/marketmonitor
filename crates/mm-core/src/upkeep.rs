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
/// Failing for less long than this may pass by itself.
const SILENT: i64 = 6 * 3600;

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

    /// It has never worked here, and not for want of trying: no news any more.
    pub fn never_worked(&self, now: i64) -> bool {
        self.last_ok.is_none() && self.since.is_some_and(|t| now - t > 2 * 86_400)
    }

    /// Since when its figures have been missed, once that matters: it failed for some hours, and
    /// what it gave last is older than `good_for` seconds. One that never worked left nothing
    /// that could be out of date; the Sources page has it.
    pub fn missed_since(&self, now: i64, good_for: i64) -> Option<i64> {
        let ok = self.last_ok.filter(|_| self.state() == State::Failing)?;
        (now - ok > good_for && self.since.is_some_and(|t| now - t > SILENT)).then_some(ok)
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
    fn missed_only_once_what_it_gave_is_old() {
        const D: i64 = 86_400;
        let mut s = Seen::default();
        s.failed(0, "it refused (403)".into());
        assert_eq!(s.missed_since(90 * D, D), None, "never worked: nothing to be out of date");
        assert_eq!([1, 3].map(|d| s.never_worked(d * D)), [false, true]);
        s.worked(100 * D);
        assert_eq!(s.missed_since(200 * D, D), None, "it works");
        s.failed(107 * D, "it refused (403)".into());
        assert_eq!(s.missed_since(107 * D + 3600, D), None, "may pass by itself");
        assert_eq!(s.missed_since(108 * D, D), Some(100 * D));
        assert_eq!(s.missed_since(108 * D, 60 * D), None, "its figures change seldom");
        assert_eq!(s.missed_since(161 * D, 60 * D), Some(100 * D));
    }

    #[test]
    fn crashes_slow_down() {
        assert_eq!(wait_after_crash(None, 2), 30);
        assert_eq!(wait_after_crash(Some(30), 2), 60);
        assert_eq!(wait_after_crash(Some(1200), 2), 1800);
        assert_eq!(wait_after_crash(Some(1800), 9000), 30, "it ran well for hours in between");
    }
}

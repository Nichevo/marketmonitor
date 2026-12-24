//! Closing prices by date, for other programs: only of trading days that are over, so a price from
//! the middle of a day is never taken for its close.

use crate::hours::{day_at, day_length, day_start, exchange_of, Kind};
use crate::Bar;
use chrono::DateTime;
use std::collections::BTreeMap;

const DAY: i64 = 86_400;
/// Prices can come 20 minutes late, and the closing auction is held after the last session.
const SETTLE: i64 = 45 * 60;
/// A day over that the last download didn't have: asked for again after this long, but not for
/// longer than this, because it was a holiday then.
const MISSING_EVERY: i64 = 3 * 3600;
const MISSING_FOR: i64 = 12 * 3600;

/// When the close of a trading day (days since 1970) can be relied on.
pub fn final_at(symbol: &str, day: i64) -> i64 {
    // Six in the morning UTC is on the same date from New York to Auckland.
    day_start(symbol, day * DAY + 6 * 3600) + day_length(symbol) + SETTLE
}

/// The newest trading day that was over at `now`. It doesn't know public holidays.
pub fn last_day_over(symbol: &str, now: i64) -> i64 {
    let always = exchange_of(symbol).kind == Kind::AllDay;
    let today = day_at(symbol, now);
    let trades = |d: &i64| always || (d + 3).rem_euclid(7) < 5;
    (today - 6..=today).rev().filter(trades).find(|d| final_at(symbol, *d) <= now).unwrap_or(today - 7)
}

/// The closes since `from` by the date on the symbol's own exchange. `read_at` is when the bars
/// were downloaded: a day that wasn't over by then is left out.
pub fn closes(symbol: &str, bars: &[Bar], from: i64, read_at: i64) -> BTreeMap<String, f64> {
    bars.iter()
        .filter(|b| b.t >= from && b.c.is_finite() && b.c > 0.0)
        .map(|b| (day_at(symbol, b.t), b.c))
        .filter(|(day, _)| final_at(symbol, *day) <= read_at)
        .filter_map(|(day, c)| Some((DateTime::from_timestamp(day * DAY, 0)?.format("%Y-%m-%d").to_string(), c)))
        .collect()
}

/// Whether there is a close to download. `read_at` is when the daily bars last were, and `newest`
/// the last trading day among them.
pub fn is_behind(symbol: &str, read_at: i64, newest: Option<i64>, now: i64) -> bool {
    let day = last_day_over(symbol, now);
    let over = final_at(symbol, day);
    read_at < over || (newest.is_none_or(|n| n < day) && now - read_at >= MISSING_EVERY && now - over < MISSING_FOR)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(s: &str) -> i64 {
        DateTime::parse_from_rfc3339(s).unwrap().timestamp()
    }

    fn day(s: &str) -> i64 {
        at(&format!("{s}T00:00:00Z")) / DAY
    }

    fn bar(s: &str, c: f64) -> Bar {
        Bar::new(at(s), c, c, c, c, 1.0)
    }

    #[test]
    fn a_close_counts_once_its_exchange_has_shut() {
        // New Zealand shuts at 16:45, New York at 16:00, both in summer time or not.
        assert_eq!(final_at("ZZKL.NZ", day("2027-01-21")), at("2027-01-21T17:30:00+13:00"));
        assert_eq!(final_at("ZZKL.NZ", day("2027-07-21")), at("2027-07-21T17:30:00+12:00"));
        assert_eq!(final_at("ZZZQ", day("2027-01-21")), at("2027-01-21T16:45:00-05:00"));
        assert_eq!(final_at("ZZZQ", day("2027-07-21")), at("2027-07-21T16:45:00-04:00"));
        // Tokyo with its lunch break, and currencies around the clock.
        assert_eq!(final_at("9999.T", day("2027-01-21")), at("2027-01-21T16:15:00+09:00"));
        assert_eq!(final_at("NZDUSD=X", day("2027-01-21")), at("2027-01-22T00:45:00Z"));
    }

    #[test]
    fn the_last_day_over_skips_weekends() {
        // Friday 22 January 2027 in Auckland, before and after the close.
        assert_eq!(last_day_over("ZZKL.NZ", at("2027-01-22T17:29:00+13:00")), day("2027-01-21"));
        assert_eq!(last_day_over("ZZKL.NZ", at("2027-01-22T17:30:00+13:00")), day("2027-01-22"));
        for now in ["2027-01-23T12:00:00+13:00", "2027-01-24T23:00:00+13:00", "2027-01-25T11:00:00+13:00"] {
            assert_eq!(last_day_over("ZZKL.NZ", at(now)), day("2027-01-22"), "{now}");
            assert_eq!(last_day_over("NZDUSD=X", at("2027-01-24T12:00:00Z")), day("2027-01-22"));
        }
        assert_eq!(last_day_over("BTC-USD", at("2027-01-24T12:00:00Z")), day("2027-01-23"));
    }

    #[test]
    fn closes_go_by_the_date_on_their_own_exchange() {
        // Yahoo stamps a day in New Zealand at 21:00 UTC the day before.
        let nz = [bar("2027-01-19T21:00:00Z", 2.5), bar("2027-01-20T21:00:00Z", 2.6)];
        let all = closes("ZZKL.NZ", &nz, 0, at("2027-01-21T18:00:00+13:00"));
        assert_eq!(all, BTreeMap::from([("2027-01-20".into(), 2.5), ("2027-01-21".into(), 2.6)]));
        let us = [bar("2027-01-20T14:30:00Z", 50.0), bar("2027-01-21T14:30:00Z", 51.0)];
        assert_eq!(closes("ZZZQ", &us, 0, at("2027-01-22T00:00:00Z")).keys().collect::<Vec<_>>(), ["2027-01-20", "2027-01-21"]);
        // A currency's day starts at midnight in London: 23:00 UTC the day before in summer.
        let fx = [bar("2027-07-20T23:00:00Z", 0.6), bar("2027-01-21T00:00:00Z", 0.58)];
        assert_eq!(closes("NZDUSD=X", &fx, 0, at("2027-08-01T00:00:00Z")).keys().collect::<Vec<_>>(), ["2027-01-21", "2027-07-21"]);
    }

    #[test]
    fn a_day_still_going_on_is_left_out_and_so_are_wrong_prices() {
        let bars = [bar("2027-01-19T14:30:00Z", 49.0), bar("2027-01-20T14:30:00Z", 0.0), bar("2027-01-21T14:30:00Z", 51.0)];
        // Downloaded in the middle of the 21st, whenever it is looked at.
        let noon = at("2027-01-21T12:00:00-05:00");
        assert_eq!(closes("ZZZQ", &bars, 0, noon), BTreeMap::from([("2027-01-19".into(), 49.0)]));
        assert_eq!(closes("ZZZQ", &bars, at("2027-01-20T00:00:00Z"), at("2027-01-22T12:00:00Z")).len(), 1);
    }

    #[test]
    fn asks_again_after_each_close_and_leaves_holidays_alone() {
        let (mon, tue) = (Some(day("2027-01-18")), Some(day("2027-01-19")));
        // Read on Tuesday at noon in New York. Nothing to do until Tuesday's close.
        let read = at("2027-01-19T12:00:00-05:00");
        assert!(!is_behind("ZZZQ", read, tue, at("2027-01-19T16:30:00-05:00")));
        assert!(is_behind("ZZZQ", read, tue, at("2027-01-19T16:50:00-05:00")));
        let after = at("2027-01-19T16:50:00-05:00");
        assert!(!is_behind("ZZZQ", after, tue, at("2027-01-20T16:30:00-05:00")));
        // Yahoo didn't have Tuesday yet: again every three hours, until it was a holiday after all.
        assert!(!is_behind("ZZZQ", after, mon, after + 3600));
        assert!(is_behind("ZZZQ", after, mon, after + 3 * 3600));
        assert!(!is_behind("ZZZQ", after + 9 * 3600, mon, after + 13 * 3600));
        assert!(is_behind("ZZZQ", after, None, after + 4 * 3600));
        // Not during a weekend.
        let friday = at("2027-01-22T17:00:00-05:00");
        assert!(!is_behind("ZZZQ", friday, Some(day("2027-01-22")), at("2027-01-25T09:00:00-05:00")));
    }
}

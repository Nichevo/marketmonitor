//! Days when big funds have to trade: index changes, which funds that copy an index must follow at
//! that day's close, and the ends of months and quarters, when funds with a fixed mix of shares
//! and bonds put it right. Also which way that mix has drifted, and what share markets really did
//! on such days before.

use crate::bars::{trading_day, Bar};
use crate::calendar::{nz_date, Event, Kind};
use chrono::{Datelike, Duration, NaiveDate, TimeZone, Weekday};
use serde::Serialize;

pub const SOURCE: &str = "index rules";
/// The usual mix of a balanced fund, as the research on this uses: 60% shares, 40% bonds.
const SHARES: f64 = 0.6;
/// The last week of a month, in trading days.
pub const LAST_DAYS: usize = 5;
/// Fewer past months than this say nothing.
const FEW: usize = 24;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum What {
    /// The S&P 500 and its family; in December also the Nasdaq-100's yearly change.
    Sp,
    Russell,
    /// MSCI's indexes, which cover most countries.
    Msci,
    /// The S&P/ASX 200 and its family.
    Asx,
    /// The S&P/NZX 50 and its family.
    Nzx,
    MonthEnd,
    QuarterEnd,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Trade {
    /// The day whose close the funds trade at, on the market's own calendar.
    pub day: NaiveDate,
    pub what: What,
    /// False where the day is worked out from the usual rule, before it has been published.
    pub confirmed: bool,
}

/// MSCI's published reviews (checked Dec 2026): the day the changes are announced, and the day they
/// count from. Funds trade at the close before that.
const MSCI: &[(&str, &str)] = &[
    ("2027-02-09", "2027-03-01"), ("2027-05-10", "2027-05-28"), ("2027-08-12", "2027-09-01"), ("2027-11-11", "2027-12-01"),
    ("2028-02-10", "2028-03-01"), ("2028-05-11", "2028-06-01"), ("2028-08-14", "2028-09-01"), ("2028-11-13", "2028-12-01"),
];
/// Matariki, as New Zealand's law sets it. It can fall on the third Friday of June.
const MATARIKI: &[&str] = &["2025-06-20", "2026-07-10", "2027-06-25", "2028-07-14", "2029-07-06", "2030-06-21", "2031-07-11", "2032-07-02"];

fn d(s: &str) -> NaiveDate {
    NaiveDate::parse_from_str(s, "%Y-%m-%d").expect("built-in date")
}

fn ymd(y: i32, m: u32, day: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(y, m, day).expect("a day")
}

fn nth(y: i32, m: u32, w: Weekday, n: u8) -> NaiveDate {
    NaiveDate::from_weekday_of_month_opt(y, m, w, n).expect("a weekday")
}

fn month_last(y: i32, m: u32) -> NaiveDate {
    (if m == 12 { ymd(y + 1, 1, 1) } else { ymd(y, m + 1, 1) }) - Duration::days(1)
}

/// The Friday before Easter, by the usual reckoning.
fn good_friday(y: i32) -> NaiveDate {
    let (a, b, c) = (y % 19, y / 100, y % 100);
    let h = (19 * a + b - b / 4 - (b - (b + 8) / 25 + 1) / 3 + 15) % 30;
    let l = (32 + 2 * (b % 4) + 2 * (c / 4) - h - c % 4) % 7;
    let m = (a + 11 * h + 22 * l) / 451;
    let n = h + l - 7 * m + 114;
    ymd(y, (n / 31) as u32, (n % 31 + 1) as u32) - Duration::days(2)
}

/// Whether New York's exchanges are shut for the whole day.
pub fn new_york_shut(x: NaiveDate) -> bool {
    let (y, m, w) = (x.year(), x.month(), x.weekday());
    if matches!(w, Weekday::Sat | Weekday::Sun) {
        return true;
    }
    // A holiday on a Sunday is kept on Monday, on a Saturday on Friday, except New Year's Day,
    // which is then not kept at all.
    let kept = |day: NaiveDate| match day.weekday() {
        Weekday::Sun => day + Duration::days(1),
        Weekday::Sat => day - Duration::days(1),
        _ => day,
    };
    let new_year = ymd(y, 1, 1);
    (x == kept(new_year) && new_year.weekday() != Weekday::Sat)
        || x == nth(y, 1, Weekday::Mon, 3)
        || x == nth(y, 2, Weekday::Mon, 3)
        || x == good_friday(y)
        || (m == 5 && w == Weekday::Mon && x.day() > 24)
        || (y >= 2022 && x == kept(ymd(y, 6, 19)))
        || x == kept(ymd(y, 7, 4))
        || x == nth(y, 9, Weekday::Mon, 1)
        || x == nth(y, 11, Weekday::Thu, 4)
        || x == kept(ymd(y, 12, 25))
}

/// The same for NZX and the ASX, as far as index days can meet a holiday there.
fn down_under_shut(x: NaiveDate) -> bool {
    matches!(x.weekday(), Weekday::Sat | Weekday::Sun) || x == good_friday(x.year())
}

fn back_to_open(mut x: NaiveDate, shut: impl Fn(NaiveDate) -> bool) -> NaiveDate {
    while shut(x) {
        x -= Duration::days(1);
    }
    x
}

fn months(from: NaiveDate, to: NaiveDate) -> impl Iterator<Item = (i32, u32)> {
    let n = |x: NaiveDate| x.year() * 12 + x.month0() as i32;
    (n(from)..=n(to)).map(|i| (i.div_euclid(12), i.rem_euclid(12) as u32 + 1))
}

/// Every day between two dates when index funds or balanced funds trade.
pub fn trades(from: NaiveDate, to: NaiveDate) -> Vec<Trade> {
    let mut out = Vec::new();
    let known = d(MSCI[0].1)..=d(MSCI[MSCI.len() - 1].1);
    for (y, m) in months(from, to) {
        let mut add = |day: NaiveDate, what: What, confirmed: bool| out.push(Trade { day, what, confirmed });
        if m % 3 == 0 {
            let third = nth(y, m, Weekday::Fri, 3);
            add(back_to_open(third, new_york_shut), What::Sp, true);
            add(back_to_open(third, down_under_shut), What::Asx, true);
            add(back_to_open(third, |x| down_under_shut(x) || MATARIKI.iter().any(|t| d(t) == x)), What::Nzx, true);
        }
        // Twice a year from 2026; only in June before.
        if m == 6 {
            add(back_to_open(nth(y, 6, Weekday::Fri, 4), new_york_shut), What::Russell, true);
        } else if m == 12 && y >= 2026 {
            add(nth(y, 12, Weekday::Fri, 2), What::Russell, true);
        }
        let last = month_last(y, m);
        if m % 3 == 2 {
            // Published days start with the first in the list; before and after it, the usual one.
            if !known.contains(&(last + Duration::days(1))) {
                add(back_to_open(last, new_york_shut), What::Msci, false);
            }
        }
        add(back_to_open(last, new_york_shut), if m % 3 == 0 { What::QuarterEnd } else { What::MonthEnd }, true);
    }
    for (_, counts) in MSCI {
        out.push(Trade { day: back_to_open(d(counts) - Duration::days(1), |x| matches!(x.weekday(), Weekday::Sat | Weekday::Sun)), what: What::Msci, confirmed: true });
    }
    out.retain(|t| t.day >= from && t.day <= to);
    out.sort_by_key(|t| (t.day, t.what as u8));
    out
}

fn at(day: NaiveDate, tz: chrono_tz::Tz, h: u32, m: u32) -> Option<i64> {
    Some(tz.from_local_datetime(&day.and_hms_opt(h, m, 0)?).single()?.timestamp())
}

/// One of these days for the calendar, on New Zealand's date.
pub fn event(t: &Trade) -> Event {
    use chrono_tz::{America::New_York, Australia::Sydney, Pacific::Auckland};
    let december = t.day.month() == 12;
    let (country, title, impact, when) = match t.what {
        What::Sp if december => ("US", "S&P 500 rebalances, and the Nasdaq-100's yearly change", 3, at(t.day, New_York, 16, 0)),
        What::Sp => ("US", "S&P 500 rebalances", 3, at(t.day, New_York, 16, 0)),
        What::Russell => ("US", "Russell indexes rebuilt", 3, at(t.day, New_York, 16, 0)),
        // Each country's funds trade at its own close, so there is no one time.
        What::Msci => ("WW", "MSCI indexes change", 3, None),
        What::Asx => ("AU", "S&P/ASX 200 rebalances", 2, at(t.day, Sydney, 16, 10)),
        What::Nzx => ("NZ", "S&P/NZX 50 rebalances", 3, at(t.day, Auckland, 16, 45)),
        What::MonthEnd => ("US", "Month end: funds rebalance", 2, at(t.day, New_York, 16, 0)),
        What::QuarterEnd => ("US", "Quarter end: funds rebalance", 2, at(t.day, New_York, 16, 0)),
    };
    let mut e = Event::new(when.map_or(t.day, nz_date), country, title, Kind::Rebalance, impact, SOURCE);
    e.at = when;
    e.confirmed = t.confirmed;
    e
}

/// The calendar's lines between two New Zealand dates: those days, and when MSCI and NZX say what
/// will change.
pub fn events(from: NaiveDate, to: NaiveDate) -> Vec<Event> {
    let mut out: Vec<Event> = trades(from - Duration::days(2), to).iter().map(event).collect();
    // MSCI's list comes out late in the evening in Europe: the next day here.
    out.extend(MSCI.iter().map(|(told, _)| Event::new(d(told) + Duration::days(1), "WW", "MSCI says which shares go in and out", Kind::Rebalance, 1, SOURCE)));
    out.extend(months(from, to).filter(|(_, m)| m % 3 == 0).map(|(y, m)| Event::new(nth(y, m, Weekday::Fri, 1), "NZ", "S&P/NZX 50 changes announced", Kind::Rebalance, 1, SOURCE)));
    out.retain(|e| e.date >= from && e.date <= to);
    out.sort_by_key(|e| (e.date, e.at));
    out
}

/// The last day New York trades in a day's month, and how many trading days are left after it.
pub fn month_left(day: NaiveDate) -> (NaiveDate, usize) {
    let end = back_to_open(month_last(day.year(), day.month()), new_york_shut);
    (end, day.iter_days().skip(1).take_while(|x| *x <= end).filter(|x| !new_york_shut(*x)).count())
}

// ── Which way the mix has drifted ────────────────────────────────────────

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Side {
    /// Shares have run ahead of bonds: putting the mix right means selling shares.
    Sell,
    Buy,
    Little,
}

/// Where a 60/40 fund that was put right at the last month's end stands now.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Lean {
    /// The close it is measured from, and the last one it is measured to (days since 1970).
    pub since: i64,
    pub day: i64,
    /// What shares and bonds did since, as fractions.
    pub shares: f64,
    pub bonds: f64,
    /// Points of the fund that are in shares over (+) or under (−) 60%.
    pub drift: f64,
    pub side: Side,
}

/// One past month: how far the mix had drifted a week before its end, and what came then.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Case {
    /// The month's last trading day.
    pub end: i64,
    pub drift: f64,
    /// Shares and bonds over the month's last five trading days, and shares over the five after.
    pub shares: f64,
    pub bonds: f64,
    pub after: Option<f64>,
}

/// A third of the past months, by how far the mix had drifted.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Third {
    pub side: Side,
    pub from: f64,
    pub to: f64,
    pub n: usize,
    pub shares: f64,
    pub bonds: f64,
    pub after: f64,
    /// How many of them saw shares rise in the last week.
    pub rose: usize,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Record {
    pub cases: Vec<Case>,
    pub thirds: Vec<Third>,
    /// Any five trading days in the same years: the average, and the part that rose.
    pub usual: f64,
    pub usual_rose: f64,
    /// How many standard errors apart the two outer thirds are: under 2 may well be chance.
    pub apart: f64,
}

/// Days with a close of both, as (day, shares, bonds).
fn both(shares: &[Bar], bonds: &[Bar]) -> Vec<(i64, f64, f64)> {
    let b: std::collections::HashMap<i64, f64> = bonds.iter().filter(|x| x.c > 0.0).map(|x| (trading_day(x.t), x.c)).collect();
    let mut v: Vec<(i64, f64, f64)> = shares.iter().filter(|x| x.c > 0.0).filter_map(|x| Some((trading_day(x.t), x.c, *b.get(&trading_day(x.t))?))).collect();
    v.dedup_by_key(|x| x.0);
    v
}

fn month_of(day: i64) -> i32 {
    let x = NaiveDate::default() + Duration::days(day);
    x.year() * 12 + x.month0() as i32
}

/// The share of a 60/40 fund that is in shares after both have moved, less 60, in points.
fn drifted(shares: f64, bonds: f64) -> f64 {
    let s = SHARES * (1.0 + shares);
    (s / (s + (1.0 - SHARES) * (1.0 + bonds)) - SHARES) * 100.0
}

/// Places in the list that are the last trading day of a month that is over.
fn month_ends(v: &[(i64, f64, f64)]) -> Vec<usize> {
    (1..v.len()).filter(|i| month_of(v[*i].0) != month_of(v[i - 1].0)).map(|i| i - 1).collect()
}

fn mean(x: impl Iterator<Item = f64> + Clone) -> f64 {
    x.clone().sum::<f64>() / x.count().max(1) as f64
}

/// What happened at past month ends. None while there are too few.
pub fn record(shares: &[Bar], bonds: &[Bar]) -> Option<Record> {
    let v = both(shares, bonds);
    let ends = month_ends(&v);
    let mut cases = Vec::new();
    for w in ends.windows(2) {
        let (start, end) = (w[0], w[1]);
        let i = end - LAST_DAYS.min(end);
        if i <= start {
            continue;
        }
        let up = |a: usize, b: usize| v[b].1 / v[a].1 - 1.0;
        cases.push(Case {
            end: v[end].0,
            drift: drifted(up(start, i), v[i].2 / v[start].2 - 1.0),
            shares: up(i, end),
            bonds: v[end].2 / v[i].2 - 1.0,
            after: (end + LAST_DAYS < v.len()).then(|| up(end, end + LAST_DAYS)),
        });
    }
    if cases.len() < FEW {
        return None;
    }
    let mut by = cases.clone();
    by.sort_by(|a, b| a.drift.total_cmp(&b.drift));
    let n = by.len() / 3;
    let groups = [(Side::Buy, &by[..n]), (Side::Little, &by[n..by.len() - n]), (Side::Sell, &by[by.len() - n..])];
    let thirds = groups
        .iter()
        .map(|(side, g)| Third {
            side: *side,
            from: g[0].drift,
            to: g[g.len() - 1].drift,
            n: g.len(),
            shares: mean(g.iter().map(|c| c.shares)),
            bonds: mean(g.iter().map(|c| c.bonds)),
            after: mean(g.iter().filter_map(|c| c.after)),
            rose: g.iter().filter(|c| c.shares > 0.0).count(),
        })
        .collect();
    // The spread of an average.
    let error = |g: &[Case]| {
        let m = mean(g.iter().map(|c| c.shares));
        g.iter().map(|c| (c.shares - m).powi(2)).sum::<f64>() / (g.len() as f64 - 1.0) / g.len() as f64
    };
    let gap = mean(groups[0].1.iter().map(|c| c.shares)) - mean(groups[2].1.iter().map(|c| c.shares));
    let any: Vec<f64> = (LAST_DAYS..v.len()).map(|i| v[i].1 / v[i - LAST_DAYS].1 - 1.0).collect();
    Some(Record {
        usual: mean(any.iter().copied()),
        usual_rose: any.iter().filter(|x| **x > 0.0).count() as f64 / any.len() as f64,
        apart: gap / (error(groups[0].1) + error(groups[2].1)).sqrt().max(1e-12),
        cases,
        thirds,
    })
}

/// How the mix stands now, and whether that is a lot next to past months.
pub fn lean(shares: &[Bar], bonds: &[Bar], past: Option<&Record>, today: NaiveDate) -> Option<Lean> {
    let v = both(shares, bonds);
    let last = v.last()?;
    // From the last close of the month before the one that funds are now heading to the end of.
    let start = v.iter().rposition(|x| month_of(x.0) < month_of(last.0))?;
    let (s, b) = (last.1 / v[start].1 - 1.0, last.2 / v[start].2 - 1.0);
    let day = NaiveDate::default() + Duration::days(last.0);
    // Prices that stopped coming say nothing about now.
    if (today - day).num_days() > 7 {
        return None;
    }
    let drift = drifted(s, b);
    let cut = |i: usize, f: fn(&Third) -> f64| past.and_then(|p| p.thirds.get(i)).map(f);
    let side = match (cut(0, |t| t.to), cut(2, |t| t.from)) {
        (Some(low), _) if drift <= low && drift < 0.0 => Side::Buy,
        (_, Some(high)) if drift >= high && drift > 0.0 => Side::Sell,
        _ => Side::Little,
    };
    Some(Lean { since: v[start].0, day: last.0, shares: s, bonds: b, drift, side })
}

// ── What such days did to trading ────────────────────────────────────────

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Study {
    pub n: usize,
    pub first: i64,
    /// Trading on the day as a multiple of an ordinary day then (the middle one of them all).
    pub volume: Option<f64>,
    /// The average size of the day's move, up or down, and of moves in the month before.
    pub moved: f64,
    pub usual: f64,
}

/// How trading on certain days compared with the 20 trading days before each. A day without a
/// close (a holiday) counts as the one before it.
pub fn study(bars: &[Bar], days: &[NaiveDate]) -> Option<Study> {
    let all: Vec<&Bar> = bars.iter().filter(|b| b.c > 0.0).collect();
    let mid = |mut v: Vec<f64>| {
        v.sort_by(f64::total_cmp);
        (!v.is_empty()).then(|| v[v.len() / 2])
    };
    let (mut volume, mut moved, mut usual, mut first) = (vec![], vec![], vec![], None);
    for x in days {
        let day = x.signed_duration_since(NaiveDate::default()).num_days();
        let i = all.partition_point(|b| trading_day(b.t) <= day);
        if i < 22 || day - trading_day(all[i - 1].t) > 4 || (i == all.len() && day > trading_day(all[i - 1].t)) {
            continue;
        }
        let i = i - 1;
        let size = |i: usize| (all[i].c / all[i - 1].c - 1.0).abs();
        moved.push(size(i));
        usual.push(mean((i - 20..i).map(size)));
        first.get_or_insert(trading_day(all[i].t));
        // Yahoo has no volume for some indexes in their early years.
        let before: Vec<f64> = all[i - 20..i].iter().map(|b| b.v).filter(|v| *v > 0.0).collect();
        if all[i].v > 0.0 && before.len() >= 15 {
            volume.push(all[i].v / mid(before).unwrap_or(1.0));
        }
    }
    (moved.len() >= 8).then(|| Study { n: moved.len(), first: first.unwrap_or(0), volume: (volume.len() >= 8).then(|| mid(volume)).flatten(), moved: mean(moved.iter().copied()), usual: mean(usual.iter().copied()) })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn of(what: What, from: &str, to: &str) -> Vec<String> {
        trades(d(from), d(to)).into_iter().filter(|t| t.what == what).map(|t| format!("{}{}", t.day, if t.confirmed { "" } else { "?" })).collect()
    }

    #[test]
    fn days_for_2027() {
        let all = |w| of(w, "2027-01-01", "2027-12-31");
        // Juneteenth 2027 is a Saturday, so New York is shut on the third Friday of June.
        assert_eq!(all(What::Sp), ["2027-03-19", "2027-06-17", "2027-09-17", "2027-12-17"]);
        assert_eq!(all(What::Nzx), ["2027-03-19", "2027-06-18", "2027-09-17", "2027-12-17"]);
        assert_eq!(all(What::Russell), ["2027-06-25", "2027-12-10"]);
        // The close before the day they count from.
        assert_eq!(all(What::Msci), ["2027-02-26", "2027-05-27", "2027-08-31", "2027-11-30"]);
        assert_eq!(all(What::QuarterEnd), ["2027-03-31", "2027-06-30", "2027-09-30", "2027-12-31"]);
        assert_eq!(all(What::MonthEnd), ["2027-01-29", "2027-02-26", "2027-04-30", "2027-05-28", "2027-07-30", "2027-08-31", "2027-10-29", "2027-11-30"]);
    }

    #[test]
    fn other_years() {
        assert_eq!(of(What::Russell, "2025-01-01", "2026-12-31"), ["2025-06-27", "2026-06-26", "2026-12-11"]);
        assert_eq!(of(What::Sp, "2026-06-01", "2026-06-30"), ["2026-06-18"]);
        assert_eq!(of(What::Nzx, "2025-06-01", "2025-06-30"), ["2025-06-19"]);
        // Good Friday was the third Friday of March in 2008.
        assert_eq!(of(What::Asx, "2008-03-01", "2008-03-31"), ["2008-03-20"]);
        // Before MSCI's list starts and after it ends, its usual day.
        assert_eq!(of(What::Msci, "2026-11-01", "2027-03-31"), ["2026-11-30?", "2027-02-26"]);
        assert_eq!(of(What::Msci, "2028-11-01", "2029-03-31"), ["2028-11-30", "2029-02-28?"]);
    }

    #[test]
    fn new_yorks_holidays() {
        for s in ["2026-01-01", "2026-04-03", "2026-07-03", "2026-11-26", "2027-05-31", "2027-06-18", "2027-07-05", "2027-12-24", "2023-01-02"] {
            assert!(new_york_shut(d(s)), "{s}");
        }
        // New Year's Day 2028 is a Saturday: no day off for it.
        for s in ["2027-12-31", "2026-12-24", "2021-06-18", "2027-03-29"] {
            assert!(!new_york_shut(d(s)), "{s}");
        }
    }

    #[test]
    fn the_calendar_has_new_zealands_days() {
        let e = events(d("2027-03-01"), d("2027-03-31"));
        let got: Vec<(String, &str, &str)> = e.iter().map(|e| (e.date.to_string(), e.country.as_str(), e.title.as_str())).collect();
        // New York's close on Friday is Saturday morning here; March's end is in April.
        assert_eq!(got, [
            ("2027-03-05".into(), "NZ", "S&P/NZX 50 changes announced"),
            ("2027-03-19".into(), "NZ", "S&P/NZX 50 rebalances"),
            ("2027-03-19".into(), "AU", "S&P/ASX 200 rebalances"),
            ("2027-03-20".into(), "US", "S&P 500 rebalances"),
        ]);
        let april = events(d("2027-04-01"), d("2027-04-02"));
        assert_eq!((april.len(), april[0].title.as_str()), (1, "Quarter end: funds rebalance"));
        assert!(events(d("2027-12-18"), d("2027-12-18"))[0].title.contains("Nasdaq-100"));
        assert!(events(d("2027-02-10"), d("2027-02-10"))[0].title.contains("in and out"));
    }

    /// Weekdays from 4 Jan 2027, with each day's close from a function of its date.
    fn bars(n: i64, close: impl Fn(NaiveDate) -> f64, volume: impl Fn(NaiveDate) -> f64) -> Vec<Bar> {
        (0..n)
            .map(|i| d("2027-01-04") + Duration::days(i))
            .filter(|x| !matches!(x.weekday(), Weekday::Sat | Weekday::Sun))
            .map(|x| Bar::new(x.and_hms_opt(14, 30, 0).unwrap().and_utc().timestamp(), 1.0, 1.0, 1.0, close(x), volume(x)))
            .collect()
    }

    #[test]
    fn a_fund_that_drifted() {
        // Shares up 10% and bonds flat: 66 of 106 is 62.3%.
        assert!((drifted(0.1, 0.0) - 2.264).abs() < 1e-3);
        assert!(drifted(-0.1, 0.0) < 0.0 && drifted(0.05, 0.05).abs() < 1e-9);
        let shares = bars(40, |x| if x.month() == 1 { 100.0 } else { 104.0 }, |_| 1.0);
        let flat = bars(40, |_| 50.0, |_| 1.0);
        let today = d("2027-02-12");
        let l = lean(&shares, &flat, None, today).unwrap();
        assert!((l.shares - 0.04).abs() < 1e-9 && l.bonds == 0.0 && l.drift > 0.9);
        assert_eq!(NaiveDate::default() + Duration::days(l.since), d("2027-01-29"));
        // Without past months there is nothing to call it a lot by.
        assert_eq!(l.side, Side::Little);
        assert!(lean(&shares, &flat, None, d("2027-03-20")).is_none());
        assert!(record(&shares, &flat).is_none());
    }

    #[test]
    fn past_months_in_thirds() {
        // Every other month shares rise 5% by the 10th; in those they lose 1% on the 28th.
        let level = |x: NaiveDate| {
            let n = (x.year() - 2027) * 12 + x.month0() as i32;
            let full = 1.05f64 * 0.99;
            let base = full.powi(n / 2);
            let odd = n % 2 == 1;
            100.0 * base * if odd && x.day() >= 28 { full } else if odd && x.day() >= 10 { 1.05 } else { 1.0 }
        };
        let shares = bars(365 * 4, level, |_| 1.0);
        let r = record(&shares, &bars(365 * 4, |_| 50.0, |_| 1.0)).unwrap();
        assert!((r.cases.len() as i64 - 46).abs() <= 1);
        let (buy, sell) = (&r.thirds[0], &r.thirds[2]);
        assert_eq!((buy.side, sell.side), (Side::Buy, Side::Sell));
        assert!(sell.from > 1.0 && sell.shares < -0.004 && sell.rose == 0 && buy.shares >= 0.0);
        assert!(r.apart > 2.0);
        let now = lean(&bars(47, |x| if x.month() == 1 { 100.0 } else { 106.0 }, |_| 1.0), &bars(47, |_| 50.0, |_| 1.0), Some(&r), d("2027-02-19")).unwrap();
        assert_eq!(now.side, Side::Sell);
    }

    #[test]
    fn busy_days_stand_out() {
        let days: Vec<NaiveDate> = trades(d("2027-01-01"), d("2030-12-31")).into_iter().filter(|t| t.what == What::Nzx).map(|t| t.day).collect();
        let b = bars(365 * 3, |x| 100.0 + (x.num_days_from_ce() % 2) as f64, |x| if days.contains(&x) { 250.0 } else { 100.0 });
        let s = study(&b, &days).unwrap();
        assert_eq!((s.volume, s.n), (Some(2.5), 12));
        assert!(s.moved > 0.0 && s.usual > 0.0);
        assert!(study(&b, &days[..3]).is_none());
        // An index without volume still has its moves.
        assert_eq!(study(&bars(365 * 3, |_| 1.0, |_| 0.0), &days).unwrap().volume, None);
    }

    #[test]
    fn trading_days_left() {
        // Monday the 31st is a holiday there.
        assert_eq!(month_left(d("2032-05-20")), (d("2032-05-28"), 6));
        assert_eq!(month_left(d("2032-05-28")), (d("2032-05-28"), 0));
        assert_eq!(month_left(d("2032-05-30")), (d("2032-05-28"), 0));
    }
}

//! "What happened next": what a share did after an event (a Congress member's disclosed buy,
//! results, a company announcement, a chart signal, a news story), measured against the market
//! over the same days. Pure functions of daily bars.
//!
//! The figure that matters is the *excess* return: the share's change minus the market's
//! (S&P 500 for US shares, NZX 50 for NZ...) from the same starting close. A result only counts
//! as a link when it is unlikely to be chance (|t| ≥ 2) and has enough cases (≥ 30).

use crate::indicators::{rsi, sma};
use crate::Bar;
use serde::{Deserialize, Serialize};

/// Trading days after the start: a week, a month, 3 months, 6 months, a year.
pub const HORIZONS: [(&str, usize); 5] = [("1W", 5), ("1M", 21), ("3M", 63), ("6M", 126), ("1Y", 252)];
/// The average path is kept every [`PATH_STEP`] trading days up to [`PATH_DAYS`].
pub const PATH_DAYS: usize = 126;
pub const PATH_STEP: usize = 3;
/// Fewer cases than this: "too few to judge".
pub const MIN_CASES: usize = 30;
/// An average difference from the market smaller than this (0.5%) counts as no difference.
pub const MIN_EFFECT: f64 = 0.005;

/// Where the measuring starts.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Start {
    /// The last close before a moment (Unix seconds): for announcements, so the day's reaction
    /// counts.
    Before(i64),
    /// The first close after a date (days since 1970): for disclosures, what someone reading it
    /// could have done.
    After(i64),
    /// The close of that date (or the next trading day): for a member's own trade date.
    On(i64),
}

/// Days since 1970 of a bar (its UTC date; daily bars open in the exchange's daytime).
pub fn day_of(t: i64) -> i64 {
    t.div_euclid(86400)
}

/// "2026-03-04" → days since 1970.
pub fn day_num(date: &str) -> Option<i64> {
    let d = chrono::NaiveDate::parse_from_str(date.get(..10)?, "%Y-%m-%d").ok()?;
    Some(d.signed_duration_since(chrono::NaiveDate::from_ymd_opt(1970, 1, 1)?).num_days())
}

/// The index of the starting bar.
pub fn start_index(bars: &[Bar], s: Start) -> Option<usize> {
    match s {
        Start::Before(at) => {
            let i = bars.partition_point(|b| b.t < at);
            // The bar that holds the moment started before it: if the moment is in trading
            // hours of that bar's day, start from the bar before. (By time, not by date: trading in
            // New Zealand and Australia runs past midnight in UTC.)
            i.checked_sub(1).map(|j| if at - bars[j].t < 6 * 3600 + 1800 { j.saturating_sub(1) } else { j }).filter(|&j| j < bars.len() && bars[j].t < at)
        }
        Start::After(d) => {
            let i = bars.partition_point(|b| day_of(b.t) <= d);
            (i < bars.len()).then_some(i)
        }
        Start::On(d) => {
            let i = bars.partition_point(|b| day_of(b.t) < d);
            (i < bars.len()).then_some(i)
        }
    }
}

/// What one case did: change and change against the market at each horizon (None: not yet),
/// and the excess path every few days.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct Outcome {
    pub ret: [Option<f32>; 5],
    pub ex: [Option<f32>; 5],
    pub path: Vec<f32>,
}

/// Measures a case: `bars` the share's daily bars, `bench` the market's.
pub fn outcome(bars: &[Bar], bench: &[Bar], s: Start) -> Option<Outcome> {
    let i0 = start_index(bars, s)?;
    let p0 = bars[i0].c;
    let d0 = day_of(bars[i0].t);
    let j0 = bench.partition_point(|b| day_of(b.t) < d0);
    let m0 = bench.get(j0).filter(|b| day_of(b.t) - d0 < 5).map(|b| b.c);
    if p0 <= 0.0 {
        return None;
    }
    // The market's change from the start to a bar's date.
    let mkt = |i: usize| -> Option<f64> {
        let d = day_of(bars[i].t);
        let j = bench.partition_point(|b| day_of(b.t) <= d).checked_sub(1)?;
        Some(bench[j].c / m0? - 1.0)
    };
    let mut o = Outcome::default();
    for (k, (_, h)) in HORIZONS.iter().enumerate() {
        if let Some(b) = bars.get(i0 + h) {
            let r = b.c / p0 - 1.0;
            o.ret[k] = Some(r as f32);
            o.ex[k] = mkt(i0 + h).map(|m| (r - m) as f32);
        }
    }
    for d in (0..=PATH_DAYS).step_by(PATH_STEP) {
        let Some(b) = bars.get(i0 + d) else { break };
        let Some(m) = mkt(i0 + d) else { break };
        o.path.push((b.c / p0 - 1.0 - m) as f32);
    }
    Some(o)
}

/// A summary of many cases at one horizon.
#[derive(Debug, Clone, PartialEq, Serialize, Default)]
pub struct Stat {
    pub n: usize,
    /// Typical (median) excess return and the average.
    pub median: f64,
    pub mean: f64,
    /// How often the share beat the market, and how often it simply rose.
    pub beat: f64,
    pub rose: f64,
    /// Average excess divided by its standard error.
    pub t: f64,
    /// "too few", "no clear link", "better than the market", "worse than the market".
    pub verdict: String,
}

pub fn stat(ex: &[f64], ret: &[f64]) -> Stat {
    let n = ex.len();
    if n == 0 {
        return Stat { verdict: "no cases".into(), ..Default::default() };
    }
    let mut s = ex.to_vec();
    s.sort_by(f64::total_cmp);
    let median = if n % 2 == 1 { s[n / 2] } else { (s[n / 2 - 1] + s[n / 2]) / 2.0 };
    let mean = ex.iter().sum::<f64>() / n as f64;
    let var = if n > 1 { ex.iter().map(|x| (x - mean).powi(2)).sum::<f64>() / (n - 1) as f64 } else { 0.0 };
    let t = if var > 0.0 { mean / (var.sqrt() / (n as f64).sqrt()) } else { 0.0 };
    let beat = ex.iter().filter(|x| **x > 0.0).count() as f64 / n as f64;
    let rose = if ret.is_empty() { 0.0 } else { ret.iter().filter(|x| **x > 0.0).count() as f64 / ret.len() as f64 };
    // Events overlap in time (many shares react to the same market days), which makes t look
    // stronger than it is, so a difference also has to be big enough to matter.
    let verdict = if n < MIN_CASES {
        "too few"
    } else if t.abs() < 2.0 || mean.abs() < MIN_EFFECT {
        "no clear link"
    } else if mean > 0.0 {
        "better than the market"
    } else {
        "worse than the market"
    };
    Stat { n, median, mean, beat, rose, t, verdict: verdict.into() }
}

/// Stats at every horizon for a set of outcomes.
pub fn stats(cases: &[&Outcome]) -> Vec<Stat> {
    (0..HORIZONS.len())
        .map(|k| {
            let ex: Vec<f64> = cases.iter().filter_map(|o| o.ex[k]).map(f64::from).collect();
            let ret: Vec<f64> = cases.iter().filter_map(|o| o.ret[k]).map(f64::from).collect();
            stat(&ex, &ret)
        })
        .collect()
}

/// The average path (mean, median, and the middle half) every [`PATH_STEP`] days.
#[derive(Debug, Clone, PartialEq, Serialize, Default)]
pub struct Path {
    pub days: Vec<usize>,
    pub mean: Vec<f64>,
    pub median: Vec<f64>,
    pub q25: Vec<f64>,
    pub q75: Vec<f64>,
    pub n: Vec<usize>,
}

pub fn path(cases: &[&Outcome]) -> Path {
    let mut p = Path::default();
    for (k, d) in (0..=PATH_DAYS).step_by(PATH_STEP).enumerate() {
        let mut v: Vec<f64> = cases.iter().filter_map(|o| o.path.get(k)).map(|x| f64::from(*x)).collect();
        if v.len() < 3 {
            break;
        }
        v.sort_by(f64::total_cmp);
        let q = |f: f64| v[((v.len() - 1) as f64 * f).round() as usize];
        p.days.push(d);
        p.mean.push(v.iter().sum::<f64>() / v.len() as f64);
        p.median.push(q(0.5));
        p.q25.push(q(0.25));
        p.q75.push(q(0.75));
        p.n.push(v.len());
    }
    p
}

/// Chart signals through a share's whole daily history: (bar index, name). Each is the day the
/// condition starts.
pub fn signals(bars: &[Bar]) -> Vec<(usize, &'static str)> {
    let c: Vec<f64> = bars.iter().map(|b| b.c).collect();
    let (s50, s200, r) = (sma(&c, 50), sma(&c, 200), rsi(&c, 14));
    let mut out = Vec::new();
    let mut last_hi = 0usize;
    let mut last_lo = 0usize;
    for i in 1..bars.len() {
        if let (Some(a), Some(b)) = (r[i - 1], r[i]) {
            if a >= 30.0 && b < 30.0 {
                out.push((i, "RSI under 30 (oversold)"));
            }
            if a <= 70.0 && b > 70.0 {
                out.push((i, "RSI over 70 (overbought)"));
            }
        }
        if let (Some(a0), Some(a1), Some(b0), Some(b1)) = (s50[i - 1], s50[i], s200[i - 1], s200[i]) {
            if a0 <= b0 && a1 > b1 {
                out.push((i, "Golden cross (50 over 200-day)"));
            }
            if a0 >= b0 && a1 < b1 {
                out.push((i, "Death cross (50 under 200-day)"));
            }
        }
        if let (Some(m0), Some(m1)) = (s200[i - 1], s200[i]) {
            if c[i - 1] <= m0 && c[i] > m1 {
                out.push((i, "Crossed above 200-day average"));
            }
            if c[i - 1] >= m0 && c[i] < m1 {
                out.push((i, "Crossed below 200-day average"));
            }
        }
        if i >= 252 {
            let w = &bars[i - 252..i];
            // A new 52-week high or low, at most one a month.
            if bars[i].c > w.iter().map(|b| b.c).fold(f64::MIN, f64::max) && i - last_hi > 21 {
                out.push((i, "New 52-week high"));
                last_hi = i;
            }
            if bars[i].c < w.iter().map(|b| b.c).fold(f64::MAX, f64::min) && i - last_lo > 21 {
                out.push((i, "New 52-week low"));
                last_lo = i;
            }
        }
    }
    out
}

/// The kind of company news a headline is, from its words; None when it is none of these.
pub fn news_kind(title: &str) -> Option<&'static str> {
    let t = format!(" {} ", title.to_lowercase());
    let has = |ws: &[&str]| ws.iter().any(|w| t.contains(w));
    Some(if has(&["takeover", "to acquire", "acquisition of", "buyout", "merger", "agrees to buy", "bid for", "to buy "]) {
        "Takeover or merger"
    } else if has(&["profit warning", "cuts guidance", "lowers guidance", "cuts forecast", "lowers forecast", "downgrades outlook", "warns on"]) {
        "Profit warning"
    } else if has(&["raises guidance", "lifts guidance", "raises forecast", "lifts forecast", "upgrades outlook", "raises outlook"]) {
        "Raised forecast"
    } else if has(&["upgrade", "upgraded", "raised to buy", "price target raised", "raises price target"]) {
        "Analyst upgrade"
    } else if has(&["downgrade", "downgraded", "cut to sell", "price target cut", "cuts price target"]) {
        "Analyst downgrade"
    } else if has(&[" ceo ", "chief executive", " cfo ", "steps down", "resigns", "appoints", "new chair", "to step down"]) {
        "New boss or departure"
    } else if has(&["buyback", "buy back", "share repurchase"]) {
        "Share buyback"
    } else if has(&["dividend"]) {
        "Dividend news"
    } else if has(&["lawsuit", "sued", " sues ", "court", "class action", "fined", "probe", "investigation", "regulator"]) {
        "Legal or regulator trouble"
    } else if has(&["layoffs", "job cuts", "cuts jobs", "to cut ", "redundan", "restructur"]) {
        "Job cuts or restructuring"
    } else if has(&["contract", " deal ", "partnership", "wins order", "agreement with"]) {
        "Contract or partnership"
    } else if has(&["launch", "unveils", "new product", "rolls out", "approval", "approved"]) {
        "Product launch or approval"
    } else if has(&["results", "earnings", "quarterly", "profit ", "revenue", "half-year", "full-year", "annual result"]) {
        "Results news"
    } else {
        return None;
    })
}

/// The surprise in percent from a results line like "EPS 1.23 (+5.1%)".
pub fn surprise_pct(actual: &str) -> Option<f64> {
    let a = actual.find('(')?;
    let b = actual[a..].find('%')? + a;
    actual[a + 1..b].trim().trim_start_matches('+').parse().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn daily(start_day: i64, closes: &[f64]) -> Vec<Bar> {
        closes.iter().enumerate().map(|(i, c)| Bar::new((start_day + i as i64) * 86400 + 14 * 3600 + 1800, *c, *c, *c, *c, 0.0)).collect()
    }

    #[test]
    fn starts() {
        let b = daily(20000, &[10.0, 11.0, 12.0, 13.0]);
        assert_eq!(start_index(&b, Start::After(20000)), Some(1));
        assert_eq!(start_index(&b, Start::On(20001)), Some(1));
        // Announced after that day's close (21:00 UTC): start from that day's close.
        assert_eq!(start_index(&b, Start::Before(20001 * 86400 + 21 * 3600)), Some(1));
        // Announced before the open: start from the day before.
        assert_eq!(start_index(&b, Start::Before(20001 * 86400 + 12 * 3600)), Some(0));
        assert_eq!(start_index(&b, Start::After(20003)), None);
        // Auckland opens at 21:00 UTC: news three hours into trading starts from the day before.
        let nz: Vec<Bar> = (0..3).map(|i| Bar::new((20000 + i) * 86400 + 21 * 3600, 10.0, 10.0, 10.0, 10.0, 0.0)).collect();
        assert_eq!(start_index(&nz, Start::Before(20002 * 86400)), Some(0));
        assert_eq!(start_index(&nz, Start::Before(20002 * 86400 + 5 * 3600)), Some(1));
    }

    #[test]
    fn excess_and_not_yet() {
        let share: Vec<f64> = (0..30).map(|i| 100.0 + i as f64).collect();
        let mkt: Vec<f64> = (0..30).map(|_| 50.0).collect();
        let o = outcome(&daily(20000, &share), &daily(20000, &mkt), Start::On(20000)).unwrap();
        assert!((o.ret[0].unwrap() - 0.05).abs() < 1e-6);
        assert!((o.ex[1].unwrap() - 0.21).abs() < 1e-6);
        assert_eq!(o.ret[2], None);
        assert_eq!(o.path.len(), 10);
        assert_eq!(o.path[0], 0.0);
    }

    #[test]
    fn verdicts() {
        assert_eq!(stat(&[0.01; 5], &[]).verdict, "too few");
        let noisy: Vec<f64> = (0..40).map(|i| if i % 2 == 0 { 0.05 } else { -0.049 }).collect();
        assert_eq!(stat(&noisy, &noisy).verdict, "no clear link");
        let tiny: Vec<f64> = (0..400).map(|i| 0.002 + if i % 2 == 0 { 0.001 } else { -0.001 }).collect();
        assert_eq!(stat(&tiny, &tiny).verdict, "no clear link");
        let good: Vec<f64> = (0..40).map(|i| 0.02 + if i % 2 == 0 { 0.01 } else { -0.01 }).collect();
        let s = stat(&good, &good);
        assert_eq!(s.verdict, "better than the market");
        assert_eq!(s.beat, 1.0);
        assert!((s.median - 0.02).abs() < 1e-9);
    }

    #[test]
    fn signals_and_surprise() {
        let mut c: Vec<f64> = (0..300).map(|i| 100.0 + (i as f64) * 0.1).collect();
        c.extend((0..20).map(|i| 130.0 - i as f64 * 3.0));
        let s = signals(&daily(20000, &c));
        assert!(s.iter().any(|(_, n)| *n == "RSI under 30 (oversold)"));
        assert!(s.iter().any(|(_, n)| *n == "Crossed below 200-day average"));
        assert!(s.iter().any(|(_, n)| *n == "New 52-week high"));
        assert_eq!(surprise_pct("EPS 1.23 (+5.1%)"), Some(5.1));
        assert_eq!(surprise_pct("EPS 0.5 (-12%)"), Some(-12.0));
        assert_eq!(surprise_pct("EPS 0.5"), None);
        assert_eq!(day_num("1970-01-02"), Some(1));
        assert_eq!(news_kind("Zedcorp agrees to buy Demo Widgets for $2bn"), Some("Takeover or merger"));
        assert_eq!(news_kind("Zedcorp CEO to step down"), Some("New boss or departure"));
        assert_eq!(news_kind("Rain expected tomorrow"), None);
    }
}

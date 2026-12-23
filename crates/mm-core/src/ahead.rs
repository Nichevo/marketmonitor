//! Forecast lines for a share's chart, each from its own daily closes: how far the price usually
//! gets (from how jumpy it is), and four simple ideas of which way it goes. Every method can be
//! tried on the past with [`test_line`] and [`test_range`], using only the prices known at the
//! time, so a forecast can be shown with how far out it has been before.
//!
//! Paths are log moves from the last close, one for each trading day ahead.

use crate::models::{garch11, log_returns, stretch};
use serde::Serialize;
use std::collections::BTreeMap;

/// Closes a forecast needs at the least: about two years of trading days.
pub const NEEDED: usize = 500;
/// Days of history a past try looks back over, and the most tries made.
const TRY_BACK: usize = 3780;
const MOST_TRIES: usize = 120;
/// Stretches that don't overlap, below which past tries say too little.
const FEW: usize = 8;
/// How many usual spreads (standard deviations) hold the middle 80% and 50% of outcomes.
pub const Z80: f64 = 1.2816;
pub const Z50: f64 = 0.6745;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Method {
    /// The recent pace carries on.
    Trend,
    /// The long-run average growth carries on.
    Growth,
    /// Drawn back to its own average of the last year, as fast as such gaps have closed.
    Pull,
    /// What followed the past stretches most like the last three months.
    Similar,
    /// The average of the other four.
    Blend,
}

impl Method {
    pub const ALL: [Method; 5] = [Method::Trend, Method::Growth, Method::Pull, Method::Similar, Method::Blend];

    pub fn key(self) -> &'static str {
        match self {
            Method::Trend => "trend",
            Method::Growth => "growth",
            Method::Pull => "pull",
            Method::Similar => "similar",
            Method::Blend => "blend",
        }
    }
}

/// Days of history the trend's pace is measured over, for a forecast `days` ahead.
pub fn trend_window(days: usize) -> usize {
    (2 * days).clamp(40, 504)
}

/// The forecast path for the next `days`, or None when the method has nothing to say.
pub fn path(m: Method, closes: &[f64], days: usize) -> Option<Vec<f64>> {
    if closes.len() < NEEDED || days == 0 {
        return None;
    }
    let straight = |slope: f64| (1..=days).map(|d| slope * d as f64).collect::<Vec<f64>>();
    match m {
        Method::Trend => Some(straight(slope(&closes[closes.len() - trend_window(days)..]))),
        Method::Growth => {
            let c = &closes[closes.len().saturating_sub(2520)..];
            Some(straight((c.last()? / c.first()?).ln() / (c.len() - 1) as f64))
        }
        Method::Pull => {
            let (gap, keep) = pull(closes)?;
            Some((1..=days).map(|d| gap * (keep.powi(d as i32) - 1.0)).collect())
        }
        Method::Similar => similar(closes, days),
        Method::Blend => {
            let all: Vec<Vec<f64>> = Method::ALL[..4].iter().filter_map(|m| path(*m, closes, days)).collect();
            (all.len() >= 2).then(|| (0..days).map(|d| all.iter().map(|p| p[d]).sum::<f64>() / all.len() as f64).collect())
        }
    }
}

/// Least-squares slope a day of the log closes.
fn slope(closes: &[f64]) -> f64 {
    let n = closes.len() as f64;
    let mx = (n - 1.0) / 2.0;
    let my = closes.iter().map(|c| c.ln()).sum::<f64>() / n;
    let (mut a, mut b) = (0.0, 0.0);
    for (i, c) in closes.iter().enumerate() {
        a += (i as f64 - mx) * (c.ln() - my);
        b += (i as f64 - mx).powi(2);
    }
    if b > 0.0 { a / b } else { 0.0 }
}

/// How far (log) the price sits above its average of the last year, and the part of such a gap
/// left after a day. None when gaps have not been closing. A fit on one year makes the pull look
/// stronger than it is, so it is corrected for that (Kendall's bias).
pub fn pull(closes: &[f64]) -> Option<(f64, f64)> {
    const WINDOW: usize = 252;
    let s = stretch(closes, WINDOW)?;
    let b = (-std::f64::consts::LN_2 / s.half_life?).exp();
    let keep = b + (1.0 + 3.0 * b) / WINDOW as f64;
    (keep < 1.0).then(|| ((closes[closes.len() - 1] / s.mean_price).ln(), keep))
}

const SHAPE: usize = 60;
const SHAPE_STEP: usize = 3;
pub const ALIKE: usize = 12;

/// The middle path of what followed the [`ALIKE`] past stretches of [`SHAPE`] days closest to the
/// latest one (closest in how the price got to where it ended, sizes included).
fn similar(closes: &[f64], days: usize) -> Option<Vec<f64>> {
    let x: Vec<f64> = closes.iter().map(|c| c.ln()).collect();
    let end = x.len() - 1;
    let last = end.checked_sub(days)?;
    if last < SHAPE + NEEDED {
        return None;
    }
    let gap = |e: usize| (1..=SHAPE / SHAPE_STEP).map(|k| ((x[e] - x[e - k * SHAPE_STEP]) - (x[end] - x[end - k * SHAPE_STEP])).powi(2)).sum::<f64>();
    let mut all: Vec<(f64, usize)> = (SHAPE..=last).map(|e| (gap(e), e)).collect();
    all.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut picked: Vec<usize> = Vec::new();
    for (_, e) in all {
        // Stretches a few days apart are the same stretch.
        if picked.iter().all(|p| p.abs_diff(e) >= SHAPE / 2) {
            picked.push(e);
            if picked.len() == ALIKE {
                break;
            }
        }
    }
    if picked.len() < ALIKE {
        return None;
    }
    Some(
        (1..=days)
            .map(|d| {
                let mut v: Vec<f64> = picked.iter().map(|e| x[e + d] - x[*e]).collect();
                v.sort_by(f64::total_cmp);
                (v[ALIKE / 2 - 1] + v[ALIKE / 2]) / 2.0
            })
            .collect(),
    )
}

/// The usual spread (standard deviation, log) of the price after each of the next `days`: from
/// how jumpy it is now (GARCH), settling back to its average of the last five years.
pub fn spread(closes: &[f64], days: usize) -> Option<Vec<f64>> {
    if closes.len() < NEEDED {
        return None;
    }
    let r = log_returns(&closes[closes.len().saturating_sub(1261)..]);
    let (a, b, h) = garch11(&r);
    let usual = r.iter().map(|x| x * x).sum::<f64>() / r.len() as f64;
    // The day after the last one known.
    let next = usual * (1.0 - a - b) + a * r.last()?.powi(2) + b * h.last()?;
    let (mut sum, mut away) = (0.0, next - usual);
    Some(
        (0..days)
            .map(|_| {
                sum += (usual + away).max(0.0);
                away *= a + b;
                sum.sqrt()
            })
            .collect(),
    )
}

/// How a method did on the past, `days` ahead each time.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Test {
    /// Times tried, and how many of those stretches could be laid end to end.
    pub tries: usize,
    pub separate: usize,
    /// Average miss, and the average miss of saying the price won't move (fractions). Lines only.
    pub miss: Option<f64>,
    pub miss_still: Option<f64>,
    /// Share of times the price ended inside the 80% range. Range only.
    pub inside: Option<f64>,
    /// For lines: "better", "same" or "worse" than saying the price won't move, or "few".
    pub verdict: Option<&'static str>,
}

/// The days (indexes) to forecast from: evenly spread, each with enough before and `days` after.
fn starts(n: usize, days: usize) -> Vec<usize> {
    let Some(last) = n.checked_sub(days + 1) else { return vec![] };
    let first = (NEEDED - 1).max(n.saturating_sub(TRY_BACK));
    if last < first {
        return vec![];
    }
    let step = ((last - first) / MOST_TRIES + 1).max(5);
    (first..=last).rev().step_by(step).collect()
}

/// Stretches of `days` that fit end to end in the time the tries cover.
fn separate(from: &[usize], days: usize) -> usize {
    match (from.first(), from.last()) {
        (Some(new), Some(old)) => (new - old) / days + 1,
        _ => 0,
    }
}

/// Tries a line method on the past.
pub fn test_line(m: Method, closes: &[f64], days: usize) -> Option<Test> {
    let (mut miss, mut still, mut from) = (0.0, 0.0, Vec::new());
    for s in starts(closes.len(), days) {
        let Some(p) = path(m, &closes[..=s], days) else { continue };
        let real = closes[s + days] / closes[s];
        miss += (p[days - 1].exp() / real - 1.0).abs();
        still += (1.0 / real - 1.0).abs();
        from.push(s);
    }
    if from.is_empty() {
        return None;
    }
    let (n, sep) = (from.len() as f64, separate(&from, days));
    let verdict = match () {
        _ if sep < FEW => "few",
        _ if miss < still * 0.95 => "better",
        _ if miss > still * 1.05 => "worse",
        _ => "same",
    };
    Some(Test { tries: from.len(), separate: sep, miss: Some(miss / n), miss_still: Some(still / n), inside: None, verdict: Some(verdict) })
}

/// Tries the 80% range on the past.
pub fn test_range(closes: &[f64], days: usize) -> Option<Test> {
    let from = starts(closes.len(), days);
    let hits: Vec<bool> = from.iter().filter_map(|s| Some((closes[s + days] / closes[*s]).ln().abs() <= Z80 * spread(&closes[..=*s], days)?[days - 1])).collect();
    if hits.is_empty() {
        return None;
    }
    let inside = hits.iter().filter(|h| **h).count() as f64 / hits.len() as f64;
    Some(Test { tries: hits.len(), separate: separate(&from, days), inside: Some(inside), ..Default::default() })
}

/// One forecast of a method beside what happened: log moves from the same start, and the week.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Tried {
    pub week: i64,
    pub said: f64,
    pub real: f64,
}

/// How a method's saved forecasts did.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Tally {
    pub tries: usize,
    pub weeks: usize,
    /// Average miss, and the average miss of saying the price won't move (fractions).
    pub miss: f64,
    pub miss_still: f64,
    /// Share of forecasts that had the direction right.
    pub right_way: f64,
    /// "better", "same" or "worse" than saying the price won't move, or "few".
    pub verdict: &'static str,
}

/// Adds up forecasts against what happened. Shares move together, so weeks count as the
/// separate tries: "better" or "worse" needs the gap to be at least twice what chance explains.
pub fn tally(all: &[Tried]) -> Option<Tally> {
    if all.is_empty() {
        return None;
    }
    let (mut miss, mut still, mut right) = (0.0, 0.0, 0usize);
    let mut weeks: BTreeMap<i64, (f64, f64)> = BTreeMap::new();
    for t in all {
        let (m, s) = (((t.said - t.real).exp() - 1.0).abs(), ((-t.real).exp() - 1.0).abs());
        miss += m;
        still += s;
        right += usize::from(t.said * t.real > 0.0);
        let w = weeks.entry(t.week).or_default();
        w.0 += s - m;
        w.1 += 1.0;
    }
    let gains: Vec<f64> = weeks.values().map(|(g, n)| g / n).collect();
    let k = gains.len() as f64;
    let mean = gains.iter().sum::<f64>() / k;
    let error = (gains.iter().map(|g| (g - mean).powi(2)).sum::<f64>() / (k - 1.0).max(1.0) / k).sqrt();
    let verdict = match () {
        _ if gains.len() < FEW => "few",
        _ if mean > 2.0 * error && mean > 1e-9 => "better",
        _ if mean < -2.0 * error && mean < -1e-9 => "worse",
        _ => "same",
    };
    let n = all.len() as f64;
    Some(Tally { tries: all.len(), weeks: gains.len(), miss: miss / n, miss_still: still / n, right_way: right as f64 / n, verdict })
}

/// The Monday (days since 1970) of the week a day is in.
pub fn monday(day: i64) -> i64 {
    day - (day + 3).rem_euclid(7)
}

/// The expected move (fraction) `day` days ahead from the ones option prices give for a few
/// dates: moves grow with the square root of time in between. None past the last date.
pub fn move_by(points: &[(f64, f64)], day: f64) -> Option<f64> {
    let i = points.iter().position(|p| p.0 >= day)?;
    let (d1, s1) = points[i];
    let (d0, s0) = if i > 0 { points[i - 1] } else { (0.0, 0.0) };
    if d1 <= d0 {
        return Some(s1);
    }
    Some((s0 * s0 + (s1 * s1 - s0 * s0) * (day - d0) / (d1 - d0)).max(0.0).sqrt())
}

/// The part of a day's movement (variance) that comes while the market is open, the rest being
/// the jump from one close to the next open. From the last year of (open, close).
pub fn open_part(days: &[(f64, f64)]) -> f64 {
    let d = &days[days.len().saturating_sub(253)..];
    let (mut open, mut shut) = (0.0, 0.0);
    for w in d.windows(2) {
        let ((_, before), (o, c)) = (w[0], w[1]);
        if before > 0.0 && o > 0.0 && c > 0.0 {
            open += (c / o).ln().powi(2);
            shut += (o / before).ln().powi(2);
        }
    }
    if open + shut > 0.0 { (open / (open + shut)).clamp(0.3, 1.0) } else { 1.0 }
}

/// How many trading days ahead the end of each bar is, for days given as (bars still to come,
/// bars in the whole day). `open` is from [`open_part`]. A day already under way (`started`,
/// the first only) has had its overnight jump.
pub fn days_on(days: &[(usize, usize)], open: f64, started: bool) -> Vec<f64> {
    let (mut at, mut out) = (0.0, Vec::new());
    for (i, (left, whole)) in days.iter().enumerate() {
        if i > 0 || !started {
            at += 1.0 - open;
        }
        let each = open / (*whole).max(1) as f64;
        out.extend((1..=*left).map(|k| at + each * k as f64));
        at += each * *left as f64;
    }
    out
}

/// A path's value `at` trading days ahead, in a straight line between one day and the next.
pub fn line_at(path: &[f64], at: f64) -> Option<f64> {
    let i = ((at - 1e-9).max(0.0) as usize).min(path.len().checked_sub(1)?);
    let before = if i > 0 { path[i - 1] } else { 0.0 };
    Some(before + (path[i] - before) * (at - i as f64).min(1.0))
}

/// The same for a spread, which grows with the square root of time.
pub fn spread_at(spread: &[f64], at: f64) -> Option<f64> {
    let squares: Vec<f64> = spread.iter().map(|s| s * s).collect();
    line_at(&squares, at).map(|v| v.max(0.0).sqrt())
}

/// Dates (days since 1970) of the next `n` bars after `last`: each trading day (`week` 5, or 7
/// for markets that never shut).
pub fn next_days(last: i64, n: usize, week: usize) -> Vec<i64> {
    // 1970-01-01 was a Thursday, so (day + 3) % 7 is 0 on Mondays.
    (last + 1..).filter(|d| week == 7 || (d + 3).rem_euclid(7) < 5).take(n).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Made-up closes: a drift a day plus even noise.
    fn walk(n: usize, drift: f64, size: f64, seed: u64) -> Vec<f64> {
        let (mut s, mut p) = (seed, 100.0f64);
        (0..n)
            .map(|_| {
                let z = (0..6).map(|_| { s = s.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407); (s >> 11) as f64 / (1u64 << 53) as f64 }).sum::<f64>() * std::f64::consts::SQRT_2 - 3.0 * std::f64::consts::SQRT_2;
                p *= (drift + size * z).exp();
                p
            })
            .collect()
    }

    #[test]
    fn steady_growth_carries_on() {
        let c: Vec<f64> = (0..1500).map(|i| 50.0 * (0.001 * i as f64).exp()).collect();
        for m in [Method::Trend, Method::Growth, Method::Similar] {
            let p = path(m, &c, 63).unwrap();
            assert_eq!(p.len(), 63);
            assert!((p[62] - 0.063).abs() < 1e-6, "{m:?} {}", p[62]);
            let t = test_line(m, &c, 63).unwrap();
            assert!(t.miss.unwrap() < 1e-6 && t.verdict == Some("better"), "{t:?}");
        }
        assert_eq!(path(Method::Trend, &c[..400], 63), None);
    }

    #[test]
    fn a_stretched_price_is_drawn_back() {
        // Pulled to 100 every day, then pushed to 120.
        let noise = log_returns(&walk(1001, 0.0, 0.01, 7));
        let mut c = vec![100.0f64];
        for z in noise { let l = c[c.len() - 1].ln(); c.push((l + 0.2 * (100f64.ln() - l) + z).exp()); }
        c.push(120.0);
        let p = path(Method::Pull, &c, 126).unwrap();
        assert!(p[0] < 0.0 && p[125] < p[0]);
        assert!((120.0 * p[125].exp() - 100.0).abs() < 4.0, "{}", 120.0 * p[125].exp());
        // A steady climb has no average to go back to.
        let up: Vec<f64> = (0..800).map(|i| 50.0 * (0.001 * i as f64).exp()).collect();
        assert_eq!(pull(&up), None);
    }

    #[test]
    fn the_range_holds_about_four_in_five() {
        let c = walk(3000, 0.0, 0.015, 11);
        let s = spread(&c, 21).unwrap();
        assert!(s.windows(2).all(|w| w[1] > w[0]));
        assert!((s[20] / (0.015 * 21f64.sqrt()) - 1.0).abs() < 0.35, "{}", s[20]);
        let t = test_range(&c, 21).unwrap();
        assert!((0.68..=0.92).contains(&t.inside.unwrap()), "{t:?}");
    }

    #[test]
    fn past_tries_use_only_what_was_known() {
        // Changing everything after a try's start must not change its forecast.
        let c = walk(1200, 0.0002, 0.012, 3);
        for m in Method::ALL {
            let a = path(m, &c[..900], 21);
            let mut d = c.clone();
            d[900..].iter_mut().for_each(|x| *x *= 9.0);
            assert_eq!(a, path(m, &d[..900], 21));
        }
        let s = starts(1200, 21);
        assert!(s.iter().all(|i| *i >= NEEDED - 1 && i + 21 < 1200));
        assert!(starts(505, 21).is_empty());
    }

    #[test]
    fn no_edge_on_a_random_walk() {
        let t = test_line(Method::Trend, &walk(3000, 0.0, 0.015, 5), 63).unwrap();
        assert_ne!(t.verdict, Some("better"), "{t:?}");
        // A year ahead from a few years of prices is too few tries to judge.
        assert_eq!(test_line(Method::Trend, &walk(1500, 0.0, 0.015, 5), 252).unwrap().verdict, Some("few"));
    }

    #[test]
    fn blend_is_the_average() {
        let c = walk(2000, 0.0003, 0.012, 9);
        let parts: Vec<f64> = Method::ALL[..4].iter().filter_map(|m| Some(path(*m, &c, 21)?[20])).collect();
        let b = path(Method::Blend, &c, 21).unwrap()[20];
        assert!((b - parts.iter().sum::<f64>() / parts.len() as f64).abs() < 1e-12);
    }

    #[test]
    fn option_moves_between_dates() {
        let p = [(4.0, 0.02), (16.0, 0.04)];
        assert!((move_by(&p, 1.0).unwrap() - 0.01).abs() < 1e-12);
        assert!((move_by(&p, 16.0).unwrap() - 0.04).abs() < 1e-12);
        assert!(move_by(&p, 10.0).unwrap() > 0.02);
        assert_eq!(move_by(&p, 17.0), None);
    }

    #[test]
    fn saved_forecasts_are_added_up() {
        // Always half of what happened, up and down in turn: closer than no change every week.
        let good: Vec<Tried> = (0..20).map(|w| { let real = if w % 2 == 0 { 0.02 } else { -0.02 }; Tried { week: w, said: real / 2.0, real } }).collect();
        let t = tally(&good).unwrap();
        assert_eq!((t.tries, t.weeks, t.verdict), (20, 20, "better"));
        assert!((t.right_way - 1.0).abs() < 1e-12 && t.miss < t.miss_still);
        let bad: Vec<Tried> = good.iter().map(|x| Tried { said: -x.said, ..*x }).collect();
        assert_eq!(tally(&bad).unwrap().verdict, "worse");
        // Right half the time: no better or worse.
        let mixed: Vec<Tried> = good.iter().map(|x| Tried { said: 0.01, ..*x }).collect();
        assert_eq!(tally(&mixed).unwrap().verdict, "same");
        // Many shares in a few weeks are still only a few weeks.
        let few: Vec<Tried> = (0..60).map(|i| Tried { week: i % 3, ..good[0] }).collect();
        assert_eq!(tally(&few).unwrap().verdict, "few");
        assert_eq!(tally(&[]), None);
        // 1970-01-01 was a Thursday.
        assert_eq!((monday(0), monday(4), monday(10)), (-3, 4, 4));
    }

    #[test]
    fn part_days() {
        // Half of the movement comes overnight.
        let days: Vec<(f64, f64)> = (0..50).map(|i| if i % 2 == 0 { (99.0, 98.01) } else { (99.0, 100.0) }).collect();
        assert!((open_part(&days) - 0.5).abs() < 0.01, "{}", open_part(&days));
        // Two of four bars left today, then a whole day.
        let at = days_on(&[(2, 4), (4, 4)], 0.8, true);
        let want = [0.2, 0.4, 0.8, 1.0, 1.2, 1.4];
        assert!(at.len() == 6 && at.iter().zip(want).all(|(a, b)| (a - b).abs() < 1e-12), "{at:?}");
        assert!((days_on(&[(4, 4)], 0.8, false)[3] - 1.0).abs() < 1e-12);
        let p = [0.01, 0.03];
        for (at, v) in [(0.5, 0.005), (1.0, 0.01), (1.5, 0.02), (2.0, 0.03), (2.4, 0.03)] {
            assert!((line_at(&p, at).unwrap() - v).abs() < 1e-12, "{at}");
        }
        assert_eq!(line_at(&[], 1.0), None);
        assert!((spread_at(&[0.02], 0.25).unwrap() - 0.01).abs() < 1e-12);
    }

    #[test]
    fn weekends_are_skipped() {
        // Day 0 is Thursday 1 January 1970.
        assert_eq!(next_days(0, 3, 5), vec![1, 4, 5]);
        assert_eq!(next_days(0, 3, 7), vec![1, 2, 3]);
    }
}

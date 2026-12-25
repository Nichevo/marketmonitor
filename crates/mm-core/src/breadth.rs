//! Market health: how many of a market's companies are taking part in its move, and which
//! sectors are gaining or losing ground on the rest. Worked out week by week from the members'
//! daily closes, using today's members and weights throughout.

use serde::{Deserialize, Serialize};

const DAY: i64 = 86_400;
const WEEK: i64 = 7 * DAY;
/// Weeks of history kept (two years of daily closes, less a little slack).
pub const WEEKS: usize = 100;
/// Trading days in the "year" behind a 52-week high or low.
const YEAR: usize = 250;
/// Within this much of the year's high (or low) counts as being at it.
pub const NEAR: f64 = 0.02;

/// A company as the history sees it: its weight today and daily closes, oldest first.
pub struct Member<'a> {
    pub sector: &'a str,
    pub weight: f64,
    pub bars: &'a [(i64, f64)],
}

/// One line per week, oldest first, all the same length as `weeks`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct History {
    pub weeks: Vec<i64>,
    /// Share of companies above their own 50- and 200-day averages (None before there is enough
    /// history).
    pub above50: Vec<Option<f64>>,
    pub above200: Vec<Option<f64>>,
    /// Share of companies at a 52-week high, and at a low.
    pub highs: Vec<Option<f64>>,
    pub lows: Vec<Option<f64>>,
    /// The members together, the bigger counting for more, starting at 100.
    pub market: Vec<f64>,
    /// The same with every company counting alike.
    pub equal: Vec<f64>,
    pub sectors: Vec<(String, Vec<f64>)>,
}

/// A question about a close and the closes up to it.
type Test<'a> = &'a dyn Fn(f64, &[(i64, f64)]) -> bool;

/// Number of bars up to `t` (two hours of slack for daylight saving), or None when the newest
/// of them is over ten days old: not listed yet, or no longer trading.
fn upto(bars: &[(i64, f64)], t: i64) -> Option<usize> {
    let n = bars.partition_point(|b| b.0 <= t + 7_200);
    (n > 0 && t - bars[n - 1].0 <= 10 * DAY).then_some(n)
}

fn mean(b: &[(i64, f64)]) -> f64 {
    b.iter().map(|x| x.1).sum::<f64>() / b.len() as f64
}

/// The share of members for which `test` says yes, among those with `days` of closes. None when
/// fewer than half have that many.
fn share(members: &[Member], t: i64, days: usize, test: impl Fn(f64, &[(i64, f64)]) -> bool) -> Option<f64> {
    let (mut n, mut yes) = (0usize, 0usize);
    for m in members {
        let Some(i) = upto(m.bars, t).filter(|i| *i >= days) else { continue };
        n += 1;
        yes += usize::from(test(m.bars[i - 1].1, &m.bars[i - days..i]));
    }
    (n > 0 && n * 2 >= members.len()).then_some(yes as f64 / n as f64)
}

/// A path starting at 100 from each week's return, the members weighing `weight` at that week's
/// start. Members missing at either end sit the week out.
fn path(members: &[&Member], weeks: &[i64], equal: bool) -> Vec<f64> {
    let mut level = 100.0;
    let mut out = vec![level];
    for w in weeks.windows(2) {
        let (mut sum, mut moved) = (0.0, 0.0);
        for m in members {
            let (Some(a), Some(b), Some(last)) = (upto(m.bars, w[0]), upto(m.bars, w[1]), m.bars.last()) else { continue };
            let (a, b) = (m.bars[a - 1].1, m.bars[b - 1].1);
            // Today's weight with the price moves since undone.
            let weight = if equal { 1.0 } else { m.weight * a / last.1 };
            sum += weight;
            moved += weight * (b / a - 1.0);
        }
        if sum > 0.0 {
            level *= 1.0 + moved / sum;
        }
        out.push(level);
    }
    out
}

/// Two years of weekly breadth and sector paths, ending at `last` (Unix seconds).
pub fn history(members: &[Member], last: i64) -> History {
    let first = members.iter().filter_map(|m| m.bars.first()).map(|b| b.0).min().unwrap_or(last);
    let weeks: Vec<i64> = (0..WEEKS as i64).rev().map(|k| last - k * WEEK).filter(|t| *t >= first).collect();
    if weeks.is_empty() {
        return History::default();
    }
    let each = |days: usize, test: Test| weeks.iter().map(|t| share(members, *t, days, test)).collect::<Vec<_>>();
    let high = |b: &[(i64, f64)]| b.iter().map(|x| x.1).fold(f64::MIN, f64::max);
    let low = |b: &[(i64, f64)]| b.iter().map(|x| x.1).fold(f64::MAX, f64::min);
    let mut names: Vec<&str> = members.iter().map(|m| m.sector).collect();
    names.sort_unstable();
    names.dedup();
    let all: Vec<&Member> = members.iter().collect();
    History {
        above50: each(50, &|c, b| c > mean(b)),
        above200: each(200, &|c, b| c > mean(b)),
        highs: each(YEAR, &|c, b| c >= high(b) * (1.0 - NEAR)),
        lows: each(YEAR, &|c, b| c <= low(b) * (1.0 + NEAR)),
        market: path(&all, &weeks, false),
        equal: path(&all, &weeks, true),
        sectors: names.into_iter().map(|s| (s.to_string(), path(&members.iter().filter(|m| m.sector == s).collect::<Vec<_>>(), &weeks, false))).collect(),
        weeks,
    }
}

/// Where a sector sits on the rotation map at one moment.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Spot {
    pub t: i64,
    /// Ahead of the market (+) or behind it (−) over the longer stretch.
    pub long: f64,
    /// The same over the recent stretch.
    pub short: f64,
}

/// How a path did against the market over the `n` weeks to position `i`.
fn lead(sector: &[f64], market: &[f64], i: usize, n: usize) -> Option<f64> {
    let j = i.checked_sub(n)?;
    Some((sector.get(i)? / sector.get(j)?) / (market.get(i)? / market.get(j)?) - 1.0)
}

/// A sector's last `tail` weekly spots, oldest first.
pub fn trail(h: &History, sector: &[f64], short: usize, long: usize, tail: usize) -> Vec<Spot> {
    let n = h.weeks.len();
    (n.saturating_sub(tail)..n).filter_map(|i| Some(Spot { t: h.weeks[i], long: lead(sector, &h.market, i, long)?, short: lead(sector, &h.market, i, short)? })).collect()
}

/// The corner of the map a spot is in.
pub fn corner(s: &Spot) -> &'static str {
    match (s.long >= 0.0, s.short >= 0.0) {
        (true, true) => "leading",
        (true, false) => "slipping",
        (false, false) => "lagging",
        (false, true) => "catching up",
    }
}

/// Sectors placed against each other again and again over a stretch.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Race {
    /// The moment the stretch starts, and each moment the order is taken.
    pub start: i64,
    pub times: Vec<i64>,
    /// The market's own change since the start at each moment.
    pub market: Vec<f64>,
    /// First the one that is first now.
    pub runners: Vec<Runner>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Runner {
    pub sector: String,
    /// Change since the start, and the place that gives it (1 = best), at each moment.
    pub change: Vec<f64>,
    pub place: Vec<usize>,
}

/// The order of the sectors by their change since `weeks` ago, taken every `step` weeks up to
/// now. None when the history is too short. `skip` names a group that isn't a sector.
pub fn race(h: &History, weeks: usize, step: usize, skip: &str) -> Option<Race> {
    let step = step.max(1);
    let last = h.weeks.len().checked_sub(1)?;
    let start = last.checked_sub(weeks)?;
    let mut at: Vec<usize> = (0..).map_while(|k| last.checked_sub(k * step)).take_while(|i| *i > start).collect();
    at.reverse();
    let since = |p: &[f64]| -> Option<Vec<f64>> {
        let from = *p.get(start).filter(|x| **x > 0.0)?;
        at.iter().map(|i| Some(p.get(*i)? / from - 1.0)).collect()
    };
    let mut runners: Vec<Runner> = h.sectors.iter().filter(|s| s.0 != skip).filter_map(|(s, p)| Some(Runner { sector: s.clone(), change: since(p)?, place: vec![] })).collect();
    for k in 0..at.len() {
        let mut order: Vec<usize> = (0..runners.len()).collect();
        order.sort_by(|a, b| runners[*b].change[k].total_cmp(&runners[*a].change[k]));
        for (place, i) in order.into_iter().enumerate() {
            runners[i].place.push(place + 1);
        }
    }
    runners.sort_by_key(|r| r.place.last().copied());
    (!at.is_empty() && !runners.is_empty()).then_some(Race { start: h.weeks[start], times: at.iter().map(|i| h.weeks[*i]).collect(), market: since(&h.market)?, runners })
}

/// Whether many companies made the move or only a few. `change` is the market's move, `average`
/// the plain average company's, `up` and `down` how many rose and fell.
pub fn verdict(change: f64, average: f64, up: usize, down: usize) -> &'static str {
    let n = (up + down).max(1) as f64;
    let (rose, fell) = (up as f64 / n, down as f64 / n);
    if change.abs() < 0.0025 {
        return if rose >= 0.6 { "Flat, but most rose" } else if fell >= 0.6 { "Flat, but most fell" } else { "Flat" };
    }
    let (with, word) = if change > 0.0 { (rose, true) } else { (fell, false) };
    // The average company's move as a part of the market's.
    let part = average / change;
    match (with >= 0.6 && part >= 0.6, with < 0.5 || part <= 0.25, word) {
        (true, _, true) => "Broad rise",
        (true, _, false) => "Broad fall",
        (_, true, true) => "Narrow rise",
        (_, true, false) => "Narrow fall",
        (_, _, true) => "Mixed rise",
        (_, _, false) => "Mixed fall",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LAST: i64 = 1_936_641_600;

    #[test]
    fn sectors_change_places() {
        let h = History {
            weeks: (0..9).collect(),
            market: vec![100.0; 9],
            // One jumps early, one climbs all the way.
            sectors: vec![
                ("Early".into(), vec![50.0, 100.0, 120.0, 120.0, 120.0, 120.0, 120.0, 120.0, 120.0]),
                ("Steady".into(), (0..9).map(|i| 100.0 + 5.0 * (i as f64 - 1.0)).collect()),
                ("Other".into(), vec![1.0; 9]),
            ],
            ..Default::default()
        };
        let r = race(&h, 7, 2, "Other").unwrap();
        assert_eq!((r.start, r.times.as_slice()), (1, [2, 4, 6, 8].as_slice()));
        assert_eq!(r.runners[0].sector, "Steady");
        assert_eq!(r.runners[0].place, [2, 2, 1, 1]);
        assert_eq!(r.runners[1].place, [1, 1, 2, 2]);
        assert!((r.runners[1].change[3] - 0.2).abs() < 1e-9);
        assert_eq!(race(&h, 9, 1, "Other"), None);
        assert_eq!(race(&History::default(), 4, 1, ""), None);
    }

    /// Made-up closes for `n` days to LAST, `f` giving the price on each.
    fn bars(n: usize, f: impl Fn(usize) -> f64) -> Vec<(i64, f64)> {
        (0..n).map(|i| (LAST - (n - 1 - i) as i64 * DAY, f(i))).collect()
    }

    fn near(a: f64, b: f64) {
        assert!((a - b).abs() < 1e-9, "{a} vs {b}");
    }

    #[test]
    fn counts_companies_above_their_averages() {
        let (up, down) = (bars(600, |i| 100.0 + i as f64), bars(600, |i| 1000.0 - i as f64));
        let m = [Member { sector: "A", weight: 0.9, bars: &up }, Member { sector: "B", weight: 0.1, bars: &down }];
        let h = history(&m, LAST);
        assert_eq!(h.weeks.len(), 86);
        assert_eq!((h.above50.last(), h.above200.last()), (Some(&Some(0.5)), Some(&Some(0.5))));
        assert_eq!((h.highs.last(), h.lows.last()), (Some(&Some(0.5)), Some(&Some(0.5))));
        // Not enough days yet at the start.
        assert_eq!(h.above200[0], None);
        assert_eq!(history(&[], LAST).above50, vec![None]);
    }

    #[test]
    fn paths_follow_weights_and_newcomers_wait() {
        // One doubles over the last 100 days, the other stays put.
        let (a, b) = (bars(101, |i| 100.0 + i as f64), bars(101, |_| 50.0));
        let m = [Member { sector: "A", weight: 0.5, bars: &a }, Member { sector: "B", weight: 0.5, bars: &b }];
        let h = history(&m, LAST);
        // 98 days back the first cost 102: together they went from 0.51 / 2 + 0.5 to 1.
        near(h.market.last().unwrap() / 100.0, 1.0 / (0.5 * 102.0 / 200.0 + 0.5));
        near(h.sectors[0].1.last().unwrap() / 100.0, 200.0 / 102.0);
        near(*h.sectors[1].1.last().unwrap(), 100.0);
        // A share listed last week changes nothing before it.
        let new = bars(5, |i| 10.0 * (i + 1) as f64);
        let with = [Member { sector: "A", weight: 0.5, bars: &a }, Member { sector: "A", weight: 0.5, bars: &new }];
        near(*history(&with, LAST).sectors[0].1.last().unwrap(), 100.0 * 200.0 / 102.0);
    }

    #[test]
    fn rotation_reads_both_stretches() {
        let n = 30;
        let h = History { weeks: (0..n).collect(), market: vec![100.0; n as usize], ..Default::default() };
        // Behind for months, up lately.
        let s: Vec<f64> = (0..n as usize).map(|i| if i < 26 { 200.0 - 4.0 * i as f64 } else { 100.0 + 4.0 * (i - 25) as f64 }).collect();
        let t = trail(&h, &s, 4, 13, 8);
        assert_eq!(t.len(), 8);
        let last = t.last().unwrap();
        near(last.short, 116.0 / 100.0 - 1.0);
        near(last.long, 116.0 / 136.0 - 1.0);
        assert_eq!(corner(last), "catching up");
        assert_eq!(corner(&t[0]), "lagging");
        assert!(trail(&h, &s, 4, 50, 8).is_empty());
    }

    #[test]
    fn verdicts() {
        assert_eq!(verdict(0.05, 0.05, 80, 20), "Broad rise");
        assert_eq!(verdict(0.05, 0.005, 45, 55), "Narrow rise");
        assert_eq!(verdict(0.05, 0.02, 58, 42), "Mixed rise");
        assert_eq!(verdict(-0.04, -0.05, 10, 90), "Broad fall");
        assert_eq!(verdict(-0.04, 0.01, 60, 40), "Narrow fall");
        assert_eq!(verdict(0.0, 0.01, 70, 30), "Flat, but most rose");
        assert_eq!(verdict(0.0, 0.0, 0, 0), "Flat");
    }
}

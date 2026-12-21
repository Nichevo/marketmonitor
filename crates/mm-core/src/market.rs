//! A market taken apart: how much each member of an index weighs, how far it moved over a
//! period, how much of the index's move it explains, and the same by sector.
//!
//! Index makers don't publish full weights for free, so weights are worked out: the biggest
//! members' real weights come from a fund that tracks the index, and the rest share what is left
//! in proportion to their market value (never more than the smallest known weight, because the
//! fund lists its members largest first).

use serde::{Deserialize, Serialize};

/// Periods a page can show. The day's change uses the previous close.
pub const PERIODS: [&str; 9] = ["1D", "1W", "1M", "3M", "6M", "YTD", "1Y", "3Y", "5Y"];

pub fn period_index(p: &str) -> usize {
    PERIODS.iter().position(|x| x.eq_ignore_ascii_case(p)).unwrap_or(0)
}

/// The moment each period starts, counted back from the market's latest price at `last`
/// (Unix seconds).
/// 1D has none here.
pub fn period_starts(last: i64) -> [Option<i64>; 9] {
    use chrono::{DateTime, Datelike, Months, NaiveDate};
    let Some(now) = DateTime::from_timestamp(last, 0) else { return [None; 9] };
    let back = |m: u32| now.checked_sub_months(Months::new(m)).map(|d| d.timestamp());
    let jan1 = NaiveDate::from_ymd_opt(now.year(), 1, 1).and_then(|d| d.and_hms_opt(0, 0, 0)).map(|d| d.and_utc().timestamp() - 1);
    [None, Some(last - 7 * 86_400), back(1), back(3), back(6), jan1, back(12), back(36), back(60)]
}

/// The close a period is measured from: the last one at or before its start. Two hours of slack
/// cover daylight saving. Histories cut to a fixed length can begin a few days after the start;
/// their first close then stands in. None when the share wasn't listed yet.
pub fn close_at(bars: &[(i64, f64)], start: i64) -> Option<f64> {
    let i = bars.partition_point(|b| b.0 <= start + 7_200);
    if i > 0 {
        return Some(bars[i - 1].1);
    }
    bars.first().filter(|b| b.0 - start <= 8 * 86_400).map(|b| b.1)
}

/// The start close of every period, from a year of daily closes and five years of weekly ones.
/// `last` is the market's latest price, the same for every member, so they all count from the
/// same day even when one's newest close is missing.
pub fn start_closes(last: i64, daily: &[(i64, f64)], weekly: &[(i64, f64)]) -> [Option<f64>; 9] {
    period_starts(last).map(|s| s.and_then(|s| close_at(daily, s).or_else(|| close_at(weekly, s))))
}

/// Index weights (adding up to 1). `known` holds (member, weight) pairs taken from an index fund;
/// the others split the rest by `size`, each held at or below the smallest known weight.
/// Members with no size and no known weight weigh nothing.
pub fn weights(size: &[Option<f64>], known: &[(usize, f64)]) -> Vec<f64> {
    let n = size.len();
    let mut w = vec![0.0; n];
    let known: Vec<(usize, f64)> = known.iter().copied().filter(|(i, x)| *i < n && *x > 0.0).collect();
    let mut open: Vec<usize> = (0..n).filter(|i| size[*i].is_some_and(|s| s > 0.0) && !known.iter().any(|(k, _)| k == i)).collect();
    for (i, x) in &known {
        w[*i] = *x;
    }
    let sum: f64 = known.iter().map(|k| k.1).sum();
    let cap = if known.is_empty() { f64::INFINITY } else { known.iter().map(|k| k.1).fold(f64::INFINITY, f64::min) };
    let mut left = (1.0 - sum).max(0.0);
    // Hand out what is left by size; anyone over the cap is held there and the rest share again.
    while !open.is_empty() && left > 0.0 {
        let total: f64 = open.iter().filter_map(|i| size[*i]).sum();
        let over: Vec<usize> = open.iter().copied().filter(|i| left * size[*i].unwrap_or(0.0) / total > cap).collect();
        if over.is_empty() {
            for i in &open {
                w[*i] = left * size[*i].unwrap_or(0.0) / total;
            }
            break;
        }
        for i in &over {
            w[*i] = cap;
            left -= cap;
        }
        open.retain(|i| !over.contains(i));
    }
    let total: f64 = w.iter().sum();
    if total > 0.0 {
        w.iter_mut().for_each(|x| *x /= total);
    }
    w
}

/// One member as the calculation sees it.
#[derive(Debug, Clone, Default)]
pub struct Input {
    pub sector: String,
    /// Weight today (they add up to 1).
    pub weight: f64,
    /// Change over the period as a fraction; None when it wasn't trading at the start.
    pub change: Option<f64>,
    /// Market value now, counted once per company.
    pub value: Option<f64>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct SectorSum {
    pub sector: String,
    pub count: usize,
    pub weight: f64,
    /// The sector's own move: its members' moves, the bigger counting for more.
    pub change: Option<f64>,
    /// Percentage points (as a fraction) it added to the market's move.
    pub contribution: Option<f64>,
    pub up: usize,
    pub down: usize,
    pub value: f64,
    /// Market value gained or lost over the period.
    pub value_change: f64,
    /// Largest gain and fall: positions in the input.
    pub best: Option<usize>,
    pub worst: Option<usize>,
}

#[derive(Debug, Clone, Default)]
pub struct Breakdown {
    /// Each member's contribution to the market's move, in input order.
    pub contribution: Vec<Option<f64>>,
    pub sectors: Vec<SectorSum>,
    /// All members together (`sector` is empty).
    pub total: SectorSum,
    /// The plain average move: every company counts the same.
    pub average: Option<f64>,
    /// How much of the market the ten biggest members make up.
    pub top10: f64,
}

/// Splits a market's move between its members and sectors. A member's contribution is its weight
/// at the start of the period times its move; starting weights are today's with the move undone.
/// Members that weren't trading at the start are left out of the move.
pub fn breakdown(m: &[Input]) -> Breakdown {
    let start: Vec<f64> = m.iter().map(|x| x.change.filter(|c| *c > -1.0).map_or(0.0, |c| x.weight / (1.0 + c))).collect();
    let base: f64 = start.iter().sum();
    let contribution: Vec<Option<f64>> = m.iter().zip(&start).map(|(x, s)| x.change.filter(|_| *s > 0.0 && base > 0.0).map(|c| s / base * c)).collect();
    let sum = |sector: Option<&str>| {
        let mut r = SectorSum { sector: sector.unwrap_or("").to_string(), ..Default::default() };
        let (mut s0, mut moved) = (0.0, 0.0);
        for (i, x) in m.iter().enumerate().filter(|(_, x)| sector.is_none_or(|s| x.sector == s)) {
            r.count += 1;
            r.weight += x.weight;
            r.value += x.value.unwrap_or(0.0);
            let Some(c) = x.change.filter(|c| *c > -1.0) else { continue };
            r.value_change += x.value.map_or(0.0, |v| v - v / (1.0 + c));
            r.up += usize::from(c > 0.0);
            r.down += usize::from(c < 0.0);
            s0 += start[i];
            moved += start[i] * c;
            if r.best.is_none_or(|b| m[b].change < x.change) {
                r.best = Some(i);
            }
            if r.worst.is_none_or(|b| m[b].change > x.change) {
                r.worst = Some(i);
            }
        }
        if s0 > 0.0 {
            r.change = Some(moved / s0);
            r.contribution = Some(moved / base);
        }
        r
    };
    let mut names: Vec<&str> = m.iter().map(|x| x.sector.as_str()).collect();
    names.sort_unstable();
    names.dedup();
    let mut sectors: Vec<SectorSum> = names.into_iter().map(|s| sum(Some(s))).collect();
    sectors.sort_by(|a, b| b.weight.total_cmp(&a.weight));
    let moves: Vec<f64> = m.iter().filter_map(|x| x.change).collect();
    let mut by_weight: Vec<f64> = m.iter().map(|x| x.weight).collect();
    by_weight.sort_by(|a, b| b.total_cmp(a));
    Breakdown {
        total: sum(None),
        average: (!moves.is_empty()).then(|| moves.iter().sum::<f64>() / moves.len() as f64),
        top10: by_weight.iter().take(10).sum(),
        contribution,
        sectors,
    }
}

/// The share-market sector a private company belongs with. Private companies come labelled by
/// line of business ("Data and Analytics"), listed ones by the eleven market sectors.
pub fn listed_sector(private: &str) -> &'static str {
    match private {
        "Artificial Intelligence" | "Data and Analytics" | "Software" | "Hardware" | "Privacy and Security" | "Apps" | "Consumer Electronics" | "Sales and Marketing" | "Information Technology" | "Internet Services" | "Mobile" | "Platforms" => "Technology",
        "Financial Services" | "Blockchain and Crypto" | "Payments" | "Lending and Investments" => "Financial Services",
        "Biotechnology" | "Health Care" => "Healthcare",
        "Energy" | "Natural Resources" => "Energy",
        "Government and Military" | "Transportation" | "Supply Chain and Logistics" | "Manufacturing" | "Space" | "Science and Engineering" | "Administrative Services" | "Professional Services" => "Industrials",
        "Messaging and Telecommunications" | "Media and Entertainment" | "Gaming" | "Content and Publishing" | "Advertising" | "Video" | "Music and Audio" => "Communication Services",
        "Commerce and Shopping" | "Travel and Tourism" | "Clothing and Apparel" | "Sports" => "Consumer Cyclical",
        "Consumer Goods" | "Food and Beverage" | "Education" | "Agriculture and Farming" => "Consumer Defensive",
        "Real Estate" => "Real Estate",
        "Sustainability" => "Utilities",
        _ => "Other",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DAY: i64 = 86_400;

    fn near(a: f64, b: f64) {
        assert!((a - b).abs() < 1e-9, "{a} vs {b}");
    }

    #[test]
    fn closes_at_period_starts() {
        // 15 May 2031, 20:00 UTC, with a close every day for 400 days.
        let last = 1_936_641_600;
        let daily: Vec<(i64, f64)> = (0..400).map(|i| (last - (399 - i) * DAY, i as f64)).collect();
        let s = start_closes(last, &daily, &[]);
        assert_eq!(s[0], None);
        assert_eq!(s[1], Some(392.0));
        assert_eq!(s[2], Some(399.0 - 30.0));
        assert_eq!(s[6], Some(399.0 - 365.0));
        // Three years back needs the weekly history; there is none here.
        assert_eq!(s[7], None);
        let weekly: Vec<(i64, f64)> = (0..261).map(|i| (last - (260 - i) * 7 * DAY, 1000.0 + i as f64)).collect();
        let s = start_closes(last, &daily, &weekly);
        assert!(s[7].is_some_and(|x| x > 1000.0));
        // Yahoo's five years of weeks start a few days late: the first week stands in.
        assert_eq!(s[8], Some(1000.0));
    }

    #[test]
    fn new_listings_have_no_start() {
        let bars = [(100 * DAY, 5.0), (101 * DAY, 6.0)];
        assert_eq!(close_at(&bars, 50 * DAY), None);
        assert_eq!(close_at(&bars, 100 * DAY), Some(5.0));
        assert_eq!(close_at(&bars, 95 * DAY), Some(5.0));
        assert_eq!(close_at(&[], 0), None);
    }

    #[test]
    fn weights_by_size_alone() {
        let w = weights(&[Some(60.0), Some(40.0), None], &[]);
        near(w[0], 0.6);
        near(w[1], 0.4);
        near(w[2], 0.0);
    }

    #[test]
    fn known_weights_hold_and_cap_the_rest() {
        // The third is a giant whose main listing is elsewhere: it isn't among the fund's
        // biggest, so it can't weigh more than the smallest of them.
        let w = weights(&[Some(50.0), Some(20.0), Some(500.0), Some(30.0), Some(20.0), Some(10.0), Some(10.0)], &[(0, 0.5), (1, 0.2)]);
        near(w[0], 0.5);
        near(w[1], 0.2);
        near(w[2], 0.2);
        near(w[3], 0.1 * 30.0 / 70.0);
        near(w.iter().sum::<f64>(), 1.0);
    }

    #[test]
    fn everyone_capped_still_adds_up() {
        let w = weights(&[Some(1.0), Some(1.0)], &[(0, 0.1)]);
        near(w[0], 0.5);
        near(w[1], 0.5);
        assert_eq!(weights(&[None], &[]), vec![0.0]);
    }

    fn inp(sector: &str, weight: f64, change: Option<f64>, value: f64) -> Input {
        Input { sector: sector.into(), weight, change, value: Some(value) }
    }

    #[test]
    fn contributions_add_up_to_the_move() {
        // Started at 100 + 100 + 50; ended at 150 + 75 + 50 = 275, a rise of 10%.
        let m = [inp("A", 150.0 / 275.0, Some(0.5), 150.0), inp("B", 75.0 / 275.0, Some(-0.25), 75.0), inp("B", 50.0 / 275.0, Some(0.0), 50.0)];
        let b = breakdown(&m);
        near(b.total.change.unwrap(), 0.10);
        near(b.contribution[0].unwrap(), 50.0 / 250.0);
        near(b.contribution[1].unwrap(), -25.0 / 250.0);
        near(b.contribution.iter().flatten().sum::<f64>(), 0.10);
        assert_eq!(b.sectors[0].sector, "A");
        let s = &b.sectors[1];
        near(s.change.unwrap(), -25.0 / 150.0);
        near(s.value_change, -25.0);
        assert_eq!((s.count, s.up, s.down, s.worst, s.best), (2, 0, 1, Some(1), Some(2)));
        near(b.sectors.iter().filter_map(|s| s.contribution).sum::<f64>(), 0.10);
        near(b.average.unwrap(), 0.25 / 3.0);
        near(b.top10, 1.0);
    }

    #[test]
    fn newcomers_are_left_out_of_the_move() {
        let b = breakdown(&[inp("A", 0.5, Some(0.1), 10.0), inp("A", 0.5, None, 10.0)]);
        near(b.total.change.unwrap(), 0.1);
        assert_eq!(b.contribution[1], None);
        assert_eq!(b.total.count, 2);
        let none = breakdown(&[]);
        assert_eq!(none.total.change, None);
        assert_eq!(none.average, None);
    }

    #[test]
    fn private_lines_of_business_map_to_sectors() {
        assert_eq!(listed_sector("Data and Analytics"), "Technology");
        assert_eq!(listed_sector("Government and Military"), "Industrials");
        assert_eq!(listed_sector("Something new"), "Other");
    }
}

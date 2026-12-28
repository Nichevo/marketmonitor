//! Short selling: how much of a company has been sold by people who borrowed the shares, betting
//! on a lower price. Figures are a share of all its shares in percent, by day since 1970.

use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

const WEEK: i64 = 7;
const MONTH: i64 = 30;
/// Every day this far back is kept, and one a week for the year before.
const DAILY: i64 = 35;
const YEAR: i64 = 366;

/// One share in a day's report.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Short {
    pub symbol: String,
    pub name: String,
    /// Shares sold short, and all there are.
    pub sold: f64,
    pub issued: f64,
    /// The first as a percentage of the second.
    pub pct: f64,
}

/// One US share as Yahoo's screener has it, from the exchanges' report every two weeks.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct UsShort {
    pub symbol: String,
    pub name: String,
    /// Percent of all the company's shares.
    pub pct: f64,
    /// Percent more or fewer shares sold short than in the report before.
    pub change: Option<f64>,
    /// Days of ordinary trading to buy them all back.
    pub cover: Option<f64>,
    /// What the company is worth, in US dollars.
    pub value: f64,
}

/// What was sold short a report ago, in percent of all shares, worked back from the change since.
pub fn report_before(pct: f64, change: Option<f64>) -> Option<f64> {
    change.filter(|c| *c > -99.0 && *c < 10_000.0).map(|c| pct / (1.0 + c / 100.0))
}

/// The days worth downloading out of those published, newest first: every day of the last five
/// weeks, then the last one in each week for a year, without those already `here`.
pub fn wanted(published: &[i64], here: &BTreeSet<i64>) -> Vec<i64> {
    let all: BTreeSet<i64> = published.iter().copied().collect();
    let Some(last) = all.last().copied() else { return vec![] };
    // Day 0 was a Thursday; weeks are counted from Mondays.
    let week = |d: i64| (d + 3).div_euclid(WEEK);
    let ends_week = |d: &i64| all.range(d + 1..).next().is_none_or(|n| week(*n) != week(*d));
    all.iter().rev().filter(|d| **d > last - DAILY || (**d > last - YEAR && ends_week(d))).filter(|d| !here.contains(d)).copied().collect()
}

/// How many points more (or fewer) are sold short than `back` days before the last figure. None
/// when the figures don't reach back that far.
pub fn change(points: &[(i64, f64)], back: i64) -> Option<f64> {
    let (day, now) = *points.last()?;
    let i = points.partition_point(|p| p.0 <= day - back);
    // Holidays leave gaps, so the figure that stood then may be some days older.
    let then = points.get(i.checked_sub(1)?).filter(|p| p.0 >= day - back - 10)?;
    Some(now - then.1)
}

pub fn week_change(points: &[(i64, f64)]) -> Option<f64> {
    change(points, WEEK)
}

pub fn month_change(points: &[(i64, f64)]) -> Option<f64> {
    change(points, MONTH)
}

/// Whether short sellers have piled in: at least `rise` points more in a month. Gives the rise.
pub fn piled_in(points: &[(i64, f64)], rise: f64) -> Option<f64> {
    month_change(points).filter(|c| rise > 0.0 && *c >= rise)
}

/// Days of ordinary trading it would take the short sellers to buy everything back.
pub fn days_to_cover(sold: f64, a_day: Option<f64>) -> Option<f64> {
    a_day.filter(|v| *v > 0.0 && sold > 0.0).map(|v| sold / v)
}

/// How much that is, in words: most companies have under 1% sold short, and only a few over 10%.
pub fn level(pct: f64) -> &'static str {
    match pct {
        p if p < 1.0 => "hardly any",
        p if p < 4.0 => "not unusual",
        p if p < 8.0 => "a lot",
        _ => "one of the highest",
    }
}

/// The same for US shares, where far more is sold short: by the share's place among the others.
pub fn level_by_rank(rank: usize, of: usize) -> &'static str {
    match rank as f64 / of.max(1) as f64 {
        p if p <= 0.05 => "one of the highest",
        p if p <= 0.2 => "a lot",
        p if p <= 0.7 => "not unusual",
        _ => "less than most",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_year_of_weeks_and_a_month_of_days() {
        // Every weekday for two years. Day 4 was a Monday.
        let all: Vec<i64> = (0..730).filter(|d| (d + 3) % 7 < 5).collect();
        let last = *all.last().unwrap();
        let got = wanted(&all, &BTreeSet::new());
        assert_eq!(got[0], last);
        assert!(got.windows(2).all(|w| w[0] > w[1]));
        let (new, old): (Vec<i64>, Vec<i64>) = got.iter().partition(|d| **d > last - 35);
        assert_eq!(new.len(), 25);
        // Fridays only, for the rest of the year.
        assert!(old.iter().all(|d| (d + 3) % 7 == 4) && (46..=48).contains(&old.len()), "{}", old.len());
        // The next day, only what is new.
        let here: BTreeSet<i64> = got.into_iter().collect();
        assert!(wanted(&all, &here).is_empty());
        assert_eq!(wanted(&[&all[..], &[last + 3]].concat(), &here), [last + 3]);
        assert!(wanted(&[], &here).is_empty());
    }

    #[test]
    fn a_week_that_ends_early_counts_its_last_day() {
        // Two weeks long ago, the first without its Friday.
        let got = wanted(&[4, 5, 6, 7, 11, 12, 13, 14, 15, 100], &BTreeSet::new());
        assert_eq!(got, [100, 15, 7]);
    }

    #[test]
    fn changes_go_by_the_figure_that_stood_then() {
        let p = [(100, 2.0), (128, 3.0), (135, 3.5), (140, 5.0)];
        assert_eq!(week_change(&p), Some(2.0));
        assert_eq!(month_change(&p), Some(3.0));
        assert_eq!(change(&p, 90), None);
        // Too long ago to stand for a week before.
        assert_eq!(week_change(&[(100, 2.0), (140, 5.0)]), None);
        assert_eq!(week_change(&[]), None);
        assert_eq!((piled_in(&p, 1.0), piled_in(&p, 3.5), piled_in(&p, 0.0)), (Some(3.0), None, None));
    }

    #[test]
    fn days_to_buy_them_back() {
        assert_eq!(days_to_cover(6_000_000.0, Some(1_500_000.0)), Some(4.0));
        assert_eq!(days_to_cover(6_000_000.0, None), None);
        assert_eq!(days_to_cover(0.0, Some(10.0)), None);
        assert_eq!((level(0.2), level(2.0), level(5.0), level(12.0)), ("hardly any", "not unusual", "a lot", "one of the highest"));
    }

    #[test]
    fn a_place_in_words() {
        assert_eq!([1, 100, 400, 900].map(|r| level_by_rank(r, 1000)), ["one of the highest", "a lot", "not unusual", "less than most"]);
    }

    #[test]
    fn worked_back_a_report() {
        assert_eq!(report_before(6.0, Some(20.0)), Some(5.0));
        assert_eq!(report_before(6.0, None), None);
        assert_eq!(report_before(6.0, Some(-100.0)), None);
    }
}

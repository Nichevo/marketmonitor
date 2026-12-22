//! Economic indicators: turning a published series into what is shown (as published, change
//! over a year, or change since the last figure), and a summary of where the latest figure
//! sits against its own history.

use chrono::{Datelike, Duration, NaiveDate};
use serde::{Deserialize, Serialize};

pub type Point = (NaiveDate, f64);

/// How a published series becomes the figure shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Make {
    /// As published (rates, unemployment, growth already in percent).
    Level,
    /// Percent change on a year earlier (price indices).
    Yoy,
    /// Change since the previous figure (jobs added).
    Change,
}

/// Typical days between figures: 1 daily, ~30 monthly, ~91 quarterly.
pub fn gap_days(points: &[Point]) -> i64 {
    let mut gaps: Vec<i64> = points.windows(2).rev().take(24).map(|w| (w[1].0 - w[0].0).num_days()).collect();
    if gaps.is_empty() {
        return 30;
    }
    gaps.sort_unstable();
    gaps[gaps.len() / 2].max(1)
}

/// The series as shown.
pub fn transform(points: &[Point], make: Make) -> Vec<Point> {
    match make {
        Make::Level => points.to_vec(),
        Make::Change => points.windows(2).map(|w| (w[1].0, w[1].1 - w[0].1)).collect(),
        Make::Yoy => {
            let slack = (gap_days(points) / 2).clamp(3, 46);
            points
                .iter()
                .filter_map(|&(d, v)| {
                    let target = d - Duration::days(365);
                    let i = points.partition_point(|p| p.0 <= target + Duration::days(slack));
                    let (pd, pv) = *points.get(i.checked_sub(1)?)?;
                    ((pd - target).num_days().abs() <= slack && pv != 0.0).then(|| (d, (v / pv - 1.0) * 100.0))
                })
                .collect()
        }
    }
}

/// Only the last figure of each month (daily series get long).
pub fn monthly(points: &[Point]) -> Vec<Point> {
    let mut out: Vec<Point> = vec![];
    for &p in points {
        match out.last_mut() {
            Some(l) if l.0.year() == p.0.year() && l.0.month() == p.0.month() => *l = p,
            _ => out.push(p),
        }
    }
    out
}

/// No new figure for much longer than usual: the series may have stopped.
pub fn is_stale(points: &[Point], today: NaiveDate) -> bool {
    points.last().is_none_or(|p| (today - p.0).num_days() > gap_days(points) * 2 + 75)
}

/// Where the latest figure sits.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Summary {
    pub value: f64,
    pub date: NaiveDate,
    /// Usual days between figures (1 daily, 30 monthly, 91 quarterly, 365 yearly).
    pub gap: i64,
    pub prev: Option<f64>,
    /// Latest minus previous.
    pub change: Option<f64>,
    /// The figure about a year earlier.
    pub year_ago: Option<f64>,
    /// Lowest and highest over the last ten years.
    pub low10: f64,
    pub high10: f64,
    /// 0 = at the ten-year low, 1 = at the ten-year high.
    pub rank10: f64,
    /// +3: risen three times in a row; -2: fallen twice in a row.
    pub streak: i32,
    /// No new figure for much longer than usual (the series may have stopped).
    pub stale: bool,
    /// Short notes worth a glance: "Highest since 2008", "Up 4 in a row".
    pub notes: Vec<String>,
}

fn month_year(d: NaiveDate) -> String {
    const M: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
    format!("{} {}", M[d.month0() as usize], d.year())
}

pub fn summarize(points: &[Point], today: NaiveDate) -> Option<Summary> {
    let &(date, value) = points.last()?;
    let n = points.len();
    let prev = n.checked_sub(2).map(|i| points[i].1);
    let gap = gap_days(points);
    let year_ago = {
        let target = date - Duration::days(365);
        let i = points.partition_point(|p| p.0 <= target + Duration::days((gap / 2).max(3)));
        i.checked_sub(1).map(|i| points[i]).filter(|p| (p.0 - target).num_days().abs() <= gap.max(7)).map(|p| p.1)
    };
    let from10 = date - Duration::days(3653);
    let last10: Vec<f64> = points.iter().filter(|p| p.0 >= from10).map(|p| p.1).collect();
    let low10 = last10.iter().copied().fold(f64::INFINITY, f64::min);
    let high10 = last10.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    let rank10 = if high10 > low10 { (value - low10) / (high10 - low10) } else { 0.5 };
    let mut streak = 0i32;
    for w in points.windows(2).rev() {
        let d = w[1].1 - w[0].1;
        let s = if d > 0.0 { 1 } else if d < 0.0 { -1 } else { 0 };
        if s == 0 || (streak != 0 && s != streak.signum()) {
            break;
        }
        streak += s;
    }
    // Daily series move every day: streaks there say little.
    if gap < 7 {
        streak = 0;
    }
    let stale = is_stale(points, today);
    let mut notes = vec![];
    if stale {
        notes.push(format!("No new figure since {}", month_year(date)));
    }
    let years = (date - points[0].0).num_days() as f64 / 365.25;
    let earlier = &points[..n - 1];
    if years >= 3.0 && n >= 3 {
        let higher = earlier.iter().rev().find(|p| p.1 >= value);
        let lower = earlier.iter().rev().find(|p| p.1 <= value);
        match (higher, lower) {
            (None, _) => notes.push(format!("Highest since records start ({})", points[0].0.year())),
            (_, None) => notes.push(format!("Lowest since records start ({})", points[0].0.year())),
            (Some(h), _) if (date - h.0).num_days() >= 3 * 365 => notes.push(format!("Highest since {}", month_year(h.0))),
            (_, Some(l)) if (date - l.0).num_days() >= 3 * 365 => notes.push(format!("Lowest since {}", month_year(l.0))),
            _ => {}
        }
    }
    if streak >= 3 {
        notes.push(format!("Up {streak} in a row"));
    } else if streak <= -3 {
        notes.push(format!("Down {} in a row", -streak));
    }
    Some(Summary { value, date, gap, prev, change: prev.map(|p| value - p), year_ago, low10, high10, rank10, streak, stale, notes })
}

/// At most `max` points spread evenly, always keeping the last.
pub fn thin(points: &[Point], max: usize) -> Vec<Point> {
    if points.len() <= max || max < 2 {
        return points.to_vec();
    }
    let step = (points.len() - 1) as f64 / (max - 1) as f64;
    (0..max).map(|i| points[((i as f64 * step).round() as usize).min(points.len() - 1)]).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(y: i32, m: u32, day: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, day).unwrap()
    }

    fn monthly_series(start: i32, values: &[f64]) -> Vec<Point> {
        values.iter().enumerate().map(|(i, &v)| (d(start + (i / 12) as i32, (i % 12) as u32 + 1, 1), v)).collect()
    }

    #[test]
    fn year_on_year() {
        let s = monthly_series(2030, &(0..24).map(|i| 100.0 + i as f64).collect::<Vec<_>>());
        let y = transform(&s, Make::Yoy);
        assert_eq!(y.len(), 12);
        assert_eq!(y[0].0, d(2031, 1, 1));
        assert!((y[0].1 - 12.0).abs() < 1e-9);
        let q: Vec<Point> = (0..8).map(|i| (d(2030 + i / 4, (i % 4) as u32 * 3 + 1, 1), 100.0 + i as f64)).collect();
        assert_eq!(transform(&q, Make::Yoy).len(), 4);
        assert!((90..=92).contains(&gap_days(&q)));
    }

    #[test]
    fn changes_and_months() {
        let s = vec![(d(2031, 1, 1), 10.0), (d(2031, 2, 1), 12.5), (d(2031, 3, 1), 12.0)];
        assert_eq!(transform(&s, Make::Change), vec![(d(2031, 2, 1), 2.5), (d(2031, 3, 1), -0.5)]);
        let daily = vec![(d(2031, 1, 2), 1.0), (d(2031, 1, 31), 2.0), (d(2031, 2, 3), 3.0)];
        assert_eq!(monthly(&daily), vec![(d(2031, 1, 31), 2.0), (d(2031, 2, 3), 3.0)]);
    }

    #[test]
    fn summary_notes() {
        let mut v: Vec<f64> = (0..60).map(|i| 5.0 - (i as f64) * 0.05).collect();
        v.extend([2.2, 2.4, 2.6, 6.0]);
        let s = monthly_series(2030, &v);
        let sum = summarize(&s, d(2035, 5, 10)).unwrap();
        assert_eq!(sum.value, 6.0);
        assert_eq!(sum.streak, 4);
        assert!(sum.notes.contains(&"Highest since records start (2030)".to_string()), "{:?}", sum.notes);
        assert!(sum.notes.contains(&"Up 4 in a row".to_string()));
        assert_eq!(sum.rank10, 1.0);
        assert!(!sum.stale);
        assert_eq!(sum.year_ago, Some(v[v.len() - 13]));
        let old = summarize(&s, d(2037, 1, 1)).unwrap();
        assert!(old.stale);
        assert!(old.notes[0].starts_with("No new figure since Apr 2035"));
    }

    #[test]
    fn highest_since() {
        let mut v = vec![9.0];
        v.extend((0..48).map(|_| 3.0));
        v.push(8.0);
        let sum = summarize(&monthly_series(2030, &v), d(2034, 3, 1)).unwrap();
        assert_eq!(sum.notes, vec!["Highest since Jan 2030".to_string()]);
    }

    #[test]
    fn thinning() {
        let s = monthly_series(2030, &(0..100).map(|i| i as f64).collect::<Vec<_>>());
        let t = thin(&s, 10);
        assert_eq!(t.len(), 10);
        assert_eq!(t[9], s[99]);
        assert_eq!(t[0], s[0]);
    }
}

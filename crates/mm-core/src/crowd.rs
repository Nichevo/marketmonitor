//! The Crowd page's arithmetic: how a measure of what other people are doing or fearing stands
//! against its own past. No measure is added to another, and none says what to do.

use crate::positions::{place, Past};
use serde::Serialize;

/// A figure by day (days since 1970), oldest first.
pub type Points = Vec<(i64, f64)>;

/// How often a figure is worth comparing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    /// The last of every week: for what moves daily, so that one long spell isn't counted daily.
    Week,
    /// Every one there is.
    Each,
}

/// Where a figure stands now.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Look {
    pub value: f64,
    pub day: i64,
    /// About a month before.
    pub before: Option<f64>,
    /// 0 the lowest of its own past, 1 the highest.
    pub place: Option<f64>,
    /// What it was compared with, and the line to draw.
    pub trail: Points,
}

/// One value a week, the last.
pub fn by_week(all: &[(i64, f64)]) -> Points {
    let week = |d: i64| (d + 3).div_euclid(7);
    let mut out = Points::new();
    for p in all {
        match out.last_mut() {
            Some(l) if week(l.0) == week(p.0) => *l = *p,
            _ => out.push(*p),
        }
    }
    out
}

pub fn stepped(all: &[(i64, f64)], step: Step) -> Points {
    if step == Step::Week { by_week(all) } else { all.to_vec() }
}

pub fn look(all: &[(i64, f64)], step: Step, past: Past) -> Option<Look> {
    let trail = stepped(all, step);
    let last = *trail.last()?;
    let values: Vec<f64> = trail.iter().map(|p| p.1).collect();
    let i = all.partition_point(|p| p.0 <= last.0 - 28);
    let before = i.checked_sub(1).map(|i| all[i]).filter(|p| p.0 >= last.0 - 60).map(|p| p.1);
    Some(Look { value: last.1, day: last.0, before, place: place(&values, past.most, past.few), trail: trail[trail.len().saturating_sub(past.most + 1)..].to_vec() })
}

/// One figure for each day that both have, worked out from the two.
pub fn joined(a: &[(i64, f64)], b: &[(i64, f64)], f: impl Fn(f64, f64) -> f64) -> Points {
    let mut out = Points::new();
    let mut j = 0;
    for (day, x) in a {
        while j < b.len() && b[j].0 < *day {
            j += 1;
        }
        if let Some(y) = b.get(j).filter(|y| y.0 == *day) {
            out.push((*day, f(*x, y.1)));
        }
    }
    out.retain(|p| p.1.is_finite());
    out
}

/// The change over a number of days, in percent.
pub fn change_over(all: &[(i64, f64)], days: i64) -> Points {
    all.iter()
        .filter_map(|(day, v)| {
            let i = all.partition_point(|p| p.0 <= day - days);
            let then = all[i.checked_sub(1)?];
            // Not across a hole in the figures.
            (then.0 > day - days - 20 && then.1 > 0.0).then(|| (*day, (v / then.1 - 1.0) * 100.0))
        })
        .collect()
}

/// What came in over the last `n` figures, as percent of what was held just before them.
pub fn inflow(came: &[(i64, f64)], held: &[(i64, f64)], n: usize) -> Points {
    let n = n.max(1);
    came.windows(n + 1)
        .filter_map(|w| {
            let i = held.binary_search_by_key(&w[0].0, |p| p.0).ok()?;
            (held[i].1 > 0.0).then(|| (w[n].0, w[1..].iter().map(|p| p.1).sum::<f64>() / held[i].1 * 100.0))
        })
        .collect()
}

/// The average of the `n` highest.
pub fn top_average(mut v: Vec<f64>, n: usize) -> Option<f64> {
    v.sort_by(|a, b| b.total_cmp(a));
    v.truncate(n);
    (v.len() == n && n > 0).then(|| v.iter().sum::<f64>() / n as f64)
}

#[cfg(test)]
mod tests {
    use super::*;

    const PAST: Past = Past { most: 100, few: 20 };

    #[test]
    fn against_its_own_past() {
        // Weekdays only, rising: the last is the highest.
        let all: Points = (0..900).filter(|d| (d + 3) % 7 < 5).map(|d| (d, d as f64)).collect();
        let l = look(&all, Step::Week, PAST).unwrap();
        assert_eq!((l.value, l.place), (all.last().unwrap().1, Some(1.0)));
        // The past it is compared with, and itself.
        assert_eq!(l.trail.len(), 101);
        assert_eq!(l.before, Some(all.iter().rfind(|p| p.0 <= l.day - 28).unwrap().1));
        assert_eq!(look(&all[..30], Step::Week, PAST).unwrap().place, None);
        assert!(look(&[], Step::Each, PAST).is_none());
    }

    #[test]
    fn two_figures_into_one() {
        let (a, b) = ([(1, 10.0), (2, 20.0), (4, 30.0)], [(2, 5.0), (3, 1.0), (4, 0.0)]);
        // Nothing on days only one of them has, or where it can't be divided.
        assert_eq!(joined(&a, &b, |x, y| x / y), [(2, 4.0)]);
    }

    #[test]
    fn changes_and_sums() {
        let all = [(0, 100.0), (90, 110.0), (365, 150.0), (456, 121.0)];
        let c = change_over(&all, 365);
        assert_eq!(c.len(), 2);
        assert!((c[0].1 - 50.0).abs() < 1e-9 && (c[1].1 - 10.0).abs() < 1e-9);
        // 10 and 30 came in after 200 were held; nothing is known to be held on day 90.
        let came = [(0, 99.0), (90, 10.0), (180, 30.0), (270, -5.0)];
        assert_eq!(inflow(&came, &[(0, 200.0), (180, 300.0)], 2), [(180, 20.0)]);
        assert_eq!(top_average(vec![1.0, 9.0, 5.0], 2), Some(7.0));
        assert_eq!(top_average(vec![1.0], 2), None);
    }
}

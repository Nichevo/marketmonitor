//! A share's years, day by day: every day's move, each month's, the worst fall inside a year,
//! and how each month of the year has usually gone. Closes are (day number, close), oldest first.

use chrono::{Datelike, Duration, NaiveDate};
use serde::{Deserialize, Serialize};

/// A longer gap than this between two closes isn't a day's move.
const GAP: i64 = 12;
/// A month's move needs a close this near to the month before's end.
const MONTH_GAP: i64 = 12;

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Day {
    pub date: NaiveDate,
    pub close: f64,
    pub change: f64,
}

/// The deepest fall from a high to a later low.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Fall {
    pub from: NaiveDate,
    pub to: NaiveDate,
    pub change: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Year {
    pub year: i32,
    /// From the last close of the year before; None when the history starts inside this year.
    pub change: Option<f64>,
    pub days: Vec<Day>,
    pub months: [Option<f64>; 12],
    pub up: usize,
    pub down: usize,
    pub best: Option<Day>,
    pub worst: Option<Day>,
    pub fall: Option<Fall>,
}

/// How one month of the year has gone.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct Season {
    pub years: usize,
    pub average: Option<f64>,
    /// How many of those years it rose.
    pub rose: usize,
}

fn date(day: i64) -> Option<NaiveDate> {
    NaiveDate::from_ymd_opt(1970, 1, 1)?.checked_add_signed(Duration::days(day))
}

/// Every year in the closes, oldest first.
pub fn years(closes: &[(i64, f64)]) -> Vec<Year> {
    let c: Vec<(NaiveDate, f64)> = closes.iter().filter(|x| x.1 > 0.0).filter_map(|x| Some((date(x.0)?, x.1))).collect();
    let mut out: Vec<Year> = vec![];
    let mut i = 0;
    while i < c.len() {
        let year = c[i].0.year();
        let n = c[i..].partition_point(|x| x.0.year() == year);
        let mut y = Year { year, change: None, days: vec![], months: [None; 12], up: 0, down: 0, best: None, worst: None, fall: None };
        // The close the year starts from, when there is one.
        let start = i.checked_sub(1).filter(|j| (c[i].0 - c[*j].0).num_days() <= GAP);
        y.change = start.map(|j| c[i + n - 1].1 / c[j].1 - 1.0);
        let mut top = c[start.unwrap_or(i)];
        for k in i..i + n {
            let (d, close) = c[k];
            if close > top.1 {
                top = (d, close);
            }
            let fall = close / top.1 - 1.0;
            if fall < y.fall.map_or(0.0, |f| f.change) {
                y.fall = Some(Fall { from: top.0, to: d, change: fall });
            }
            let Some(before) = k.checked_sub(1).map(|j| c[j]).filter(|b| (d - b.0).num_days() <= GAP) else { continue };
            let day = Day { date: d, close, change: close / before.1 - 1.0 };
            y.up += usize::from(day.change > 0.0);
            y.down += usize::from(day.change < 0.0);
            if y.best.is_none_or(|b| day.change > b.change) {
                y.best = Some(day);
            }
            if y.worst.is_none_or(|b| day.change < b.change) {
                y.worst = Some(day);
            }
            y.days.push(day);
        }
        for m in 1..=12u32 {
            let a = i + c[i..i + n].partition_point(|x| x.0.month() < m);
            let b = i + c[i..i + n].partition_point(|x| x.0.month() <= m);
            if b > a {
                y.months[m as usize - 1] = a.checked_sub(1).filter(|j| (c[a].0 - c[*j].0).num_days() <= MONTH_GAP).map(|j| c[b - 1].1 / c[j].1 - 1.0);
            }
        }
        out.push(y);
        i += n;
    }
    out
}

/// How each month usually went over `years`, leaving out the month `today` is in: it isn't over.
pub fn seasons(years: &[Year], today: NaiveDate) -> [Season; 12] {
    std::array::from_fn(|m| {
        let all: Vec<f64> = years.iter().filter(|y| !(y.year == today.year() && m as u32 == today.month0())).filter_map(|y| y.months[m]).collect();
        Season { years: all.len(), average: (!all.is_empty()).then(|| all.iter().sum::<f64>() / all.len() as f64), rose: all.iter().filter(|x| **x > 0.0).count() }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn n(y: i32, m: u32, d: u32) -> i64 {
        (NaiveDate::from_ymd_opt(y, m, d).unwrap() - NaiveDate::from_ymd_opt(1970, 1, 1).unwrap()).num_days()
    }
    fn near(a: f64, b: f64) {
        assert!((a - b).abs() < 1e-9, "{a} vs {b}");
    }

    #[test]
    fn a_year_adds_up() {
        let c = [(n(2030, 12, 30), 90.0), (n(2030, 12, 31), 100.0), (n(2031, 1, 2), 110.0), (n(2031, 1, 31), 99.0), (n(2031, 2, 3), 88.0), (n(2031, 2, 10), 121.0)];
        let y = years(&c);
        assert_eq!(y.iter().map(|y| y.year).collect::<Vec<_>>(), [2030, 2031]);
        // The first year has nothing to start from.
        assert_eq!((y[0].change, y[0].days.len(), y[0].months[11]), (None, 1, None));
        let y = &y[1];
        near(y.change.unwrap(), 0.21);
        near(y.days[0].change, 0.10);
        // The 29 days to 31 January are a hole in the prices, not a day's move.
        assert_eq!((y.days.len(), y.up, y.down), (3, 2, 1));
        near(y.months[0].unwrap(), -0.01);
        near(y.months[1].unwrap(), 121.0 / 99.0 - 1.0);
        assert_eq!(y.months[2], None);
        let f = y.fall.unwrap();
        near(f.change, 88.0 / 110.0 - 1.0);
        assert_eq!((f.from.to_string(), f.to.to_string()), ("2031-01-02".into(), "2031-02-03".into()));
        near(y.best.unwrap().change, 121.0 / 88.0 - 1.0);
        assert!(years(&[]).is_empty());
    }

    #[test]
    fn seasons_leave_out_this_month() {
        let year = |year, jan| Year { year, change: None, days: vec![], months: std::array::from_fn(|m| (m == 0).then_some(jan)), up: 0, down: 0, best: None, worst: None, fall: None };
        let all = [year(2029, 0.10), year(2030, -0.04), year(2031, 0.50)];
        let s = seasons(&all, NaiveDate::from_ymd_opt(2031, 1, 9).unwrap());
        assert_eq!((s[0].years, s[0].rose), (2, 1));
        near(s[0].average.unwrap(), 0.03);
        assert_eq!(s[1], Season::default());
        assert_eq!(seasons(&all, NaiveDate::from_ymd_opt(2031, 2, 9).unwrap())[0].years, 3);
    }
}

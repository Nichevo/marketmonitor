//! Long-range figures from monthly bars: growth a year, worst fall, years up, and where the
//! price is against its 4-year average.

use crate::Bar;
use chrono::{DateTime, Datelike};
use serde::Serialize;

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct LongStats {
    pub years: f64,
    /// Compound growth a year, as a fraction (0.08 = 8%).
    pub growth_a_year: f64,
    /// Worst fall from a previous high, as a negative fraction.
    pub worst_fall: f64,
    pub worst_fall_year: i32,
    pub years_up: u32,
    pub full_years: u32,
    /// Last price against the 48-month average, as a fraction.
    pub vs_4y_average: Option<f64>,
}

fn year_of(t: i64) -> i32 {
    DateTime::from_timestamp(t, 0).map(|d| d.year()).unwrap_or(1970)
}

pub fn stats(monthly: &[Bar]) -> Option<LongStats> {
    if monthly.len() < 13 {
        return None;
    }
    let first = monthly[0];
    let last = monthly[monthly.len() - 1];
    let years = (last.t - first.t) as f64 / (365.25 * 86400.0);
    let growth_a_year = if first.c > 0.0 && years > 0.0 { (last.c / first.c).powf(1.0 / years) - 1.0 } else { 0.0 };

    let (mut peak, mut worst, mut worst_t) = (f64::MIN, 0.0, first.t);
    for b in monthly {
        peak = peak.max(b.c);
        let dd = b.c / peak - 1.0;
        if dd < worst {
            worst = dd;
            worst_t = b.t;
        }
    }

    // Year-end closes: the last bar of each calendar year.
    let mut ends: Vec<(i32, f64)> = Vec::new();
    for b in monthly {
        let y = year_of(b.t);
        match ends.last_mut() {
            Some((ly, c)) if *ly == y => *c = b.c,
            _ => ends.push((y, b.c)),
        }
    }
    let (mut up, mut full) = (0, 0);
    // The current (possibly partial) year is left out; each year is compared with the one before.
    for w in ends.windows(2).take(ends.len().saturating_sub(2)) {
        full += 1;
        if w[1].1 > w[0].1 {
            up += 1;
        }
    }

    let vs_4y_average = (monthly.len() >= 48).then(|| {
        let avg = monthly[monthly.len() - 48..].iter().map(|b| b.c).sum::<f64>() / 48.0;
        last.c / avg - 1.0
    });

    Some(LongStats { years, growth_a_year, worst_fall: worst, worst_fall_year: year_of(worst_t), years_up: up, full_years: full, vs_4y_average })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn month(i: i64, c: f64) -> Bar {
        // Roughly monthly from 1 Jan 2000.
        Bar::new(946_684_800 + i * 2_629_746, c, c, c, c, 0.0)
    }

    #[test]
    fn doubling_over_ten_years_is_about_7_percent() {
        let bars: Vec<Bar> = (0..=120).map(|i| month(i, 100.0 * 2f64.powf(i as f64 / 120.0))).collect();
        let s = stats(&bars).unwrap();
        assert!((s.growth_a_year - 0.0718).abs() < 0.002, "{}", s.growth_a_year);
        assert_eq!(s.worst_fall, 0.0);
        assert_eq!(s.years_up, s.full_years);
    }

    #[test]
    fn worst_fall_and_its_year() {
        let mut v = vec![100.0; 30];
        v[10] = 150.0;
        v[20] = 75.0; // half of the 150 peak, in late 2001
        let bars: Vec<Bar> = v.iter().enumerate().map(|(i, c)| month(i as i64, *c)).collect();
        let s = stats(&bars).unwrap();
        assert!((s.worst_fall + 0.5).abs() < 1e-9);
        assert_eq!(s.worst_fall_year, 2001);
    }

    #[test]
    fn too_short() {
        let bars: Vec<Bar> = (0..6).map(|i| month(i, 1.0)).collect();
        assert!(stats(&bars).is_none());
    }
}

//! Simple share-price scenarios: revenue grows at a rate, a share of it becomes profit, and the
//! market pays a price/earnings multiple for that profit. Three cases (low, middle, high) come
//! from one set of inputs, so the sliders only set the middle case.
//!
//! Everything is relative to today: the future value of the company over today's value, times
//! today's share price. That keeps the accounts' currency (which can differ from the share
//! price's) out of the sum.

use serde::{Deserialize, Serialize};

/// What the scenario starts from and the middle case's assumptions.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Inputs {
    /// Today's share price.
    pub price: f64,
    /// Latest yearly revenue (accounts' currency).
    pub revenue: f64,
    /// The company's value today in the accounts' currency (profit x P/E, or the market value).
    pub value_now: f64,
    /// Today's profit margin and P/E, where known: the case moves from them to its own evenly.
    pub margin_now: Option<f64>,
    pub pe_now: Option<f64>,
    /// Middle case: revenue growth a year, profit margin, P/E at the end (fractions; P/E times).
    pub growth: f64,
    pub margin: f64,
    pub pe: f64,
    /// Years ahead (1 to 15).
    pub years: u32,
    /// New shares a year (0.01 = 1% more shares each year; negative for buy-backs).
    pub dilution: f64,
}

/// How far the low and high cases sit from the middle one.
pub const GROWTH_STEP: f64 = 0.05;
pub const MARGIN_FACTOR: f64 = 0.15;
pub const PE_FACTOR: f64 = 0.25;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Case {
    /// "low", "mid" or "high".
    pub name: String,
    pub growth: f64,
    pub margin: f64,
    pub pe: f64,
    /// Share price at the end of each year, year 1 first.
    pub path: Vec<f64>,
    pub revenue: f64,
    pub profit: f64,
    /// Price at the end.
    pub price: f64,
    /// Return a year from today's price to the end price (no dividends).
    pub yearly: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Forecast {
    pub cases: Vec<Case>,
    /// Revenue growth a year the middle case needs for its price to return 10% a year, and to
    /// stand still: what today's price assumes.
    pub growth_for_10: Option<f64>,
    pub growth_for_0: Option<f64>,
}

fn run(i: &Inputs, name: &str, growth: f64, margin: f64, pe: f64) -> Option<Case> {
    if !(i.price > 0.0 && i.revenue > 0.0 && i.value_now > 0.0 && pe > 0.0) || !growth.is_finite() || !margin.is_finite() {
        return None;
    }
    let years = i.years.clamp(1, 15);
    let n = years as f64;
    let mut path = Vec::with_capacity(years as usize);
    let (mut revenue, mut profit) = (i.revenue, 0.0);
    for y in 1..=years {
        let t = y as f64 / n;
        let m = match i.margin_now {
            Some(m0) if m0.is_finite() => m0 + (margin - m0) * t,
            _ => margin,
        };
        let p = match i.pe_now {
            Some(p0) if p0 > 0.0 && p0.is_finite() => p0 + (pe - p0) * t,
            _ => pe,
        };
        revenue = i.revenue * (1.0 + growth).powi(y as i32);
        profit = revenue * m;
        let value = (profit * p).max(0.0);
        path.push(i.price * value / i.value_now / (1.0 + i.dilution).powi(y as i32));
    }
    let price = *path.last()?;
    let yearly = if price > 0.0 { (price / i.price).powf(1.0 / n) - 1.0 } else { -1.0 };
    Some(Case { name: name.into(), growth, margin, pe, path, revenue, profit, price, yearly })
}

/// The middle case growth that gives `target` a year (bisection between -50% and +100%).
pub fn growth_for(i: &Inputs, target: f64) -> Option<f64> {
    let f = |g: f64| run(i, "mid", g, i.margin, i.pe).map(|c| c.yearly - target);
    let (mut lo, mut hi) = (-0.5, 1.0);
    let (flo, fhi) = (f(lo)?, f(hi)?);
    if flo > 0.0 || fhi < 0.0 {
        return None;
    }
    for _ in 0..60 {
        let mid = (lo + hi) / 2.0;
        if f(mid)? < 0.0 {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    Some((lo + hi) / 2.0)
}

/// Low, middle and high cases from the middle case's inputs.
pub fn forecast(i: &Inputs) -> Forecast {
    let cases = [
        ("low", i.growth - GROWTH_STEP, i.margin * (1.0 - MARGIN_FACTOR), i.pe * (1.0 - PE_FACTOR)),
        ("mid", i.growth, i.margin, i.pe),
        ("high", i.growth + GROWTH_STEP, i.margin * (1.0 + MARGIN_FACTOR), i.pe * (1.0 + PE_FACTOR)),
    ]
    .iter()
    .filter_map(|(n, g, m, p)| run(i, n, *g, *m, *p))
    .collect();
    Forecast { cases, growth_for_10: growth_for(i, 0.10), growth_for_0: growth_for(i, 0.0) }
}

/// Starting assumptions: growth from the analysts' next-year revenue estimate, else this year's,
/// else the past years' growth (kept between -10% and +40%); margin from today's; P/E from the
/// forward P/E, else today's (kept between 5 and 40), else 15.
pub fn defaults(analyst_growth: Option<f64>, past_growth: Option<f64>, margin: Option<f64>, forward_pe: Option<f64>, pe: Option<f64>) -> (f64, f64, f64) {
    let ok = |x: &f64| x.is_finite();
    let g = analyst_growth.filter(ok).or(past_growth.filter(ok)).unwrap_or(0.05).clamp(-0.10, 0.40);
    let m = margin.filter(ok).unwrap_or(0.10).clamp(-0.5, 0.8);
    let p = forward_pe.filter(|p| p.is_finite() && *p > 0.0).or(pe.filter(|p| p.is_finite() && *p > 0.0)).map(|p| p.clamp(5.0, 40.0)).unwrap_or(15.0);
    (g, m, p)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn base() -> Inputs {
        // Revenue 100, margin 10% -> profit 10, P/E 20 -> value 200; price 10.
        Inputs { price: 10.0, revenue: 100.0, value_now: 200.0, margin_now: Some(0.10), pe_now: Some(20.0), growth: 0.0, margin: 0.10, pe: 20.0, years: 5, dilution: 0.0 }
    }

    #[test]
    fn standing_still() {
        let f = forecast(&base());
        let mid = &f.cases[1];
        assert_eq!(mid.name, "mid");
        assert!((mid.price - 10.0).abs() < 1e-9);
        assert!(mid.yearly.abs() < 1e-9);
        assert_eq!(mid.path.len(), 5);
        assert!(f.cases[0].price < mid.price && mid.price < f.cases[2].price);
        assert!(f.growth_for_0.unwrap().abs() < 1e-6);
    }

    #[test]
    fn growth_compounds() {
        let i = Inputs { growth: 0.10, ..base() };
        let mid = &forecast(&i).cases[1];
        assert!((mid.price - 10.0 * 1.1f64.powi(5)).abs() < 1e-9);
        assert!((mid.yearly - 0.10).abs() < 1e-9);
        // Growth for 10% a year with margin and P/E unchanged is 10%.
        assert!((forecast(&i).growth_for_10.unwrap() - 0.10).abs() < 1e-6);
    }

    #[test]
    fn multiple_and_shares() {
        // P/E halves over the years: the end price halves.
        let i = Inputs { pe: 10.0, ..base() };
        assert!((forecast(&i).cases[1].price - 5.0).abs() < 1e-9);
        // Halfway, the P/E is 15.
        let i3 = Inputs { pe: 10.0, years: 2, ..base() };
        assert!((forecast(&i3).cases[1].path[0] - 7.5).abs() < 1e-9);
        // 2% more shares a year spreads the value thinner.
        let d = Inputs { dilution: 0.02, ..base() };
        assert!((forecast(&d).cases[1].price - 10.0 / 1.02f64.powi(5)).abs() < 1e-9);
    }

    #[test]
    fn losses_and_bad_inputs() {
        let i = Inputs { margin: -0.05, margin_now: Some(-0.05), ..base() };
        let mid = &forecast(&i).cases[1];
        assert_eq!(mid.price, 0.0);
        assert_eq!(mid.yearly, -1.0);
        assert!(forecast(&Inputs { revenue: 0.0, ..base() }).cases.is_empty());
    }

    #[test]
    fn starting_assumptions() {
        assert_eq!(defaults(Some(0.12), Some(0.3), Some(0.2), Some(25.0), Some(30.0)), (0.12, 0.2, 25.0));
        assert_eq!(defaults(None, Some(0.9), None, None, Some(80.0)), (0.40, 0.10, 40.0));
        assert_eq!(defaults(None, None, None, None, Some(-3.0)), (0.05, 0.10, 15.0));
    }
}

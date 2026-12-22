use serde::{Deserialize, Serialize};

/// One price bar. `t` is the bar's start as Unix seconds (UTC).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Bar {
    pub t: i64,
    pub o: f64,
    pub h: f64,
    pub l: f64,
    pub c: f64,
    pub v: f64,
}

impl Bar {
    pub fn new(t: i64, o: f64, h: f64, l: f64, c: f64, v: f64) -> Self {
        Self { t, o, h, l, c, v }
    }
}

/// Closing prices of a run of bars.
pub fn closes(bars: &[Bar]) -> Vec<f64> {
    bars.iter().map(|b| b.c).collect()
}

/// The lowest and highest price of the last year: `year` holds its daily bars and `price` is the
/// latest price. None when the bars cover too little of the year to say.
pub fn year_range(year: &[Bar], price: Option<f64>) -> Option<(f64, f64)> {
    let good: Vec<&Bar> = year.iter().filter(|b| b.l > 0.0 && b.h >= b.l).collect();
    if good.len() < 200 {
        return None;
    }
    let price = price.filter(|p| *p > 0.0);
    let lo = good.iter().map(|b| b.l).chain(price).fold(f64::INFINITY, f64::min);
    let hi = good.iter().map(|b| b.h).chain(price).fold(0.0, f64::max);
    Some((lo, hi))
}

/// Where a price sits in a range: 0 at the low, 1 at the high.
pub fn place_in(price: f64, (lo, hi): (f64, f64)) -> Option<f64> {
    (hi > lo).then(|| ((price - lo) / (hi - lo)).clamp(0.0, 1.0))
}

/// Folds bars into longer bars that start every `secs` seconds (for example 5-minute bars into
/// hourly ones). Bars must be in time order.
pub fn fold(bars: &[Bar], secs: i64) -> Vec<Bar> {
    let mut out: Vec<Bar> = Vec::new();
    for b in bars {
        let start = b.t - b.t.rem_euclid(secs);
        match out.last_mut() {
            Some(last) if last.t == start => {
                last.h = last.h.max(b.h);
                last.l = last.l.min(b.l);
                last.c = b.c;
                last.v += b.v;
            }
            _ => out.push(Bar { t: start, ..*b }),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn year_range_includes_today() {
        let day = |i: i64, c: f64| Bar::new(i * 86_400, c, c + 1.0, c - 1.0, c, 1.0);
        let mut b: Vec<Bar> = (0..250).map(|i| day(i, 50.0 + (i % 10) as f64)).collect();
        assert_eq!(year_range(&b, Some(55.0)), Some((49.0, 60.0)));
        // A price past the saved bars stretches the range.
        assert_eq!(year_range(&b, Some(70.0)), Some((49.0, 70.0)));
        // A bar with no real low is skipped.
        b.push(Bar::new(0, 0.0, 0.0, 0.0, 0.0, 0.0));
        assert_eq!(year_range(&b, None), Some((49.0, 60.0)));
        assert_eq!(year_range(&b[..100], None), None);
        assert_eq!(place_in(55.0, (50.0, 60.0)), Some(0.5));
        assert_eq!(place_in(65.0, (50.0, 60.0)), Some(1.0));
        assert_eq!(place_in(50.0, (50.0, 50.0)), None);
    }

    #[test]
    fn fold_makes_hourly_bars() {
        let bars: Vec<Bar> = (0..24)
            .map(|i| Bar::new(i * 300, 10.0 + i as f64, 11.0 + i as f64, 9.0 + i as f64, 10.5 + i as f64, 1.0))
            .collect();
        let h = fold(&bars, 3600);
        assert_eq!(h.len(), 2);
        assert_eq!(h[0].t, 0);
        assert_eq!(h[0].o, 10.0);
        assert_eq!(h[0].h, 22.0);
        assert_eq!(h[0].l, 9.0);
        assert_eq!(h[0].c, 21.5);
        assert_eq!(h[0].v, 12.0);
        assert_eq!(h[1].t, 3600);
    }
}

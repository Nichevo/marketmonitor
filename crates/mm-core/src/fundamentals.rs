//! Ratios from a company's yearly figures: margins, growth and compound growth.

/// a / b, when both are known and b is not zero.
pub fn ratio(a: Option<f64>, b: Option<f64>) -> Option<f64> {
    match (a, b) {
        (Some(a), Some(b)) if b != 0.0 && a.is_finite() && b.is_finite() => Some(a / b),
        _ => None,
    }
}

/// Change from `prev` to `cur` as a fraction (0.12 = +12%). None when `prev` is not positive
/// (growth from a loss means nothing).
pub fn growth(prev: Option<f64>, cur: Option<f64>) -> Option<f64> {
    match (prev, cur) {
        (Some(p), Some(c)) if p > 0.0 => Some(c / p - 1.0),
        _ => None,
    }
}

/// Yearly compound growth from the first to the last of `values` over `years` years.
pub fn cagr(first: Option<f64>, last: Option<f64>, years: f64) -> Option<f64> {
    match (first, last) {
        (Some(f), Some(l)) if f > 0.0 && l > 0.0 && years > 0.0 => Some((l / f).powf(1.0 / years) - 1.0),
        _ => None,
    }
}

/// Net cash (cash minus debt): positive means more cash than debt.
pub fn net_cash(cash: Option<f64>, debt: Option<f64>) -> Option<f64> {
    match (cash, debt) {
        (Some(c), Some(d)) => Some(c - d),
        (Some(c), None) => Some(c),
        _ => None,
    }
}

/// Where a price sits between a low and a high: 0 at the low, 1 at the high.
pub fn place(price: Option<f64>, low: Option<f64>, high: Option<f64>) -> Option<f64> {
    match (price, low, high) {
        (Some(p), Some(l), Some(h)) if h > l => Some(((p - l) / (h - l)).clamp(0.0, 1.0)),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ratios() {
        assert_eq!(ratio(Some(1.0), Some(4.0)), Some(0.25));
        assert_eq!(ratio(Some(1.0), Some(0.0)), None);
        assert_eq!(growth(Some(100.0), Some(120.0)), Some(0.19999999999999996));
        assert_eq!(growth(Some(-5.0), Some(10.0)), None);
        assert!((cagr(Some(100.0), Some(121.0), 2.0).unwrap() - 0.1).abs() < 1e-12);
        assert_eq!(net_cash(Some(5.0), Some(8.0)), Some(-3.0));
        assert_eq!(place(Some(15.0), Some(10.0), Some(20.0)), Some(0.5));
        assert_eq!(place(Some(25.0), Some(10.0), Some(20.0)), Some(1.0));
    }
}

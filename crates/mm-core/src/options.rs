//! What option prices say about how far a share could move. A call and a put at today's price
//! together cost about the average move, up or down, that buyers expect by the day they
//! expire.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct Quote {
    pub strike: f64,
    pub bid: Option<f64>,
    pub ask: Option<f64>,
    pub last: Option<f64>,
}

impl Quote {
    /// The middle of bid and ask while both are there and sane, else the last trade.
    fn price(&self) -> Option<f64> {
        match (self.bid, self.ask) {
            (Some(b), Some(a)) if b > 0.0 && a >= b && a - b <= 0.6 * a => Some((a + b) / 2.0),
            _ => self.last,
        }
        .filter(|p| *p > 0.0)
    }
}

/// The expected move by one expiry, as a fraction of the share price: the call and put at the
/// strike nearest the price, less the part of them already in the money.
pub fn expected_move(price: f64, calls: &[Quote], puts: &[Quote]) -> Option<f64> {
    if price <= 0.0 {
        return None;
    }
    let mut both: Vec<(f64, f64)> = calls.iter().filter_map(|c| {
        let p = puts.iter().find(|p| (p.strike - c.strike).abs() < 1e-9)?;
        Some((c.strike, c.price()? + p.price()?))
    }).collect();
    both.sort_by(|a, b| (a.0 - price).abs().total_cmp(&(b.0 - price).abs()));
    let (strike, cost) = *both.first()?;
    // A strike far from the price says little about an ordinary move.
    if (strike / price - 1.0).abs() > 0.05 {
        return None;
    }
    let ahead = cost - (strike - price).abs() * 0.5;
    (ahead > 0.0).then_some(ahead / price)
}

/// The part of the expected move that comes from the results themselves, given the expected
/// move by the last expiry before them (`days0` away) and the first one after (`days1`).
/// Ordinary days add up by their squares; what the later expiry has on top is the results.
pub fn results_move(before: Option<(f64, f64)>, after: (f64, f64)) -> f64 {
    let (m1, d1) = after;
    match before.filter(|(_, d)| *d >= 2.0) {
        Some((m0, d0)) => (m1 * m1 - m0 * m0 * d1 / d0).max(0.0).sqrt(),
        None => m1,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn q(strike: f64, bid: f64, ask: f64) -> Quote {
        Quote { strike, bid: Some(bid), ask: Some(ask), last: Some(9.0) }
    }

    #[test]
    fn a_call_and_a_put_give_the_move() {
        let calls = [q(95.0, 6.0, 6.2), q(100.0, 2.9, 3.1), q(105.0, 1.0, 1.2)];
        let puts = [q(95.0, 0.8, 1.0), q(100.0, 1.9, 2.1), q(105.0, 5.0, 5.2)];
        assert!((expected_move(100.0, &calls, &puts).unwrap() - 0.05).abs() < 1e-9);
        // No bid after hours: the last trade stands in.
        let shut = [Quote { strike: 100.0, bid: Some(0.0), ask: Some(0.0), last: Some(3.0) }];
        assert!((expected_move(100.0, &shut, &shut).unwrap() - 0.06).abs() < 1e-9);
        assert_eq!(expected_move(150.0, &calls, &puts), None);
        assert_eq!(expected_move(100.0, &calls, &[]), None);
    }

    #[test]
    fn results_stand_out_from_ordinary_days() {
        // 2% over 16 days is 0.5% a day squared; 25 days alone would be 2.5%.
        let m = results_move(Some((0.02, 16.0)), (0.0653834841531101, 25.0));
        assert!((m - (0.0653834841531101f64.powi(2) - 0.025f64.powi(2)).sqrt()).abs() < 1e-12);
        assert_eq!(results_move(None, (0.05, 9.0)), 0.05);
        assert_eq!(results_move(Some((0.05, 5.0)), (0.05, 10.0)), 0.0);
    }
}

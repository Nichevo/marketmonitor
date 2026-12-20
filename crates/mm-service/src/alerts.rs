//! Move alerts: a notification when a watched symbol's day move first passes the threshold, and
//! again each time it passes another whole step (3%, 6%, 9%...). Each step fires once a day.

use mm_store::Quote;
use serde::Serialize;
use std::collections::HashMap;

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Alert {
    pub symbol: String,
    pub title: String,
    pub body: String,
}

#[derive(Debug, Default)]
pub struct Alerts {
    /// symbol -> (market day, highest step already alerted; negative for falls)
    fired: HashMap<String, (i64, i64)>,
}

impl Alerts {
    /// Checks fresh quotes. `step_pct` <= 0 turns alerts off. `labels` gives friendly names.
    pub fn check(&mut self, quotes: &[Quote], step_pct: f64, label: impl Fn(&str) -> String) -> Vec<Alert> {
        let mut out = Vec::new();
        if step_pct <= 0.0 {
            return out;
        }
        for q in quotes {
            let (Some(c), Some(t)) = (q.change_pct(), q.market_time) else { continue };
            let day = t / 86400;
            let step = (c / step_pct).trunc() as i64;
            let entry = self.fired.entry(q.symbol.clone()).or_insert((day, 0));
            if entry.0 != day {
                *entry = (day, 0);
            }
            let beyond = (step > 0 && step > entry.1.max(0)) || (step < 0 && step < entry.1.min(0));
            if beyond {
                entry.1 = step;
                let name = label(&q.symbol);
                let dir = if c > 0.0 { "up" } else { "down" };
                let price = q.price.map(|p| format!(" at {p:.2}")).unwrap_or_default();
                out.push(Alert {
                    symbol: q.symbol.clone(),
                    title: format!("{name} {dir} {:.1}%", c.abs()),
                    body: format!("{}{price} {}", q.symbol, q.currency.clone().unwrap_or_default()).trim().to_string(),
                });
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn q(c: f64, t: i64) -> Quote {
        Quote { symbol: "FPH.NZ".into(), price: Some(100.0 + c), prev_close: Some(100.0), market_time: Some(t), ..Default::default() }
    }

    #[test]
    fn fires_once_per_step_per_day() {
        let mut a = Alerts::default();
        let l = |s: &str| s.to_string();
        assert!(a.check(&[q(2.0, 1000)], 3.0, l).is_empty());
        assert_eq!(a.check(&[q(3.5, 1100)], 3.0, l).len(), 1);
        assert!(a.check(&[q(4.0, 1200)], 3.0, l).is_empty());
        assert_eq!(a.check(&[q(6.1, 1300)], 3.0, l)[0].title, "FPH.NZ up 6.1%");
        // A new day starts again.
        assert_eq!(a.check(&[q(3.2, 1000 + 86400)], 3.0, l).len(), 1);
        // Falls too.
        assert_eq!(a.check(&[q(-3.2, 1000 + 2 * 86400)], 3.0, l)[0].title, "FPH.NZ down 3.2%");
        // Off.
        assert!(a.check(&[q(-9.0, 1000 + 3 * 86400)], 0.0, l).is_empty());
    }
}

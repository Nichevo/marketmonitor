//! Prices from abroad in NZ dollars: each bar at the exchange rate of its own time, so a chart
//! shows what a share did for somebody whose money is in New Zealand.

use crate::bars::{trading_day, Bar};
use crate::holdings::{on, Closes};

/// A rate further than this from its neighbours is a slip in the data. The currencies on offer
/// have never moved a quarter away from a month either side.
const WILD: f64 = 1.25;
const EITHER_SIDE: usize = 30;

/// Rates without the slips. Yahoo's have a few days a hundred times too high (the yen in 2016,
/// the won in 2020) or nearly double (the yuan in 2025).
pub fn steady(rates: &[(i64, f64)]) -> Closes {
    let near = |a: f64, b: f64| a < b * WILD && b < a * WILD;
    let mut out: Closes = Vec::with_capacity(rates.len());
    for (i, r) in rates.iter().enumerate() {
        if !(r.1.is_finite() && r.1 > 0.0) {
            continue;
        }
        let fine = out.last().is_some_and(|l| near(l.1, r.1)) || {
            let mut w: Vec<f64> = rates[i.saturating_sub(EITHER_SIDE)..(i + EITHER_SIDE + 1).min(rates.len())].iter().map(|x| x.1).filter(|x| x.is_finite() && *x > 0.0).collect();
            w.sort_by(f64::total_cmp);
            near(w[w.len() / 2], r.1)
        };
        if fine {
            out.push(*r);
        }
    }
    out
}

/// NZ dollars for one of a currency that is only quoted against the US dollar: NZ dollars for a
/// US dollar, divided by how many of the currency a US dollar buys.
pub fn through_dollar(home: &[(i64, f64)], foreign: &[(i64, f64)]) -> Closes {
    foreign.iter().filter_map(|(t, f)| Some((*t, on(home, *t)? / f))).collect()
}

/// Bars in NZ dollars, each at the newest rate at its time. `when` turns a bar's time into what
/// the rates are counted in (a trading day, or the time itself). `per` is how many of the price's
/// units make one of the currency (100 for pence). Bars from before the first rate are left out.
pub fn convert(bars: &[Bar], rates: &[(i64, f64)], per: f64, when: impl Fn(i64) -> i64) -> Vec<Bar> {
    bars.iter()
        .filter_map(|b| {
            let r = on(rates, when(b.t))? / per;
            Some(Bar { o: b.o * r, h: b.h * r, l: b.l * r, c: b.c * r, ..*b })
        })
        .collect()
}

/// One bar a calendar month, from daily ones.
pub fn months(daily: &[Bar]) -> Vec<Bar> {
    let month = |t: i64| {
        let d = chrono::DateTime::from_timestamp(trading_day(t) * 86_400, 0).unwrap_or_default();
        (chrono::Datelike::year(&d), chrono::Datelike::month(&d))
    };
    let mut out: Vec<Bar> = Vec::new();
    for b in daily {
        match out.last_mut() {
            Some(m) if month(m.t) == month(b.t) => {
                m.h = m.h.max(b.h);
                m.l = m.l.min(b.l);
                m.c = b.c;
                m.v += b.v;
            }
            _ => out.push(*b),
        }
    }
    out
}

/// Whether a symbol's figure is an amount of money at all. An exchange rate, a yield and a
/// measure of nerves are not, though Yahoo says "USD" for most of them.
pub fn is_money(symbol: &str) -> bool {
    const NOT: &[&str] = &["^VIX", "^VXN", "^VVIX", "^MOVE", "^SKEW", "^TNX", "^TYX", "^FVX", "^IRX", "DX-Y.NYB", "DX=F"];
    !symbol.ends_with("=X") && !NOT.contains(&symbol)
}

/// The currency a price is in: what Yahoo says, or for the index it says nothing about, the one
/// its companies trade in.
pub fn currency<'a>(symbol: &str, said: Option<&'a str>) -> Option<&'a str> {
    said.filter(|c| !c.is_empty()).or(match symbol {
        "^STOXX50E" => Some("EUR"),
        _ => None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const DAY: i64 = 86_400;

    fn bar(day: i64, c: f64) -> Bar {
        Bar { t: day * DAY, o: c - 1.0, h: c + 1.0, l: c - 2.0, c, v: 5.0 }
    }

    #[test]
    fn each_bar_gets_its_own_days_rate() {
        // No rate on day 1; none new on day 4, so day 3's stands.
        let rates = vec![(2, 1.5), (3, 2.0)];
        let got = convert(&[bar(1, 10.0), bar(2, 10.0), bar(3, 10.0), bar(4, 12.0)], &rates, 1.0, trading_day);
        assert_eq!(got.iter().map(|b| (b.t / DAY, b.c)).collect::<Vec<_>>(), vec![(2, 15.0), (3, 20.0), (4, 24.0)]);
        assert_eq!((got[0].o, got[0].h, got[0].l, got[0].v), (13.5, 16.5, 12.0, 5.0));
        // A price in pence.
        assert_eq!(convert(&[bar(3, 500.0)], &rates, 100.0, trading_day)[0].c, 10.0);
    }

    #[test]
    fn a_flat_share_shows_what_the_currency_did() {
        let bars: Vec<Bar> = (0..10).map(|d| bar(d, 100.0)).collect();
        let rates: Closes = (0..10).map(|d| (d, 1.5 + d as f64 / 100.0)).collect();
        let got = convert(&bars, &rates, 1.0, trading_day);
        assert!((got[9].c / got[0].c - 1.59 / 1.5).abs() < 1e-12);
    }

    #[test]
    fn slips_in_the_rates_go_and_real_moves_stay() {
        let mut r: Closes = (0..200).map(|d| (d, 0.0013 + d as f64 * 1e-7)).collect();
        // Four days a hundred times too high, and one nearly double.
        (50..54).for_each(|d| r[d].1 *= 100.0);
        r[120].1 *= 1.9;
        // A bad day: 17% in one go, and it stays there.
        (150..200).for_each(|d| r[d].1 *= 1.17);
        r[180].1 = 0.0;
        let got = steady(&r);
        assert_eq!(got.len(), 200 - 4 - 1 - 1);
        assert!(got.iter().all(|x| x.1 < 0.0017));
        assert!(got.iter().any(|x| x.0 == 150));
        // The first one can be a slip too.
        r[0].1 = 1.0;
        assert_eq!(steady(&r)[0].0, 1);
        assert!(steady(&[]).is_empty());
    }

    #[test]
    fn a_currency_quoted_only_against_the_dollar() {
        // 1.80 NZ dollars for a US dollar, which buys 10 kronor.
        let got = through_dollar(&[(1, 1.8), (3, 2.0)], &[(0, 10.0), (1, 10.0), (2, 9.0), (3, 8.0)]);
        assert_eq!(got.len(), 3);
        assert!((got[0].1 - 0.18).abs() < 1e-12 && (got[1].1 - 0.2).abs() < 1e-12 && (got[2].1 - 0.25).abs() < 1e-12);
    }

    #[test]
    fn months_from_days() {
        // 1 January 1970 is day 0; February starts on day 31.
        let got = months(&(0..40).map(|d| bar(d, 10.0 + d as f64)).collect::<Vec<_>>());
        assert_eq!(got.len(), 2);
        assert_eq!((got[0].o, got[0].c, got[0].h, got[0].l, got[0].v), (9.0, 40.0, 41.0, 8.0, 155.0));
        assert_eq!((got[1].t / DAY, got[1].c), (31, 49.0));
    }

    #[test]
    fn what_is_money() {
        for s in ["ZZZA", "ZZZB.AX", "^GSPC", "GC=F", "BTC-USD"] {
            assert!(is_money(s), "{s}");
        }
        for s in ["NZDUSD=X", "JPY=X", "^VIX", "^TNX", "DX-Y.NYB"] {
            assert!(!is_money(s), "{s}");
        }
        assert_eq!(currency("ZZZB.AX", Some("AUD")), Some("AUD"));
        assert_eq!(currency("^STOXX50E", None), Some("EUR"));
        assert_eq!(currency("ZZZA", Some("")), None);
    }
}

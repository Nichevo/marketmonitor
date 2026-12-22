//! The idea finder (FIND): every company in every downloaded market, tried against a typed
//! question ("NZX 50, yield > 5, above 200d").

use crate::markets::{change_of, Share, DEFS, OTHER};
use crate::Service;
use chrono::Utc;
use mm_core::screen::{parse, Facts};
use mm_sources::markets::ShareQuote;
use serde::Serialize;
use std::collections::{BTreeMap, HashMap};

/// The most companies sent back at once.
const SHOWN: usize = 300;
const USD_KEEP: i64 = 12 * 3_600;

#[derive(Debug, Clone, Serialize)]
pub struct FindView {
    pub rows: Vec<Facts>,
    /// How many fit, of how many looked through.
    pub found: usize,
    pub of: usize,
    /// The question in plain words.
    pub read: Vec<String>,
    pub problems: Vec<String>,
    /// Markets not downloaded yet.
    pub waiting: Vec<String>,
    pub oldest: Option<i64>,
}

/// US dollars for one unit of a share's currency (`rates` holds whole currencies).
fn usd(rates: &HashMap<String, f64>, currency: Option<&str>) -> Option<f64> {
    match currency? {
        "USD" => Some(1.0),
        // London prices are in pence, but company values are in pounds.
        "GBp" => rates.get("GBP").copied(),
        c => rates.get(c).copied(),
    }
}

pub(crate) fn facts(m: &Share, rates: &HashMap<String, f64>, now: i64) -> Facts {
    let q = &m.q;
    let against = |a: Option<f64>| q.price.zip(a).map(|(p, a)| p / a - 1.0);
    let mut changes = [None; 9];
    changes.iter_mut().enumerate().for_each(|(p, c)| *c = change_of(m, p));
    let (rating, rating_text) = match q.rating.as_deref().and_then(|r| r.split_once(" - ")) {
        Some((n, t)) => (n.parse().ok(), Some(t.to_string())),
        None => (None, None),
    };
    Facts {
        symbol: q.symbol.clone(),
        name: q.name.clone(),
        sector: q.sector.clone().unwrap_or_else(|| OTHER.into()),
        industry: q.industry.clone(),
        markets: vec![],
        currency: q.currency.clone(),
        price: q.price,
        changes,
        value_usd: q.market_cap.zip(usd(rates, q.currency.as_deref())).map(|(v, k)| v * k),
        pe: q.pe,
        forward_pe: q.forward_pe,
        growth: expected_growth(q.pe, q.forward_pe),
        price_to_book: q.price_to_book,
        dividend_yield: q.dividend_yield,
        place52: match (q.price, q.low52, q.high52) {
            (Some(p), Some(l), Some(h)) if h > l => Some(((p - l) / (h - l)).clamp(0.0, 1.0)),
            _ => None,
        },
        vs50: against(q.avg50),
        vs200: against(q.avg200),
        rating,
        rating_text,
        volume_x: q.volume.zip(q.avg_volume).map(|(v, a)| v / a),
        results_days: q.results_at.map(|t| (t - now) as f64 / 86_400.0).filter(|d| *d > -0.5).map(|d| d.max(0.0)),
    }
}

/// Profit a share analysts expect in the next financial year (Yahoo's forward figure: the year
/// after the one under way) against the last 12 months, from the two P/Es. One to two years ahead,
/// so not a yearly rate; and past profit is as reported, while analysts mostly leave out one-offs.
pub(crate) fn expected_growth(pe: Option<f64>, forward_pe: Option<f64>) -> Option<f64> {
    let (a, b) = (pe.filter(|x| *x > 0.0)?, forward_pe.filter(|x| *x > 0.0)?);
    Some(a / b - 1.0)
}

/// Profit a share expected next financial year against this one: a yearly rate, on analysts'
/// figures both times. None when either is a loss or missing, or a currency rate is.
pub(crate) fn year_growth(q: &ShareQuote, rates: &HashMap<String, f64>) -> Option<f64> {
    // Yahoo gives next year's in the share's own currency, but this year's in that of the accounts.
    let next = q.price? / q.forward_pe.filter(|x| *x > 0.0)?;
    let this = q.eps_this_year.filter(|x| *x > 0.0)?;
    let (own, books) = (q.currency.as_deref()?, q.reports_in.as_deref().or(q.currency.as_deref())?);
    let part = if own == "GBp" { 100.0 } else { 1.0 };
    let same = books == own || (own == "GBp" && books == "GBP");
    let turned = this * part * if same { 1.0 } else { usd(rates, Some(books))? / usd(rates, Some(own))? };
    // A few (Indian companies with dollar accounts) come in the share's currency after all. It
    // shows when turning it into that currency puts it far off next year's.
    let far = |x: f64| !(0.1..10.0).contains(&(next / x));
    let this = if far(turned) && !far(this * part) { this * part } else { turned };
    Some(next / this - 1.0)
}

impl Service {
    /// US dollar rates saved for the finder and peers.
    pub(crate) fn usd_rates(&self) -> HashMap<String, f64> {
        self.store().blob("mk:usd").ok().flatten().and_then(|(_, j)| serde_json::from_str(&j).ok()).unwrap_or_default()
    }

    /// Downloads US dollar rates for the markets' currencies twice a day. True when it did.
    pub(crate) async fn sync_usd(&self) -> bool {
        let now = Utc::now().timestamp();
        let at = self.store().blob("mk:usd").ok().flatten().map_or(0, |b| b.0);
        if now - at < USD_KEEP {
            return false;
        }
        let Some(session) = self.yahoo_session().await else { return false };
        let pairs: Vec<String> = ["NZD", "AUD", "GBP", "EUR", "JPY", "HKD", "KRW", "TWD", "CNY", "INR", "CHF", "SEK", "DKK"].iter().map(|c| format!("{c}USD=X")).collect();
        let Ok(got) = session.share_quotes(&pairs).await else { return false };
        let rates: HashMap<String, f64> = got.iter().filter_map(|q| Some((q.symbol.get(..3)?.to_string(), q.price?))).collect();
        let Ok(j) = serde_json::to_string(&rates) else { return false };
        !rates.is_empty() && self.store().put_blob("mk:usd", now, &j).is_ok()
    }

    /// Every company in the downloaded markets once, with the markets it belongs to.
    pub(crate) fn every_company(&self) -> (Vec<Facts>, Vec<String>, Option<i64>) {
        let (now, rates) = (Utc::now().timestamp(), self.usd_rates());
        let mut all: BTreeMap<String, Facts> = BTreeMap::new();
        let (mut waiting, mut oldest) = (vec![], None::<i64>);
        for def in DEFS {
            let Some(s) = self.saved_market(def.symbol) else {
                waiting.push(def.label.to_string());
                continue;
            };
            oldest = Some(oldest.map_or(s.quotes_at, |o| o.min(s.quotes_at)));
            for m in &s.members {
                all.entry(m.q.symbol.clone()).or_insert_with(|| facts(m, &rates, now)).markets.push(def.label.into());
            }
        }
        (all.into_values().collect(), waiting, oldest)
    }

    /// Companies that fit a typed question. Uses what is downloaded; nothing is fetched except
    /// currency rates when they are old.
    pub async fn find_ideas(&self, question: &str) -> FindView {
        self.sync_usd().await;
        let markets: Vec<(&str, &str)> = DEFS.iter().map(|d| (d.symbol, d.label)).collect();
        let q = parse(question, &markets);
        let (all, waiting, oldest) = self.every_company();
        let fit = q.run(&all);
        FindView { found: fit.len(), of: all.len(), rows: fit.into_iter().take(SHOWN).cloned().collect(), read: q.read, problems: q.problems, waiting, oldest }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mm_sources::markets::ShareQuote;

    #[test]
    fn facts_come_out_in_dollars() {
        // A made-up London company: price in pence, value in pounds.
        let m = Share {
            q: ShareQuote { symbol: "ZZQ.L".into(), name: "Example".into(), currency: Some("GBp".into()), price: Some(200.0), prev_close: Some(160.0), market_cap: Some(1e9), pe: Some(20.0), forward_pe: Some(16.0), avg200: Some(250.0), rating: Some("1.8 - Buy".into()), results_at: Some(864_000), volume: Some(30.0), avg_volume: Some(10.0), ..Default::default() },
            ..Default::default()
        };
        let f = facts(&m, &HashMap::from([("GBP".to_string(), 1.25)]), 0);
        assert_eq!(f.value_usd, Some(1.25e9));
        assert!((f.changes[0].unwrap() - 0.25).abs() < 1e-9);
        assert!((f.growth.unwrap() - 0.25).abs() < 1e-9);
        assert!((f.vs200.unwrap() + 0.2).abs() < 1e-9);
        assert_eq!((f.rating, f.rating_text.as_deref(), f.results_days, f.volume_x), (Some(1.8), Some("Buy"), Some(10.0), Some(3.0)));
        // Results that are out are no longer "in so many days"; an unknown currency has no value.
        let f = facts(&m, &HashMap::new(), 2_000_000);
        assert_eq!((f.results_days, f.value_usd), (None, None));
    }

    #[test]
    fn growth_between_the_two_forecasts() {
        let rates: HashMap<String, f64> = [("GBP", 1.25), ("AUD", 0.7), ("INR", 0.0125)].map(|(c, r)| (c.to_string(), r)).into();
        let g = |own: &str, books: &str, price: f64, forward_pe: f64, this: f64| {
            let q = ShareQuote { currency: Some(own.into()), reports_in: Some(books.into()), price: Some(price), forward_pe: Some(forward_pe), eps_this_year: Some(this), ..Default::default() };
            year_growth(&q, &rates)
        };
        let near = |x: Option<f64>, y: f64| assert!(x.is_some_and(|x| (x - y).abs() < 1e-9), "{x:?} is not {y}");
        near(g("USD", "USD", 110.0, 10.0, 10.0), 0.1);
        // Pence, with accounts in pounds and in dollars.
        near(g("GBp", "GBP", 1100.0, 10.0, 1.0), 0.1);
        near(g("GBp", "USD", 1100.0, 10.0, 1.25), 0.1);
        near(g("AUD", "USD", 11.0, 10.0, 0.7), 0.1);
        // Dollar accounts, but the forecast is already in rupees.
        near(g("INR", "USD", 1100.0, 10.0, 100.0), 0.1);
        assert_eq!(g("USD", "USD", 110.0, 10.0, -1.0), None);
        assert_eq!(g("USD", "CHF", 110.0, 10.0, 10.0), None);
    }
}

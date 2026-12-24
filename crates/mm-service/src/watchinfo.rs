//! The watchlist's extra columns and groups: each symbol's market (from its exchange), and its
//! sector, size and valuation from Yahoo's company profile, fetched in the background and
//! refreshed weekly. Market value follows the price between downloads.

use crate::calendar::has_company_dates;
use crate::sync::Service;
use chrono::Utc;
use mm_core::bars::{place_in, year_range};
use mm_core::hours::market_name;
use mm_sources::profile::Profile;
use serde::{Deserialize, Serialize};

const KEEP: i64 = 7 * 86_400;

/// What is saved for a company (key `facts:SYMBOL`).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Facts {
    pub sector: Option<String>,
    pub industry: Option<String>,
    pub country: Option<String>,
    pub market_cap: Option<f64>,
    /// The share price when market_cap was read, to scale it to today's price.
    pub price_then: Option<f64>,
    pub currency: Option<String>,
    pub pe: Option<f64>,
    pub forward_pe: Option<f64>,
    pub dividend_yield: Option<f64>,
    pub beta: Option<f64>,
    pub revenue_growth: Option<f64>,
    pub profit_margin: Option<f64>,
    pub target_mean: Option<f64>,
    pub recommendation: Option<String>,
    pub low52: Option<f64>,
    pub high52: Option<f64>,
}

impl Facts {
    pub fn from_profile(p: &Profile, price: Option<f64>) -> Facts {
        Facts {
            sector: p.sector.clone().or(Some("Funds".into())),
            industry: p.industry.clone(),
            country: p.country.clone(),
            market_cap: p.market_cap,
            price_then: price,
            currency: p.currency.clone(),
            pe: p.pe,
            forward_pe: p.forward_pe,
            dividend_yield: p.dividend_yield,
            beta: p.beta,
            revenue_growth: p.revenue_growth,
            profit_margin: p.profit_margin,
            target_mean: p.target_mean,
            recommendation: p.recommendation.clone(),
            low52: p.low52,
            high52: p.high52,
        }
    }
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct WatchInfo {
    pub symbol: String,
    pub market: String,
    /// "Technology"; "Funds" for an ETF or fund; "Indices", "Currencies"... for markets;
    /// None until downloaded.
    pub sector: Option<String>,
    pub industry: Option<String>,
    pub country: Option<String>,
    /// Market value at today's price, in `currency` (pounds for a share quoted in pence).
    pub market_cap: Option<f64>,
    /// The same in US dollars, so companies in different currencies sort fairly.
    pub market_cap_usd: Option<f64>,
    pub currency: Option<String>,
    pub pe: Option<f64>,
    pub forward_pe: Option<f64>,
    pub dividend_yield: Option<f64>,
    pub beta: Option<f64>,
    pub revenue_growth: Option<f64>,
    pub profit_margin: Option<f64>,
    /// Upside to the analysts' average target (fraction).
    pub to_target: Option<f64>,
    pub recommendation: Option<String>,
    /// Where the price sits in its 52-week range (0 low, 1 high).
    pub place52: Option<f64>,
    /// The lowest and highest price of the last year.
    pub low52: Option<f64>,
    pub high52: Option<f64>,
    /// Yearly volatility now (EWMA), and where it sits in its range over the last year (0..1).
    pub vol: Option<f64>,
    pub vol_place: Option<f64>,
    /// Usual spreads above (+) or below (−) its own mean over about six months, the days for half
    /// such a gap to close, and that mean price.
    pub stretch: Option<f64>,
    pub half_life: Option<f64>,
    pub mean_price: Option<f64>,
    /// Lead over the market (S&P 500, or the home market) over the last month and year.
    pub vs_1m: Option<f64>,
    pub vs_1y: Option<f64>,
}

/// One row from saved facts and today's price.
pub fn info_row(symbol: &str, f: &Facts, price: Option<f64>) -> WatchInfo {
    let scale = match (price, f.price_then) {
        (Some(p), Some(t)) if p > 0.0 && t > 0.0 => p / t,
        _ => 1.0,
    };
    let place52 = price.and_then(|p| place_in(p, (f.low52?, f.high52?)));
    WatchInfo {
        symbol: symbol.into(),
        market: market_name(symbol).into(),
        sector: fixed_sector(symbol).map(String::from).or_else(|| f.sector.clone()),
        industry: f.industry.clone(),
        country: f.country.clone(),
        market_cap: f.market_cap.map(|m| m * scale),
        market_cap_usd: None,
        // Shares in London trade in pence, but Yahoo gives the company's value in pounds.
        currency: f.currency.as_deref().map(|c| mm_core::holdings::unit(c).0.to_string()),
        pe: f.pe.map(|x| x * scale),
        forward_pe: f.forward_pe.map(|x| x * scale),
        dividend_yield: f.dividend_yield.map(|x| x / scale),
        beta: f.beta,
        revenue_growth: f.revenue_growth,
        profit_margin: f.profit_margin,
        to_target: match (f.target_mean, price) {
            (Some(t), Some(p)) if p > 0.0 => Some(t / p - 1.0),
            _ => None,
        },
        recommendation: f.recommendation.clone(),
        place52,
        low52: f.low52,
        high52: f.high52,
        ..Default::default()
    }
}

/// A sector for a symbol that isn't a company: the market groups stand in.
pub fn fixed_sector(symbol: &str) -> Option<&'static str> {
    if symbol.starts_with('^') {
        Some("Indices")
    } else if !has_company_dates(symbol) {
        Some(market_name(symbol))
    } else {
        None
    }
}

impl Service {
    fn saved_facts(&self, symbol: &str) -> Option<Facts> {
        let (_, j) = self.store().blob(&format!("facts:{symbol}")).ok().flatten()?;
        serde_json::from_str(&j).ok()
    }

    fn price(&self, symbol: &str) -> Option<f64> {
        self.store().quote(symbol).ok().flatten().and_then(|q| q.price).filter(|p| *p > 0.0)
    }

    /// US dollars for one unit of a currency, from the prices the app already follows
    /// (asks Yahoo for CURUSD=X when the currency isn't on the boards).
    fn usd_per(&self, cur: &str) -> Option<f64> {
        match cur {
            "USD" => Some(1.0),
            "JPY" => self.price("JPY=X").map(|x| 1.0 / x),
            "GBP" => Some(self.price("NZDUSD=X")? / self.price("NZDGBP=X")?),
            c => self.price(&format!("{c}USD=X")),
        }
    }

    /// Market, sector, size and valuation for each symbol.
    pub fn watch_info(&self, symbols: &[String]) -> Vec<WatchInfo> {
        let home = self.store().setting("vs_market").ok().flatten().is_some_and(|v| v == "home");
        let mut markets: std::collections::HashMap<&'static str, Vec<(i64, f64)>> = Default::default();
        symbols
            .iter()
            .map(|s| {
                let mut r = info_row(s, &self.saved_facts(s).unwrap_or_default(), self.price(s));
                r.market_cap_usd = match (r.market_cap, r.currency.as_deref()) {
                    (Some(m), Some(c)) => self.usd_per(c).map(|k| m * k),
                    _ => None,
                };
                // Saved daily prices are newer than the weekly company details, and cover indexes,
                // currencies and commodities too.
                let year = self.store().bars(s, "1d", Some(Utc::now().timestamp() - 365 * 86_400)).unwrap_or_default();
                let price = self.price(s);
                if let Some(range) = year_range(&year, price) {
                    (r.low52, r.high52) = (Some(range.0), Some(range.1));
                    r.place52 = price.and_then(|p| place_in(p, range));
                }
                let (v, st) = self.sym_models(s);
                r.vol = v.as_ref().map(|v| v.now);
                r.vol_place = v.map(|v| v.place);
                r.stretch = st.as_ref().map(|s| s.z);
                r.half_life = st.as_ref().and_then(|s| s.half_life);
                r.mean_price = st.map(|s| s.mean_price);
                if fixed_sector(s).is_none() {
                    let mk = if home { crate::defaults::benchmark_for(s) } else { "^GSPC" };
                    let m = markets.entry(mk).or_insert_with(|| self.daily_closes(mk, 400));
                    let c = self.daily_closes(s, 400);
                    if let Some(last) = m.last().map(|x| x.0) {
                        let lead = |days: i64| {
                            let from = |v: &[(i64, f64)]| -> Option<Vec<(i64, f64)>> {
                                let i = v.partition_point(|x| x.0 <= last - days);
                                (i > 0).then(|| v[i - 1..].to_vec())
                            };
                            mm_core::models::vs_market(&from(&c)?, &from(m)?).map(|v| v.excess)
                        };
                        r.vs_1m = lead(30);
                        r.vs_1y = lead(365);
                    }
                }
                r
            })
            .collect()
    }

    /// Currencies of watched companies that have no USD rate yet (to follow as CURUSD=X).
    pub fn missing_fx(&self) -> Vec<String> {
        // The store lock is taken again below, so the list is read on its own first.
        let watched = self.store().watched_symbols().unwrap_or_default();
        let mut out: Vec<String> = watched
            .iter()
            .filter_map(|s| self.saved_facts(s)?.currency)
            .map(|c| mm_core::holdings::unit(&c).0.to_string())
            .filter(|c| c.len() == 3 && c.chars().all(|x| x.is_ascii_uppercase()) && self.usd_per(c).is_none())
            .map(|c| format!("{c}USD=X"))
            .collect();
        out.sort();
        out.dedup();
        out
    }

    /// Downloads sectors for watched companies that have none saved (or older than 30 days),
    /// up to 25 a pass, a second apart. Returns how many were saved.
    pub async fn sync_sectors(&self) -> usize {
        let now = Utc::now().timestamp();
        let watched = self.store().watched_symbols().unwrap_or_default();
        let due: Vec<String> = self
            .still_listed(watched)
            .into_iter()
            .filter(|s| fixed_sector(s).is_none())
            .filter(|s| !self.store().blob(&format!("facts:{s}")).ok().flatten().is_some_and(|(at, _)| now - at < KEEP))
            .take(40)
            .collect();
        if due.is_empty() {
            return 0;
        }
        let Some(session) = self.yahoo_session().await else { return 0 };
        let mut n = 0;
        for s in due {
            // A fund has no sector in Yahoo's profile; it is saved as "Funds".
            let Ok(p) = session.profile(&s).await else { continue };
            let price = self.store().quote(&s).ok().flatten().and_then(|q| q.price);
            if let Ok(j) = serde_json::to_string(&Facts::from_profile(&p, price)) {
                let _ = self.store().put_blob(&format!("facts:{s}"), now, &j);
                n += 1;
            }
            tokio::time::sleep(std::time::Duration::from_millis(1000)).await;
        }
        n
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sectors_for_non_companies() {
        assert_eq!(fixed_sector("^NZ50"), Some("Indices"));
        assert_eq!(fixed_sector("NZDUSD=X"), Some("Currencies"));
        assert_eq!(fixed_sector("BTC-USD"), Some("Crypto"));
        assert_eq!(fixed_sector("ZZZQ.NZ"), None);
    }

    #[test]
    fn rows_follow_the_price() {
        let f = Facts { sector: Some("Technology".into()), market_cap: Some(100.0), price_then: Some(10.0), pe: Some(20.0), dividend_yield: Some(0.02), target_mean: Some(15.0), low52: Some(5.0), high52: Some(15.0), ..Default::default() };
        let r = info_row("ZZZQ.NZ", &f, Some(12.0));
        assert_eq!(r.market, "New Zealand");
        assert_eq!(r.sector.as_deref(), Some("Technology"));
        assert!((r.market_cap.unwrap() - 120.0).abs() < 1e-9);
        assert!((r.pe.unwrap() - 24.0).abs() < 1e-9);
        assert!((r.dividend_yield.unwrap() - 0.02 / 1.2).abs() < 1e-9);
        assert!((r.to_target.unwrap() - 0.25).abs() < 1e-9);
        assert!((r.place52.unwrap() - 0.7).abs() < 1e-9);
        assert_eq!(info_row("^NZ50", &Facts::default(), None).sector.as_deref(), Some("Indices"));
    }
}

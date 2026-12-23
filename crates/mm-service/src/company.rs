//! The Company page: what a company does, its size and valuation, figures by year with margins
//! and growth, analysts' view, its dates (next results, ex-dividend, recent results against
//! forecast, report filings). Details come from Yahoo and are saved for a day.

use crate::calendar::has_company_dates;
use crate::sync::Service;
use chrono::Utc;
use mm_core::calendar::{nz_date, Event, Kind};
use mm_core::forecast::{defaults, Inputs};
use mm_core::fundamentals::{cagr, growth, net_cash, place, ratio};
use mm_sources::profile::{Period, Profile};
use mm_store::Quote;
use serde::Serialize;

const DAY: i64 = 86_400;

/// One year (or quarter) of figures with the ratios worked out.
#[derive(Debug, Clone, Default, Serialize)]
pub struct Row {
    pub end: String,
    pub currency: Option<String>,
    pub revenue: Option<f64>,
    pub revenue_growth: Option<f64>,
    pub gross_margin: Option<f64>,
    pub operating_margin: Option<f64>,
    pub net_margin: Option<f64>,
    pub net_income: Option<f64>,
    pub income_growth: Option<f64>,
    pub free_cash_flow: Option<f64>,
    pub research: Option<f64>,
    pub dividends_paid: Option<f64>,
    pub cash: Option<f64>,
    pub debt: Option<f64>,
    pub net_cash: Option<f64>,
    pub equity: Option<f64>,
    pub return_on_equity: Option<f64>,
    pub shares: Option<f64>,
}

/// The scenario's starting point and where each first value came from.
#[derive(Debug, Clone, Serialize)]
pub struct ForecastStart {
    pub inputs: Inputs,
    /// Plain words: where growth, margin and P/E came from.
    pub basis: Vec<String>,
}

/// Starting inputs for the price scenarios from the latest year's figures, the analysts'
/// estimates and today's valuation.
pub fn forecast_start(profile: &Profile, years: &[Row], price: Option<f64>) -> Option<ForecastStart> {
    let price = price.filter(|p| *p > 0.0)?;
    let last = years.iter().rev().find(|r| r.revenue.is_some_and(|v| v > 0.0))?;
    let revenue = last.revenue?;
    let margin_now = last.net_margin.or(profile.profit_margin);
    let same_ccy = profile.financial_currency.is_none() || profile.financial_currency == profile.currency;
    let mut basis = Vec::new();
    // Today's value in the accounts' currency: profit x P/E works across currencies.
    let value_now = match (last.net_income, profile.pe) {
        (Some(ni), Some(pe)) if ni > 0.0 && pe > 0.0 => ni * pe,
        _ if same_ccy => profile.market_cap?,
        _ => return None,
    };
    let est = |p: &str| profile.estimates.iter().find(|e| e.period == p).and_then(|e| e.revenue_growth);
    let analyst = est("+1y").map(|g| (g, "next year")).or(est("0y").map(|g| (g, "this year")));
    let past = years.iter().rev().take(4).filter_map(|r| r.revenue_growth).collect::<Vec<_>>();
    let past_avg = (!past.is_empty()).then(|| past.iter().sum::<f64>() / past.len() as f64);
    let (g, m, pe) = defaults(analyst.map(|a| a.0), past_avg, margin_now, profile.forward_pe, profile.pe);
    basis.push(match analyst {
        Some((_, when)) => format!("Growth: analysts' revenue estimate for {when}"),
        None if past_avg.is_some() => format!("Growth: average of the last {} years", past.len()),
        None => "Growth: a guess (no estimates or history)".into(),
    });
    basis.push(if margin_now.is_some() { format!("Margin: profit margin in the year to {}", last.end) } else { "Margin: a guess (no profit figures)".into() });
    basis.push(if profile.forward_pe.is_some_and(|p| p > 0.0) { "P/E: forward P/E today".into() } else if profile.pe.is_some_and(|p| p > 0.0) { "P/E: P/E today".into() } else { "P/E: a guess of 15".into() });
    // New shares a year from the share count over the years shown.
    let shares: Vec<f64> = years.iter().filter_map(|r| r.shares).filter(|s| *s > 0.0).collect();
    let dilution = match (shares.first(), shares.last()) {
        (Some(a), Some(b)) if shares.len() > 1 => ((b / a).powf(1.0 / (shares.len() - 1) as f64) - 1.0).clamp(-0.05, 0.10),
        _ => 0.0,
    };
    let inputs = Inputs { price, revenue, value_now, margin_now, pe_now: profile.pe.filter(|p| *p > 0.0), growth: g, margin: m, pe, years: 5, dilution };
    Some(ForecastStart { inputs, basis })
}

/// Rows with margins and growth on the same period a year earlier, found by its date: many
/// companies in New Zealand, Australia and Britain report every half year, not every quarter.
pub fn rows(periods: &[Period], annual: bool) -> Vec<Row> {
    let end = |p: &Period| chrono::NaiveDate::parse_from_str(&p.end, "%Y-%m-%d").ok();
    periods
        .iter()
        .map(|p| {
            let before = end(p).and_then(|e| periods.iter().find(|b| end(b).is_some_and(|x| (350..=380).contains(&(e - x).num_days()))));
            Row {
                end: p.end.clone(),
                currency: p.currency.clone(),
                revenue: p.revenue,
                revenue_growth: growth(before.and_then(|b| b.revenue), p.revenue),
                gross_margin: ratio(p.gross_profit, p.revenue),
                operating_margin: ratio(p.operating_income, p.revenue),
                net_margin: ratio(p.net_income, p.revenue),
                net_income: p.net_income,
                income_growth: growth(before.and_then(|b| b.net_income), p.net_income),
                free_cash_flow: p.free_cash_flow,
                research: p.research,
                dividends_paid: p.dividends_paid,
                cash: p.cash,
                debt: p.debt,
                net_cash: net_cash(p.cash, p.debt),
                equity: p.equity,
                return_on_equity: if annual { ratio(p.net_income, p.equity) } else { None },
                shares: p.shares,
            }
        })
        .collect()
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct CompanyPage {
    pub symbol: String,
    pub profile: Option<Profile>,
    pub quote: Option<Quote>,
    /// Where the price sits in its 52-week range (0 low, 1 high).
    pub place52: Option<f64>,
    /// Upside to the analysts' average target (fraction).
    pub to_target: Option<f64>,
    pub years: Vec<Row>,
    pub quarters: Vec<Row>,
    /// Revenue and profit growth a year over the years shown.
    pub revenue_cagr: Option<f64>,
    pub income_cagr: Option<f64>,
    pub upcoming: Vec<Event>,
    pub results: Vec<Event>,
    pub filings: Vec<Event>,
    pub dividends: Vec<Event>,
    /// Where the price scenarios start (the sliders' first values); None without the figures.
    pub forecast: Option<ForecastStart>,
    /// When the details were downloaded (Unix seconds).
    pub fetched_at: Option<i64>,
    pub note: Option<String>,
}

impl Service {
    pub(crate) async fn saved_or_fetch<T, F, Fut>(&self, key: &str, refresh: bool, fetch: F) -> (Option<T>, Option<i64>, Option<String>)
    where
        T: serde::Serialize + serde::de::DeserializeOwned,
        F: FnOnce() -> Fut,
        Fut: std::future::Future<Output = Option<std::result::Result<T, String>>>,
    {
        let now = Utc::now().timestamp();
        let saved = self.store().blob(key).ok().flatten();
        if let Some((at, j)) = saved.as_ref().filter(|(at, _)| now - at < DAY && !refresh) {
            // Details an older version saved may not read any more: download them again.
            if let Ok(v) = serde_json::from_str(j) {
                return (Some(v), Some(*at), None);
            }
        }
        match fetch().await {
            Some(Ok(v)) => {
                if let Ok(j) = serde_json::to_string(&v) {
                    let _ = self.store().put_blob(key, now, &j);
                }
                (Some(v), Some(now), None)
            }
            other => {
                let err = match other {
                    Some(Err(e)) => e,
                    _ => "Yahoo not reachable".into(),
                };
                match saved {
                    Some((at, j)) => (serde_json::from_str(&j).ok(), Some(at), Some(format!("Showing saved details: {err}"))),
                    None => (None, None, Some(err)),
                }
            }
        }
    }

    /// A company's saved details, downloaded first when more than a day old.
    pub(crate) async fn profile_of(&self, symbol: &str) -> Option<Profile> {
        let session = self.yahoo_session().await;
        let fetch = || async move { Some(session?.profile(symbol).await.map_err(|e| e.to_string())) };
        self.saved_or_fetch::<Profile, _, _>(&format!("profile2:{symbol}"), false, fetch).await.0
    }

    /// The Company page for a symbol. `refresh` downloads again even if less than a day old.
    pub async fn company(&self, symbol: &str, refresh: bool) -> CompanyPage {
        let symbol = crate::defaults::resolve(symbol);
        let mut page = CompanyPage { symbol: symbol.clone(), ..Default::default() };
        if !has_company_dates(&symbol) {
            page.note = Some(format!("{symbol} is not a company. Company details are for shares."));
            return page;
        }
        let session = self.yahoo_session().await;
        let s2 = session.clone();
        let sym = symbol.clone();
        let (profile, at, e1) = self
            .saved_or_fetch::<Profile, _, _>(&format!("profile2:{symbol}"), refresh, || async move {
                let s = s2?;
                Some(s.profile(&sym).await.map_err(|e| e.to_string()))
            })
            .await;
        let s3 = session.clone();
        let sym = symbol.clone();
        let (annual, _, e2) = self
            .saved_or_fetch::<Vec<Period>, _, _>(&format!("annual:{symbol}"), refresh, || async move {
                Some(s3?.periods(&sym, "annual", Utc::now().timestamp() - 12 * 365 * DAY).await.map_err(|e| e.to_string()))
            })
            .await;
        let s4 = session.clone();
        let sym = symbol.clone();
        let (quarterly, _, _) = self
            .saved_or_fetch::<Vec<Period>, _, _>(&format!("quarterly:{symbol}"), refresh, || async move {
                Some(s4?.periods(&sym, "quarterly", Utc::now().timestamp() - 3 * 365 * DAY).await.map_err(|e| e.to_string()))
            })
            .await;
        if e1.is_some() && session.is_some() {
            // A stale crumb: get a new one next time.
            *self.session.lock().unwrap_or_else(|e| e.into_inner()) = None;
        }
        // Dates: fetched with the chart's events when more than a day old.
        self.sync_company(&symbol).await;
        let events = self.store().events_for(&symbol).unwrap_or_default();
        // By New Zealand's date, as events are saved. Results out this morning are no longer ahead.
        let today = nz_date(Utc::now().timestamp());
        let mut upcoming: Vec<Event> = events.iter().filter(|e| e.date >= today && matches!(e.kind, Kind::Results | Kind::Dividend) && !(e.kind == Kind::Results && e.actual.is_some())).cloned().collect();
        upcoming.sort_by_key(|e| e.date);
        upcoming.dedup_by(|a, b| a.date == b.date && a.kind == b.kind);
        let mut results: Vec<Event> = events.iter().filter(|e| e.date <= today && e.kind == Kind::Results && e.actual.is_some()).cloned().collect();
        results.sort_by_key(|e| std::cmp::Reverse(e.date));
        results.dedup_by(|a, b| a.date == b.date);
        results.truncate(12);
        let mut filings: Vec<Event> = events.iter().filter(|e| e.kind == Kind::Company && e.title.contains("filed")).cloned().collect();
        filings.sort_by_key(|e| std::cmp::Reverse(e.date));
        filings.truncate(10);
        let mut dividends: Vec<Event> = events.iter().filter(|e| e.kind == Kind::Dividend && e.date < today && e.actual.is_some()).cloned().collect();
        dividends.sort_by_key(|e| std::cmp::Reverse(e.date));
        dividends.truncate(12);
        let quote = self.store().quote(&symbol).ok().flatten();
        let price = quote.as_ref().and_then(|q| q.price);
        let years = rows(&annual.unwrap_or_default(), true);
        let quarters = rows(&quarterly.unwrap_or_default(), false);
        let span = match (years.first(), years.last()) {
            (Some(a), Some(b)) => (chrono::NaiveDate::parse_from_str(&b.end, "%Y-%m-%d").ok(), chrono::NaiveDate::parse_from_str(&a.end, "%Y-%m-%d").ok()),
            _ => (None, None),
        };
        let yrs = match span {
            (Some(b), Some(a)) => (b - a).num_days() as f64 / 365.25,
            _ => 0.0,
        };
        page.revenue_cagr = cagr(years.first().and_then(|r| r.revenue), years.last().and_then(|r| r.revenue), yrs);
        page.income_cagr = cagr(years.first().and_then(|r| r.net_income), years.last().and_then(|r| r.net_income), yrs);
        page.forecast = profile.as_ref().and_then(|p| forecast_start(p, &years, price));
        page.place52 = profile.as_ref().and_then(|p| place(price, p.low52, p.high52));
        page.to_target = profile.as_ref().and_then(|p| ratio(p.target_mean, price).map(|r| r - 1.0));
        page.note = e1.or(e2);
        page.profile = profile;
        page.quote = quote;
        page.years = years;
        page.quarters = quarters;
        page.upcoming = upcoming;
        page.results = results;
        page.filings = filings;
        page.dividends = dividends;
        page.fetched_at = at;
        page
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn year_rows() {
        let p = |end: &str, rev: f64, ni: f64| Period { end: end.into(), revenue: Some(rev), net_income: Some(ni), gross_profit: Some(rev / 2.0), equity: Some(100.0), cash: Some(30.0), debt: Some(50.0), ..Default::default() };
        let r = rows(&[p("2030-03-31", 100.0, 10.0), p("2031-03-31", 125.0, 20.0)], true);
        assert_eq!(r[0].revenue_growth, None);
        assert_eq!(r[1].revenue_growth, Some(0.25));
        assert_eq!(r[1].income_growth, Some(1.0));
        assert_eq!(r[1].gross_margin, Some(0.5));
        assert_eq!(r[1].net_margin, Some(0.16));
        assert_eq!(r[1].net_cash, Some(-20.0));
        assert_eq!(r[1].return_on_equity, Some(0.2));
        let q = rows(&[p("2030-03-31", 100.0, 10.0), p("2030-06-30", 100.0, 10.0)], false);
        assert_eq!(q[1].revenue_growth, None);
        // Half-yearly: against the same half, two rows back.
        let h = rows(&[p("2030-03-31", 100.0, 10.0), p("2030-09-30", 200.0, 10.0), p("2031-03-31", 110.0, 10.0)], false);
        assert!((h[2].revenue_growth.unwrap() - 0.1).abs() < 1e-9);
        assert_eq!(q[1].return_on_equity, None);
    }

    #[test]
    fn forecast_from_figures() {
        let p = |end: &str, rev: f64, ni: f64, sh: f64| Period { end: end.into(), revenue: Some(rev), net_income: Some(ni), shares: Some(sh), ..Default::default() };
        let years = rows(&[p("2030-03-31", 100.0, 10.0, 100.0), p("2031-03-31", 110.0, 11.0, 100.0)], true);
        let mut prof = Profile { pe: Some(20.0), currency: Some("USD".into()), financial_currency: Some("TWD".into()), ..Default::default() };
        let f = forecast_start(&prof, &years, Some(50.0)).unwrap();
        assert_eq!(f.inputs.value_now, 220.0);
        assert!((f.inputs.growth - 0.10).abs() < 1e-9);
        assert_eq!(f.inputs.pe, 20.0);
        assert_eq!(f.inputs.dilution, 0.0);
        assert!(f.basis[0].contains("last 1 years"));
        // A loss in another currency: no fair starting value.
        let loss = rows(&[p("2031-03-31", 110.0, -5.0, 100.0)], true);
        assert!(forecast_start(&prof, &loss, Some(50.0)).is_none());
        prof.financial_currency = None;
        prof.market_cap = Some(1000.0);
        assert_eq!(forecast_start(&prof, &loss, Some(50.0)).unwrap().inputs.value_now, 1000.0);
        assert!(forecast_start(&prof, &years, None).is_none());
    }
}

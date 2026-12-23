//! The DAYS page: a share's (or market's) last years day by day, and how each month of the year
//! has usually gone.

use crate::defaults::{label_for, resolve};
use crate::Service;
use anyhow::{anyhow, Result};
use chrono::{Datelike, TimeZone, Utc};
use mm_core::bars::trading_day;
use mm_core::hours::{exchange_of, Kind};
use mm_core::yeardays::{seasons, years, Season, Year};
use serde::Serialize;

/// Years drawn day by day, and years behind the usual month.
const SHOWN: usize = 6;
const LONG: usize = 20;

#[derive(Debug, Clone, Serialize)]
pub struct DaysView {
    pub symbol: String,
    pub name: String,
    pub price: Option<f64>,
    /// Newest first.
    pub years: Vec<Year>,
    pub seasons: [Season; 12],
    /// Why the latest download failed (saved prices are shown).
    pub note: Option<String>,
}

/// The trading date of a price at `t`, as a day number: the exchange's own date. Daily bars for
/// currencies start at midnight in London.
fn day_at(symbol: &str, t: i64) -> i64 {
    let ex = exchange_of(symbol);
    match ex.kind {
        Kind::Fx => (t + 3600).div_euclid(86_400),
        _ => Utc.timestamp_opt(t, 0).single().map_or(0, |d| i64::from(d.with_timezone(&ex.tz).num_days_from_ce()) - 719_163),
    }
}

impl Service {
    pub async fn year_days(&self, typed: &str) -> Result<DaysView> {
        let symbol = resolve(typed);
        let note = self.ensure_daily(&symbol).await.err().map(|e| e.to_string());
        let since = Utc::now().timestamp() - 366 * (LONG as i64 + 1) * 86_400;
        let bars = self.store().bars(&symbol, "1d", Some(since)).unwrap_or_default();
        let mut closes: Vec<(i64, f64)> = bars.iter().filter(|b| b.c > 0.0).map(|b| (trading_day(b.t), b.c)).collect();
        closes.dedup_by_key(|x| x.0);
        let quote = self.store().quote(&symbol).ok().flatten();
        // Today's price is newer than the saved day's.
        if let Some((t, p)) = quote.as_ref().and_then(|q| q.market_time.zip(q.price)).filter(|x| x.1 > 0.0) {
            let (day, last) = (day_at(&symbol, t), closes.last().map(|x| x.0));
            match last {
                Some(l) if l == day => closes.last_mut().into_iter().for_each(|x| x.1 = p),
                Some(l) if l < day => closes.push((day, p)),
                _ => {}
            }
        }
        if closes.len() < 2 {
            return Err(anyhow!("{}", note.unwrap_or_else(|| format!("There are no daily prices for {symbol}."))));
        }
        let mut all = years(&closes);
        let today = Utc.timestamp_opt(closes.last().map_or(0, |x| x.0) * 86_400, 0).single().unwrap_or_default().date_naive();
        // The first year of the history is usually a part of one.
        let from = all.len().saturating_sub(LONG);
        let seasons = seasons(&all[from..], today);
        all.reverse();
        all.truncate(SHOWN);
        let name = label_for(&symbol).map(String::from).or_else(|| quote.as_ref().and_then(|q| q.name.clone())).unwrap_or_else(|| symbol.clone());
        Ok(DaysView { price: quote.and_then(|q| q.price).or(closes.last().map(|x| x.1)), symbol, name, years: all, seasons, note })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_price_falls_on_the_exchanges_own_date() {
        // Friday 18 December 2026 is day 20805.
        let fri = 20_805 * 86_400;
        // New York: the bar at its open and the last price at 4 pm are both Friday's.
        assert_eq!((trading_day(fri + 52_200), day_at("ZZZQ", fri + 75_600)), (20_805, 20_805));
        // Auckland opens on Thursday evening UTC and closes early on Friday.
        assert_eq!((trading_day(fri - 10_800), day_at("ZZZQ.NZ", fri - 7_200), day_at("ZZZQ.NZ", fri + 13_500)), (20_805, 20_805, 20_805));
        assert_eq!(day_at("NZDUSD=X", fri + 40_000), 20_805);
    }
}

//! The DAYS page: a share's (or market's) last years day by day, and how each month of the year
//! has usually gone.

use crate::defaults::{label_for, resolve};
use crate::Service;
use anyhow::{anyhow, Result};
use chrono::{TimeZone, Utc};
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

/// Day number of a moment, as the saved daily closes count them.
fn day_of(t: i64) -> i64 {
    (t + 43_200).div_euclid(86_400)
}

impl Service {
    pub async fn year_days(&self, typed: &str) -> Result<DaysView> {
        let symbol = resolve(typed);
        let note = self.ensure_daily(&symbol).await.err().map(|e| e.to_string());
        let mut closes = self.daily_closes(&symbol, 366 * (LONG as i64 + 1));
        let quote = self.store().quote(&symbol).ok().flatten();
        // Today's price is newer than the saved day's.
        if let Some((t, p)) = quote.as_ref().and_then(|q| q.market_time.zip(q.price)).filter(|x| x.1 > 0.0) {
            let (day, last) = (day_of(t), closes.last().map(|x| x.0));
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

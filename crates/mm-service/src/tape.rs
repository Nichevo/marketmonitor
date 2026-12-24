//! The ticker's contents, from the watchlists, the last prices and the Settings choices.

use crate::defaults::{MACRO, MARKETS};
use crate::Service;
use anyhow::Result;
use chrono::{DateTime, Utc};
use mm_core::tape::{order, trading, Index, Indexes, TapeItem};
use std::collections::{HashMap, HashSet};

/// Shown with their last close even when shut.
const MAIN: &[&str] = &["^NZ50", "^AXJO", "^GSPC", "^IXIC"];
/// These trade almost round the clock, so they stand in for US shares only while those are shut.
const US_FUTURES: &[&str] = &["ES=F", "NQ=F"];

impl Service {
    pub fn tape(&self, now: DateTime<Utc>) -> Result<Vec<TapeItem>> {
        let s = self.store();
        let quotes = s.quotes()?;
        let stopped: HashSet<String> = quotes.iter().filter(|q| q.stopped.is_some()).map(|q| q.symbol.clone()).collect();
        let last: HashMap<String, Option<i64>> = quotes.into_iter().map(|q| (q.symbol, q.market_time)).collect();
        let on = |symbol: &str| trading(symbol, last.get(symbol).copied().flatten(), now);
        let us_open = on("^GSPC");
        // The VIX measures nerves rather than a market's level, so it goes with the rates.
        let indexes: Vec<Index> = MARKETS
            .iter()
            .filter(|m| m.symbol != "^VIX")
            .map(|m| Index { symbol: m.symbol.into(), open: on(m.symbol) && !(us_open && US_FUTURES.contains(&m.symbol)), main: MAIN.contains(&m.symbol) })
            .collect();
        let other: Vec<String> = if s.setting("tape_other")?.as_deref() == Some("0") { vec![] } else { MACRO.iter().map(|m| m.symbol).chain(["^VIX"]).map(String::from).collect() };
        // Watchlist order, each share once, without those that no longer trade.
        let mut watched: Vec<String> = vec![];
        for i in s.watchlists()?.into_iter().flat_map(|w| w.items) {
            if !i.symbol.is_empty() && !stopped.contains(&i.symbol) && !watched.contains(&i.symbol) {
                watched.push(i.symbol);
            }
        }
        Ok(order(&watched, &indexes, &other, Indexes::parse(&s.setting("tape_indexes")?.unwrap_or_default())))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mm_store::{Quote, Store};

    #[test]
    fn us_futures_only_while_new_york_is_shut() {
        let svc = Service::with_store(Store::open_in_memory().unwrap(), "/tmp".into());
        let id = svc.store().create_watchlist("Demo").unwrap();
        svc.store().add_items(id, &["DEMO1".into(), "DEMO2".into()]).unwrap();
        let at = |s: &str| DateTime::parse_from_rfc3339(s).unwrap().with_timezone(&Utc);
        let has = |t: DateTime<Utc>, sym: &str| svc.tape(t).unwrap().into_iter().find(|i| i.symbol == sym).map(|i| i.open);
        // 10:30 in New York.
        let day = at("2026-12-23T15:30:00Z");
        assert_eq!(has(day, "^GSPC"), Some(Some(true)));
        assert_eq!(has(day, "ES=F"), None);
        assert_eq!(has(day, "^NZ50"), Some(Some(false)));
        assert_eq!(has(day, "^N225"), None);
        assert_eq!(has(day, "GC=F"), Some(None));
        // The same time on a holiday: the last trade was yesterday.
        let q = Quote { symbol: "^GSPC".into(), market_time: Some(day.timestamp() - 66_600), ..Default::default() };
        svc.store().put_quote(&q).unwrap();
        assert_eq!(has(day, "^GSPC"), Some(Some(false)));
        assert_eq!(has(day, "ES=F"), Some(Some(true)));
        svc.store().set_setting("tape_other", "0").unwrap();
        assert_eq!(has(day, "GC=F"), None);
    }
}

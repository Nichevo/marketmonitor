//! The "Who's buying" page: the CFTC's reports of who holds the bets in US futures, kept for as
//! far back as they go, and each group's bet beside its own past.

use crate::Service;
use anyhow::{anyhow, Result};
use chrono::{Duration, NaiveDate, Utc};
use mm_core::bars::trading_day;
use mm_core::positions::{groups, market, next_out, now, tested, weekly, Bet, Held, Market, Report, Tested, GROUPS, MARKETS};
use mm_sources::cftc;
use serde::Serialize;
use std::time::Duration as Wait;

const READ: &str = "cftc:read";
/// How often new reports are looked for: they come out twice a week.
const EVERY: i64 = 3 * 3600;
const RETRY: i64 = 1800;
/// The first reports that sort traders this way.
const FIRST: (i32, u32, u32) = (2006, 1, 1);
/// Weeks of the small lines in the table.
const WEEKS: usize = 157;
const PAUSE: Wait = Wait::from_millis(500);

/// One week: the day, and each group's bet.
type Week = (i64, [f64; GROUPS]);

#[derive(Debug, Clone, Serialize)]
pub struct MarketRow {
    pub code: &'static str,
    pub name: &'static str,
    pub group: &'static str,
    pub symbol: &'static str,
    pub kind: Report,
    pub groups: [&'static str; GROUPS],
    pub day: i64,
    pub bets: [Bet; GROUPS],
    pub trail: Vec<Week>,
}

#[derive(Debug, Clone, Serialize)]
pub struct PositionsView {
    pub rows: Vec<MarketRow>,
    /// When the next report should come out.
    pub next: i64,
    pub read: Option<i64>,
    pub note: Option<String>,
}

/// One market in full.
#[derive(Debug, Clone, Serialize)]
pub struct MarketFull {
    #[serde(flatten)]
    pub row: MarketRow,
    /// Its price at the end of each of the weeks, where there is one.
    pub prices: Vec<Option<f64>>,
    /// What the price did after each group's bet had been unusual.
    pub tested: [Tested; GROUPS],
}

fn key(code: &str) -> String {
    format!("cftc:{code}")
}

/// What went wrong, without the long address that was asked.
pub(crate) fn in_short(e: impl std::fmt::Display) -> String {
    let s = e.to_string();
    if s.starts_with("network") { "it couldn't be reached".into() } else { s.split(" for url").next().unwrap_or_default().to_string() }
}

fn first() -> NaiveDate {
    NaiveDate::from_ymd_opt(FIRST.0, FIRST.1, FIRST.2).unwrap_or_default()
}

impl Service {
    pub(crate) fn held_in(&self, code: &str) -> Vec<Held> {
        self.saved_json(&key(code))
    }

    /// New reports for every market, and the whole past the first time. Returns how many markets
    /// got something.
    pub async fn sync_positions(&self) -> usize {
        let at = Utc::now().timestamp();
        if self.store().fetched_at(READ).ok().flatten().is_some_and(|t| at - t < EVERY) {
            return 0;
        }
        let mut n = 0;
        let mut failed = None;
        for r in [Report::Financial, Report::Commodity] {
            let mut waiting: Vec<(&Market, Vec<Held>)> = MARKETS.iter().filter(|m| m.report == r).map(|m| (m, self.held_in(m.code))).collect();
            // Those with a past are asked about together, from the oldest of their newest days.
            let known: Vec<&str> = waiting.iter().filter(|w| !w.1.is_empty()).map(|w| w.0.code).collect();
            let since = waiting.iter().filter_map(|w| w.1.last()).map(|h| h.day).min().map(|d| NaiveDate::default() + Duration::days(d));
            let mut asks: Vec<(Vec<&str>, NaiveDate)> = waiting.iter().filter(|w| w.1.is_empty()).map(|w| (vec![w.0.code], first())).collect();
            asks.extend(since.map(|d| (known, d)));
            for (codes, after) in asks {
                match cftc::fetch(&self.client, r, &codes, after).await {
                    Ok(mut got) => {
                        for (m, held) in waiting.iter_mut().filter(|w| codes.contains(&w.0.code)) {
                            let last = held.last().map_or(i64::MIN, |h| h.day);
                            let fresh: Vec<Held> = got.remove(m.code).unwrap_or_default().into_iter().filter(|h| h.day > last).collect();
                            if !fresh.is_empty() {
                                held.extend(fresh);
                                self.save_json(&key(m.code), held);
                                n += 1;
                            }
                        }
                    }
                    Err(e) => failed = Some(in_short(e)),
                }
                tokio::time::sleep(PAUSE).await;
            }
        }
        // One that failed is tried again sooner.
        let _ = self.store().mark_fetch(READ, if failed.is_some() { at - EVERY + RETRY } else { at });
        self.save_json("cftc:problem", &failed);
        n
    }

    fn market_row(&self, m: &'static Market, held: &[Held], weeks: usize) -> Option<MarketRow> {
        let bets = now(held)?;
        let trail: Vec<Week> = weekly(held);
        Some(MarketRow { code: m.code, name: m.name, group: m.group, symbol: m.symbol, kind: m.report, groups: groups(m.report), day: held.last()?.day, bets, trail: trail[trail.len().saturating_sub(weeks)..].to_vec() })
    }

    pub fn positions_view(&self) -> PositionsView {
        let rows = MARKETS.iter().filter_map(|m| self.market_row(m, &self.held_in(m.code), WEEKS)).collect();
        let read = self.store().fetched_at(READ).ok().flatten();
        PositionsView { rows, next: next_out(Utc::now()), read, note: self.saved_json("cftc:problem") }
    }

    /// Every week of one market since the reports began, with its price and what followed.
    pub async fn market_positions(&self, code: &str) -> Result<MarketFull> {
        let m = market(code).ok_or_else(|| anyhow!("No such market"))?;
        let _ = self.ensure_daily(m.symbol).await;
        self.market_full(m)
    }

    fn market_full(&self, m: &'static Market) -> Result<MarketFull> {
        let held = self.held_in(m.code);
        let row = self.market_row(m, &held, usize::MAX).ok_or_else(|| anyhow!("No positions for {} yet", m.name))?;
        let bars = self.store().bars(m.symbol, "1d", None).unwrap_or_default();
        let prices = row
            .trail
            .iter()
            .map(|(day, _)| {
                let i = bars.partition_point(|b| trading_day(b.t) <= *day);
                bars.get(i.checked_sub(1)?).filter(|b| trading_day(b.t) > day - 7 && b.c > 0.0).map(|b| if m.upside_down { 1.0 / b.c } else { b.c })
            })
            .collect();
        Ok(MarketFull { tested: std::array::from_fn(|g| tested(&held, g, &bars, m.upside_down)), prices, row })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mm_core::Bar;
    use mm_store::Store;
    use std::path::PathBuf;

    #[tokio::test]
    async fn the_page_and_one_market() {
        let svc = Service::with_store(Store::open_in_memory().unwrap(), PathBuf::from("/tmp"));
        assert!(svc.positions_view().rows.is_empty() && svc.market_full(market("13874+").unwrap()).is_err() && svc.market_positions("nothing").await.is_err());
        let held: Vec<Held> = (0..200).map(|w| Held { day: 20_005 + w * 7, open: 1000.0, long: [300.0 + w as f64, 100.0, 50.0, 0.0, 80.0], short: [200.0, 250.0, 50.0, 0.0, 60.0] }).collect();
        svc.save_json(&key("13874+"), &held);
        let v = svc.positions_view();
        assert_eq!(v.rows.len(), 1);
        let r = &v.rows[0];
        assert_eq!((r.name, r.day, r.trail.len(), r.groups[0]), ("S&P 500", 20_005 + 199 * 7, WEEKS, "Pension and other big funds"));
        assert_eq!((r.bets[0].place, r.bets[2].place), (Some(1.0), Some(0.5)));
        let bars: Vec<Bar> = (0..1400).map(|d| Bar::new((20_005 + d) * 86_400, 9.0, 9.0, 9.0, 9.0, 0.0)).collect();
        svc.store().put_bars("^GSPC", "1d", &bars).unwrap();
        let f = svc.market_full(market("13874+").unwrap()).unwrap();
        assert_eq!((f.row.trail.len(), f.prices.len(), f.prices[5]), (200, 200, Some(9.0)));
        assert!(f.tested[0].usual.as_ref().unwrap().month.abs() < 1e-12);
    }

    /// The real reports: `cargo test -p mm-service live_positions -- --ignored --nocapture`.
    #[tokio::test]
    #[ignore]
    async fn live_positions() {
        let svc = Service::with_store(Store::open_in_memory().unwrap(), PathBuf::from("/tmp"));
        println!("{} markets, {:?}", svc.sync_positions().await, svc.saved_json::<Option<String>>("cftc:problem"));
        for r in svc.positions_view().rows {
            println!("{} {} {}", r.name, NaiveDate::default() + Duration::days(r.day), r.trail.len());
            let f = svc.market_positions(r.code).await.unwrap();
            for g in 0..GROUPS {
                let b = &r.bets[g];
                println!("  {:28} net {:6.1}% month {:+.1?} place {:.2?}  after high {:.3?} low {:.3?} usual {:.3?}", r.groups[g], b.net, b.month, b.place, f.tested[g].high.as_ref().map(|a| (a.times, a.quarter)), f.tested[g].low.as_ref().map(|a| (a.times, a.quarter)), f.tested[g].usual.as_ref().map(|a| a.quarter));
            }
        }
    }
}

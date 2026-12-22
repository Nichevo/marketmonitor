//! Price history for every share any screen names, not only the ones followed: Congress members'
//! trades, the companies that make up each market (the top contributors and sector pages), private
//! companies, shares in the news and the calendar, and the world map's indexes. Each gets its full
//! history once, then its daily prices every day. The shorter bars are topped up every two weeks
//! (Yahoo keeps two months of them) and whenever the share is opened.

use crate::markets::market_names;
use crate::sync::DAILY_EVERY;
use crate::Service;
use mm_core::symbols::is_valid_symbol;
use mm_sources::SourceError;
use std::collections::{HashMap, HashSet};
use std::time::Duration;

const SHORT_EVERY: i64 = 14 * 86_400;
/// A symbol Yahoo doesn't know is tried again after this long.
const UNKNOWN_EVERY: i64 = 7 * 86_400;
/// Between shares, to stay welcome at Yahoo.
const PAUSE: Duration = Duration::from_millis(700);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Due {
    pub symbol: String,
    /// Only the daily prices.
    pub daily: bool,
}

/// Whether a download failed because the source has nothing for the symbol, rather than because
/// it couldn't be reached.
pub(crate) fn not_there(e: &anyhow::Error) -> bool {
    e.downcast_ref::<SourceError>().is_some_and(SourceError::is_final)
}

/// What a share's downloads so far (interval to when, and whether all of it came) leave to do.
fn due(got: Option<&HashMap<String, (i64, bool)>>, now: i64) -> Option<bool> {
    let at = |iv: &str| got.and_then(|g| g.get(iv)).copied();
    let Some((day, whole)) = at("1d") else { return Some(false) };
    if !whole {
        return (now - day >= UNKNOWN_EVERY).then_some(false);
    }
    if ["1mo", "60m", "5m"].iter().any(|iv| at(iv).is_none_or(|(t, _)| now - t >= SHORT_EVERY)) {
        return Some(false);
    }
    (now - day >= DAILY_EVERY).then_some(true)
}

impl Service {
    /// Every symbol the screens name, apart from those already followed: Congress first (latest
    /// trades first), then markets and sectors, private companies, news and the calendar.
    pub fn mentioned_symbols(&self) -> Vec<String> {
        let mut all = self.store().congress_symbols().unwrap_or_default();
        for m in market_names() {
            all.push(m.symbol.to_string());
            all.extend(self.saved_market(m.symbol).into_iter().flat_map(|s| s.members).map(|m| m.q.symbol));
        }
        all.extend(self.saved_private().into_iter().flat_map(|(_, l)| l).map(|p| p.c.symbol));
        all.extend(self.store().news_symbols().unwrap_or_default());
        all.extend(crate::world::INDEXES.iter().map(|x| x.1.to_string()));
        let mut seen: HashSet<String> = self.followed_symbols().unwrap_or_default().into_iter().collect();
        all.retain(|s| is_valid_symbol(s) && seen.insert(s.clone()));
        all
    }

    /// The mentioned shares with something to download at `now`. Those with no history at all
    /// come before top-ups.
    pub fn mentioned_due(&self, now: i64) -> Vec<Due> {
        let mut got: HashMap<String, HashMap<String, (i64, bool)>> = HashMap::new();
        let rows = self.store().all_fetched().unwrap_or_default();
        for (s, iv, at, whole) in rows {
            got.entry(s).or_default().insert(iv, (at, whole));
        }
        let mut out: Vec<Due> = self.mentioned_symbols().into_iter().filter_map(|s| Some(Due { daily: due(got.get(&s), now)?, symbol: s })).collect();
        out.sort_by_key(|d| d.daily);
        out
    }

    /// Downloads one mentioned share's prices, then pauses. Returns whether anything new came, or
    /// an error when Yahoo can't be reached or refuses, so the rest should wait.
    pub async fn sync_mentioned(&self, d: &Due) -> anyhow::Result<bool> {
        let r = if d.daily { self.ensure_daily(&d.symbol).await } else { self.ensure_history(&d.symbol).await };
        tokio::time::sleep(PAUSE).await;
        match r {
            Err(e) if not_there(&e) => Ok(false),
            r => r,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mm_core::congress::{Side, Trade};

    fn service() -> Service {
        Service::with_store(mm_store::Store::open_in_memory().unwrap(), std::env::temp_dir())
    }

    fn trade(symbol: &str, traded: &str) -> Trade {
        Trade { chamber: "House".into(), member: "Alex Demo".into(), state: "ZZ03".into(), party: "I".into(), ticker: symbol.into(), symbol: symbol.into(), asset: "Zedcorp".into(), side: Side::Buy, partial: false, owner: "Self".into(), traded: traded.into(), filed: traded.into(), low: 1001.0, high: 15000.0, doc: symbol.into() }
    }

    #[test]
    fn everything_named_is_listed_once() {
        let svc = service();
        svc.first_run_setup().unwrap();
        let id = svc.store().watchlists().unwrap()[0].id;
        svc.store().add_items(id, &["ZZZW".into()]).unwrap();
        svc.store().put_congress(&[trade("ZZZA", "2026-01-02"), trade("ZZZB", "2026-03-02"), trade("ZZZW", "2026-04-02"), trade("BAD/ONE", "2026-04-02")]).unwrap();
        let mut m = crate::markets::Saved::default();
        for s in ["ZZZA", "ZZZM"] {
            m.members.push(crate::markets::Share { q: mm_sources::markets::ShareQuote { symbol: s.into(), ..Default::default() }, ..Default::default() });
        }
        svc.store().put_blob("mk:^GSPC", 1, &serde_json::to_string(&m).unwrap()).unwrap();
        svc.store().put_stories("ZZZN", &[("1".into(), 1, "{}".into())]).unwrap();
        let all = svc.mentioned_symbols();
        assert_eq!(all[..2], ["ZZZB", "ZZZA"], "the latest Congress trade first");
        for s in ["ZZZM", "ZZZN", "^NDX", "^AEX"] {
            assert_eq!(all.iter().filter(|x| *x == s).count(), 1, "{s}");
        }
        // Followed already, or not a symbol.
        assert!(!all.iter().any(|s| ["ZZZW", "^GSPC", "BAD/ONE", ""].contains(&s.as_str())));
    }

    #[test]
    fn what_is_due() {
        let now = 1_000 * 86_400;
        let got = |day: (i64, bool), short: i64| -> HashMap<String, (i64, bool)> { [("1d", day), ("1mo", (short, true)), ("60m", (short, true)), ("5m", (short, false))].into_iter().map(|(k, v)| (k.to_string(), v)).collect() };
        assert_eq!(due(None, now), Some(false));
        // Daily prices only.
        assert_eq!(due(Some(&[("1d".to_string(), (now, true))].into_iter().collect()), now), Some(false));
        assert_eq!(due(Some(&got((now - 60, true), now - 60)), now), None);
        assert_eq!(due(Some(&got((now - 2 * 86_400, true), now - 2 * 86_400)), now), Some(true));
        assert_eq!(due(Some(&got((now - 60, true), now - 20 * 86_400)), now), Some(false));
        // Not on Yahoo.
        assert_eq!(due(Some(&got((now - 86_400, false), now)), now), None);
        assert_eq!(due(Some(&got((now - 8 * 86_400, false), now)), now), Some(false));
    }

    #[test]
    fn new_shares_come_before_top_ups() {
        let svc = service();
        let now = 1_800_000_000;
        svc.store().put_congress(&[trade("ZZZA", "2026-03-02"), trade("ZZZB", "2026-01-02")]).unwrap();
        for iv in ["1d", "1mo", "60m", "5m"] {
            svc.store().mark_fetched("ZZZA", iv, now - 2 * 86_400, true).unwrap();
        }
        let d = svc.mentioned_due(now);
        assert_eq!(d[0], Due { symbol: "ZZZB".into(), daily: false });
        assert_eq!(d.last(), Some(&Due { symbol: "ZZZA".into(), daily: true }));
    }

    /// Asks the real Yahoo. Run by hand: `cargo test -p mm-service live_mentioned -- --ignored --nocapture`
    #[tokio::test]
    #[ignore = "needs the internet"]
    async fn live_mentioned() {
        use crate::charts::Range;
        let svc = service();
        let now = chrono::Utc::now();
        for s in ["VMRK", "BRK-B", "VFIAX", "FPH.NZ", "^AEX", "ZZZQQ"] {
            // As a share stood before: daily prices only.
            let _ = svc.ensure_daily(s).await;
            let had = svc.chart(s, Range::M1, now).unwrap().bars.len();
            let need = svc.open_symbol(s);
            let got = svc.sync_mentioned(&Due { symbol: s.into(), daily: false }).await;
            let bars: Vec<usize> = [Range::D1, Range::D5, Range::M1, Range::Y1, Range::Max].iter().map(|r| svc.chart(s, *r, now).unwrap().bars.len()).collect();
            println!("{s}: 1M had {had} bars, {need:?}, {got:?}; 1D 5D 1M 1Y MAX now {bars:?}; then {:?}", svc.open_symbol(s));
        }
        // Two months away: the 5-minute bars are too old to top up from where they stopped.
        let old = now.timestamp() - 100 * 86_400;
        svc.store().forget_symbol("MPC").unwrap();
        svc.store().put_bars("MPC", "5m", &[mm_core::Bar::new(old, 1.0, 1.0, 1.0, 1.0, 1.0)]).unwrap();
        svc.store().mark_fetched("MPC", "5m", old, true).unwrap();
        println!("MPC after a long gap: {:?}, {} 5-minute bars", svc.ensure_history("MPC").await, svc.store().bars("MPC", "5m", None).unwrap().len());
    }
}

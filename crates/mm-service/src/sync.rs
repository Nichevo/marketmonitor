//! Keeps the store up to date. Quotes come from Yahoo's one-day chart (5-minute bars, which are
//! kept too). Each symbol's full history is downloaded once (daily and monthly to the start,
//! hourly for two years, 5-minute for 60 days); after that only the bars since the last one
//! saved are fetched.

use crate::alerts::{Alert, Alerts};
use crate::charts::{self, ChartData, Range};
use crate::defaults::{self, benchmark_for, MACRO, MARKETS};
use crate::scan::{self, ScanRow};
use anyhow::Result;
use chrono::{DateTime, Utc};
use futures::stream::{self, StreamExt};
use mm_core::hours::{exchange_of, is_open};
use mm_core::longview::{self, LongStats};
use mm_core::trend::{self, TrendRead};
use mm_core::Bar;
use mm_sources::yahoo::{self, Interval, Span};
use mm_sources::{stooq, SourceError};
use mm_store::{Quote, Store};
use serde::Serialize;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};

/// How many requests run at once. Yahoo starts refusing above a handful.
const PARALLEL: usize = 4;

pub struct Service {
    store: Mutex<Store>,
    pub(crate) client: reqwest::Client,
    pub home: PathBuf,
    alerts: Mutex<Alerts>,
    refreshed: Mutex<HashMap<String, i64>>,
    /// Yahoo cookie + crumb for company dates, made when first needed.
    pub(crate) session: Mutex<Option<std::sync::Arc<mm_sources::company::Session>>>,
    /// Calendar feeds that failed on their last try.
    pub(crate) problems: Mutex<std::collections::BTreeMap<String, String>>,
    /// Measured cases for the "what happened next" page, rebuilt in the background.
    pub(crate) after: Mutex<Option<std::sync::Arc<crate::after::Cache>>>,
    /// The last correlation fit, reused while the shares and closes stay the same.
    pub(crate) corr: Mutex<Option<std::sync::Arc<crate::models::CorrCache>>>,
    /// Held while a market's members and prices download, so two pages don't fetch them twice.
    pub(crate) markets: tokio::sync::Mutex<()>,
    /// Held while your shares' prices download.
    pub(crate) holdings_lock: tokio::sync::Mutex<()>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Analysis {
    pub symbol: String,
    pub label: Option<String>,
    pub quote: Option<Quote>,
    pub exchange: String,
    pub open: bool,
    pub benchmark: String,
    pub trend: Option<TrendRead>,
    pub long: Option<LongStats>,
    pub avg_volume: Option<f64>,
    pub first_bar: Option<i64>,
    /// Return over each range, in percent.
    pub returns: Vec<(String, Option<f64>)>,
}

/// One bar for the latest trading date, from that date's 5-minute bars.
pub fn today_bar(symbol: &str, m5: &[Bar]) -> Option<Bar> {
    let last = m5.last()?;
    let ex = exchange_of(symbol);
    let date = |t: i64| DateTime::<Utc>::from_timestamp(t, 0).unwrap_or_default().with_timezone(&ex.tz).date_naive();
    let d = date(last.t);
    let day: Vec<&Bar> = m5.iter().filter(|b| date(b.t) == d).collect();
    let first = day.first()?;
    Some(Bar {
        t: first.t,
        o: first.o,
        h: day.iter().map(|b| b.h).fold(f64::MIN, f64::max),
        l: day.iter().map(|b| b.l).fold(f64::MAX, f64::min),
        c: last.c,
        v: day.iter().map(|b| b.v).sum(),
    })
}

/// Daily bars with today's bar brought up to date from the 5-minute bars.
pub fn with_today(symbol: &str, mut daily: Vec<Bar>, m5: &[Bar]) -> Vec<Bar> {
    let Some(today) = today_bar(symbol, m5) else { return daily };
    let ex = exchange_of(symbol);
    let date = |t: i64| DateTime::<Utc>::from_timestamp(t, 0).unwrap_or_default().with_timezone(&ex.tz).date_naive();
    match daily.last() {
        Some(l) if date(l.t) == date(today.t) => {
            let n = daily.len() - 1;
            daily[n] = Bar { t: l.t, ..today };
        }
        Some(l) if l.t > today.t => {}
        _ => daily.push(today),
    }
    daily
}

/// Daily bars made from hourly ones, by the exchange's own trading date, for days the daily
/// history doesn't have. Yahoo serves some indices (the CSI 300) with only today's daily bar but
/// years of hourly bars; real daily bars are kept wherever they exist.
pub fn fill_daily(symbol: &str, daily: Vec<Bar>, hourly: &[Bar]) -> Vec<Bar> {
    if hourly.is_empty() {
        return daily;
    }
    let ex = exchange_of(symbol);
    let date = |t: i64| DateTime::<Utc>::from_timestamp(t, 0).unwrap_or_default().with_timezone(&ex.tz).date_naive();
    let have: std::collections::HashSet<_> = daily.iter().map(|b| date(b.t)).collect();
    let mut made: Vec<Bar> = Vec::new();
    let mut cur: Option<(chrono::NaiveDate, Bar)> = None;
    for h in hourly {
        let d = date(h.t);
        match cur.as_mut() {
            Some((cd, b)) if *cd == d => {
                b.h = b.h.max(h.h);
                b.l = b.l.min(h.l);
                b.c = h.c;
                b.v += h.v;
            }
            _ => {
                if let Some((cd, b)) = cur.take() {
                    if !have.contains(&cd) {
                        made.push(b);
                    }
                }
                cur = Some((d, *h));
            }
        }
    }
    if let Some((cd, b)) = cur {
        if !have.contains(&cd) {
            made.push(b);
        }
    }
    if made.is_empty() {
        return daily;
    }
    made.extend(daily);
    made.sort_by_key(|b| b.t);
    made
}

fn quote_from(meta: &yahoo::Meta, now: i64) -> Quote {
    Quote {
        symbol: meta.symbol.clone(),
        name: meta.name.clone(),
        currency: meta.currency.clone(),
        exchange: meta.exchange.clone(),
        price: meta.price,
        prev_close: meta.previous_close,
        day_high: meta.day_high,
        day_low: meta.day_low,
        volume: meta.volume,
        market_time: meta.market_time,
        updated_at: now,
        error: None,
    }
}

impl Service {
    /// Fixes watchlist entries saved as a market's bare name (FTSE, NZ50), which Yahoo doesn't
    /// know, to the Yahoo form. Returns how many changed.
    pub fn fix_market_names(&self) -> usize {
        let syms = self.store().watched_symbols().unwrap_or_default();
        let mut n = 0;
        for s in syms {
            if let Some(m) = crate::defaults::market_symbol(&s) {
                n += self.store().replace_symbol(&s, &m).unwrap_or(0);
            }
        }
        n
    }

    pub fn open(home: &Path) -> Result<Self> {
        let store = Store::open(&crate::paths::database(home))?;
        Ok(Self::with_store(store, home.to_path_buf()))
    }

    pub fn with_store(store: Store, home: PathBuf) -> Self {
        Self { store: Mutex::new(store), client: mm_sources::client(), home, alerts: Mutex::new(Alerts::default()), refreshed: Mutex::new(HashMap::new()), session: Mutex::new(None), problems: Mutex::new(Default::default()), after: Mutex::new(None), corr: Mutex::new(None), markets: tokio::sync::Mutex::new(()), holdings_lock: tokio::sync::Mutex::new(()) }
    }

    /// The store, for the window's simple reads and writes. Never hold it across an await.
    pub fn store(&self) -> MutexGuard<'_, Store> {
        self.store.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Makes the first watchlist on a new install.
    pub fn first_run_setup(&self) -> Result<()> {
        let mut s = self.store();
        if s.first_run()? {
            s.create_watchlist("Watchlist")?;
        }
        Ok(())
    }

    pub fn setting_f64(&self, key: &str, default: f64) -> f64 {
        self.store().setting(key).ok().flatten().and_then(|v| v.parse().ok()).unwrap_or(default)
    }

    /// Everything the app keeps quotes for: watchlists, pins, price alerts, world markets and the macro board.
    pub fn all_symbols(&self) -> Result<Vec<String>> {
        // Exchange rates for watched companies' currencies (market values in US dollars).
        let fx = self.missing_fx();
        let alerts = self.alert_symbols();
        let s = self.store();
        let mut out: Vec<String> = MARKETS.iter().chain(MACRO).map(|x| x.symbol.to_string()).collect();
        for sym in s.watched_symbols()?.into_iter().chain(s.pins()?.into_iter().map(|p| p.symbol)).chain(fx).chain(alerts) {
            if !sym.is_empty() && !out.contains(&sym) {
                out.push(sym);
            }
        }
        Ok(out)
    }

    /// Symbols due a fresh quote: every `open_secs` while their market trades, every
    /// `closed_secs` while it is shut.
    pub fn due(&self, symbols: &[String], now: DateTime<Utc>, open_secs: i64, closed_secs: i64) -> Vec<String> {
        let r = self.refreshed.lock().unwrap_or_else(|e| e.into_inner());
        symbols
            .iter()
            .filter(|s| {
                let every = if is_open(&exchange_of(s), now) { open_secs } else { closed_secs };
                r.get(*s).is_none_or(|t| now.timestamp() - t >= every)
            })
            .cloned()
            .collect()
    }

    /// Makes every symbol due again ("refresh now").
    pub fn forget_refresh_times(&self) {
        self.refreshed.lock().unwrap_or_else(|e| e.into_inner()).clear();
    }

    pub async fn search(&self, query: &str) -> Result<Vec<yahoo::Found>> {
        Ok(yahoo::search(&self.client, query).await?)
    }

    /// Fetches fresh quotes (and today's 5-minute bars) for these symbols. A failure keeps the
    /// last good price and records the error on the quote.
    pub async fn refresh(&self, symbols: &[String]) -> Vec<Quote> {
        let now = Utc::now().timestamp();
        let results: Vec<(String, Result<yahoo::Chart, SourceError>)> = stream::iter(symbols.iter().cloned())
            .map(|s| async move {
                let r = yahoo::fetch_chart(&self.client, &s, Interval::M5, Span::Range("1d")).await;
                (s, r)
            })
            .buffer_unordered(PARALLEL)
            .collect()
            .await;
        let mut out = Vec::new();
        let mut st = self.store();
        for (sym, r) in results {
            self.refreshed.lock().unwrap_or_else(|e| e.into_inner()).insert(sym.clone(), now);
            let q = match r {
                Ok(c) => {
                    let _ = st.put_bars(&sym, "5m", &c.bars);
                    let mut q = quote_from(&c.meta, now);
                    q.symbol = sym.clone();
                    q
                }
                Err(e) => {
                    let mut q = st.quote(&sym).ok().flatten().unwrap_or(Quote { symbol: sym.clone(), ..Default::default() });
                    q.error = Some(e.to_string());
                    q.updated_at = now;
                    q
                }
            };
            let _ = st.put_quote(&q);
            out.push(q);
        }
        out
    }

    /// Downloads whatever history is missing for one symbol. Returns true when anything new came.
    pub async fn ensure_history(&self, symbol: &str) -> Result<bool> {
        self.ensure_intervals(symbol, false).await
    }

    /// Only the daily history (for shares the "what happened next" page measures), topped up
    /// daily.
    pub async fn ensure_daily(&self, symbol: &str) -> Result<bool> {
        self.ensure_intervals(symbol, true).await
    }

    async fn ensure_intervals(&self, symbol: &str, daily_only: bool) -> Result<bool> {
        let now = Utc::now().timestamp();
        // (interval, first download, refresh after seconds, overlap when topping up)
        let plan: [(Interval, &str, i64, i64); 4] = [
            (Interval::D1, "max", if daily_only { 86400 } else { 6 * 3600 }, 10 * 86400),
            (Interval::Mo1, "max", 86400, 62 * 86400),
            (Interval::H1, "730d", 3600, 2 * 86400),
            (Interval::M5, "60d", 1800, 86400),
        ];
        let mut changed = false;
        for (iv, full, stale, overlap) in plan.into_iter().take(if daily_only { 1 } else { 4 }) {
            let code = iv.code();
            let (fetched, last) = {
                let s = self.store();
                (s.fetched(symbol, code)?, s.last_bar_time(symbol, code)?)
            };
            let span = match (fetched, last) {
                (Some((at, true)), Some(_)) if now - at < stale => continue,
                (Some((_, true)), Some(l)) => Span::Since(l - overlap),
                _ => Span::Range(full),
            };
            let complete = matches!(span, Span::Range(_)) || fetched.is_some_and(|f| f.1);
            match yahoo::fetch_chart(&self.client, symbol, iv, span).await {
                Ok(c) => {
                    let mut s = self.store();
                    s.put_bars(symbol, code, &c.bars)?;
                    s.mark_fetched(symbol, code, now, complete)?;
                    changed |= !c.bars.is_empty();
                }
                Err(e) if iv == Interval::D1 && fetched.is_none() => {
                    // US shares: Stooq's daily history when Yahoo refuses.
                    let Some(url) = stooq::daily_url(symbol).filter(|_| !symbol.contains(['.', '^', '='])) else { return Err(e.into()) };
                    let text = self.client.get(url).send().await?.text().await?;
                    let bars = stooq::parse_daily(&text)?;
                    let mut s = self.store();
                    s.put_bars(symbol, code, &bars)?;
                    s.mark_fetched(symbol, code, now, true)?;
                    changed |= !bars.is_empty();
                }
                Err(SourceError::NoData(_)) => {
                    self.store().mark_fetched(symbol, code, now, false)?;
                }
                Err(e) => return Err(e.into()),
            }
        }
        Ok(changed)
    }

    /// Folds 5-minute bars older than 60 days into hourly ones.
    pub fn tidy(&self) -> Result<usize> {
        self.store().fold_intraday(Utc::now().timestamp() - 60 * 86400)
    }

    fn daily_now(&self, s: &Store, symbol: &str) -> Result<Vec<Bar>> {
        let mut daily = s.bars(symbol, "1d", None)?;
        // Short daily history (some indices): fill from the hourly bars.
        if daily.len() < 60 {
            daily = fill_daily(symbol, daily, &s.bars(symbol, "60m", None)?);
        }
        let since = Utc::now().timestamp() - 4 * 86400;
        Ok(with_today(symbol, daily, &s.bars(symbol, "5m", Some(since))?))
    }

    pub fn chart(&self, symbol: &str, range: Range, now: DateTime<Utc>) -> Result<ChartData> {
        let s = self.store();
        let (stored, extra) = match range {
            Range::M1 => (s.bars(symbol, "60m", Some(now.timestamp() - 120 * 86400))?, s.bars(symbol, "5m", Some(now.timestamp() - 31 * 86400))?),
            Range::D1 | Range::D5 => (s.bars(symbol, "5m", Some(now.timestamp() - 14 * 86400))?, vec![]),
            Range::Max => {
                let m = s.bars(symbol, "1mo", None)?;
                // Too few monthly bars (see fill_daily): weekly bars from the daily ones.
                if m.len() < 24 { (charts::weekly(&self.daily_now(&s, symbol)?), vec![]) } else { (m, vec![]) }
            }
            _ => (self.daily_now(&s, symbol)?, vec![]),
        };
        let mut c = charts::build(symbol, range, &stored, &extra, now);
        // The market line (button VS MKT): daily and longer charts only.
        let home = s.setting("vs_market").ok().flatten().is_some_and(|v| v == "home");
        let mk = if home { benchmark_for(symbol) } else { "^GSPC" };
        if !range.is_intraday() && mk != symbol {
            let m = if range == Range::Max { s.bars(mk, "1mo", None)? } else { self.daily_now(&s, mk)? };
            if !m.is_empty() {
                c.market = charts::align_closes(&c.bars, &m);
                c.market_symbol = Some(mk.to_string());
                c.market_name = Some(defaults::label_for(mk).unwrap_or(mk).to_string());
            }
        }
        Ok(c)
    }

    pub fn analysis(&self, symbol: &str) -> Result<Analysis> {
        let now = Utc::now();
        let s = self.store();
        let daily = self.daily_now(&s, symbol)?;
        let bench_sym = benchmark_for(symbol);
        let bench = if bench_sym != symbol { self.daily_now(&s, bench_sym)? } else { vec![] };
        let bench_name = defaults::label_for(bench_sym).unwrap_or(bench_sym);
        let trend = trend::read(&daily, (!bench.is_empty()).then_some((bench_name, bench.as_slice())));
        let long = longview::stats(&s.bars(symbol, "1mo", None)?);
        let ex = exchange_of(symbol);
        let ret = |from: i64| -> Option<f64> {
            let i = daily.partition_point(|b| b.t < from);
            let base = if i > 0 { daily.get(i - 1)? } else { return None };
            Some((daily.last()?.c / base.c - 1.0) * 100.0)
        };
        let t = now.timestamp();
        let jan1 = chrono::NaiveDate::from_ymd_opt(chrono::Datelike::year(&now), 1, 1).unwrap().and_hms_opt(0, 0, 0).unwrap().and_utc().timestamp();
        let quote = s.quote(symbol)?;
        let returns = vec![
            ("1D".to_string(), quote.as_ref().and_then(|q| q.change_pct())),
            ("5D".into(), ret(t - 7 * 86400)),
            ("1M".into(), ret(t - 31 * 86400)),
            ("3M".into(), ret(t - 92 * 86400)),
            ("6M".into(), ret(t - 183 * 86400)),
            ("YTD".into(), ret(jan1)),
            ("1Y".into(), ret(t - 366 * 86400)),
            ("5Y".into(), ret(t - (5 * 365 + 2) * 86400)),
            ("10Y".into(), ret(t - (10 * 365 + 3) * 86400)),
        ];
        Ok(Analysis {
            symbol: symbol.to_string(),
            label: defaults::label_for(symbol).map(str::to_string),
            quote,
            exchange: ex.name.to_string(),
            open: is_open(&ex, now),
            benchmark: bench_name.to_string(),
            trend,
            long,
            avg_volume: s.average_volume(symbol, 50)?,
            first_bar: daily.first().map(|b| b.t),
            returns,
        })
    }

    pub fn scanner(&self, symbols: &[String]) -> Result<Vec<ScanRow>> {
        let s = self.store();
        let mut rows = Vec::new();
        for sym in symbols {
            if let Some(r) = scan::row(sym, &self.daily_now(&s, sym)?) {
                rows.push(r);
            }
        }
        Ok(rows)
    }

    /// Small price lines for the pinned panel and ticker: today's 5-minute closes.
    pub fn sparkline(&self, symbol: &str) -> Result<Vec<(i64, f64)>> {
        let s = self.store();
        let m5 = s.bars(symbol, "5m", Some(Utc::now().timestamp() - 5 * 86400))?;
        let c = charts::build(symbol, Range::D1, &m5, &[], Utc::now());
        Ok(c.bars.iter().map(|b| (b.t, b.c)).collect())
    }

    /// Move alerts for fresh quotes of watched (not fixed) symbols.
    pub fn check_alerts(&self, quotes: &[Quote]) -> Vec<Alert> {
        let step = self.setting_f64("alert_step_pct", 3.0);
        let watched = self.store().watched_symbols().unwrap_or_default();
        let mine: Vec<Quote> = quotes.iter().filter(|q| watched.contains(&q.symbol)).cloned().collect();
        let names: HashMap<String, String> = mine.iter().map(|q| (q.symbol.clone(), q.name.clone().unwrap_or_else(|| q.symbol.clone()))).collect();
        self.alerts.lock().unwrap_or_else(|e| e.into_inner()).check(&mine, step, |s| names.get(s).cloned().unwrap_or_else(|| s.to_string()))
    }
}

#[cfg(test)]
mod fill_tests {
    use super::*;

    #[test]
    fn daily_bars_from_hourly_where_missing() {
        // Shanghai: 01:30 and 03:30 UTC are the same trading date (09:30, 11:30 local).
        let h = |t: i64, c: f64| Bar { t, o: c, h: c + 1.0, l: c - 1.0, c, v: 10.0 };
        let day = 86_400;
        let hourly = vec![h(5400, 100.0), h(12600, 102.0), h(day + 5400, 103.0), h(day + 12600, 101.0)];
        let real = vec![Bar { t: day + 5400, o: 1.0, h: 1.0, l: 1.0, c: 1.0, v: 1.0 }];
        let got = fill_daily("000300.SS", real, &hourly);
        assert_eq!(got.len(), 2);
        assert_eq!((got[0].o, got[0].h, got[0].l, got[0].c, got[0].v), (100.0, 103.0, 99.0, 102.0, 20.0));
        assert_eq!(got[1].c, 1.0, "the real daily bar is kept");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn today_bar_updates_last_daily() {
        // NZ: 21:00 UTC on 3 Dec is 10:00 on 4 Dec in Auckland.
        let open = 1733259600;
        let m5: Vec<Bar> = (0..10).map(|i| Bar::new(open + i * 300, 10.0 + i as f64, 11.0 + i as f64, 9.0, 10.5 + i as f64, 2.0)).collect();
        let daily = vec![Bar::new(open - 86400, 9.0, 9.5, 8.5, 9.0, 100.0), Bar::new(open, 10.0, 10.0, 10.0, 10.0, 1.0)];
        let d = with_today("FPH.NZ", daily.clone(), &m5);
        assert_eq!(d.len(), 2);
        assert_eq!(d[1].c, 19.5);
        assert_eq!(d[1].h, 20.0);
        assert_eq!(d[1].v, 20.0);
        // Without today's daily bar yet, it is added.
        let d = with_today("FPH.NZ", daily[..1].to_vec(), &m5);
        assert_eq!(d.len(), 2);
    }

    #[test]
    fn due_respects_market_hours() {
        let svc = Service::with_store(Store::open_in_memory().unwrap(), PathBuf::from("/tmp"));
        // Saturday: shares are closed, crypto trades.
        let sat = DateTime::parse_from_rfc3339("2026-12-19T15:00:00Z").unwrap().with_timezone(&Utc);
        svc.refreshed.lock().unwrap().insert("NVDA".into(), sat.timestamp() - 60);
        svc.refreshed.lock().unwrap().insert("BTC-USD".into(), sat.timestamp() - 60);
        let due = svc.due(&["NVDA".into(), "BTC-USD".into(), "AMD".into()], sat, 30, 900);
        assert_eq!(due, ["BTC-USD", "AMD"]);
    }

    #[test]
    fn all_symbols_includes_watchlist_once() {
        let svc = Service::with_store(Store::open_in_memory().unwrap(), PathBuf::from("/tmp"));
        svc.first_run_setup().unwrap();
        let id = svc.store().watchlists().unwrap()[0].id;
        svc.store().add_items(id, &["NVDA".into(), "^NZ50".into()]).unwrap();
        svc.store().add_items(id, &["FTSE".into()]).unwrap();
        assert_eq!(svc.fix_market_names(), 1);
        assert!(svc.store().watched_symbols().unwrap().contains(&"^FTSE".to_string()));
        let ftse = svc.store().watchlists().unwrap()[0].items.iter().find(|i| i.symbol == "^FTSE").unwrap().id;
        svc.store().remove_item(ftse).unwrap();
        let all = svc.all_symbols().unwrap();
        assert_eq!(all.iter().filter(|s| *s == "^NZ50").count(), 1);
        assert!(all.contains(&"NVDA".to_string()));
    }
}

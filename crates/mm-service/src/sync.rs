//! Keeps the store up to date. Quotes come from Yahoo's one-day chart (5-minute bars, which are
//! kept too). Each symbol's full history is downloaded once (daily and monthly to the start,
//! hourly for two years, 5-minute for 60 days); after that only the bars since the last one
//! saved are fetched.

use crate::alerts::Alert;
use crate::athome::{self, InHome};
use crate::charts::{self, ChartData, Range};
use crate::defaults::{self, benchmark_for, MACRO, MARKETS};
use crate::scan::{self, ScanRow};
use anyhow::Result;
use chrono::{DateTime, Utc};
use futures::stream::{self, StreamExt};
use mm_core::bars::SAME_DAY;
use mm_core::hours::{exchange_of, is_open};
use mm_core::longview::{self, LongStats};
use mm_core::stopped::{self, Stopped};
use mm_core::tape::trading;
use mm_core::trend::{self, TrendRead};
use mm_core::Bar;
use mm_sources::yahoo::{self, Interval, Span};
use mm_sources::{simplicity, stooq, SourceError};
use mm_store::{Quote, Store};
use serde::Serialize;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};

/// A daily history is topped up once a day for shares nobody follows closely.
pub(crate) const DAILY_EVERY: i64 = 86_400;
/// How long Yahoo keeps 5-minute bars (60 days, less one to be safe).
const M5_KEPT: i64 = 59 * 86_400;
/// How many opened shares keep live prices.
const OPENED: usize = 4;

/// What opening a share's chart has to do first.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Need {
    Nothing,
    /// There are prices to draw; newer ones can follow.
    TopUp,
    /// Some of the history was never downloaded.
    Download,
}

/// Which bar sizes to download.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Which {
    All,
    /// Days, topped up when that was last done more than so many seconds ago.
    Daily(i64),
    /// 5 minutes.
    Minutes,
}

/// How many requests run at once. Yahoo starts refusing above a handful.
const PARALLEL: usize = 4;
/// Seconds between questions about the price of a fund, which has one a day at most.
const FUND_EVERY: i64 = 3 * 3600;
/// Seconds between questions about a share that Yahoo no longer has.
const NOT_LISTED_EVERY: i64 = 6 * 3600;

pub struct Service {
    store: Mutex<Store>,
    pub(crate) client: reqwest::Client,
    pub home: PathBuf,
    /// Alerts held back by a pause or quiet hours.
    pub(crate) waiting: Mutex<Vec<Alert>>,
    /// When each price was last asked for, and whether there is such a share to ask about.
    refreshed: Mutex<HashMap<String, (i64, bool)>>,
    /// Yahoo cookie + crumb for company dates, made when first needed.
    pub(crate) session: Mutex<Option<std::sync::Arc<mm_sources::company::Session>>>,
    /// Calendar feeds that failed on their last try.
    pub(crate) upkeep: crate::upkeep::Upkeep,
    pub(crate) problems: Mutex<std::collections::BTreeMap<String, String>>,
    /// Measured cases for the "what happened next" page, rebuilt in the background.
    pub(crate) after: Mutex<Option<std::sync::Arc<crate::after::Cache>>>,
    /// The last correlation fit, reused while the shares and closes stay the same.
    pub(crate) corr: Mutex<Option<std::sync::Arc<crate::models::CorrCache>>>,
    /// Held while a market's members and prices download, so two pages don't fetch them twice.
    pub(crate) markets: tokio::sync::Mutex<()>,
    /// Held while your shares' prices download.
    pub(crate) holdings_lock: tokio::sync::Mutex<()>,
    /// One lock per symbol whose history is downloading, so nothing is fetched twice at once.
    downloading: Mutex<HashMap<String, Arc<tokio::sync::Mutex<()>>>>,
    /// The last few shares opened that nothing else follows: they get live prices too.
    opened: Mutex<Vec<String>>,
    /// Saved weekly forecasts beside what happened, reused until a share's prices change.
    pub(crate) weeks: Mutex<crate::ahead::RowCache>,
    /// The coming dates shown on Window Dock, put together once a minute.
    pub(crate) dates: Mutex<Option<crate::dockviews::Dates>>,
    /// The 5D charts of the prices on Window Dock, and when each one's download was last looked at.
    pub(crate) dock_charts: Mutex<crate::dockprices::Charts>,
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
    /// The trend, the long view and the returns are from prices in NZ dollars.
    pub in_home: bool,
}

fn vs_market(s: &Store, symbol: &str) -> &'static str {
    let home = s.setting("vs_market").ok().flatten().is_some_and(|v| v == "home");
    if home { benchmark_for(symbol) } else { "^GSPC" }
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
        // Currencies' daily bars start before midnight in New York, so dates alone don't match them.
        Some(l) if date(l.t) == date(today.t) || (0..SAME_DAY).contains(&(today.t - l.t)) => {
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

/// The newest split the saved history hasn't been put right for yet.
fn new_split(splits: &[i64], done: Option<i64>) -> Option<i64> {
    splits.iter().max().copied().filter(|t| done.is_none_or(|d| *t > d))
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
        no_since: None,
        stopped: stopped::check(meta.market_time, None, now),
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
        let file = crate::paths::database(home);
        match Store::open(&file) {
            Ok(store) => Ok(Self::with_store(store, home.to_path_buf())),
            Err(e) if mm_store::backup::damaged(&e) => {
                let aside = crate::backups::set_aside(&file)?;
                let svc = Self::with_store(Store::open(&file)?, home.to_path_buf());
                svc.note_problem(crate::backups::PROBLEM, format!("The saved data was damaged ({e}). A new file was started, and the old one kept as {}", aside.display()));
                Ok(svc)
            }
            Err(e) => Err(e),
        }
    }

    pub fn with_store(store: Store, home: PathBuf) -> Self {
        Self { store: Mutex::new(store), client: mm_sources::client(), home, waiting: Mutex::new(Vec::new()), refreshed: Mutex::new(HashMap::new()), session: Mutex::new(None), upkeep: Default::default(), problems: Mutex::new(Default::default()), after: Mutex::new(None), corr: Mutex::new(None), markets: tokio::sync::Mutex::new(()), holdings_lock: tokio::sync::Mutex::new(()), downloading: Mutex::new(HashMap::new()), opened: Mutex::new(Vec::new()), weeks: Default::default(), dates: Mutex::new(None), dock_charts: Default::default() }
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

    /// Everything the app keeps live prices for: what it follows, and the last few shares opened.
    pub fn all_symbols(&self) -> Result<Vec<String>> {
        let mut out = self.followed_symbols()?;
        for s in self.opened.lock().unwrap_or_else(|e| e.into_inner()).iter() {
            if !out.contains(s) {
                out.push(s.clone());
            }
        }
        Ok(out)
    }

    /// Watchlists, pins, price alerts, world markets and the macro board.
    pub fn followed_symbols(&self) -> Result<Vec<String>> {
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

    /// The ones Yahoo still has: the rest have no new details, dates or accounts to look for.
    pub(crate) fn still_listed(&self, symbols: Vec<String>) -> Vec<String> {
        let gone: HashSet<String> = self.store().quotes().unwrap_or_default().into_iter().filter(|q| q.stopped.is_some_and(Stopped::not_listed)).map(|q| q.symbol).collect();
        symbols.into_iter().filter(|s| !gone.contains(s)).collect()
    }

    /// Notes that a share's chart was opened and says what its history needs. Followed shares
    /// are topped up in the background anyway, so they only need what was never downloaded.
    pub fn open_symbol(&self, symbol: &str) -> Need {
        let followed = self.followed_symbols().unwrap_or_default().iter().any(|s| s == symbol);
        if !followed {
            let mut o = self.opened.lock().unwrap_or_else(|e| e.into_inner());
            o.retain(|s| s != symbol);
            o.insert(0, symbol.to_string());
            o.truncate(OPENED);
        }
        self.history_need(symbol)
    }

    /// What a symbol's history needs before it can be used.
    pub fn history_need(&self, symbol: &str) -> Need {
        let followed = self.followed_symbols().unwrap_or_default().iter().any(|s| s == symbol);
        let s = self.store();
        let got = |iv: &str| s.fetched(symbol, iv).ok().flatten();
        let now = Utc::now().timestamp();
        match (got("1d"), got("1mo"), got("60m"), got("5m")) {
            // Not found last time: it may have been a bad moment, so try again after an hour.
            (Some((at, false)), ..) => if now - at > 3600 { Need::Download } else { Need::Nothing },
            // After two months away the 5-minute bars saved are all too old to draw.
            (Some(_), Some(_), Some(_), Some((at, _))) if now - at < M5_KEPT => if followed || now - at < 1800 { Need::Nothing } else { Need::TopUp },
            _ => Need::Download,
        }
    }

    /// Symbols due a fresh quote: every `open_secs` while their market trades, every
    /// `closed_secs` while it is shut. One that Yahoo no longer has is only tried now and then.
    pub fn due(&self, symbols: &[String], now: DateTime<Utc>, open_secs: i64, closed_secs: i64) -> Vec<String> {
        let r = self.refreshed.lock().unwrap_or_else(|e| e.into_inner());
        symbols
            .iter()
            .filter(|s| {
                let every = if is_open(&exchange_of(s), now) { open_secs } else { closed_secs };
                let every = if simplicity::fund_of(s).is_some() { every.max(FUND_EVERY) } else { every };
                r.get(*s).is_none_or(|(t, listed)| now.timestamp() - t >= if *listed { every } else { NOT_LISTED_EVERY.max(every) })
            })
            .cloned()
            .collect()
    }

    /// Makes every symbol due again ("refresh now").
    pub fn forget_refresh_times(&self) {
        self.refreshed.lock().unwrap_or_else(|e| e.into_inner()).clear();
    }

    pub async fn search(&self, query: &str) -> Result<Vec<yahoo::Found>> {
        let mut found = simplicity::search(query);
        match yahoo::search(&self.client, query).await {
            Ok(more) => found.extend(more),
            Err(e) if found.is_empty() => return Err(e.into()),
            Err(_) => {}
        }
        Ok(found)
    }

    /// Prices from whoever has them: Simplicity for its own funds, Yahoo for all else.
    async fn fetch_chart(&self, symbol: &str, interval: Interval, span: Span<'_>) -> Result<yahoo::Chart, SourceError> {
        match simplicity::fund_of(symbol) {
            Some(fund) => simplicity::fetch_chart(&self.client, fund, interval).await,
            None => yahoo::fetch_chart(&self.client, symbol, interval, span).await,
        }
    }

    /// Fetches fresh quotes (and today's 5-minute bars) for these symbols. A failure keeps the
    /// last good price and records the error on the quote.
    pub async fn refresh(&self, symbols: &[String]) -> Vec<Quote> {
        let now = Utc::now().timestamp();
        let results: Vec<(String, Result<yahoo::Chart, SourceError>)> = stream::iter(symbols.iter().cloned())
            .map(|s| async move {
                let r = self.fetch_chart(&s, Interval::M5, Span::Range("1d")).await;
                (s, r)
            })
            .buffer_unordered(PARALLEL)
            .collect()
            .await;
        let mut out = Vec::new();
        let mut st = self.store();
        for (sym, r) in results {
            let q = match r {
                Ok(c) => {
                    let _ = st.put_bars(&sym, "5m", &c.bars);
                    let mut q = quote_from(&c.meta, now);
                    q.symbol = sym.clone();
                    q
                }
                Err(e) => {
                    let mut q = st.quote(&sym).ok().flatten().unwrap_or(Quote { symbol: sym.clone(), ..Default::default() });
                    if e.is_final() {
                        q.no_since = q.no_since.or(Some(now));
                    }
                    q.stopped = stopped::check(q.market_time, q.no_since, now);
                    q.error = Some(e.to_string());
                    q.updated_at = now;
                    q
                }
            };
            self.refreshed.lock().unwrap_or_else(|e| e.into_inner()).insert(sym.clone(), (now, !q.stopped.is_some_and(Stopped::not_listed)));
            let _ = st.put_quote(&q);
            out.push(q);
        }
        out
    }

    /// Downloads whatever history is missing for one symbol. Returns true when anything new came.
    pub async fn ensure_history(&self, symbol: &str) -> Result<bool> {
        self.ensure_intervals(symbol, Which::All).await
    }

    /// Only the daily history (for shares the "what happened next" page measures), topped up
    /// daily.
    pub async fn ensure_daily(&self, symbol: &str) -> Result<bool> {
        self.ensure_daily_after(symbol, DAILY_EVERY).await
    }

    /// Only the daily history, topped up when that was last done more than `secs` ago.
    pub async fn ensure_daily_after(&self, symbol: &str, secs: i64) -> Result<bool> {
        self.ensure_intervals(symbol, Which::Daily(secs)).await
    }

    /// Only the 5-minute prices, topped up as for a watchlist share.
    pub async fn ensure_minutes(&self, symbol: &str) -> Result<bool> {
        self.ensure_intervals(symbol, Which::Minutes).await
    }

    async fn ensure_intervals(&self, symbol: &str, which: Which) -> Result<bool> {
        let lock = self.downloading.lock().unwrap_or_else(|e| e.into_inner()).entry(symbol.to_string()).or_default().clone();
        let got = {
            let _one = lock.lock().await;
            self.fetch_intervals(symbol, which).await
        };
        let mut all = self.downloading.lock().unwrap_or_else(|e| e.into_inner());
        // This one and the map's: nobody else is waiting.
        if Arc::strong_count(&lock) <= 2 {
            all.remove(symbol);
        }
        got
    }

    async fn fetch_intervals(&self, symbol: &str, which: Which) -> Result<bool> {
        let now = Utc::now().timestamp();
        // Yahoo no longer has it: what is saved is all there will be. Tried again daily.
        let gone = self.store().quote(symbol)?.is_some_and(|q| q.stopped == Some(Stopped::Gone));
        let main = if which == Which::Minutes { "5m" } else { "1d" };
        if gone && self.store().fetched(symbol, main)?.is_some_and(|(at, _)| now - at < 86400) {
            return Ok(false);
        }
        // (interval, first download, refresh after seconds, overlap when topping up, how far
        // back Yahoo keeps it)
        let plan: [(Interval, &str, i64, i64, i64); 4] = [
            (Interval::D1, "max", if let Which::Daily(secs) = which { secs } else { 6 * 3600 }, 10 * 86400, i64::MAX),
            (Interval::Mo1, "max", 86400, 62 * 86400, i64::MAX),
            (Interval::H1, "730d", 3600, 2 * 86400, 729 * 86400),
            (Interval::M5, "60d", 1800, 86400, M5_KEPT),
        ];
        let mut changed = false;
        let wanted = |iv: Interval| match which {
            Which::All => true,
            Which::Daily(_) => iv == Interval::D1,
            Which::Minutes => iv == Interval::M5,
        };
        for (iv, full, stale, overlap, kept) in plan.into_iter().filter(|p| wanted(p.0)) {
            let code = iv.code();
            let split_key = format!("split:{symbol}:{code}");
            let (fetched, last, split_done) = {
                let s = self.store();
                // Checking the price saves today's 5-minute bars, so the last bar can be newer than
                // the last top-up, with days between them missing if the app was closed.
                let fetched = s.fetched(symbol, code)?;
                let last = s.last_bar_time(symbol, code)?.map(|l| fetched.map_or(l, |(at, _)| l.min(at)));
                (fetched, last, s.fetched_at(&split_key)?)
            };
            let span = match (fetched, last) {
                (Some((at, true)), Some(_)) if now - at < stale => continue,
                // Yahoo has none of this interval for the symbol: ask again tomorrow.
                (Some((at, false)), _) if iv != Interval::D1 && now - at < 86400 => continue,
                // Asking from before what Yahoo keeps is an error, so start again from its start.
                (Some((_, true)), Some(l)) if now - (l - overlap) < kept => Span::Since(l - overlap),
                _ => Span::Range(full),
            };
            let mut whole = matches!(span, Span::Range(_));
            let mut answer = self.fetch_chart(symbol, iv, span).await;
            // Split since the history was saved: all of it is in the old prices, so get it again.
            let split = answer.as_ref().ok().and_then(|c| new_split(&c.splits, split_done));
            let renew = split.is_some() && !whole;
            if renew {
                whole = true;
                answer = self.fetch_chart(symbol, iv, Span::Range(full)).await;
            }
            let complete = whole || fetched.is_some_and(|f| f.1);
            match answer {
                Ok(c) => {
                    let mut s = self.store();
                    if renew {
                        s.replace_bars(symbol, code, &c.bars)?;
                    } else {
                        s.put_bars(symbol, code, &c.bars)?;
                    }
                    for (t, close) in &c.late_closes {
                        s.set_close(symbol, code, *t, *close)?;
                    }
                    if let Some(t) = split.or(c.splits.iter().max().copied()) {
                        s.mark_fetch(&split_key, t)?;
                    }
                    s.mark_fetched(symbol, code, now, complete)?;
                    changed |= !c.bars.is_empty();
                }
                Err(e) if iv == Interval::D1 && last.is_none() => {
                    // US shares: Stooq's daily history when Yahoo refuses.
                    let bars = self.stooq_daily(symbol).await;
                    let mut s = self.store();
                    if bars.is_empty() {
                        if e.is_final() {
                            s.mark_fetched(symbol, code, now, false)?;
                        }
                        return Err(e.into());
                    }
                    s.put_bars(symbol, code, &bars)?;
                    s.mark_fetched(symbol, code, now, true)?;
                    changed = true;
                }
                Err(e) if e.is_final() => self.store().mark_fetched(symbol, code, now, false)?,
                Err(e) => return Err(e.into()),
            }
        }
        Ok(changed)
    }

    async fn stooq_daily(&self, symbol: &str) -> Vec<Bar> {
        if symbol.contains(['.', '^', '=']) {
            return vec![];
        }
        stooq::fetch_daily(&self.client, symbol).await.unwrap_or_default()
    }

    /// Folds 5-minute bars older than 60 days into hourly ones, a symbol at a time so the
    /// screens never wait long for the store.
    pub fn tidy(&self) -> Result<usize> {
        const CLEANED: &str = "tidy:live-bars";
        let now = Utc::now().timestamp();
        let symbols = self.store().bar_symbols()?;
        // Once: the live bars that older versions saved.
        let clean = self.store().fetched_at(CLEANED)?.is_none();
        let mut n = 0;
        for s in symbols {
            if clean {
                self.store().drop_live_bars(&s)?;
            }
            n += self.store().fold_intraday(&s, now - 60 * 86400)?;
        }
        if clean {
            self.store().mark_fetch(CLEANED, now)?;
        }
        Ok(n)
    }

    pub(crate) fn daily_now(&self, s: &Store, symbol: &str) -> Result<Vec<Bar>> {
        let mut daily = s.bars(symbol, "1d", None)?;
        // Short daily history (some indices): fill from the hourly bars.
        if daily.len() < 60 {
            daily = fill_daily(symbol, daily, &s.bars(symbol, "60m", None)?);
        }
        let since = Utc::now().timestamp() - 4 * 86400;
        Ok(with_today(symbol, daily, &s.bars(symbol, "5m", Some(since))?))
    }

    pub fn chart(&self, symbol: &str, range: Range, now: DateTime<Utc>) -> Result<ChartData> {
        self.chart_in(symbol, range, now, false)
    }

    /// A chart in the share's own currency, or in NZ dollars where that can be done.
    pub fn chart_in(&self, symbol: &str, range: Range, now: DateTime<Utc>, home: bool) -> Result<ChartData> {
        let s = self.store();
        let since = range.is_intraday().then(|| now.timestamp() - 120 * 86400);
        // The rates, whether the chart is in NZ dollars, and if it was to be but can't, why.
        let (rates, home, as_is) = match if home { Some(self.in_home(&s, symbol, since)?) } else { None } {
            Some(InHome::Rates(r)) => (Some(r), true, None),
            Some(InHome::Already) => (None, true, Some("It trades in NZ dollars".to_string())),
            Some(InHome::Not(why)) => (None, false, Some(why)),
            None => (None, false, None),
        };
        let (stored, extra) = match range {
            Range::M1 => (s.bars(symbol, "60m", Some(now.timestamp() - 120 * 86400))?, s.bars(symbol, "5m", Some(now.timestamp() - 31 * 86400))?),
            Range::D1 | Range::D5 => (s.bars(symbol, "5m", Some(now.timestamp() - 14 * 86400))?, vec![]),
            Range::Max if rates.is_some() => (self.daily_now(&s, symbol)?, vec![]),
            Range::Max => {
                let m = s.bars(symbol, "1mo", None)?;
                // Too few monthly bars (see fill_daily): weekly bars from the daily ones.
                if m.len() < 24 { (charts::weekly(&self.daily_now(&s, symbol)?), vec![]) } else { (m, vec![]) }
            }
            _ => (self.daily_now(&s, symbol)?, vec![]),
        };
        let mut c = match &rates {
            Some(r) => athome::build(symbol, range, &stored, &extra, now, r),
            None => charts::build(symbol, range, &stored, &extra, now),
        };
        // The market line (button VS MKT): daily and longer charts only.
        let mk = vs_market(&s, symbol);
        if !range.is_intraday() && mk != symbol {
            let m = match range {
                _ if home => self.market_at_home(&s, mk)?.unwrap_or_default(),
                Range::Max => s.bars(mk, "1mo", None)?,
                _ => self.daily_now(&s, mk)?,
            };
            if !m.is_empty() {
                c.market = charts::align_closes(&c.bars, &m);
                c.market_symbol = Some(mk.to_string());
                let name = defaults::label_for(mk).unwrap_or(mk);
                c.market_name = Some(if home && mk != "^NZ50" { format!("{name} in NZ$") } else { name.to_string() });
            }
        }
        c.as_is = as_is;
        Ok(c)
    }

    /// The market a share's chart is compared with: the S&P 500, or its home one if that was
    /// chosen in Settings.
    pub fn chart_market(&self, symbol: &str) -> &'static str {
        vs_market(&self.store(), symbol)
    }

    /// The trend read and long view, from prices in the share's own currency or (where that can
    /// be done) in NZ dollars, as its chart is.
    pub fn analysis(&self, symbol: &str, home: bool) -> Result<Analysis> {
        let now = Utc::now();
        // What the exchange rate did since the last close, as the 1D chart has it.
        let moment = if home { self.chart_in(symbol, Range::D1, now, true)?.abroad.and_then(|a| a.rate_pct) } else { None };
        let s = self.store();
        let own = self.daily_now(&s, symbol)?;
        let rates = match if home { self.in_home(&s, symbol, None)? } else { InHome::Already } {
            InHome::Rates(r) => Some(r),
            _ => None,
        };
        let bench_sym = benchmark_for(symbol);
        let bench = match () {
            _ if bench_sym == symbol => vec![],
            _ if rates.is_some() => self.market_at_home(&s, bench_sym)?.unwrap_or_default(),
            _ => self.daily_now(&s, bench_sym)?,
        };
        let daily = rates.as_ref().map(|r| r.days(&own));
        let rate_day = moment.map(|m| 1.0 + m / 100.0).or_else(|| daily.as_ref().and_then(|d| {
            let (h, o) = (d.get(d.len().checked_sub(2)?..)?, own.get(own.len().checked_sub(2)?..)?);
            Some((h[1].c / h[0].c) / (o[1].c / o[0].c)).filter(|x| x.is_finite())
        }));
        let monthly = match &daily {
            Some(d) => mm_core::athome::months(d),
            None => s.bars(symbol, "1mo", None)?,
        };
        let daily = daily.unwrap_or(own);
        let bench_name = defaults::label_for(bench_sym).unwrap_or(bench_sym);
        let trend = trend::read(&daily, (!bench.is_empty()).then_some((bench_name, bench.as_slice())));
        let long = longview::stats(&monthly);
        let ex = exchange_of(symbol);
        let ret = |from: i64| -> Option<f64> {
            let i = daily.partition_point(|b| b.t < from);
            let base = if i > 0 { daily.get(i - 1)? } else { return None };
            Some((daily.last()?.c / base.c - 1.0) * 100.0)
        };
        let t = now.timestamp();
        let jan1 = chrono::NaiveDate::from_ymd_opt(chrono::Datelike::year(&now), 1, 1).unwrap().and_hms_opt(0, 0, 0).unwrap().and_utc().timestamp();
        let quote = s.quote(symbol)?;
        let quote_time = quote.as_ref().and_then(|q| q.market_time);
        let returns = vec![
            ("1D".to_string(), quote.as_ref().and_then(|q| q.change_pct()).map(|c| rate_day.map_or(c, |r| ((1.0 + c / 100.0) * r - 1.0) * 100.0))),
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
            // The index's price as well: a small share can go hours without a trade.
            open: {
                let index = s.quote(bench_sym)?.filter(|_| exchange_of(bench_sym) == ex).and_then(|q| q.market_time);
                trading(symbol, quote_time.max(index), now)
            },
            benchmark: bench_name.to_string(),
            trend,
            long,
            avg_volume: s.average_volume(symbol, 50)?,
            first_bar: daily.first().map(|b| b.t),
            returns,
            in_home: rates.is_some(),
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
        // Currencies: the daily bar starts at midnight UTC, New York's date changes at 05:00 UTC.
        let midnight = 1764806400;
        let m5: Vec<Bar> = (0..10).map(|i| Bar::new(midnight + 5 * 3600 + i * 300, 2.0, 2.0, 2.0, 2.0, 0.0)).collect();
        let d = with_today("NZDUSD=X", vec![Bar::new(midnight, 1.0, 1.0, 1.0, 1.0, 0.0)], &m5);
        assert_eq!((d.len(), d[0].t, d[0].c), (1, midnight, 2.0));
    }

    #[test]
    fn a_split_is_dealt_with_once() {
        assert_eq!(new_split(&[], None), None);
        assert_eq!(new_split(&[100, 300], None), Some(300));
        assert_eq!(new_split(&[100, 300], Some(300)), None);
        assert_eq!(new_split(&[100, 400], Some(300)), Some(400));
    }

    #[test]
    fn due_respects_market_hours() {
        let svc = Service::with_store(Store::open_in_memory().unwrap(), PathBuf::from("/tmp"));
        // Saturday: shares are closed, crypto trades.
        let sat = DateTime::parse_from_rfc3339("2026-12-19T15:00:00Z").unwrap().with_timezone(&Utc);
        svc.refreshed.lock().unwrap().insert("NVDA".into(), (sat.timestamp() - 60, true));
        svc.refreshed.lock().unwrap().insert("BTC-USD".into(), (sat.timestamp() - 60, true));
        let due = svc.due(&["NVDA".into(), "BTC-USD".into(), "AMD".into()], sat, 30, 900);
        assert_eq!(due, ["BTC-USD", "AMD"]);
        // Not on Yahoo: a few times a day will do.
        svc.refreshed.lock().unwrap().insert("ZZZQ".into(), (sat.timestamp() - 3600, false));
        svc.refreshed.lock().unwrap().insert("ZZZR".into(), (sat.timestamp() - 7 * 3600, false));
        assert_eq!(svc.due(&["ZZZQ".into(), "ZZZR".into()], sat, 30, 900), ["ZZZR"]);
        // The prices of a fund come once a day, whether the market is open or not.
        let monday = DateTime::parse_from_rfc3339("2026-12-21T00:00:00Z").unwrap().with_timezone(&Utc);
        for now in [sat, monday] {
            svc.refreshed.lock().unwrap().insert("NZ-SHARE.SIMP".into(), (now.timestamp() - 2 * 3600, true));
            svc.refreshed.lock().unwrap().insert("HIGHGROWTH.SIMP".into(), (now.timestamp() - 4 * 3600, true));
            assert_eq!(svc.due(&["NZ-SHARE.SIMP".into(), "HIGHGROWTH.SIMP".into()], now, 30, 900), ["HIGHGROWTH.SIMP"]);
        }
    }

    /// Against the real Yahoo: `cargo test -p mm-service live_stopped -- --ignored --nocapture`.
    #[tokio::test]
    #[ignore]
    async fn live_stopped() {
        let svc = Service::with_store(Store::open_in_memory().unwrap(), std::env::temp_dir());
        // Taken over in 2022; as it would be had it been followed at the time.
        svc.store().put_quote(&Quote { symbol: "TWTR".into(), name: Some("Twitter".into()), price: Some(53.7), prev_close: Some(53.0), market_time: Some(1_666_900_000), no_since: Some(1_667_000_000), ..Default::default() }).unwrap();
        for q in svc.refresh(&["TWTR".into(), "ZZZQQ".into(), "FPH.NZ".into(), "^NZ50".into()]).await {
            println!("{} {:?} {:?} {:?} {:?}", q.symbol, q.price, q.stopped, q.change_pct(), q.error);
        }
        let all: Vec<String> = ["TWTR", "ZZZQQ", "FPH.NZ"].map(String::from).into();
        assert_eq!(svc.still_listed(all.clone()), ["FPH.NZ"]);
        println!("{:?}", svc.stopped_shares(&all.into_iter().collect()));
    }

    #[test]
    fn opening_a_share_says_what_it_needs() {
        let svc = Service::with_store(Store::open_in_memory().unwrap(), PathBuf::from("/tmp"));
        let now = Utc::now().timestamp();
        let mark = |s: &str, iv: &str, ago: i64, ok: bool| svc.store().mark_fetched(s, iv, now - ago, ok).unwrap();
        assert_eq!(svc.open_symbol("ZZZA"), Need::Download);
        // Only daily prices, as Congress shares used to have: the 1M chart had nothing to draw.
        mark("ZZZA", "1d", 60, true);
        assert_eq!(svc.open_symbol("ZZZA"), Need::Download);
        for iv in ["1mo", "60m", "5m"] {
            mark("ZZZA", iv, 60, true);
        }
        assert_eq!(svc.open_symbol("ZZZA"), Need::Nothing);
        for iv in ["1d", "1mo", "60m", "5m"] {
            mark("ZZZB", iv, 3 * 86_400, true);
            mark("ZZZC", iv, 90 * 86_400, true);
        }
        assert_eq!(svc.open_symbol("ZZZB"), Need::TopUp);
        assert_eq!(svc.open_symbol("ZZZC"), Need::Download);
        // Not on Yahoo: not asked again for an hour.
        mark("ZZZD", "1d", 60, false);
        mark("ZZZE", "1d", 7200, false);
        assert_eq!((svc.open_symbol("ZZZD"), svc.open_symbol("ZZZE")), (Need::Nothing, Need::Download));
        // The last four opened get live prices; followed ones aren't counted.
        svc.open_symbol("^GSPC");
        let all = svc.all_symbols().unwrap();
        assert!(all.ends_with(&["ZZZE".into(), "ZZZD".into(), "ZZZC".into(), "ZZZB".into()]));
        assert!(!all.contains(&"ZZZA".to_string()));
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

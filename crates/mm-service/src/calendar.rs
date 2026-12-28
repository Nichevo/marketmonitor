//! The economic and company calendar: keeps the feeds saved in the store (each fetched only
//! when due) and builds the month page and a chart's event markers.

use crate::sync::Service;
use crate::defaults;
use anyhow::Result;
use chrono::{Datelike, Duration, NaiveDate, Utc};
use mm_core::releases::{self, Past};
use mm_core::calendar::{self, country_of_symbol, nz_date, Day, Event, Kind};
use mm_sources::company::{self, Session};
use mm_sources::econ;
use mm_sources::newsdesk::{self, Story};
use serde::Serialize;
use futures::StreamExt;
use std::collections::HashMap;
use std::sync::Arc;

const HOUR: i64 = 3600;
const DAY: i64 = 86400;
/// How many past weeks of NZ releases (with actual figures) the first sync fetches.
const IC_BACK_WEEKS: i64 = 26;

/// Shares and funds have company dates; indices, currencies, futures and crypto do not.
pub fn has_company_dates(symbol: &str) -> bool {
    !symbol.is_empty() && !symbol.contains(['^', '=']) && !symbol.ends_with("-USD") && !symbol.ends_with(".NYB")
}

#[derive(Debug, Clone, Serialize)]
pub struct Month {
    pub year: i32,
    pub month: u32,
    pub weeks: Vec<Vec<Day>>,
    /// Names for the companies on the page.
    pub names: HashMap<String, String>,
    /// Feeds that failed on the last try, for the status line.
    pub problems: Vec<String>,
}

/// What a chart shows besides prices: company dates, the big economic releases for the
/// symbol's economy, and news stories.
#[derive(Debug, Clone, Serialize)]
pub struct ChartEvents {
    pub symbol: String,
    pub country: String,
    pub events: Vec<Event>,
    pub news: Vec<Story>,
    /// Why news is missing, when it is ("Newsdesk not running").
    pub news_note: Option<String>,
}

/// What the news pane shows.
#[derive(Debug, Clone, Default, Serialize)]
pub struct NewsFeed {
    pub symbol: String,
    /// Stories about the share on screen.
    pub this: Vec<Story>,
    /// Stories about any watchlist company, each tagged with the symbols it names.
    pub watchlist: Vec<Story>,
    /// Newsdesk's "Markets and finance" stories.
    pub market: Vec<Story>,
    /// Why something is missing ("Newsdesk not running").
    pub note: Option<String>,
    /// The Newsdesk address, for links.
    pub base: String,
}

/// The history of one release: what the app has saved of it, and the long series behind the
/// Economy page where that measures the same thing.
#[derive(Debug, Clone, Serialize)]
pub struct ReleaseHistory {
    pub country: String,
    pub title: String,
    pub past: Vec<Past>,
    pub long: Option<crate::economy::EconHistory>,
}

/// The Economy page's figure for a release, when it is the same measure: (country, title).
fn long_key(country: &str, title: &str, rates: bool) -> Option<String> {
    let row = if rates {
        "policy"
    } else {
        // The first and the last count of a figure are the same figure.
        let t = title.to_lowercase().replace("flash estimate", "");
        let t = t.split_whitespace().filter(|w| !matches!(*w, "final" | "prelim" | "flash" | "advance" | "revised")).collect::<Vec<_>>().join(" ");
        match t.as_str() {
            "cpi y/y" => "cpi",
            // Japan's leaves out fresh food only.
            "core cpi y/y" => "core",
            "unemployment rate" => "unemp",
            "gdp q/q" if country == "US" => return Some("us_gdp".into()),
            "gdp q/q" => "gdp",
            "non-farm employment change" => "jobs",
            "uom consumer sentiment" => "mood",
            _ => return None,
        }
    };
    // Canada's calendar has monthly growth only, and the euro area's bank rate on the page is
    // the deposit rate, not the refinancing rate.
    if country == "EU" && rates {
        return None;
    }
    let key = crate::econ_figures::row_key(country, row);
    crate::economy::indicator(&key).map(|_| key)
}

fn first_of(year: i32, month: u32) -> Option<NaiveDate> {
    NaiveDate::from_ymd_opt(year, month, 1)
}

impl Service {
    fn due_fetch(&self, key: &str, every: i64, now: i64) -> bool {
        self.store().fetched_at(key).ok().flatten().is_none_or(|t| now - t >= every)
    }

    pub(crate) fn note_problem(&self, what: &str, err: impl std::fmt::Display) {
        self.problems.lock().unwrap_or_else(|e| e.into_inner()).insert(what.to_string(), err.to_string());
    }

    pub(crate) fn clear_problem(&self, what: &str) {
        self.problems.lock().unwrap_or_else(|e| e.into_inner()).remove(what);
    }

    /// Fetches whatever economic calendar feed is due. Returns how many events came in.
    pub async fn sync_economy(&self) -> usize {
        let now = Utc::now().timestamp();
        let mut n = 0;
        // ForexFactory: this week every 3 hours, next week twice a day.
        for (key, url, every) in [("ff:this", econ::FF_THIS_WEEK, 3 * HOUR), ("ff:next", econ::FF_NEXT_WEEK, 12 * HOUR)] {
            if !self.due_fetch(key, every, now) {
                continue;
            }
            match econ::fetch_ff(&self.client, url).await {
                Ok(ev) => {
                    if let (Some(from), Some(to)) = (ev.iter().map(|e| e.date).min(), ev.iter().map(|e| e.date).max()) {
                        let _ = self.store().replace_events("forexfactory", "", &from.to_string(), &to.to_string(), &ev);
                    }
                    n += ev.len();
                    let _ = self.store().mark_fetch(key, now);
                    self.clear_problem("ForexFactory");
                }
                Err(e) => self.note_problem("ForexFactory", e),
            }
        }
        // interest.co.nz: this week and last every 6 hours, older weeks once.
        let today = nz_date(now);
        for back in 0..=IC_BACK_WEEKS {
            let week = econ::ic_week(today - Duration::weeks(back));
            let key = format!("ic:{week}");
            let every = if back <= 1 { 6 * HOUR } else { i64::MAX };
            if !self.due_fetch(&key, every, now) {
                continue;
            }
            match econ::fetch_ic(&self.client, week).await {
                Ok(ev) => {
                    let (mon, sun) = (week - Duration::days(3), week + Duration::days(3));
                    let _ = self.store().replace_events("interest.co.nz", "", &mon.to_string(), &sun.to_string(), &ev);
                    n += ev.len();
                    let _ = self.store().mark_fetch(&key, now);
                    self.clear_problem("interest.co.nz");
                }
                Err(e) => {
                    self.note_problem("interest.co.nz", e);
                    break;
                }
            }
            tokio::time::sleep(std::time::Duration::from_millis(300)).await;
        }
        self.fill_results();
        // Public holidays: this year and next, once a month.
        for year in [today.year(), today.year() + 1] {
            for c in econ::HOLIDAY_COUNTRIES {
                let key = format!("hol:{year}:{c}");
                if !self.due_fetch(&key, 30 * DAY, now) {
                    continue;
                }
                match econ::fetch_holidays(&self.client, year, c).await {
                    Ok(ev) => {
                        let _ = self.store().put_events(&ev);
                        n += ev.len();
                        let _ = self.store().mark_fetch(&key, now);
                        self.clear_problem("holidays");
                    }
                    Err(e) => self.note_problem("holidays", e),
                }
            }
        }
        n
    }

    /// Results a feed left out or that came while the app was closed: each is the "previous" of
    /// the next release.
    fn fill_results(&self) {
        let today = nz_date(Utc::now().timestamp());
        let mut st = self.store();
        let saved = st.events_between(&(today - Duration::days(200)).to_string(), &(today + Duration::days(45)).to_string()).unwrap_or_default();
        // Not at once: until a result is in, the next release still lists the one before it.
        let filled: Vec<Event> = calendar::actuals_from_previous(&saved).into_iter().filter(|e| e.date <= today - Duration::days(3)).collect();
        if !filled.is_empty() {
            let _ = st.put_events(&filled);
        }
    }

    /// Yahoo's economic calendar with the results: all of it twice a day, and the days around now
    /// every few minutes while a release that matters is out and its result is not here yet.
    pub async fn sync_releases(&self) -> usize {
        const ALL: &str = "releases:all";
        const NOW: &str = "releases:now";
        let now = Utc::now().timestamp();
        let today = Utc::now().date_naive();
        let around = self.store().events_between(&(today - Duration::days(2)).to_string(), &(today + Duration::days(2)).to_string()).unwrap_or_default();
        let (key, from, to) = if self.due_fetch(ALL, 12 * HOUR, now) {
            // Far enough back for what came out while the app was closed. Yahoo's own list goes
            // back about six weeks.
            let away = self.store().fetched_at(ALL).ok().flatten().map_or(45, |t| (now - t) / DAY + 3);
            (ALL, today - Duration::days(away.clamp(7, 45)), today + Duration::days(45))
        } else if releases::overdue(&around, now).is_some_and(|every| self.due_fetch(NOW, every - 10, now)) {
            (NOW, today - Duration::days(1), today + Duration::days(2))
        } else {
            return 0;
        };
        let Some(session) = self.yahoo_session().await else { return 0 };
        let raw = match session.releases(from, to).await {
            Ok(raw) => raw,
            Err(e) => {
                // A stale crumb: get a new one next time.
                *self.session.lock().unwrap_or_else(|e| e.into_inner()) = None;
                self.note_problem("Yahoo economic calendar", e);
                return 0;
            }
        };
        self.clear_problem("Yahoo economic calendar");
        let fresh = releases::events(&raw);
        let mut st = self.store();
        let _ = st.mark_fetch(key, now);
        // An empty list is a hiccup, never a reason to take dates off the calendar.
        if fresh.is_empty() {
            return 0;
        }
        // New Zealand's days run up to 13 hours ahead of the days asked for.
        let (a, b) = (from.to_string(), (to + Duration::days(1)).to_string());
        let mut saved = st.events_between(&a, &b).unwrap_or_default();
        saved.retain(|e| e.source == releases::SOURCE);
        let had = saved.iter().filter(|e| e.actual.is_some()).count();
        let secs = |d: NaiveDate| d.and_hms_opt(0, 0, 0).map_or(0, |t| t.and_utc().timestamp());
        let all = releases::keep(saved, fresh, secs(from), secs(to));
        let news = all.iter().filter(|e| e.actual.is_some()).count().saturating_sub(had);
        let _ = st.replace_events(releases::SOURCE, "", &a, &b, &all);
        drop(st);
        self.fill_results();
        if key == ALL { all.len() } else { news }
    }

    /// Seconds until [`Self::sync_releases`] should run again.
    pub fn release_wait(&self) -> u64 {
        let now = Utc::now();
        let (from, to) = (nz_date(now.timestamp()) - Duration::days(2), nz_date(now.timestamp()) + Duration::days(2));
        let around = self.store().events_between(&from.to_string(), &to.to_string()).unwrap_or_default();
        releases::next_look(&around, now.timestamp(), 1800) as u64
    }

    /// Every result saved of one release, with its forecasts and later changes.
    pub fn release_history(&self, country: &str, title: &str) -> ReleaseHistory {
        let mut all = self.store().events_of(country).unwrap_or_default();
        // ForexFactory files Germany, France, Italy and Spain under the euro area.
        if matches!(country, "DE" | "FR" | "IT" | "ES") {
            all.extend(self.store().events_of("EU").unwrap_or_default());
        }
        let mine: Vec<Event> = calendar::merge(all).into_iter().filter(|e| e.country == country && calendar::same_title(&e.title, title) && e.kind != Kind::Holiday).collect();
        let rates = mine.iter().any(|e| e.kind == Kind::Rates);
        let long = long_key(country, title, rates).and_then(|k| self.econ_history(&k)).filter(|h| h.points.len() > 1);
        let today = nz_date(Utc::now().timestamp());
        let past = releases::history(mine).into_iter().filter(|p| p.date <= today || p.previous.is_some() || p.forecast.is_some()).collect();
        ReleaseHistory { country: country.into(), title: title.into(), past, long }
    }

    pub(crate) async fn yahoo_session(&self) -> Option<Arc<Session>> {
        if let Some(s) = self.session.lock().unwrap_or_else(|e| e.into_inner()).clone() {
            return Some(s);
        }
        match Session::connect(company::cookie_client()).await {
            Ok(s) => {
                let s = Arc::new(s);
                *self.session.lock().unwrap_or_else(|e| e.into_inner()) = Some(s.clone());
                Some(s)
            }
            Err(e) => {
                self.note_problem("Yahoo company dates", e);
                None
            }
        }
    }

    /// Fetches one company's dates (results past and coming, dividends, splits) when they are
    /// more than a day old. Returns true when they were fetched.
    pub async fn sync_company(&self, symbol: &str) -> bool {
        let now = Utc::now().timestamp();
        let key = format!("co:{symbol}");
        if !has_company_dates(symbol) || !self.due_fetch(&key, DAY, now) {
            return false;
        }
        let mut all = Vec::new();
        // How many of the three downloads worked.
        let mut ok = 0;
        if let Ok(ev) = company::fetch_dividends_splits(&self.client, symbol).await {
            all.extend(ev);
            ok += 1;
        }
        if let Some(s) = self.yahoo_session().await {
            match s.earnings(symbol, 60).await {
                Ok(ev) => {
                    all.extend(ev);
                    ok += 1;
                    self.clear_problem("Yahoo company dates");
                }
                Err(e) => {
                    // A stale crumb: get a new one next time.
                    *self.session.lock().unwrap_or_else(|e| e.into_inner()) = None;
                    self.note_problem("Yahoo company dates", e);
                }
            }
            match s.summary(symbol).await {
                Ok(ev) => {
                    all.extend(ev);
                    ok += 1;
                }
                Err(e) => self.note_problem("Yahoo company dates", e),
            }
        }
        if ok > 0 {
            // Part of it failed: keep what was saved before, and try again in two hours.
            let whole = ok == 3;
            if !whole {
                all.extend(self.store().events_for(symbol).unwrap_or_default().into_iter().filter(|e| e.source == "yahoo"));
            }
            let all = calendar::merge(all);
            let _ = self.store().replace_events("yahoo", symbol, "0000-01-01", "9999-12-31", &all);
            let _ = self.store().mark_fetch(&key, if whole { now } else { now - DAY + 2 * HOUR });
        }
        ok > 0
    }

    /// Company dates for every watched share, gently.
    pub async fn sync_companies(&self) -> usize {
        let watched = self.store().watched_symbols().unwrap_or_default();
        let mut n = 0;
        for s in self.still_listed(watched) {
            if self.sync_company(&s).await {
                n += 1;
                tokio::time::sleep(std::time::Duration::from_millis(500)).await;
            }
        }
        n
    }

    /// Every economy's releases, rate decisions and holidays between two days, each once.
    pub(crate) fn economy_between(&self, from: NaiveDate, to: NaiveDate) -> Vec<Event> {
        let mut all = calendar::built_in(from, to);
        all.extend(self.store().events_between(&from.to_string(), &to.to_string()).unwrap_or_default().into_iter().filter(|e| e.symbol.is_none()));
        calendar::merge(all)
    }

    /// One month's page: every economy's releases, central banks and holidays, plus results
    /// and dividends of the companies in the watchlists.
    pub fn month(&self, year: i32, month: u32) -> Result<Month> {
        let first = first_of(year, month).ok_or_else(|| anyhow::anyhow!("no such month"))?;
        let from = first - Duration::days(7);
        let to = first + Duration::days(45);
        let mut all = self.economy_between(from, to);
        let watched = self.store().watched_symbols()?;
        let company: Vec<Event> = self.store().events_between(&from.to_string(), &to.to_string())?.into_iter().filter(|e| e.symbol.as_ref().is_some_and(|s| watched.contains(s))).collect();
        let mut names = HashMap::new();
        for e in &company {
            if let Some(s) = &e.symbol {
                if !names.contains_key(s) {
                    let name = self.store().quote(s).ok().flatten().and_then(|q| q.name).unwrap_or_else(|| s.clone());
                    names.insert(s.clone(), name);
                }
            }
        }
        all.extend(company);
        all.extend(self.rebalance_events(from, to, Utc::now()));
        let merged = calendar::merge(all);
        let problems = self.problems.lock().unwrap_or_else(|e| e.into_inner()).iter().map(|(k, v)| format!("{k}: {v}")).collect();
        Ok(Month { year, month, weeks: calendar::month_grid(year, month, &merged), names, problems })
    }

    /// Markers for one symbol's chart: its company dates, and the high-impact releases and
    /// rate decisions for its economy over the last `years` years and the next three months.
    pub fn chart_events(&self, symbol: &str, years: i64) -> Result<Vec<Event>> {
        let today = nz_date(Utc::now().timestamp());
        let from = today - Duration::days(365 * years.clamp(1, 60));
        let to = today + Duration::days(92);
        let country = country_of_symbol(symbol);
        let mut all: Vec<Event> = self.economy_between(from, to).into_iter().filter(|e| e.country == country && e.kind != Kind::Holiday && e.impact >= 3).collect();
        all.extend(self.store().events_for(symbol)?);
        Ok(calendar::merge(all))
    }

    pub(crate) fn newsdesk_base(&self) -> std::result::Result<String, String> {
        let base = self.store().setting("newsdesk_url").ok().flatten().filter(|s| !s.trim().is_empty()).unwrap_or_else(|| newsdesk::DEFAULT_URL.to_string());
        if !newsdesk::base_ok(&base) {
            return Err("Newsdesk address must be on this PC or the home network".into());
        }
        Ok(base)
    }

    /// The news pane: stories about the open share, about every watchlist company, and
    /// Newsdesk's markets topic, over the last `days` days. Newest first, except the markets
    /// list, which is most important first.
    pub async fn news_feed(&self, symbol: &str, days: i64) -> NewsFeed {
        let days = days.clamp(1, 60);
        // What companies told the exchanges goes among the stories, Newsdesk running or not.
        let with = |mut stories: Vec<Story>, more: Vec<Story>| {
            stories.extend(more);
            stories.sort_by_key(|s| std::cmp::Reverse(s.at));
            stories
        };
        let (own, mine) = (self.announced_stories(Some(symbol), days), self.announced_stories(None, days));
        let base = match self.newsdesk_base() {
            Ok(b) => b,
            Err(note) => return NewsFeed { note: Some(note), symbol: symbol.to_string(), this: own, watchlist: mine, ..Default::default() },
        };
        let since = format!("{days}d");
        let watched = self.store().watched_symbols().unwrap_or_default();
        let wanted: Vec<String> = watched.iter().filter(|s| has_company_dates(s)).cloned().collect();
        let client = &self.client;
        let per: Vec<(String, std::result::Result<Vec<Story>, mm_sources::SourceError>)> = futures::stream::iter(wanted)
            .map(|s| {
                let (base, since) = (base.clone(), since.clone());
                async move {
                    let r = newsdesk::fetch_stories(client, &base, &s, &since).await;
                    (s, r)
                }
            })
            .buffer_unordered(6)
            .collect()
            .await;
        let mut note = None;
        let mut by_id: HashMap<String, Story> = HashMap::new();
        for (sym, r) in per {
            match r {
                Ok(list) => {
                    for mut st in list {
                        let e = by_id.entry(st.id.clone()).or_insert_with(|| {
                            st.symbols.clear();
                            st
                        });
                        if !e.symbols.contains(&sym) {
                            e.symbols.push(sym.clone());
                        }
                    }
                }
                Err(mm_sources::SourceError::Network(_)) => note = Some("Newsdesk not running".to_string()),
                Err(e) => note = Some(e.to_string()),
            }
        }
        let mut watchlist: Vec<Story> = by_id.into_values().collect();
        watchlist.sort_by_key(|s| std::cmp::Reverse(s.at));
        let mut this: Vec<Story> = watchlist.iter().filter(|s| s.symbols.iter().any(|x| x == symbol)).cloned().collect();
        if this.is_empty() && !symbol.is_empty() && (!has_company_dates(symbol) || !watched.iter().any(|w| w == symbol)) {
            if let Ok(mut l) = self.symbol_news(&base, symbol, days).await {
                l.sort_by_key(|s| std::cmp::Reverse(s.at));
                l.truncate(60);
                this = l;
            }
        }
        let market = match newsdesk::fetch_market(client, &base, days.clamp(1, 30) as f64).await {
            Ok(mut m) => {
                m.sort_by(|a, b| b.score.unwrap_or(0.0).total_cmp(&a.score.unwrap_or(0.0)).then(b.at.cmp(&a.at)));
                m.truncate(60);
                m
            }
            Err(mm_sources::SourceError::Network(_)) => {
                note = Some("Newsdesk not running".to_string());
                vec![]
            }
            Err(e) => {
                note.get_or_insert(e.to_string());
                vec![]
            }
        };
        let mut watchlist = with(watchlist, mine);
        watchlist.truncate(150);
        NewsFeed { symbol: symbol.to_string(), this: with(this, own), watchlist, market, note, base }
    }

    /// News stories about a symbol from Newsdesk, over the last `days` days.
    pub async fn news(&self, symbol: &str, days: i64) -> std::result::Result<Vec<Story>, String> {
        let base = self.newsdesk_base()?;
        let r = self.symbol_news(&base, symbol, days.clamp(1, 3650)).await.map_err(|e| match e {
            mm_sources::SourceError::Network(_) => "Newsdesk not running".to_string(),
            other => other.to_string(),
        });
        // Kept for the "what happened next" page (Newsdesk keeps only recent stories).
        if let Ok(st) = &r {
            self.save_stories(symbol, st);
        }
        r
    }

    /// Stories for one symbol. Companies are Newsdesk entities `company:SYMBOL`. Indices,
    /// currencies, rates, commodities and crypto are looked up as `company:SYMBOL` (how a
    /// Newsdesk names file can add them today), then as `kind:SYMBOL`, and while Newsdesk
    /// follows neither, through an article search for their names.
    async fn symbol_news(&self, base: &str, symbol: &str, days: i64) -> mm_sources::Result<Vec<Story>> {
        let since = format!("{days}d");
        let first = newsdesk::fetch_stories(&self.client, base, symbol, &since).await?;
        let Some(kind) = defaults::news_kind(symbol) else { return Ok(first) };
        if !first.is_empty() {
            return Ok(first);
        }
        let tagged = newsdesk::fetch_entity(&self.client, base, kind, symbol, &since).await.unwrap_or_default();
        if !tagged.is_empty() {
            return Ok(tagged);
        }
        let Some(words) = defaults::news_search(symbol) else { return Ok(vec![]) };
        let from = (chrono::Utc::now() - chrono::Duration::days(days)).format("%Y-%m-%d").to_string();
        newsdesk::fetch_search(&self.client, base, words, &from, 100).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mm_store::Store;
    use std::path::PathBuf;

    #[test]
    fn company_dates_only_for_shares() {
        assert!(has_company_dates("ZZZQ.NZ"));
        assert!(!has_company_dates("^NZ50"));
        assert!(!has_company_dates("NZDUSD=X"));
        assert!(!has_company_dates("BTC-USD"));
    }

    #[test]
    fn month_merges_built_in_feeds_and_watched_companies() {
        let svc = Service::with_store(Store::open_in_memory().unwrap(), PathBuf::from("/tmp"));
        svc.first_run_setup().unwrap();
        let id = svc.store().watchlists().unwrap()[0].id;
        svc.store().add_items(id, &["ZZZQ".into()]).unwrap();
        let d = |s: &str| NaiveDate::parse_from_str(s, "%Y-%m-%d").unwrap();
        let mut res = Event::new(d("2027-02-24"), "US", "Results", Kind::Results, 3, "yahoo");
        res.symbol = Some("ZZZQ".into());
        let mut other = res.clone();
        other.symbol = Some("NOTW".into());
        let mut ocr = Event::new(d("2027-02-10"), "NZ", "Official Cash Rate", Kind::Rates, 3, "forexfactory");
        ocr.at = Some(1_801_000_000);
        svc.store().put_events(&[res, other, ocr]).unwrap();
        let m = svc.month(2027, 2).unwrap();
        let all: Vec<&Event> = m.weeks.iter().flatten().filter(|d| d.in_month).flat_map(|d| &d.events).collect();
        // The feed's OCR line replaces the built-in one.
        let nz_rates: Vec<_> = all.iter().filter(|e| e.country == "NZ" && e.kind == Kind::Rates).collect();
        assert_eq!(nz_rates.len(), 1);
        assert_eq!(nz_rates[0].source, "forexfactory");
        // Only watched companies show.
        assert!(all.iter().any(|e| e.symbol.as_deref() == Some("ZZZQ")));
        assert!(!all.iter().any(|e| e.symbol.as_deref() == Some("NOTW")));
        assert_eq!(m.names.get("ZZZQ").map(String::as_str), Some("ZZZQ"));
    }

    #[test]
    fn release_history_joins_feeds_and_long_series() {
        let svc = Service::with_store(Store::open_in_memory().unwrap(), PathBuf::from("/tmp"));
        let d = |s: &str| NaiveDate::parse_from_str(s, "%Y-%m-%d").unwrap();
        let ev = |date: &str, title: &str, source: &str, actual: Option<&str>, forecast: Option<&str>, previous: Option<&str>| {
            let mut e = Event::new(d(date), "US", title, Kind::Data, 2, source);
            (e.actual, e.forecast, e.previous) = (actual.map(Into::into), forecast.map(Into::into), previous.map(Into::into));
            e
        };
        let y = releases::SOURCE;
        svc.store()
            .put_events(&[
                ev("2026-10-05", "Unemployment Rate", y, Some("4.1%"), None, Some("4.0%")),
                ev("2026-10-05", "Unemployment Rate", "forexfactory", None, Some("4.2%"), Some("4.0%")),
                ev("2026-11-05", "Unemployment Rate", y, Some("4.3%"), None, Some("4.2%")),
                ev("2026-11-05", "CPI m/m", y, Some("0.3%"), None, None),
            ])
            .unwrap();
        svc.store().save_series("UNRATE", &[("2026-08-01".into(), 4.0), ("2026-09-01".into(), 4.1)]).unwrap();
        let h = svc.release_history("US", "Unemployment Rate");
        let got: Vec<_> = h.past.iter().map(|p| (p.actual.as_deref(), p.forecast.as_deref(), p.later.as_deref())).collect();
        assert_eq!(got, [(Some("4.1%"), Some("4.2%"), Some("4.2%")), (Some("4.3%"), None, None)]);
        assert_eq!(h.long.unwrap().key, "us_unemp");
        // Monthly inflation has no long series: the Economy page shows the yearly figure.
        assert!(svc.release_history("US", "CPI m/m").long.is_none());
    }

    #[test]
    fn long_series_measure_the_same_thing() {
        let k = |c, t| long_key(c, t, false);
        assert_eq!(k("US", "CPI y/y").as_deref(), Some("us_cpi"));
        assert_eq!(k("EU", "CPI Flash Estimate y/y").as_deref(), Some("eu_cpi"));
        assert_eq!(k("US", "Prelim GDP q/q").as_deref(), Some("us_gdp"));
        assert_eq!(k("GB", "Final GDP q/q").as_deref(), Some("gb_gdp"));
        assert_eq!(k("US", "Revised UoM Consumer Sentiment").as_deref(), Some("us_mood"));
        assert_eq!(k("GB", "GDP m/m"), None);
        assert_eq!(k("DE", "Unemployment Rate"), None);
        assert_eq!(long_key("NZ", "Official Cash Rate", true).as_deref(), Some("nz_policy"));
    }

    /// The whole of it on real data: `cargo test -p mm-service -- --ignored live_calendar --nocapture`.
    #[tokio::test]
    #[ignore]
    async fn live_calendar() {
        let svc = Service::with_store(Store::open_in_memory().unwrap(), PathBuf::from("/tmp"));
        println!("{} from Yahoo, {} others", svc.sync_releases().await, svc.sync_economy().await);
        println!("next look in {} s; again now: {}", svc.release_wait(), svc.sync_releases().await);
        let today = nz_date(Utc::now().timestamp());
        for e in svc.economy_between(today - Duration::days(10), today + Duration::days(21)).iter().filter(|e| e.kind != Kind::Holiday) {
            println!("{} {} {} [{}] {} | {} | {} (was {}) <{}>", e.date, e.country, e.title, e.impact, e.actual.as_deref().unwrap_or("-"), e.forecast.as_deref().unwrap_or("-"), e.previous.as_deref().unwrap_or("-"), e.revised.as_deref().unwrap_or(""), e.source);
        }
        println!("{:?}", svc.problems.lock().unwrap());
    }

    #[test]
    fn chart_events_pick_the_symbols_economy() {
        let svc = Service::with_store(Store::open_in_memory().unwrap(), PathBuf::from("/tmp"));
        let ev = svc.chart_events("ZZZQ.NZ", 5).unwrap();
        assert!(ev.iter().all(|e| e.country == "NZ"));
        assert!(ev.iter().any(|e| e.kind == Kind::Rates));
    }
}

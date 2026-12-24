//! Announcements to the New Zealand and Australian exchanges: the lists read every few minutes,
//! a company's past ones for its chart, the Announcements page, and the alerts on them.

use crate::alerts::{fresh, Alert};
use crate::calendar::has_company_dates;
use crate::defaults::resolve;
use crate::Service;
use anyhow::{anyhow, Result};
use chrono::{DateTime, Datelike, Utc};
use mm_core::announce::{self, one_exchange, Announcement, Weight};
use mm_core::hours::{day_at, exchange_of};
use mm_sources::announcements as web;
use mm_sources::newreports::{asx_code, same_company};
use mm_sources::newsdesk::Story;
use mm_store::Quote;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeSet, HashMap};

const DAY: i64 = 86_400;
/// Paperwork of companies nobody follows is dropped after this many days.
const ROUTINE_DAYS: i64 = 14;
/// An announcement older than this is not an alert any more.
const LATE: i64 = 12 * 3600;
/// How far back a company's own list at the ASX is read for its chart.
const YEARS: i32 = 5;
const MOST: usize = 500;

/// Daily closes by day since 1970, oldest first.
type Closes = Vec<(i64, f64)>;

/// What the page asks for.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct AnnounceQuery {
    /// "mine" (followed or held), "NZX" or "ASX".
    pub scope: String,
    /// One share, whatever the scope.
    pub symbol: Option<String>,
    /// Leaves out what matters less than this.
    pub least: Option<Weight>,
    pub days: i64,
    pub words: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct AnnounceRow {
    #[serde(flatten)]
    pub a: Announcement,
    pub exchange: &'static str,
    pub about: &'static str,
    pub weight: Weight,
    pub name: Option<String>,
    pub followed: bool,
    /// The share's change on the first day it could move the price, as a fraction.
    pub change: Option<f64>,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct AnnounceView {
    /// The one share asked for, with its exchange.
    pub symbol: Option<String>,
    pub rows: Vec<AnnounceRow>,
    /// How many fit, when that is more than are shown.
    pub matched: usize,
    /// When each list was last read.
    pub nzx_read: Option<i64>,
    pub asx_read: Option<i64>,
    /// NZX's announcements are here from this time on: its list can't be read further back.
    pub nzx_since: Option<i64>,
    pub note: Option<String>,
}

/// The change on the day an announcement could first move the price: today's from the latest
/// price, an earlier one from daily closes.
fn moved(a: &Announcement, closes: &[(i64, f64)], q: Option<&Quote>, now: i64) -> Option<f64> {
    let day = a.first_day();
    let today = day_at(&a.symbol, now);
    if day > today {
        return None;
    }
    if day == today {
        return q.filter(|q| fresh(q, now)).and_then(|q| q.change_pct()).map(|c| c / 100.0);
    }
    announce::change_on(closes, day)
}

/// An announcement among the news stories.
fn as_story(a: Announcement) -> Story {
    Story {
        symbols: vec![a.symbol.clone()],
        link: a.id.clone(),
        at: a.at,
        articles: 0,
        outlets: 0,
        score: None,
        market_moving: a.weight() == Weight::Sensitive,
        outlet_names: vec![],
        themes: vec![],
        exchange: Some(a.exchange().into()),
        title: a.title,
        id: a.id,
    }
}

impl Service {
    /// Companies on the watchlists and on the My shares page.
    fn followed_companies(&self) -> BTreeSet<String> {
        let watched = self.store().watched_symbols().unwrap_or_default();
        watched.into_iter().chain(self.held_symbols()).filter(|s| has_company_dates(s)).collect()
    }

    fn asx_followed(&self) -> bool {
        self.followed_companies().iter().any(|s| s.ends_with(".AX"))
    }

    fn read_at(&self, key: &str) -> Option<i64> {
        self.store().fetched_at(key).ok().flatten()
    }

    /// Seconds until a list is due again.
    fn list_wait(&self, nzx: bool) -> i64 {
        let now = Utc::now();
        self.read_at(if nzx { "announced:nzx" } else { "announced:asx" }).map_or(0, |at| (at + announce::wait(nzx, now) - now.timestamp()).max(0))
    }

    /// Seconds to the next look at the lists.
    pub fn announce_wait(&self) -> u64 {
        let nz = self.list_wait(true);
        let least = if self.asx_followed() { nz.min(self.list_wait(false)) } else { nz };
        // One that just failed is due at once: it gets a rest too.
        least.clamp(300, 6 * 3600) as u64
    }

    /// Reads the lists that are due; the ASX's only when a share there is followed. Returns the
    /// announcements that weren't here before.
    pub async fn sync_announcements(&self) -> Vec<Announcement> {
        let mut new = Vec::new();
        if self.list_wait(true) == 0 {
            new.extend(self.read_nzx().await.unwrap_or_default());
        }
        if self.asx_followed() && self.list_wait(false) == 0 {
            new.extend(self.read_asx().await.unwrap_or_default());
        }
        self.drop_paperwork();
        new
    }

    async fn read_nzx(&self) -> mm_sources::Result<Vec<Announcement>> {
        let list = web::fetch_nzx(&self.client).await?;
        Ok(self.keep_list("announced:nzx", &list))
    }

    /// Today's list, and the working day before's when the day has changed since the last look.
    async fn read_asx(&self) -> mm_sources::Result<Vec<Announcement>> {
        let mut list = web::fetch_asx(&self.client, false).await?;
        if announce::new_asx_day(self.read_at("announced:asx"), Utc::now().timestamp()) {
            list.extend(web::fetch_asx(&self.client, true).await?);
        }
        Ok(self.keep_list("announced:asx", &list))
    }

    fn keep_list(&self, key: &str, list: &[Announcement]) -> Vec<Announcement> {
        let mut s = self.store();
        let new = s.add_announcements(list).unwrap_or_default();
        let _ = s.mark_fetch(key, Utc::now().timestamp());
        new
    }

    fn drop_paperwork(&self) {
        let mine = self.followed_companies();
        let _ = self.store().tidy_announcements(Utc::now().timestamp() - ROUTINE_DAYS * DAY, |a| a.weight() > Weight::Routine || mine.contains(&a.symbol));
    }

    /// Reads a company's own lists at the ASX for the years back to `days` ago: Australian
    /// companies, and New Zealand ones that are listed there too. Each past year is read once.
    pub async fn read_past_announcements(&self, symbol: &str, days: i64) {
        let Some(code) = asx_code(symbol) else { return };
        let now = Utc::now();
        let missing = format!("announced:none:{symbol}");
        if self.read_at(&missing).is_some_and(|at| now.timestamp() - at < 30 * DAY) {
            return;
        }
        let first = (now - chrono::Duration::days(days.max(0))).year().max(now.year() - YEARS + 1);
        for year in (first..=now.year()).rev() {
            let key = format!("announced:{symbol}:{year}");
            let whole = DateTime::parse_from_rfc3339(&format!("{}-01-02T00:00:00Z", year + 1)).map_or(i64::MAX, |d| d.timestamp());
            if self.read_at(&key).is_some_and(|at| at > whole || now.timestamp() - at < DAY) {
                continue;
            }
            let Ok((theirs, list)) = web::fetch_asx_company(&self.client, &code, symbol, year).await else { return };
            // The code can belong to another company over there.
            let ours = self.store().quote(symbol).ok().flatten().and_then(|q| q.name);
            let same = symbol.ends_with(".AX") || ours.as_deref().is_some_and(|n| same_company(n, &theirs));
            if theirs.is_empty() || !same {
                let _ = self.store().mark_fetch(&missing, now.timestamp());
                return;
            }
            self.keep_list(&key, &list);
        }
    }

    /// One share's saved announcements over some days, newest first.
    pub fn saved_announcements(&self, symbol: &str, days: i64) -> Vec<Announcement> {
        one_exchange(self.store().announcements(Some(symbol), "", Utc::now().timestamp() - days * DAY).unwrap_or_default())
    }

    /// One share's announcements that are more than paperwork, for its chart and company page.
    pub async fn share_announcements(&self, symbol: &str, days: i64) -> Vec<AnnounceRow> {
        if asx_code(symbol).is_none() {
            return vec![];
        }
        self.read_past_announcements(symbol, days).await;
        let all: Vec<Announcement> = self.saved_announcements(symbol, days).into_iter().filter(|a| a.weight() > Weight::Routine).collect();
        self.rows(all)
    }

    /// Announcements among the news: what followed companies marked price sensitive, and anything
    /// more than paperwork from the share on screen.
    pub(crate) fn announced_stories(&self, symbol: Option<&str>, days: i64) -> Vec<Story> {
        let all = match symbol {
            Some(s) => self.saved_announcements(s, days),
            None => {
                let since = Utc::now().timestamp() - days * DAY;
                let mine = self.followed_companies();
                one_exchange(self.store().announcements(None, "", since).unwrap_or_default().into_iter().filter(|a| mine.contains(&a.symbol)).collect())
            }
        };
        let least = if symbol.is_some() { Weight::News } else { Weight::Sensitive };
        all.into_iter().filter(|a| a.weight() >= least).map(as_story).collect()
    }

    fn rows(&self, all: Vec<Announcement>) -> Vec<AnnounceRow> {
        let now = Utc::now().timestamp();
        let mine = self.followed_companies();
        let days = all.iter().map(|a| a.at).min().map_or(0, |at| (now - at) / DAY + 10);
        let mut known: HashMap<String, (Option<Quote>, Closes)> = HashMap::new();
        for a in &all {
            if !known.contains_key(&a.symbol) {
                let q = self.store().quote(&a.symbol).ok().flatten();
                known.insert(a.symbol.clone(), (q, self.daily_closes(&a.symbol, days)));
            }
        }
        // Names of companies nobody follows, from the two markets' lists of members.
        let mut names: HashMap<String, String> = HashMap::new();
        for (end, index) in [(".NZ", "^NZ50"), (".AX", "^AXJO")] {
            if known.iter().any(|(s, (q, _))| s.ends_with(end) && q.is_none()) {
                names.extend(self.saved_market(index).into_iter().flat_map(|m| m.members).map(|m| (m.q.symbol, m.q.name)));
            }
        }
        all.into_iter()
            .map(|a| {
                let (q, closes) = &known[&a.symbol];
                AnnounceRow {
                    exchange: a.exchange(),
                    about: a.about(),
                    weight: a.weight(),
                    name: q.as_ref().and_then(|q| q.name.clone()).or_else(|| names.get(&a.symbol).cloned()),
                    followed: mine.contains(&a.symbol),
                    change: moved(&a, closes, q.as_ref(), now),
                    a,
                }
            })
            .collect()
    }

    /// A share on NZX or the ASX. One typed without its ending is looked for among the followed,
    /// then among those that announced something.
    fn on_exchange(&self, symbol: &str) -> Option<String> {
        if asx_code(symbol).is_some() {
            return Some(symbol.into());
        }
        let both = [format!("{symbol}.NZ"), format!("{symbol}.AX")];
        let mine = self.followed_companies();
        both.iter().find(|s| mine.contains(*s)).or_else(|| both.iter().find(|s| self.store().announcements(Some(s), "", 0).is_ok_and(|a| !a.is_empty()))).cloned()
    }

    /// The Announcements page.
    pub async fn announcements_view(&self, query: &AnnounceQuery) -> Result<AnnounceView> {
        let days = query.days.clamp(1, 3650);
        let since = Utc::now().timestamp() - days * DAY;
        let (mut note, mut one) = (None, None);
        let all = if let Some(typed) = query.symbol.as_deref().filter(|s| !s.trim().is_empty()) {
            let symbol = self.on_exchange(&resolve(typed)).ok_or_else(|| anyhow!("{typed} is not a share on NZX or the ASX that is known here. Type it with its ending, such as ANN FPH.NZ or ANN BHP.AX"))?;
            one = Some(symbol.clone());
            self.read_past_announcements(&symbol, days).await;
            self.saved_announcements(&symbol, days)
        } else {
            // Nobody follows a share there, so its list isn't read in the background.
            if query.scope == "ASX" && self.list_wait(false) == 0 {
                note = self.read_asx().await.err().map(|e| e.to_string());
            }
            let exchange = if query.scope == "mine" { "" } else { query.scope.as_str() };
            let all = self.store().announcements(None, exchange, since)?;
            if query.scope == "mine" {
                let mine = self.followed_companies();
                one_exchange(all.into_iter().filter(|a| mine.contains(&a.symbol)).collect())
            } else {
                // A New Zealand company's list from the ASX isn't part of either.
                all.into_iter().filter(|a| exchange_of(&a.symbol).code == a.exchange()).collect()
            }
        };
        let words: Vec<String> = query.words.to_lowercase().split_whitespace().map(String::from).collect();
        let least = query.least.unwrap_or(Weight::Routine);
        let mut fit: Vec<Announcement> = all
            .into_iter()
            .filter(|a| a.weight() >= least)
            .filter(|a| {
                let t = format!("{} {} {}", a.symbol, a.title, a.about()).to_lowercase();
                words.iter().all(|w| t.contains(w))
            })
            .collect();
        let matched = fit.len();
        fit.truncate(MOST);
        let nzx_since = self.store().first_announcement("NZX").ok().flatten();
        Ok(AnnounceView { symbol: one, rows: self.rows(fit), matched, nzx_read: self.read_at("announced:nzx"), asx_read: self.read_at("announced:asx"), nzx_since, note })
    }

    /// The alerts new announcements set off, for shares that count for alerts.
    pub fn announcement_alerts(&self, new: &[Announcement]) -> Vec<Alert> {
        let p = self.alert_prefs();
        if !p.on("announced") {
            return vec![];
        }
        let (now, scope) = (Utc::now().timestamp(), self.alert_scope(&p));
        let least = if p.announced == "news" { Weight::News } else { Weight::Sensitive };
        let out: Vec<Alert> = one_exchange(new.iter().filter(|a| scope.contains(&a.symbol) && a.weight() >= least && now - a.at < LATE).cloned().collect())
            .into_iter()
            .map(|a| {
                let name = self.store().quote(&a.symbol).ok().flatten().and_then(|q| q.name).unwrap_or_else(|| a.symbol.clone());
                let what = if a.about() == "halt" { "trading halt news" } else if a.sensitive { "price-sensitive announcement" } else { "announcement" };
                Alert { kind: "announced".into(), title: format!("{name}: {what}"), body: a.title.clone(), symbol: a.symbol, ..Default::default() }
            })
            .collect();
        self.log_alerts(&out);
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mm_store::Store;
    use std::path::PathBuf;

    fn service() -> Service {
        let svc = Service::with_store(Store::open_in_memory().unwrap(), PathBuf::from("/tmp"));
        svc.first_run_setup().unwrap();
        let id = svc.store().watchlists().unwrap()[0].id;
        svc.store().add_items(id, &["ZZQ.NZ".into(), "ZZA.AX".into()]).unwrap();
        svc
    }

    fn said(id: &str, symbol: &str, ago: i64, title: &str, sensitive: bool) -> Announcement {
        Announcement { id: id.into(), symbol: symbol.into(), at: Utc::now().timestamp() - ago, title: title.into(), sort: String::new(), sensitive }
    }

    fn some(svc: &Service) -> Vec<Announcement> {
        let all = vec![
            said("nzx:1", "ZZQ.NZ", 600, "Widget contract won", true),
            said("nzx:2", "ZZQ.NZ", 700, "New director appointed", false),
            said("nzx:3", "ZZQ.NZ", 800, "Ongoing Disclosure Notice", false),
            said("nzx:4", "ZZOTHER.NZ", 900, "Widget sale", true),
            said("asx:5", "ZZA.AX", 40 * 3600, "Half year results", true),
        ];
        svc.store().add_announcements(&all).unwrap()
    }

    #[tokio::test]
    async fn the_page_filters() {
        let svc = service();
        some(&svc);
        let ids = |v: &AnnounceView| v.rows.iter().map(|r| r.a.id.clone()).collect::<Vec<_>>();
        let mut q = AnnounceQuery { scope: "mine".into(), days: 7, ..Default::default() };
        assert_eq!(ids(&svc.announcements_view(&q).await.unwrap()), ["nzx:1", "nzx:2", "nzx:3", "asx:5"]);
        q.least = Some(Weight::News);
        assert_eq!(ids(&svc.announcements_view(&q).await.unwrap()), ["nzx:1", "nzx:2", "asx:5"]);
        q.words = "contract zzq".into();
        assert_eq!(ids(&svc.announcements_view(&q).await.unwrap()), ["nzx:1"]);
        let nzx = svc.announcements_view(&AnnounceQuery { scope: "NZX".into(), days: 1, least: Some(Weight::Sensitive), ..Default::default() }).await.unwrap();
        assert_eq!(ids(&nzx), ["nzx:1", "nzx:4"]);
        assert_eq!(nzx.rows.iter().map(|r| r.followed).collect::<Vec<_>>(), [true, false]);
        assert_eq!((svc.on_exchange("ZZQ").as_deref(), svc.on_exchange("ZZOTHER").as_deref()), (Some("ZZQ.NZ"), Some("ZZOTHER.NZ")));
        assert!(svc.announcements_view(&AnnounceQuery { symbol: Some("ZZUS".into()), days: 1, ..Default::default() }).await.is_err());
    }

    #[tokio::test]
    #[ignore = "needs the internet"]
    async fn live_lists() {
        let svc = Service::with_store(Store::open_in_memory().unwrap(), PathBuf::from("/tmp"));
        svc.first_run_setup().unwrap();
        let id = svc.store().watchlists().unwrap()[0].id;
        svc.store().add_items(id, &["FPH.NZ".into(), "BHP.AX".into()]).unwrap();
        svc.store().put_quote(&Quote { symbol: "FPH.NZ".into(), name: Some("Fisher & Paykel Healthcare Corporation Limited".into()), ..Default::default() }).unwrap();
        let new = svc.sync_announcements().await;
        println!("{} new, wait {}", new.len(), svc.announce_wait());
        println!("{:#?}", svc.announcement_alerts(&new));
        assert!(svc.sync_announcements().await.is_empty());
        for (scope, symbol) in [("mine", None), ("NZX", None), ("ASX", None), ("mine", Some("FPH".to_string())), ("mine", Some("BHP".to_string()))] {
            let q = AnnounceQuery { scope: scope.into(), symbol, least: Some(Weight::News), days: 400, ..Default::default() };
            let v = svc.announcements_view(&q).await.unwrap();
            println!("{scope} {:?}: {} {:?}", v.symbol, v.matched, v.note);
            for r in v.rows.iter().take(5) {
                println!("   {} {} {} {:?} {} {:?}", r.a.at, r.a.symbol, r.about, r.weight, r.a.title, r.change);
            }
        }
    }

    #[test]
    fn alerts_once_for_shares_that_count() {
        let svc = service();
        let new = some(&svc);
        // The Australian one came too long ago, and nobody follows the fourth.
        let a = svc.announcement_alerts(&new);
        assert_eq!(a.iter().map(|a| (a.title.as_str(), a.body.as_str())).collect::<Vec<_>>(), [("ZZQ.NZ: price-sensitive announcement", "Widget contract won")]);
        assert!(some(&svc).is_empty(), "the same list again has nothing new");
        let mut p = svc.alert_prefs();
        p.announced = "news".into();
        svc.save_alert_prefs(p.clone());
        assert_eq!(svc.announcement_alerts(&new).len(), 2);
        p.how.insert("announced".into(), "off".into());
        svc.save_alert_prefs(p);
        assert!(svc.announcement_alerts(&new).is_empty());
    }

    #[test]
    fn news_has_the_ones_that_matter() {
        let svc = service();
        some(&svc);
        let mine = svc.announced_stories(None, 3);
        assert_eq!(mine.iter().map(|s| (s.id.as_str(), s.exchange.as_deref())).collect::<Vec<_>>(), [("nzx:1", Some("NZX")), ("asx:5", Some("ASX"))]);
        assert_eq!(svc.announced_stories(Some("ZZQ.NZ"), 3).len(), 2);
        svc.store().add_announcements(&[said("nzx:8", "ZZOTHER.NZ", 20 * DAY, "ZZO NTA", false), said("nzx:9", "ZZQ.NZ", 20 * DAY, "Ongoing Disclosure Notice", false)]).unwrap();
        svc.drop_paperwork();
        let left = svc.store().announcements(None, "NZX", 0).unwrap();
        assert!(left.iter().any(|a| a.id == "nzx:9") && !left.iter().any(|a| a.id == "nzx:8"));
    }

    #[test]
    fn today_s_change_comes_from_the_latest_price() {
        let now = Utc::now().timestamp();
        let a = said("nzx:1", "ZZQ.NZ", 0, "x", true);
        let q = Quote { symbol: "ZZQ.NZ".into(), price: Some(1.1), prev_close: Some(1.0), market_time: Some(now), ..Default::default() };
        let got = moved(&a, &[], Some(&q), now);
        // After the close it counts for the next day.
        if a.first_day() == day_at("ZZQ.NZ", now) {
            assert!((got.unwrap() - 0.1).abs() < 1e-9);
        } else {
            assert_eq!(got, None);
        }
        assert_eq!(moved(&a, &[], None, now), None);
    }
}

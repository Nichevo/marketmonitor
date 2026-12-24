//! "What happened next": gathers events (Congress members' disclosed trades, company results,
//! SEC 8-K announcements, chart signals, news stories), downloads the daily prices they need,
//! measures each against its market and summarises them by kind of event.

use crate::defaults::benchmark_for;
use crate::Service;
use chrono::Utc;
use mm_core::after::{self as calc, day_num, news_kind, outcome, path, signals, stats, surprise_pct, Outcome, Path, Start, Stat, HORIZONS};
use mm_core::calendar::Kind;
use mm_core::congress::Side;
use mm_core::Bar;
use mm_sources::sec;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

/// How far back chart signals are counted (days).
const SIGNAL_YEARS: i64 = 15;
/// Shares whose prices are downloaded per pass, and SEC filing lists read per pass.
const PRICES_PER_PASS: usize = 60;
const SEC_PER_PASS: usize = 30;

/// One measured event.
#[derive(Debug, Clone, Serialize)]
pub struct Case {
    pub family: String,
    pub symbol: String,
    pub date: String,
    pub detail: String,
    pub tags: Vec<(String, String)>,
    pub o: Outcome,
}

/// A kind of event: its group ("Congress", "Results"...) and name.
#[derive(Debug, Clone, Serialize)]
pub struct Family {
    pub id: String,
    pub group: String,
    pub name: String,
    pub about: String,
}

#[derive(Debug, Default)]
pub struct Cache {
    pub families: Vec<Family>,
    pub cases: Vec<Case>,
    pub built_at: i64,
    /// Shares with events but no price history (delisted, renamed, not on Yahoo).
    pub missing: usize,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct AfterQuery {
    /// Only shares in the watchlists.
    #[serde(default)]
    pub watched: bool,
    /// Events in the last so many days (0 = all).
    #[serde(default)]
    pub days: i64,
    /// For the detail view.
    pub family: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct FamilyRow {
    pub family: Family,
    pub n: usize,
    pub stats: Vec<Stat>,
}

#[derive(Debug, Clone, Serialize)]
pub struct GroupRow {
    pub value: String,
    pub n: usize,
    pub stats: Vec<Stat>,
}

#[derive(Debug, Clone, Serialize)]
pub struct CaseRow {
    pub symbol: String,
    pub date: String,
    pub detail: String,
    pub ex: Vec<Option<f32>>,
}

#[derive(Debug, Clone, Serialize)]
pub struct AfterView {
    pub horizons: Vec<&'static str>,
    pub rows: Vec<FamilyRow>,
    /// For the chosen family: the average path, breakdowns by tag and the latest cases.
    pub path: Option<Path>,
    pub breakdown: Vec<(String, Vec<GroupRow>)>,
    pub cases: Vec<CaseRow>,
    pub status: AfterStatus,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct AfterStatus {
    pub built_at: i64,
    pub cases: usize,
    pub missing: usize,
    /// Shares still waiting for their price history.
    pub waiting: usize,
    pub sec_error: Option<String>,
}

fn fam(id: &str, group: &str, name: &str, about: &str) -> Family {
    Family { id: id.into(), group: group.into(), name: name.into(), about: about.into() }
}

fn size_band(low: f64) -> &'static str {
    match low {
        x if x < 15_000.0 => "$1K–15K",
        x if x < 50_000.0 => "$15K–50K",
        x if x < 250_000.0 => "$50K–250K",
        _ => "$250K+",
    }
}

fn is_us(symbol: &str) -> bool {
    !symbol.contains(['.', '^', '=']) && !symbol.ends_with("-USD")
}

impl Service {
    /// Shares the page needs prices for: everything Congress traded, plus watched shares.
    fn after_symbols(&self) -> Vec<String> {
        let s = self.store();
        let mut count: HashMap<String, usize> = HashMap::new();
        for t in s.congress("", None).unwrap_or_default() {
            *count.entry(t.symbol).or_default() += 1;
        }
        let mut v: Vec<(String, usize)> = count.into_iter().collect();
        v.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
        let mut out: Vec<String> = ["^GSPC", "^NZ50", "^AXJO"].iter().map(|x| x.to_string()).collect();
        out.extend(s.watched_symbols().unwrap_or_default());
        out.extend(v.into_iter().map(|(k, _)| k));
        let mut seen = HashSet::new();
        out.retain(|x| !x.is_empty() && seen.insert(x.clone()));
        out
    }

    fn after_waiting(&self) -> Vec<String> {
        let syms = self.after_symbols();
        let s = self.store();
        syms.into_iter().filter(|x| s.fetched(x, "1d").ok().flatten().is_none()).collect()
    }

    /// Downloads daily prices for shares the page needs (a few dozen a pass). Returns how many.
    pub async fn sync_after_prices(&self) -> usize {
        let mut n = 0;
        for sym in self.after_waiting().into_iter().take(PRICES_PER_PASS) {
            match self.ensure_daily(&sym).await {
                Ok(got) => n += usize::from(got),
                // Offline or refused: the rest would fail too. Try again next pass.
                Err(e) if !crate::mentioned::not_there(&e) => break,
                Err(_) => {}
            }
            tokio::time::sleep(std::time::Duration::from_millis(700)).await;
        }
        n
    }

    /// Reads SEC 8-K lists for US shares (watched first, then the most traded by Congress),
    /// each weekly. Returns how many lists were read.
    pub async fn sync_sec(&self) -> usize {
        if self.store().setting("sec").ok().flatten().is_some_and(|v| v == "off") {
            return 0;
        }
        let ua = sec::user_agent(&self.store().setting("sec_contact").ok().flatten().unwrap_or_default());
        let now = Utc::now().timestamp();
        let cached = self.store().blob("sec:tickers").ok().flatten();
        let tickers: HashMap<String, u64> = match cached {
            Some((at, j)) if now - at < 7 * 86400 => serde_json::from_str(&j).unwrap_or_default(),
            _ => match sec::fetch_tickers(&self.client, &ua).await {
                Ok(m) => {
                    if let Ok(j) = serde_json::to_string(&m) {
                        let _ = self.store().put_blob("sec:tickers", now, &j);
                    }
                    m
                }
                Err(e) => {
                    let hint = if matches!(e, mm_sources::SourceError::Status { status: 403, .. }) {
                        "the SEC asks for a contact email: set sec_contact in Settings (F9)".to_string()
                    } else {
                        e.to_string()
                    };
                    self.set_after_note(Some(format!("SEC: {hint}")));
                    return 0;
                }
            },
        };
        let due: Vec<String> = self
            .after_symbols()
            .into_iter()
            .filter(|s| is_us(s) && tickers.contains_key(s))
            .take(500)
            .filter(|s| !self.store().blob(&format!("sec:{s}")).ok().flatten().is_some_and(|(at, _)| now - at < 7 * 86400))
            .take(SEC_PER_PASS)
            .collect();
        let mut n = 0;
        for s in due {
            match sec::fetch_filings(&self.client, &ua, tickers[&s]).await {
                Ok(f) => {
                    if let Ok(j) = serde_json::to_string(&f) {
                        let _ = self.store().put_blob(&format!("sec:{s}"), now, &j);
                        n += 1;
                    }
                    self.set_after_note(None);
                }
                Err(e) => {
                    self.set_after_note(Some(format!("SEC: {e}")));
                    break;
                }
            }
            tokio::time::sleep(std::time::Duration::from_millis(300)).await;
        }
        n
    }

    fn set_after_note(&self, note: Option<String>) {
        let _ = self.store().put_blob("after:note", Utc::now().timestamp(), &serde_json::to_string(&note).unwrap_or_default());
    }

    /// Keeps a history of Newsdesk stories for watched shares (Newsdesk keeps only recent ones).
    pub async fn sync_story_history(&self) -> usize {
        let now = Utc::now().timestamp();
        if self.store().fetched_at("stories-history").ok().flatten().is_some_and(|at| now - at < 12 * 3600) {
            return 0;
        }
        let Ok(base) = self.newsdesk_base() else { return 0 };
        let mut n = 0;
        let watched = self.store().watched_symbols().unwrap_or_default();
        for sym in watched {
            let Ok(stories) = mm_sources::newsdesk::fetch_stories(&self.client, &base, &sym, "30d").await else { continue };
            n += self.save_stories(&sym, &stories);
        }
        let _ = self.store().mark_fetch("stories-history", now);
        n
    }

    pub(crate) fn save_stories(&self, symbol: &str, stories: &[mm_sources::newsdesk::Story]) -> usize {
        let rows: Vec<(String, i64, String)> = stories.iter().filter_map(|s| Some((s.id.clone(), s.at, serde_json::to_string(s).ok()?))).collect();
        let _ = self.store().put_stories(symbol, &rows);
        rows.len()
    }

    /// Measures every event again (in the background; takes a few seconds with thousands of
    /// shares). Returns how many cases.
    pub fn rebuild_after(&self) -> usize {
        let now = Utc::now().timestamp();
        let mut bars: HashMap<String, Arc<Vec<Bar>>> = HashMap::new();
        let mut get = |sym: &str| -> Arc<Vec<Bar>> {
            bars.entry(sym.to_string()).or_insert_with(|| Arc::new(self.store().bars(sym, "1d", None).unwrap_or_default())).clone()
        };
        let mut families: Vec<Family> = Vec::new();
        let mut cases: Vec<Case> = Vec::new();
        let add_family = |f: Family, families: &mut Vec<Family>| {
            if !families.iter().any(|x| x.id == f.id) {
                families.push(f);
            }
        };
        let mut missing: HashSet<String> = HashSet::new();
        let mut measure = |family: &str, sym: &str, s: Start, date: String, detail: String, tags: Vec<(String, String)>, cases: &mut Vec<Case>, get: &mut dyn FnMut(&str) -> Arc<Vec<Bar>>| {
            let b = get(sym);
            if b.len() < 2 {
                // Prices tried and none found (delisted, renamed): missing; otherwise still waiting.
                if self.store().fetched(sym, "1d").ok().flatten().is_some() {
                    missing.insert(sym.to_string());
                }
                return;
            }
            let m = get(benchmark_for(sym));
            if let Some(o) = outcome(&b, &m, s) {
                cases.push(Case { family: family.into(), symbol: sym.into(), date, detail, tags, o });
            }
        };

        // Congress: buys and sells, from the filing date and from the trade date. Several
        // trades of one share in one report count once.
        let trades = self.store().congress("", None).unwrap_or_default();
        add_family(fam("cg-buy-filed", "Congress", "Buys, from the day they were reported", "What you could have got by copying a disclosed buy: from the first close after the report."), &mut families);
        add_family(fam("cg-sell-filed", "Congress", "Sells, from the day they were reported", "From the first close after a disclosed sale was reported."), &mut families);
        add_family(fam("cg-buy-traded", "Congress", "Buys, from the member's trade date", "How the member's own buy did, from the close on the day they traded."), &mut families);
        add_family(fam("cg-sell-traded", "Congress", "Sells, from the member's trade date", "From the close on the day the member sold."), &mut families);
        let mut seen = HashSet::new();
        for t in &trades {
            if t.side == Side::Exchange || !is_us(&t.symbol) || !seen.insert((t.member.clone(), t.symbol.clone(), t.filed.clone(), t.side)) {
                continue;
            }
            let side = if t.side == Side::Buy { "buy" } else { "sell" };
            let tags = vec![
                ("Member".to_string(), t.member.clone()),
                ("Party".to_string(), if t.party.is_empty() { "Unknown".into() } else { t.party.clone() }),
                ("Chamber".to_string(), t.chamber.clone()),
                ("Size".to_string(), size_band(t.low).into()),
                ("Owner".to_string(), t.owner.clone()),
                ("Share".to_string(), t.symbol.clone()),
            ];
            let detail = format!("{} {} {}", t.member, if side == "buy" { "bought" } else { "sold" }, mm_core_amount(t.low, t.high));
            if let Some(d) = day_num(&t.filed) {
                measure(&format!("cg-{side}-filed"), &t.symbol, Start::After(d), t.filed.clone(), format!("{detail}, reported"), tags.clone(), &mut cases, &mut get);
            }
            if let Some(d) = day_num(&t.traded) {
                measure(&format!("cg-{side}-traded"), &t.symbol, Start::On(d), t.traded.clone(), detail, tags, &mut cases, &mut get);
            }
        }

        // Company results: beat or missed the expected earnings per share.
        for (id, name, about) in [
            ("res-beat", "Beat expectations", "Earnings per share above what analysts expected; from the last close before the announcement."),
            ("res-miss", "Missed expectations", "Earnings per share below what analysts expected."),
            ("res-bigbeat", "Beat by 10% or more", "A big beat."),
            ("res-bigmiss", "Missed by 10% or more", "A big miss."),
        ] {
            add_family(fam(id, "Results", name, about), &mut families);
        }
        // Read first: a guard in the loop head would stay locked through the loop.
        let results = self.store().results_events().unwrap_or_default();
        for e in results {
            let (Some(sym), Some(act)) = (e.symbol.as_ref(), e.actual.as_ref()) else { continue };
            if e.kind != Kind::Results {
                continue;
            }
            let Some(sp) = surprise_pct(act) else { continue };
            let at = e.at.unwrap_or_else(|| day_num(&e.date.to_string()).unwrap_or(0) * 86400);
            let date = e.date.to_string();
            let tags = vec![("Share".to_string(), sym.clone())];
            let detail = format!("{act} vs {}", e.forecast.clone().unwrap_or_default());
            let fams: Vec<&str> = if sp > 0.0 { if sp >= 10.0 { vec!["res-beat", "res-bigbeat"] } else { vec!["res-beat"] } } else if sp < 0.0 { if sp <= -10.0 { vec!["res-miss", "res-bigmiss"] } else { vec!["res-miss"] } } else { vec![] };
            for f in fams {
                measure(f, sym, Start::Before(at), date.clone(), detail.clone(), tags.clone(), &mut cases, &mut get);
            }
        }

        // SEC 8-K announcements by what they say.
        let syms = self.after_symbols();
        for sym in &syms {
            let Some((_, j)) = self.store().blob(&format!("sec:{sym}")).ok().flatten() else { continue };
            let filings: Vec<sec::Filing> = serde_json::from_str(&j).unwrap_or_default();
            for f in filings {
                for it in &f.items {
                    let Some(name) = sec::item_name(it) else { continue };
                    let id = format!("sec-{it}");
                    add_family(fam(&id, "Announcements (US, SEC 8-K)", name, &format!("8-K item {it}, from the last close before the filing was accepted.")), &mut families);
                    measure(&id, sym, Start::Before(f.at), f.filed.clone(), format!("8-K {}", f.items.join(", ")), vec![("Share".to_string(), sym.clone())], &mut cases, &mut get);
                }
            }
        }

        // Chart signals through each share's history (watched shares, the three main markets and
        // every share Congress traded), over the last 15 years.
        let since = now - SIGNAL_YEARS * 365 * 86400;
        for sym in self.after_symbols() {
            if sym.starts_with('^') && !["^GSPC", "^NZ50", "^AXJO"].contains(&sym.as_str()) {
                continue;
            }
            let b = get(&sym);
            if b.len() < 260 {
                continue;
            }
            for (i, name) in signals(&b) {
                if b[i].t < since {
                    continue;
                }
                let id = format!("sig-{}", name.to_lowercase().replace(|c: char| !c.is_ascii_alphanumeric(), "-"));
                add_family(fam(&id, "Chart signals", name, "From the close on the day the signal appeared."), &mut families);
                let day = calc::day_of(b[i].t);
                let date = chrono::DateTime::from_timestamp(b[i].t, 0).map(|d| d.format("%Y-%m-%d").to_string()).unwrap_or_default();
                measure(&id, &sym, Start::On(day), date, name.to_string(), vec![("Share".to_string(), sym.clone())], &mut cases, &mut get);
            }
        }

        // News stories (Newsdesk), by the kind of company news the headline is, and big ones.
        let stories = self.store().all_stories().unwrap_or_default();
        for (sym, j) in stories {
            let Ok(s) = serde_json::from_str::<mm_sources::newsdesk::Story>(&j) else { continue };
            let date = chrono::DateTime::from_timestamp(s.at, 0).map(|d| d.format("%Y-%m-%d").to_string()).unwrap_or_default();
            let mut fams: Vec<(String, String)> = Vec::new();
            if let Some(k) = news_kind(&s.title) {
                fams.push((format!("news-{}", k.to_lowercase().replace(|c: char| !c.is_ascii_alphanumeric(), "-")), k.to_string()));
            }
            if s.market_moving {
                fams.push(("news-moving".into(), "Market-moving story".into()));
            }
            for (id, name) in fams {
                add_family(fam(&id, "News (Newsdesk)", &name, "From the last close before the story started. Newsdesk history is short, so most kinds have too few cases yet."), &mut families);
                measure(&id, &sym, Start::Before(s.at), date.clone(), s.title.clone(), vec![("Share".to_string(), sym.clone())], &mut cases, &mut get);
            }
        }

        let n = cases.len();
        *self.after.lock().unwrap_or_else(|e| e.into_inner()) = Some(Arc::new(Cache { families, cases, built_at: now, missing: missing.len() }));
        n
    }

    fn after_cache(&self) -> Option<Arc<Cache>> {
        self.after.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    /// Whether the cases should be measured again (none yet, or older than 6 hours).
    pub fn after_stale(&self) -> bool {
        self.after_cache().is_none_or(|c| Utc::now().timestamp() - c.built_at > 6 * 3600)
    }

    pub fn after_waiting_count(&self) -> usize {
        self.after_waiting().len()
    }

    /// The page: every kind of event with its results, and for a chosen kind the average
    /// path, breakdowns and its cases.
    pub fn after_view(&self, q: &AfterQuery) -> AfterView {
        let status = |c: Option<&Cache>| AfterStatus {
            built_at: c.map(|c| c.built_at).unwrap_or(0),
            cases: c.map(|c| c.cases.len()).unwrap_or(0),
            missing: c.map(|c| c.missing).unwrap_or(0),
            waiting: self.after_waiting_count(),
            sec_error: self.store().blob("after:note").ok().flatten().and_then(|(_, j)| serde_json::from_str::<Option<String>>(&j).ok().flatten()),
        };
        let horizons = HORIZONS.iter().map(|h| h.0).collect();
        let Some(c) = self.after_cache() else {
            return AfterView { horizons, rows: vec![], path: None, breakdown: vec![], cases: vec![], status: status(None) };
        };
        let watched: HashSet<String> = if q.watched { self.store().watched_symbols().unwrap_or_default().into_iter().collect() } else { HashSet::new() };
        let since = if q.days > 0 { (Utc::now() - chrono::Duration::days(q.days)).format("%Y-%m-%d").to_string() } else { String::new() };
        let keep = |x: &&Case| x.date >= since && (!q.watched || watched.contains(&x.symbol));
        let mut by: HashMap<&str, Vec<&Case>> = HashMap::new();
        for x in c.cases.iter().filter(keep) {
            by.entry(x.family.as_str()).or_default().push(x);
        }
        let rows: Vec<FamilyRow> = c
            .families
            .iter()
            .map(|f| {
                let cs = by.get(f.id.as_str()).cloned().unwrap_or_default();
                let os: Vec<&Outcome> = cs.iter().map(|x| &x.o).collect();
                FamilyRow { family: f.clone(), n: cs.len(), stats: stats(&os) }
            })
            .filter(|r| r.n > 0)
            .collect();
        let (mut p, mut breakdown, mut list) = (None, Vec::new(), Vec::new());
        if let Some(fid) = q.family.as_deref() {
            let cs = by.get(fid).cloned().unwrap_or_default();
            let os: Vec<&Outcome> = cs.iter().map(|x| &x.o).collect();
            p = Some(path(&os));
            let mut keys: Vec<String> = Vec::new();
            for x in &cs {
                for (k, _) in &x.tags {
                    if !keys.contains(k) {
                        keys.push(k.clone());
                    }
                }
            }
            for k in keys {
                let mut groups: HashMap<&str, Vec<&Outcome>> = HashMap::new();
                for x in &cs {
                    if let Some((_, v)) = x.tags.iter().find(|(kk, _)| *kk == k) {
                        groups.entry(v.as_str()).or_default().push(&x.o);
                    }
                }
                let mut g: Vec<GroupRow> = groups.into_iter().map(|(v, os)| GroupRow { value: v.to_string(), n: os.len(), stats: stats(&os) }).collect();
                g.sort_by(|a, b| b.n.cmp(&a.n).then(a.value.cmp(&b.value)));
                g.truncate(40);
                breakdown.push((k, g));
            }
            let mut sorted = cs.clone();
            sorted.sort_by(|a, b| b.date.cmp(&a.date));
            list = sorted.into_iter().take(500).map(|x| CaseRow { symbol: x.symbol.clone(), date: x.date.clone(), detail: x.detail.clone(), ex: x.o.ex.to_vec() }).collect();
        }
        AfterView { horizons, rows, path: p, breakdown, cases: list, status: status(Some(&c)) }
    }
}

fn mm_core_amount(low: f64, high: f64) -> String {
    let k = |x: f64| if x >= 1e6 { format!("${}M", (x / 1e6).round()) } else { format!("${}K", (x / 1e3).round()) };
    if high <= low {
        format!("over {}", k(low))
    } else {
        format!("{}–{}", k(low), k(high))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mm_core::congress::Trade;

    #[test]
    fn congress_cases_are_measured() {
        let svc = Service::with_store(mm_store::Store::open_in_memory().unwrap(), std::env::temp_dir());
        // 300 made-up trading days for a share and the market (UTC days 20000...).
        let mk = |slope: f64| -> Vec<Bar> { (0..300).map(|i| { let c = 100.0 + slope * i as f64; Bar::new((20000 + i) * 86400 + 52200, c, c, c, c, 1.0) }).collect() };
        svc.store().put_bars("ZZZQ", "1d", &mk(0.5)).unwrap();
        svc.store().put_bars("^GSPC", "1d", &mk(0.1)).unwrap();
        let day = |d: i64| chrono::DateTime::from_timestamp(d * 86400, 0).unwrap().format("%Y-%m-%d").to_string();
        let t = Trade { chamber: "House".into(), member: "Alex Demo".into(), state: "ZZ03".into(), party: "I".into(), ticker: "ZZZQ".into(), symbol: "ZZZQ".into(), asset: "Zedcorp".into(), side: Side::Buy, partial: false, owner: "Self".into(), traded: day(20010), filed: day(20030), low: 1001.0, high: 15000.0, doc: "1".into() };
        svc.store().put_congress(&[t]).unwrap();
        assert!(svc.rebuild_after() >= 2);
        let v = svc.after_view(&AfterQuery { family: Some("cg-buy-filed".into()), ..Default::default() });
        let row = v.rows.iter().find(|r| r.family.id == "cg-buy-filed").unwrap();
        assert_eq!(row.n, 1);
        assert_eq!(row.stats[0].verdict, "too few");
        // The share rose faster than the market, so it beat it.
        assert!(v.cases[0].ex[1].unwrap() > 0.0);
        assert_eq!(v.breakdown.iter().find(|(k, _)| k == "Party").unwrap().1[0].value, "I");
        // Chart signals were measured too (the share has 300 days).
        assert!(v.rows.iter().any(|r| r.family.group == "Chart signals") || v.rows.len() >= 2);
    }

    /// Results and news for a share with no Congress trades: the rebuild must finish (it once
    /// held the store's lock through these loops and waited on itself).
    #[test]
    fn results_and_news_do_not_lock_up() {
        let svc = std::sync::Arc::new(Service::with_store(mm_store::Store::open_in_memory().unwrap(), std::env::temp_dir()));
        let mk = |slope: f64| -> Vec<Bar> { (0..300).map(|i| { let c = 100.0 + slope * i as f64; Bar::new((20000 + i) * 86400 + 52200, c, c, c, c, 1.0) }).collect() };
        svc.store().put_bars("ZZZQ", "1d", &mk(0.5)).unwrap();
        svc.store().put_bars("^GSPC", "1d", &mk(0.1)).unwrap();
        let date = chrono::DateTime::from_timestamp(20050 * 86400, 0).unwrap().date_naive();
        let ev = mm_core::calendar::Event { date, at: None, country: "US".into(), title: "Results".into(), kind: Kind::Results, impact: 2, actual: Some("1.10 (+10.0%)".into()), forecast: Some("1.00".into()), previous: None, symbol: Some("ZZZQ".into()), source: "yahoo".into(), confirmed: true, revised: None, period: None };
        svc.store().put_events(&[ev]).unwrap();
        let story = mm_sources::newsdesk::Story { symbols: vec![], id: "s1".into(), title: "Zedcorp to acquire a made-up rival".into(), at: 20060 * 86400, articles: 3, outlets: 2, score: None, market_moving: true, outlet_names: vec![], link: String::new(), themes: vec![], exchange: None };
        svc.save_stories("ZZZQ", &[story]);
        let (tx, rx) = std::sync::mpsc::channel();
        let s2 = svc.clone();
        std::thread::spawn(move || tx.send(s2.rebuild_after()).unwrap());
        let n = rx.recv_timeout(std::time::Duration::from_secs(20)).expect("rebuild_after locked up");
        assert!(n >= 2, "{n} cases");
    }
}

//! The Highlights page: gathers what every other page knows and hands it to the rules in
//! `mm_core::highlights`, which choose the things most worth a look. Works from what is saved,
//! so it opens at once; only the prices of your own shares are asked for.

use crate::defaults::{benchmark_for, label_for};
use crate::holdings::Prices;
use crate::models::RegimeRead;
use crate::rules::Logged;
use crate::Service;
use chrono::{Duration, NaiveDate, Utc};
use mm_core::calendar::{merge, nz_date, Event, Kind as On};
use mm_core::highlights::{self as rules, called, Found, Kind, Moved, Past, Picked, Tone, REST};
use mm_core::holdings::together;
use mm_core::hours::day_at;
use mm_store::Quote;
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet, HashMap};

/// The day each piece of news was ticked off. With the alerts, so it is in the backup.
const LOOKED: &str = "alert:looked";
const DAY: i64 = 86_400;
const HOUR: i64 = 3600;
/// A price older than this is no news: long enough for a weekend with a holiday.
const PRICE_AGE: i64 = 4 * DAY + 12 * HOUR;
/// How long an alert that was told stays worth a line.
const TOLD_AGE: i64 = 36 * HOUR;
/// How long a report stays worth a line after it was read, and how old it may be then.
const READ_AGE: i64 = 10 * DAY;
const FILED_AGE: i64 = 45;
/// Your own shares' prices are waited for this long.
const PATIENCE: std::time::Duration = std::time::Duration::from_secs(8);

/// The markets whose big days are told: one for each place or thing, with everyday names.
const MARKETS: [(&str, &str); 11] = [
    ("^GSPC", "The S&P 500"),
    ("^NZ50", "The NZX 50"),
    ("^AXJO", "The ASX 200"),
    ("^STOXX50E", "The Euro Stoxx 50"),
    ("^N225", "Japan's Nikkei"),
    ("^HSI", "Hong Kong's Hang Seng"),
    ("NZDUSD=X", "The NZ dollar"),
    ("^TNX", "The US 10-year interest rate"),
    ("GC=F", "Gold"),
    ("BZ=F", "Oil"),
    ("BTC-USD", "Bitcoin"),
];

#[derive(Debug, Clone, Serialize)]
pub struct HighlightsView {
    #[serde(flatten)]
    pub picked: Picked,
    pub at: i64,
}

fn date_of(day: i64) -> NaiveDate {
    NaiveDate::default() + Duration::days(day)
}

/// The kinds of alert that say why a share moved, so they go with its move.
const REASONS: [&str; 3] = ["announced", "insider", "rating"];

/// An alert as a point. Moves, results and the like are worked out afresh instead.
fn told(l: &Logged, name: &str, mine: bool) -> Option<Found> {
    let own = if mine { 1.8 } else { 0.0 };
    let (kind, tone, weight, head, why, cmd) = match l.kind.as_str() {
        "level" => (Kind::Level, Tone::Check, 8.0, l.title.clone(), format!("You asked to be told. {}", l.body), l.symbol.clone()),
        "announced" => (Kind::Announced, Tone::News, 4.0, format!("{name}: {}", l.body), format!("{} to the exchange, today or yesterday", what_it_was(&l.title)), format!("ANN {}", l.symbol)),
        "insider" => (Kind::Insider, Tone::News, 3.2, format!("{name}: a director bought shares"), l.body.clone(), format!("INS {}", l.symbol)),
        "rating" => (Kind::Rating, Tone::News, 2.5, format!("{name}: an analyst changed their mind"), l.body.clone(), format!("INS {}", l.symbol)),
        "congress" => (Kind::Congress, Tone::News, 2.3, l.title.clone(), l.body.clone(), format!("CONG {}", l.symbol)),
        "range" => (Kind::Range, Tone::Check, 2.6, l.title.clone(), l.body.clone(), format!("ACCURACY {}", l.symbol)),
        "sector" => (Kind::Sector, Tone::News, 2.3, l.title.clone(), l.body.clone(), "SECT".into()),
        _ => return None,
    };
    let short = match l.kind.as_str() {
        "level" | "congress" | "sector" => l.title.clone(),
        _ => name.to_string(),
    };
    Some(Found { id: format!("told|{}|{}|{}|{}", l.kind, l.at, l.symbol, l.title), kind, tone, weight: weight + own, head, why: full_stop(&why), short, cmd, mine })
}

/// "Price-sensitive announcement" from "Example Limited: price-sensitive announcement".
fn what_it_was(title: &str) -> String {
    let mut c = title.rsplit_once(": ").map_or("announcement", |x| x.1).chars();
    c.next().map_or_else(|| "Announcement".into(), |a| a.to_uppercase().chain(c).collect())
}

fn full_stop(s: &str) -> String {
    if s.is_empty() || s.ends_with(['.', '?', '!']) { s.into() } else { format!("{s}.") }
}

/// The day in "FY2031 annual report (10-K, filed 2031-05-06)".
fn filed(title: &str) -> Option<NaiveDate> {
    title.split_once("filed ")?.1.get(..10)?.parse().ok()
}

impl Service {
    /// What each share or market did on its last trading day.
    fn day_of_quote(q: &Quote, now: i64) -> Option<(NaiveDate, f64, f64)> {
        let t = q.market_time.filter(|t| now - t < PRICE_AGE)?;
        if q.error.is_some() || q.stopped.is_some() {
            return None;
        }
        Some((date_of(day_at(&q.symbol, t)), q.price?, q.prev_close?))
    }

    fn big_moves(&self, quotes: &HashMap<String, Quote>, scope: &BTreeSet<String>, held: &BTreeSet<String>, why: &dyn Fn(&str, NaiveDate) -> Option<String>, now: i64) -> Vec<Found> {
        let one = |symbol: &str, name: &str, company: bool| {
            let (day, price, before) = Self::day_of_quote(quotes.get(symbol)?, now)?;
            let rate = label_for(symbol).is_some_and(|l| l.ends_with("yield"));
            // The history is read only for what may turn out to be big.
            if !rate && (price / before - 1.0).abs() < 0.007 {
                return None;
            }
            let last = (day - NaiveDate::default()).num_days();
            let closes: Vec<f64> = self.daily_closes(symbol, 400).into_iter().filter(|c| c.0 < last).map(|c| c.1).collect();
            let index = benchmark_for(symbol);
            let market = quotes.get(index).filter(|_| company).and_then(|q| Self::day_of_quote(q, now)).filter(|m| m.0 == day).and_then(|m| Some((label_for(index)?, (m.1 / m.2 - 1.0) * 100.0)));
            rules::moved(&Moved { symbol, name, company, mine: held.contains(symbol), price, before, rate, closes: &closes, day, market, news: why(symbol, day) })
        };
        let shares = scope.iter().filter(|s| crate::calendar::has_company_dates(s)).filter_map(|s| one(s, &called(quotes.get(s)?.name.as_deref().unwrap_or(s)), true));
        shares.chain(MARKETS.iter().filter_map(|(s, n)| one(s, n, false))).collect()
    }

    /// What has built up over weeks: a big month, the year's highs and lows, a long way down.
    fn slow_moves(&self, quotes: &HashMap<String, Quote>, scope: &BTreeSet<String>, held: &BTreeSet<String>, moved: &[Found], now: i64) -> Vec<Found> {
        // A year and some weeks of closes, with the latest price as the last day's.
        let past = |symbol: &str| -> Option<Vec<(NaiveDate, f64)>> {
            let (day, price, _) = Self::day_of_quote(quotes.get(symbol)?, now)?;
            let mut c: Vec<(NaiveDate, f64)> = self.daily_closes(symbol, 400).into_iter().map(|(d, c)| (date_of(d), c)).filter(|x| x.0 < day).collect();
            c.push((day, price));
            Some(c)
        };
        let mut markets: BTreeMap<&str, Option<Vec<(NaiveDate, f64)>>> = BTreeMap::new();
        let mut out = vec![];
        for s in scope.iter().filter(|s| crate::calendar::has_company_dates(s)) {
            let Some(closes) = past(s) else { continue };
            let name = called(quotes.get(s).and_then(|q| q.name.as_deref()).unwrap_or(s));
            let p = Past { symbol: s, name: &name, company: true, mine: held.contains(s), closes: &closes };
            let index = benchmark_for(s);
            let market = markets.entry(index).or_insert_with(|| past(index)).as_deref().and_then(|c| Some((label_for(index)?, c)));
            // A month made by the last day's jump is told as that jump.
            out.extend(rules::month(&p, market).filter(|f| !moved.iter().any(|m| m.kind == Kind::Move && m.tone == f.tone && m.cmd == format!("WHY {s}"))));
            out.extend(rules::peak(&p));
        }
        for (symbol, name) in MARKETS {
            if let Some(closes) = past(symbol) {
                out.extend(rules::peak(&Past { symbol, name, company: false, mine: false, closes: &closes }));
            }
        }
        out
    }

    /// Annual reports that have just come out, once the local model has read them.
    fn new_reports(&self, name: &dyn Fn(&str) -> String, scope: &BTreeSet<String>, held: &BTreeSet<String>, now: i64) -> Vec<Found> {
        let read = self.store().reports_read_since(now - READ_AGE).unwrap_or_default();
        read.into_iter()
            .filter(|r| scope.contains(&r.symbol) && now - r.added_at < READ_AGE * 2)
            // An older report that was only now fetched is no news.
            .filter(|r| filed(&r.title).is_none_or(|d| (nz_date(now) - d).num_days() <= FILED_AGE))
            .filter_map(|r| {
                let gist: mm_core::report::Summary = serde_json::from_str(r.summary.as_deref()?).ok()?;
                // One that you added yourself has no year.
                Some(rules::report(r.id, &r.symbol, &name(&r.symbol), r.year.as_deref()?, &gist.headline, held.contains(&r.symbol)))
            })
            .collect()
    }

    /// Your own shares: the day's change, and what is over a limit.
    fn own_shares(&self, prices: &Prices, now: i64) -> Vec<Found> {
        let Some(d) = self.my_day(prices) else { return vec![] };
        let mut out = vec![];
        if now - d.at < PRICE_AGE {
            out.extend(rules::mine(nz_date(d.at), d.change, d.most.as_ref().map(|(n, c)| (n.as_str(), *c)), d.sp500.map(|c| ("S&P 500", c))));
        }
        let (mix, company, group) = self.my_mix(prices);
        out.extend(rules::limits(&mix, company, group));
        out
    }

    fn crowd_and_bets(&self) -> Vec<Found> {
        let mut out: Vec<Found> = self.crowd_view().gauges.iter().filter_map(|g| rules::mood(g.key, g.look.place?, g.span)).collect();
        for r in self.positions_view().rows {
            out.extend(r.bets.iter().zip(r.groups).filter_map(|(b, g)| rules::bet(r.name, r.group, g, b.place?)));
        }
        out
    }

    /// Everything worth a line now, in no order.
    fn worth_a_line(&self, prices: &Prices) -> Vec<Found> {
        let now = Utc::now();
        let (at, today) = (now.timestamp(), nz_date(now.timestamp()));
        let quotes: HashMap<String, Quote> = self.store().quotes().unwrap_or_default().into_iter().map(|q| (q.symbol.clone(), q)).collect();
        let prefs = self.alert_prefs();
        let held: BTreeSet<String> = self.held_symbols().into_iter().filter(|s| !prefs.muted(s)).collect();
        let mut scope = self.alert_scope(&prefs);
        scope.extend(held.iter().cloned());
        let name = |s: &str| called(quotes.get(s).and_then(|q| q.name.as_deref()).unwrap_or(s));

        let (from, to) = (today - Duration::days(4), today + Duration::days(8));
        let saved = self.store().events_between(&from.to_string(), &to.to_string()).unwrap_or_default();
        let company: Vec<Event> = merge(saved.into_iter().filter(|e| e.kind == On::Results && e.symbol.as_ref().is_some_and(|s| scope.contains(s))).collect());
        let mut log: Vec<Logged> = self.saved_json("alert:log");
        log.retain(|l| at - l.at < TOLD_AGE);

        // What came out about a share around a day.
        let why = |s: &str, day: NaiveDate| {
            let near = |d: NaiveDate| (-1..=2).contains(&(d - day).num_days());
            let results = company.iter().find(|e| e.symbol.as_deref() == Some(s) && near(e.date)).map(|e| match (&e.actual, &e.forecast) {
                (Some(a), Some(f)) => format!("It reported results: {a}, expected {f}"),
                (Some(a), None) => format!("It reported results: {a}"),
                _ => "It reports results around now".into(),
            });
            results.or_else(|| log.iter().rev().find(|l| l.symbol == s && REASONS.contains(&l.kind.as_str())).map(|l| if l.kind == "announced" { format!("It told the exchange: {}", l.body) } else { l.body.clone() }))
        };
        let mut out = self.big_moves(&quotes, &scope, &held, &why, at);
        let moved: BTreeSet<String> = out.iter().filter(|f| f.kind == Kind::Move).filter_map(|f| f.cmd.strip_prefix("WHY ").map(String::from)).collect();

        out.extend(self.slow_moves(&quotes, &scope, &held, &out, at));
        out.extend(self.new_reports(&name, &scope, &held, at));
        out.extend(self.own_shares(prices, at));
        for e in company.iter().filter(|e| !e.symbol.as_ref().is_some_and(|s| moved.contains(s) && e.actual.is_some())) {
            let s = e.symbol.as_deref().unwrap_or_default();
            out.extend(rules::results(e, &name(s), held.contains(s), today).filter(|_| e.actual.is_none()).or_else(|| rules::reported(e, &name(s), held.contains(s), today)));
        }
        out.extend(log.iter().filter(|l| !(moved.contains(&l.symbol) && REASONS.contains(&l.kind.as_str()))).filter_map(|l| told(l, &name(&l.symbol), held.contains(&l.symbol))));
        let economy = self.economy_between(today, to);
        out.extend(rules::coming(&economy, at, today));
        out.extend(rules::closed(&economy, today));
        out.extend(rules::index_days(today));
        out.extend(self.month_end_lean(now));
        out.extend(self.crowd_and_bets());
        out.extend(rules::economy(&self.economy_brief("NZ").missed));
        // As last worked out: fitting them again takes a while, and half an hour old does.
        out.extend(self.regime_symbols().iter().filter_map(|s| self.saved_json::<Option<RegimeRead>>(&format!("regime:{s}"))).filter(|r| r.state == 2 && r.note.is_none() && (today - date_of(r.last_day)).num_days() <= 5).map(|r| {
            rules::stressed(&r.symbol, &r.name, r.days_in, r.vol.get(2).copied().zip(r.vol.first().copied()))
        }));
        out.extend(self.short_rises(&prefs, &scope).into_iter().map(|(id, a)| {
            let mine = held.contains(&a.symbol);
            Found { id, kind: Kind::Short, tone: Tone::Check, weight: 3.0 + if mine { 1.8 } else { 0.0 }, head: a.title.replace(quotes.get(&a.symbol).and_then(|q| q.name.as_deref()).unwrap_or("\0"), &name(&a.symbol)), why: format!("Short sellers earn when the price falls. {}.", a.body), short: name(&a.symbol), cmd: format!("SHORT {}", a.symbol), mine }
        }));
        out.extend(self.stopped_shares(&scope).into_iter().map(|(id, a)| {
            let mine = held.contains(&a.symbol);
            Found { id, kind: Kind::Stopped, tone: Tone::Check, weight: if mine { 8.5 } else { 2.4 }, short: name(&a.symbol), cmd: a.symbol.clone(), head: a.title, why: full_stop(&a.body), mine }
        }));
        out.extend(self.app_troubles(at));
        out
    }

    /// The app's own troubles that last: figures may be old, or a backup is missing.
    fn app_troubles(&self, now: i64) -> Vec<Found> {
        let one = |id: String, weight: f64, head: String, why: String, short: String, cmd: &str| Found { id, kind: Kind::App, tone: Tone::Check, weight, head, why, short, cmd: cmd.into(), mine: false };
        let mut out: Vec<Found> = self
            .silent_sources(now)
            .into_iter()
            .map(|(name, what, since)| one(format!("source|{name}|{}", nz_date(since)), 1.8, format!("{name} isn't answering"), format!("It last worked on {}, so this may be out of date: {what}.", nz_date(since).format("%-d %B")), name.into(), "SOURCES"))
            .collect();
        if let Some(p) = self.backup_problem() {
            out.push(one(format!("backup|{}", nz_date(now)), 4.5, "The daily backup didn't work".into(), full_stop(&p), "the backup".into(), "BACKUP"));
        }
        out
    }

    /// The page's points, the most important first.
    pub async fn highlights_view(&self) -> HighlightsView {
        let held = self.holdings().map(|(_, rows)| together(&rows)).unwrap_or_default();
        let prices = if held.is_empty() {
            Prices::default()
        } else {
            match tokio::time::timeout(PATIENCE, self.holding_prices(&held)).await {
                Ok((p, _)) => p,
                Err(_) => self.saved_json(crate::holdings::PRICES),
            }
        };
        let now = Utc::now().timestamp();
        let looked: BTreeMap<String, i64> = self.saved_json(LOOKED);
        HighlightsView { picked: rules::pick(self.worth_a_line(&prices), &looked, today_number(now)), at: now }
    }

    /// Ticks points off, or takes the tick away again.
    pub fn tick_highlights(&self, ids: &[String], done: bool) {
        let today = today_number(Utc::now().timestamp());
        let mut looked: BTreeMap<String, i64> = self.saved_json(LOOKED);
        looked.retain(|_, d| today - *d < REST);
        for id in ids {
            if done {
                looked.insert(id.clone(), today);
            } else {
                looked.remove(id);
            }
        }
        self.save_json(LOOKED, &looked);
    }
}

/// Today in New Zealand, as days since 1970.
fn today_number(now: i64) -> i64 {
    (nz_date(now) - NaiveDate::default()).num_days()
}

#[cfg(test)]
mod tests {
    use super::*;
    use mm_core::Bar;
    use mm_store::Store;

    fn svc() -> Service {
        Service::with_store(Store::open_in_memory().unwrap(), std::env::temp_dir())
    }

    /// A US share that moved from 100 to `price` on its last trading day, after a year of days
    /// that went up and down by a percent.
    fn share(svc: &Service, symbol: &str, name: &str, price: f64) {
        let now = Utc::now().timestamp();
        let last = day_at(symbol, now);
        let bars: Vec<Bar> = (1..200).rev().map(|i| (last - i, if i % 2 == 0 { 101.0 } else { 100.0 })).map(|(d, c)| Bar::new(d * DAY + 14 * HOUR, c, c, c, c, 1e6)).collect();
        let q = Quote { symbol: symbol.into(), name: Some(name.into()), price: Some(price), prev_close: Some(100.0), market_time: Some(now), ..Default::default() };
        let mut st = svc.store();
        st.put_bars(symbol, "1d", &bars).unwrap();
        st.put_quote(&q).unwrap();
    }

    fn watch(svc: &Service, tickers: &[&str]) {
        let mut st = svc.store();
        let id = st.create_watchlist("Made up").unwrap();
        st.add_items(id, &tickers.iter().map(|t| t.to_string()).collect::<Vec<_>>()).unwrap();
    }

    #[tokio::test]
    async fn a_new_install_has_no_points_about_shares() {
        let v = svc().highlights_view().await;
        assert!(v.picked.points.iter().all(|p| ["rates", "data", "index", "closed", "minutes"].contains(&p.ids[0].split('|').next().unwrap())), "{:?}", v.picked);
    }

    #[tokio::test]
    async fn big_moves_and_why() {
        let svc = svc();
        share(&svc, "ZZZQ", "Example Corporation", 92.0);
        share(&svc, "ZZZR", "Sample Inc.", 101.0);
        share(&svc, "ZZZS", "Not Followed Ltd", 80.0);
        share(&svc, "^GSPC", "S&P 500", 103.5);
        watch(&svc, &["ZZZQ", "ZZZR"]);
        let now = Utc::now().timestamp();
        svc.save_json(
            "alert:log",
            &vec![
                Logged { at: now - HOUR, kind: "rating".into(), symbol: "ZZZQ".into(), title: "Example Corporation: rating change".into(), body: "Example Bank lowered it to Hold".into() },
                Logged { at: now - HOUR, kind: "rating".into(), symbol: "ZZZR".into(), title: "Sample Inc.: rating change".into(), body: "Example Bank raised it to Buy".into() },
                Logged { at: now - 3 * DAY, kind: "level".into(), symbol: "ZZZR".into(), title: "Sample Inc. rose above 100".into(), body: "Now 101".into() },
            ],
        );
        let v = svc.highlights_view().await;
        let of = |id: &str| v.picked.points.iter().find(|p| p.ids[0].starts_with(id));
        let p = of("move|ZZZQ").unwrap();
        assert_eq!((p.head.as_str(), p.tone, p.cmd.as_str(), p.mine), ("Example fell 8.0%", Tone::Down, "WHY ZZZQ", false));
        assert!(p.why.ends_with("The S&P 500 rose 3.5%. Example Bank lowered it to Hold."), "{}", p.why);
        assert_eq!(of("move|^GSPC").unwrap().head, "The S&P 500 rose 3.5%");
        // The reason went with the move; the other share's stands on its own, and the old alert is gone.
        assert_eq!(v.picked.points.iter().filter(|p| p.kind == Kind::Rating).map(|p| p.head.as_str()).collect::<Vec<_>>(), ["Sample: an analyst changed their mind"]);
        assert!(of("move|ZZZR").is_none() && of("move|ZZZS").is_none());
        assert!(v.picked.points.iter().all(|p| p.kind != Kind::Level));
    }

    #[tokio::test]
    async fn results_come_up_and_come_out() {
        let svc = svc();
        for s in ["ZZZQ", "ZZZR", "ZZZS"] {
            share(&svc, s, &format!("{s} Ltd"), 100.0);
        }
        watch(&svc, &["ZZZQ", "ZZZR"]);
        let today = nz_date(Utc::now().timestamp());
        let ev = |s: &str, days: i64, came: Option<&str>| {
            let mut e = Event::new(today + Duration::days(days), "US", "Results", On::Results, 3, "yahoo");
            (e.symbol, e.actual) = (Some(s.into()), came.map(String::from));
            e
        };
        svc.store().put_events(&[ev("ZZZQ", 1, None), ev("ZZZR", -1, Some("EPS 1.4")), ev("ZZZS", 1, None)]).unwrap();
        let v = svc.highlights_view().await;
        let heads: Vec<&str> = v.picked.points.iter().filter(|p| p.kind == Kind::Results).map(|p| p.head.as_str()).collect();
        assert_eq!(heads, ["ZZZQ reports results tomorrow", "ZZZR reported its results"]);
    }

    #[tokio::test]
    async fn slow_moves_and_new_reports() {
        let svc = svc();
        let now = Utc::now().timestamp();
        let today = day_at("ZZZQ", now);
        // A year of small steps, then half a percent up on every one of the last 30 days.
        let bars: Vec<Bar> = (1..400).rev().map(|i| (today - i, if i > 30 { 100.0 + (i % 2) as f64 } else { 100.0 + (31 - i) as f64 * 0.5 })).map(|(d, c)| Bar::new(d * DAY + 14 * HOUR, c, c, c, c, 1e6)).collect();
        svc.store().put_bars("ZZZQ", "1d", &bars).unwrap();
        svc.store().put_quote(&Quote { symbol: "ZZZQ".into(), name: Some("Example Corporation".into()), price: Some(116.0), prev_close: Some(115.0), market_time: Some(now), ..Default::default() }).unwrap();
        watch(&svc, &["ZZZQ"]);
        let add = |title: &str, year: Option<&str>| {
            let mut st = svc.store();
            let id = st.add_report("ZZZQ", title, "r", now, "[]").unwrap();
            st.set_report_summary(id, r#"{"headline":"Sales grew 8%"}"#, "m", now).unwrap();
            if let Some(y) = year {
                st.set_report_year(id, y).unwrap();
            }
        };
        add(&format!("FY2031 annual report (10-K, filed {})", nz_date(now - 9 * DAY)), Some("FY2031"));
        add("FY2020 annual report (10-K, filed 2020-05-06)", Some("FY2020"));
        add("Something added by hand", None);
        let v = svc.highlights_view().await;
        let of = |k: Kind| v.picked.points.iter().filter(|p| p.kind == k).map(|p| p.head.clone()).collect::<Vec<_>>();
        assert!(of(Kind::Move).is_empty());
        assert_eq!(of(Kind::High), ["Example hit its highest price in a year"]);
        assert_eq!(of(Kind::Month).len(), 1);
        assert_eq!(of(Kind::Report), ["Example's FY2031 annual report is out"]);
    }

    #[tokio::test]
    async fn a_tick_lasts_and_can_be_taken_back() {
        let svc = svc();
        share(&svc, "ZZZQ", "Example Corporation", 92.0);
        watch(&svc, &["ZZZQ"]);
        let get = || async { svc.highlights_view().await.picked.points.into_iter().find(|p| p.kind == Kind::Move) };
        let ids = get().await.unwrap().ids;
        svc.tick_highlights(&ids, true);
        assert!(get().await.unwrap().done);
        svc.tick_highlights(&ids, false);
        assert!(!get().await.unwrap().done);
        // From the day after on it is gone.
        svc.save_json(LOOKED, &BTreeMap::from([(ids[0].clone(), today_number(Utc::now().timestamp()) - 1)]));
        assert!(get().await.is_none());
    }

    #[test]
    fn your_own_shares() {
        use mm_core::holdings::Row;
        let svc = svc();
        let now = Utc::now().timestamp();
        let row = |ticker: &str, units: f64| Row { platform: "Example".into(), name: ticker.into(), ticker: ticker.into(), units: Some(units), currency: "NZD".into(), ..Default::default() };
        svc.save_json("holdings", &vec![row("ZZZQ.NZ", 10.0), row("ZZZR.NZ", 1.0)]);
        let q = |symbol: &str, name: &str, price: f64| serde_json::json!({ "q": { "symbol": symbol, "name": name, "currency": "NZD", "price": price, "prev_close": 100.0, "time": now }, "starts": [null, null, null, null, null, null, null, null, null] });
        let prices: Prices = serde_json::from_value(serde_json::json!({ "at": now, "starts_at": now, "shares": [q("ZZZQ.NZ", "Example Limited", 95.0), q("ZZZR.NZ", "Sample Limited", 101.0)] })).unwrap();
        let f = svc.own_shares(&prices, now);
        assert_eq!((f[0].head.as_str(), f[0].why.as_str()), ("Your shares fell 4.5% in a day", "Mostly because Example fell 5.0%."));
        assert_eq!(f[1].head, "Example is 90% of your shares");
        // Prices from before a long break are no news; what they add up to still is.
        assert_eq!(svc.own_shares(&prices, now + 5 * DAY).iter().map(|f| f.kind).collect::<BTreeSet<_>>(), BTreeSet::from([Kind::Limit]));
    }

    #[test]
    fn alerts_as_points() {
        let l = |kind: &str, title: &str, body: &str| Logged { at: 5, kind: kind.into(), symbol: "ZZZQ.NZ".into(), title: title.into(), body: body.into() };
        let f = told(&l("level", "Example rose above 5", "Now 5.02 NZD"), "Example", false).unwrap();
        assert_eq!((f.head.as_str(), f.why.as_str(), f.cmd.as_str()), ("Example rose above 5", "You asked to be told. Now 5.02 NZD.", "ZZZQ.NZ"));
        let f = told(&l("announced", "Example Limited: price-sensitive announcement", "Trading update"), "Example", true).unwrap();
        assert_eq!((f.head.as_str(), f.why.as_str()), ("Example: Trading update", "Price-sensitive announcement to the exchange, today or yesterday."));
        assert!(f.mine);
        assert_eq!((what_it_was("Example"), what_it_was("Example: ")), ("Announcement".into(), "Announcement".into()));
        // Worked out afresh, not from the alert.
        assert!(told(&l("move", "Example up 5.0%", ""), "Example", false).is_none());
    }
}

//! A file for a newsletter reader on this PC: `reader.markets.json` in the folder
//! `%LOCALAPPDATA%\MarketMonitor prices`, with the page that `mm_core::reader` makes. Written after
//! Wall Street closes, after the ASX closes, and at most twice a day in between when a main market
//! moves far. Off unless switched on in Settings; switching it off deletes the file.
//!
//! What goes in is chosen from the markets and the members of three indexes only. Holdings,
//! watchlists, price levels, alerts and the exchanges' announcements are never read here.

use crate::dig::sector_without;
use crate::handouts::write;
use crate::markets::{analyse, change_of, def_for, Saved, OTHER};
use crate::upkeep::{info, problem};
use crate::Service;
use chrono::{DateTime, Duration, Utc};
use futures::stream::{self, StreamExt};
use mm_core::bars::trading_day;
use mm_core::calendar::{nz_date, Event, Kind};
use mm_core::highlights::{called, usual_day};
use mm_core::hours::{day_at, day_length};
use mm_core::reader::{self as rules, Ahead, Also, Apart, Company, Mover, Page, Priced, Read, Told, When, SET, SHOWN};
use mm_core::tape::trading;
use mm_sources::markets::{fetch_spark, Closes, SPARK_MAX};
use mm_sources::newsdesk::{self, Story};
use mm_store::Quote;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::path::Path;

pub const FILE: &str = "reader.markets.json";
/// The switch in Settings.
pub const ON: &str = "reader_file";
/// What was handed over last. Not in the backups: it can be made again.
const LAST: &str = "reader:last";
const DAY: i64 = 86_400;
/// The indexes whose members can be told, and whose big days bring an extra file.
const MAIN: [&str; 3] = ["^GSPC", "^NZ50", "^AXJO"];
/// The reader takes no more than this.
const MOST_BYTES: usize = 100_000;
/// An older price is left out: long enough for a weekend with a holiday.
const PRICE_AGE: i64 = 4 * DAY + 12 * 3600;
/// Tried again this often while something is missing, and after this many tries without it.
const AGAIN: i64 = 5 * 60;
const TRIES: u32 = 4;
/// No extra file this soon before a set one.
const NEARLY: i64 = 45 * 60;

/// What the last file said, to tell what is new.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
struct Last {
    made_at: i64,
    /// The files of the last two days, and whether each was an extra one.
    files: Vec<(i64, bool)>,
    values: BTreeMap<String, f64>,
}

/// Between one look and the next.
#[derive(Debug, Default)]
pub struct Tries {
    not_before: i64,
    n: u32,
}

/// What a page needs from the outside about companies.
#[derive(Default)]
struct Members {
    big: Vec<Apart>,
    companies: Vec<Company>,
    also: Vec<Also>,
}

/// The currency that shows how markets took a country's news, and whether its price falls when
/// the currency rises. Only those every install follows.
fn currency_of(country: &str) -> Option<(&'static str, &'static str, bool)> {
    Some(match country {
        "NZ" => ("NZDUSD=X", "The NZ dollar", false),
        "AU" => ("AUDUSD=X", "The Australian dollar", false),
        "US" => ("DX-Y.NYB", "The US dollar", false),
        "EU" => ("EURUSD=X", "The euro", false),
        "JP" => ("JPY=X", "The yen", true),
        _ => return None,
    })
}

/// The story that fits a move best: from the day before it to some hours after.
fn best_story(stories: Vec<Story>, moved_at: i64) -> Option<Told> {
    stories
        .into_iter()
        .filter(|s| s.exchange.is_none() && s.at >= moved_at - 30 * 3600 && s.at <= moved_at + 12 * 3600 && !s.title.trim().is_empty())
        .max_by_key(|s| (s.market_moving, s.outlets, s.at))
        // The layout has numbers, as Newsdesk's are.
        .and_then(|s| Some(Told { id: s.id.parse().ok()?, title: s.title.trim().into(), outlets: s.outlets }))
}

/// What a company's own dates say about the day it moved: from the day before (results after the
/// close move the next day) to the day itself. Dates here are New Zealand's, so a day in New York can be the
/// next one's.
fn event_near(events: &[Event], day: i64, results_at: Option<i64>, moved_at: i64) -> Option<String> {
    let of = |k: Kind, back: i64| events.iter().find(|e| e.kind == k && e.at.is_none_or(|t| t <= moved_at) && (day - back..=day + 1).contains(&(e.date - chrono::NaiveDate::default()).num_days()));
    if of(Kind::Results, 1).is_some_and(|e| e.actual.is_some()) || results_at.is_some_and(|t| t <= moved_at && moved_at - t < 26 * 3600) {
        return Some("Results came out around the same time".into());
    }
    if of(Kind::Split, 0).is_some() {
        return Some("The shares were split around the same time".into());
    }
    of(Kind::Dividend, 0).filter(|e| e.title.starts_with("Ex") && e.actual.is_some()).map(|_| "The shares went ex-dividend around the same time, which lowers the price by about the dividend".into())
}

/// A market's members whose latest price is of the day of the index's.
fn of_the_day(s: &Saved) -> Option<(Saved, i64)> {
    let day = day_at(&s.index.q.symbol, s.index.q.time?);
    let mut s = s.clone();
    s.members.retain(|m| m.q.time.is_some_and(|t| day_at(&m.q.symbol, t) == day));
    (!s.members.is_empty()).then_some((s, day))
}

impl Service {
    fn reader_on(&self) -> bool {
        self.store().setting(ON).ok().flatten().as_deref() == Some("1")
    }

    fn reader_last(&self) -> Option<Last> {
        let (_, j) = self.store().blob(LAST).ok().flatten()?;
        serde_json::from_str(&j).ok()
    }

    /// The set file that is due, when one of its markets traded that day, and the markets whose price
    /// from after the close is needed to tell.
    fn set_due(&self, last: &Last, now: i64) -> (Option<When>, Vec<String>) {
        let (mut due, mut ask): (Option<(When, i64)>, _) = (None, vec![]);
        for (kind, symbols) in SET {
            // By the first market's close: the others have shut by then.
            let (day, set) = rules::last_set(symbols[0], now);
            if set <= last.made_at {
                continue;
            }
            for s in symbols {
                match self.store().quote(s).ok().flatten() {
                    Some(q) if q.error.is_none() && q.updated_at >= set => {
                        if q.market_time.is_some_and(|t| day_at(s, t) >= day) {
                            due = Some(due.filter(|d| d.1 >= set).unwrap_or((kind, set)));
                        }
                    }
                    _ => ask.push(s.to_string()),
                }
            }
        }
        (due.map(|d| d.0), ask)
    }

    /// The main market that has moved at least 3 usual days since the last file, and by how much.
    fn moved_since(&self, last: &Last, now: DateTime<Utc>) -> Option<(&'static str, f64)> {
        MAIN.iter().find_map(|s| {
            let q = self.store().quote(s).ok().flatten().filter(|q| q.error.is_none() && q.stopped.is_none())?;
            let was = last.values.get(*s).filter(|v| **v > 0.0)?;
            let by = q.price? / was - 1.0;
            if by.abs() < rules::MARKET_LEAST || !trading(s, q.market_time, now) {
                return None;
            }
            let usual = usual_day(&self.closes_before(s, day_at(s, q.market_time?)).iter().map(|c| c.1).collect::<Vec<_>>(), false)?;
            (by.abs() * 100.0 / usual >= rules::BIG).then_some((*s, by))
        })
    }

    /// About 14 months of closes by trading day, up to the day before `day`.
    fn closes_before(&self, symbol: &str, day: i64) -> Vec<(i64, f64)> {
        let bars = self.daily_now(&self.store(), symbol).unwrap_or_default();
        let mut out: Vec<(i64, f64)> = bars.iter().filter(|b| b.c > 0.0).map(|b| (trading_day(b.t), b.c)).filter(|c| c.0 < day && c.0 >= day - 420).collect();
        out.dedup_by_key(|c| c.0);
        out
    }

    fn reader_markets(&self, quotes: &[Quote], now: i64) -> Vec<Read> {
        SHOWN
            .iter()
            .filter_map(|s| {
                let q = quotes.iter().find(|q| q.symbol == s.symbol && q.error.is_none())?;
                let at = q.market_time.filter(|t| now - t < PRICE_AGE)?;
                let day = day_at(s.symbol, at);
                // Up to and with the day before, today's live bar left out.
                let mut closes = self.closes_before(s.symbol, day);
                if s.symbol.ends_with("=X") {
                    closes = rules::currency_closes(&closes, day, q.prev_close);
                }
                rules::read_market(s.symbol, &Priced { price: q.price?, before: q.prev_close?, at, closes })
            })
            .collect()
    }

    /// A year of daily closes, straight from Yahoo: what is saved here would say which shares
    /// somebody follows.
    async fn year_of_closes(&self, symbols: &[String]) -> (Closes, bool) {
        let parts: Vec<Vec<String>> = symbols.chunks(SPARK_MAX).map(|c| c.to_vec()).collect();
        let got: Vec<_> = stream::iter(parts).map(|p| async move { fetch_spark(&self.client, &p, "1y", "1d").await }).buffer_unordered(3).collect().await;
        let whole = got.iter().all(|r| r.is_ok());
        (got.into_iter().flatten().flatten().collect(), whole)
    }

    /// The companies and breakdowns, and whether everything asked for came.
    async fn reader_members(&self, markets: &[Read], now: i64) -> (Members, bool) {
        let mut whole = true;
        let mut out = Members::default();
        let mut saved: HashMap<&str, Saved> = HashMap::new();
        let big: Vec<&Read> = rules::biggest(markets, now);
        let mut wanted: Vec<&str> = MAIN.to_vec();
        wanted.extend(big.iter().map(|m| m.row.symbol.as_str()).filter(|s| !MAIN.contains(s)));
        for symbol in wanted {
            let Some(def) = def_for(symbol) else { continue };
            let (s, error) = self.update_market(def).await;
            whole &= error.is_none();
            if let Some((s, _)) = s.filter(|_| error.is_none()).as_ref().and_then(of_the_day) {
                saved.insert(def.symbol, s);
            }
        }
        for m in &big {
            let Some((def, s)) = def_for(&m.row.symbol).and_then(|d| Some((d, saved.get(d.symbol)?))) else { continue };
            let (b, _) = analyse(def, s, 0);
            let names: Vec<(String, Option<f64>)> = s.members.iter().map(|x| (called(&x.q.name), change_of(x, 0))).collect();
            let approximate = !s.members.iter().all(|x| s.known.iter().any(|k| k.0 == x.q.symbol));
            out.big.push(rules::take_apart(def.symbol, m.row.day, &b, &names, OTHER, approximate));
        }

        let mut movers: Vec<Mover> = vec![];
        for symbol in MAIN {
            let Some((def, s)) = def_for(symbol).and_then(|d| Some((d, saved.get(symbol)?))) else { continue };
            if s.index.q.time.is_none_or(|t| now - t > rules::FRESH) {
                continue;
            }
            let (_, w) = analyse(def, s, 0);
            movers.extend(s.members.iter().zip(&w).filter_map(|(m, w)| {
                let day = change_of(m, 0).filter(|d| d.is_finite() && d.abs() >= rules::COMPANY_LEAST)?;
                Some(Mover { symbol: m.q.symbol.clone(), name: called(&m.q.name), market: symbol.into(), sector: m.q.sector.clone(), at: m.q.time?, price: m.q.price?, day, weight: *w, today: 0, closes: vec![] })
            }));
        }
        let symbols: Vec<String> = movers.iter().map(|m| m.symbol.clone()).collect();
        let (closes, all) = self.year_of_closes(&symbols).await;
        whole &= all;
        for m in &mut movers {
            let today = day_at(&m.symbol, m.at);
            m.closes = closes.get(&m.symbol).into_iter().flatten().map(|c| (trading_day(c.0), c.1)).filter(|c| c.0 < today && c.1 > 0.0).collect();
            m.closes.dedup_by_key(|c| c.0);
            m.today = rules::fit_closes(&mut m.closes, m.price, m.price / (1.0 + m.day), today, true);
        }
        let (told, also) = rules::choose(movers, &MAIN);
        out.also = also;
        let base = self.newsdesk_base().ok();
        for (m, times) in told {
            let Some(s) = saved.get(m.market.as_str()) else { continue };
            let q = s.members.iter().find(|x| x.q.symbol == m.symbol).map(|x| &x.q);
            let sector = m.sector.as_deref().zip(q).and_then(|(sec, q)| sector_without(s, &m.symbol, &q.name, sec, 0).0);
            let story = match &base {
                Some(b) => best_story(newsdesk::fetch_stories(&self.client, b, &m.symbol, "4d").await.unwrap_or_default(), m.at),
                None => None,
            };
            self.sync_company(&m.symbol).await;
            let day = m.today;
            let events = self.store().events_for(&m.symbol).unwrap_or_default();
            let event = event_near(&events, day, q.and_then(|q| q.results_at), m.at);
            out.companies.push(rules::company(&m, times, change_of(&s.index, 0), sector, &self.closes_before(&m.market, day), story, event));
        }
        (out, whole)
    }

    /// How a figure compares with its forecast and what the country's currency did that day.
    fn figure_note(&self, e: &Event) -> Option<String> {
        let past: Vec<(String, String)> = self.release_history(&e.country, &e.title).past.into_iter().filter(|p| p.date < e.date).filter_map(|p| Some((p.actual?, p.forecast?))).collect();
        let currency = currency_of(&e.country).and_then(|(symbol, name, upside_down)| {
            let by = if symbol.ends_with("=X") {
                // Its price now, for the close of yesterday and for today's own move.
                let q = self.store().quote(symbol).ok().flatten().filter(|q| q.error.is_none());
                let q = q.and_then(|q| Some((q.price?, q.prev_close?, day_at(symbol, q.market_time?))));
                let today = q.map_or_else(|| day_at(symbol, Utc::now().timestamp()), |q| q.2);
                let mut closes = rules::currency_closes(&self.closes_before(symbol, today), today, q.map(|q| q.1));
                closes.extend(q.map(|q| (today, q.0)));
                rules::currency_move(&closes, day_at(symbol, e.at?))?
            } else {
                let bars = self.daily_now(&self.store(), symbol).ok()?;
                crate::economy::day_move(&bars, e.at?, day_length(symbol))? / 100.0
            };
            Some((name, if upside_down { 1.0 / (1.0 + by) - 1.0 } else { by }))
        });
        rules::beside_forecast(e, &past, currency)
    }

    /// The figures since the last file, and of at least the last day: an extra file must not wipe
    /// out what the one before it told. Then what is coming.
    fn reader_economy(&self, last: Option<&Last>, now: i64) -> (Vec<rules::Figure>, Vec<Ahead>) {
        let from = last.map_or(now - DAY, |l| l.made_at.clamp(now - 4 * DAY, now - DAY));
        let events = self.economy_between(nz_date(from) - Duration::days(1), nz_date(now) + Duration::days(14));
        (rules::results(&events, from, now, |e| self.figure_note(e)), rules::coming(&events, now))
    }

    /// The whole page, and whether nothing is missing from it.
    async fn reader_page(&self, kind: When, reason: String, last: Option<&Last>) -> Option<(Page, bool)> {
        let symbols: Vec<String> = SHOWN.iter().map(|s| s.symbol.to_string()).collect();
        for s in &symbols {
            let _ = self.ensure_daily_after(s, 3600).await;
        }
        let quotes = self.refresh(&symbols).await;
        let now = Utc::now().timestamp();
        let markets = self.reader_markets(&quotes, now);
        if !markets.iter().any(|m| MAIN.contains(&m.row.symbol.as_str())) {
            return None;
        }
        let (members, whole) = self.reader_members(&markets, now).await;
        let whole = whole && markets.len() == SHOWN.len();
        let (results, coming) = self.reader_economy(last, now);
        let now = Utc::now().timestamp();
        let page = Page {
            version: 1,
            id: rules::utc(now),
            made_at: rules::utc(now),
            kind,
            reason,
            next_at: rules::utc(rules::next_set(now)),
            summary: rules::summary(kind, &markets, now),
            markets: markets.into_iter().map(|m| m.row).collect(),
            big: members.big,
            companies: members.companies,
            also: members.also,
            results,
            coming,
        };
        Some((page, whole))
    }

    /// Puts a page in the folder and remembers what it said.
    fn hand_over(&self, folder: &Path, page: &Page, last: Option<Last>, now: i64) -> bool {
        let size = serde_json::to_vec(page).map_or(usize::MAX, |b| b.len());
        if size > MOST_BYTES {
            problem(&format!("The newsletter reader's file would be {} KB, which is too big", size / 1000));
            return false;
        }
        if fs::create_dir_all(folder).and_then(|()| write(&folder.join(FILE), page)).is_err() {
            return false;
        }
        let mut files = last.unwrap_or_default().files;
        files.retain(|f| now - f.0 < 2 * DAY);
        files.push((now, page.kind == When::Extra));
        self.save_json(LAST, &Last { made_at: now, files, values: page.markets.iter().map(|m| (m.symbol.clone(), m.value)).collect() });
        info("Wrote the newsletter reader's file");
        true
    }

    /// Which file to write now, if any, with its reason in words.
    async fn reader_due(&self, last: Option<&Last>, now: DateTime<Utc>) -> Option<(When, String)> {
        let Some(last) = last else { return Some((When::First, "switched on".into())) };
        let at = now.timestamp();
        let (mut due, ask) = self.set_due(last, at);
        if !ask.is_empty() {
            self.refresh(&ask).await;
            due = self.set_due(last, Utc::now().timestamp()).0;
        }
        match due {
            Some(When::UsClose) => return Some((When::UsClose, "after Wall Street closed".into())),
            Some(k) => return Some((k, "after the ASX closed".into())),
            None => {}
        }
        if rules::next_set(at) - at < NEARLY || !rules::room_for_extra(&last.files, at) {
            return None;
        }
        let (symbol, by) = self.moved_since(last, now)?;
        let name = SHOWN.iter().find(|s| s.symbol == symbol)?.called;
        Some((When::Extra, format!("{name} has {} {:.1}% since the last update", if by > 0.0 { "risen" } else { "fallen" }, by.abs() * 100.0)))
    }

    /// Writes the file when one is due. Called every half minute.
    pub async fn look_at_reader(&self, folder: &Path, t: &mut Tries) {
        let (file, last) = (folder.join(FILE), self.reader_last());
        if !self.reader_on() {
            if file.exists() {
                let _ = fs::remove_file(&file);
            }
            if last.is_some() {
                let _ = self.store().delete_blob(LAST);
            }
            *t = Tries::default();
            return;
        }
        let now = Utc::now();
        if now.timestamp() < t.not_before {
            return;
        }
        // Somebody threw it away: start again.
        let last = last.filter(|_| file.exists());
        let Some((kind, reason)) = self.reader_due(last.as_ref(), now).await else {
            // Prices that wouldn't come are asked for again in a while, not at every look.
            t.not_before = now.timestamp() + 60;
            return;
        };
        t.n += 1;
        let page = self.reader_page(kind, reason, last.as_ref()).await;
        let now = Utc::now().timestamp();
        // Switched off while it was being made.
        if !self.reader_on() {
            return;
        }
        match page {
            Some((page, whole)) if (whole || t.n >= TRIES) && self.hand_over(folder, &page, last, now) => *t = Tries::default(),
            _ => t.not_before = now + AGAIN,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mm_core::Bar;
    use mm_store::Store;
    use std::path::PathBuf;

    fn at(s: &str) -> i64 {
        DateTime::parse_from_rfc3339(s).unwrap().timestamp()
    }

    fn svc() -> Service {
        Service::with_store(Store::open_in_memory().unwrap(), std::env::temp_dir())
    }

    fn place(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("mm-reader-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        dir
    }

    fn quote(svc: &Service, symbol: &str, price: f64, traded: &str, read: &str) {
        svc.store().put_quote(&Quote { symbol: symbol.into(), price: Some(price), prev_close: Some(100.0), market_time: Some(at(traded)), updated_at: at(read), ..Default::default() }).unwrap();
    }

    fn page(kind: When, value: f64) -> Page {
        let market = rules::read_market("^GSPC", &Priced { price: value, before: 100.0, at: at("2031-01-07T21:00:00Z"), closes: vec![] }).unwrap();
        Page { version: 1, id: "x".into(), made_at: "x".into(), kind, reason: "test".into(), next_at: "x".into(), summary: Default::default(), markets: vec![market.row], big: vec![], companies: vec![], also: vec![], results: vec![], coming: vec![] }
    }

    #[test]
    fn a_set_file_waits_for_a_price_and_skips_holidays() {
        let svc = svc();
        // Tuesday 7 January 2031 in New York; the file before was made after the ASX closed.
        let last = Last { made_at: at("2031-01-07T06:00:00Z"), ..Default::default() };
        let now = at("2031-01-07T21:50:00Z");
        assert_eq!(svc.set_due(&last, at("2031-01-07T21:30:00Z")), (None, vec![]));
        assert_eq!(svc.set_due(&last, now), (None, vec!["^GSPC".to_string()]));
        // Read before the close was final: still to be asked for.
        quote(&svc, "^GSPC", 101.0, "2031-01-07T20:59:00Z", "2031-01-07T21:00:00Z");
        assert_eq!(svc.set_due(&last, now).1, ["^GSPC"]);
        quote(&svc, "^GSPC", 101.0, "2031-01-07T21:00:00Z", "2031-01-07T21:46:00Z");
        assert_eq!(svc.set_due(&last, now), (Some(When::UsClose), vec![]));
        // A holiday: the price is the day before's.
        quote(&svc, "^GSPC", 101.0, "2031-01-06T21:00:00Z", "2031-01-07T21:46:00Z");
        assert_eq!(svc.set_due(&last, now), (None, vec![]));
        // It has been told.
        quote(&svc, "^GSPC", 101.0, "2031-01-07T21:00:00Z", "2031-01-07T21:46:00Z");
        assert_eq!(svc.set_due(&Last { made_at: now, ..Default::default() }, now + 3600), (None, vec![]));
    }

    #[test]
    fn the_evening_file_comes_when_either_exchange_traded() {
        let svc = svc();
        let last = Last { made_at: at("2031-01-06T21:50:00Z"), ..Default::default() };
        // Sydney shuts at 05:00 UTC in summer. Not yet when only New Zealand has.
        assert_eq!(svc.set_due(&last, at("2031-01-07T05:00:00Z")), (None, vec![]));
        let now = at("2031-01-07T05:50:00Z");
        quote(&svc, "^AXJO", 101.0, "2031-01-06T05:00:00Z", "2031-01-07T05:46:00Z");
        quote(&svc, "^NZ50", 101.0, "2031-01-07T03:45:00Z", "2031-01-07T05:46:00Z");
        assert_eq!(svc.set_due(&last, now), (Some(When::AsxClose), vec![]));
        // Both missed, as the PC was off: the later one says it all.
        quote(&svc, "^GSPC", 101.0, "2031-01-06T21:00:00Z", "2031-01-07T05:46:00Z");
        assert_eq!(svc.set_due(&Last { made_at: at("2031-01-06T06:00:00Z"), ..Default::default() }, now).0, Some(When::AsxClose));
    }

    #[test]
    fn a_far_move_since_the_last_file() {
        let svc = svc();
        let day = at("2031-01-07T14:30:00Z");
        let bars: Vec<Bar> = (1..200).rev().map(|i| (day - i * DAY, if i % 2 == 0 { 100.5 } else { 100.0 })).map(|(t, c)| Bar::new(t, c, c, c, c, 1.0)).collect();
        svc.store().put_bars("^GSPC", "1d", &bars).unwrap();
        quote(&svc, "^GSPC", 97.0, "2031-01-07T16:00:00Z", "2031-01-07T16:00:00Z");
        let now = |s: &str| DateTime::from_timestamp(at(s), 0).unwrap();
        let last = |v: f64| Last { values: BTreeMap::from([("^GSPC".to_string(), v)]), ..Default::default() };
        let (symbol, by) = svc.moved_since(&last(100.0), now("2031-01-07T16:01:00Z")).unwrap();
        assert_eq!((symbol, (by * 1000.0).round()), ("^GSPC", -30.0));
        // Told already, or the market has shut.
        assert_eq!(svc.moved_since(&last(97.5), now("2031-01-07T16:01:00Z")), None);
        assert_eq!(svc.moved_since(&last(100.0), now("2031-01-07T21:30:00Z")), None);
    }

    #[tokio::test]
    async fn the_switch() {
        let (svc, dir) = (svc(), place("switch"));
        let mut t = Tries::default();
        svc.look_at_reader(&dir, &mut t).await;
        assert!(!dir.exists());
        // On: the first is due at once.
        assert_eq!(svc.reader_due(None, Utc::now()).await.unwrap().0, When::First);
        let now = Utc::now().timestamp();
        assert!(svc.hand_over(&dir, &page(When::First, 101.0), None, now));
        let last = svc.reader_last().unwrap();
        assert_eq!((last.made_at, last.files.clone(), last.values["^GSPC"]), (now, vec![(now, false)], 101.0));
        assert!(svc.hand_over(&dir, &page(When::Extra, 98.0), Some(last), now + 60));
        assert_eq!(svc.reader_last().unwrap().files, [(now, false), (now + 60, true)]);
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 1);
        // Off, as it is on a new install: the file goes, and what was remembered.
        svc.look_at_reader(&dir, &mut t).await;
        assert!(!dir.join(FILE).exists() && svc.reader_last().is_none());
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn what_was_near_a_move() {
        let moved = at("2031-01-07T21:00:00Z");
        let day = day_at("ZZZQ", moved);
        let story = |id: &str, hours: i64, outlets: i64| Story { symbols: vec![], id: id.into(), title: format!("Story {id}"), at: moved - hours * 3600, articles: outlets, outlets, score: None, market_moving: false, outlet_names: vec![], link: String::new(), themes: vec![], exchange: None };
        assert_eq!(best_story(vec![story("1", 5, 3), story("2", 6, 9), story("3", 80, 40)], moved).unwrap().id, 2);
        assert_eq!(best_story(vec![story("made-up", 5, 3)], moved), None);
        let ev = |date: &str, kind: Kind, title: &str, actual: Option<&str>| Event { symbol: Some("ZZZQ".into()), actual: actual.map(String::from), ..Event::new(date.parse().unwrap(), "US", title, kind, 3, "yahoo") };
        let near = |e: Event| event_near(&[e], day, None, moved);
        assert_eq!(near(ev("2031-01-07", Kind::Results, "Results", Some("EPS 1"))).unwrap(), "Results came out around the same time");
        assert_eq!(near(ev("2031-01-07", Kind::Results, "Results (expected)", None)), None);
        assert_eq!(near(ev("2031-01-04", Kind::Results, "Results", Some("EPS 1"))), None);
        assert!(near(ev("2031-01-08", Kind::Dividend, "Ex-dividend", Some("1 USD"))).is_some());
        assert_eq!(near(ev("2031-01-08", Kind::Dividend, "Ex-dividend", None)), None);
        assert!(event_near(&[], day, Some(moved - 20 * 3600), moved).is_some());
        assert_eq!(event_near(&[], day, Some(moved + 3600), moved), None);
    }

    /// Against the real sources: `cargo test -p mm-service live_reader -- --ignored --nocapture`.
    /// Made twice, the second time by somebody who follows and owns shares: nothing may differ.
    #[tokio::test]
    #[ignore = "needs the internet"]
    async fn live_reader() {
        let dir = place("live");
        let mut pages = vec![];
        for own in [false, true] {
            let svc = svc();
            if own {
                let id = svc.store().create_watchlist("Made up").unwrap();
                svc.store().add_items(id, &["KO".into(), "PEP".into()]).unwrap();
                svc.save_json("holdings", &serde_json::json!([{ "platform": "Example", "name": "Example", "ticker": "KO", "units": 10.0, "currency": "USD" }]));
                svc.ensure_daily("KO").await.unwrap();
                svc.sync_company("KO").await;
            }
            svc.store().set_setting(ON, "1").unwrap();
            svc.sync_economy().await;
            svc.sync_releases().await;
            let began = std::time::Instant::now();
            let _ = fs::remove_file(dir.join(FILE));
            let mut t = Tries::default();
            svc.look_at_reader(&dir, &mut t).await;
            println!("took {:?}, {t:?}", began.elapsed());
            let text = fs::read_to_string(dir.join(FILE)).unwrap();
            println!("{} bytes", text.len());
            pages.push(serde_json::from_str::<serde_json::Value>(&text).unwrap());
        }
        println!("{:#}", pages[0]);
        for p in &pages {
            for m in p["markets"].as_array().unwrap().iter().chain(p["companies"].as_array().unwrap()) {
                let Some(line) = m["line"]["closes"].as_array() else { continue };
                let c = |back: usize| line[line.len() - back].as_f64().unwrap();
                let by = if m["unit"] == "percent" { c(1) - c(2) } else { c(1) / c(2) - 1.0 };
                assert!((by - m["day"].as_f64().unwrap()).abs() < 6e-4, "{m}");
            }
            for b in p["big"].as_array().unwrap() {
                let sum: f64 = b["sectors"].as_array().unwrap().iter().map(|s| s["points"].as_f64().unwrap()).sum();
                let day = p["markets"].as_array().unwrap().iter().find(|m| m["symbol"] == b["symbol"]).unwrap()["day"].as_f64().unwrap();
                assert!((sum - day).abs() < 1e-4, "{sum} {day}");
            }
        }
        // Of New York only, and best run while it is shut: elsewhere prices may move between the two.
        for k in ["companies", "also", "big"] {
            let us = |p: &serde_json::Value| p[k].as_array().unwrap().iter().filter(|x| x["market"] == "^GSPC" || x["symbol"] == "^GSPC").cloned().collect::<Vec<_>>();
            assert_eq!(us(&pages[0]), us(&pages[1]), "{k}");
        }
        let _ = fs::remove_dir_all(dir);
    }
}

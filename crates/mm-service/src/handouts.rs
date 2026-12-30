//! Prices for other programs on this PC. A program leaves a list of symbols in the folder
//! `%LOCALAPPDATA%\MarketMonitor prices` as `<name>.wanted.json`, and finds the closes of the past
//! year and the newest price of each beside it in `<name>.prices.json`. For a symbol with a day in
//! `since`, all closes from then on are in `<name>.past.json`, which only changes with a new close.
//! Nothing else is read from the list, so a program can't say how many of something somebody has.

use crate::mentioned::not_there;
use crate::Service;
use chrono::{DateTime, NaiveDate, SecondsFormat, Utc};
use mm_core::closes::{closes, is_behind};
use mm_core::hours::day_at;
use mm_core::symbols::is_valid_symbol;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use std::{fs, io};

const WANTED: &str = ".wanted.json";
const PRICES: &str = ".prices.json";
const PAST: &str = ".past.json";
/// How far back the closes go: a year and a month.
const SPAN: i64 = 396 * 86_400;
/// Limits on what another program can ask for.
const MOST_FILES: usize = 8;
const MOST_BYTES: u64 = 100_000;
const MOST: usize = 300;
/// A symbol Yahoo doesn't know is tried again after this long.
const UNKNOWN_EVERY: i64 = 86_400;
/// How often the newest prices are renewed while a market trades, and while it is shut.
const OPEN_EVERY: i64 = 5 * 60;
const SHUT_EVERY: i64 = 3600;
/// The file is written again after this long without a change, so that its reader can tell the
/// prices are being kept up to date.
const SAY_SO_EVERY: i64 = 30 * 60;
/// After Yahoo couldn't be reached.
const RETRY: i64 = 60;
/// Between downloads, to stay welcome at Yahoo.
const PAUSE: Duration = Duration::from_millis(400);
/// While a long list is downloaded, what is there already is handed out this often.
const MEANWHILE: Duration = Duration::from_secs(3);

#[derive(Deserialize)]
struct Wanted {
    symbols: Vec<String>,
    /// From which day on all closes are needed, for those of the symbols where a year is too short.
    #[serde(default)]
    since: BTreeMap<String, String>,
}

/// What one program asks for.
#[derive(Debug, PartialEq)]
struct List {
    folder: PathBuf,
    name: String,
    symbols: Vec<String>,
    /// In the order of the symbols, with the days as text.
    since: Vec<(String, String)>,
}

impl List {
    fn file(&self, what: &str) -> PathBuf {
        self.folder.join(format!("{}{what}", self.name))
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct Last {
    at: String,
    price: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct Price {
    symbol: String,
    /// As Yahoo has it, so pence are GBp.
    currency: String,
    /// By the date on its own exchange, and only of days that are over.
    closes: BTreeMap<String, f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    last: Option<Last>,
}

/// What a file holds, apart from when it was saved.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
struct Answer {
    prices: Vec<Price>,
    /// What Yahoo doesn't have.
    unknown: Vec<String>,
}

#[derive(Serialize, Deserialize)]
struct File {
    app: String,
    saved: DateTime<Utc>,
    #[serde(flatten)]
    answer: Answer,
}

#[derive(Serialize)]
struct PastFile<'a> {
    app: &'a str,
    saved: DateTime<Utc>,
    /// By symbol, and then by the date on its own exchange.
    closes: BTreeMap<&'a str, BTreeMap<String, f64>>,
}

/// What a file with closes of earlier years was made from: each symbol, the day that it starts at,
/// and when its bars were last downloaded.
type MadeFrom = Vec<(String, String, i64)>;

/// What was handed out so far, between one look at the lists and the next.
#[derive(Default)]
pub struct Handouts {
    written: HashMap<PathBuf, (i64, Answer)>,
    past: HashMap<PathBuf, MadeFrom>,
    not_before: i64,
}

/// Seven digits: all there is in Yahoo's prices, which can come as 62.70000076293945.
fn tidy(price: f64) -> f64 {
    let scale = 10f64.powi(6 - price.log10().floor() as i32);
    (price * scale).round() / scale
}

/// Where the lists are. Nowhere on a PC without a local app data folder.
pub fn folder() -> Option<PathBuf> {
    let base = std::env::var_os("LOCALAPPDATA").filter(|v| !v.is_empty())?;
    Some(Path::new(&base).join("MarketMonitor prices"))
}

/// One list, with each symbol once. `None` when it can't be read, such as while it is written.
fn read_list(folder: &Path, name: &str) -> Option<List> {
    let path = folder.join(format!("{name}{WANTED}"));
    if fs::metadata(&path).ok()?.len() > MOST_BYTES {
        return None;
    }
    let w: Wanted = serde_json::from_slice(&fs::read(path).ok()?).ok()?;
    let mut seen = HashSet::new();
    let symbols: Vec<String> = w.symbols.into_iter().filter(|s| is_valid_symbol(s) && seen.insert(s.clone())).take(MOST).collect();
    let day = |s: &String| w.since.get(s)?.parse::<NaiveDate>().ok().map(|d| d.to_string());
    let since = symbols.iter().filter_map(|s| Some((s.clone(), day(s)?))).collect();
    Some(List { folder: folder.into(), name: name.into(), symbols, since })
}

/// The lists in the folder.
fn lists(folder: &Path) -> Vec<List> {
    let Ok(dir) = fs::read_dir(folder) else { return vec![] };
    let mut names: Vec<String> = dir.flatten().filter_map(|f| Some(f.file_name().to_str()?.strip_suffix(WANTED)?.to_string())).collect();
    names.sort();
    names.truncate(MOST_FILES);
    names.iter().filter_map(|n| read_list(folder, n)).collect()
}

/// What a file says, and when it was saved.
fn read_back(path: &Path) -> Option<(i64, Answer)> {
    let f: File = serde_json::from_slice(&fs::read(path).ok()?).ok()?;
    Some((f.saved.timestamp(), f.answer))
}

const APP: &str = "MarketMonitor";
fn saved_at(now: i64) -> DateTime<Utc> {
    DateTime::from_timestamp(now, 0).unwrap_or_default()
}

/// Written beside its place and then swapped in, so a reader never sees half of a file.
pub(crate) fn write(path: &Path, file: &impl Serialize) -> io::Result<()> {
    let tmp = path.with_extension("json.tmp");
    fs::write(&tmp, serde_json::to_vec(file)?)?;
    fs::rename(&tmp, path)
}

impl Service {
    /// What is saved about the symbols, and whether Yahoo could lately be reached for them. One that
    /// is still to be downloaded is in neither list.
    fn answer(&self, symbols: &[String], now: i64) -> (Answer, bool) {
        let s = self.store();
        let mut out = Answer::default();
        let mut lately = symbols.is_empty();
        for symbol in symbols {
            let Some((read_at, whole)) = s.fetched(symbol, "1d").ok().flatten() else { continue };
            let quote = s.quote(symbol).ok().flatten();
            lately |= quote.as_ref().is_some_and(|q| q.error.is_none() && now - q.updated_at < 2 * SHUT_EVERY);
            let currency = quote.as_ref().and_then(|q| q.currency.clone());
            let bars = s.bars(symbol, "1d", Some(now - SPAN)).unwrap_or_default();
            let closes: BTreeMap<_, _> = closes(symbol, &bars, now - SPAN, read_at).into_iter().map(|(day, c)| (day, tidy(c))).collect();
            let last = quote.and_then(|q| {
                let at = DateTime::from_timestamp(q.market_time?, 0)?.to_rfc3339_opts(SecondsFormat::Secs, true);
                Some(Last { at, price: tidy(q.price.filter(|p| p.is_finite() && *p > 0.0)?) })
            });
            match currency {
                Some(currency) if !closes.is_empty() || last.is_some() => out.prices.push(Price { symbol: symbol.clone(), currency, closes, last }),
                _ if !whole => out.unknown.push(symbol.clone()),
                _ => {}
            }
        }
        (out, lately)
    }

    /// The symbols with a close to download, those never asked for before first.
    fn closes_due(&self, symbols: &[String], now: i64) -> Vec<String> {
        let s = self.store();
        let mut due: Vec<(bool, &String)> = symbols
            .iter()
            .filter_map(|symbol| match s.fetched(symbol, "1d").ok().flatten() {
                None => Some((false, symbol)),
                Some((at, false)) => (now - at >= UNKNOWN_EVERY).then_some((true, symbol)),
                Some((at, true)) => {
                    let newest = s.last_bar_time(symbol, "1d").ok().flatten().map(|t| day_at(symbol, t));
                    is_behind(symbol, at, newest, now).then_some((true, symbol))
                }
            })
            .collect();
        due.sort_by_key(|d| d.0);
        due.into_iter().map(|d| d.1.clone()).collect()
    }

    /// Renews the newest prices that are due. A symbol without its currency can't be handed out at
    /// all, so that one is asked for again sooner.
    async fn renew(&self, symbols: &[String]) {
        let now = Utc::now();
        let bare: Vec<String> = {
            let s = self.store();
            let has_currency = |x: &String| s.quote(x).ok().flatten().is_some_and(|q| q.currency.is_some());
            let is_there = |x: &String| s.fetched(x, "1d").ok().flatten().is_some_and(|f| f.1);
            symbols.iter().filter(|x| is_there(x) && !has_currency(x)).cloned().collect()
        };
        let mut due = self.due(symbols, now, OPEN_EVERY, SHUT_EVERY);
        due.extend(self.due(&bare, now, OPEN_EVERY, OPEN_EVERY));
        due.sort();
        due.dedup();
        self.refresh(&due).await;
    }

    /// All closes of a symbol from a day on, by date. `read_at` is when its bars were downloaded.
    fn past(&self, symbol: &str, since: &str, read_at: i64) -> BTreeMap<String, f64> {
        // A day in Auckland starts when it is still the day before in UTC.
        let from = since.parse::<NaiveDate>().ok().and_then(|d| Some(d.and_hms_opt(0, 0, 0)?.and_utc().timestamp() - 86_400)).unwrap_or(i64::MIN);
        let bars = self.store().bars(symbol, "1d", Some(from)).unwrap_or_default();
        closes(symbol, &bars, from, read_at).into_iter().filter(|(day, _)| day.as_str() >= since).map(|(day, c)| (day, tidy(c))).collect()
    }

    /// Writes the closes of earlier years for a list that asks for them, when some were downloaded
    /// since the last time.
    fn hand_out_past(&self, h: &mut Handouts, list: &List, now: i64) {
        let made: MadeFrom = {
            let s = self.store();
            list.since.iter().filter_map(|(symbol, day)| Some((symbol.clone(), day.clone(), s.fetched(symbol, "1d").ok()??.0))).collect()
        };
        let path = list.file(PAST);
        if made.is_empty() || (h.past.get(&path) == Some(&made) && path.exists()) {
            return;
        }
        let closes = made.iter().map(|(symbol, since, at)| (symbol.as_str(), self.past(symbol, since, *at))).filter(|(_, c)| !c.is_empty()).collect();
        if write(&path, &PastFile { app: APP, saved: saved_at(now), closes }).is_ok() {
            h.past.insert(path, made);
        }
    }

    /// Writes the files whose prices changed. One without a change is only written again now and
    /// then, and not while Yahoo can't be reached: its date says how old the prices are.
    fn hand_out(&self, h: &mut Handouts, lists: &[List], now: i64) {
        for list in lists {
            self.hand_out_past(h, list, now);
            let path = &list.file(PRICES);
            let (answer, lately) = self.answer(&list.symbols, now);
            if let Some((at, was)) = h.written.get(path).cloned().or_else(|| read_back(path)) {
                if was == answer && path.exists() && !(lately && now - at >= SAY_SO_EVERY) {
                    h.written.insert(path.clone(), (at, was));
                    continue;
                }
            }
            // A reader can be holding the file: then it is tried again at the next look.
            if write(path, &File { app: APP.into(), saved: saved_at(now), answer: answer.clone() }).is_ok() {
                h.written.insert(path.clone(), (now, answer));
            }
        }
    }

    /// Answers the lists in the folder, downloading what is missing or old. Called every few
    /// seconds; does nothing without a list.
    pub async fn look_at_lists(&self, folder: &Path, h: &mut Handouts) {
        let lists = lists(folder);
        if lists.is_empty() {
            return;
        }
        let mut seen = HashSet::new();
        let all: Vec<String> = lists.iter().flat_map(|l| &l.symbols).filter(|s| seen.insert(s.as_str())).cloned().collect();
        let now = || Utc::now().timestamp();
        let mut told = Instant::now();
        let due = if now() < h.not_before { vec![] } else { self.closes_due(&all, now()) };
        for symbol in due {
            let got = self.ensure_daily_after(&symbol, 0).await;
            if got.is_err_and(|e| !not_there(&e)) {
                h.not_before = now() + RETRY;
                break;
            }
            self.renew(&[symbol]).await;
            if told.elapsed() >= MEANWHILE {
                self.hand_out(h, &lists, now());
                told = Instant::now();
            }
            tokio::time::sleep(PAUSE).await;
        }
        self.renew(&all).await;
        self.hand_out(h, &lists, now());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mm_core::Bar;
    use mm_store::{Quote, Store};
    use serde_json::{json, Value};

    /// Thursday 21 January 2027, 19:00 in Auckland and 01:00 in New York.
    const NOW: i64 = 1_800_511_200;
    const DAY: i64 = 86_400;

    fn service() -> Service {
        Service::with_store(Store::open_in_memory().unwrap(), std::env::temp_dir())
    }

    /// An empty folder of its own.
    fn place(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("mm-handouts-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn ask(folder: &Path, name: &str, symbols: &[&str]) {
        fs::write(folder.join(format!("{name}.wanted.json")), json!({ "app": "Some program", "symbols": symbols }).to_string()).unwrap();
    }

    fn read(folder: &Path, name: &str) -> Value {
        serde_json::from_slice(&fs::read(folder.join(format!("{name}.prices.json"))).unwrap()).unwrap()
    }

    /// Two closes and a newest price, read an hour ago.
    fn save(svc: &Service, symbol: &str, currency: &str, open: i64, price: f64) {
        let mut s = svc.store();
        let bar = |t: i64, c: f64| Bar::new(t, c, c, c, c, 1.0);
        s.put_bars(symbol, "1d", &[bar(open - DAY, price - 1.0), bar(open, price)]).unwrap();
        s.mark_fetched(symbol, "1d", NOW - 3600, true).unwrap();
        s.put_quote(&Quote { symbol: symbol.into(), currency: Some(currency.into()), price: Some(price + 0.5), market_time: Some(open + 3600), updated_at: NOW - 60, ..Default::default() }).unwrap();
    }

    #[test]
    fn the_file_holds_closes_the_newest_price_and_what_is_unknown() {
        let (svc, dir) = (service(), place("shape"));
        // 10:00 on the 21st in Auckland, and 9:30 on the 20th in New York.
        save(&svc, "ZZKL.NZ", "NZD", 1_800_478_800, 62.70000076293945);
        save(&svc, "ZZZQ", "USD", 1_800_455_400, 50.0);
        svc.store().mark_fetched("QZZX", "1d", NOW - 3600, false).unwrap();
        ask(&dir, "tool", &["ZZKL.NZ", "QZZX", "ZZZQ", "ZZNEW", "ZZZQ", "not a symbol!"]);
        svc.hand_out(&mut Handouts::default(), &lists(&dir), NOW);
        assert_eq!(
            read(&dir, "tool"),
            json!({
                "app": "MarketMonitor",
                "saved": "2027-01-21T06:00:00Z",
                "prices": [
                    { "symbol": "ZZKL.NZ", "currency": "NZD", "closes": { "2027-01-20": 61.7, "2027-01-21": 62.7 }, "last": { "at": "2027-01-20T22:00:00Z", "price": 63.2 } },
                    { "symbol": "ZZZQ", "currency": "USD", "closes": { "2027-01-19": 49.0, "2027-01-20": 50.0 }, "last": { "at": "2027-01-20T15:30:00Z", "price": 50.5 } }
                ],
                "unknown": ["QZZX"]
            })
        );
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn it_is_written_again_for_a_change_and_now_and_then_without_one() {
        let (svc, dir) = (service(), place("again"));
        save(&svc, "ZZZQ", "USD", 1_800_455_400, 50.0);
        ask(&dir, "tool", &["ZZZQ"]);
        let mut h = Handouts::default();
        let saved = |svc: &Service, h: &mut Handouts, now: i64| {
            svc.hand_out(h, &lists(&dir), now);
            read(&dir, "tool")["saved"].as_str().unwrap()[11..16].to_string()
        };
        assert_eq!(saved(&svc, &mut h, NOW), "06:00");
        assert_eq!(saved(&svc, &mut h, NOW + 600), "06:00");
        // The program was closed and opened again.
        assert_eq!(saved(&svc, &mut Handouts::default(), NOW + 900), "06:00");
        assert_eq!(saved(&svc, &mut h, NOW + 1800), "06:30");
        let quote = |price: f64, error: Option<&str>, at: i64| {
            let was = svc.store().quote("ZZZQ").unwrap().unwrap();
            svc.store().put_quote(&Quote { price: Some(price), error: error.map(String::from), updated_at: at, ..was }).unwrap();
        };
        quote(51.0, None, NOW + 2000);
        assert_eq!(saved(&svc, &mut h, NOW + 2400), "06:40");
        // Without a connection the date stays, however often it is looked at.
        quote(51.0, Some("no connection"), NOW + 9000);
        assert_eq!(saved(&svc, &mut h, NOW + 9000), "06:40");
        // Someone threw the file away.
        fs::remove_file(dir.join("tool.prices.json")).unwrap();
        assert_eq!(saved(&svc, &mut h, NOW + 9060), "08:31");
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn only_lists_that_can_be_read_get_an_answer() {
        let dir = place("lists");
        assert!(lists(&dir.join("nowhere")).is_empty());
        ask(&dir, "one", &["ZZZQ", "ZZZQ"]);
        ask(&dir, "two", &[]);
        fs::write(dir.join("half.wanted.json"), "{ \"symbols\": [\"ZZ").unwrap();
        fs::write(dir.join("big.wanted.json"), " ".repeat(MOST_BYTES as usize + 1)).unwrap();
        fs::write(dir.join("other.json"), "{}").unwrap();
        assert_eq!(lists(&dir).into_iter().map(|l| (l.file(PRICES), l.symbols)).collect::<Vec<_>>(), [(dir.join("one.prices.json"), vec!["ZZZQ".to_string()]), (dir.join("two.prices.json"), vec![])]);
        let many: Vec<String> = (0..400).map(|i| format!("ZZ{i}")).collect();
        ask(&dir, "one", &many.iter().map(String::as_str).collect::<Vec<_>>());
        assert_eq!(lists(&dir)[0].symbols.len(), MOST);
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn closes_of_earlier_years_have_a_file_of_their_own() {
        let (svc, dir) = (service(), place("past"));
        // 10:00 in Auckland on Friday 6 January 2017 and on Friday 15 January 2027.
        let days = [1_483_650_000, 1_799_960_400];
        let bars: Vec<Bar> = days.iter().zip([2.11, 3.2]).flat_map(|(t, c)| [Bar::new(t - DAY, c - 0.01, c, c, c - 0.01, 1.0), Bar::new(*t, c, c, c, c, 1.0)]).collect();
        svc.store().put_bars("ZZKL.NZ", "1d", &bars).unwrap();
        svc.store().mark_fetched("ZZKL.NZ", "1d", NOW - 3600, true).unwrap();
        save(&svc, "ZZZQ", "USD", 1_800_455_400, 50.0);
        let ask = |since: Value| fs::write(dir.join("tool.wanted.json"), json!({ "symbols": ["ZZZQ", "ZZKL.NZ", "ZZNEW"], "since": since }).to_string()).unwrap();
        let past = || serde_json::from_slice::<Value>(&fs::read(dir.join("tool.past.json")).unwrap()).unwrap();
        let mut h = Handouts::default();
        ask(json!({}));
        svc.hand_out(&mut h, &lists(&dir), NOW);
        assert!(!dir.join("tool.past.json").exists());
        // Only of what is in the list, from a day that is one, and once it was downloaded.
        ask(json!({ "ZZKL.NZ": "2017-01-06", "ZZNEW": "2017-01-01", "ZZZQ": "soon", "QZZX": "2017-01-01" }));
        svc.hand_out(&mut h, &lists(&dir), NOW);
        let all = json!({ "app": "MarketMonitor", "saved": "2027-01-21T06:00:00Z", "closes": { "ZZKL.NZ": { "2017-01-06": 2.11, "2027-01-14": 3.19, "2027-01-15": 3.2 } } });
        assert_eq!(past(), all);
        // The same is only written again after a download, or when somebody threw it away.
        svc.hand_out(&mut h, &lists(&dir), NOW + 600);
        assert_eq!(past(), all);
        fs::remove_file(dir.join("tool.past.json")).unwrap();
        svc.hand_out(&mut h, &lists(&dir), NOW + 1200);
        assert_eq!(past()["saved"], "2027-01-21T06:20:00Z");
        svc.store().mark_fetched("ZZKL.NZ", "1d", NOW + 1300, true).unwrap();
        svc.hand_out(&mut h, &lists(&dir), NOW + 1800);
        assert_eq!(past()["saved"], "2027-01-21T06:30:00Z");
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn new_symbols_are_downloaded_first_and_the_rest_after_their_close() {
        let svc = service();
        save(&svc, "ZZZQ", "USD", 1_800_455_400, 50.0);
        svc.store().mark_fetched("QZZX", "1d", NOW - 3600, false).unwrap();
        let all: Vec<String> = ["ZZZQ", "QZZX", "ZZNEW"].map(String::from).into();
        assert_eq!(svc.closes_due(&all, NOW), ["ZZNEW"]);
        // A day on New York has shut, and the unknown one is tried again.
        assert_eq!(svc.closes_due(&all, NOW + DAY), ["ZZNEW", "ZZZQ", "QZZX"]);
    }

    /// Against the real Yahoo: `cargo test -p mm-service live_handouts -- --ignored --nocapture`.
    #[tokio::test]
    #[ignore]
    async fn live_handouts() {
        let (svc, dir) = (service(), place("live"));
        ask(&dir, "tool", &["AIR.NZ", "NZDUSD=X", "NZDCNY=X", "VOD.L", "MSFT", "BHP.AX", "ZZZQQ"]);
        let mut h = Handouts::default();
        for look in ["first", "second"] {
            let began = Instant::now();
            svc.look_at_lists(&dir, &mut h).await;
            println!("{look} look: {} ms", began.elapsed().as_millis());
        }
        let f = read(&dir, "tool");
        println!("saved {} unknown {}", f["saved"], f["unknown"]);
        for p in f["prices"].as_array().unwrap() {
            let c = p["closes"].as_object().unwrap();
            println!("{} {} {} closes, newest {:?}, last {}", p["symbol"], p["currency"], c.len(), c.iter().rev().take(2).collect::<Vec<_>>(), p["last"]);
        }
        let _ = fs::remove_dir_all(dir);
    }
}

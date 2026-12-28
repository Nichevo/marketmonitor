//! Which sources work: every function that asks one notes how it went, for the Sources page.

use crate::{Result, SourceError};
use mm_core::upkeep::Seen;
use std::collections::BTreeMap;
use std::future::Future;
use std::sync::{Mutex, MutexGuard};

pub struct Source {
    pub name: &'static str,
    pub what: &'static str,
    /// Asked about one share at a time: "never heard of it" is an answer, not a failure.
    pub by_share: bool,
    /// Another program on this PC, which may well be switched off.
    pub local: bool,
    /// How many days old its figures may be before that matters: news of it is worth no line sooner.
    pub good_for: i64,
}

const fn source(name: &'static str, what: &'static str, by_share: bool, local: bool) -> Source {
    Source { name, what, by_share, local, good_for: 1 }
}

impl Source {
    /// Its figures change seldom, so they stay good for this many days.
    const fn good_for(self, days: i64) -> Self {
        Self { good_for: days, ..self }
    }
}

pub const YAHOO_PRICES: Source = source("Yahoo prices", "Prices and history of shares, indexes, currencies and commodities", true, false);
pub const YAHOO_COMPANIES: Source = source("Yahoo companies", "Details, accounts, results dates, analysts, insiders, options", true, false).good_for(3);
pub const YAHOO_MARKETS: Source = source("Yahoo markets", "Members of indexes, sectors, and private companies", true, false).good_for(7);
pub const YAHOO_CALENDAR: Source = source("Yahoo calendar", "Results of economic releases", false, false);
pub const FOREXFACTORY: Source = source("ForexFactory", "Forecasts for economic releases", false, false);
pub const INTEREST: Source = source("interest.co.nz", "New Zealand releases with their results", false, false);
pub const HOLIDAYS: Source = source("Nager.Date", "Public holidays", false, false).good_for(60);
pub const FRED: Source = source("FRED", "Economy figures, where Worldmodel has none", false, false).good_for(3);
pub const IMF: Source = source("IMF", "The outlook for the next years", false, false).good_for(60);
pub const SEC: Source = source("SEC", "US companies' accounts, reports and announcements", true, false);
pub const HOUSE: Source = source("US House", "Share trades of members of the House", true, false).good_for(7);
pub const SENATE: Source = source("US Senate", "Share trades of senators", true, false).good_for(7);
pub const NZX: Source = source("NZX", "Announcements by New Zealand companies", false, false);
pub const ASX: Source = source("ASX", "Announcements and annual reports of Australian companies", true, false);
pub const ASIC: Source = source("ASIC", "How much of each Australian share is sold short", false, false).good_for(5);
pub const CFTC: Source = source("CFTC", "Who holds the bets in US futures: funds, hedge funds, banks, small traders", false, false).good_for(8);
pub const WEBSITES: Source = source("Company websites", "Annual reports of New Zealand companies", true, false).good_for(60);
pub const LISTS: Source = source("GitHub lists", "Members of the S&P 500 and of Congress", false, false).good_for(60);
pub const VERSIONS: Source = source("GitHub versions", "New versions of MarketMonitor", false, false).good_for(7);
pub const SIMPLICITY: Source = source("Simplicity", "Unit prices of its funds", false, false).good_for(3);
pub const NEWSDESK: Source = source("Newsdesk", "News stories", true, true);
pub const WORLDMODEL: Source = source("Worldmodel", "Economy figures and central banks", true, true);
pub const OLLAMA: Source = source("Ollama", "The model that reads company reports", true, true);

pub const ALL: [&Source; 23] = [
    &YAHOO_PRICES, &YAHOO_COMPANIES, &YAHOO_MARKETS, &YAHOO_CALENDAR, &FOREXFACTORY, &INTEREST, &HOLIDAYS, &FRED, &IMF, &SEC, &HOUSE, &SENATE, &NZX, &ASX, &ASIC, &CFTC, &WEBSITES, &LISTS, &VERSIONS, &SIMPLICITY, &NEWSDESK,
    &WORLDMODEL, &OLLAMA,
];

static TALLY: Mutex<BTreeMap<&'static str, Seen>> = Mutex::new(BTreeMap::new());

fn tally() -> MutexGuard<'static, BTreeMap<&'static str, Seen>> {
    TALLY.lock().unwrap_or_else(|e| e.into_inner())
}

/// How every source asked so far is doing, by name.
pub fn seen() -> BTreeMap<&'static str, Seen> {
    tally().clone()
}

/// Puts back what was known when the app last closed; anything seen since then counts for more.
pub fn recall(saved: BTreeMap<String, Seen>) {
    let mut t = tally();
    for s in ALL {
        if let Some(x) = saved.get(s.name) {
            t.entry(s.name).or_insert_with(|| x.clone());
        }
    }
}

/// Asks a source, and notes whether that worked.
pub(crate) async fn noted<T>(from: &Source, ask: impl Future<Output = Result<T>>) -> Result<T> {
    let got = ask.await;
    let now = chrono::Utc::now().timestamp();
    match verdict(from, got.as_ref().err()) {
        Some(None) => tally().entry(from_all(from)).or_default().worked(now),
        Some(Some(why)) => tally().entry(from_all(from)).or_default().failed(now, why),
        None => {}
    }
    got
}

fn from_all(s: &Source) -> &'static str {
    ALL.iter().find(|x| x.name == s.name).map_or("", |x| x.name)
}

/// `None`: it was never asked. `Some(None)`: it works. Otherwise what is wrong.
fn verdict(from: &Source, err: Option<&SourceError>) -> Option<Option<String>> {
    match err {
        None | Some(SourceError::NoData(_)) => Some(None),
        Some(SourceError::BadSymbol(_)) => None,
        Some(e) if from.by_share && e.is_final() => Some(None),
        Some(e) => Some(Some(words(e))),
    }
}

/// An error in plain words. Never with the address asked: that can hold a key.
fn words(e: &SourceError) -> String {
    match e {
        SourceError::Network(e) if e.is_timeout() => "no answer in time".into(),
        SourceError::Network(e) if e.is_connect() => "could not be reached".into(),
        SourceError::Network(_) => "the connection broke off".into(),
        SourceError::Status { status: 429, .. } => "it says it was asked too often (429)".into(),
        SourceError::Status { status: s @ (401 | 403), .. } => format!("it refused ({s})"),
        SourceError::Status { status: s @ 500.., .. } => format!("trouble at its end ({s})"),
        SourceError::Status { status, .. } => format!("it answered {status}"),
        SourceError::Parse(t) => format!("its answer could not be read: {}", t.chars().take(120).collect::<String>()),
        e => e.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_unknown_share_is_an_answer() {
        let gone = SourceError::Status { source_name: "x", status: 404 };
        assert_eq!(verdict(&SEC, Some(&gone)), Some(None));
        assert_eq!(verdict(&FRED, Some(&gone)), Some(Some("it answered 404".into())));
        assert_eq!(verdict(&FRED, Some(&SourceError::NoData("ZZZ".into()))), Some(None));
        assert_eq!(verdict(&SEC, Some(&SourceError::BadSymbol("..".into()))), None);
        assert_eq!(verdict(&SEC, Some(&SourceError::Status { source_name: "x", status: 429 })).unwrap().unwrap(), "it says it was asked too often (429)");
        assert!(verdict(&SEC, Some(&SourceError::Parse("expected value".into()))).unwrap().unwrap().contains("could not be read"));
    }

    #[tokio::test]
    async fn asking_leaves_a_note() {
        // Nothing listens there, and the address has a key in it.
        let client = crate::client();
        let r = noted(&FRED, async { Ok(client.get("http://127.0.0.1:9/x?api_key=SECRET").send().await?.text().await?) }).await;
        assert!(r.is_err());
        let s = seen()["FRED"].clone();
        assert_eq!((s.fails, s.last_ok), (1, None));
        assert!(!s.why.unwrap().contains("SECRET"));
        // What is known now stays; the rest is recalled.
        let old = Seen { last_ok: Some(5), ..Default::default() };
        recall([("FRED".to_string(), old.clone()), ("ASX".to_string(), old.clone()), ("Gone".to_string(), old.clone())].into());
        assert_eq!((seen()["FRED"].fails, seen()["ASX"].last_ok, seen().contains_key("Gone")), (1, Some(5), false));
        noted(&FRED, async { Ok(1) }).await.unwrap();
        assert_eq!(seen()["FRED"].fails, 0);
    }

    #[test]
    fn every_source_has_its_own_name() {
        let names: std::collections::BTreeSet<_> = ALL.iter().map(|s| s.name).collect();
        assert_eq!(names.len(), ALL.len());
    }
}

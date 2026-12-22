//! What the ticker shows and in which order: share market indexes mixed in among the watched
//! companies, mostly the ones whose market is trading.

use crate::hours::{exchange_of, is_open};
use chrono::{DateTime, Utc};
use serde::Serialize;

/// Which share market indexes the ticker shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Indexes {
    /// Trading ones every few companies; the main closed ones once each.
    Mostly,
    /// Trading ones only.
    Open,
    /// Every one of them.
    All,
    None,
}

impl Indexes {
    pub fn parse(s: &str) -> Self {
        match s {
            "open" => Self::Open,
            "all" => Self::All,
            "none" => Self::None,
            _ => Self::Mostly,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct TapeItem {
    pub symbol: String,
    /// For an index: whether its market is trading now. Nothing for the rest.
    pub open: Option<bool>,
}

/// An index that could go in the ticker.
#[derive(Debug, Clone)]
pub struct Index {
    pub symbol: String,
    pub open: bool,
    /// Still shown (once) when closed, in the "mostly" choice.
    pub main: bool,
}

/// How many companies go by between two indexes.
const GAP: usize = 4;

/// A price older than this while the exchange should be open means a public holiday (free
/// index prices run up to 20 minutes late).
const STALE_SECS: i64 = 3600;

/// Whether a market is really trading: inside its hours, and its last price is recent.
pub fn trading(symbol: &str, last_trade: Option<i64>, now: DateTime<Utc>) -> bool {
    is_open(&exchange_of(symbol), now) && last_trade.is_none_or(|t| now.timestamp() - t <= STALE_SECS)
}

/// Spreads `extra` evenly through `base`, keeping both in order.
fn weave(base: Vec<TapeItem>, extra: Vec<TapeItem>) -> Vec<TapeItem> {
    let (n, m) = (base.len(), extra.len());
    let mut out = Vec::with_capacity(n + m);
    let mut extra = extra.into_iter();
    let mut j = 0;
    for (i, b) in base.into_iter().enumerate() {
        out.push(b);
        while j < m && (2 * j + 1) * n <= 2 * m * (i + 1) {
            out.extend(extra.next());
            j += 1;
        }
    }
    out.extend(extra);
    out
}

/// The ticker's items in order. `other` is currencies, rates, commodities and crypto, once each.
pub fn order(watched: &[String], indexes: &[Index], other: &[String], show: Indexes) -> Vec<TapeItem> {
    let item = |i: &Index| TapeItem { symbol: i.symbol.clone(), open: Some(i.open) };
    let plain = |s: &String| TapeItem { symbol: s.clone(), open: None };
    let open: Vec<TapeItem> = if show == Indexes::None { vec![] } else { indexes.iter().filter(|i| i.open).map(item).collect() };
    let closed: Vec<TapeItem> = indexes.iter().filter(|i| !i.open && (show == Indexes::All || (show == Indexes::Mostly && i.main))).map(item).collect();
    let taken = |s: &String| other.contains(s) || open.iter().chain(&closed).any(|i| i.symbol == *s);
    let companies: Vec<TapeItem> = watched.iter().filter(|s| !taken(s)).map(plain).collect();
    // Trading indexes take turns every few companies, each at least once.
    let turns = if open.is_empty() { 0 } else { open.len().max(companies.len().div_ceil(GAP)) };
    let open: Vec<TapeItem> = open.iter().cycle().take(turns).cloned().collect();
    let once = weave(other.iter().map(plain).collect(), closed);
    weave(weave(companies, open), once)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(s: &str) -> DateTime<Utc> {
        DateTime::parse_from_rfc3339(s).unwrap().with_timezone(&Utc)
    }
    fn names(n: usize) -> Vec<String> {
        (1..=n).map(|i| format!("DEMO{i}")).collect()
    }
    fn ix(symbol: &str, open: bool, main: bool) -> Index {
        Index { symbol: symbol.into(), open, main }
    }
    fn syms(v: &[TapeItem]) -> Vec<&str> {
        v.iter().map(|i| i.symbol.as_str()).collect()
    }

    #[test]
    fn open_indexes_take_turns_between_companies() {
        let v = order(&names(12), &[ix("^A", true, true), ix("^B", true, false), ix("^C", false, false)], &[], Indexes::Mostly);
        assert_eq!(syms(&v), ["DEMO1", "DEMO2", "^A", "DEMO3", "DEMO4", "DEMO5", "DEMO6", "^B", "DEMO7", "DEMO8", "DEMO9", "DEMO10", "^A", "DEMO11", "DEMO12"]);
        assert_eq!(v[2].open, Some(true));
        assert_eq!(v[0].open, None);
    }

    #[test]
    fn closed_indexes_follow_the_choice() {
        let list = [ix("^A", true, true), ix("^B", false, true), ix("^C", false, false)];
        let count = |show, s: &str| order(&names(20), &list, &[], show).iter().filter(|i| i.symbol == s).count();
        assert_eq!((count(Indexes::Mostly, "^A"), count(Indexes::Mostly, "^B"), count(Indexes::Mostly, "^C")), (5, 1, 0));
        assert_eq!((count(Indexes::Open, "^A"), count(Indexes::Open, "^B"), count(Indexes::Open, "^C")), (5, 0, 0));
        assert_eq!((count(Indexes::All, "^A"), count(Indexes::All, "^B"), count(Indexes::All, "^C")), (5, 1, 1));
        assert_eq!((count(Indexes::None, "^A"), count(Indexes::None, "^B")), (0, 0));
    }

    #[test]
    fn nothing_is_lost_or_doubled() {
        // Watched symbols that are also an index or a currency appear in one place only.
        let mut watched = names(3);
        watched.extend(["^A".to_string(), "^Z".to_string(), "GC=F".to_string()]);
        let v = order(&watched, &[ix("^A", false, true), ix("^Z", false, false)], &["GC=F".into(), "NZDUSD=X".into()], Indexes::Mostly);
        let mut s = syms(&v);
        s.sort();
        assert_eq!(s, ["DEMO1", "DEMO2", "DEMO3", "GC=F", "NZDUSD=X", "^A", "^Z"]);
        // More indexes than companies, and no companies at all: every one still shows.
        let many: Vec<Index> = (0..9).map(|i| ix(&format!("^{i}"), true, false)).collect();
        assert_eq!(order(&names(2), &many, &[], Indexes::Open).len(), 11);
        assert_eq!(order(&[], &many, &names(4), Indexes::Mostly).len(), 13);
        assert!(order(&[], &[], &[], Indexes::All).is_empty());
    }

    #[test]
    fn a_holiday_is_not_trading() {
        // 10:30 in New York on a Wednesday.
        let now = at("2026-12-23T15:30:00Z");
        assert!(trading("^GSPC", Some(now.timestamp() - 1200), now));
        assert!(trading("^GSPC", None, now));
        assert!(!trading("^GSPC", Some(now.timestamp() - 18 * 3600), now));
        assert!(!trading("^NZ50", Some(now.timestamp()), now));
    }
}

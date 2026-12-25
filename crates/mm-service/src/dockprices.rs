//! The chosen prices Window Dock keeps on screen: which ones, and how each reads there. Only
//! quotes already saved are used; [`Service::quote_symbols`] keeps the chosen ones among those
//! fetched.

use crate::defaults::{benchmark_for, MACRO, MARKETS};
use crate::Service;
use anyhow::{anyhow, Result};
use chrono::{DateTime, Local, TimeZone, Utc};
use mm_core::hours::{day_at, day_start, exchange_of, is_open, Kind};
use mm_core::tape::trading;
use mm_store::Quote;
use serde::Serialize;

/// Shown until others are chosen.
pub const DEFAULT: &str = "^NZ50,^AXJO,^GSPC,^IXIC";
/// Settings: the chosen symbols in order, with commas, and "0" for none shown at all.
pub const CHOSEN: &str = "dock_prices";
pub const ON: &str = "dock_prices_on";
pub const MOST: usize = 6;
/// The bar is narrow.
const LABEL: usize = 4;
/// After this long into a trading day without a price from it, the market must be shut (a holiday).
const LATE_SECS: i64 = 1800;

/// One price as the dock's file has it.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Number {
    pub label: String,
    pub name: String,
    pub value: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub level: Option<&'static str>,
    pub detail: String,
}

/// Short names for the markets and the macro board.
const SHORT: &[(&str, &str)] = &[
    ("^NZ50", "NZ50"), ("^AXJO", "ASX"), ("^N225", "NIKK"), ("^HSI", "HSI"), ("^TWII", "TWSE"), ("^KS11", "KOSP"),
    ("000300.SS", "CSI"), ("^NSEI", "NIFT"), ("^FTSE", "FTSE"), ("^GDAXI", "DAX"), ("^STOXX50E", "EU50"),
    ("^GSPC", "S&P"), ("^IXIC", "NDQ"), ("^DJI", "DOW"), ("^SOX", "SOX"), ("^RUT", "RUT"), ("ES=F", "S&PF"),
    ("NQ=F", "NDQF"), ("^VIX", "VIX"), ("NZDUSD=X", "NZD"), ("NZDAUD=X", "NZAU"), ("AUDUSD=X", "AUD"),
    ("NZDEUR=X", "NZEU"), ("NZDGBP=X", "NZGB"), ("NZDCNY=X", "NZCN"), ("EURUSD=X", "EUR"), ("JPY=X", "JPY"),
    ("DX-Y.NYB", "USD"), ("^FVX", "US5Y"), ("^TNX", "US10"), ("^TYX", "US30"), ("^IRX", "US3M"), ("GC=F", "GOLD"),
    ("SI=F", "SILV"), ("BZ=F", "BRNT"), ("CL=F", "WTI"), ("NG=F", "GAS"), ("HG=F", "COPR"), ("ALI=F", "ALUM"),
    ("DC=F", "MILK"), ("BTC-USD", "BTC"), ("ETH-USD", "ETH"),
];

/// Reads the saved choice: each symbol once, no more than fit.
fn chosen(saved: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for s in saved.split(',').map(str::trim).filter(|s| !s.is_empty()) {
        if out.len() < MOST && !out.iter().any(|x| x == s) {
            out.push(s.to_string());
        }
    }
    out
}

/// A label no other one has: the ticker without its ending, or the short name of a market.
fn label(symbol: &str, taken: &[String]) -> String {
    let short = SHORT.iter().find(|(s, _)| *s == symbol).map(|(_, l)| l.to_string());
    let (bare, ending) = symbol.trim_start_matches('^').rsplit_once(['.', '=']).unwrap_or((symbol.trim_start_matches('^'), ""));
    let base: Vec<char> = short.unwrap_or_else(|| bare.chars().filter(|c| c.is_alphanumeric()).collect::<String>().to_uppercase()).chars().collect();
    let cut = |n: usize| base.iter().take(n).collect::<String>();
    // Told apart by the exchange if that is what differs (FPHN, FPHA), or else by a number.
    let with = |c: char| format!("{}{c}", cut(LABEL - 1));
    let mut ways = vec![cut(LABEL)];
    ways.extend(ending.chars().next().map(with));
    ways.extend(('2'..='9').map(with));
    ways.iter().find(|w| !w.is_empty() && !taken.contains(w)).cloned().unwrap_or_default()
}

/// Today's change: one decimal, none from 10% up. With its colour, unless it rounds to nothing.
fn change_text(pct: f64) -> (String, Option<&'static str>) {
    let tenths = (pct.abs() * 10.0).round() / 10.0;
    if tenths == 0.0 {
        return ("0.0%".into(), None);
    }
    let (sign, level) = if pct > 0.0 { ('+', "up") } else { ('-', "down") };
    (if tenths >= 10.0 { format!("{sign}{:.0}%", pct.abs().round()) } else { format!("{sign}{tenths:.1}%") }, Some(level))
}

/// With commas between the thousands, and `d` decimals.
fn money(x: f64, d: usize) -> String {
    let s = format!("{:.d$}", x.abs());
    let (whole, rest) = s.split_at(s.find('.').unwrap_or(s.len()));
    let mut out = String::new();
    for (i, c) in whole.chars().enumerate() {
        if i > 0 && (whole.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    format!("{}{out}{rest}", if x < 0.0 { "-" } else { "" })
}

/// Whether the market is shut. A share can go hours without a trade, so its index (whose last
/// price is from `index`) also tells whether this is a trading day.
fn shut(symbol: &str, last: i64, index: Option<i64>, now: DateTime<Utc>) -> bool {
    let (ex, t) = (exchange_of(symbol), now.timestamp());
    if ex.kind != Kind::Shares {
        return !trading(symbol, Some(last), now);
    }
    let today = |x: i64| day_at(symbol, x) == day_at(symbol, t);
    !is_open(&ex, now) || !(today(last) || index.is_some_and(today) || t - day_start(symbol, t) < LATE_SECS)
}

/// How a quote reads on the dock, with times where `zone` is; nothing without a price.
fn number<Z: TimeZone>(q: &Quote, index: Option<i64>, taken: &[String], now: DateTime<Utc>, zone: &Z) -> Option<Number>
where
    Z::Offset: std::fmt::Display,
{
    let p = q.price?;
    let fixed = MARKETS.iter().chain(MACRO).find(|f| f.symbol == q.symbol);
    let name = fixed.map(|f| f.label.to_string()).or_else(|| q.name.clone()).unwrap_or_else(|| q.symbol.clone());
    let decimals = match p.abs() {
        a if a >= 1.0 => 2,
        a if a >= 0.1 => 4,
        _ => 5,
    };
    // Points, rates and yields aren't money.
    let plain = q.symbol.starts_with('^') || q.symbol.ends_with("=X") || ["000300.SS", "DX-Y.NYB"].contains(&q.symbol.as_str());
    let mut detail = money(p, decimals);
    if let Some(c) = q.currency.as_ref().filter(|c| !plain && !c.is_empty()) {
        detail += &format!(" {c}");
    }
    let today = q.market_time.is_none_or(|t| day_at(&q.symbol, t) == day_at(&q.symbol, now.timestamp()));
    let when = if today { "today" } else { "that day" };
    let (value, level) = match (q.change_pct(), q.prev_close) {
        (Some(c), Some(was)) => {
            let by = money((p - was).abs(), decimals);
            detail += &if by.chars().any(|c| c.is_ascii_digit() && c != '0') { format!(", {} {by} {when}", if p > was { "up" } else { "down" }) } else { format!(", unchanged {when}") };
            change_text(c)
        }
        // The same mark as on MarketMonitor's own screens.
        _ => ("—".into(), None),
    };
    if let Some(t) = q.market_time {
        let (at, here) = (zone.timestamp_opt(t, 0).single()?, now.with_timezone(zone));
        let days = (here.date_naive() - at.date_naive()).num_days();
        let at = at.format(match days {
            0 => "%H:%M",
            1..=6 => "%a %H:%M",
            _ => "%-d %b %Y",
        });
        if q.stopped.is_some() {
            detail += &format!("\nNo longer trades, price from {at}");
        } else if shut(&q.symbol, t, index, now) {
            detail += &format!("\nMarket closed, price from {at}");
        } else if !today {
            detail += &format!("\nNo trade yet today, price from {at}");
        }
    }
    Some(Number { label: label(&q.symbol, taken), name, value, level, detail })
}

impl Service {
    /// The symbols chosen for the dock, in order, whether or not it is on.
    pub fn dock_chosen(&self) -> Vec<String> {
        chosen(self.store().setting(CHOSEN).ok().flatten().as_deref().unwrap_or(DEFAULT))
    }

    fn dock_on(&self) -> bool {
        self.store().setting(ON).ok().flatten().as_deref() != Some("0")
    }

    /// Puts a symbol on the dock or takes it off. Returns it in words.
    pub fn dock_show(&self, symbol: &str, on: bool) -> Result<String> {
        let symbol = symbol.trim();
        if symbol.is_empty() || symbol.contains(',') {
            return Err(anyhow!("{symbol} isn't a symbol"));
        }
        let mut list = self.dock_chosen();
        list.retain(|s| s != symbol);
        if on {
            if list.len() >= MOST {
                return Err(anyhow!("Window Dock has room for {MOST}. Take one off first: right-click it, or in Settings (F9)"));
            }
            list.push(symbol.to_string());
        }
        self.store().set_setting(CHOSEN, &list.join(","))?;
        Ok(match (on, self.dock_on()) {
            (true, true) => format!("{symbol} shows on Window Dock"),
            (true, false) => format!("{symbol} is chosen for Window Dock, but its prices are turned off in Settings (F9)"),
            _ => format!("{symbol} is off Window Dock"),
        })
    }

    /// Everything to keep fresh quotes for: the usual ones, and those on the dock. Only their
    /// quotes: being on the dock is no reason to download a history.
    pub fn quote_symbols(&self) -> Result<Vec<String>> {
        let mut out = self.all_symbols()?;
        if self.dock_on() {
            for s in self.dock_chosen() {
                if !out.contains(&s) {
                    out.push(s);
                }
            }
        }
        Ok(out)
    }

    /// What the dock shows now, from the quotes saved.
    pub fn dock_numbers(&self, now: DateTime<Utc>) -> Vec<Number> {
        if !self.dock_on() {
            return Vec::new();
        }
        let list = self.dock_chosen();
        let store = self.store();
        let quote = |s: &str| store.quote(s).ok().flatten();
        let (mut out, mut taken) = (Vec::new(), Vec::new());
        for s in &list {
            let index = quote(benchmark_for(s)).and_then(|q| q.market_time);
            if let Some(n) = quote(s).and_then(|q| number(&q, index, &taken, now, &Local)) {
                taken.push(n.label.clone());
                out.push(n);
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono_tz::Pacific::Auckland;
    use mm_core::stopped::Stopped;
    use mm_store::Store;

    fn at(s: &str) -> DateTime<Utc> {
        DateTime::parse_from_rfc3339(s).unwrap().with_timezone(&Utc)
    }

    fn q(symbol: &str, price: f64, was: f64, time: &str) -> Quote {
        Quote { symbol: symbol.into(), name: Some("Example Company".into()), currency: Some("USD".into()), price: Some(price), prev_close: Some(was), market_time: Some(at(time).timestamp()), ..Default::default() }
    }

    fn read(q: &Quote, now: &str) -> Number {
        number(q, None, &[], at(now), &Auckland).unwrap()
    }

    #[test]
    fn a_change_reads_short() {
        let t = |x| change_text(x);
        assert_eq!(t(1.24), ("+1.2%".into(), Some("up")));
        assert_eq!(t(-0.4), ("-0.4%".into(), Some("down")));
        assert_eq!([t(0.04), t(-0.04), t(0.0)], [("0.0%".to_string(), None), ("0.0%".to_string(), None), ("0.0%".to_string(), None)]);
        assert_eq!([t(9.94).0, t(9.96).0, t(12.4).0, t(-123.6).0], ["+9.9%", "+10%", "+12%", "-124%"]);
    }

    #[test]
    fn labels_are_short_and_never_the_same() {
        let mut taken = Vec::new();
        for (s, want) in [("^GSPC", "S&P"), ("ZZZQQ.NZ", "ZZZQ"), ("ZZZQQ.AX", "ZZZA"), ("ZZZQ", "ZZZ2"), ("ZZ-B", "ZZB"), ("^ZZX", "ZZX")] {
            let l = label(s, &taken);
            assert_eq!(l, want);
            taken.push(l);
        }
        let mut all: Vec<&str> = SHORT.iter().map(|x| x.1).collect();
        assert!(all.iter().all(|l| l.chars().count() <= LABEL));
        assert!(MARKETS.iter().chain(MACRO).all(|f| SHORT.iter().any(|(s, _)| *s == f.symbol)));
        all.sort_unstable();
        all.dedup();
        assert_eq!(all.len(), SHORT.len());
    }

    #[test]
    fn a_price_while_trading() {
        // Wednesday 8 January 2031, 11 am in New York.
        let n = read(&q("^GSPC", 6105.2, 6032.8, "2031-01-08T16:00:00Z"), "2031-01-08T16:00:30Z");
        assert_eq!(n, Number { label: "S&P".into(), name: "S&P 500".into(), value: "+1.2%".into(), level: Some("up"), detail: "6,105.20, up 72.40 today".into() });
        let n = read(&q("ZZZQ", 105.2, 105.62, "2031-01-08T16:00:00Z"), "2031-01-08T16:00:30Z");
        assert_eq!((n.name.as_str(), n.value.as_str(), n.detail.as_str()), ("Example Company", "-0.4%", "105.20 USD, down 0.42 today"));
        let n = read(&q("ZZZQ", 105.2, 105.2, "2031-01-08T16:00:00Z"), "2031-01-08T16:00:30Z");
        assert_eq!((n.value.as_str(), n.level, n.detail.as_str()), ("0.0%", None, "105.20 USD, unchanged today"));
        let n = read(&q("NZDUSD=X", 0.5712, 0.57, "2031-01-08T16:00:00Z"), "2031-01-08T16:00:30Z");
        assert_eq!(n.detail, "0.5712, up 0.0012 today");
        // Nothing traded for hours: still open.
        assert!(!read(&q("ZZZQ", 105.2, 105.62, "2031-01-08T15:00:00Z"), "2031-01-08T20:00:00Z").detail.contains('\n'));
    }

    #[test]
    fn a_price_while_shut() {
        // New York closed at 10 am in Auckland, the same evening there.
        let last = q("ZZZQ", 105.2, 105.62, "2031-01-08T21:00:00Z");
        assert_eq!(read(&last, "2031-01-08T23:00:00Z").detail, "105.20 USD, down 0.42 today\nMarket closed, price from 10:00");
        // Next morning, just after the opening: no price yet.
        assert_eq!(read(&last, "2031-01-09T14:35:00Z").detail, "105.20 USD, down 0.42 that day\nNo trade yet today, price from Thu 10:00");
        // Hours later with none from its index either, it is a holiday; with one, a quiet share.
        assert!(read(&last, "2031-01-09T17:00:00Z").detail.ends_with("Market closed, price from Thu 10:00"));
        let index = Some(at("2031-01-09T16:59:00Z").timestamp());
        assert!(number(&last, index, &[], at("2031-01-09T17:00:00Z"), &Auckland).unwrap().detail.contains("No trade yet today"));
        // The weekend keeps Friday's change.
        let n = read(&q("ZZZQ", 105.2, 100.0, "2031-01-10T21:00:00Z"), "2031-01-12T12:00:00Z");
        assert_eq!((n.value.as_str(), n.detail.as_str()), ("+5.2%", "105.20 USD, up 5.20 that day\nMarket closed, price from Sat 10:00"));
    }

    #[test]
    fn odd_quotes() {
        let mut x = q("ZZZQ", 1234567.0, 1.0, "2031-01-08T16:00:00Z");
        x.stopped = Some(Stopped::Gone);
        let n = read(&x, "2031-02-08T16:00:00Z");
        assert_eq!((n.value.as_str(), n.level), ("—", None));
        assert_eq!(n.detail, "1,234,567.00 USD\nNo longer trades, price from 9 Jan 2031");
        assert!(number(&Quote { price: None, ..x }, None, &[], at("2031-01-08T16:00:00Z"), &Auckland).is_none());
    }

    #[test]
    fn choosing() {
        let s = Service::with_store(Store::open_in_memory().unwrap(), std::env::temp_dir());
        assert_eq!(s.dock_chosen(), ["^NZ50", "^AXJO", "^GSPC", "^IXIC"]);
        s.dock_show("ZZZQ", true).unwrap();
        s.dock_show("ZZZQ", true).unwrap();
        s.dock_show("ZZZR.NZ", true).unwrap();
        assert!(s.dock_show("ZZZS", true).is_err());
        s.dock_show("^AXJO", false).unwrap();
        assert_eq!(s.dock_chosen(), ["^NZ50", "^GSPC", "^IXIC", "ZZZQ", "ZZZR.NZ"]);
        // Kept fresh, though on no list; without a history being followed.
        assert!(s.quote_symbols().unwrap().contains(&"ZZZQ".to_string()) && !s.all_symbols().unwrap().contains(&"ZZZQ".to_string()));
        // Only the ones with a price, in order.
        for (sym, p) in [("ZZZQ", 105.0), ("^NZ50", 12000.0)] {
            s.store().put_quote(&q(sym, p, 100.0, "2031-01-08T16:00:00Z")).unwrap();
        }
        let labels = || s.dock_numbers(at("2031-01-08T16:00:00Z")).into_iter().map(|n| n.label).collect::<Vec<_>>();
        assert_eq!(labels(), ["NZ50", "ZZZQ"]);
        s.store().set_setting(ON, "0").unwrap();
        assert!(labels().is_empty() && !s.quote_symbols().unwrap().contains(&"ZZZQ".to_string()));
        s.store().set_setting(ON, "1").unwrap();
        // None at all is a choice too.
        s.store().set_setting(CHOSEN, "").unwrap();
        assert!(labels().is_empty());
        assert_eq!(chosen("A, B,,A,C,D,E,F,G"), ["A", "B", "C", "D", "E", "F"]);
    }
}

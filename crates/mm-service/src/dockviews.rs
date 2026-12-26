//! The views Window Dock can show in its card. The first has the main things of all in one; the
//! others each answer one question and are off until wanted. Every one is a function in [`VIEWS`]; another needs only a line there. They use what is already saved and
//! fetch nothing. Units, costs and values of holdings stay out, as other programs on this PC can read the file.

use crate::defaults::{label_for, MARKETS};
use crate::rules::RuleRow;
use crate::Service;
use chrono::{DateTime, Duration, NaiveDate, Utc};
use mm_core::calendar::{merge, nz_date, Event, Kind};
use mm_core::tape::trading;
use mm_store::Quote;
use serde::Serialize;
use std::sync::Arc;

/// What Window Dock takes.
const MOST_ROWS: usize = 14;
const LABEL: usize = 40;
const VALUE: usize = 20;
/// Lines of the one card for price levels, coming dates and markets. The biggest moves come first
/// and fill the rest.
const GLANCE_LEVELS: usize = 2;
const GLANCE_NEXT: usize = 3;
const GLANCE_MARKETS: usize = 3;

/// A price level this close (a fraction of the price) is marked, and one this far has an empty bar.
const CLOSE: f64 = 0.02;
const FAR: f64 = 0.2;
/// How far ahead "What's next" looks.
const AHEAD_DAYS: i64 = 60;
const DATES_SECS: i64 = 60;
/// Data releases count from these only, and no more than this many lines of them: some countries
/// release something nearly every day, which would leave no room for results and rate decisions.
const RELEASES_FROM: &[&str] = &["NZ", "AU", "US", "EU", "GB", "JP", "CN"];
const MOST_RELEASES: usize = 6;
/// Something due within this many seconds is marked.
const SOON_SECS: i64 = 2 * 3600;
/// The markets in "Markets now", in the order their days start.
const MAIN: &[&str] = &["^NZ50", "^AXJO", "^N225", "^HSI", "^GDAXI", "^FTSE", "^GSPC", "^IXIC", "^DJI"];

/// One line of a view as the dock's file has it.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Row {
    pub label: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub value: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub level: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub share: Option<f64>,
    /// A small line: the day's prices.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub values: Option<Vec<f64>>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct View {
    pub id: &'static str,
    pub name: &'static str,
    pub rows: Vec<Row>,
}

/// A view that can be made.
pub struct Maker {
    /// Never changes: the dock remembers the choice by it, and so does the setting.
    pub id: &'static str,
    /// At most 24 letters.
    pub name: &'static str,
    /// For Settings.
    pub what: &'static str,
    /// Offered until it is turned off, or not until it is turned on.
    on: bool,
    rows: fn(&Service, DateTime<Utc>) -> Vec<Row>,
}

/// Best first.
pub const VIEWS: &[Maker] = &[
    Maker { id: "glance", name: "At a glance", what: "all in one: your list's biggest moves, the nearest price levels, what's next, and markets that aren't on the bar", on: true, rows: glance },
    Maker { id: "today", name: "My list today", what: "how many shares on your watchlists are up and down, then the biggest moves", on: false, rows: today },
    Maker { id: "levels", name: "Near my alerts", what: "how far each price is from the level you set, nearest first", on: false, rows: levels },
    Maker { id: "next", name: "What's next", what: "results, rate decisions and big data releases, and how long until each", on: false, rows: next },
    Maker { id: "markets", name: "Markets now", what: "the main indexes today, open ones first", on: false, rows: markets },
];

/// A view's switch as Settings shows it.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Switch {
    pub key: String,
    pub name: &'static str,
    pub what: &'static str,
    pub on: bool,
}

const KEY: &str = "dock_view_";

/// What the switch of a view is until it is changed; nothing for any other setting.
pub fn switch_default(key: &str) -> Option<&'static str> {
    let id = key.strip_prefix(KEY)?;
    VIEWS.iter().find(|v| v.id == id).map(|v| if v.on { "1" } else { "0" })
}

/// Cut to what fits, with "…" where something went.
fn cut(s: &str, most: usize) -> String {
    if s.chars().count() <= most {
        return s.to_string();
    }
    let head: String = s.chars().take(most - 1).collect();
    format!("{}…", head.trim_end())
}

fn row(label: &str, value: impl Into<Option<String>>, level: Option<&'static str>) -> Row {
    Row { label: cut(label, LABEL), value: value.into().map(|v| cut(&v, VALUE)), level, share: None, values: None }
}

/// As many as fit; if some don't, the last line says how many more there are.
fn fit(mut rows: Vec<Row>) -> Vec<Row> {
    if rows.len() > MOST_ROWS {
        let more = rows.len() - (MOST_ROWS - 1);
        rows.truncate(MOST_ROWS - 1);
        rows.push(row(&format!("{more} more"), None, None));
    }
    rows
}

/// Today's change with two decimals, as MarketMonitor's own lists have it, and its colour.
fn change(pct: f64) -> (String, Option<&'static str>) {
    let shown = format!("{:.2}%", pct.abs());
    match pct {
        _ if shown == "0.00%" => (shown, None),
        p if p > 0.0 => (format!("+{shown}"), Some("up")),
        _ => (format!("-{shown}"), Some("down")),
    }
}

fn name_of(q: &Quote) -> &str {
    label_for(&q.symbol).or(q.name.as_deref().filter(|n| !n.is_empty())).unwrap_or(&q.symbol)
}

/// Gives the prices of a symbol's latest trading day.
type Line<'a> = &'a dyn Fn(&str) -> Option<Vec<f64>>;

/// The quotes of a list as rises and falls, biggest first, under a line that counts them.
fn moves(quotes: &[Quote], line: Line, now: DateTime<Utc>) -> Vec<Row> {
    let mut with: Vec<(f64, &Quote)> = quotes.iter().filter_map(|q| Some((q.change_pct()?, q))).collect();
    if with.is_empty() {
        return vec![row(if quotes.is_empty() { "Your watchlists are empty" } else { "No prices yet" }, None, None)];
    }
    with.sort_by(|a, b| b.0.abs().total_cmp(&a.0.abs()));
    let count = |f: fn(f64) -> bool| with.iter().filter(|(c, _)| f(*c)).count();
    let (up, down) = (count(|c| c > 0.0), count(|c| c < 0.0));
    let mut said = format!("{up} up, {down} down");
    if with.len() > up + down {
        said += &format!(", {} unchanged", with.len() - up - down);
    }
    let open = with.iter().any(|(_, q)| trading(&q.symbol, q.market_time, now));
    let mut out = vec![row(&said, (!open).then(|| "markets closed".into()), None)];
    // The first line has the count, so the last needn't say how many more there are.
    out.extend(with.iter().take(MOST_ROWS - 1).map(|(c, q)| {
        let (value, level) = change(*c);
        Row { values: line(&q.symbol), ..row(name_of(q), value, level) }
    }));
    out
}

fn today(s: &Service, now: DateTime<Utc>) -> Vec<Row> {
    let symbols = s.store().watched_symbols().unwrap_or_default();
    let quotes: Vec<Quote> = {
        let store = s.store();
        // One without a quote yet still counts as being on a list.
        symbols.into_iter().map(|x| store.quote(&x).ok().flatten().unwrap_or(Quote { symbol: x, ..Default::default() })).collect()
    };
    moves(&quotes, &|x| s.day_line(x, now), now)
}

/// The price levels still waiting, nearest first, with a bar that fills as the price gets there.
fn to_go(rules: &[RuleRow]) -> Vec<Row> {
    let mut all: Vec<(f64, Row)> = rules
        .iter()
        .filter(|r| r.rule.fired.is_none())
        .map(|r| {
            let side = if r.rule.over { "above" } else { "below" };
            let label = format!("{} {side} {}", label_for(&r.rule.symbol).unwrap_or(&r.rule.symbol), r.rule.level);
            let Some(away) = r.away else { return (f64::MAX, row(&label, "no price yet".to_string(), None)) };
            // Past the level already, but not on a price from today.
            let left = if r.rule.over { away } else { -away }.max(0.0);
            let value = if left == 0.0 { "reached".into() } else { format!("{:.1}% to go", left * 100.0) };
            let share = (1.0 - left / FAR).clamp(0.0, 1.0);
            (left, Row { share: Some((share * 1000.0).round() / 1000.0), ..row(&label, value, (left <= CLOSE).then_some("warn")) })
        })
        .collect();
    if all.is_empty() {
        return vec![row("No price level is waiting", None, None)];
    }
    all.sort_by(|a, b| a.0.total_cmp(&b.0));
    fit(all.into_iter().map(|(_, r)| r).collect())
}

fn levels(s: &Service, _: DateTime<Utc>) -> Vec<Row> {
    to_go(&s.alerts_view().rules)
}

/// How long until an event, or nothing once it is over. Days are New Zealand's, as in the calendar.
fn until(e: &Event, now: DateTime<Utc>) -> Option<(String, bool)> {
    let days = (e.date - nz_date(now.timestamp())).num_days();
    let secs = e.at.map(|t| t - now.timestamp());
    if days < 0 || e.actual.is_some() || secs.is_some_and(|s| s <= 0) {
        return None;
    }
    let soon = e.confirmed && secs.is_some_and(|s| s <= SOON_SECS);
    let said = match secs.filter(|s| e.confirmed && *s < 86_400) {
        Some(s) => {
            // Rounded up, so it never says 0 minutes.
            let m = (s + 59) / 60;
            match (m / 60, m % 60) {
                (0, m) => format!("in {m} min"),
                (h, 0) => format!("in {h} h"),
                (h, m) => format!("in {h} h {m} min"),
            }
        }
        None => match days {
            0 => "today".into(),
            1 => "tomorrow".into(),
            n => format!("in {n} days"),
        },
    };
    Some((if e.confirmed { said } else { format!("{said} (est.)") }, soon))
}

/// What is coming, soonest first. A country's releases at the same moment share a line.
fn coming(events: &[Event], name: &dyn Fn(&str) -> String, now: DateTime<Utc>) -> Vec<Row> {
    let mut found: Vec<(&Event, String, bool, usize)> = Vec::new();
    for e in events {
        let wanted = match e.kind {
            Kind::Rates | Kind::Results => true,
            Kind::Data => e.impact >= 3 && RELEASES_FROM.contains(&e.country.as_str()),
            _ => false,
        };
        let Some((when, soon)) = until(e, now).filter(|_| wanted) else { continue };
        let with = |x: &Event| e.kind == Kind::Data && x.kind == Kind::Data && x.country == e.country && x.at.is_some() && x.at == e.at;
        match found.iter_mut().find(|(x, ..)| with(x)) {
            Some(x) => x.3 += 1,
            None => found.push((e, when, soon, 0)),
        }
    }
    if found.is_empty() {
        return vec![row("Nothing is coming up", None, None)];
    }
    found.sort_by_key(|(e, ..)| (e.date, e.at.unwrap_or(i64::MAX)));
    let mut releases = 0;
    found.retain(|(e, ..)| {
        releases += usize::from(e.kind == Kind::Data);
        e.kind != Kind::Data || releases <= MOST_RELEASES
    });
    found.truncate(MOST_ROWS);
    found
        .into_iter()
        .map(|(e, when, soon, more)| {
            // The end says what it is, so only what comes before is cut.
            let (what, end) = match &e.symbol {
                Some(s) => (name(s), " results".to_string()),
                // The built-in ones name the country or its bank themselves.
                None if e.source == "built-in" || e.title.starts_with(&format!("{} ", e.country)) => (e.title.clone(), String::new()),
                None => (format!("{} {}", e.country, e.title), String::new()),
            };
            let end = if more > 0 { format!("{end} +{more} more") } else { end };
            row(&format!("{}{end}", cut(&what, LABEL - end.chars().count())), when, soon.then_some("warn"))
        })
        .collect()
}

/// The coming dates as last put together, for which day and shares, and when.
pub(crate) struct Dates {
    made: i64,
    from: NaiveDate,
    watched: Vec<String>,
    events: Arc<Vec<Event>>,
}

/// The calendar's coming dates and those of the watched companies. Put together again once a
/// minute, or when the watchlists change: going through them all takes a while.
fn dates(s: &Service, now: DateTime<Utc>) -> Arc<Vec<Event>> {
    let (t, from) = (now.timestamp(), nz_date(now.timestamp()));
    let watched = s.store().watched_symbols().unwrap_or_default();
    let mut kept = s.dates.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(d) = kept.as_ref().filter(|d| (0..DATES_SECS).contains(&(t - d.made)) && d.from == from && d.watched == watched) {
        return d.events.clone();
    }
    let to = from + Duration::days(AHEAD_DAYS);
    let mut all = s.economy_between(from, to);
    let saved = s.store().events_between(&from.to_string(), &to.to_string()).unwrap_or_default();
    all.extend(saved.into_iter().filter(|e| e.symbol.as_ref().is_some_and(|x| watched.contains(x))));
    let events = Arc::new(merge(all));
    *kept = Some(Dates { made: t, from, watched, events: events.clone() });
    events
}

fn next(s: &Service, now: DateTime<Utc>) -> Vec<Row> {
    let name = |x: &str| s.store().quote(x).ok().flatten().map_or_else(|| x.to_string(), |q| name_of(&q).to_string());
    coming(&dates(s, now), &name, now)
}

/// Each main market with today's change, open ones first.
fn boards(quotes: &[Quote], line: Line, now: DateTime<Utc>) -> Vec<Row> {
    let mut all: Vec<(bool, Row)> = quotes
        .iter()
        .filter_map(|q| {
            let open = trading(&q.symbol, q.market_time, now);
            let (value, level) = change(q.change_pct()?);
            Some((!open, Row { values: line(&q.symbol), ..row(&format!("{}, {}", name_of(q), if open { "open" } else { "closed" }), value, level) }))
        })
        .collect();
    if all.is_empty() {
        return vec![row("No prices yet", None, None)];
    }
    all.sort_by_key(|(closed, _)| *closed);
    fit(all.into_iter().map(|(_, r)| r).collect())
}

fn markets(s: &Service, now: DateTime<Utc>) -> Vec<Row> {
    debug_assert!(MAIN.iter().all(|m| MARKETS.iter().any(|x| x.symbol == *m)));
    let quotes: Vec<Quote> = {
        let store = s.store();
        MAIN.iter().filter_map(|m| store.quote(m).ok().flatten()).collect()
    };
    boards(&quotes, &|x| s.day_line(x, now), now)
}

/// Everything in one card: the first lines of each part, those without anything left out.
fn one_card(mut list: Vec<Row>, levels: Vec<Row>, next: Vec<Row>, markets: Vec<Row>) -> Vec<Row> {
    // A part with nothing to show has one line without a value that says so.
    let some = |rows: Vec<Row>, most: usize| rows.into_iter().filter(|r| r.value.is_some()).take(most).collect::<Vec<_>>();
    let rest = [some(levels, GLANCE_LEVELS), some(next, GLANCE_NEXT), some(markets, GLANCE_MARKETS)].concat();
    if list.len() > 1 {
        list[0].label = cut(&format!("My list: {}", list[0].label), LABEL);
    }
    list.truncate(MOST_ROWS - rest.len());
    list.extend(rest);
    list
}

fn glance(s: &Service, now: DateTime<Utc>) -> Vec<Row> {
    // Those on the bar have a graph of their own there.
    let bar = s.dock_numbers_shown();
    let quotes: Vec<Quote> = {
        let store = s.store();
        MAIN.iter().filter(|m| !bar.iter().any(|b| b == *m)).filter_map(|m| store.quote(m).ok().flatten()).collect()
    };
    one_card(today(s, now), levels(s, now), next(s, now), boards(&quotes, &|x| s.day_line(x, now), now))
}

impl Service {
    fn dock_view_on(&self, v: &Maker) -> bool {
        self.store().setting(&format!("{KEY}{}", v.id)).ok().flatten().map_or(v.on, |x| x != "0")
    }

    /// The switches for Settings.
    pub fn dock_switches(&self) -> Vec<Switch> {
        VIEWS.iter().map(|v| Switch { key: format!("{KEY}{}", v.id), name: v.name, what: v.what, on: self.dock_view_on(v) }).collect()
    }

    /// The views turned on, as they are now.
    pub fn dock_views(&self, now: DateTime<Utc>) -> Vec<View> {
        VIEWS.iter().filter(|v| self.dock_view_on(v)).map(|v| View { id: v.id, name: v.name, rows: (v.rows)(self, now) }).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dock::Feed;
    use crate::rules::Rule;
    use mm_store::Store;

    fn at(s: &str) -> DateTime<Utc> {
        DateTime::parse_from_rfc3339(s).unwrap().with_timezone(&Utc)
    }

    /// Wednesday 8 January 2031, 11 am in New York and 5 am on Thursday in Auckland.
    fn now() -> DateTime<Utc> {
        at("2031-01-08T16:00:00Z")
    }

    fn q(symbol: &str, name: &str, price: f64, time: DateTime<Utc>) -> Quote {
        Quote { symbol: symbol.into(), name: Some(name.into()), price: Some(price), prev_close: Some(100.0), market_time: Some(time.timestamp()), ..Default::default() }
    }

    fn lines(rows: &[Row]) -> Vec<String> {
        rows.iter().map(|r| format!("{} | {} | {}", r.label, r.value.as_deref().unwrap_or(""), r.level.unwrap_or(""))).collect()
    }

    #[test]
    fn my_list_has_the_biggest_moves_first() {
        let list = [q("ZZZA", "Alpha Example", 101.0, now()), q("ZZZB", "Beta Example", 94.876, now()), q("ZZZC", "", 100.0, now()), q("ZZZD", "Delta Example", 103.0, now())];
        assert_eq!(lines(&moves(&list, &|_| None, now())), ["2 up, 1 down, 1 unchanged |  | ", "Beta Example | -5.12% | down", "Delta Example | +3.00% | up", "Alpha Example | +1.00% | up", "ZZZC | 0.00% | "]);
        // At the weekend.
        assert_eq!(lines(&moves(&list[..1], &|_| None, at("2031-01-12T12:00:00Z")))[0], "1 up, 0 down | markets closed | ");
        assert_eq!(lines(&moves(&[], &|_| None, now())), ["Your watchlists are empty |  | "]);
        assert_eq!(lines(&moves(&[Quote::default()], &|_| None, now())), ["No prices yet |  | "]);
        let many: Vec<Quote> = (1..=40).map(|i| q(&format!("ZZ{i}"), "Example", 100.0 + f64::from(i), now())).collect();
        let r = moves(&many, &|_| Some(vec![1.0, 2.0]), now());
        assert_eq!((r.len(), r[0].label.as_str(), r[1].value.as_deref()), (14, "40 up, 0 down", Some("+40.00%")));
    }

    #[test]
    fn levels_nearest_first() {
        let r = |symbol: &str, over: bool, level: f64, price: Option<f64>, fired: Option<i64>| RuleRow {
            rule: Rule { id: 1, symbol: symbol.into(), over, level, note: "a private note".into(), made: 0, fired },
            name: None,
            price,
            away: price.map(|p| level / p - 1.0),
        };
        let all = [r("ZZZA", true, 110.0, Some(100.0), None), r("ZZZB", false, 98.5, Some(100.0), None), r("ZZZC", true, 100.0, Some(100.0), Some(5)), r("^GSPC", true, 90.0, Some(100.0), None), r("ZZZD", true, 1.0, None, None), r("ZZZE", false, 50.0, Some(100.0), None)];
        let got = to_go(&all);
        assert_eq!(lines(&got), ["S&P 500 above 90 | reached | warn", "ZZZB below 98.5 | 1.5% to go | warn", "ZZZA above 110 | 10.0% to go | ", "ZZZE below 50 | 50.0% to go | ", "ZZZD above 1 | no price yet | "]);
        assert_eq!(got.iter().map(|r| r.share).collect::<Vec<_>>(), [Some(1.0), Some(0.925), Some(0.5), Some(0.0), None]);
        assert_eq!(lines(&to_go(&all[2..3])), ["No price level is waiting |  | "]);
        let many: Vec<RuleRow> = (0..20).map(|i| r("ZZZA", true, 110.0 + f64::from(i), Some(100.0), None)).collect();
        assert_eq!((to_go(&many).len(), to_go(&many)[13].label.as_str()), (14, "7 more"));
    }

    #[test]
    fn what_is_next_and_how_long_until_then() {
        let day = |n: i64| nz_date(now().timestamp()) + Duration::days(n);
        let e = |n: i64, secs: Option<i64>, title: &str, kind: Kind, impact: u8| Event { at: secs.map(|s| now().timestamp() + s), ..Event::new(day(n), "US", title, kind, impact, "demo") };
        let results = |n, secs, confirmed| Event { symbol: Some("ZZZA".into()), confirmed, ..e(n, secs, "Results", Kind::Results, 3) };
        let all = [
            e(0, Some(-60), "Already out", Kind::Data, 3),
            Event { actual: Some("1%".into()), ..e(0, None, "Out too", Kind::Data, 3) },
            e(0, Some(1500), "CPI m/m", Kind::Data, 3),
            e(0, Some(1500), "CPI y/y", Kind::Data, 3),
            e(0, Some(1500), "Small one", Kind::Data, 2),
            e(0, Some(5 * 3600 + 601), "Jobs report", Kind::Data, 3),
            e(0, None, "Day off", Kind::Holiday, 3),
            results(0, Some(10 * 3600), false),
            Event { source: "built-in".into(), ..e(1, None, "Fed (FOMC) rate decision", Kind::Rates, 3) },
            results(12, Some(12 * 86_400), true),
        ];
        let name = |_: &str| "An Example Company With Quite a Long Name Limited".to_string();
        assert_eq!(
            lines(&coming(&all, &name, now())),
            ["US CPI m/m +1 more | in 25 min | warn", "US Jobs report | in 5 h 11 min | ", "An Example Company With Quite a… results | today (est.) | ", "Fed (FOMC) rate decision | tomorrow | ", "An Example Company With Quite a… results | in 12 days | "]
        );
        // Many releases leave room for the rest, however far off.
        let mut busy: Vec<Event> = (1..=20).map(|i| e(i, None, &format!("Release {i}"), Kind::Data, 3)).collect();
        busy.push(Event { country: "KR".into(), ..e(1, None, "CPI y/y", Kind::Data, 3) });
        busy.push(results(30, None, true));
        let got = lines(&coming(&busy, &name, now()));
        assert_eq!((got.len(), got[5].as_str(), got[6].ends_with("results | in 30 days | ")), (7, "US Release 6 | in 6 days | ", true), "{got:?}");
        assert_eq!(lines(&coming(&all[..2], &name, now())), ["Nothing is coming up |  | "]);
    }

    #[test]
    fn open_markets_come_first() {
        let list = [q("^NZ50", "", 101.0, at("2031-01-08T03:45:00Z")), q("^GSPC", "", 99.0, now()), Quote { price: None, ..q("^DJI", "", 1.0, now()) }];
        assert_eq!(lines(&boards(&list, &|_| None, now())), ["S&P 500, open | -1.00% | down", "NZX 50, closed | +1.00% | up"]);
        assert_eq!(lines(&boards(&[], &|_| None, now())), ["No prices yet |  | "]);
        assert!(MAIN.iter().all(|m| MARKETS.iter().any(|x| x.symbol == *m)));
    }

    #[test]
    fn one_card_has_the_main_things_of_all() {
        let r = |label: &str, n: usize| (1..=n).map(|i| row(&format!("{label} {i}"), "x".to_string(), None)).collect::<Vec<_>>();
        let none = |label: &str| vec![row(label, None, None)];
        let list = |n| [vec![row("5 up, 3 down", None, None)], r("Move", n)].concat();
        let labels = |rows: Vec<Row>| rows.into_iter().map(|r| r.label).collect::<Vec<_>>();
        let got = labels(one_card(list(13), r("Level", 9), r("Date", 9), r("Market", 5)));
        assert_eq!(got.join(", "), "My list: 5 up, 3 down, Move 1, Move 2, Move 3, Move 4, Move 5, Level 1, Level 2, Date 1, Date 2, Date 3, Market 1, Market 2, Market 3");
        // What has nothing to say leaves its room to the moves.
        let got = labels(one_card(list(13), none("No price level is waiting"), none("Nothing is coming up"), r("Market", 1)));
        assert_eq!((got.len(), got[12].as_str(), got[13].as_str()), (14, "Move 12", "Market 1"));
        assert_eq!(labels(one_card(none("Your watchlists are empty"), none("No price level is waiting"), none("Nothing is coming up"), none("No prices yet"))), ["Your watchlists are empty"]);
    }

    /// What Window Dock asks of every view.
    fn check_limits(file: &serde_json::Value) {
        let views = file["views"].as_array().unwrap();
        assert!(views.len() <= 8);
        for v in views {
            assert!(!v["id"].as_str().unwrap().is_empty());
            assert!((1..=24).contains(&v["name"].as_str().unwrap().chars().count()));
            let rows = v["rows"].as_array().unwrap();
            assert!((1..=14).contains(&rows.len()), "{v}");
            for r in rows {
                assert!((1..=40).contains(&r["label"].as_str().unwrap().chars().count()), "{r}");
                assert!(r.get("value").is_none_or(|x| (1..=20).contains(&x.as_str().unwrap().chars().count())), "{r}");
                assert!(r.get("level").is_none_or(|x| ["ok", "warn", "bad", "up", "down"].contains(&x.as_str().unwrap())), "{r}");
                assert!(r.get("values").is_none_or(|x| (2..=200).contains(&x.as_array().unwrap().len())), "{r}");
                assert!(r.get("share").is_none_or(|x| (0.0..=1.0).contains(&x.as_f64().unwrap())), "{r}");
            }
        }
    }

    #[test]
    fn the_file_holds_the_views_within_the_limits() {
        let s = Service::with_store(Store::open_in_memory().unwrap(), std::env::temp_dir());
        let dir = std::env::temp_dir().join(format!("mm-dockviews-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("feeds").join("marketmonitor.json");
        let f = Feed::new(Some(path.clone()), String::new());
        let read = || {
            f.show_views(s.dock_views(now()));
            f.write(0).unwrap();
            let text = std::fs::read(&path).unwrap();
            assert!(text.len() < 100_000);
            let v: serde_json::Value = serde_json::from_slice(&text).unwrap();
            check_limits(&v);
            v
        };
        let ids = |v: &serde_json::Value| v["views"].as_array().unwrap().iter().map(|x| x["id"].as_str().unwrap().to_string()).collect::<Vec<_>>();
        // The one card, until others are turned on.
        let v = read();
        assert_eq!(ids(&v), ["glance"]);
        assert!(v["views"][0]["rows"].as_array().is_some_and(|r| !r.is_empty()));
        for x in &VIEWS[1..] {
            s.store().set_setting(&format!("{KEY}{}", x.id), "1").unwrap();
        }
        s.store().set_setting("dock_view_glance", "0").unwrap();
        // Nothing to show yet: each says so, none is left out.
        let v = read();
        assert_eq!(ids(&v), ["today", "levels", "next", "markets"]);
        assert_eq!((v["views"][0]["rows"][0]["label"].as_str(), v["views"][1]["rows"][0]["label"].as_str()), (Some("Your watchlists are empty"), Some("No price level is waiting")));

        // Far more than fits, with names far too long.
        let long = "Żółć & Example Holdings International Company of Somewhere Limited";
        let id = s.store().create_watchlist("Demo").unwrap();
        let symbols: Vec<String> = (0..60).map(|i| format!("ZZZ{i}")).collect();
        s.store().add_items(id, &symbols).unwrap();
        for (i, x) in symbols.iter().enumerate() {
            s.store().put_quote(&q(x, long, 90.0 + i as f64, now())).unwrap();
            s.add_alert(&format!("{x} > {}", 1_234_567.891 + i as f64)).unwrap();
        }
        for m in MARKETS {
            s.store().put_quote(&q(m.symbol, long, 101.0, now())).unwrap();
        }
        let day = nz_date(now().timestamp()) + Duration::days(20);
        let events: Vec<Event> = symbols.iter().map(|x| Event { symbol: Some(x.clone()), ..Event::new(day, "US", long, Kind::Results, 3, "yahoo") }).collect();
        s.store().put_events(&events).unwrap();
        let v = read();
        assert!(v["views"].as_array().unwrap()[..3].iter().all(|x| x["rows"].as_array().unwrap().len() == 14), "{v:#}");
        assert_eq!(v["views"][3]["rows"].as_array().unwrap().len(), 9);
        assert_eq!(v["views"][0]["rows"][1]["value"], "+49.00%");
        // The change MarketMonitor itself shows.
        assert_eq!(s.store().quote("ZZZ59").unwrap().unwrap().change_pct().map(|c| format!("+{c:.2}%")).as_deref(), Some("+49.00%"));

        s.store().set_setting("dock_view_glance", "1").unwrap();
        let v = read();
        assert_eq!((v["views"][0]["id"].as_str(), v["views"][0]["rows"].as_array().unwrap().len()), (Some("glance"), 14), "{v:#}");
        s.store().set_setting("dock_view_glance", "0").unwrap();

        // A switch takes its view out; the others stay as they were.
        assert_eq!(["dock_view_glance", "dock_view_levels", "dock_view_", "levels"].map(switch_default), [Some("1"), Some("0"), None, None]);
        s.store().set_setting("dock_view_levels", "0").unwrap();
        assert_eq!(ids(&read()), ["today", "next", "markets"]);
        assert_eq!(s.dock_switches().iter().map(|x| x.on).collect::<Vec<_>>(), [false, true, false, true, true]);
        f.close();
        let _ = std::fs::remove_dir_all(dir);
    }
}

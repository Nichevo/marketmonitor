//! The page of market moves that a newsletter reader on this PC draws: what the main markets did,
//! what was behind a big day, the companies that moved far more than usual, and the economic
//! figures that came out or are coming. Also when a new one is due. Only markets and the members
//! of indexes go in: nothing here knows about holdings or watchlists.
//!
//! Changes are fractions (-0.018 is a fall of 1.8%); an interest rate's are percentage points.

use crate::calendar::{nz_date, Event, Kind};
use crate::closes::{final_at, last_day_over};
use crate::highlights::usual_day;
use crate::hours::day_at;
use crate::market::{start_closes, Breakdown};
use crate::moves::{beta, split};
use chrono::{DateTime, Duration, NaiveDate, SecondsFormat};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};

const DAY: i64 = 86_400;
/// A move is big from this many times the usual day's on.
pub const BIG: f64 = 3.0;
/// And at least this much: for a company, and for a share index.
pub const COMPANY_LEAST: f64 = 0.02;
pub const MARKET_LEAST: f64 = 0.007;
/// Older than this, a move is not told as news: Friday's in New York is not Monday evening's.
pub const FRESH: i64 = 36 * 3600;
/// Files in one New Zealand day, and how many of them can be extra ones.
const MOST_FILES: usize = 4;
const MOST_EXTRA: usize = 2;
/// Closes in a graph, and the fewest worth drawing.
const LINE: usize = 23;
const LINE_LEAST: usize = 20;
/// Trading days that a high or a best day must have stood for to be told.
const LONG_AGO: usize = 20;
const YEAR: usize = 250;

const MOST_BIG: usize = 3;
const MOST_COMPANIES: usize = 6;
/// At most this many from one market while another has some.
const FROM_ONE: usize = 4;
const MOST_ALSO: usize = 3;
const COUNTED_MOST: usize = 5;
const MOST_RESULTS: usize = 8;
const MOST_COMING: usize = 6;
/// Whose figures are told, those nearest first.
const COUNTRIES: [&str; 7] = ["NZ", "US", "AU", "CN", "EU", "GB", "JP"];

// ── When ─────────────────────────────────────────────────────────────────

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum When {
    /// After Wall Street closed.
    UsClose,
    /// After the ASX closed; New Zealand has by then.
    AsxClose,
    /// A main market moved far in between.
    Extra,
    /// Just switched on.
    First,
}

/// The set times, each with the markets that must have traded that day.
pub const SET: [(When, &[&str]); 2] = [(When::UsClose, &["^GSPC"]), (When::AsxClose, &["^AXJO", "^NZ50"])];

/// The latest set time that has passed for a market: (trading day, moment). Closing prices are
/// late and the last auction comes after the close, so it is 45 minutes after it.
pub fn last_set(symbol: &str, now: i64) -> (i64, i64) {
    let day = last_day_over(symbol, now);
    (day, final_at(symbol, day))
}

/// The next set time. Public holidays aren't known here.
pub fn next_set(now: i64) -> i64 {
    let of = |symbol: &str| {
        let today = day_at(symbol, now);
        (today..today + 5).filter(|d| (d + 3).rem_euclid(7) < 5).map(|d| final_at(symbol, d)).find(|t| *t > now)
    };
    SET.iter().filter_map(|(_, s)| of(s[0])).min().unwrap_or(now + DAY)
}

/// Whether there is room for an extra file: the set ones still to come today keep theirs.
/// `files` are the earlier ones, with whether each was extra. A day is New Zealand's.
pub fn room_for_extra(files: &[(i64, bool)], now: i64) -> bool {
    let today = nz_date(now);
    let mine: Vec<_> = files.iter().filter(|f| nz_date(f.0) == today).collect();
    let (mut to_come, mut t) = (0, now);
    loop {
        t = next_set(t);
        if nz_date(t) != today {
            break;
        }
        to_come += 1;
    }
    mine.iter().filter(|f| f.1).count() < MOST_EXTRA && mine.len() + to_come < MOST_FILES
}

// ── The page ─────────────────────────────────────────────────────────────

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Summary {
    pub head: String,
    pub more: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Graph {
    pub from: NaiveDate,
    pub to: NaiveDate,
    pub closes: Vec<f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct MarketRow {
    pub symbol: String,
    pub name: String,
    pub unit: &'static str,
    pub value: f64,
    pub at: String,
    pub day: f64,
    pub week: Option<f64>,
    pub month: Option<f64>,
    pub times: Option<f64>,
    pub note: Option<String>,
    pub line: Option<Graph>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Piece {
    pub name: String,
    pub points: f64,
    pub change: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Apart {
    pub symbol: String,
    pub approximate: bool,
    pub sectors: Vec<Piece>,
    pub companies: Vec<Piece>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Parts {
    pub market: f64,
    pub sector: Option<f64>,
    pub own: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Told {
    pub id: u64,
    pub title: String,
    pub outlets: i64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Company {
    pub symbol: String,
    pub name: String,
    pub market: String,
    pub sector: Option<String>,
    pub at: String,
    pub day: f64,
    pub times: Option<f64>,
    pub parts: Option<Parts>,
    pub line: Option<Graph>,
    pub story: Option<Told>,
    pub event: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Short {
    pub name: String,
    pub day: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Also {
    pub market: String,
    pub companies: Vec<Short>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Figure {
    pub title: String,
    pub country: String,
    pub period: Option<String>,
    pub at: Option<String>,
    pub impact: u8,
    pub actual: String,
    pub forecast: Option<String>,
    pub previous: Option<String>,
    /// What the figure before was first published as, when it has been changed.
    pub revised: Option<String>,
    pub note: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Ahead {
    pub title: String,
    pub country: String,
    /// The date in New Zealand.
    pub day: NaiveDate,
    pub at: Option<String>,
    pub impact: u8,
}

#[derive(Debug, Clone, Serialize)]
pub struct Page {
    pub version: u32,
    pub id: String,
    pub made_at: String,
    pub kind: When,
    pub reason: String,
    pub next_at: String,
    pub summary: Summary,
    pub markets: Vec<MarketRow>,
    pub big: Vec<Apart>,
    pub companies: Vec<Company>,
    pub also: Vec<Also>,
    pub results: Vec<Figure>,
    pub coming: Vec<Ahead>,
}

pub fn utc(t: i64) -> String {
    DateTime::from_timestamp(t, 0).unwrap_or_default().to_rfc3339_opts(SecondsFormat::Secs, true)
}

fn date_of(day: i64) -> NaiveDate {
    NaiveDate::default() + Duration::days(day)
}

/// Six digits: more than any graph shows.
fn tidy(x: f64) -> f64 {
    if x == 0.0 || !x.is_finite() {
        return 0.0;
    }
    let scale = 10f64.powi(5 - x.abs().log10().floor() as i32);
    (x * scale).round() / scale
}

fn to(x: f64, places: i32) -> f64 {
    let scale = 10f64.powi(places);
    // Adding nothing turns -0 into 0.
    (x * scale).round() / scale + 0.0
}

/// A fraction to a thousandth of a percent.
fn part(x: f64) -> f64 {
    to(x, 5)
}

/// The closes of a currency from its daily bars. Yahoo gives a past day the rate it began with, so
/// a day's close is what the next bar has. The day before `today` takes `before`, today's own bar
/// being the live rate.
pub fn currency_closes(bars: &[(i64, f64)], today: i64, before: Option<f64>) -> Vec<(i64, f64)> {
    let past: Vec<_> = bars.iter().filter(|b| b.0 < today).collect();
    let mut out: Vec<(i64, f64)> = past.windows(2).map(|w| (w[0].0, w[1].1)).collect();
    out.extend(past.last().zip(before).map(|(l, b)| (l.0, b)));
    out
}

/// How a currency moved on the day of `day`, or on the first trading day after it. A fraction.
pub fn currency_move(closes: &[(i64, f64)], day: i64) -> Option<f64> {
    let i = closes.iter().position(|c| c.0 >= day)?;
    let was = closes.get(i.checked_sub(1)?)?.1;
    (was > 0.0).then(|| closes[i].1 / was - 1.0)
}

/// Makes the closes before a price fit the close that its day's change is counted from, and
/// gives the day the price is of.
///
/// Before the opening the quote is still the last day's with a new time on it, so that day's
/// close is not one before it. And that close is on another footing than the bars on the day a
/// share pays a dividend, or when the daily bars of a future are of another contract than its
/// price: then the past moves with it (`rebase`), as nobody gained or lost that step.
pub fn fit_closes(closes: &mut Vec<(i64, f64)>, price: f64, before: f64, today: i64, rebase: bool) -> i64 {
    let apart = |a: f64, b: f64| (a / b - 1.0).abs();
    let mut day = today;
    if let Some(last) = closes.last().filter(|l| apart(l.1, price) < 1e-5 && apart(l.1, before) > 5e-4).copied() {
        closes.pop();
        day = last.0;
    }
    let weekday = |d: i64| (d + 3).rem_euclid(7) < 5;
    let Some(last) = closes.last().copied() else { return day };
    // With a day missing in between, the step may be that day's own move.
    if rebase && !(last.0 + 1..day).any(weekday) && (5e-4..0.25).contains(&apart(before, last.1)) {
        for c in closes.iter_mut() {
            c.1 *= before / last.1;
        }
    }
    day
}

/// The last weeks of closes (by trading day, oldest first).
fn graph(closes: &[(i64, f64)]) -> Option<Graph> {
    let c = &closes[closes.len().saturating_sub(LINE)..];
    (c.len() >= LINE_LEAST).then(|| Graph { from: date_of(c[0].0), to: date_of(c[c.len() - 1].0), closes: c.iter().map(|x| tidy(x.1)).collect() })
}

// ── Markets ──────────────────────────────────────────────────────────────

/// A market the page shows.
#[derive(Debug)]
pub struct Shown {
    pub symbol: &'static str,
    pub name: &'static str,
    /// In a sentence.
    pub called: &'static str,
    pub unit: &'static str,
}

const fn shown(symbol: &'static str, name: &'static str, called: &'static str, unit: &'static str) -> Shown {
    Shown { symbol, name, called, unit }
}

/// In the order of the page.
pub const SHOWN: [Shown; 12] = [
    shown("^GSPC", "S&P 500", "The S&P 500", "points"),
    shown("^IXIC", "Nasdaq", "The Nasdaq", "points"),
    shown("^NZ50", "NZX 50", "The NZX 50", "points"),
    shown("^AXJO", "ASX 200", "The ASX 200", "points"),
    shown("^N225", "Nikkei 225", "Japan's Nikkei", "points"),
    shown("^FTSE", "FTSE 100", "London's FTSE 100", "points"),
    shown("NZDUSD=X", "NZ dollar in US dollars", "The NZ dollar", "USD"),
    shown("NZDAUD=X", "NZ dollar in Australian dollars", "The NZ dollar", "AUD"),
    shown("^TNX", "US 10-year yield", "The US 10-year interest rate", "percent"),
    shown("BZ=F", "Brent oil", "Brent oil", "USD"),
    shown("GC=F", "Gold", "Gold", "USD"),
    shown("BTC-USD", "Bitcoin", "Bitcoin", "USD"),
];

/// A market's price and past. `closes` are by trading day, oldest first, before the day of `at`.
#[derive(Debug, Clone, Default)]
pub struct Priced {
    pub price: f64,
    pub before: f64,
    pub at: i64,
    pub closes: Vec<(i64, f64)>,
}

/// A row of the page with what the sentences are made from.
#[derive(Debug, Clone)]
pub struct Read {
    pub row: MarketRow,
    shown: &'static Shown,
    at: i64,
    /// "its worst day since October", when it was one.
    record: Option<String>,
}

impl Read {
    fn rate(&self) -> bool {
        self.row.unit == "percent"
    }

    fn fresh(&self, now: i64) -> bool {
        now - self.at <= FRESH
    }

    fn big(&self) -> bool {
        self.row.times.is_some_and(|t| t >= BIG) && self.row.day.abs() >= if self.rate() { 0.08 } else { MARKET_LEAST }
    }

    /// Whether it is a share index with a big day that is still news.
    pub fn to_take_apart(&self, now: i64) -> bool {
        self.row.unit == "points" && self.big() && self.fresh(now)
    }
}

/// "12 December", "October" or "October 2029": less exact the longer ago.
fn since(day: NaiveDate, today: NaiveDate) -> String {
    if (today - day).num_days() < 60 {
        day.format("%-d %B").to_string()
    } else if (today - day).num_days() < 330 {
        day.format("%B").to_string()
    } else {
        day.format("%B %Y").to_string()
    }
}

/// The highest or lowest in a while: "Lowest since 3 December".
fn extreme(closes: &[(i64, f64)], price: f64, up: bool, today: i64) -> Option<String> {
    let word = if up { "Highest" } else { "Lowest" };
    let beyond = |c: f64| if up { c >= price } else { c <= price };
    match closes.iter().rposition(|c| beyond(c.1)) {
        Some(i) if closes.len() - i > LONG_AGO => Some(format!("{word} since {}", since(date_of(closes[i].0), date_of(today)))),
        None if closes.len() >= YEAR => Some(format!("{word} in more than a year")),
        _ => None,
    }
}

/// "its worst day since October".
fn record(closes: &[(i64, f64)], by: f64, rate: bool, today: i64) -> Option<String> {
    let moved = |w: &[(i64, f64)]| if rate { w[1].1 - w[0].1 } else { w[1].1 / w[0].1 - 1.0 };
    let word = match (rate, by > 0.0) {
        (false, true) => "best day",
        (false, false) => "worst day",
        (true, true) => "biggest rise",
        (true, false) => "biggest fall",
    };
    let days: Vec<_> = closes.windows(2).collect();
    match days.iter().rposition(|w| if by > 0.0 { moved(w) >= by } else { moved(w) <= by }) {
        Some(i) if days.len() - i > LONG_AGO => Some(format!("its {word} since {}", since(date_of(days[i][1].0), date_of(today)))),
        None if days.len() >= YEAR - 1 => Some(format!("its {word} in more than a year")),
        _ => None,
    }
}

/// One market's row. None for one that isn't shown or whose price can't be right.
pub fn read_market(symbol: &str, m: &Priced) -> Option<Read> {
    let shown = SHOWN.iter().find(|s| s.symbol == symbol)?;
    if !(m.price > 0.0 && m.before > 0.0 && m.price.is_finite() && m.before.is_finite()) {
        return None;
    }
    let rate = shown.unit == "percent";
    let mut closes = m.closes.clone();
    let today = fit_closes(&mut closes, m.price, m.before, day_at(symbol, m.at), symbol.ends_with("=F"));
    let change = |from: f64| if rate { to(m.price - from, 3) } else { part(m.price / from - 1.0) };
    let day = change(m.before);
    let past: Vec<f64> = closes.iter().map(|c| c.1).collect();
    let usual = usual_day(&past, rate).map(|u| if rate { u } else { u / 100.0 });
    let times = usual.map(|u| to(day.abs() / u, 1));
    let mut all = closes.clone();
    all.push((today, m.price));
    let stamped: Vec<(i64, f64)> = all.iter().map(|c| (c.0 * DAY, c.1)).collect();
    let starts = start_closes(today * DAY, &stamped, &[]);
    Some(Read {
        row: MarketRow {
            symbol: symbol.into(),
            name: shown.name.into(),
            unit: shown.unit,
            value: tidy(m.price),
            at: utc(m.at),
            day,
            week: starts[1].map(change),
            month: starts[2].map(change),
            times,
            note: if day == 0.0 { None } else { extreme(&closes, m.price, day > 0.0, today) },
            line: graph(&all),
        },
        shown,
        at: m.at,
        record: times.filter(|t| *t >= 2.0).and_then(|_| record(&closes, day, rate, today)),
    })
}

/// "1,234.50", or "61,300" from ten thousand on.
fn money(x: f64) -> String {
    let text = if x >= 10_000.0 { format!("{x:.0}") } else { format!("{x:.2}") };
    let (whole, rest) = text.split_once('.').map_or((text.as_str(), String::new()), |(w, r)| (w, format!(".{r}")));
    let n = whole.len();
    let grouped: String = whole.chars().enumerate().flat_map(|(i, c)| (i > 0 && (n - i) % 3 == 0).then_some(',').into_iter().chain([c])).collect();
    grouped + &rest
}

/// A market's day in a sentence.
fn sentence(m: &Read) -> String {
    let (name, by, value) = (m.shown.called, m.row.day, m.row.value);
    let size = if m.rate() { format!("{:.2} points", by.abs()) } else { format!("{:.1}%", by.abs() * 100.0) };
    let now = match m.row.unit {
        "USD" if m.shown.symbol == "NZDUSD=X" => format!(" to {:.1} US cents", value * 100.0),
        "AUD" => format!(" to {:.1} Australian cents", value * 100.0),
        "USD" => format!(" to US${}", money(value)),
        "percent" => format!(" to {value:.2}%"),
        _ => String::new(),
    };
    if by.abs() < if m.rate() { 0.005 } else { 0.0005 } {
        return format!("{name} hardly moved.");
    }
    match &m.record {
        Some(r) => format!("{name} had {r}, {} {size}{now}.", if by > 0.0 { "rising" } else { "falling" }),
        None => format!("{name} {} {size}{now}.", if by > 0.0 { "rose" } else { "fell" }),
    }
}

/// The headline and up to two more sentences. The biggest unusual day leads, else the market
/// that has just closed.
pub fn summary(kind: When, markets: &[Read], now: i64) -> Summary {
    let fresh: Vec<&Read> = markets.iter().filter(|m| m.fresh(now)).collect();
    let mut order: Vec<&Read> = fresh.iter().filter(|m| m.big()).copied().collect();
    order.sort_by(|a, b| b.row.times.partial_cmp(&a.row.times).unwrap_or(std::cmp::Ordering::Equal));
    let usual: &[&str] = match kind {
        When::AsxClose => &["^NZ50", "^AXJO", "NZDUSD=X"],
        _ => &["^GSPC", "NZDUSD=X", "^NZ50"],
    };
    order.extend(usual.iter().filter_map(|s| fresh.iter().find(|m| m.shown.symbol == *s)));
    order.extend(fresh.iter());
    // One of each pair that moves together.
    let group = |m: &Read| match m.shown.symbol {
        "^IXIC" => "^GSPC",
        "NZDAUD=X" => "NZDUSD=X",
        s => s,
    };
    let mut said = HashSet::new();
    order.retain(|m| said.insert(group(m)));
    let mut lines = order.into_iter().take(3).map(sentence);
    let head = lines.next().unwrap_or_else(|| "The share markets are shut.".into());
    let more = lines.collect::<Vec<_>>().join(" ");
    Summary { head, more: (!more.is_empty()).then_some(more) }
}

/// A market's big day by sector and company. `names` are the members', in the breakdown's order;
/// `other` is what members without a sector are filed under. What the parts leave unexplained of
/// the market's own move goes into "Others", so that they add up to it.
pub fn take_apart(symbol: &str, day: f64, b: &Breakdown, names: &[(String, Option<f64>)], other: &str, approximate: bool) -> Apart {
    let mut sectors: Vec<Piece> = b.sectors.iter().filter(|s| s.sector != other).filter_map(|s| Some(Piece { name: s.sector.clone(), points: part(s.contribution?), change: s.change.map(part) })).collect();
    let bigger = |a: &Piece, b: &Piece| b.points.abs().total_cmp(&a.points.abs());
    sectors.sort_by(bigger);
    let rest = part(day - sectors.iter().map(|s| s.points).sum::<f64>());
    if rest != 0.0 {
        sectors.push(Piece { name: "Others".into(), points: rest, change: None });
    }
    let mut companies: Vec<Piece> = names.iter().zip(&b.contribution).filter_map(|((n, change), c)| Some(Piece { name: n.clone(), points: part((*c)?), change: change.map(part) })).collect();
    companies.sort_by(bigger);
    companies.truncate(COUNTED_MOST);
    Apart { symbol: symbol.into(), approximate, sectors, companies }
}

/// The markets to take apart, the most unusual first.
pub fn biggest(markets: &[Read], now: i64) -> Vec<&Read> {
    let mut big: Vec<&Read> = markets.iter().filter(|m| m.to_take_apart(now)).collect();
    big.sort_by(|a, b| b.row.times.partial_cmp(&a.row.times).unwrap_or(std::cmp::Ordering::Equal));
    big.truncate(MOST_BIG);
    big
}

// ── Companies ────────────────────────────────────────────────────────────

/// A member of an index that moved enough to look at.
#[derive(Debug, Clone, Default)]
pub struct Mover {
    pub symbol: String,
    /// As people say it.
    pub name: String,
    /// Its index.
    pub market: String,
    pub sector: Option<String>,
    pub at: i64,
    pub price: f64,
    pub day: f64,
    /// Its part of the index.
    pub weight: f64,
    /// The trading day of its price and its closes before that, oldest first (see [`fit_closes`]).
    pub today: i64,
    pub closes: Vec<(i64, f64)>,
}

impl Mover {
    fn times(&self) -> Option<f64> {
        let c: Vec<f64> = self.closes.iter().map(|c| c.1).collect();
        usual_day(&c, false).map(|u| self.day.abs() * 100.0 / u)
    }
}

/// The companies that get a place of their own, then the other large risers and fallers of each
/// market. The more unusual the move and the bigger the company, the earlier.
pub fn choose(mut all: Vec<Mover>, markets: &[&str]) -> (Vec<(Mover, f64)>, Vec<Also>) {
    all.retain(|m| m.day.abs() >= COMPANY_LEAST);
    let score = |m: &Mover, times: f64| times.min(10.0) * (1.0 + 10.0 * m.weight);
    let mut told: Vec<(Mover, f64)> = all.iter().filter_map(|m| m.times().filter(|t| *t >= BIG).map(|t| (m.clone(), t))).collect();
    told.sort_by(|a, b| score(&b.0, b.1).total_cmp(&score(&a.0, a.1)).then(a.0.symbol.cmp(&b.0.symbol)));
    // A company listed twice, on two exchanges or with two kinds of share, is told once.
    let mut names = HashSet::new();
    told.retain(|m| names.insert(m.0.name.to_lowercase()));
    let mut from: BTreeMap<String, usize> = BTreeMap::new();
    let (first, more): (Vec<_>, Vec<_>) = told.into_iter().partition(|m| {
        let n = from.entry(m.0.market.clone()).or_default();
        *n += 1;
        *n <= FROM_ONE
    });
    let mut told: Vec<_> = first.into_iter().chain(more).take(MOST_COMPANIES).collect();
    told.sort_by(|a, b| score(&b.0, b.1).total_cmp(&score(&a.0, a.1)).then(a.0.symbol.cmp(&b.0.symbol)));

    let mut names: HashSet<String> = told.iter().map(|m| m.0.name.to_lowercase()).collect();
    all.sort_by(|a, b| b.day.abs().total_cmp(&a.day.abs()).then(a.symbol.cmp(&b.symbol)));
    let also = markets
        .iter()
        .map(|k| Also { market: k.to_string(), companies: all.iter().filter(|m| m.market == *k && names.insert(m.name.to_lowercase())).take(MOST_ALSO).map(|m| Short { name: m.name.clone(), day: part(m.day) }).collect() })
        .filter(|a| !a.companies.is_empty())
        .collect();
    (told, also)
}

/// A chosen company's move split into its market's, its sector's and its own part.
pub fn company(m: &Mover, times: f64, index: Option<f64>, sector: Option<f64>, index_closes: &[(i64, f64)], story: Option<Told>, event: Option<String>) -> Company {
    let day = part(m.day);
    let parts = index.map(|i| {
        let p = split(m.day, i, sector, beta(&m.closes, index_closes).unwrap_or(1.0));
        let (market, sector) = (part(p.market), p.sector.map(part));
        // What is left after rounding, so that the three add up.
        Parts { market, sector, own: part(day - market - sector.unwrap_or(0.0)) }
    });
    let mut all = m.closes.clone();
    all.push((m.today, m.price));
    Company { symbol: m.symbol.clone(), name: m.name.clone(), market: m.market.clone(), sector: m.sector.clone(), at: utc(m.at), day, times: Some(to(times, 1)), parts, line: graph(&all), story, event }
}

// ── The economy ──────────────────────────────────────────────────────────

/// A release in everyday words; the feed's own title where there are none for it.
fn plain(title: &str, kind: Kind) -> String {
    if kind == Kind::Rates {
        return "Interest rate decision".into();
    }
    let t = title.to_lowercase();
    let has = |w: &str| t.contains(w);
    if has("meeting minutes") {
        return "Notes of the last interest rate meeting".into();
    }
    let over = |s: &str| match () {
        _ if has("m/m") => format!("{s} over the month"),
        _ if has("q/q") => format!("{s} over the quarter"),
        _ if has("y/y") || has("q/y") => format!("{s} over the year"),
        _ => s.to_string(),
    };
    // Only plain names: "GDP Price Index" and "Inflation Expectations" are other things.
    let bare: String = t.split_whitespace().filter(|w| !w.contains('/') && !["prelim", "flash", "estimate", "final", "advance", "revised", "national"].contains(w)).collect::<Vec<_>>().join(" ");
    match bare.as_str() {
        "cpi" => over("Inflation"),
        "core cpi" | "trimmed mean cpi" => over("Core inflation"),
        "core pce price index" => over("Core inflation (PCE)"),
        "pce price index" => over("Inflation (PCE)"),
        "ppi" => over("Producer prices"),
        "gdp" => over("Economic growth"),
        "unemployment rate" => "Unemployment".into(),
        "non-farm employment change" | "employment change" => over("New jobs"),
        "average hourly earnings" => over("Hourly pay"),
        "unemployment claims" => "New unemployment claims".into(),
        "retail sales" => over("Retail sales"),
        "us inflation (cpi)" => "Inflation".into(),
        "us jobs report (payrolls, unemployment)" => "Jobs figures".into(),
        _ => title.split_whitespace().map(|w| match w {
            "m/m" => "(month)",
            "q/q" => "(quarter)",
            "y/y" | "q/y" => "(year)",
            w => w,
        }).collect::<Vec<_>>().join(" "),
    }
}

fn nearness(country: &str) -> Option<usize> {
    COUNTRIES.iter().position(|c| *c == country)
}

/// The figures that came out between two moments, the most important first. `note` gives a line
/// on each: how it compares and what the currency did.
pub fn results(events: &[Event], from: i64, now: i64, note: impl Fn(&Event) -> Option<String>) -> Vec<Figure> {
    let out = |e: &&Event| match e.at {
        Some(t) => t > from && t <= now,
        None => e.date > nz_date(from) && e.date <= nz_date(now),
    };
    let mut all: Vec<(&Event, usize)> = events
        .iter()
        .filter(|e| e.symbol.is_none() && matches!(e.kind, Kind::Data | Kind::Rates) && e.actual.is_some() && e.impact >= 2)
        .filter(out)
        .filter_map(|e| Some((e, nearness(&e.country)?)))
        .collect();
    all.sort_by_key(|(e, n)| (std::cmp::Reverse(e.impact), *n, std::cmp::Reverse(e.at)));
    all.truncate(MOST_RESULTS);
    all.into_iter()
        .filter_map(|(e, _)| {
            Some(Figure {
                title: plain(&e.title, e.kind),
                country: e.country.clone(),
                period: e.period.clone(),
                at: e.at.map(utc),
                impact: e.impact,
                actual: e.actual.clone()?,
                forecast: e.forecast.clone(),
                previous: e.previous.clone(),
                revised: e.revised.clone(),
                note: note(e),
            })
        })
        .collect()
}

/// How a figure compares with what was expected, and what the currency did that day (as a
/// fraction) when that is worth a word.
pub fn beside_forecast(e: &Event, past: &[(String, String)], currency: Option<(&str, f64)>) -> Option<String> {
    let (actual, forecast) = (e.actual.as_ref()?, e.forecast.as_ref()?);
    let than = match crate::releases::surprise(actual, forecast, past) {
        Some(b) if b > 0.0 => "Higher than expected.",
        Some(_) => "Lower than expected.",
        None => return Some("Much as expected.".into()),
    };
    let moved = currency.filter(|c| c.1.abs() >= 0.003).map(|(n, c)| format!(" {n} {} {:.1}% that day.", if c > 0.0 { "rose" } else { "fell" }, c.abs() * 100.0));
    Some(format!("{than}{}", moved.unwrap_or_default()))
}

/// The next important releases and rate decisions, one line for each subject and day.
pub fn coming(events: &[Event], now: i64) -> Vec<Ahead> {
    let today = nz_date(now);
    let mut all: Vec<&Event> = events
        .iter()
        .filter(|e| e.symbol.is_none() && matches!(e.kind, Kind::Data | Kind::Rates) && e.actual.is_none() && e.impact >= 3 && nearness(&e.country).is_some())
        .filter(|e| e.at.map_or(e.date >= today, |t| t > now))
        .collect();
    all.sort_by_key(|e| (e.date, e.at.unwrap_or(i64::MAX), nearness(&e.country)));
    // "Inflation over the month" and "over the year" come out together.
    let subject = |e: &Event| {
        let t = plain(&e.title, e.kind);
        let t = t.split(" over the ").next().unwrap_or(&t).trim_start_matches("Core ").replace(" (PCE)", "");
        if t == "inflation" { "Inflation".into() } else if ["New jobs", "Unemployment", "Hourly pay"].contains(&t.as_str()) { "Jobs figures".to_string() } else { t }
    };
    let mut seen = HashSet::new();
    all.into_iter()
        .map(|e| Ahead { title: subject(e), country: e.country.clone(), day: e.date, at: e.at.map(utc), impact: e.impact })
        .filter(|a| seen.insert((a.title.clone(), a.country.clone(), a.day)))
        .take(MOST_COMING)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::market::{breakdown, Input};

    fn at(s: &str) -> i64 {
        DateTime::parse_from_rfc3339(s).unwrap().timestamp()
    }

    /// 7 January 2031, a Tuesday, as a trading day.
    const TODAY: i64 = 22_286;

    /// Closes on each of the days before TODAY that go up and down by half a percent.
    fn wobble(n: i64) -> Vec<(i64, f64)> {
        (1..=n).rev().map(|i| (TODAY - i, if i % 2 == 0 { 100.5 } else { 100.0 })).collect()
    }

    fn read(symbol: &str, price: f64, closes: Vec<(i64, f64)>) -> Read {
        read_market(symbol, &Priced { price, before: 100.0, at: at("2031-01-07T21:00:00Z"), closes }).unwrap()
    }

    #[test]
    fn set_times_follow_the_exchanges_clocks() {
        assert_eq!(date_of(TODAY).to_string(), "2031-01-07");
        // 45 minutes after New York's close, in winter and in summer.
        assert_eq!(utc(last_set("^GSPC", at("2031-01-08T03:00:00Z")).1), "2031-01-07T21:45:00Z");
        assert_eq!(utc(last_set("^GSPC", at("2031-07-09T03:00:00Z")).1), "2031-07-08T20:45:00Z");
        assert_eq!(utc(next_set(at("2031-01-07T21:46:00Z"))), "2031-01-08T05:45:00Z");
        assert_eq!(utc(next_set(at("2031-01-08T05:45:00Z"))), "2031-01-08T21:45:00Z");
        // After New York's Friday comes Sydney's Monday.
        assert_eq!(utc(next_set(at("2031-01-10T21:45:00Z"))), "2031-01-13T05:45:00Z");
    }

    #[test]
    fn at_most_four_files_a_day() {
        // 5 am in New Zealand: both set files are still to come.
        let night = at("2031-01-07T16:00:00Z");
        assert!(room_for_extra(&[(night - DAY, false)], night));
        assert!(room_for_extra(&[(night - 3600, true)], night));
        assert!(!room_for_extra(&[(night - 3600, true), (night - 1800, true)], night));
        // Switched on earlier that day, so one extra fills it.
        assert!(!room_for_extra(&[(night - 3600, false), (night - 1800, true)], night));
    }

    #[test]
    fn a_market_on_a_bad_day() {
        let mut c = wobble(300);
        // As low, and as bad a day, in late November.
        c[260] = (c[260].0, 97.0);
        let m = read("^GSPC", 98.0, c);
        assert_eq!((m.row.day, m.row.week, m.row.unit), (-0.02, Some(-0.02), "points"));
        assert!((m.row.times.unwrap() - 3.8).abs() < 0.11, "{:?}", m.row.times);
        assert_eq!(m.row.note.as_deref(), Some("Lowest since 28 November"));
        let line = m.row.line.as_ref().unwrap();
        assert_eq!((line.closes.len(), line.closes[22], line.to), (23, 98.0, date_of(TODAY)));
        let now = at("2031-01-07T21:50:00Z");
        assert!(m.to_take_apart(now) && !m.to_take_apart(now + 3 * DAY));
        let s = summary(When::UsClose, &[m, read("NZDUSD=X", 100.2, wobble(300)), read("^IXIC", 97.0, wobble(300))], now);
        assert_eq!(s.head, "The Nasdaq had its worst day in more than a year, falling 3.0%.");
        assert_eq!(s.more.as_deref(), Some("The NZ dollar rose 0.2% to 10020.0 US cents."));
    }

    #[test]
    fn rates_move_in_points_and_quiet_days_are_quiet() {
        let c: Vec<(i64, f64)> = wobble(100).into_iter().map(|(d, c)| (d, 4.0 + (c - 100.0) / 10.0)).collect();
        let m = read_market("^TNX", &Priced { price: 4.2, before: 4.0, at: at("2031-01-07T21:00:00Z"), closes: c }).unwrap();
        assert_eq!((m.row.day, m.row.week, m.row.unit, m.row.times), (0.2, Some(0.2), "percent", Some(4.0)));
        assert!(!m.to_take_apart(m.at));
        assert_eq!(sentence(&m), "The US 10-year interest rate rose 0.20 points to 4.20%.");
        let quiet = read("^NZ50", 100.01, wobble(10));
        assert_eq!((quiet.row.times, quiet.row.line.is_none(), quiet.row.note.is_none()), (None, true, true));
        assert_eq!(sentence(&quiet), "The NZX 50 hardly moved.");
        assert!(read_market("^GSPC", &Priced { price: f64::NAN, before: 1.0, ..Default::default() }).is_none());
        assert_eq!(money(1_234_567.0), "1,234,567");
        assert_eq!(money(71.204), "71.20");
        assert_eq!((tidy(6712.34567), tidy(0.584123456), tidy(61_234.56)), (6712.35, 0.584123, 61234.6));
    }

    #[test]
    fn the_parts_add_up_to_the_market() {
        let m = |sector: &str, weight: f64, change: f64| Input { sector: sector.into(), weight, change: Some(change), value: None };
        let all = [m("Technology", 0.5, -0.04), m("Energy", 0.3, 0.01), m("Other", 0.2, -0.01)];
        let names: Vec<_> = all.iter().enumerate().map(|(i, x)| (format!("Example {i}"), x.change)).collect();
        let a = take_apart("^GSPC", -0.0201, &breakdown(&all), &names, "Other", true);
        assert_eq!(a.sectors.iter().map(|s| s.name.as_str()).collect::<Vec<_>>(), ["Technology", "Energy", "Others"]);
        assert!((a.sectors.iter().map(|s| s.points).sum::<f64>() + 0.0201).abs() < 1e-9);
        assert_eq!((a.companies[0].name.as_str(), a.companies[0].change), ("Example 0", Some(-0.04)));
    }

    #[test]
    fn a_currency_day_ends_where_the_next_begins() {
        // Bars hold each day's first rate; day 5's is live.
        let bars = [(1, 0.60), (2, 0.61), (3, 0.62), (4, 0.63), (5, 0.70)];
        let c = currency_closes(&bars, 5, Some(0.64));
        assert_eq!(c, [(1, 0.61), (2, 0.62), (3, 0.63), (4, 0.64)]);
        assert!((currency_move(&c, 3).unwrap() - (0.63 / 0.62 - 1.0)).abs() < 1e-12);
        assert_eq!(currency_closes(&bars, 5, None).last(), Some(&(3, 0.63)));
        assert!(currency_move(&c, 1).is_none() && currency_move(&c, 5).is_none());
    }

    #[test]
    fn closes_fit_the_day_they_are_compared_with() {
        // 20,805 is a Friday. Before the opening: the price is still Thursday's.
        let days = [(20_803, 10.0), (20_804, 11.0)];
        let mut c = days.to_vec();
        assert_eq!((fit_closes(&mut c, 11.0, 10.0, 20_805, true), c.len()), (20_804, 1));
        // A dividend of 1, and a future whose bars are of another contract: the past comes along.
        let mut c = days.to_vec();
        assert_eq!(fit_closes(&mut c, 10.5, 9.9, 20_805, true), 20_805);
        assert!((c[1].1 - 9.9).abs() < 1e-9 && (c[0].1 - 9.0).abs() < 1e-9);
        // An unchanged price, a missing day and an index stay as they are.
        for (price, before, today, rebase) in [(11.0, 11.0, 20_805, true), (10.5, 9.9, 20_808, true), (10.5, 9.9, 20_805, false)] {
            let mut c = days.to_vec();
            assert_eq!((fit_closes(&mut c, price, before, today, rebase), &c[..]), (today, &days[..]));
        }
        // In a row, the last close but one is the one the day's change is from.
        let r = read_market("BZ=F", &Priced { price: 105.0, before: 95.0, at: at("2031-01-07T21:00:00Z"), closes: wobble(200) }).unwrap().row;
        let line = r.line.unwrap().closes;
        assert!((r.value / line[line.len() - 2] - 1.0 - r.day).abs() < 1e-5, "{line:?}");
    }

    #[test]
    fn unusual_companies_first_and_each_once() {
        let m = |symbol: &str, name: &str, market: &str, day: f64, weight: f64| Mover { symbol: symbol.into(), name: name.into(), market: market.into(), day, weight, price: 100.0 * (1.0 + day), at: at("2031-01-07T21:00:00Z"), closes: wobble(200), ..Default::default() };
        let mut all: Vec<Mover> = (0..7).map(|i| m(&format!("ZZ{i}"), &format!("Example {i}"), "^GSPC", 0.05 - i as f64 * 0.002, 0.0)).collect();
        // Small but unusual in New Zealand, a second kind of share, too small a move, and one too new to judge.
        all.extend([m("ZZA.NZ", "Sample", "^NZ50", -0.022, 0.0), m("ZZ0B", "Example 0", "^GSPC", 0.05, 0.0), m("ZZL", "Quiet", "^GSPC", 0.019, 0.1)]);
        all.push(Mover { closes: wobble(20), ..m("ZZN", "Newcomer", "^GSPC", 0.3, 0.0) });
        let (told, also) = choose(all, &["^GSPC", "^NZ50"]);
        let names: Vec<&str> = told.iter().map(|m| m.0.name.as_str()).collect();
        assert_eq!(names, ["Example 0", "Example 1", "Example 2", "Example 3", "Example 4", "Sample"]);
        assert_eq!(also.len(), 1);
        assert_eq!(also[0].companies.iter().map(|c| c.name.as_str()).collect::<Vec<_>>(), ["Newcomer", "Example 5", "Example 6"]);

        let c = company(&told[0].0, told[0].1, Some(0.01), Some(0.02), &wobble(200), None, None);
        let p = c.parts.unwrap();
        assert!((p.market + p.sector.unwrap() + p.own - c.day).abs() < 1e-9);
        assert_eq!(c.line.unwrap().closes.last(), Some(&105.0));
    }

    #[test]
    fn figures_out_and_coming() {
        let ev = |title: &str, country: &str, when: &str, impact: u8, actual: Option<&str>| {
            let t = at(when);
            Event { at: Some(t), actual: actual.map(String::from), forecast: Some("2.7%".into()), ..Event::new(nz_date(t), country, title, if title.contains("Rate") && !title.contains("Un") { Kind::Rates } else { Kind::Data }, impact, "test") }
        };
        let now = at("2031-01-07T21:50:00Z");
        let all = [
            ev("CPI y/y", "US", "2031-01-07T13:30:00Z", 3, Some("2.9%")),
            ev("Consumer Confidence", "EU", "2031-01-07T10:00:00Z", 1, Some("1")),
            ev("Unemployment Rate", "NZ", "2031-01-07T10:00:00Z", 3, Some("5%")),
            ev("CPI y/y", "AU", "2031-01-05T13:30:00Z", 3, Some("3%")),
            ev("Core CPI m/m", "GB", "2031-01-09T07:00:00Z", 3, None),
            ev("CPI y/y", "GB", "2031-01-09T07:00:00Z", 3, None),
            ev("Official Cash Rate", "NZ", "2031-01-08T01:00:00Z", 3, None),
            ev("PPI m/m", "US", "2031-01-08T13:30:00Z", 2, None),
        ];
        let r = results(&all, now - DAY, now, |e| beside_forecast(e, &[], Some(("The US dollar", 0.006))));
        assert_eq!(r.iter().map(|f| (f.title.as_str(), f.country.as_str())).collect::<Vec<_>>(), [("Unemployment", "NZ"), ("Inflation over the year", "US")]);
        assert_eq!(r[1].note.as_deref(), Some("Higher than expected. The US dollar rose 0.6% that day."));
        let c = coming(&all, now);
        assert_eq!(c.iter().map(|f| (f.title.as_str(), f.country.as_str(), f.day.to_string())).collect::<Vec<_>>(), [("Interest rate decision", "NZ", "2031-01-08".to_string()), ("Inflation", "GB", "2031-01-09".to_string())]);
        assert_eq!(plain("GDP Price Index q/q", Kind::Data), "GDP Price Index (quarter)");
    }
}

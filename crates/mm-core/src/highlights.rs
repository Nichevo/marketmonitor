//! The Highlights page: of everything the app knows, the few things worth a look today. Each rule
//! turns one kind of news into a plain headline and a line on why it matters; [`pick`] puts the
//! most important first, joins what belongs together, and never shows more than [`MOST`].

use crate::brief::Item;
use crate::calendar::{Event, Kind as On};
use crate::holdings::Mix;
use crate::rebalance::{self, Lean, Side, Third, What};
use chrono::{NaiveDate, TimeZone};
use serde::Serialize;
use std::collections::BTreeMap;

pub const MOST: usize = 10;
/// Days that a point stays away after it was ticked off. If it still holds then, it comes back.
pub const REST: i64 = 30;
/// A move is unusual from this many times the usual day's on.
const UNUSUAL: f64 = 3.0;
/// The first and last part of its own past that counts as far out, for a bet in the futures.
const FAR: f64 = 0.02;
/// The same for the crowd's measures, which are fewer.
const EDGE: f64 = 0.05;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Tone {
    Up,
    Down,
    /// Unusual, or something to look over.
    Check,
    Ahead,
    News,
}

/// What a point is about. Points of one kind are joined when there are many.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Mine,
    Level,
    Stopped,
    Move,
    Market,
    Results,
    Rates,
    Data,
    Announced,
    Limit,
    Stress,
    Funds,
    Index,
    Crowd,
    Bets,
    Short,
    Range,
    Insider,
    Rating,
    Congress,
    Sector,
    Economy,
    App,
}

/// What happens to the points of a kind that don't get a place of their own.
enum Rest {
    /// One more point for all of them: "5 more companies ...", and the page that lists them.
    Joined(&'static str, &'static str),
    /// Named in the last one's explanation.
    Also,
    /// Left to the page they come from.
    Left,
}

impl Kind {
    /// How many get a place of their own, and what becomes of the others.
    fn room(self) -> (usize, Rest) {
        match self {
            Kind::Move => (3, Rest::Joined("more companies moved far more than usual", "SCAN")),
            Kind::Market => (2, Rest::Joined("more markets moved far more than usual", "WORK")),
            Kind::Results => (2, Rest::Joined("more companies report results this week", "CAL")),
            Kind::Announced => (2, Rest::Joined("more companies told the exchange something important", "ANN")),
            Kind::Level => (3, Rest::Joined("more price levels were reached", "ALERTS")),
            Kind::Rates | Kind::Economy => (2, Rest::Left),
            _ => (1, Rest::Also),
        }
    }
}

/// Something worth a line, before it is known what else there is.
#[derive(Debug, Clone, PartialEq)]
pub struct Found {
    /// Stays the same for as long as it is the same piece of news.
    pub id: String,
    pub kind: Kind,
    pub tone: Tone,
    pub weight: f64,
    pub head: String,
    pub why: String,
    /// A few words for when it is only named with others.
    pub short: String,
    /// The command that opens the page about it.
    pub cmd: String,
    /// About a share you own.
    pub mine: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Point {
    /// Every piece of news in it: ticking it off ticks them all.
    pub ids: Vec<String>,
    pub kind: Kind,
    pub tone: Tone,
    pub head: String,
    pub why: String,
    pub cmd: String,
    pub mine: bool,
    /// Ticked off today.
    pub done: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Picked {
    pub points: Vec<Point>,
    /// Smaller things that had no room.
    pub left: usize,
}

/// Names after one another, with the rest counted.
fn listed(all: &[String], most: usize) -> String {
    let more = all.len().saturating_sub(most);
    let named = all[..all.len() - more].join(", ");
    if more > 0 { format!("{named} and {more} more") } else { named }
}

/// The points to show, the most important first. `looked` has the day (since 1970) each piece of
/// news was ticked off: those ticked today stay in their place, earlier ones are gone.
pub fn pick(mut found: Vec<Found>, looked: &BTreeMap<String, i64>, today: i64) -> Picked {
    found.retain(|f| looked.get(&f.id).is_none_or(|d| *d >= today || today - d >= REST));
    let done = |id: &String| looked.get(id).is_some_and(|d| *d >= today);
    found.sort_by(|a, b| b.weight.total_cmp(&a.weight).then(a.id.cmp(&b.id)));
    let mut kinds: BTreeMap<Kind, Vec<Found>> = BTreeMap::new();
    for f in found {
        let of = kinds.entry(f.kind).or_default();
        if !of.iter().any(|x| x.id == f.id) {
            of.push(f);
        }
    }
    let mut out: Vec<(f64, Point)> = vec![];
    for (kind, mut all) in kinds {
        let (own, rest) = kind.room();
        // One that is over is no crowd: it gets its own place, not "1 more".
        let own = if matches!(rest, Rest::Joined(..)) && all.len() == own + 1 { own + 1 } else { own };
        let others = all.split_off(own.min(all.len()));
        let mut points: Vec<(f64, Point)> = all
            .into_iter()
            .map(|f| (f.weight, Point { done: done(&f.id), ids: vec![f.id], kind, tone: f.tone, head: f.head, why: f.why, cmd: f.cmd, mine: f.mine }))
            .collect();
        if !others.is_empty() {
            let named: Vec<String> = others.iter().map(|f| f.short.clone()).collect();
            let ids: Vec<String> = others.iter().map(|f| f.id.clone()).collect();
            match rest {
                Rest::Joined(what, cmd) => {
                    let tone = if others.iter().all(|f| f.tone == others[0].tone) { others[0].tone } else { Tone::Check };
                    let mine = others.iter().any(|f| f.mine);
                    points.push((others[0].weight, Point { done: ids.iter().all(done), ids, kind, tone, head: format!("{} {what}", others.len()), why: format!("{}.", listed(&named, 6)), cmd: cmd.into(), mine }));
                }
                Rest::Also => {
                    if let Some((_, p)) = points.last_mut() {
                        p.why = format!("{} Also: {}.", p.why, listed(&named, 4)).trim().to_string();
                        p.done = p.done && ids.iter().all(done);
                        p.ids.extend(ids);
                    }
                }
                Rest::Left => {}
            }
        }
        out.extend(points);
    }
    out.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.1.ids[0].cmp(&b.1.ids[0])));
    let left = out.len().saturating_sub(MOST);
    out.truncate(MOST);
    Picked { points: out.into_iter().map(|x| x.1).collect(), left }
}

// ── Words ────────────────────────────────────────────────────────────────

/// "today", "tomorrow", "on Thursday" or "on 14 January".
pub fn when(date: NaiveDate, today: NaiveDate) -> String {
    match (date - today).num_days() {
        0 => "today".into(),
        1 => "tomorrow".into(),
        2..=6 => format!("on {}", date.format("%A")),
        _ => format!("on {}", date.format("%-d %B")),
    }
}

/// The time in New Zealand: "8:00 am".
fn clock(at: i64) -> String {
    chrono_tz::Pacific::Auckland.timestamp_opt(at, 0).single().map(|t| t.format("%-I:%M %P").to_string()).unwrap_or_default()
}

/// A company's name as people say it, without "Limited" or "Inc.".
pub fn called(name: &str) -> String {
    const FORMS: [&str; 16] = ["inc", "incorporated", "corporation", "corp", "limited", "ltd", "plc", "company", "co", "nv", "sa", "ag", "se", "asa", "ab", "llc"];
    let bare = |w: &str| w.chars().filter(|c| c.is_alphanumeric()).collect::<String>().to_lowercase();
    let mut words: Vec<&str> = name.split_whitespace().collect();
    let all = words.len();
    while words.len() > 1 && words.last().is_some_and(|w| FORMS.contains(&bare(w).as_str())) {
        words.pop();
    }
    // "Example & Company" is a name, and so is "The Example".
    if words.last().is_some_and(|w| ["&", "and"].contains(w)) || words.is_empty() {
        return name.trim().into();
    }
    if words.len() < all && words.len() > 1 && words[0] == "The" {
        words.remove(0);
    }
    words.join(" ").trim_end_matches(',').into()
}

fn size(x: f64) -> String {
    let x = x.abs();
    if x >= 9.95 { format!("{x:.0}%") } else { format!("{x:.1}%") }
}

fn did(x: f64) -> &'static str {
    if x > 0.0 { "rose" } else { "fell" }
}

/// Room for one full stop, whatever the text ends with.
fn stop(s: &str) -> String {
    let s = s.trim().trim_end_matches('.');
    if s.is_empty() { String::new() } else { format!("{s}.") }
}

fn joined(parts: &[String]) -> String {
    parts.iter().filter(|p| !p.is_empty()).cloned().collect::<Vec<_>>().join(" ")
}

// ── Prices ───────────────────────────────────────────────────────────────

/// The usual size of a day's move over the last year, up or down: percent, or points for an
/// interest rate. Needs three months of closes.
pub fn usual_day(closes: &[f64], points: bool) -> Option<f64> {
    let from = closes.len().saturating_sub(251);
    let moves: Vec<f64> = closes[from..].windows(2).filter(|w| w[0] > 0.0).map(|w| if points { (w[1] - w[0]).abs() } else { (w[1] / w[0] - 1.0).abs() * 100.0 }).collect();
    let usual = moves.iter().sum::<f64>() / moves.len().max(1) as f64;
    (moves.len() >= 60 && usual > 0.0).then_some(usual)
}

/// A price's last trading day.
#[derive(Debug, Clone, Default)]
pub struct Moved<'a> {
    pub symbol: &'a str,
    pub name: &'a str,
    /// A company's share, against an index, a currency or a commodity.
    pub company: bool,
    pub mine: bool,
    pub price: f64,
    pub before: f64,
    /// An interest rate, which moves in points and not in percent.
    pub rate: bool,
    /// Closes up to the day before.
    pub closes: &'a [f64],
    pub day: NaiveDate,
    /// Its market and what that did, in percent.
    pub market: Option<(&'a str, f64)>,
    /// What came out about it in those days.
    pub news: Option<String>,
}

/// A move far bigger than the share or market makes on a usual day.
pub fn moved(m: &Moved) -> Option<Found> {
    if m.before <= 0.0 || m.price <= 0.0 {
        return None;
    }
    let by = if m.rate { m.price - m.before } else { (m.price / m.before - 1.0) * 100.0 };
    let usual = usual_day(m.closes, m.rate);
    let times = usual.map(|u| by.abs() / u);
    let least = match (m.rate, m.company) {
        (true, _) => 0.08,
        (_, true) => 2.0,
        _ => 0.7,
    };
    let enough = match times {
        Some(t) => t >= UNUSUAL && by.abs() >= least,
        // Too new to say what is usual.
        None => m.company && by.abs() >= 10.0,
    };
    if !enough {
        return None;
    }
    let (amount, short) = if m.rate { (format!("{:.2} points, to {:.2}%", by.abs(), m.price), format!("{:+.2} points", by)) } else { (size(by), format!("{}{}", if by > 0.0 { "+" } else { "−" }, size(by))) };
    let much = times.map(|t| format!(", about {} times its usual day", if t >= 9.5 { "ten or more".into() } else { format!("{t:.0}") })).unwrap_or_default();
    // Bitcoin and the like trade every day; the rest are told by their own exchange's day.
    let on = format!("{}'s trading", m.day.format("%A"));
    let beside = m.market.map(|(n, c)| if c.abs() < 0.05 { format!("The {n} hardly moved.") } else { format!("The {n} {} {}.", did(c), size(c)) }).unwrap_or_default();
    Some(Found {
        id: format!("move|{}|{}|{}", m.symbol, m.day, if by > 0.0 { "up" } else { "down" }),
        kind: if m.company { Kind::Move } else { Kind::Market },
        tone: if by > 0.0 { Tone::Up } else { Tone::Down },
        // A whole market moves everything in it.
        weight: if m.company { 3.0 } else { 4.6 } + times.unwrap_or(UNUSUAL).min(10.0) * 0.2 + if m.rate { 0.0 } else { by.abs().min(20.0) * 0.05 } + if m.mine { 2.5 } else { 0.0 },
        head: format!("{} {} {amount}", m.name, did(by)),
        why: joined(&[format!("In {on}{much}."), beside, m.news.as_deref().map(stop).unwrap_or_default()]),
        short: format!("{} {short}", m.name.trim_start_matches("The ")),
        cmd: if m.company { format!("WHY {}", m.symbol) } else { m.symbol.into() },
        mine: m.mine,
    })
}

/// A day's change in everything you hold, in percent; `most` is the share that did the most of
/// it, with its own change.
pub fn mine(day: NaiveDate, change: f64, most: Option<(&str, f64)>, index: Option<(&str, f64)>) -> Option<Found> {
    if change.abs() < 1.0 {
        return None;
    }
    let because = most.map(|(n, c)| format!("Mostly because {n} {} {}.", did(c), size(c))).unwrap_or_default();
    let beside = index.map(|(n, c)| format!("The {n} {} {} in NZ dollars.", did(c), size(c))).unwrap_or_default();
    Some(Found {
        id: format!("mine|{day}"),
        kind: Kind::Mine,
        tone: if change > 0.0 { Tone::Up } else { Tone::Down },
        weight: 6.0 + change.abs().min(5.0) * 0.5,
        head: format!("Your shares {} {} in a day", did(change), size(change)),
        why: joined(&[because, beside]),
        short: "your shares".into(),
        cmd: "MINE".into(),
        mine: true,
    })
}

/// What takes up more of your shares than the limits you set.
pub fn limits(mix: &Mix, company: f64, group: f64) -> Vec<Found> {
    let all = [(&mix.company, "one company", company, 4.4), (&mix.sector, "one sector", group, 3.4), (&mix.currency, "one currency", group, 3.0), (&mix.platform, "one platform", group, 2.8)];
    let one = |s: &crate::holdings::Slice, what: &str, limit: f64, weight: f64| Found {
        // Told again when it has grown by another 5 points.
        id: format!("limit|{what}|{}|{:.0}", s.name, (s.share * 20.0).floor()),
        kind: Kind::Limit,
        tone: Tone::Check,
        weight: weight + (s.share - limit).clamp(0.0, 0.5),
        head: if what == "one currency" { format!("{:.0}% of your shares are in {}", s.share * 100.0, s.name) } else { format!("{} is {:.0}% of your shares", called(&s.name), s.share * 100.0) },
        why: format!("Your limit for {what} is {:.0}%.", limit * 100.0),
        short: format!("{}{} {:.0}%", if what == "one currency" { "in " } else { "" }, called(&s.name), s.share * 100.0),
        cmd: "MINE".into(),
        mine: true,
    };
    all.iter().flat_map(|(slices, what, limit, weight)| slices.iter().filter(|s| s.over).map(|s| one(s, what, *limit, *weight))).collect()
}

// ── Dates ────────────────────────────────────────────────────────────────

/// A company's next results, when they are within a few days.
pub fn results(e: &Event, name: &str, mine: bool, today: NaiveDate) -> Option<Found> {
    let days = (e.date - today).num_days();
    let symbol = e.symbol.as_deref()?;
    if !(0..=5).contains(&days) {
        return None;
    }
    let expected = e.forecast.as_ref().and_then(|f| f.strip_prefix("EPS ")).map(|f| format!("Analysts expect earnings of {f} a share.")).unwrap_or_default();
    let sure = if e.confirmed { String::new() } else { "The date is an estimate.".into() };
    Some(Found {
        id: format!("results|{symbol}|{}", e.date),
        kind: Kind::Results,
        tone: Tone::Ahead,
        weight: 3.6 - days as f64 * 0.3 + if mine { 2.4 } else { 0.0 },
        head: format!("{name} reports results {}", when(e.date, today)),
        why: joined(&["Shares often jump or drop on the day.".into(), expected, sure]),
        short: format!("{name} {}", when(e.date, today).trim_start_matches("on ")),
        cmd: format!("DES {symbol}"),
        mine,
    })
}

/// Results that came out in the last few days.
pub fn reported(e: &Event, name: &str, mine: bool, today: NaiveDate) -> Option<Found> {
    let (symbol, came) = (e.symbol.as_deref()?, e.actual.as_ref()?);
    let days = (today - e.date).num_days();
    if !(0..=2).contains(&days) {
        return None;
    }
    let bare = |x: &str| x.trim_start_matches("EPS ").to_string();
    Some(Found {
        id: format!("reported|{symbol}|{}", e.date),
        kind: Kind::Results,
        tone: Tone::News,
        weight: 3.2 - days as f64 * 0.3 + if mine { 2.4 } else { 0.0 },
        head: format!("{name} reported its results"),
        why: format!("Earnings of {} a share{}.", bare(came), e.forecast.as_ref().map(|f| format!(", and analysts expected {}", bare(f))).unwrap_or_default()),
        short: format!("{name} (out)"),
        cmd: format!("DES {symbol}"),
        mine,
    })
}

fn bank(country: &str) -> Option<(&'static str, &'static str)> {
    Some(match country {
        "NZ" => ("New Zealand's Reserve Bank", "Mortgage and deposit rates follow it."),
        "US" => ("The US central bank (the Fed)", "It moves shares, bonds and the dollar everywhere."),
        "AU" => ("Australia's Reserve Bank", "It moves the Australian dollar and shares there."),
        "EU" => ("The European Central Bank", "It moves the euro and shares there."),
        "GB" => ("The Bank of England", "It moves the pound and shares there."),
        "JP" => ("The Bank of Japan", "It moves the yen, and sometimes markets everywhere."),
        "CA" => ("The Bank of Canada", "It moves the Canadian dollar and shares there."),
        _ => return None,
    })
}

/// What a big release is about, in everyday words.
fn plain(title: &str) -> Option<&'static str> {
    let t = title.to_lowercase();
    let has = |w: &[&str]| w.iter().any(|x| t.contains(x));
    Some(if has(&["cpi", "pce", "inflation"]) {
        "Inflation"
    } else if has(&["non-farm", "nonfarm", "payroll", "employment", "jobless", "labour market", "labor market"]) {
        "Jobs"
    } else if has(&["gdp"]) {
        "Growth (GDP)"
    } else {
        return None;
    })
}

/// Rate decisions within a week and the biggest figures of the next days, for the countries that
/// matter most here.
pub fn coming(events: &[Event], now: i64, today: NaiveDate) -> Vec<Found> {
    let mut out: Vec<Found> = vec![];
    for e in events.iter().filter(|e| e.symbol.is_none() && e.actual.is_none() && e.impact >= 3 && e.at.is_none_or(|t| t > now)) {
        let days = (e.date - today).num_days();
        let near = ["NZ", "US"].contains(&e.country.as_str());
        let time = e.at.map(|t| format!(", {}", clock(t))).unwrap_or_default();
        let expected = match (&e.forecast, &e.previous) {
            (Some(f), Some(p)) => format!("Expected: {f}, after {p}."),
            (Some(f), None) => format!("Expected: {f}."),
            _ => String::new(),
        };
        let place = if e.country == "NZ" { "New Zealand" } else { e.country.as_str() };
        let f = match e.kind {
            On::Rates if (0..=if near { 7 } else { 2 }).contains(&days) => {
                let Some((name, matters)) = bank(&e.country) else { continue };
                Found {
                    // Feeds differ on the title, never on the bank and the day.
                    id: format!("rates|{}|{}", e.country, e.date),
                    kind: Kind::Rates,
                    tone: Tone::Ahead,
                    weight: if near { 5.6 } else { 3.6 } - days as f64 * 0.25,
                    head: format!("{name} decides on interest rates {}{time}", when(e.date, today)),
                    why: joined(&[expected, matters.into()]),
                    short: format!("{name} {}", when(e.date, today)),
                    cmd: "ECON BANKS".into(),
                    mine: false,
                }
            }
            On::Data if (0..=3).contains(&days) && (near || e.country == "AU") => {
                let Some(about) = plain(&e.title) else { continue };
                Found {
                    id: format!("data|{}|{about}|{}", e.country, e.date),
                    kind: Kind::Data,
                    tone: Tone::Ahead,
                    weight: if near { 4.0 } else { 3.0 } - days as f64 * 0.3,
                    head: format!("{about} figures for {} come out {}{time}", if e.country == "AU" { "Australia" } else if e.country == "US" { "the US" } else { place }, when(e.date, today)),
                    why: joined(&[expected, "A surprise can move interest rates and shares.".into()]),
                    short: format!("{} {} {}", place, about.to_lowercase().replace("(gdp)", "(GDP)"), when(e.date, today)),
                    cmd: "CAL".into(),
                    mine: false,
                }
            }
            _ => continue,
        };
        if !out.iter().any(|x| x.id == f.id) {
            out.push(f);
        }
    }
    out
}

/// Balanced funds near a month's end, when shares have run well ahead of bonds or behind them.
/// `past` is what came of it before, `usual` any five trading days.
pub fn leaning(l: &Lean, end: NaiveDate, left: usize, past: Option<&Third>, usual: f64) -> Option<Found> {
    if l.side == Side::Little || !(1..=5).contains(&left) {
        return None;
    }
    let buy = l.side == Side::Buy;
    let gap = (l.shares - l.bonds).abs() * 100.0;
    let before = past.map(|t| format!("In past months like this, shares {} {} on average over the last five days ({:+.1}% is usual).", did(t.shares), size(t.shares * 100.0), usual * 100.0)).unwrap_or_default();
    Some(Found {
        id: format!("funds|{end}|{buy}"),
        kind: Kind::Funds,
        tone: Tone::Ahead,
        weight: 3.8,
        head: format!("Big funds may have to {} shares before the month ends", if buy { "buy" } else { "sell" }),
        why: joined(&[format!("US shares are {gap:.1} points {} bonds this month, and funds that keep a fixed mix put that right.", if buy { "behind" } else { "ahead of" }), before]),
        short: "funds rebalance at the month's end".into(),
        cmd: "REBAL".into(),
        mine: false,
    })
}

/// The days when index funds trade, within a few days.
pub fn index_days(from: NaiveDate) -> Vec<Found> {
    rebalance::trades(from - chrono::Duration::days(1), from + chrono::Duration::days(6))
        .iter()
        .filter(|t| !matches!(t.what, What::MonthEnd | What::QuarterEnd))
        .map(|t| (t, rebalance::event(t)))
        .filter(|(_, e)| (0..=4).contains(&(e.date - from).num_days()))
        .map(|(t, e)| Found {
            id: format!("index|{}|{:?}", t.day, t.what),
            kind: Kind::Index,
            tone: Tone::Ahead,
            weight: if e.country == "NZ" { 2.9 } else { 2.7 } - (e.date - from).num_days() as f64 * 0.1,
            head: format!("{} {}", e.title, when(e.date, from)),
            why: "Index funds all have to trade at that day's close. Single shares can jump for no other reason.".into(),
            short: format!("{} {}", e.title, when(e.date, from)),
            cmd: "REBAL".into(),
            mine: false,
        })
        .collect()
}

// ── What other people do ─────────────────────────────────────────────────

/// What a crowd measure means at the top and the bottom of its own past.
const MOODS: [(&str, &str, &str); 14] = [
    ("big", "Big funds lean unusually far towards US shares", "Big funds have pulled back from US shares"),
    ("hedge", "Hedge funds bet less against US shares than usual", "Hedge funds bet unusually heavily against US shares"),
    ("small", "Small traders are unusually keen on US shares", "Small traders are unusually gloomy about US shares"),
    ("flows", "Unusually much money is going into share funds", "Unusually little money is going into share funds"),
    ("cash", "People are putting unusually much into cash funds", "People are putting unusually little into cash funds"),
    ("margin", "Borrowing to buy shares is growing fast", "People are paying back what they borrowed to buy shares"),
    ("vix", "Markets expect unusually big swings", "Markets expect hardly any trouble"),
    ("term", "People fear the next few weeks", "Hardly anyone fears the next few weeks"),
    ("skew", "Cover against a crash is unusually dear", "Cover against a crash is unusually cheap"),
    ("puts", "Unusually many are insuring against a fall", "Unusually few are insuring against a fall"),
    ("credit", "Lenders are nervous about companies", "Lenders hardly worry about companies"),
    ("junk", "Lenders hardly worry about risky companies", "Lenders are nervous about risky companies"),
    ("short_us", "Unusually many US shares are sold short", "Unusually few US shares are sold short"),
    ("short_au", "Unusually many Australian shares are sold short", "Unusually few Australian shares are sold short"),
];

fn past_words(days: i64) -> String {
    match days {
        ..=45 => "the last few weeks".into(),
        46..=700 => format!("the past {} months", (days as f64 / 30.4).round()),
        _ => format!("the past {} years", (days as f64 / 365.25).round()),
    }
}

fn higher_than(place: f64, days: i64) -> String {
    // "Higher than 100%" would leave no room for the day itself.
    let part = if place >= 0.5 { place } else { 1.0 - place };
    let part = (part * 100.0).floor().min(99.0);
    format!("{} than in {part:.0}% of {}", if place >= 0.5 { "higher" } else { "lower" }, past_words(days))
}

/// One of the crowd's measures at an edge of its own past. `span`: how many days that is.
pub fn mood(key: &str, place: f64, span: i64) -> Option<Found> {
    if place > EDGE && place < 1.0 - EDGE {
        return None;
    }
    let high = place >= 0.5;
    let (_, up, down) = MOODS.iter().find(|m| m.0 == key)?;
    let head = if high { up } else { down };
    let out = 1.0 - (0.5 - (place - 0.5).abs()) / EDGE;
    let mut short = head.to_string();
    if !["US", "Big", "Hedge"].iter().any(|w| short.starts_with(w)) {
        short = format!("{}{}", short[..1].to_lowercase(), &short[1..]);
    }
    Some(Found {
        id: format!("crowd|{key}|{}", if high { "high" } else { "low" }),
        kind: Kind::Crowd,
        tone: Tone::Check,
        weight: 3.0 + 0.6 * out,
        head: head.to_string(),
        why: format!("The figure is {}. It shows the mood, not what comes next.", higher_than(place, span)),
        short,
        cmd: format!("CROWD {key}").to_uppercase(),
        mine: false,
    })
}

/// A group's bet in the futures that is far out for that group. Only groups whose bets say what
/// they think: banks take the other side, and hedge funds' in shares and bonds is half of a trade.
pub fn bet(market: &str, about: &str, group: &str, place: f64) -> Option<Found> {
    let (who, word) = match group {
        "Pension and other big funds" => ("big funds", "BIG"),
        "Hedge funds" if !["Shares", "Bonds"].contains(&about) => ("hedge funds", "HEDGE"),
        "Small traders" => ("small traders", "SMALL"),
        _ => return None,
    };
    // Those in the S&P 500 are among the crowd's measures.
    if (place > FAR && place < 1.0 - FAR) || market == "S&P 500" {
        return None;
    }
    let high = place >= 0.5;
    let head = format!("{market}: {who} are unusually {}", if high { "hopeful" } else { "gloomy" });
    Some(Found {
        id: format!("bets|{market}|{word}|{}", if high { "high" } else { "low" }),
        kind: Kind::Bets,
        tone: Tone::Check,
        weight: 2.8 + (0.5 - (0.5 - (place - 0.5).abs())) * 0.4,
        why: format!("Their bets on a rise, less those on a fall, are {}.", higher_than(place, 1096)),
        short: head.clone(),
        head,
        cmd: format!("WHO {market} {word}").to_uppercase(),
        mine: false,
    })
}

/// Markets that swing far more than usual. `swings`: how much they do in a year in such spells
/// and in calm ones, as fractions.
pub fn stressed(symbol: &str, name: &str, days: usize, swings: Option<(f64, f64)>) -> Found {
    let how = swings.map(|(now, calm)| format!("In spells like this it swings about {:.0}% a year, against {:.0}% in calm ones.", now * 100.0, calm * 100.0)).unwrap_or_default();
    let long = match days {
        0 | 1 => "It has only just started.".into(),
        d => format!("It has gone on for {d} trading days."),
    };
    Found {
        id: format!("stress|{symbol}"),
        kind: Kind::Stress,
        tone: Tone::Check,
        weight: if days <= 10 { 5.0 } else { 3.4 },
        head: format!("{name} is unusually jumpy"),
        why: joined(&[how, long]),
        short: name.into(),
        cmd: "REGIME".into(),
        mine: false,
    }
}

// ── The economy ──────────────────────────────────────────────────────────

/// What the Economy page found, most important first.
pub fn economy(items: &[Item]) -> Vec<Found> {
    items
        .iter()
        .map(|i| {
            let place = match i.code.as_str() {
                "" => String::new(),
                "GB" => "UK: ".into(),
                "EU" => "Euro area: ".into(),
                "US" | "NZ" => format!("{}: ", i.code),
                c => format!("{}: ", crate::accounts::country(c)),
            };
            // The bank's name says whose rate it is.
            let head = if i.tag == "RATES" { i.head.clone() } else { format!("{place}{}", i.head) };
            Found {
                id: format!("economy|{}", i.id),
                kind: Kind::Economy,
                tone: Tone::News,
                weight: 1.6 + i.weight.clamp(0.0, 5.5) * 0.45,
                short: head.clone(),
                head,
                why: i.detail.clone(),
                cmd: if i.code.is_empty() { i.chart.clone() } else { format!("ECON {} BRIEF", i.code) },
                mine: false,
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::holdings::Slice;

    fn d(y: i32, m: u32, day: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, day).unwrap()
    }

    fn found(kind: Kind, id: &str, weight: f64) -> Found {
        Found { id: id.into(), kind, tone: Tone::Up, weight, head: format!("head {id}"), why: "Why.".into(), short: id.into(), cmd: "CAL".into(), mine: false }
    }

    fn none() -> BTreeMap<String, i64> {
        BTreeMap::new()
    }

    #[test]
    fn never_more_than_ten_and_the_most_important_first() {
        let kinds = [Kind::Mine, Kind::Level, Kind::Stopped, Kind::Limit, Kind::Stress, Kind::Funds, Kind::Index, Kind::Crowd, Kind::Bets, Kind::Short, Kind::Range, Kind::Data];
        let all: Vec<Found> = kinds.iter().enumerate().map(|(i, k)| found(*k, &format!("n{i}"), i as f64)).collect();
        let p = pick(all, &none(), 100);
        assert_eq!((p.points.len(), p.left), (MOST, 2));
        assert_eq!(p.points[0].ids, ["n11"]);
        assert_eq!(p.points[9].ids, ["n2"]);
        assert_eq!(pick(vec![], &none(), 100), Picked::default());
    }

    #[test]
    fn many_of_a_kind_become_one_point() {
        let all: Vec<Found> = (0..12).map(|i| found(Kind::Move, &format!("s{i:02}"), 9.0 - i as f64 * 0.1)).collect();
        let p = pick(all.clone(), &none(), 100);
        assert_eq!(p.points.len(), 4);
        let last = &p.points[3];
        assert_eq!(last.head, "9 more companies moved far more than usual");
        assert_eq!(last.why, "s03, s04, s05, s06, s07, s08 and 3 more.");
        assert_eq!((last.ids.len(), last.cmd.as_str(), last.tone), (9, "SCAN", Tone::Up));
        // One more than there is room for keeps its own words.
        let p = pick(all[..4].to_vec(), &none(), 100);
        assert_eq!(p.points.iter().map(|x| x.head.as_str()).collect::<Vec<_>>(), ["head s00", "head s01", "head s02", "head s03"]);
        // Ups and downs together are neither.
        let mut mixed = all;
        mixed[5].tone = Tone::Down;
        assert_eq!(pick(mixed, &none(), 100).points[3].tone, Tone::Check);
    }

    #[test]
    fn some_kinds_name_the_others_beside_the_first() {
        let p = pick(vec![found(Kind::Crowd, "a", 3.0), found(Kind::Crowd, "b", 2.0), found(Kind::Crowd, "c", 1.0), found(Kind::Economy, "x", 4.0), found(Kind::Economy, "y", 3.5), found(Kind::Economy, "z", 3.4)], &none(), 100);
        assert_eq!(p.points.iter().map(|x| x.ids.clone()).collect::<Vec<_>>(), [vec!["x"], vec!["y"], vec!["a", "b", "c"]]);
        assert_eq!(p.points[2].why, "Why. Also: b, c.");
        // The third of the economy's is left to its own page.
        assert_eq!(p.left, 0);
    }

    #[test]
    fn the_same_news_twice_is_one_point() {
        let p = pick(vec![found(Kind::Level, "a", 3.0), found(Kind::Level, "a", 2.0)], &none(), 100);
        assert_eq!(p.points.len(), 1);
    }

    #[test]
    fn ticked_off_stays_for_the_day_and_comes_back_after_a_month() {
        let all = || vec![found(Kind::Crowd, "a", 3.0), found(Kind::Crowd, "b", 2.0), found(Kind::Level, "l", 1.0)];
        let ticked = |day: i64| BTreeMap::from([("a".to_string(), day)]);
        // Only part of a point ticked: b is new.
        let p = pick(all(), &ticked(100), 100);
        assert_eq!((p.points[0].ids.len(), p.points[0].done), (2, false));
        let both = BTreeMap::from([("a".to_string(), 100), ("b".to_string(), 100)]);
        assert!(pick(all(), &both, 100).points[0].done);
        // The day after, what was ticked is gone and the new one is told on its own.
        let p = pick(all(), &ticked(99), 100);
        assert_eq!((p.points[0].head.as_str(), p.points[0].why.as_str(), p.points[0].done), ("head b", "Why.", false));
        assert_eq!(pick(all(), &ticked(100 - REST), 100).points[0].ids, ["a", "b"]);
    }

    /// A share that moves a percent every day, up and down in turns.
    fn steady() -> Vec<f64> {
        (0..300).map(|i| if i % 2 == 0 { 100.0 } else { 101.0 }).collect()
    }

    #[test]
    fn a_move_counts_against_the_usual_day() {
        let c = steady();
        assert!((usual_day(&c, false).unwrap() - 0.995).abs() < 0.01);
        assert!((usual_day(&c, true).unwrap() - 1.0).abs() < 1e-9);
        assert_eq!(usual_day(&c[..40], false), None);
        let m = Moved { symbol: "ZZZQ", name: "Example Corp", company: true, price: 95.0, before: 100.0, closes: &c, day: d(2031, 2, 7), market: Some(("S&P 500", 0.3)), news: Some("Results: EPS 1.1, expected EPS 1.4".into()), ..Default::default() };
        let f = moved(&m).unwrap();
        assert_eq!((f.head.as_str(), f.tone, f.cmd.as_str(), f.short.as_str()), ("Example Corp fell 5.0%", Tone::Down, "WHY ZZZQ", "Example Corp −5.0%"));
        assert_eq!(f.why, "In Friday's trading, about 5 times its usual day. The S&P 500 rose 0.3%. Results: EPS 1.1, expected EPS 1.4.");
        // Your own come first.
        let own = moved(&Moved { mine: true, ..m.clone() }).unwrap();
        assert!((own.weight - f.weight - 2.5).abs() < 1e-9, "{} {}", own.weight, f.weight);
        assert!(moved(&Moved { price: 98.0, ..m.clone() }).is_none());
        // Too new to know its usual day: only a very big move counts.
        assert!(moved(&Moved { closes: &c[..5], ..m.clone() }).is_none());
        let new = moved(&Moved { closes: &c[..5], price: 114.0, news: None, market: Some(("NZX 50", 0.01)), ..m.clone() }).unwrap();
        assert_eq!((new.head.as_str(), new.why.as_str()), ("Example Corp rose 14%", "In Friday's trading. The NZX 50 hardly moved."));
        assert!(moved(&Moved { before: 0.0, ..m }).is_none());
    }

    #[test]
    fn a_quiet_share_needs_more_than_a_big_multiple() {
        // Five times a usual day of a fifth of a percent is still only one.
        let c: Vec<f64> = (0..300).map(|i| if i % 2 == 0 { 100.0 } else { 100.2 }).collect();
        let m = Moved { symbol: "ZZZQ", name: "Example", price: 101.0, before: 100.0, closes: &c, day: d(2031, 2, 7), ..Default::default() };
        assert!(moved(&Moved { company: true, ..m.clone() }).is_none());
        assert_eq!(moved(&m).unwrap().kind, Kind::Market);
    }

    #[test]
    fn an_interest_rate_moves_in_points() {
        let c: Vec<f64> = (0..300).map(|i| if i % 2 == 0 { 4.20 } else { 4.24 }).collect();
        let f = moved(&Moved { symbol: "^TNX", name: "US 10-year yield", price: 4.40, before: 4.24, rate: true, closes: &c, day: d(2031, 2, 7), ..Default::default() }).unwrap();
        assert_eq!((f.head.as_str(), f.cmd.as_str()), ("US 10-year yield rose 0.16 points, to 4.40%", "^TNX"));
    }

    #[test]
    fn your_shares_when_the_day_was_big() {
        assert!(mine(d(2031, 2, 7), 0.4, None, None).is_none());
        let f = mine(d(2031, 2, 7), -2.13, Some(("Example Corp", -6.0)), Some(("S&P 500", -1.1))).unwrap();
        assert_eq!((f.head.as_str(), f.why.as_str(), f.tone), ("Your shares fell 2.1% in a day", "Mostly because Example Corp fell 6.0%. The S&P 500 fell 1.1% in NZ dollars.", Tone::Down));
    }

    #[test]
    fn over_a_limit() {
        let s = |name: &str, share: f64, over: bool| Slice { name: name.into(), value: 1.0, share, over };
        let mix = Mix { company: vec![s("Example Corp", 0.14, true), s("Sample Ltd", 0.09, false)], sector: vec![s("Technology", 0.41, true)], currency: vec![s("USD", 0.6, true)], ..Default::default() };
        let f = limits(&mix, 0.10, 0.25);
        assert_eq!(f.len(), 3);
        assert_eq!(f[2].head, "60% of your shares are in USD");
        assert_eq!((f[0].head.as_str(), f[0].why.as_str()), ("Example is 14% of your shares", "Your limit for one company is 10%."));
        assert_eq!(pick(f.clone(), &none(), 1).points[0].why, "Your limit for one company is 10%. Also: Technology 41%, in USD 60%.");
        // Growing within the same 5 points is no news.
        let grown = |x: f64| limits(&Mix { company: vec![s("Example Corp", x, true)], ..Default::default() }, 0.10, 0.25)[0].id.clone();
        assert_eq!(grown(0.149), f[0].id);
        assert_ne!(grown(0.151), f[0].id);
    }

    #[test]
    fn results_are_close_by() {
        let today = d(2031, 2, 5);
        let mut e = Event::new(d(2031, 2, 6), "US", "Results", On::Results, 3, "yahoo");
        e.symbol = Some("ZZZQ".into());
        e.forecast = Some("EPS 1.23".into());
        let f = results(&e, "Example Corp", false, today).unwrap();
        assert_eq!((f.head.as_str(), f.why.as_str()), ("Example Corp reports results tomorrow", "Shares often jump or drop on the day. Analysts expect earnings of 1.23 a share."));
        e.confirmed = false;
        e.date = d(2031, 2, 8);
        let f = results(&e, "Example Corp", true, today).unwrap();
        assert_eq!(f.head, "Example Corp reports results on Saturday");
        assert!(f.why.ends_with("The date is an estimate.") && f.mine);
        e.date = d(2031, 2, 12);
        assert!(results(&e, "Example Corp", true, today).is_none());
    }

    #[test]
    fn results_that_came_out() {
        let mut e = Event::new(d(2031, 2, 4), "US", "Results", On::Results, 3, "yahoo");
        e.symbol = Some("ZZZQ".into());
        assert!(reported(&e, "Example Corp", false, d(2031, 2, 5)).is_none());
        (e.actual, e.forecast) = (Some("EPS 1.4".into()), Some("EPS 1.23".into()));
        assert_eq!(reported(&e, "Example Corp", false, d(2031, 2, 5)).unwrap().why, "Earnings of 1.4 a share, and analysts expected 1.23.");
        assert!(reported(&e, "Example Corp", false, d(2031, 2, 8)).is_none());
    }

    #[test]
    fn names_as_people_say_them() {
        for (long, short) in [("Example Corporation", "Example"), ("Sample Healthcare Corporation Limited", "Sample Healthcare"), ("Example.com, Inc.", "Example.com"), ("The Example Company", "Example"), ("Sample & Company", "Sample & Company"), ("Example N.V.", "Example"), ("The Trade Example", "The Trade Example"), ("Limited", "Limited"), ("", "")] {
            assert_eq!(called(long), short);
        }
    }

    #[test]
    fn what_comes_out_in_the_next_days() {
        let today = d(2031, 2, 5);
        let ev = |date: NaiveDate, country: &str, title: &str, kind: On, impact: u8| Event::new(date, country, title, kind, impact, "x");
        let mut fed = ev(d(2031, 2, 7), "US", "Fed (FOMC) rate decision", On::Rates, 3);
        fed.at = Some(1_928_170_800);
        (fed.forecast, fed.previous) = (Some("3.50%".into()), Some("3.75%".into()));
        let twice = ev(d(2031, 2, 7), "US", "Federal Funds Rate", On::Rates, 3);
        let far = ev(d(2031, 2, 10), "JP", "Bank of Japan rate decision", On::Rates, 3);
        let mut out = ev(today, "NZ", "Unemployment Rate", On::Data, 3);
        out.actual = Some("5.1%".into());
        let all = [fed, twice, far, out, ev(d(2031, 2, 6), "US", "CPI m/m", On::Data, 3), ev(d(2031, 2, 6), "US", "Core CPI m/m", On::Data, 3), ev(d(2031, 2, 6), "US", "Retail Sales m/m", On::Data, 2)];
        let f = coming(&all, 1_927_900_000, today);
        assert_eq!(f.iter().map(|x| x.id.as_str()).collect::<Vec<_>>(), ["rates|US|2031-02-07", "data|US|Inflation|2031-02-06"]);
        assert!(f[0].head.starts_with("The US central bank (the Fed) decides on interest rates on Friday, "), "{}", f[0].head);
        assert_eq!(f[0].why, "Expected: 3.50%, after 3.75%. It moves shares, bonds and the dollar everywhere.");
        assert_eq!((f[1].head.as_str(), f[1].short.as_str()), ("Inflation figures for the US come out tomorrow", "US inflation tomorrow"));
    }

    #[test]
    fn funds_near_the_end_of_a_month() {
        let l = Lean { since: 0, day: 0, shares: -0.031, bonds: 0.01, drift: -1.0, side: Side::Buy };
        let t = Third { side: Side::Buy, from: -5.0, to: -1.0, n: 90, shares: 0.012, bonds: 0.0, after: 0.0, rose: 60 };
        let f = leaning(&l, d(2031, 2, 28), 3, Some(&t), 0.002).unwrap();
        assert_eq!(f.head, "Big funds may have to buy shares before the month ends");
        assert_eq!(f.why, "US shares are 4.1 points behind bonds this month, and funds that keep a fixed mix put that right. In past months like this, shares rose 1.2% on average over the last five days (+0.2% is usual).");
        assert!(leaning(&l, d(2031, 2, 28), 9, Some(&t), 0.002).is_none());
        assert!(leaning(&Lean { side: Side::Little, ..l }, d(2031, 2, 28), 3, None, 0.002).is_none());
    }

    #[test]
    fn index_funds_trade_on_the_third_friday() {
        // Friday 21 March 2031.
        let f = index_days(d(2031, 3, 20));
        assert!(f.iter().any(|x| x.head == "S&P/NZX 50 rebalances tomorrow"), "{f:?}");
        assert!(index_days(d(2031, 4, 7)).is_empty());
    }

    #[test]
    fn the_crowd_at_an_edge() {
        assert!(mood("vix", 0.5, 3650).is_none());
        assert!(mood("nothing", 0.99, 3650).is_none());
        let f = mood("vix", 0.02, 3650).unwrap();
        assert_eq!((f.head.as_str(), f.cmd.as_str()), ("Markets expect hardly any trouble", "CROWD VIX"));
        assert_eq!(f.why, "The figure is lower than in 98% of the past 10 years. It shows the mood, not what comes next.");
        assert_eq!(mood("short_us", 1.0, 200).unwrap().why, "The figure is higher than in 99% of the past 7 months. It shows the mood, not what comes next.");
        assert_eq!((mood("vix", 0.02, 3650).unwrap().short.as_str(), mood("short_us", 1.0, 200).unwrap().short.as_str()), ("markets expect hardly any trouble", "unusually many US shares are sold short"));
        // Every measure of the Crowd page has its words.
        assert!(MOODS.iter().all(|m| mood(m.0, 0.0, 400).is_some() && mood(m.0, 1.0, 400).is_some()));
    }

    #[test]
    fn bets_only_of_those_who_mean_them() {
        let f = bet("Gold", "Commodities", "Hedge funds", 0.99).unwrap();
        assert_eq!((f.head.as_str(), f.cmd.as_str()), ("Gold: hedge funds are unusually hopeful", "WHO GOLD HEDGE"));
        assert_eq!(f.why, "Their bets on a rise, less those on a fall, are higher than in 99% of the past 3 years.");
        assert!(bet("Gold", "Commodities", "Banks and dealers", 0.99).is_none());
        assert!(bet("US 10-year bonds", "Bonds", "Hedge funds", 0.0).is_none());
        assert!(bet("S&P 500", "Shares", "Small traders", 0.0).is_none());
        assert!(bet("Euro", "Currencies", "Small traders", 0.9).is_none());
    }

    #[test]
    fn a_jumpy_market() {
        let f = stressed("^GSPC", "S&P 500", 3, Some((0.31, 0.11)));
        assert_eq!(f.why, "In spells like this it swings about 31% a year, against 11% in calm ones. It has gone on for 3 trading days.");
        assert!(f.weight > stressed("^GSPC", "S&P 500", 40, None).weight);
    }

    #[test]
    fn the_economy_says_where() {
        let i = |code: &str, tag: &str, head: &str| Item { id: "x".into(), code: code.into(), tag: tag.into(), head: head.into(), detail: "It was 2.7% before.".into(), chart: "GC=F".into(), weight: 4.0 };
        let f = economy(&[i("GB", "PRICES", "Inflation jumped to 3.4%"), i("NZ", "RATES", "The RBNZ cut to 2.00% in February"), i("", "MARKETS", "gold up 12% in a month")]);
        assert_eq!(f.iter().map(|x| (x.head.as_str(), x.cmd.as_str())).collect::<Vec<_>>(), [("UK: Inflation jumped to 3.4%", "ECON GB BRIEF"), ("The RBNZ cut to 2.00% in February", "ECON NZ BRIEF"), ("gold up 12% in a month", "GC=F")]);
    }
}

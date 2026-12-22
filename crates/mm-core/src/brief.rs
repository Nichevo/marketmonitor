//! The Economy page's short read: what each economy's figures add up to in a sentence (the
//! picture), and the few things that changed or are unusual enough to be worth knowing even if
//! you were not watching (the missed list). Plain rules on published figures, no model: the same
//! figures always give the same sentences.

use crate::econ::{gap_days, is_stale, summarize, Point, Summary};
use chrono::{Datelike, Duration, NaiveDate};
use serde::Serialize;

/// The figures of one economy the read is made from. Empty when there are none.
#[derive(Debug, Clone, Default)]
pub struct Economy {
    /// "NZ"
    pub code: String,
    /// As it reads in a sentence: "New Zealand", "the US".
    pub place: String,
    /// What the central bank's rate is called: "OCR", "policy rate".
    pub rate_name: String,
    /// The central bank's inflation target.
    pub target: (f64, f64),
    pub policy: Vec<Point>,
    pub inflation: Vec<Point>,
    pub unemployment: Vec<Point>,
    pub gdp: Vec<Point>,
    /// Other figures, only mentioned at a multi-year high or low: (key, label, unit, figures).
    pub others: Vec<(String, String, String, Vec<Point>)>,
}

impl Economy {
    /// 1 above the inflation target, -1 below it, 0 inside. A single-number target (2%) counts
    /// as met within half a point.
    pub fn side(&self, v: f64) -> i32 {
        let (lo, hi) = self.target;
        let near = if lo == hi { 0.5 } else { 0.0 };
        if v > hi + near {
            1
        } else if v < lo - near {
            -1
        } else {
            0
        }
    }
}

/// A market's daily closes.
#[derive(Debug, Clone, Default)]
pub struct Market {
    pub symbol: String,
    pub label: String,
    /// True for yields, whose moves are counted in points rather than percent.
    pub is_yield: bool,
    pub closes: Vec<Point>,
}

/// A release that came out with a forecast to set it against.
#[derive(Debug, Clone, Default)]
pub struct Surprise {
    pub code: String,
    pub title: String,
    pub date: NaiveDate,
    pub impact: u8,
    pub actual: String,
    pub forecast: String,
    /// Actual minus forecast.
    pub gap: f64,
    /// How the currency moved that day: ("NZD", percent).
    pub fx: Option<(String, f64)>,
}

/// One thing worth knowing.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Item {
    /// Stays the same until the figure behind it changes.
    pub id: String,
    /// Country code, or empty for world markets.
    pub code: String,
    pub tag: String,
    pub head: String,
    pub detail: String,
    /// What to chart: "cpi", "policy", "unemp", "gdp" or another figure's key; a symbol for markets.
    pub chart: String,
    #[serde(skip)]
    pub weight: f64,
}

/// One line of the picture.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Line {
    pub title: String,
    pub text: String,
}

pub(crate) const MONTHS: [&str; 12] = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];

/// The period a figure covers: "Q3 2026" for quarterly figures, "2025" for yearly, else "November".
fn period(d: NaiveDate, gap: i64) -> String {
    match gap {
        300.. => d.year().to_string(),
        80.. => format!("Q{} {}", d.month0() / 3 + 1, d.year()),
        _ => MONTHS[d.month0() as usize].to_string(),
    }
}

fn pct(v: f64) -> String {
    format!("{v:.1}%")
}

/// Rates keep two decimals: "4.85%".
pub(crate) fn rate(v: f64) -> String {
    format!("{v:.2}%")
}

/// "a", "a and b", "a, b and c".
pub(crate) fn list(xs: &[String]) -> String {
    match xs {
        [] => String::new(),
        [a] => a.clone(),
        [init @ .., last] => format!("{} and {last}", init.join(", ")),
    }
}

pub(crate) fn capital(s: &str) -> String {
    let mut c = s.chars();
    c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default()
}

/// The latest figures, unless the series has stopped.
fn fresh(p: &[Point], today: NaiveDate) -> Option<Summary> {
    summarize(p, today).filter(|s| !s.stale)
}

/// Recent enough to be news: the last figure or the one just before it.
fn is_news(p: &[Point], today: NaiveDate) -> bool {
    p.last().is_some_and(|l| (today - l.0).num_days() <= gap_days(p) + 95) && !is_stale(p, today)
}

/// The last time the rate moved: (date, change).
pub fn last_move(p: &[Point]) -> Option<(NaiveDate, f64)> {
    p.windows(2).rev().find(|w| (w[1].1 - w[0].1).abs() > 0.004).map(|w| (w[1].0, w[1].1 - w[0].1))
}

/// The last value on or before a day.
pub(crate) fn at(p: &[Point], d: NaiveDate) -> Option<f64> {
    p[..p.partition_point(|x| x.0 <= d)].last().map(|x| x.1)
}

/// The usual size of a change between two figures (the median over the last ten years).
fn usual_change(p: &[Point]) -> f64 {
    let Some(last) = p.last() else { return 0.0 };
    let from = last.0 - Duration::days(3653);
    let mut c: Vec<f64> = p.windows(2).filter(|w| w[0].0 >= from).map(|w| (w[1].1 - w[0].1).abs()).collect();
    if c.is_empty() {
        return 0.0;
    }
    c.sort_by(f64::total_cmp);
    c[c.len() / 2]
}

/// "the highest since Mar 2019" from a summary's notes.
fn record(s: &Summary) -> Option<String> {
    s.notes.iter().find(|n| n.starts_with("Highest since") || n.starts_with("Lowest since")).map(|n| {
        let n = n.replacen("records start", "records began", 1);
        format!("the {}{}", n[..1].to_lowercase(), &n[1..])
    })
}

fn item(e: &Economy, tag: &str, chart: &str, date: NaiveDate, weight: f64, head: String, detail: String) -> Item {
    Item { id: format!("{}:{chart}:{date}", e.code), code: e.code.clone(), tag: tag.into(), head, detail, chart: chart.into(), weight }
}

fn rate_item(e: &Economy, today: NaiveDate) -> Option<Item> {
    let s = fresh(&e.policy, today)?;
    let (when, by) = last_move(&e.policy)?;
    if (today - when).num_days() > 95 {
        return None;
    }
    let year = s.year_ago.map(|y| s.value - y).filter(|c| c.abs() > by.abs() + 0.01);
    let mut detail = format!("{} {:.2} points.", if by > 0.0 { "Up" } else { "Down" }, by.abs());
    if let Some(c) = year {
        detail = format!("{} {:.2} points in a year.", if c > 0.0 { "Up" } else { "Down" }, c.abs());
    }
    if let Some(i) = fresh(&e.inflation, today) {
        detail += &format!(" Inflation is {}.", pct(i.value));
    }
    let head = format!("{} {} to {} in {}", capital(&e.rate_name), if by > 0.0 { "raised" } else { "cut" }, rate(s.value), MONTHS[when.month0() as usize]);
    let age = (today - when).num_days() as f64;
    Some(item(e, "RATES", "policy", when, 4.0 - age / 60.0, head, detail))
}

fn inflation_item(e: &Economy, today: NaiveDate) -> Option<Item> {
    let p = &e.inflation;
    let s = fresh(p, today).filter(|_| is_news(p, today))?;
    let (prev, by) = (s.prev?, s.change?);
    let (lo, hi) = e.target;
    let (now, before) = (e.side(s.value), e.side(prev));
    let when = period(s.date, gap_days(p));
    let jump = by.abs() >= (2.0 * usual_change(p)).max(0.4);
    let head = match (now, before) {
        (0, b) if b != 0 => format!("Inflation back {} target at {}", if lo == hi { "near" } else { "inside" }, pct(s.value)),
        (1, b) if b != 1 => format!("Inflation above target at {}", pct(s.value)),
        (-1, b) if b != -1 => format!("Inflation below target at {}", pct(s.value)),
        _ if jump => format!("Inflation {} to {}", if by > 0.0 { "jumped" } else { "fell" }, pct(s.value)),
        _ => return None,
    };
    let aim = if lo == hi { pct(lo) } else { format!("{lo:.0}\u{2013}{hi:.0}%") };
    let mut detail = format!("It was {} before. The target is {aim}. {} figure.", pct(prev), capital(&when));
    if let Some(r) = record(&s) {
        detail = format!("{} {}", capital(&format!("{r}.")), detail);
    }
    Some(item(e, "PRICES", "cpi", s.date, 3.0 + by.abs().min(2.0) + if now != before { 0.5 } else { 0.0 }, head, detail))
}

fn jobs_item(e: &Economy, today: NaiveDate) -> Option<Item> {
    let p = &e.unemployment;
    let s = fresh(p, today).filter(|_| is_news(p, today))?;
    let by = s.change?;
    let rec = record(&s);
    if rec.is_none() && by.abs() < 0.3 - 1e-9 {
        return None;
    }
    let head = match &rec {
        Some(r) => format!("Unemployment is {}, {r}", pct(s.value)),
        None => format!("Unemployment {} to {}", if by > 0.0 { "rose" } else { "fell" }, pct(s.value)),
    };
    let ago = s.year_ago.map(|y| format!(" A year ago it was {}.", pct(y))).unwrap_or_default();
    let detail = format!("It was {} before.{ago} {} figure.", pct(s.prev?), capital(&period(s.date, gap_days(p))));
    Some(item(e, "JOBS", "unemp", s.date, if rec.is_some() { 3.2 } else { 2.4 }, head, detail))
}

fn growth_item(e: &Economy, today: NaiveDate) -> Option<Item> {
    let p = &e.gdp;
    let s = fresh(p, today).filter(|_| is_news(p, today))?;
    let prev = s.prev?;
    if s.value > -0.05 {
        return None;
    }
    let two = prev <= -0.05;
    let head = if two { "Economy shrank for a second quarter".to_string() } else { format!("Economy shrank {} in the quarter", pct(-s.value)) };
    let detail = format!("{} after {}. {}{}", pct(s.value), pct(prev), capital(&period(s.date, gap_days(p))), if two { ": two falls in a row is a common sign of recession." } else { " figure." });
    Some(item(e, "GROWTH", "gdp", s.date, if two { 4.5 } else { 3.0 }, head, detail))
}

fn other_items(e: &Economy, today: NaiveDate) -> Vec<Item> {
    e.others
        .iter()
        .filter_map(|(key, label, unit, p)| {
            let s = fresh(p, today).filter(|_| is_news(p, today))?;
            let r = record(&s)?;
            let show = |v: f64| if v.abs() >= 200.0 { format!("{v:.0}{unit}") } else { format!("{v:.1}{unit}") };
            let ago = s.year_ago.map(|y| format!("A year ago it was {}. ", show(y))).unwrap_or_default();
            let head = format!("{label}: {}, {r}", show(s.value));
            Some(item(e, "UNUSUAL", key, s.date, 2.0, head, format!("{ago}{} figure.", capital(&period(s.date, gap_days(p))))))
        })
        .collect()
}

/// A market's move over a month, when it is far bigger than its usual month (twice or more).
pub fn month_move(m: &Market, today: NaiveDate) -> Option<(f64, f64)> {
    let last = m.closes.last()?;
    if (today - last.0).num_days() > 7 {
        return None;
    }
    let change = |a: f64, b: f64| if m.is_yield { b - a } else { (b / a - 1.0) * 100.0 };
    let then = at(&m.closes, last.0 - Duration::days(30)).filter(|v| *v != 0.0 || m.is_yield)?;
    let now = change(then, last.1);
    // Usual month: the spread of daily moves over the two years before this month.
    let (from, to) = (last.0 - Duration::days(760), last.0 - Duration::days(30));
    let d: Vec<f64> = m.closes.windows(2).filter(|w| w[0].0 >= from && w[1].0 <= to && w[0].1 != 0.0).map(|w| change(w[0].1, w[1].1)).collect();
    if d.len() < 120 {
        return None;
    }
    let mean = d.iter().sum::<f64>() / d.len() as f64;
    let sd = (d.iter().map(|x| (x - mean).powi(2)).sum::<f64>() / d.len() as f64).sqrt();
    let usual = sd * 21f64.sqrt();
    (usual > 0.0).then_some((now, now.abs() / usual))
}

fn market_item(m: &Market, today: NaiveDate) -> Option<Item> {
    let (by, times) = month_move(m, today)?;
    if times < 2.0 {
        return None;
    }
    let last = m.closes.last()?;
    let size = if m.is_yield { format!("{:.2} points", by.abs()) } else { format!("{:.0}%", by.abs()) };
    let head = format!("{} {} {size} in a month", m.label, if by > 0.0 { "up" } else { "down" });
    let detail = format!("About {times:.1} times its usual monthly move.");
    // One item a week for as long as the move lasts, so it is not "new" every day.
    let week = last.0.iso_week();
    Some(Item { id: format!("mkt:{}:{}-{}", m.symbol, week.year(), week.week()), code: String::new(), tag: "MARKETS".into(), head, detail, chart: m.symbol.clone(), weight: 1.4 + times.min(4.0) * 0.6 })
}

fn surprise_item(s: &Surprise, today: NaiveDate) -> Option<Item> {
    if s.impact < 3 || s.gap.abs() < 1e-9 || s.date > today || (today - s.date).num_days() > 14 {
        return None;
    }
    let fx = s.fx.as_ref().map(|(n, m)| format!(" {n} moved {m:+.1}% that day.")).unwrap_or_default();
    Some(Item {
        id: format!("{}:{}:{}", s.code, s.title, s.date),
        code: s.code.clone(),
        tag: "SURPRISE".into(),
        head: format!("{} came in {} forecast: {}", s.title, if s.gap > 0.0 { "above" } else { "below" }, s.actual),
        detail: format!("{} was expected.{fx} Out {} {}.", s.forecast, s.date.day(), &MONTHS[s.date.month0() as usize][..3]),
        chart: String::new(),
        weight: 3.4 - (today - s.date).num_days() as f64 / 14.0,
    })
}

/// The things worth knowing, most important first: at most `max`, two for each country (three
/// for `home`), three for markets.
pub fn missed(economies: &[Economy], markets: &[Market], surprises: &[Surprise], home: &str, today: NaiveDate, max: usize) -> Vec<Item> {
    let mut all: Vec<Item> = vec![];
    for e in economies {
        all.extend([rate_item(e, today), inflation_item(e, today), jobs_item(e, today), growth_item(e, today)].into_iter().flatten());
        all.extend(other_items(e, today));
    }
    all.extend(markets.iter().filter_map(|m| market_item(m, today)));
    all.extend(surprises.iter().filter_map(|s| surprise_item(s, today)));
    for i in &mut all {
        i.weight += if i.code == home { 1.0 } else if i.code == "US" { 0.4 } else { 0.0 };
    }
    all.sort_by(|a, b| b.weight.total_cmp(&a.weight).then(a.id.cmp(&b.id)));
    let mut out: Vec<Item> = vec![];
    for i in all {
        let most = if i.code == home || i.code.is_empty() { 3 } else { 2 };
        if out.len() < max && out.iter().filter(|x| x.code == i.code).count() < most {
            out.push(i);
        }
    }
    out
}

/// Which way rates are going, and where this country's stands against inflation.
pub fn rates_line(all: &[Economy], home: &Economy, today: NaiveDate) -> Option<Line> {
    let (mut up, mut down, mut n) = (vec![], vec![], 0);
    for e in all {
        let Some(s) = fresh(&e.policy, today) else { continue };
        let Some(then) = at(&e.policy, today - Duration::days(183)) else { continue };
        n += 1;
        if s.value > then + 0.004 {
            up.push(e.place.clone());
        } else if s.value < then - 0.004 {
            down.push(e.place.clone());
        }
    }
    let mut text = String::new();
    if n > 1 {
        text = match (up.len(), down.len()) {
            (0, 0) => format!("None of the {n} central banks has moved its rate in six months."),
            (u, 0) => format!("Rates are rising: {u} of {n} central banks have raised in six months and none has cut."),
            (0, d) => format!("Rates are falling: {d} of {n} central banks have cut in six months and none has raised."),
            (u, d) => format!("Central banks are split: over six months {u} of {n} raised and {d} cut ({}).", list(if d <= u { &down } else { &up })),
        };
    }
    if let Some(s) = fresh(&home.policy, today) {
        let real = fresh(&home.inflation, today).map(|i| s.value - i.value);
        text += &format!(" In {} the {} is {}", home.place, home.rate_name, rate(s.value));
        text += &match real {
            Some(r) if r < -0.05 => format!(", {:.1} points below inflation.", -r),
            Some(r) if r > 0.05 => format!(", {r:.1} points above inflation."),
            _ => ".".into(),
        };
    }
    let text = text.trim().to_string();
    (!text.is_empty()).then(|| Line { title: "Interest rates".into(), text })
}

fn prices_line(all: &[Economy], home: &Economy, today: NaiveDate) -> Option<Line> {
    let now: Vec<(&Economy, Summary)> = all.iter().filter_map(|e| fresh(&e.inflation, today).map(|s| (e, s))).collect();
    let mut text = String::new();
    if now.len() > 1 {
        let above = now.iter().filter(|(e, s)| e.side(s.value) > 0).count();
        let top = now.iter().max_by(|a, b| a.1.value.total_cmp(&b.1.value))?;
        text = match above {
            0 => format!("Inflation is at or below target in all {} economies with current figures.", now.len()),
            _ => format!("Inflation is above target in {above} of {} economies with current figures, highest in {} ({}).", now.len(), top.0.place, pct(top.1.value)),
        };
    }
    if let Some(s) = fresh(&home.inflation, today) {
        text += &format!(" {} is at {}", capital(&home.place), pct(s.value));
        text += &match s.prev {
            Some(p) if pct(s.value) != pct(p) => format!(", {} from {}.", if s.value > p { "up" } else { "down" }, pct(p)),
            _ => ".".into(),
        };
    }
    let text = text.trim().to_string();
    (!text.is_empty()).then(|| Line { title: "Prices".into(), text })
}

fn growth_line(all: &[Economy], home: &Economy, today: NaiveDate) -> Option<Line> {
    let now: Vec<(&Economy, f64)> = all.iter().filter_map(|e| fresh(&e.gdp, today).map(|s| (e, s.value))).collect();
    let mut text = String::new();
    if now.len() > 1 {
        // Growth that rounds to nothing is not a fall.
        let shrank = now.iter().filter(|x| x.1 <= -0.05).count();
        // This country's own figure follows, so it is not named twice.
        let fell: Vec<String> = now.iter().filter(|x| x.1 <= -0.05 && x.0.code != home.code).map(|x| x.0.place.clone()).collect();
        let top = now.iter().max_by(|a, b| a.1.total_cmp(&b.1))?;
        text = match shrank {
            0 => format!("All {} economies grew last quarter, fastest in {} ({}).", now.len(), top.0.place, pct(top.1)),
            n if n == now.len() => format!("All {n} economies shrank last quarter."),
            n => format!("{} of {} economies grew last quarter, fastest in {} ({}){}.", now.len() - n, now.len(), top.0.place, pct(top.1), if fell.is_empty() { String::new() } else { format!("; {} shrank", list(&fell)) }),
        };
    }
    let g = fresh(&home.gdp, today).map(|s| match s.value {
        v if v.abs() < 0.05 => "was flat".to_string(),
        v => format!("{} {}", if v < 0.0 { "shrank" } else { "grew" }, pct(v.abs())),
    });
    let u = fresh(&home.unemployment, today).map(|s| format!("unemployment is {}{}", pct(s.value), record(&s).map(|r| format!(", {r}")).unwrap_or_default()));
    let home_text = match (g, u) {
        (Some(g), Some(u)) => format!(" {} {g} and {u}.", capital(&home.place)),
        (Some(g), None) => format!(" {} {g}.", capital(&home.place)),
        (None, Some(u)) => format!(" In {} {u}.", home.place),
        _ => String::new(),
    };
    text += &home_text;
    let text = text.trim().to_string();
    (!text.is_empty()).then(|| Line { title: "Growth and jobs".into(), text })
}

fn markets_line(shown: &[Market], today: NaiveDate) -> Option<Line> {
    let parts: Vec<String> = shown
        .iter()
        .filter_map(|m| {
            let last = m.closes.last().filter(|l| (today - l.0).num_days() <= 7)?;
            let then = at(&m.closes, last.0 - Duration::days(30))?;
            let by = if m.is_yield { last.1 - then } else { (last.1 / then - 1.0) * 100.0 };
            if !by.is_finite() {
                return None;
            }
            let size = if m.is_yield { format!("{:.2} points", by.abs()) } else { format!("{:.1}%", by.abs()) };
            Some(format!("{} {} {size}", m.label, if by >= 0.0 { "up" } else { "down" }))
        })
        .collect();
    (!parts.is_empty()).then(|| Line { title: "Markets".into(), text: format!("Over a month: {}.", list(&parts)) })
}

/// The picture in four lines: rates, prices, growth and jobs, markets. `shown` are the markets
/// to name in the last one.
pub fn picture(economies: &[Economy], shown: &[Market], home: &str, today: NaiveDate) -> Vec<Line> {
    let none = Economy::default();
    let h = economies.iter().find(|e| e.code == home).unwrap_or(&none);
    [rates_line(economies, h, today), prices_line(economies, h, today), growth_line(economies, h, today), markets_line(shown, today)].into_iter().flatten().collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(y: i32, m: u32, day: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, day).unwrap()
    }

    /// Monthly figures ending in the given month.
    fn months(end: (i32, u32), v: &[f64]) -> Vec<Point> {
        let last = end.0 * 12 + end.1 as i32 - 1;
        v.iter().enumerate().map(|(i, &x)| { let k = last - (v.len() - 1 - i) as i32; (d(k.div_euclid(12), k.rem_euclid(12) as u32 + 1, 1), x) }).collect()
    }

    fn economy(code: &str, place: &str) -> Economy {
        Economy { code: code.into(), place: place.into(), rate_name: "policy rate".into(), target: (1.0, 3.0), ..Default::default() }
    }

    const TODAY: (i32, u32, u32) = (2031, 6, 20);
    fn today() -> NaiveDate {
        d(TODAY.0, TODAY.1, TODAY.2)
    }

    #[test]
    fn a_rate_rise_is_told_once() {
        let mut v = vec![3.0; 20];
        v.extend([3.25, 3.25, 3.5]);
        let mut e = economy("AA", "Alpha");
        e.policy = months((2031, 5), &v);
        let got = missed(&[e.clone()], &[], &[], "ZZ", today(), 8);
        assert_eq!(got.len(), 1);
        assert_eq!(got[0].head, "Policy rate raised to 3.50% in May");
        assert_eq!(got[0].detail, "Up 0.50 points in a year.");
        assert_eq!(got[0].id, "AA:policy:2031-05-01");
        // The same figure months later is old news.
        e.policy.extend(months((2031, 11), &[3.5; 6]));
        assert!(missed(&[e], &[], &[], "ZZ", d(2031, 12, 20), 8).is_empty());
    }

    #[test]
    fn inflation_leaving_and_entering_the_target() {
        let mut e = economy("AA", "Alpha");
        let mut v = vec![2.8; 24];
        v.push(3.1);
        e.inflation = months((2031, 5), &v);
        let i = inflation_item(&e, today()).unwrap();
        assert_eq!(i.head, "Inflation above target at 3.1%");
        assert!(i.detail.contains("It was 2.8% before. The target is 1\u{2013}3%. May figure."), "{}", i.detail);
        v.push(2.5);
        e.inflation = months((2031, 5), &v);
        assert_eq!(inflation_item(&e, today()).unwrap().head, "Inflation back inside target at 2.5%");
        // A small move inside the target is not news, and nor is a series that stopped.
        v.push(2.4);
        e.inflation = months((2031, 5), &v);
        assert!(inflation_item(&e, today()).is_none());
        v.push(9.0);
        e.inflation = months((2030, 6), &v);
        assert!(inflation_item(&e, today()).is_none());
    }

    #[test]
    fn records_and_falls() {
        let mut e = economy("AA", "Alpha");
        let mut v: Vec<f64> = vec![4.0; 60];
        v.push(4.5);
        e.unemployment = months((2031, 5), &v);
        assert_eq!(jobs_item(&e, today()).unwrap().head, "Unemployment is 4.5%, the highest since records began (2026)");
        let q = |v: &[f64]| -> Vec<Point> { v.iter().enumerate().map(|(i, &x)| (d(2030 + (i / 4) as i32, (i % 4) as u32 * 3 + 1, 1), x)).collect() };
        e.gdp = q(&[0.5, 0.4, 0.3, -0.1, -0.2]);
        assert_eq!(growth_item(&e, today()).unwrap().head, "Economy shrank for a second quarter");
        e.gdp = q(&[0.5, 0.4, 0.3, 0.1, 0.2]);
        assert!(growth_item(&e, today()).is_none());
    }

    fn market(label: &str, end: f64) -> Market {
        // Two years of +-1% days, then a straight slide to `end` over the last 20 days.
        let mut closes: Vec<Point> = (0..700).map(|i| (today() - Duration::days(720 - i), if i % 2 == 0 { 100.0 } else { 101.0 })).collect();
        closes.extend((1..=20).map(|i| (today() - Duration::days(20 - i), 100.0 + (end - 100.0) * i as f64 / 20.0)));
        Market { symbol: label.to_uppercase(), label: label.into(), is_yield: false, closes }
    }

    #[test]
    fn only_unusual_market_moves() {
        let got = missed(&[], &[market("Oil", 76.0), market("Gold", 98.0)], &[], "NZ", today(), 8);
        assert_eq!(got.len(), 1, "{got:?}");
        assert!(got[0].head.starts_with("Oil down 2") && got[0].head.ends_with("% in a month"), "{}", got[0].head);
        // Old prices say nothing about this month.
        assert!(month_move(&market("Oil", 76.0), today() + Duration::days(30)).is_none());
    }

    #[test]
    fn surprises_and_limits() {
        let s = |day: u32, gap: f64| Surprise { code: "AA".into(), title: format!("Figure {day}"), date: d(2031, 6, day), impact: 3, actual: "0.3%".into(), forecast: "0.5%".into(), gap, fx: Some(("AAD".into(), -0.42)) };
        let got = missed(&[], &[], &[s(18, -0.2), s(17, -0.2), s(16, 0.2), s(15, 0.0), s(1, 0.4)], "ZZ", today(), 8);
        assert_eq!(got.len(), 2);
        assert_eq!(got[0].head, "Figure 18 came in below forecast: 0.3%");
        assert_eq!(got[0].detail, "0.5% was expected. AAD moved -0.4% that day. Out 18 Jun.");
        // Home gets a third.
        assert_eq!(missed(&[], &[], &[s(18, -0.2), s(17, -0.2), s(16, 0.2)], "AA", today(), 8).len(), 3);
        assert_eq!(missed(&[], &[], &[s(18, -0.2), s(17, -0.2), s(16, 0.2)], "AA", today(), 1).len(), 1);
    }

    #[test]
    fn the_picture() {
        let mut a = economy("AA", "Alpha");
        a.policy = months((2031, 5), &[2.0, 2.0, 2.0, 2.0, 2.0, 2.0, 2.0, 2.0, 2.25]);
        a.inflation = months((2031, 5), &[3.0, 3.5]);
        let mut b = economy("BB", "Beta");
        b.policy = months((2031, 5), &[4.0; 9]);
        b.inflation = months((2031, 5), &[2.0, 2.0]);
        let mut old = economy("CC", "Gamma");
        old.inflation = months((2030, 5), &[9.0, 9.0]);
        let p = picture(&[a, b, old], &[], "AA", today());
        assert_eq!(p.len(), 2);
        assert_eq!(p[0].text, "Rates are rising: 1 of 2 central banks have raised in six months and none has cut. In Alpha the policy rate is 2.25%, 1.2 points below inflation.");
        assert_eq!(p[1].text, "Inflation is above target in 1 of 2 economies with current figures, highest in Alpha (3.5%). Alpha is at 3.5%, up from 3.0%.");
        assert!(picture(&[], &[], "AA", today()).is_empty());
    }
}

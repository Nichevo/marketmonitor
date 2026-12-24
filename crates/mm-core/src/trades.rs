//! What your shares have really earned: reading buys and sells pasted from a broker's file, and
//! the return on the money from the days it went in and came out, with dividends, next to the
//! same money in an index. Money is in the home currency (NZ dollars).

use crate::holdings::{bracket, cells, number, on, symbol, unit, Closes, Held, HOME};
use crate::symbols::yahoo_symbol;
use chrono::{Datelike, NaiveDate};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};

/// One buy or sell.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Trade {
    pub date: NaiveDate,
    /// The symbol prices are looked up with.
    pub ticker: String,
    #[serde(default)]
    pub name: String,
    /// Below zero when sold.
    pub units: f64,
    /// What was paid or received, fees included. None: that day's closing price is used.
    pub cash: Option<f64>,
    pub currency: String,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct ReadTrades {
    pub trades: Vec<Trade>,
    /// Lines that were neither a buy nor a sell, by what they were called.
    pub others: Vec<(String, usize)>,
    /// Buys and sells whose date, share or units couldn't be read.
    pub unread: usize,
}

// ── Reading ──────────────────────────────────────────────────────────────

fn month(s: &str) -> Option<u32> {
    let s = s.get(..3)?.to_lowercase();
    ["jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec"].iter().position(|m| *m == s).map(|i| i as u32 + 1)
}

/// The three parts of a date written with separators, and nothing after them.
fn date_parts(s: &str) -> Vec<&str> {
    // "2031-03-02T10:15": the time starts at the T, which "5-OCT-2031" has too.
    let day = |p| match str::split_once(p, 'T') {
        Some((d, _)) if d.chars().all(|c| c.is_ascii_digit()) => d,
        _ => p,
    };
    s.split(['-', '/', '.', ' ', ',', ';']).filter(|p| !p.is_empty()).take(3).map(day).collect()
}

/// A date as brokers and spreadsheets write it. `us` puts the month first in 1/2/2031.
fn read_date(s: &str, us: bool) -> Option<NaiveDate> {
    let s = s.trim();
    let p = date_parts(s);
    let n = |x: &str| x.parse::<u32>().ok();
    let year = |x: &str| n(x).filter(|_| matches!(x.len(), 2 | 4)).map(|y| if x.len() == 2 { 2000 + y as i32 } else { y as i32 });
    if p.first().is_some_and(|x| x.len() == 8 && x.chars().all(|c| c.is_ascii_digit())) {
        return NaiveDate::parse_from_str(p[0], "%Y%m%d").ok();
    }
    let [a, b, c] = p[..] else { return None };
    if a.len() == 4 {
        return NaiveDate::from_ymd_opt(year(a)?, n(b).or_else(|| month(b))?, n(c)?);
    }
    if let Some(m) = month(b) {
        return NaiveDate::from_ymd_opt(year(c)?, m, n(a)?);
    }
    if let Some(m) = month(a) {
        return NaiveDate::from_ymd_opt(year(c)?, m, n(b)?);
    }
    let (d, m) = if us { (b, a) } else { (a, b) };
    NaiveDate::from_ymd_opt(year(c)?, n(m)?, n(d)?)
}

/// Whether dates like 1/2/2031 have the month first: only when one of them can't be read any
/// other way.
fn month_first<'a>(dates: impl Iterator<Item = &'a str>) -> bool {
    let (mut first, mut second) = (0, 0);
    for d in dates {
        let p: Vec<Option<u32>> = date_parts(d).iter().map(|x| x.parse().ok()).collect();
        if let [Some(a), Some(b), Some(_)] = p[..] {
            if a < 1000 {
                (first, second) = (first.max(a), second.max(b));
            }
        }
    }
    second > 12 && first <= 12
}

/// Where each thing is, by its heading.
struct Columns {
    date: usize,
    ticker: Option<usize>,
    name: Option<usize>,
    market: Option<usize>,
    kind: Option<usize>,
    units: usize,
    price: Option<usize>,
    amount: Option<usize>,
    currency: Option<usize>,
    fees: Vec<usize>,
    class: Option<usize>,
    /// Interactive Brokers repeats every order as trades and closed lots.
    level: Option<usize>,
    /// The currency a heading names: "Cost (NZD)".
    price_in: Option<String>,
    amount_in: Option<String>,
}

fn named_currency(heading: &str) -> Option<String> {
    heading.split(|c: char| !c.is_alphanumeric()).find(|w| ["NZD", "AUD", "USD", "GBP", "EUR"].contains(w)).map(str::to_string)
}

fn columns(row: &[String]) -> Option<Columns> {
    let h: Vec<String> = row.iter().map(|c| c.to_lowercase()).collect();
    // The first of the tests that any heading passes.
    let first = |tests: &[&dyn Fn(&str) -> bool]| tests.iter().find_map(|t| h.iter().position(|x| t(x)));
    let is = |names: &'static [&'static str]| move |x: &str| names.contains(&x);
    let starts = |names: &'static [&'static str]| move |x: &str| names.iter().any(|n| x.starts_with(n));
    let date = first(&[&starts(&["trade date", "date/time", "purchase date", "transaction date", "order date", "filled"]), &|x| x.starts_with("date") || x == "bought" || x == "when"])?;
    let units = first(&[&starts(&["quantity", "qty", "units", "filled quantity", "number of"]), &is(&["shares", "unit", "amount of shares"])])?;
    let ticker = first(&[&starts(&["ticker", "symbol", "instrument code", "combined code", "security code"]), &is(&["code", "instrument", "stock", "security"])]);
    let name = first(&[&|x| x.contains("holding") || x.contains("company"), &is(&["name", "share", "investment", "fund", "security name", "instrument name", "description"])]).filter(|n| Some(*n) != ticker);
    ticker.or(name)?;
    let price = first(&[&is(&["price", "t. price", "unit price", "share price"]), &|x| x.contains("price") && !x.contains("currency") && !x.starts_with("c.")]);
    let amount = first(&[&starts(&["amount", "net amount", "total amount"]), &starts(&["cost", "proceeds"]), &starts(&["total", "consideration", "value", "net ", "paid"])]).filter(|a| *a != units);
    Some(Columns {
        date,
        ticker,
        name,
        market: first(&[&is(&["market code", "exchange code", "market", "exchange", "listing exchange"])]),
        kind: first(&[&is(&["transaction type", "buy/sell", "side", "action", "trade type"]), &is(&["type", "transaction", "order type"])]),
        units,
        price,
        amount,
        currency: first(&[&is(&["currency", "currencyprimary", "price currency", "trade currency", "instrument currency"]), &|x| x.starts_with("currency")]),
        fees: h.iter().enumerate().filter(|(_, x)| (x.contains("fee") || x.contains("brokerage") || x.contains("commission")) && !x.contains("currency")).map(|(i, _)| i).collect(),
        class: first(&[&is(&["asset category", "asset class", "assetclass"])]),
        level: first(&[&is(&["datadiscriminator", "levelofdetail"])]),
        price_in: price.and_then(|i| named_currency(&row[i])),
        amount_in: amount.and_then(|i| named_currency(&row[i])),
    })
}

#[derive(PartialEq)]
enum Way {
    In,
    Out,
}

fn way(kind: &str) -> Option<Way> {
    let k = kind.to_lowercase();
    if k == "b" || ["buy", "bought", "purchase", "reinvest", "drp"].iter().any(|w| k.contains(w)) {
        Some(Way::In)
    } else if k == "s" || ["sell", "sold", "sale"].iter().any(|w| k.contains(w)) {
        Some(Way::Out)
    } else {
        None
    }
}

/// The currency a share trades in, by its ending.
pub fn currency_of(ticker: &str) -> &'static str {
    match ticker.rsplit_once('.').map(|x| x.1) {
        Some("NZ") => "NZD",
        Some("AX") => "AUD",
        Some("L") => "GBP",
        Some("TO" | "V") => "CAD",
        Some("HK") => "HKD",
        Some("T") => "JPY",
        Some("SI") => "SGD",
        Some("DE" | "PA" | "AS" | "MI" | "MC" | "BR" | "LS" | "HE" | "F") => "EUR",
        _ => "USD",
    }
}

/// The symbol for a share as a broker writes it. A share you hold wins when the file doesn't
/// say which exchange.
fn which(written: &str, name: &str, market: &str, currency: &str, held: &[Held]) -> Option<String> {
    let (written, full) = (written.trim(), name.trim());
    let code = if written.is_empty() { bracket(full).map_or("", |b| b.1) } else { written };
    if code.is_empty() {
        return held.iter().find(|h| !full.is_empty() && h.name.eq_ignore_ascii_case(full)).map(|h| h.ticker.clone());
    }
    if !market.is_empty() {
        if let Some(s) = yahoo_symbol(&format!("{market}:{code}"), None).filter(|s| !s.contains(':')) {
            return Some(s);
        }
    }
    let upper = code.to_uppercase();
    let mut same = held.iter().filter(|h| h.ticker == upper || h.ticker.split('.').next() == Some(upper.as_str()));
    let known = same.next().filter(|_| same.next().is_none());
    if let Some(h) = known.filter(|h| currency.is_empty() || currency == HOME || currency_of(&h.ticker) == currency) {
        return Some(h.ticker.clone());
    }
    let exchange = match currency {
        "GBP" | "GBX" | "GBp" => "LSE",
        "CAD" => "TSX",
        "HKD" => "HKEX",
        "JPY" => "TYO",
        "SGD" => "SGX",
        _ => return Some(symbol(&upper, currency, "")).filter(|s| !s.is_empty()),
    };
    yahoo_symbol(&format!("{exchange}:{upper}"), None)
}

/// Reads buys and sells copied from a broker's file or a spreadsheet, headings included. `held`
/// helps to tell which exchange a bare code is on.
pub fn parse(text: &str, held: &[Held]) -> Result<ReadTrades, String> {
    let grid = cells(text);
    let heads: Vec<(usize, Columns)> = grid.iter().enumerate().filter_map(|(i, r)| Some((i, columns(r)?))).collect();
    if heads.is_empty() {
        return Err("No headings found. Copy the rows with their headings: it needs a date, a ticker (or the company's name), and the number of units.".into());
    }
    let mut out = ReadTrades::default();
    let mut others: BTreeMap<String, usize> = BTreeMap::new();
    for (i, (at, c)) in heads.iter().enumerate() {
        let head = &grid[*at];
        // Interactive Brokers puts several tables in one file; each line starts with its table's name.
        let sections = head.get(1).is_some_and(|x| x == "Header");
        let end = heads.get(i + 1).map_or(grid.len(), |n| n.0);
        let rows: Vec<&Vec<String>> = grid[at + 1..end].iter().filter(|r| !sections || (r.first() == head.first() && r.get(1).is_some_and(|x| x == "Data"))).collect();
        let us = month_first(rows.iter().filter_map(|r| r.get(c.date)).map(String::as_str));
        for r in rows {
            let get = |i: Option<usize>| i.and_then(|i| r.get(i)).map(|s| s.trim()).unwrap_or("");
            if !matches!(get(c.level).to_lowercase().as_str(), "" | "order" | "execution") {
                continue;
            }
            let class = get(c.class).to_lowercase();
            if !class.is_empty() && !["stock", "etf", "fund", "share", "stk"].iter().any(|w| class.starts_with(w)) && !class.contains("shares") {
                *others.entry(get(c.class).to_string()).or_default() += 1;
                continue;
            }
            let units = number(get(Some(c.units))).filter(|u| *u != 0.0);
            let kind = get(c.kind);
            let way = match (way(kind), units) {
                (Some(w), _) => w,
                (None, Some(u)) if kind.is_empty() => if u < 0.0 { Way::Out } else { Way::In },
                _ => {
                    // A total or an empty line has no kind either.
                    if !kind.is_empty() {
                        *others.entry(kind.to_string()).or_default() += 1;
                    }
                    continue;
                }
            };
            let said = get(c.currency).to_uppercase();
            let ticker = which(get(c.ticker), get(c.name), get(c.market), &said, held);
            let (Some(date), Some(units), Some(ticker)) = (read_date(get(Some(c.date)), us), units, ticker) else {
                out.unread += 1;
                continue;
            };
            let own = if said.is_empty() { currency_of(&ticker).to_string() } else { said };
            let fees: f64 = c.fees.iter().filter_map(|f| number(get(Some(*f)))).map(f64::abs).sum();
            let price = number(get(c.price)).filter(|p| *p > 0.0);
            let amount = number(get(c.amount)).map(f64::abs).filter(|a| *a > 0.0);
            // An amount in NZ dollars has the real exchange rate in it.
            let (cash, currency) = match (price, amount, &c.amount_in) {
                (_, Some(a), Some(cur)) if cur == HOME => (Some(a), HOME.to_string()),
                (Some(p), ..) => {
                    let gross = units.abs() * p;
                    (Some(if way == Way::In { gross + fees } else { (gross - fees).max(0.0) }), c.price_in.clone().unwrap_or(own))
                }
                (None, Some(a), cur) => (Some(a), cur.clone().unwrap_or(own)),
                _ => (None, own),
            };
            let name = get(c.name);
            let name = bracket(name).map_or(name, |b| &name[..b.0]).trim_end_matches([' ', '-', '\u{2013}', '\u{2014}']).to_string();
            out.trades.push(Trade { date, name: if name.is_empty() { held.iter().find(|h| h.ticker == ticker).map(|h| h.name.clone()).unwrap_or_default() } else { name }, ticker, units: if way == Way::In { units.abs() } else { -units.abs() }, cash, currency });
        }
    }
    out.others = others.into_iter().collect();
    if out.trades.is_empty() {
        return Err(if out.unread > 0 { format!("The headings were found, but the date, share or units couldn't be read on any of {} lines.", out.unread) } else { "The headings were found, but no buys or sells under them.".into() });
    }
    sort(&mut out.trades);
    Ok(out)
}

/// By day; on one day what was bought comes before what was sold.
fn sort(t: &mut [Trade]) {
    t.sort_by(|a, b| a.date.cmp(&b.date).then((a.units < 0.0).cmp(&(b.units < 0.0))).then_with(|| a.ticker.cmp(&b.ticker)));
}

/// Adds trades to those there already, leaving out the ones that are: files of a broker overlap.
/// The same buy twice on one day counts as two when one file has it twice. Returns how many
/// were new.
pub fn merge(old: &mut Vec<Trade>, new: Vec<Trade>) -> usize {
    let key = |t: &Trade| (t.date, t.ticker.clone(), (t.units * 1e4).round() as i64);
    let mut there: HashMap<_, usize> = HashMap::new();
    for t in old.iter() {
        *there.entry(key(t)).or_default() += 1;
    }
    let before = old.len();
    for t in new {
        match there.get_mut(&key(&t)) {
            Some(n) if *n > 0 => *n -= 1,
            _ => old.push(t),
        }
    }
    sort(old);
    old.len() - before
}

// ── Working out ──────────────────────────────────────────────────────────

/// Days since 1 January 1970.
pub fn day_number(d: NaiveDate) -> i64 {
    d.signed_duration_since(NaiveDate::default()).num_days()
}

/// Daily exchange rates by currency: NZ dollars for one.
#[derive(Debug, Clone, Default)]
pub struct Rates(pub HashMap<String, Closes>);

impl Rates {
    /// Before the first rate known, the first one stands in.
    pub fn at(&self, currency: &str, day: i64) -> Option<f64> {
        let (code, per) = unit(currency);
        if code == HOME {
            return Some(1.0 / per);
        }
        let c = self.0.get(code)?;
        Some(on(c, day).or(c.first().map(|x| x.1))? / per)
    }
}

/// What is known about a share's past, in the currency it trades in. Closes and dividends are
/// for today's units, as Yahoo gives them: a split has already been worked into them.
#[derive(Debug, Clone, Default)]
pub struct Past {
    pub currency: String,
    pub closes: Closes,
    /// The first day a buyer no longer gets it, and how much a unit.
    pub dividends: Vec<(i64, f64)>,
    /// How many units each unit became.
    pub splits: Vec<(i64, f64)>,
}

/// One share's money over time, in NZ dollars and today's units.
#[derive(Debug, Clone, Default)]
pub struct Story {
    /// How many units from each day on.
    units: Vec<(i64, f64)>,
    pub bought: Vec<(i64, f64)>,
    pub sold: Vec<(i64, f64)>,
    pub dividends: Vec<(i64, f64)>,
    prices: Closes,
    /// Trades without an amount, taken at the day's closing price.
    pub guessed: usize,
    /// More was sold than had been bought: a purchase is missing.
    pub short: bool,
}

/// `trades` are of one share, in order.
pub fn story(trades: &[Trade], past: &Past, rates: &Rates, today: i64) -> Story {
    let mut s = Story::default();
    let later = |day: i64| past.splits.iter().filter(|x| x.0 > day).map(|x| x.1).product::<f64>();
    let mut prices: Closes = past.closes.iter().filter_map(|(d, c)| Some((*d, c * rates.at(&past.currency, *d)?))).collect();
    let mut have = 0.0;
    for t in trades {
        let day = day_number(t.date);
        let units = t.units * later(day);
        let cash = match t.cash {
            Some(c) => rates.at(&t.currency, day).map(|r| c * r),
            None => {
                s.guessed += 1;
                on(&prices, day).or(prices.first().map(|p| p.1)).map(|p| p * units.abs())
            }
        };
        let Some(cash) = cash else { continue };
        // Nothing known of its price that early: what was paid stands in for it.
        if on(&prices, day).is_none() {
            prices.insert(prices.partition_point(|p| p.0 < day), (day, cash / units.abs()));
        }
        have += units;
        if have < -1e-6 * units.abs() {
            s.short = true;
        }
        // Selling the lot can leave a crumb behind.
        if have.abs() < 1e-6 * units.abs() {
            have = 0.0;
        }
        if units < 0.0 { s.sold.push((day, cash)) } else { s.bought.push((day, cash)) }
        s.units.push((day, have.max(0.0)));
    }
    if let Some((_, p)) = prices.last().copied().filter(|p| p.0 < today) {
        prices.push((today, p));
    }
    s.prices = prices;
    for (day, each) in &past.dividends {
        let had = s.units_on(day - 1);
        if had > 0.0 && *day <= today {
            if let Some(r) = rates.at(&past.currency, *day) {
                s.dividends.push((*day, had * each * r));
            }
        }
    }
    s
}

/// The same money in an index: bought on the same days, and the same part of it sold. `index` is
/// in NZ dollars with dividends counted. None when it doesn't go back far enough.
pub fn twin(s: &Story, index: &Closes) -> Option<Story> {
    // A sale with no purchase before it has no part to sell.
    on(index, s.bought.first().filter(|_| !s.short)?.0)?;
    let mut out = Story { bought: s.bought.clone(), prices: index.clone(), ..Default::default() };
    let (mut bought, mut sold) = (s.bought.iter(), s.sold.iter());
    let (mut own, mut have) = (0.0, 0.0);
    for (day, after) in &s.units {
        let price = on(index, *day)?;
        if *after >= own {
            have += bought.next()?.1 / price;
        } else {
            sold.next()?;
            let part = have * (own - after) / own;
            out.sold.push((*day, part * price));
            have -= part;
        }
        own = *after;
        out.units.push((*day, have));
    }
    Some(out)
}

fn up_to(l: &[(i64, f64)], day: i64) -> f64 {
    l.iter().take_while(|x| x.0 <= day).map(|x| x.1).sum()
}

impl Story {
    pub fn units_on(&self, day: i64) -> f64 {
        on(&self.units, day).unwrap_or(0.0)
    }

    pub fn worth(&self, day: i64) -> f64 {
        let u = self.units_on(day);
        if u > 0.0 { u * on(&self.prices, day).unwrap_or(0.0) } else { 0.0 }
    }

    fn put_in(&self, day: i64) -> f64 {
        up_to(&self.bought, day)
    }

    /// Money that came back by a day: sales and dividends.
    fn came_back(&self, day: i64) -> f64 {
        up_to(&self.sold, day) + up_to(&self.dividends, day)
    }

    /// The last day any of it was held.
    fn until(&self, to: i64) -> i64 {
        match self.units.iter().rfind(|u| u.0 <= to) {
            Some((d, u)) if *u <= 0.0 => *d,
            _ => to,
        }
    }
}

/// What a stretch of time brought.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize)]
pub struct Earned {
    /// Worth at the start; nothing when it starts before the first buy.
    pub before: f64,
    pub bought: f64,
    pub sold: f64,
    pub dividends: f64,
    pub worth: f64,
    pub gain: f64,
    /// The return on the money while it was in. A year's, like interest on a savings account;
    /// for less than a year, what it came to in all.
    pub rate: Option<f64>,
    pub yearly: bool,
    /// The first day money was in it.
    pub first: Option<i64>,
}

/// The yearly rate at which money put in (above zero) and taken out (below) grows to `worth` on
/// the day `end`. None when no rate fits.
pub fn yearly_rate(flows: &[(i64, f64)], end: i64, worth: f64) -> Option<f64> {
    // By how much the money would fall short of what it is worth, at a rate.
    let over = |r: f64| flows.iter().map(|(d, x)| x * (1.0 + r).powf((end - d) as f64 / 365.25)).sum::<f64>() - worth;
    if !flows.iter().any(|f| f.1 > 0.0 && f.0 < end) {
        return None;
    }
    // Rates to try, from losing nearly all of it to a thousandfold in a year. Near zero first:
    // odd orders of money in and out can fit more than one.
    let steps: Vec<f64> = (0..=200).map(|i| (1e-6f64.ln() + (1000f64.ln() - 1e-6f64.ln()) * i as f64 / 200.0).exp() - 1.0).collect();
    let (mut lo, hi) = steps.windows(2).filter(|w| (over(w[0]) <= 0.0) != (over(w[1]) <= 0.0)).map(|w| (w[0], w[1])).min_by(|a, b| a.0.abs().total_cmp(&b.0.abs()))?;
    let (mut hi, below) = (hi, over(lo) <= 0.0);
    for _ in 0..60 {
        let mid = (lo + hi) / 2.0;
        if (over(mid) <= 0.0) == below { lo = mid } else { hi = mid }
    }
    Some((lo + hi) / 2.0)
}

/// What shares brought together from the end of the day `from` to the end of the day `to`.
pub fn earned(all: &[&Story], from: i64, to: i64) -> Earned {
    let inside = |l: &[(i64, f64)]| -> Vec<(i64, f64)> { l.iter().filter(|x| x.0 > from && x.0 <= to).copied().collect() };
    let sum = |f: &dyn Fn(&Story) -> f64| all.iter().map(|s| f(s)).sum::<f64>();
    let mut e = Earned { before: sum(&|s| s.worth(from)), worth: sum(&|s| s.worth(to)), ..Default::default() };
    let mut flows: Vec<(i64, f64)> = if e.before > 0.0 { vec![(from, e.before)] } else { vec![] };
    for s in all {
        let (b, o, d) = (inside(&s.bought), inside(&s.sold), inside(&s.dividends));
        e.bought += b.iter().map(|x| x.1).sum::<f64>();
        e.sold += o.iter().map(|x| x.1).sum::<f64>();
        e.dividends += d.iter().map(|x| x.1).sum::<f64>();
        flows.extend(b);
        flows.extend(o.into_iter().chain(d).map(|(d, x)| (d, -x)));
    }
    e.gain = e.worth + e.sold + e.dividends - e.before - e.bought;
    e.first = flows.iter().filter(|f| f.1 > 0.0).map(|f| f.0).min();
    let Some(first) = e.first else { return e };
    let end = all.iter().map(|s| s.until(to)).max().unwrap_or(to).max(flows.iter().map(|f| f.0).max().unwrap_or(first));
    let years = (end - first) as f64 / 365.25;
    // A day short of a year still counts as one.
    e.yearly = end - first >= 364;
    e.rate = if end == first {
        // Bought today: the day's own gain.
        Some(e.gain / (e.before + e.bought))
    } else {
        yearly_rate(&flows, end, e.worth).map(|r| if e.yearly { r } else { (1.0 + r).powf(years) - 1.0 })
    };
    e
}

/// Where it stood at the end of a day.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Point {
    pub day: i64,
    pub worth: f64,
    /// Bought less sold and dividends.
    pub net: f64,
    /// In all, sales and dividends counted.
    pub gain: f64,
}

pub fn course(all: &[&Story], days: &[i64]) -> Vec<Point> {
    days.iter()
        .map(|&day| {
            let (worth, net) = all.iter().fold((0.0, 0.0), |(w, n), s| (w + s.worth(day), n + s.put_in(day) - s.came_back(day)));
            Point { day, worth, net, gain: worth - net }
        })
        .collect()
}

/// Days to draw from the first buy to today: at most `most`, the last always among them, and
/// weekdays only while there is room for every one.
pub fn days_to_draw(first: i64, today: i64, most: i64) -> Vec<i64> {
    let step = ((today - first) as f64 / most as f64).ceil().max(1.0) as i64;
    // Day 0 was a Thursday.
    let weekend = |d: i64| step == 1 && matches!((d + 3).rem_euclid(7), 5 | 6);
    let mut out: Vec<i64> = (0..).map(|i| today - i * step).take_while(|d| *d > first).filter(|d| *d == today || !weekend(*d)).collect();
    out.push(first);
    out.reverse();
    out
}

/// Each calendar year since the first buy, newest first, with the days it runs from and to.
pub fn years(first: i64, today: i64) -> Vec<(i32, i64, i64)> {
    let year = |d: i64| chrono::DateTime::from_timestamp(d * 86_400, 0).map_or(1970, |t| t.year());
    let last_day = |y: i32| NaiveDate::from_ymd_opt(y, 12, 31).map_or(0, day_number);
    (year(first)..=year(today)).rev().map(|y| (y, last_day(y - 1), last_day(y).min(today))).collect()
}

/// An index's change between two days.
pub fn change(index: &Closes, from: i64, to: i64) -> Option<f64> {
    Some(on(index, to)? / on(index, from)? - 1.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn near(a: f64, b: f64) {
        assert!((a - b).abs() < 1e-6 * b.abs().max(1.0), "{a} vs {b}");
    }

    fn d(s: &str) -> NaiveDate {
        NaiveDate::parse_from_str(s, "%Y-%m-%d").unwrap()
    }

    fn holding(ticker: &str, name: &str) -> Held {
        Held { ticker: ticker.into(), name: name.into(), sector: String::new(), fund: false, units: 1.0, cost: None, value: None }
    }

    fn short(t: &Trade) -> (String, &str, f64, Option<f64>, &str) {
        (t.date.to_string(), t.ticker.as_str(), t.units, t.cash.map(|c| (c * 100.0).round() / 100.0), t.currency.as_str())
    }

    #[test]
    fn reads_a_brokers_list() {
        let t = "Order ID,Trade date,Instrument code,Market code,Quantity,Price,Transaction type,Exchange rate,Exchange fee,Transaction fee,Currency,Amount,Transaction method\n\
            a1,2031-03-02 10:15:00 (NZDT),DEM,NZX,100.5,2.00,BUY,,0,1.00,nzd,202.00,MARKET\n\
            a2,2031-04-05,DML,ASX,10,30,SELL,1.1,0.5,1.5,aud,298,LIMIT\n\
            a3,2031-02-01,DEMO,NASDAQ,2,50,BUY,0.6,,0.5,usd,100.5,LIMIT\n\
            a4,2031-05-01,DEM,NZX,,,DIVIDEND,,,,nzd,4.20,\n";
        let r = parse(t, &[]).unwrap();
        assert_eq!(r.trades.iter().map(short).collect::<Vec<_>>(), [
            ("2031-02-01".into(), "DEMO", 2.0, Some(100.5), "USD"),
            ("2031-03-02".into(), "DEM.NZ", 100.5, Some(202.0), "NZD"),
            ("2031-04-05".into(), "DML.AX", -10.0, Some(298.0), "AUD"),
        ]);
        assert_eq!((r.others, r.unread), (vec![("DIVIDEND".to_string(), 1)], 0));
    }

    #[test]
    fn reads_interactive_brokers_statement() {
        let t = "Statement,Header,Field Name,Field Value\nStatement,Data,Period,\"January 1, 2031 - December 31, 2031\"\n\
            Trades,Header,DataDiscriminator,Asset Category,Currency,Symbol,Date/Time,Quantity,T. Price,C. Price,Proceeds,Comm/Fee,Basis,Realized P/L,MTM P/L,Code\n\
            Trades,Data,Order,Stocks,USD,DEMO,\"2031-01-05, 09:30:00\",\"1,000\",12.5,12.6,-12500,-1.5,12501.5,0,100,O\n\
            Trades,Data,ClosedLot,Stocks,USD,DEMO,2031-01-05,-4,12.5,,,,,,,\n\
            Trades,Data,Order,Stocks,USD,DEMO,\"2031-06-05, 09:30:00\",-400,20,20,8000,-1,-5000,2999,0,C\n\
            Trades,SubTotal,,Stocks,USD,DEMO,,600,,,-4500,-2.5,,,,\n\
            Trades,Data,Order,Forex,NZD,USD.NZD,\"2031-01-04, 09:30:00\",5000,1.7,,-8500,-2,,,,\n\
            Dividends,Header,Currency,Date,Description,Amount\nDividends,Data,USD,2031-03-01,DEMO cash dividend,12\n";
        let r = parse(t, &[]).unwrap();
        assert_eq!(r.trades.iter().map(short).collect::<Vec<_>>(), [("2031-01-05".into(), "DEMO", 1000.0, Some(12501.5), "USD"), ("2031-06-05".into(), "DEMO", -400.0, Some(7999.0), "USD")]);
        assert_eq!(r.others, vec![("Forex".to_string(), 1)]);
    }

    #[test]
    fn reads_a_list_of_your_own() {
        let held = [holding("DEM.NZ", "Demo Dairy"), holding("DML.AX", "Demo Labs"), holding("DEMO", "Demo Chips")];
        // Day first, the exchange from what is held, and an amount in NZ dollars.
        let t = "Date\tCompany\tTicker\tUnits\tCost (NZD)\n3/2/2031\t\tDEM\t10\t$25.00\n13 Mar 2031\t\tDML\t-4\t\n4/2/31\tDemo Chips\t\t5\t700\n\tTotal\t\t11\t\nsoon\t\tDEM\t1\t\n";
        let r = parse(t, &held).unwrap();
        assert_eq!(r.trades.iter().map(short).collect::<Vec<_>>(), [
            ("2031-02-03".into(), "DEM.NZ", 10.0, Some(25.0), "NZD"),
            ("2031-02-04".into(), "DEMO", 5.0, Some(700.0), "NZD"),
            ("2031-03-13".into(), "DML.AX", -4.0, None, "AUD"),
        ]);
        assert_eq!((r.trades[0].name.as_str(), r.unread), ("Demo Dairy", 2));
        // Month first when no other reading fits.
        let r = parse("Date,Symbol,Side,Qty,Price\n2/3/2031,DEMO,B,1,5\n2/25/2031,DEMO,S,1,6", &[]).unwrap();
        assert_eq!(r.trades.iter().map(|t| (t.date.to_string(), t.units)).collect::<Vec<_>>(), [("2031-02-03".into(), 1.0), ("2031-02-25".into(), -1.0)]);
        assert!(parse("DEMO,1,2", &[]).unwrap_err().contains("headings"));
        assert!(parse("Date,Ticker,Units\n", &[]).unwrap_err().contains("no buys"));
        assert!(parse("Date,Ticker,Units\nx,DEMO,1", &[]).unwrap_err().contains("any of 1"));
    }

    fn trade(date: &str, units: f64, cash: Option<f64>) -> Trade {
        Trade { date: d(date), ticker: "DEMO".into(), name: String::new(), units, cash, currency: "USD".into() }
    }

    #[test]
    fn reads_dates_many_ways() {
        for s in ["2031-10-05", "2031/10/5", "20311005", "20311005;093000", "2031-10-05T10:15:00Z", "5/10/2031", "05-10-31", "5-OCT-2031", "5 October 2031", "Oct 5, 2031", "5.10.2031 09:30"] {
            assert_eq!(read_date(s, false), Some(d("2031-10-05")), "{s}");
        }
        assert_eq!(read_date("10/5/2031", true), Some(d("2031-10-05")));
        for s in ["", "soon", "13/13/2031", "5/10", "5/10/031"] {
            assert_eq!(read_date(s, false), None, "{s}");
        }
    }

    #[test]
    fn a_second_file_adds_only_what_is_new() {
        let mut have = vec![trade("2031-01-05", 5.0, Some(50.0)), trade("2031-02-05", 5.0, None)];
        // The same buy twice in one file is two buys; one of them was there.
        let new = vec![trade("2031-01-05", 5.0, Some(50.0)), trade("2031-01-05", 5.0, Some(50.0)), trade("2031-01-03", -1.0, None), trade("2031-02-05", 5.0, Some(9.0))];
        assert_eq!(merge(&mut have, new.clone()), 2);
        assert_eq!(have.iter().map(|t| (t.date.to_string(), t.units)).collect::<Vec<_>>(), [("2031-01-03".into(), -1.0), ("2031-01-05".into(), 5.0), ("2031-01-05".into(), 5.0), ("2031-02-05".into(), 5.0)]);
        assert_eq!(merge(&mut have, new), 0);
    }

    /// NZ$1.50 to the US dollar until day 400, then NZ$2.
    fn rates() -> Rates {
        Rates([("USD".to_string(), vec![(0, 1.5), (400, 2.0)])].into())
    }

    fn at(day: i64) -> String {
        (NaiveDate::default() + chrono::Duration::days(day)).to_string()
    }

    #[test]
    fn rates_of_return() {
        assert!((yearly_rate(&[(0, 100.0)], 731, 121.0).unwrap() - 0.1).abs() < 1e-3);
        // Half taken out on the way doesn't change the rate.
        let r = yearly_rate(&[(0, 100.0), (365, -55.0)], 730, 60.5).unwrap();
        assert!((r - 0.1).abs() < 1e-3, "{r}");
        assert!(yearly_rate(&[(0, 100.0)], 365, 0.001).unwrap() < -0.99);
        assert_eq!(yearly_rate(&[], 10, 5.0), None);
        assert_eq!(yearly_rate(&[(10, 5.0)], 10, 5.0), None);
    }

    #[test]
    fn a_share_from_first_buy_to_now() {
        // 10 at US$10, a two-for-one split, 5 sold at US$8, and a dividend each side of the split.
        let past = Past { currency: "USD".into(), closes: vec![(0, 5.0), (100, 6.0), (500, 9.0)], dividends: vec![(50, 0.5), (100, 1.0), (300, 0.2), (900, 1.0)], splits: vec![(200, 2.0)] };
        let t = [trade(&at(100), 10.0, Some(101.0)), trade(&at(450), -5.0, Some(40.0))];
        let s = story(&t, &past, &rates(), 800);
        // Bought on the day itself: too late for that dividend. Those to come don't count.
        assert_eq!(s.dividends, [(300, 20.0 * 0.2 * 1.5)]);
        assert_eq!((s.units_on(99), s.units_on(100), s.units_on(800)), (0.0, 20.0, 15.0));
        near(s.worth(800), 15.0 * 9.0 * 2.0);
        // The exchange rate moves the worth between closes only when the next close comes.
        near(s.worth(150), 20.0 * 6.0 * 1.5);
        let e = earned(&[&s], -1, 800);
        near(e.bought, 151.5);
        near(e.sold, 80.0);
        near(e.gain, 270.0 + 80.0 + 6.0 - 151.5);
        assert!(e.yearly && e.first == Some(100) && !s.short && s.guessed == 0);
        near(yearly_rate(&[(100, 151.5), (300, -6.0), (450, -80.0)], 800, 270.0).unwrap(), e.rate.unwrap());
        // The parts of the time add up to the whole.
        let (a, b) = (earned(&[&s], -1, 360), earned(&[&s], 360, 800));
        near(a.gain + b.gain, e.gain);
        near(b.before, a.worth);
        assert!(!a.yearly);
        let c = course(&[&s], &[100, 300, 800]);
        near(c[2].gain, e.gain);
        near(c[1].net, 145.5);
    }

    #[test]
    fn gaps_are_filled_or_flagged() {
        // No amount: the day's close. Sold altogether: the rate stops with the sale.
        let past = Past { currency: "USD".into(), closes: vec![(0, 10.0), (100, 11.0), (900, 50.0)], ..Default::default() };
        let s = story(&[trade(&at(0), 3.0, None), trade(&at(100), -3.0, None)], &past, &rates(), 1000);
        let e = earned(&[&s], -1, 1000);
        assert_eq!((s.guessed, e.worth, e.yearly), (2, 0.0, false));
        near(e.rate.unwrap(), 0.1);
        // Sold without having been bought.
        assert!(story(&[trade(&at(5), -3.0, Some(1.0))], &past, &rates(), 10).short);
        // A company that is gone: what was paid is all that is known.
        let s = story(&[trade(&at(5), 2.0, Some(10.0))], &Past { currency: "USD".into(), ..Default::default() }, &rates(), 300);
        near(s.worth(300), 15.0);
        // Bought today.
        let e = earned(&[&story(&[trade(&at(100), 1.0, Some(10.0))], &past, &rates(), 100)], -1, 100);
        near(e.rate.unwrap(), 0.1);
    }

    #[test]
    fn the_same_money_in_an_index() {
        let past = Past { currency: "NZD".into(), closes: vec![(0, 10.0), (400, 30.0), (800, 30.0)], ..Default::default() };
        let mine = |c: f64, day: i64, u: f64| Trade { currency: "NZD".into(), ..trade(&at(day), u, Some(c)) };
        let s = story(&[mine(100.0, 0, 10.0), mine(150.0, 400, -5.0)], &past, &rates(), 800);
        let t = twin(&s, &vec![(0, 1.0), (400, 1.2), (800, 1.5)]).unwrap();
        // Half of 100 units sold at 1.2, the rest worth 1.5.
        assert_eq!(t.sold, [(400, 60.0)]);
        near(t.worth(800), 75.0);
        near(earned(&[&t], -1, 800).gain, 35.0);
        assert!(twin(&s, &vec![(5, 1.0)]).is_none());
    }

    #[test]
    fn days_and_years() {
        let days = days_to_draw(0, 1000, 100);
        assert_eq!((days[0], *days.last().unwrap(), days.len()), (0, 1000, 101));
        // 1 to 14 January 1970, without the weekends: the 3rd, 4th, 10th and 11th.
        assert_eq!(days_to_draw(0, 13, 100), [0, 1, 4, 5, 6, 7, 8, 11, 12, 13]);
        assert_eq!(days_to_draw(5, 5, 100), [5]);
        let y = years(day_number(d("2030-06-01")), day_number(d("2031-02-01")));
        assert_eq!(y, [(2031, day_number(d("2030-12-31")), day_number(d("2031-02-01"))), (2030, day_number(d("2029-12-31")), day_number(d("2030-12-31")))]);
        near(change(&vec![(0, 2.0), (5, 3.0)], 1, 9).unwrap(), 0.5);
    }
}

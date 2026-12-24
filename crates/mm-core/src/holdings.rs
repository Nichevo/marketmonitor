//! Your own shares: reading a holdings table pasted from a spreadsheet, how much of a gain came
//! from the market, the sector, the company and the exchange rate, and whether too much sits in
//! one place. Money is in the home currency (NZ dollars).

use crate::moves::split;
use crate::symbols::{is_valid_symbol, yahoo_symbol};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// One line of the holdings table.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Row {
    pub platform: String,
    /// Without the ticker and the number of shares.
    pub name: String,
    /// The symbol prices are looked up with; empty for a fund or cash.
    pub ticker: String,
    pub units: Option<f64>,
    /// What all of it cost.
    pub cost: Option<f64>,
    /// The value in the table when it was pasted.
    pub value: Option<f64>,
    /// The currency it moves with, as the table says it.
    pub currency: String,
    pub sector: String,
    /// A fund or ETF rather than one company.
    pub fund: bool,
}

impl Row {
    /// Priced live: the app knows what it is and how many there are.
    pub fn live(&self) -> bool {
        !self.ticker.is_empty() && self.units.is_some_and(|u| u > 0.0)
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Pasted {
    pub rows: Vec<Row>,
    /// Lines with neither a value nor a number of units.
    pub skipped: usize,
}

/// Cells of a copied table. Spreadsheets put tabs between cells, and quotes around a cell that
/// holds a tab, a quote or a line break.
pub(crate) fn cells(text: &str) -> Vec<Vec<String>> {
    let sep = if text.contains('\t') { '\t' } else { ',' };
    let (mut rows, mut row, mut cell, mut quoted) = (vec![], vec![], String::new(), false);
    let mut it = text.chars().peekable();
    while let Some(c) = it.next() {
        match c {
            '"' if quoted && it.peek() == Some(&'"') => {
                it.next();
                cell.push('"');
            }
            '"' if quoted => quoted = false,
            '"' if cell.is_empty() => quoted = true,
            '\r' if !quoted => {}
            '\n' if !quoted => {
                row.push(std::mem::take(&mut cell).trim().to_string());
                rows.push(std::mem::take(&mut row));
            }
            c if c == sep && !quoted => row.push(std::mem::take(&mut cell).trim().to_string()),
            c => cell.push(c),
        }
    }
    row.push(cell.trim().to_string());
    rows.push(row);
    rows.retain(|r| r.iter().any(|c| !c.is_empty()));
    rows
}

/// "$1,234.50", "(12.5)" or "NZ$ 40" as a number.
pub(crate) fn number(s: &str) -> Option<f64> {
    let digits: String = s.chars().filter(|c| c.is_ascii_digit() || *c == '.').collect();
    let n: f64 = digits.parse().ok()?;
    let less = s.contains('-') || s.contains('\u{2212}') || (s.trim().starts_with('(') && s.trim().ends_with(')'));
    Some(if less { -n } else { n })
}

/// A ticker in brackets, as in "Example Co (EXC) - 10 shares": where the bracket starts and what
/// is in it. "(EXC, ASX)" and "(EXC ADR)" count; "(hedged half)" and "(2022, 2023)" don't.
pub(crate) fn bracket(name: &str) -> Option<(usize, &str)> {
    name.match_indices('(').find_map(|(i, _)| {
        let inside = name[i + 1..].split(')').next()?;
        let code = inside.split([',', ' ']).next()?;
        let ok = code.len() <= 14 && code.chars().any(|c| c.is_ascii_uppercase()) && code.chars().all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || matches!(c, '.' | ':' | '-'));
        ok.then_some((i, inside))
    })
}

/// The symbol for a ticker as written, using its exchange when given, else the currency it
/// trades in, else what kind of share the table says it is.
pub(crate) fn symbol(written: &str, currency: &str, class: &str) -> String {
    let mut parts = written.split([',', ' ']).map(str::trim).filter(|p| !p.is_empty());
    let code = parts.next().unwrap_or("");
    if let Some(s) = parts.next().and_then(|ex| yahoo_symbol(&format!("{ex}:{code}"), None)).filter(|s| !s.contains(':')) {
        return s;
    }
    let class = class.to_lowercase();
    let country = match currency.trim().to_uppercase().as_str() {
        "NZD" => Some("NZ"),
        "AUD" => Some("AU"),
        "USD" => None,
        _ if class.starts_with("nz ") || class.contains("new zealand") => Some("NZ"),
        _ if class.contains("australian") => Some("AU"),
        _ => None,
    };
    yahoo_symbol(code, country).filter(|s| is_valid_symbol(s)).unwrap_or_default()
}

/// Sector names as share indexes write them, turned into the names the rest of the app uses.
fn sector_name(s: &str) -> String {
    match s.trim().to_lowercase().as_str() {
        "health care" => "Healthcare",
        "information technology" | "tech" => "Technology",
        "consumer discretionary" => "Consumer Cyclical",
        "consumer staples" => "Consumer Defensive",
        "financials" => "Financial Services",
        "materials" => "Basic Materials",
        _ => s.trim(),
    }
    .to_string()
}

/// The number before "shares" or "units" at the end of a name.
fn units_in(name: &str) -> Option<f64> {
    let words: Vec<&str> = name.split_whitespace().collect();
    let i = words.iter().position(|w| ["shares", "units", "adrs"].contains(&w.to_lowercase().as_str()))?;
    let w = words.get(i.checked_sub(1)?)?;
    w.chars().all(|c| c.is_ascii_digit() || matches!(c, '.' | ',')).then(|| number(w)).flatten()
}

/// Reads a holdings table copied from a spreadsheet, headings included. Columns are found by
/// their heading, so their order doesn't matter and others are ignored.
pub fn parse(text: &str) -> Result<Pasted, String> {
    let grid = cells(text);
    let find = |r: &[String], test: &dyn Fn(&str) -> bool| r.iter().position(|h| test(&h.to_lowercase()));
    let is_name = |h: &str| h.contains("holding") && !h.contains("direct holdings") || ["name", "company", "share", "fund", "investment"].contains(&h);
    let is_units = |h: &str| ["units", "unit", "shares", "quantity", "qty"].iter().any(|w| h == *w || h.starts_with(&format!("{w} ")));
    let is_value = |h: &str| h.starts_with("value") && !h.contains("date");
    let is_ticker = |h: &str| h.starts_with("ticker") || h.starts_with("symbol") || h == "code";
    let at = grid
        .iter()
        .take(10)
        .position(|r| (find(r, &is_name).is_some() || find(r, &is_ticker).is_some()) && (find(r, &is_units).is_some() || find(r, &is_value).is_some()))
        .ok_or("No headings found. Copy the whole Holdings tab, with its first row: it needs a holding or ticker column, and a units or value column.")?;
    let head = &grid[at];
    let col = |test: &dyn Fn(&str) -> bool| find(head, test);
    let (name, units, value, ticker) = (col(&is_name), col(&is_units), col(&is_value), col(&is_ticker));
    let platform = col(&|h| h.starts_with("platform") || h.starts_with("broker") || h.starts_with("provider"));
    let cost = col(&|h| h.starts_with("cost"));
    let currency = col(&|h| h.starts_with("currency"));
    let class = col(&|h| h.contains("asset class"));
    let sector = col(&|h| h.contains("sector"));
    let fees = col(&|h| h.starts_with("fee"));
    let mut out = Pasted::default();
    for r in &grid[at + 1..] {
        let get = |c: Option<usize>| c.and_then(|i| r.get(i)).map(String::as_str).unwrap_or("");
        let (full, class) = (get(name), get(class));
        let units = number(get(units)).or_else(|| units_in(full)).filter(|u| *u > 0.0);
        let value = number(get(value));
        if units.is_none() && value.is_none() {
            out.skipped += 1;
            continue;
        }
        let found = bracket(full);
        let written = if get(ticker).is_empty() { found.map_or("", |b| b.1) } else { get(ticker) };
        let short = found.map_or(full, |b| &full[..b.0]).trim_end_matches([' ', '-', '\u{2013}', '\u{2014}']);
        let words = full.to_lowercase();
        let fund = number(get(fees)).is_some_and(|f| f > 0.0) || words.split(|c: char| !c.is_alphanumeric()).any(|w| ["etf", "fund", "trust", "index", "portfolio", "kiwisaver"].contains(&w));
        out.rows.push(Row {
            platform: get(platform).into(),
            name: [short, full, written, get(platform)].into_iter().find(|n| !n.is_empty()).unwrap_or("").into(),
            // A code with no units (a fund sold under an ETF's name, say) can't be priced live.
            ticker: if units.is_some() { symbol(written, get(currency), class) } else { String::new() },
            units,
            cost: number(get(cost)).filter(|c| *c > 0.0),
            value,
            currency: get(currency).into(),
            sector: sector_name(get(sector)),
            fund,
        });
    }
    if out.rows.is_empty() {
        return Err("The headings were found, but no holdings under them.".into());
    }
    Ok(out)
}

/// The same share held in several places: units and cost together. The cost is known only when
/// every part's is.
#[derive(Debug, Clone, PartialEq)]
pub struct Held {
    pub ticker: String,
    pub name: String,
    pub sector: String,
    pub fund: bool,
    pub units: f64,
    pub cost: Option<f64>,
    pub value: Option<f64>,
}

pub fn together(rows: &[Row]) -> Vec<Held> {
    let mut out: Vec<Held> = vec![];
    for r in rows.iter().filter(|r| r.live()) {
        let units = r.units.unwrap_or(0.0);
        match out.iter_mut().find(|h| h.ticker == r.ticker) {
            Some(h) => {
                h.units += units;
                h.cost = h.cost.zip(r.cost).map(|(a, b)| a + b);
                h.value = h.value.zip(r.value).map(|(a, b)| a + b);
                if h.sector.is_empty() {
                    h.sector = r.sector.clone();
                }
            }
            None => out.push(Held { ticker: r.ticker.clone(), name: r.name.clone(), sector: r.sector.clone(), fund: r.fund, units, cost: r.cost, value: r.value }),
        }
    }
    out
}

/// A change in value split four ways; the parts add up to `add`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize)]
pub struct Causes {
    pub before: f64,
    pub add: f64,
    /// Its market's move times how strongly it follows it.
    pub market: f64,
    /// What its sector did beyond the market.
    pub sector: f64,
    /// What is left over.
    pub own: f64,
    /// What the exchange rate did, at today's price.
    pub fx: f64,
}

/// `then` and `now` are (price in its own currency, home currency per unit of that currency).
/// With no index to compare with, the whole price move counts as its own.
pub fn causes(units: f64, then: (f64, f64), now: (f64, f64), index: Option<f64>, sector: Option<f64>, beta: f64) -> Causes {
    let before = units * then.0 * then.1;
    let change = now.0 / then.0 - 1.0;
    let p = split(change, index.unwrap_or(0.0), index.and(sector), if index.is_some() { beta } else { 0.0 });
    Causes {
        before,
        add: units * now.0 * now.1 - before,
        market: before * p.market,
        sector: before * p.sector.unwrap_or(0.0),
        own: before * p.own,
        fx: units * now.0 * (now.1 - then.1),
    }
}

impl std::iter::Sum for Causes {
    fn sum<I: Iterator<Item = Causes>>(it: I) -> Causes {
        it.fold(Causes::default(), |a, b| Causes { before: a.before + b.before, add: a.add + b.add, market: a.market + b.market, sector: a.sector + b.sector, own: a.own + b.own, fx: a.fx + b.fx })
    }
}

/// Something held, for adding up what is in one place.
#[derive(Debug, Clone, Default)]
pub struct Item {
    pub value: f64,
    pub platform: String,
    /// The company, when it is one company's shares.
    pub company: Option<String>,
    pub sector: String,
    pub currency: String,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Slice {
    pub name: String,
    pub value: f64,
    pub share: f64,
    pub over: bool,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct Mix {
    pub company: Vec<Slice>,
    pub sector: Vec<Slice>,
    pub currency: Vec<Slice>,
    pub platform: Vec<Slice>,
}

pub const NO_SECTOR: &str = "Funds, cash and other";
pub const HOME: &str = "NZD";

/// A currency's code and how many of Yahoo's units make one: London quotes in pence, Chicago's
/// grain in cents.
pub fn unit(currency: &str) -> (&str, f64) {
    match currency {
        "GBp" | "GBX" => ("GBP", 100.0),
        "USX" | "USc" => ("USD", 100.0),
        "ZAc" => ("ZAR", 100.0),
        "ILA" => ("ILS", 100.0),
        c => (c, 1.0),
    }
}

/// How much sits in each company, sector, currency and platform, largest first, and whether it
/// is over its limit (`company` for one company, `group` for the others; as fractions). Your own
/// currency, mixtures and "other" are never over: they aren't one place.
pub fn mix(items: &[Item], company: f64, group: f64) -> Mix {
    let total: f64 = items.iter().map(|i| i.value).sum();
    let by = |limit: f64, key: &dyn Fn(&Item) -> Option<String>, fine: &dyn Fn(&str) -> bool| {
        let mut m: BTreeMap<String, f64> = BTreeMap::new();
        for i in items {
            if let Some(k) = key(i) {
                *m.entry(k).or_default() += i.value;
            }
        }
        let mut out: Vec<Slice> = m.into_iter().map(|(name, value)| { let share = if total > 0.0 { value / total } else { 0.0 }; Slice { over: share > limit && !fine(&name), name, value, share } }).collect();
        out.sort_by(|a, b| b.value.total_cmp(&a.value));
        out
    };
    let or = |s: &str, other: &str| Some(if s.is_empty() { other.to_string() } else { s.to_string() });
    Mix {
        company: by(company, &|i| i.company.clone(), &|_| false),
        sector: by(group, &|i| or(&i.sector, NO_SECTOR), &|n| n == NO_SECTOR),
        currency: by(group, &|i| or(&i.currency, "Other"), &|n| {
            let n = n.to_lowercase();
            n == HOME.to_lowercase() || ["mix", "other", "hedged"].iter().any(|w| n.contains(w))
        }),
        platform: by(group, &|i| or(&i.platform, "Other"), &|n| n == "Other"),
    }
}

/// Closes by day number, oldest first.
pub type Closes = Vec<(i64, f64)>;

/// One share for `path`: units, its closes, and its currency's (None for the home currency).
pub struct Leg {
    pub units: f64,
    pub closes: Closes,
    pub fx: Option<Closes>,
}

/// The close that stood on a day.
pub fn on(c: &[(i64, f64)], day: i64) -> Option<f64> {
    let i = c.partition_point(|x| x.0 <= day);
    (i > 0).then(|| c[i - 1].1)
}

/// The value of today's units together on every day from `start` to `end` that any of the shares
/// traded, and on `end`, as a change from the first. Each price stands until the next. Empty when a share has no
/// price that far back.
pub fn path(legs: &[Leg], start: i64, end: i64) -> Vec<(i64, f64)> {
    let days: BTreeSet<i64> = legs.iter().flat_map(|l| l.closes.iter().map(|c| c.0)).filter(|d| *d > start && *d < end).chain([start, end]).collect();
    let worth = |day: i64| legs.iter().map(|l| Some(l.units * on(&l.closes, day)? * l.fx.as_ref().map_or(Some(1.0), |f| on(f, day))?)).sum::<Option<f64>>();
    let Some(first) = worth(start).filter(|v| *v > 0.0) else { return vec![] };
    days.into_iter().filter_map(|d| Some((d, worth(d)? / first - 1.0))).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const TABLE: &str = "Platform\tFund or holding\tValue (NZD)\tValue date\tAsset class\tCurrency exposure\tFees % pa\tNotes\tLook-through sector (direct holdings not on the tab)\tUnits\tCost (NZD)\n\
        Broker A\tExample Health (EXH) \u{2013} ordinary shares\t$1,000.00\t1/12/2031\tNZ shares\tNZD\t0.00%\t\"a \"\"note\"\"\nover two lines\"\t\t100\t\n\
        Broker B\tDemo Labs (DML, ASX) \u{2013} 1,200.5 shares\t600\t\tNZ shares\tAUD\t0.00%\t\tHealth Care\t\t450\n\
        Broker B\tSample Bio (SBIO ADR) \u{2013} 3 ADRs\t90\t\tAustralian shares\tUSD\t0.00%\t\tHealth Care\t3\t120\n\
        Broker B\tSample Miners ETF (SMIN) \u{2013} 2 units\t200\t\tGlobal shares\tUSD\t0.65%\t\tMaterials\t2\t150\n\
        Funds R Us\tSample Europe ETF (SEU)\t300\t\tGlobal shares\tOther\t0.55%\t\t\t\t\n\
        Funds R Us\tSample Growth \u{2013} shares (hedged half)\t400\t\tGlobal shares\tNZD\t0.4%\t\t\t\t\n\
        Term deposit\t\t5,000\t\tCash / term deposit\tNZD\t0.00%\n\
        \tTotal of nothing\n";

    fn near(a: f64, b: f64) {
        assert!((a - b).abs() < 1e-9, "{a} vs {b}");
    }

    #[test]
    fn reads_a_pasted_table() {
        let p = parse(TABLE).unwrap();
        assert_eq!(p.skipped, 1);
        let of = |i: usize| (p.rows[i].name.as_str(), p.rows[i].ticker.as_str(), p.rows[i].units, p.rows[i].cost, p.rows[i].fund);
        assert_eq!(of(0), ("Example Health", "EXH.NZ", Some(100.0), None, false));
        // The exchange in the brackets wins over the asset class; units come from the name.
        assert_eq!(of(1), ("Demo Labs", "DML.AX", Some(1200.5), Some(450.0), false));
        // A US-dollar listing of an Australian company.
        assert_eq!(of(2), ("Sample Bio", "SBIO", Some(3.0), Some(120.0), false));
        assert_eq!(of(3), ("Sample Miners ETF", "SMIN", Some(2.0), Some(150.0), true));
        assert_eq!((p.rows[3].sector.as_str(), p.rows[0].value), ("Basic Materials", Some(1000.0)));
        // No units: kept at the table's value.
        assert_eq!(of(4), ("Sample Europe ETF", "", None, None, true));
        assert!(p.rows[5].ticker.is_empty() && p.rows[5].name.ends_with("(hedged half)"));
        assert_eq!((p.rows[6].name.as_str(), p.rows[6].value), ("Term deposit", Some(5000.0)));
        assert_eq!(p.rows.iter().filter(|r| r.live()).count(), 4);
    }

    #[test]
    fn reads_a_simple_list_and_explains_a_bad_one() {
        let p = parse("Ticker,Units,Cost\nDEMO1,5,100\nNZX:DEM,10,\n").unwrap();
        assert_eq!(p.rows.iter().map(|r| r.ticker.as_str()).collect::<Vec<_>>(), ["DEMO1", "DEM.NZ"]);
        assert_eq!(p.rows[0].name, "DEMO1");
        assert!(parse("DEMO1\t5\nDEMO2\t6").unwrap_err().contains("headings"));
        assert!(parse("Ticker\tUnits\n").is_err());
        assert!(parse("").is_err());
    }

    #[test]
    fn the_same_share_in_two_places_is_one() {
        let r = |units, cost| Row { ticker: "DEMO1".into(), units: Some(units), cost, ..Default::default() };
        let h = together(&[r(2.0, Some(10.0)), r(3.0, Some(20.0)), Row { ticker: "DEMO2".into(), ..Default::default() }]);
        assert_eq!((h.len(), h[0].units, h[0].cost), (1, 5.0, Some(30.0)));
        assert_eq!(together(&[r(2.0, Some(10.0)), r(3.0, None)])[0].cost, None);
    }

    #[test]
    fn causes_add_up() {
        // 10 shares from $100 to $120 while the US dollar went from 1.60 to 1.70.
        let c = causes(10.0, (100.0, 1.6), (120.0, 1.7), Some(0.05), Some(0.08), 1.2);
        near(c.before, 1600.0);
        near(c.add, 440.0);
        near(c.market, 96.0);
        near(c.sector, 48.0);
        near(c.own, 176.0);
        near(c.fx, 120.0);
        near(c.market + c.sector + c.own + c.fx, c.add);
        // No index: all its own, whatever the sector did.
        let c = causes(1.0, (10.0, 1.0), (11.0, 1.0), None, Some(0.5), 1.0);
        near(c.own, 1.0);
        near(c.market + c.sector + c.fx, 0.0);
        near([c, c].into_iter().sum::<Causes>().add, 2.0);
    }

    #[test]
    fn limits_flag_what_is_one_place() {
        let i = |v: f64, co: Option<&str>, sec: &str, cur: &str| Item { value: v, platform: "Broker A".into(), company: co.map(Into::into), sector: sec.into(), currency: cur.into() };
        let m = mix(&[i(15.0, Some("Example Co"), "Energy", "USD"), i(15.0, Some("Demo Co"), "Energy", "USD"), i(70.0, None, "", "NZD")], 0.15, 0.25);
        assert_eq!(m.company.iter().map(|s| s.over).collect::<Vec<_>>(), [false, false]);
        assert_eq!(m.sector.iter().map(|s| (s.name.as_str(), s.over)).collect::<Vec<_>>(), [(NO_SECTOR, false), ("Energy", true)]);
        assert_eq!(m.currency.iter().map(|s| s.over).collect::<Vec<_>>(), [false, true]);
        assert!(m.platform[0].over);
        near(m.sector[1].share, 0.3);
        assert!(mix(&[], 0.1, 0.25).company.is_empty());
    }

    #[test]
    fn the_line_carries_prices_over_gaps() {
        let a = Leg { units: 1.0, closes: vec![(9, 100.0), (11, 110.0), (12, 120.0)], fx: None };
        let b = Leg { units: 10.0, closes: vec![(10, 5.0), (12, 5.0)], fx: Some(vec![(8, 2.0), (12, 2.2)]) };
        let p = path(&[a, b], 10, 13);
        assert_eq!(p.iter().map(|x| x.0).collect::<Vec<_>>(), [10, 11, 12, 13]);
        near(p[0].1, 0.0);
        near(p[1].1, 0.05);
        near(p[2].1, 0.15);
        near(p[3].1, 0.15);
        let late = Leg { units: 1.0, closes: vec![(11, 1.0)], fx: None };
        assert!(path(&[late], 10, 12).is_empty());
    }
}

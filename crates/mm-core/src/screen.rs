//! The idea finder's question language: "NZX 50, yield > 5, above 200d, buy" read into
//! conditions and tried on each company. Parts are separated by commas; markets and sectors
//! named more than once mean any of them, everything else must hold together.

use crate::market::{period_index, PERIODS};
use serde::{Deserialize, Serialize};

/// What the finder knows about a company. Fractions, not percentages.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Facts {
    pub symbol: String,
    pub name: String,
    pub sector: String,
    pub industry: Option<String>,
    /// Labels of the markets it is a member of.
    pub markets: Vec<String>,
    pub currency: Option<String>,
    pub price: Option<f64>,
    /// Change over each of [`PERIODS`].
    pub changes: [Option<f64>; 9],
    pub value_usd: Option<f64>,
    pub pe: Option<f64>,
    pub forward_pe: Option<f64>,
    /// Earnings growth analysts expect: the P/E on past earnings against that on expected ones.
    pub growth: Option<f64>,
    pub price_to_book: Option<f64>,
    pub dividend_yield: Option<f64>,
    /// 0 at the year's low, 1 at its high.
    pub place52: Option<f64>,
    pub vs50: Option<f64>,
    pub vs200: Option<f64>,
    /// Analysts' average, 1 (strong buy) to 5 (sell).
    pub rating: Option<f64>,
    pub rating_text: Option<String>,
    /// Today's volume against the usual.
    pub volume_x: Option<f64>,
    /// Days until the next results.
    pub results_days: Option<f64>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Field {
    Change(usize),
    Value,
    Price,
    Pe,
    ForwardPe,
    Growth,
    Book,
    Yield,
    Place52,
    Vs50,
    Vs200,
    Rating,
    Volume,
    Results,
}

impl Field {
    pub fn of(self, f: &Facts) -> Option<f64> {
        match self {
            Field::Change(p) => f.changes[p],
            Field::Value => f.value_usd,
            Field::Price => f.price,
            Field::Pe => f.pe,
            Field::ForwardPe => f.forward_pe,
            Field::Growth => f.growth,
            Field::Book => f.price_to_book,
            Field::Yield => f.dividend_yield,
            Field::Place52 => f.place52,
            Field::Vs50 => f.vs50,
            Field::Vs200 => f.vs200,
            Field::Rating => f.rating,
            Field::Volume => f.volume_x,
            Field::Results => f.results_days,
        }
    }

    /// Typed as a percentage, held as a fraction.
    fn percent(self) -> bool {
        matches!(self, Field::Change(_) | Field::Growth | Field::Yield | Field::Place52 | Field::Vs50 | Field::Vs200)
    }

    fn words(self) -> String {
        match self {
            Field::Change(p) => format!("{} change", PERIODS[p]),
            Field::Value => "value (US$)".into(),
            Field::Price => "price".into(),
            Field::Pe => "P/E".into(),
            Field::ForwardPe => "forward P/E".into(),
            Field::Growth => "expected earnings growth".into(),
            Field::Book => "price to book".into(),
            Field::Yield => "yield".into(),
            Field::Place52 => "place in the 52-week range".into(),
            Field::Vs50 => "against its 50-day average".into(),
            Field::Vs200 => "against its 200-day average".into(),
            Field::Rating => "analysts' rating (1 strong buy, 5 sell)".into(),
            Field::Volume => "volume against usual".into(),
            Field::Results => "days to results".into(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Cond {
    pub field: Field,
    /// At least (true) or at most.
    pub over: bool,
    pub value: f64,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Query {
    pub markets: Vec<String>,
    pub sectors: Vec<String>,
    pub conds: Vec<Cond>,
    /// Words looked for in the name, symbol or industry.
    pub text: Vec<String>,
    /// Sort column and whether the largest come first.
    pub sort: Option<(Field, bool)>,
    /// The question in plain words, and the parts that made no sense.
    pub read: Vec<String>,
    pub problems: Vec<String>,
}

fn field(word: &str) -> Option<Field> {
    let w: String = word.to_lowercase().chars().filter(|c| c.is_ascii_alphanumeric()).collect();
    if let Some(p) = PERIODS.iter().position(|p| p.eq_ignore_ascii_case(&w)) {
        return Some(Field::Change(p));
    }
    Some(match w.as_str() {
        "day" | "today" | "change" => Field::Change(0),
        "week" => Field::Change(1),
        "month" => Field::Change(2),
        "year" => Field::Change(period_index("1Y")),
        "value" | "cap" | "size" | "marketcap" | "worth" => Field::Value,
        "price" => Field::Price,
        "pe" => Field::Pe,
        "fpe" | "forwardpe" | "fwdpe" => Field::ForwardPe,
        "growth" | "epsgrowth" => Field::Growth,
        "pb" | "book" | "pricetobook" => Field::Book,
        "yield" | "dividend" | "div" => Field::Yield,
        "52w" | "place" | "range" => Field::Place52,
        "50d" | "vs50" | "vs50d" | "ma50" => Field::Vs50,
        "200d" | "vs200" | "vs200d" | "ma200" => Field::Vs200,
        "rating" | "analysts" => Field::Rating,
        "volume" | "vol" => Field::Volume,
        "results" | "earnings" => Field::Results,
        _ => return None,
    })
}

fn number(t: &str) -> Option<f64> {
    let t = t.trim().trim_start_matches('$').replace(['%', '_'], "").to_lowercase();
    let (n, k) = match t.chars().last()? {
        'k' => (&t[..t.len() - 1], 1e3),
        'm' => (&t[..t.len() - 1], 1e6),
        'b' => (&t[..t.len() - 1], 1e9),
        't' => (&t[..t.len() - 1], 1e12),
        'x' => (&t[..t.len() - 1], 1.0),
        _ => (t.as_str(), 1.0),
    };
    n.trim().parse::<f64>().ok().filter(|x| x.is_finite()).map(|x| x * k)
}

fn key(s: &str) -> String {
    s.to_lowercase().chars().filter(|c| c.is_ascii_alphanumeric()).collect()
}

/// Markets people name by country or exchange.
fn market_alias(k: &str) -> Option<&'static str> {
    Some(match k {
        "nz" | "nzx" | "newzealand" => "^NZ50",
        "us" | "usa" | "america" | "sp" | "sandp" => "^GSPC",
        "au" | "asx" | "australia" => "^AXJO",
        "uk" | "ftse" | "london" => "^FTSE",
        "germany" => "^GDAXI",
        "europe" => "^STOXX50E",
        "japan" | "nikkei" => "^N225",
        "hk" | "hongkong" => "^HSI",
        "korea" | "kospi" => "^KS11",
        "china" | "csi" => "000300.SS",
        "india" | "nifty" => "^NSEI",
        "chips" | "sox" => "^SOX",
        "dow" => "^DJI",
        _ => return None,
    })
}

const SECTORS: [&str; 11] = ["Technology", "Financial Services", "Healthcare", "Industrials", "Consumer Cyclical", "Consumer Defensive", "Communication Services", "Energy", "Utilities", "Real Estate", "Basic Materials"];

fn sector(k: &str) -> Option<&'static str> {
    if let Some(s) = SECTORS.iter().find(|s| key(s) == k) {
        return Some(s);
    }
    Some(match k {
        "tech" => "Technology",
        "financials" | "finance" | "financial" => "Financial Services",
        "health" => "Healthcare",
        "industrial" => "Industrials",
        "staples" | "defensive" => "Consumer Defensive",
        "cyclical" | "discretionary" => "Consumer Cyclical",
        "communication" | "communications" | "telecoms" | "telecom" => "Communication Services",
        "utility" => "Utilities",
        "property" => "Real Estate",
        "materials" | "mining" => "Basic Materials",
        _ => return None,
    })
}

/// Reads a question. `markets` holds each market's (symbol, label).
pub fn parse(text: &str, markets: &[(&str, &str)]) -> Query {
    let mut q = Query::default();
    let cond = |q: &mut Query, field: Field, over: bool, typed: f64| {
        let value = if field.percent() { typed / 100.0 } else { typed };
        q.conds.push(Cond { field, over, value });
        if let (Field::Vs50 | Field::Vs200, true) = (field, value == 0.0) {
            let days = if field == Field::Vs50 { 50 } else { 200 };
            q.read.push(format!("{} its {days}-day average", if over { "above" } else { "below" }));
            return;
        }
        let shown = if field == Field::Value && typed >= 1e6 { format!("{}B", typed / 1e9) } else { format!("{typed}{}", if field.percent() { "%" } else { "" }) };
        q.read.push(format!("{} {} {shown}", field.words(), if over { "at least" } else { "at most" }));
    };
    for part in text.split([',', ';', '\n']).map(str::trim).filter(|p| !p.is_empty()) {
        let low = part.to_lowercase();
        // "above 200d", "below 50d"
        if let Some((side, rest)) = low.split_once(' ').filter(|(s, _)| ["above", "below"].contains(s)) {
            if let Some(f @ (Field::Vs50 | Field::Vs200)) = field(rest.trim_end_matches(" average").trim_end_matches("ay")) {
                cond(&mut q, f, side == "above", 0.0);
                continue;
            }
        }
        if let Some(rest) = low.strip_prefix("sort ") {
            match field(rest.trim_start_matches('-')) {
                Some(f) => {
                    let largest = !rest.starts_with('-');
                    q.sort = Some((f, largest));
                    q.read.push(format!("{} first by {}", if largest { "largest" } else { "smallest" }, f.words()));
                }
                None => q.problems.push(part.into()),
            }
            continue;
        }
        let spaced = format!(" {low} ").replace(" over ", " > ").replace(" above ", " > ").replace(" under ", " < ").replace(" below ", " < ").replace(" at least ", " > ").replace(" at most ", " < ");
        if let Some(i) = spaced.find(['<', '>']) {
            let over = spaced.as_bytes()[i] == b'>';
            let (l, r) = (&spaced[..i], spaced[i + 1..].trim_start_matches('='));
            match (field(l), number(r)) {
                (Some(f), Some(n)) => cond(&mut q, f, over, n),
                _ => q.problems.push(part.into()),
            }
            continue;
        }
        let k = key(part);
        match k.as_str() {
            "strongbuy" => {
                cond(&mut q, Field::Rating, false, 1.5);
                continue;
            }
            "buy" => {
                cond(&mut q, Field::Rating, false, 2.5);
                continue;
            }
            "nearhigh" | "newhigh" | "high" => {
                cond(&mut q, Field::Place52, true, 95.0);
                continue;
            }
            "nearlow" | "newlow" | "low" => {
                cond(&mut q, Field::Place52, false, 10.0);
                continue;
            }
            "" => continue,
            _ => {}
        }
        let alias = market_alias(&k);
        if let Some((_, label)) = markets.iter().find(|(s, l)| key(l) == k || key(s) == k || alias == Some(s)) {
            q.markets.push(label.to_string());
        } else if let Some(s) = sector(&k) {
            q.sectors.push(s.into());
        } else {
            q.text.push(low.clone());
            q.read.push(format!("\u{201c}{part}\u{201d} in the name, ticker or industry"));
        }
    }
    let either = |v: &[String]| v.join(" or ");
    if !q.sectors.is_empty() {
        q.read.insert(0, either(&q.sectors));
    }
    q.read.insert(0, if q.markets.is_empty() { "every market".into() } else { either(&q.markets) });
    q
}

impl Query {
    pub fn fits(&self, f: &Facts) -> bool {
        (self.markets.is_empty() || self.markets.iter().any(|m| f.markets.contains(m)))
            && (self.sectors.is_empty() || self.sectors.contains(&f.sector))
            && self.conds.iter().all(|c| c.field.of(f).is_some_and(|x| if c.over { x >= c.value } else { x <= c.value }))
            && self.text.iter().all(|t| {
                let has = |s: &str| s.to_lowercase().contains(t.as_str());
                has(&f.name) || has(&f.symbol) || f.industry.as_deref().is_some_and(has)
            })
    }

    /// The companies that fit, in the order asked for (largest first by default).
    pub fn run<'a>(&self, all: &'a [Facts]) -> Vec<&'a Facts> {
        let mut out: Vec<&Facts> = all.iter().filter(|f| self.fits(f)).collect();
        let (by, largest) = self.sort.unwrap_or((Field::Value, true));
        out.sort_by(|a, b| match (by.of(a), by.of(b)) {
            (Some(x), Some(y)) if largest => y.total_cmp(&x),
            (Some(x), Some(y)) => x.total_cmp(&y),
            // Blanks go last either way.
            (x, y) => y.is_some().cmp(&x.is_some()),
        });
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MARKETS: [(&str, &str); 3] = [("^NZ50", "NZX 50"), ("^GSPC", "S&P 500"), ("^KS11", "KOSPI (Korea)")];

    #[test]
    fn reads_a_question() {
        let q = parse("NZX 50, yield > 5, above 200d, buy, pe under 20, value>10b, sort yield", &MARKETS);
        assert_eq!(q.markets, ["NZX 50"]);
        assert!(q.problems.is_empty(), "{:?}", q.problems);
        let has = |field, over, value: f64| q.conds.iter().any(|c| c.field == field && c.over == over && (c.value - value).abs() < 1e-9);
        assert!(has(Field::Yield, true, 0.05));
        assert!(has(Field::Vs200, true, 0.0));
        assert!(has(Field::Rating, false, 2.5));
        assert!(has(Field::Pe, false, 20.0));
        assert!(has(Field::Value, true, 1e10));
        assert_eq!(q.sort, Some((Field::Yield, true)));
        assert_eq!(q.read[0], "NZX 50");
    }

    #[test]
    fn reads_names_people_use() {
        let q = parse("us, korea, tech, health, 1Y > -20%, banks, below 50-day average", &MARKETS);
        assert_eq!(q.markets, ["S&P 500", "KOSPI (Korea)"]);
        assert_eq!(q.sectors, ["Technology", "Healthcare"]);
        assert_eq!(q.text, ["banks"]);
        assert_eq!(q.conds[0], Cond { field: Field::Change(6), over: true, value: -0.2 });
        assert_eq!(q.conds[1], Cond { field: Field::Vs50, over: false, value: 0.0 });
        assert_eq!(parse("colour > 5, yield > lots, sort nothing", &MARKETS).problems.len(), 3);
        assert_eq!(parse("", &MARKETS).read, ["every market"]);
    }

    #[test]
    fn finds_and_sorts() {
        // Made-up companies.
        let f = |s: &str, m: &str, y: Option<f64>, v: f64| Facts { symbol: s.into(), name: format!("Example {s}"), markets: vec![m.into()], dividend_yield: y, value_usd: Some(v), ..Default::default() };
        let all = [f("ZZA", "NZX 50", Some(0.06), 1.0), f("ZZB", "NZX 50", None, 9.0), f("ZZC", "S&P 500", Some(0.07), 5.0)];
        let run = |t: &str| parse(t, &MARKETS).run(&all).iter().map(|f| f.symbol.clone()).collect::<Vec<_>>();
        assert_eq!(run(""), ["ZZB", "ZZC", "ZZA"]);
        // An unknown yield never passes.
        assert_eq!(run("nzx, yield > 1"), ["ZZA"]);
        assert_eq!(run("sort yield"), ["ZZC", "ZZA", "ZZB"]);
        assert_eq!(run("sort -yield"), ["ZZA", "ZZC", "ZZB"]);
        assert_eq!(run("zzc"), ["ZZC"]);
    }
}

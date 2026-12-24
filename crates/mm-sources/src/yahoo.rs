//! Yahoo Finance's public chart API (`/v8/finance/chart`): quotes and price history for shares,
//! indices (^NZ50), currencies (NZDUSD=X), futures (GC=F) and crypto (BTC-USD). Unofficial: it
//! can change or refuse without notice, so callers keep what they have and try again later.

use crate::seen::{self, noted};
use crate::{Result, SourceError};
use mm_core::symbols::is_valid_symbol;
use mm_core::Bar;
use serde::{Deserialize, Serialize};

pub(crate) const HOSTS: [&str; 2] = ["https://query1.finance.yahoo.com", "https://query2.finance.yahoo.com"];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Interval {
    M5,
    H1,
    D1,
    W1,
    Mo1,
}

impl Interval {
    pub fn code(self) -> &'static str {
        match self {
            Interval::M5 => "5m",
            Interval::H1 => "60m",
            Interval::D1 => "1d",
            Interval::W1 => "1wk",
            Interval::Mo1 => "1mo",
        }
    }
    pub fn parse(s: &str) -> Option<Self> {
        Some(match s {
            "5m" => Interval::M5,
            "60m" | "1h" => Interval::H1,
            "1d" => Interval::D1,
            "1wk" => Interval::W1,
            "1mo" => Interval::Mo1,
            _ => return None,
        })
    }
    /// The longest history Yahoo serves at this interval.
    pub fn max_range(self) -> &'static str {
        match self {
            Interval::M5 => "60d",
            Interval::H1 => "730d",
            _ => "max",
        }
    }
}

/// Which part of history to ask for.
#[derive(Debug, Clone, Copy)]
pub enum Span<'a> {
    /// A Yahoo range word: 1d, 5d, 60d, 1y, max...
    Range(&'a str),
    /// From this Unix time to now.
    Since(i64),
}

pub fn chart_url(host: &str, symbol: &str, interval: Interval, span: Span) -> Result<String> {
    if !is_valid_symbol(symbol) {
        return Err(SourceError::BadSymbol(symbol.into()));
    }
    let sym: String = symbol.chars().map(|c| if c == '^' { "%5E".to_string() } else if c == '=' { "%3D".to_string() } else { c.to_string() }).collect();
    let when = match span {
        // range=max can come back shorter than the full history; asking from 1900 is reliable.
        Span::Range("max") => "period1=-2208988800&period2=9999999999".to_string(),
        Span::Range(r) => format!("range={r}"),
        Span::Since(t) => format!("period1={t}&period2=9999999999"),
    };
    Ok(format!("{host}/v8/finance/chart/{sym}?{when}&interval={}&includePrePost=false&events=div%2Csplits", interval.code()))
}

/// What the chart answer says about the instrument and today's trading.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Meta {
    pub symbol: String,
    pub name: Option<String>,
    pub currency: Option<String>,
    pub exchange: Option<String>,
    pub kind: Option<String>,
    pub price: Option<f64>,
    pub previous_close: Option<f64>,
    pub day_high: Option<f64>,
    pub day_low: Option<f64>,
    pub volume: Option<f64>,
    pub market_time: Option<i64>,
    pub high_52w: Option<f64>,
    pub low_52w: Option<f64>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Chart {
    pub meta: Meta,
    pub bars: Vec<Bar>,
    /// Daily history only: the close of a day (by its bar's time) that Yahoo left out of the bars.
    /// It often has no figures at all yet for the day before.
    pub late_closes: Vec<(i64, f64)>,
    /// When the share was split. Every price from before a split has been restated.
    pub splits: Vec<i64>,
}

#[derive(Deserialize)]
struct Root {
    chart: ChartBody,
}
#[derive(Deserialize)]
struct ChartBody {
    result: Option<Vec<RawResult>>,
    error: Option<serde_json::Value>,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawMeta {
    symbol: Option<String>,
    long_name: Option<String>,
    short_name: Option<String>,
    currency: Option<String>,
    full_exchange_name: Option<String>,
    exchange_name: Option<String>,
    instrument_type: Option<String>,
    regular_market_price: Option<f64>,
    regular_market_change_percent: Option<f64>,
    data_granularity: Option<String>,
    previous_close: Option<f64>,
    chart_previous_close: Option<f64>,
    regular_market_day_high: Option<f64>,
    regular_market_day_low: Option<f64>,
    regular_market_volume: Option<f64>,
    regular_market_time: Option<i64>,
    fifty_two_week_high: Option<f64>,
    fifty_two_week_low: Option<f64>,
}
#[derive(Deserialize)]
struct RawResult {
    meta: RawMeta,
    timestamp: Option<Vec<i64>>,
    indicators: Option<RawIndicators>,
    events: Option<RawEvents>,
}
#[derive(Deserialize)]
struct RawEvents {
    splits: Option<std::collections::HashMap<String, RawSplit>>,
}
#[derive(Deserialize)]
struct RawSplit {
    date: Option<i64>,
}
#[derive(Deserialize)]
struct RawIndicators {
    quote: Option<Vec<RawQuote>>,
}
#[derive(Deserialize)]
struct RawQuote {
    open: Option<Vec<Option<f64>>>,
    high: Option<Vec<Option<f64>>>,
    low: Option<Vec<Option<f64>>>,
    close: Option<Vec<Option<f64>>>,
    volume: Option<Vec<Option<f64>>>,
}

/// One row of the answer: a bar whose figures may be missing.
struct Row {
    t: i64,
    o: Option<f64>,
    h: Option<f64>,
    l: Option<f64>,
    c: Option<f64>,
    v: Option<f64>,
}

impl Row {
    /// The bar with this close; a missing open, high or low falls back to the close.
    fn bar(&self, c: f64) -> Bar {
        Bar { t: self.t, o: self.o.unwrap_or(c), h: self.h.map_or(c, |h| h.max(c)), l: self.l.map_or(c, |l| l.min(c)), c, v: self.v.unwrap_or(0.0) }
    }
}

/// Yahoo leaves the close out of the last finished day's bar for hours, and often everything out of
/// the day before's. The price and the previous close say what they were. Fills in the closes it
/// can, and returns those of days with nothing else to show.
fn fill_closes(rows: &mut [Row], meta: &Meta) -> Vec<(i64, f64)> {
    let Some(at) = meta.market_time else { return vec![] };
    // Each day's own row: the live one Yahoo adds at the end starts too soon after it.
    let mut days: Vec<usize> = Vec::new();
    for (i, r) in rows.iter().enumerate() {
        if r.t <= at && r.t.rem_euclid(300) == 0 && days.last().is_none_or(|d| r.t - rows[*d].t >= mm_core::bars::SAME_DAY) {
            days.push(i);
        }
    }
    let Some(&today) = days.last().filter(|d| at - rows[**d].t < 86_400) else { return vec![] };
    // Crypto never closes: a day ends where the next one starts.
    let before = if meta.kind.as_deref() == Some("CRYPTOCURRENCY") { rows[today].o } else { meta.previous_close };
    let yesterday = days.len().checked_sub(2).map(|i| (days[i], before));
    let mut late = Vec::new();
    for (i, close) in yesterday.into_iter().chain([(today, meta.price)]) {
        let (r, Some(c)) = (&mut rows[i], close.filter(|c| *c > 0.0)) else { continue };
        if r.c.is_some() {
            continue;
        }
        if r.o.is_some() && r.h.is_some() && r.l.is_some() {
            r.c = Some(c);
        } else {
            late.push((r.t, c));
        }
    }
    late
}

/// Reads a chart answer. Bars with no close (Yahoo leaves gaps) are skipped, except where the rest
/// of the answer gives it (see [`fill_closes`]).
pub fn parse_chart(text: &str, range_is_one_day: bool) -> Result<Chart> {
    let root: Root = serde_json::from_str(text).map_err(|e| SourceError::Parse(e.to_string()))?;
    if let Some(err) = root.chart.error.filter(|e| !e.is_null()) {
        return Err(SourceError::Parse(err.to_string()));
    }
    let r = root.chart.result.and_then(|mut v| if v.is_empty() { None } else { Some(v.remove(0)) }).ok_or_else(|| SourceError::NoData("empty result".into()))?;
    let m = r.meta;
    let symbol = m.symbol.clone().unwrap_or_default();
    // previousClose is yesterday's close; chartPreviousClose is the close before the range starts,
    // which is the same thing only for a one-day range.
    let given = m.previous_close.or(if range_is_one_day { m.chart_previous_close } else { None });
    // Yahoo's change for crypto is over 24 hours, not since the day began.
    let change = m.regular_market_change_percent.filter(|_| m.instrument_type.as_deref() != Some("CRYPTOCURRENCY"));
    let meta = Meta {
        symbol: symbol.clone(),
        name: m.long_name.or(m.short_name),
        currency: m.currency,
        exchange: m.full_exchange_name.or(m.exchange_name),
        kind: m.instrument_type,
        price: m.regular_market_price,
        previous_close: mm_core::bars::previous_close(m.regular_market_price, given, change),
        day_high: m.regular_market_day_high,
        day_low: m.regular_market_day_low,
        volume: m.regular_market_volume,
        market_time: m.regular_market_time,
        high_52w: m.fifty_two_week_high,
        low_52w: m.fifty_two_week_low,
    };
    let mut rows = Vec::new();
    if let (Some(ts), Some(q)) = (r.timestamp, r.indicators.and_then(|i| i.quote).and_then(|mut q| if q.is_empty() { None } else { Some(q.remove(0)) })) {
        let get = |v: &Option<Vec<Option<f64>>>, i: usize| v.as_ref().and_then(|v| v.get(i).copied().flatten()).filter(|x| x.is_finite());
        // A price of exactly nothing is one that isn't known yet (the VIX's open and low, early on).
        let price = |v: &Option<Vec<Option<f64>>>, i: usize| get(v, i).filter(|x| *x != 0.0);
        rows = ts.iter().enumerate().map(|(i, t)| Row { t: *t, o: price(&q.open, i), h: price(&q.high, i), l: price(&q.low, i), c: price(&q.close, i), v: get(&q.volume, i) }).collect();
    }
    let step = m.data_granularity.unwrap_or_default();
    let late_closes = if step == "1d" { fill_closes(&mut rows, &meta) } else { vec![] };
    let bars: Vec<Bar> = rows.iter().filter_map(|r| r.c.map(|c| r.bar(c))).collect();
    let bars = match step.as_str() {
        "5m" => mm_core::bars::settle(&bars, 300),
        "60m" | "1h" => mm_core::bars::settle(&bars, 3600),
        _ => bars,
    };
    let splits = r.events.and_then(|e| e.splits).map(|s| s.values().filter_map(|x| x.date).collect()).unwrap_or_default();
    Ok(Chart { meta, bars, late_closes, splits })
}

/// Fetches a chart, trying Yahoo's second host if the first refuses.
pub async fn fetch_chart(client: &reqwest::Client, symbol: &str, interval: Interval, span: Span<'_>) -> Result<Chart> {
    noted(&seen::YAHOO_PRICES, async {
        let one_day = matches!(span, Span::Range("1d"));
        let mut last = SourceError::NoData(symbol.into());
        for host in HOSTS {
            let url = chart_url(host, symbol, interval, span)?;
            match client.get(&url).send().await {
                Ok(r) if r.status().is_success() => return parse_chart(&r.text().await?, one_day),
                Ok(r) if r.status().as_u16() == 404 => return Err(SourceError::NoData(symbol.into())),
                Ok(r) => last = SourceError::Status { source_name: "Yahoo", status: r.status().as_u16() },
                Err(e) => last = e.into(),
            }
        }
        Err(last)
    })
    .await
}

/// One match from Yahoo's symbol search.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Found {
    pub symbol: String,
    pub name: String,
    pub exchange: String,
    pub kind: String,
}

pub fn search_url(query: &str) -> Option<String> {
    let q = query.trim();
    if q.is_empty() || q.len() > 60 || q.contains(['\r', '\n', '<', '>']) {
        return None;
    }
    let enc: String = q.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-_.".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect();
    Some(format!("{}/v1/finance/search?q={enc}&quotesCount=8&newsCount=0", HOSTS[1]))
}

pub fn parse_search(text: &str) -> Result<Vec<Found>> {
    let v: serde_json::Value = serde_json::from_str(text).map_err(|e| SourceError::Parse(e.to_string()))?;
    let quotes = v.get("quotes").and_then(|q| q.as_array()).cloned().unwrap_or_default();
    Ok(quotes
        .iter()
        .filter_map(|q| {
            let s = |k: &str| q.get(k).and_then(|x| x.as_str()).map(str::to_string);
            Some(Found {
                symbol: s("symbol")?,
                name: s("longname").or_else(|| s("shortname")).unwrap_or_default(),
                exchange: s("exchDisp").or_else(|| s("exchange")).unwrap_or_default(),
                kind: s("quoteType").unwrap_or_default(),
            })
        })
        .filter(|f| matches!(f.kind.as_str(), "EQUITY" | "ETF" | "INDEX" | "CURRENCY" | "FUTURE" | "CRYPTOCURRENCY" | "MUTUALFUND"))
        .collect())
}

pub async fn search(client: &reqwest::Client, query: &str) -> Result<Vec<Found>> {
    noted(&seen::YAHOO_PRICES, async {
        let url = search_url(query).ok_or_else(|| SourceError::BadSymbol(query.into()))?;
        let r = client.get(url).send().await?;
        if !r.status().is_success() {
            return Err(SourceError::Status { source_name: "Yahoo search", status: r.status().as_u16() });
        }
        parse_search(&r.text().await?)
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn urls() {
        let u = chart_url(HOSTS[0], "^NZ50", Interval::D1, Span::Range("1y")).unwrap();
        assert_eq!(u, "https://query1.finance.yahoo.com/v8/finance/chart/%5ENZ50?range=1y&interval=1d&includePrePost=false&events=div%2Csplits");
        let u = chart_url(HOSTS[0], "NZDUSD=X", Interval::M5, Span::Since(1700000000)).unwrap();
        assert!(u.contains("/NZDUSD%3DX?period1=1700000000&period2=9999999999&interval=5m"));
        let u = chart_url(HOSTS[0], "NVDA", Interval::Mo1, Span::Range("max")).unwrap();
        assert!(u.contains("period1=-2208988800"));
        assert!(chart_url(HOSTS[0], "../etc", Interval::D1, Span::Range("1y")).is_err());
    }

    #[test]
    fn search_url_encodes() {
        assert_eq!(search_url("fisher paykel").unwrap(), "https://query2.finance.yahoo.com/v1/finance/search?q=fisher%20paykel&quotesCount=8&newsCount=0");
        assert!(search_url("").is_none());
    }
}

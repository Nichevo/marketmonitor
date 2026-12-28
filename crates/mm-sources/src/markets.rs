//! What makes up a market: an index's members, the weights of a fund that tracks it, prices for
//! hundreds of shares at once, and private companies' estimated prices and funding. All from
//! Yahoo Finance, except the S&P 500's member list (a public list on GitHub).

use crate::seen::{self, noted};
use crate::company::Session;
use crate::yahoo::HOSTS;
use crate::{Result, SourceError};
use mm_core::shorts::UsShort;
use mm_core::symbols::is_valid_symbol;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::HashMap;

/// The S&P 500's members, kept up to date by volunteers (public domain).
pub const SP500_LIST: &str = "https://raw.githubusercontent.com/datasets/s-and-p-500-companies/main/data/constituents.csv";

/// The most symbols Yahoo's closes call takes at once.
pub const SPARK_MAX: usize = 20;
/// Symbols per quotes call (Yahoo takes at least 500; this keeps the address short).
pub const QUOTE_MAX: usize = 200;

const QUOTE_FIELDS: &str = "longName,shortName,sector,industry,marketCap,regularMarketPrice,regularMarketPreviousClose,regularMarketChangePercent,regularMarketTime,trailingPE,forwardPE,dividendYield,fiftyTwoWeekHigh,fiftyTwoWeekLow,twoHundredDayAverage,averageAnalystRating,regularMarketVolume,averageDailyVolume3Month,fiftyDayAverage,priceToBook,earningsTimestampStart,epsCurrentYear,financialCurrency";

/// A share's price and size, from the many-at-once quotes call.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ShareQuote {
    pub symbol: String,
    pub name: String,
    pub sector: Option<String>,
    pub industry: Option<String>,
    pub currency: Option<String>,
    pub price: Option<f64>,
    pub prev_close: Option<f64>,
    pub time: Option<i64>,
    pub market_cap: Option<f64>,
    pub pe: Option<f64>,
    pub forward_pe: Option<f64>,
    /// As a fraction.
    pub dividend_yield: Option<f64>,
    pub high52: Option<f64>,
    pub low52: Option<f64>,
    pub avg200: Option<f64>,
    /// "1.5 - Buy" style analysts' average.
    pub rating: Option<String>,
    pub volume: Option<f64>,
    pub avg_volume: Option<f64>,
    #[serde(default)]
    pub avg50: Option<f64>,
    #[serde(default)]
    pub price_to_book: Option<f64>,
    /// When the next results are due (or the last ones came out, once they have).
    #[serde(default)]
    pub results_at: Option<i64>,
    /// Profit a share analysts expect this financial year, usually in `reports_in`.
    #[serde(default)]
    pub eps_this_year: Option<f64>,
    /// The currency of the company's accounts.
    #[serde(default)]
    pub reports_in: Option<String>,
}

/// A private company: Yahoo's estimated share price (from private share sales and funding
/// rounds) and its last round.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct PrivateCompany {
    pub symbol: String,
    pub name: String,
    /// Line of business, in the funding databases' own words ("Data and Analytics").
    pub business: String,
    pub price: Option<f64>,
    pub valuation: Option<f64>,
    pub raised_total: Option<f64>,
    pub round_date: Option<i64>,
    pub round_amount: Option<f64>,
    pub round_class: Option<String>,
}

/// Closing prices (time, close), oldest first, by symbol.
pub type Closes = HashMap<String, Vec<(i64, f64)>>;

fn json_of(text: &str) -> Result<Value> {
    serde_json::from_str(text).map_err(|e| SourceError::Parse(e.to_string()))
}

fn text_of(v: &Value) -> Option<String> {
    v.as_str().map(str::trim).filter(|s| !s.is_empty()).map(str::to_string)
}

fn joined(symbols: &[String]) -> String {
    symbols.iter().filter(|s| is_valid_symbol(s)).map(|s| s.replace('^', "%5E").replace('=', "%3D")).collect::<Vec<_>>().join(",")
}

/// Index members from `quoteSummary` (module `components`), in Yahoo's order, largest first.
pub fn parse_components(text: &str) -> Result<Vec<String>> {
    let v = json_of(text)?;
    let list = v["quoteSummary"]["result"][0]["components"]["components"].as_array().cloned().unwrap_or_default();
    Ok(list.iter().filter_map(|x| x.as_str()).filter(|s| is_valid_symbol(s)).map(str::to_string).collect())
}

/// A fund's ten biggest holdings and their weights, from `quoteSummary` (module `topHoldings`).
pub fn parse_holdings(text: &str) -> Result<Vec<(String, f64)>> {
    let v = json_of(text)?;
    let list = v["quoteSummary"]["result"][0]["topHoldings"]["holdings"].as_array().cloned().unwrap_or_default();
    Ok(list.iter().filter_map(|h| Some((h["symbol"].as_str()?.to_string(), h["holdingPercent"]["raw"].as_f64().filter(|x| *x > 0.0 && *x < 1.0)?))).collect())
}

pub fn parse_quotes(text: &str) -> Result<Vec<ShareQuote>> {
    let v = json_of(text)?;
    let list = v["quoteResponse"]["result"].as_array().ok_or_else(|| SourceError::Parse("no quotes".into()))?;
    Ok(list
        .iter()
        .filter_map(|q| {
            let n = |k: &str| q[k].as_f64().filter(|x| x.is_finite());
            let positive = |k: &str| n(k).filter(|x| *x > 0.0);
            let symbol = text_of(&q["symbol"])?;
            Some(ShareQuote {
                name: text_of(&q["longName"]).or_else(|| text_of(&q["shortName"])).unwrap_or_else(|| symbol.clone()),
                symbol,
                sector: text_of(&q["sector"]),
                industry: text_of(&q["industry"]),
                currency: text_of(&q["currency"]),
                price: positive("regularMarketPrice"),
                prev_close: mm_core::bars::previous_close(positive("regularMarketPrice"), positive("regularMarketPreviousClose"), n("regularMarketChangePercent")),
                time: q["regularMarketTime"].as_i64(),
                market_cap: positive("marketCap"),
                pe: positive("trailingPE"),
                forward_pe: positive("forwardPE"),
                dividend_yield: n("dividendYield").map(|x| x / 100.0),
                high52: positive("fiftyTwoWeekHigh"),
                low52: positive("fiftyTwoWeekLow"),
                avg200: positive("twoHundredDayAverage"),
                rating: text_of(&q["averageAnalystRating"]),
                volume: n("regularMarketVolume"),
                avg_volume: positive("averageDailyVolume3Month"),
                avg50: positive("fiftyDayAverage"),
                price_to_book: positive("priceToBook"),
                results_at: q["earningsTimestampStart"].as_i64(),
                eps_this_year: n("epsCurrentYear"),
                reports_in: text_of(&q["financialCurrency"]),
            })
        })
        .collect())
}

pub fn parse_spark(text: &str) -> Result<Closes> {
    let v = json_of(text)?;
    let all = v.as_object().ok_or_else(|| SourceError::Parse("no closes".into()))?;
    if let Some(e) = v["spark"]["error"]["description"].as_str() {
        return Err(SourceError::Parse(e.to_string()));
    }
    Ok(all
        .iter()
        .filter_map(|(s, x)| {
            let (t, c) = (x["timestamp"].as_array()?, x["close"].as_array()?);
            Some((s.clone(), t.iter().zip(c).filter_map(|(t, c)| Some((t.as_i64()?, c.as_f64().filter(|x| *x > 0.0)?))).collect()))
        })
        .collect())
}

/// The largest listed companies of a country, from Yahoo's screener records.
pub fn parse_screen_symbols(text: &str) -> Result<Vec<String>> {
    let v = json_of(text)?;
    let r = v["finance"]["result"][0]["records"].as_array().ok_or_else(|| SourceError::Parse("no records".into()))?;
    Ok(r.iter().filter_map(|x| x["ticker"].as_str()).filter(|s| is_valid_symbol(s)).map(str::to_string).collect())
}

pub fn parse_private(text: &str) -> Result<Vec<PrivateCompany>> {
    let v = json_of(text)?;
    let r = v["finance"]["result"][0]["records"].as_array().ok_or_else(|| SourceError::Parse("no records".into()))?;
    Ok(r.iter()
        .filter_map(|x| {
            let n = |k: &str| x[k].as_f64().filter(|v| *v > 0.0);
            let symbol = text_of(&x["ticker"]).filter(|s| is_valid_symbol(s))?;
            Some(PrivateCompany {
                name: text_of(&x["companyName"]).unwrap_or_else(|| symbol.clone()),
                symbol,
                business: text_of(&x["sector"]).unwrap_or_default(),
                price: n("regularMarketPrice"),
                valuation: n("latestImpliedValuation"),
                raised_total: n("fundingToDate"),
                round_date: x["latestFundingDate"].as_i64(),
                round_amount: n("latestAmountRaised"),
                round_class: text_of(&x["latestShareClass"]),
            })
        })
        .collect())
}

/// Member symbols from the S&P 500 list's first column, in Yahoo's form (BRK.B -> BRK-B).
pub fn parse_sp500(csv: &str) -> Result<Vec<String>> {
    let mut lines = csv.lines();
    if !lines.next().is_some_and(|h| h.starts_with("Symbol,")) {
        return Err(SourceError::Parse("not the member list".into()));
    }
    let out: Vec<String> = lines.filter_map(|l| l.split(',').next()).map(|s| s.trim().replace('.', "-")).filter(|s| is_valid_symbol(s)).collect();
    if out.is_empty() {
        return Err(SourceError::NoData("S&P 500 members".into()));
    }
    Ok(out)
}

/// The screener question for a country's largest companies on one exchange.
pub fn largest_query(region: &str, exchange: &str, offset: usize, size: usize) -> String {
    json!({
        "size": size, "offset": offset, "sortField": "intradaymarketcap", "sortType": "DESC", "quoteType": "EQUITY",
        "includeFields": ["ticker"],
        "query": {"operator": "AND", "operands": [
            {"operator": "EQ", "operands": ["region", region]},
            {"operator": "EQ", "operands": ["exchange", exchange]}
        ]}
    })
    .to_string()
}

/// The screener question for every private company Yahoo prices.
pub fn private_query() -> String {
    json!({
        "size": 250, "offset": 0, "sortField": "latest_implied_valuation", "sortType": "DESC", "quoteType": "PRIVATE_COMPANY",
        "includeFields": ["ticker", "companyshortname", "sector", "intradayprice", "latest_implied_valuation", "funding_to_date", "latest_funding_date", "latest_amount_raised", "latest_share_class"],
        "query": {"operator": "EQ", "operands": ["region", "us"]}
    })
    .to_string()
}

/// Shares in one answer of the screener.
pub const SCREEN_MAX: usize = 250;

/// The screener question for how much of each US company worth 300 million dollars or more is
/// sold short, the biggest companies first.
pub fn short_query(offset: usize) -> String {
    let on = |e: &str| json!({"operator": "EQ", "operands": ["exchange", e]});
    json!({
        "size": SCREEN_MAX, "offset": offset, "sortField": "intradaymarketcap", "sortType": "DESC", "quoteType": "EQUITY",
        "includeFields": ["ticker", "companyshortname", "intradaymarketcap", "short_percentage_of_shares_outstanding.value", "short_interest_percentage_change.value", "days_to_cover_short.value"],
        "query": {"operator": "AND", "operands": [
            {"operator": "EQ", "operands": ["region", "us"]},
            {"operator": "GT", "operands": ["intradaymarketcap", 300_000_000]},
            {"operator": "OR", "operands": [on("NMS"), on("NYQ"), on("NGM"), on("NCM"), on("ASE")]}
        ]}
    })
    .to_string()
}

/// How many companies fit in all, and those in this answer that report anything sold short.
pub fn parse_us_shorts(text: &str) -> Result<(usize, Vec<UsShort>)> {
    let v = json_of(text)?;
    let r = &v["finance"]["result"][0];
    let rows = r["records"].as_array().ok_or_else(|| SourceError::Parse("no records".into()))?;
    let list = rows
        .iter()
        .filter_map(|x| {
            let symbol = text_of(&x["ticker"]).filter(|s| is_valid_symbol(s))?;
            Some(UsShort {
                name: text_of(&x["companyName"]).unwrap_or_else(|| symbol.clone()),
                symbol,
                // More than every share there is: the count of shares is of one class only.
                pct: x["shortPercentageOfSharesOutstanding"].as_f64().filter(|p| *p > 0.0 && *p < 100.0)?,
                change: x["shortInterestPercentageChange"].as_f64(),
                cover: x["daysToCoverShort"].as_f64().filter(|d| *d > 0.0),
                value: x["marketCap"].as_f64().unwrap_or(0.0),
            })
        })
        .collect();
    Ok((r["total"].as_u64().unwrap_or(0) as usize, list))
}

/// The day a share's figure for short selling was counted.
pub fn parse_short_day(text: &str) -> Result<i64> {
    let v = json_of(text)?;
    let at = v["quoteSummary"]["result"][0]["defaultKeyStatistics"]["dateShortInterest"]["raw"].as_i64();
    at.map(|t| t.div_euclid(86_400)).ok_or_else(|| SourceError::NoData("short selling".into()))
}

async fn body(r: reqwest::Response, source_name: &'static str) -> Result<String> {
    if !r.status().is_success() {
        return Err(SourceError::Status { source_name, status: r.status().as_u16() });
    }
    Ok(r.text().await?)
}

impl Session {
    async fn summary_module(&self, symbol: &str, module: &str) -> Result<String> {
        if !is_valid_symbol(symbol) {
            return Err(SourceError::BadSymbol(symbol.into()));
        }
        let sym = joined(&[symbol.to_string()]);
        let url = format!("{}/v10/finance/quoteSummary/{sym}?modules={module}&crumb={}", HOSTS[0], self.enc());
        body(self.client.get(url).send().await?, "Yahoo index members").await
    }

    /// An index's members (empty for the indices Yahoo has no list for).
    pub async fn components(&self, index: &str) -> Result<Vec<String>> {
        noted(&seen::YAHOO_MARKETS, async {
            parse_components(&self.summary_module(index, "components").await?)
        })
        .await
    }

    /// The ten biggest holdings of a fund, with weights.
    pub async fn holdings(&self, fund: &str) -> Result<Vec<(String, f64)>> {
        noted(&seen::YAHOO_MARKETS, async {
            parse_holdings(&self.summary_module(fund, "topHoldings").await?)
        })
        .await
    }

    /// Prices, sizes and valuations for any number of shares.
    pub async fn share_quotes(&self, symbols: &[String]) -> Result<Vec<ShareQuote>> {
        noted(&seen::YAHOO_PRICES, async {
            let mut out = Vec::with_capacity(symbols.len());
            for part in symbols.chunks(QUOTE_MAX) {
                let url = format!("{}/v7/finance/quote?symbols={}&fields={QUOTE_FIELDS}&crumb={}", HOSTS[0], joined(part), self.enc());
                out.extend(parse_quotes(&body(self.client.get(url).send().await?, "Yahoo quotes").await?)?);
            }
            Ok(out)
        })
        .await
    }

    async fn screen(&self, question: String) -> Result<String> {
        let url = format!("{}/v1/finance/screener?crumb={}&formatted=false&useRecordsResponse=true&lang=en-US&region=US", HOSTS[0], self.enc());
        body(self.client.post(url).header("content-type", "application/json").body(question).send().await?, "Yahoo screener").await
    }

    /// The `n` largest companies listed on an exchange (Yahoo codes: region "jp", exchange "JPX").
    pub async fn largest(&self, region: &str, exchange: &str, n: usize) -> Result<Vec<String>> {
        noted(&seen::YAHOO_MARKETS, async {
            parse_screen_symbols(&self.screen(largest_query(region, exchange, 0, n.min(250))).await?)
        })
        .await
    }

    /// The day of the newest report of short selling in the US: the same for every share, so one
    /// of the biggest is asked about.
    pub async fn short_day(&self) -> Result<i64> {
        noted(&seen::YAHOO_MARKETS, async {
            parse_short_day(&self.summary_module("AAPL", "defaultKeyStatistics").await?)
        })
        .await
    }

    /// How much of each US company is sold short, [`SCREEN_MAX`] companies at a time.
    pub async fn us_shorts(&self, offset: usize) -> Result<(usize, Vec<UsShort>)> {
        noted(&seen::YAHOO_MARKETS, async {
            parse_us_shorts(&self.screen(short_query(offset)).await?)
        })
        .await
    }

    /// Every private company Yahoo prices (about a hundred), most valuable first.
    pub async fn private_companies(&self) -> Result<Vec<PrivateCompany>> {
        noted(&seen::YAHOO_MARKETS, async {
            parse_private(&self.screen(private_query()).await?)
        })
        .await
    }
}

/// Closes for up to [`SPARK_MAX`] symbols: `range` "2y" with `interval` "1d", or "5y" with "1wk".
pub async fn fetch_spark(client: &reqwest::Client, symbols: &[String], range: &str, interval: &str) -> Result<Closes> {
    noted(&seen::YAHOO_PRICES, async {
        let mut last = SourceError::NoData("closes".into());
        for host in HOSTS {
            let url = format!("{host}/v8/finance/spark?symbols={}&range={range}&interval={interval}", joined(&symbols[..symbols.len().min(SPARK_MAX)]));
            match body(client.get(url).send().await?, "Yahoo closes").await {
                Ok(t) => return parse_spark(&t),
                Err(e) => last = e,
            }
        }
        Err(last)
    })
    .await
}

pub async fn fetch_sp500(client: &reqwest::Client) -> Result<Vec<String>> {
    noted(&seen::LISTS, async {
        parse_sp500(&body(client.get(SP500_LIST).send().await?, "S&P 500 member list").await?)
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    // Every company and figure here is made up.

    #[test]
    fn reads_members_and_weights() {
        let c = parse_components(r#"{"quoteSummary":{"result":[{"components":{"components":["ZZZQ.NZ","ZZZR.NZ","bad symbol/"],"maxAge":1}}],"error":null}}"#).unwrap();
        assert_eq!(c, ["ZZZQ.NZ", "ZZZR.NZ"]);
        assert!(parse_components(r#"{"quoteSummary":{"result":null}}"#).unwrap().is_empty());
        let h = parse_holdings(r#"{"quoteSummary":{"result":[{"topHoldings":{"holdings":[{"symbol":"ZZZQ","holdingName":"Example","holdingPercent":{"raw":0.081,"fmt":"8.10%"}},{"symbol":"ZZZR","holdingPercent":{}}]}}]}}"#).unwrap();
        assert_eq!(h, [("ZZZQ".to_string(), 0.081)]);
        assert_eq!(parse_sp500("Symbol,Security,GICS Sector\nZZZQ,\"Example, Inc.\",Energy\nZZ.B,Other,Energy\n").unwrap(), ["ZZZQ", "ZZ-B"]);
        assert!(parse_sp500("<html>").is_err());
    }

    #[test]
    fn reads_quotes() {
        let q = parse_quotes(r#"{"quoteResponse":{"result":[{"symbol":"ZZZQ.L","longName":"Example plc","sector":"Energy","industry":"Oil","currency":"GBp","regularMarketPrice":200.0,"regularMarketPreviousClose":190.0,"marketCap":5000,"dividendYield":4.5,"trailingPE":-3.0,"epsCurrentYear":0.4,"financialCurrency":"USD"},{"symbol":"ZZZR","shortName":"Other"}],"error":null}}"#).unwrap();
        assert_eq!(q[0].name, "Example plc");
        assert_eq!((q[0].price, q[0].prev_close, q[0].market_cap), (Some(200.0), Some(190.0), Some(5000.0)));
        assert!((q[0].dividend_yield.unwrap() - 0.045).abs() < 1e-12);
        // The previous close given is a day old; the change is right.
        let old = parse_quotes(r#"{"quoteResponse":{"result":[{"symbol":"ZZZI","regularMarketPrice":99.0,"regularMarketPreviousClose":98.0,"regularMarketChangePercent":-1.0}]}}"#).unwrap();
        assert!((old[0].prev_close.unwrap() - 100.0).abs() < 1e-9);
        assert_eq!(q[0].pe, None);
        assert_eq!((q[0].eps_this_year, q[0].reports_in.as_deref()), (Some(0.4), Some("USD")));
        assert_eq!((q[1].name.as_str(), q[1].price), ("Other", None));
        assert!(parse_quotes(r#"{"finance":{"error":{"code":"Unauthorized"}}}"#).is_err());
    }

    #[test]
    fn reads_closes() {
        let c = parse_spark(r#"{"ZZZQ":{"timestamp":[100,200,300],"close":[1.0,null,3.0],"symbol":"ZZZQ"},"ZZZR":{"timestamp":null,"close":null}}"#).unwrap();
        assert_eq!(c["ZZZQ"], [(100, 1.0), (300, 3.0)]);
        assert!(!c.contains_key("ZZZR"));
        assert!(parse_spark(r#"{"spark":{"result":null,"error":{"code":"Bad Request","description":"too many"}}}"#).is_err());
    }

    #[test]
    fn reads_private_companies() {
        let p = parse_private(r#"{"finance":{"result":[{"total":2,"records":[{"ticker":"ZZZQ.PVT","companyName":"Example Labs","sector":"Software","regularMarketPrice":12.5,"latestImpliedValuation":1.5E9,"fundingToDate":2.0E8,"latestFundingDate":1930000000,"latestAmountRaised":5.0E7,"latestShareClass":"Series C"},{"ticker":"ZZZR.PVT"}]}]}}"#).unwrap();
        assert_eq!((p[0].name.as_str(), p[0].business.as_str(), p[0].valuation), ("Example Labs", "Software", Some(1.5e9)));
        assert_eq!(p[0].round_class.as_deref(), Some("Series C"));
        assert_eq!((p[1].name.as_str(), p[1].price), ("ZZZR.PVT", None));
        assert!(private_query().contains("PRIVATE_COMPANY"));
        assert!(largest_query("jp", "JPX", 0, 5).contains("JPX"));
    }

    // Figures made up.
    #[test]
    fn us_short_selling_is_read() {
        let text = r#"{"finance":{"result":[{"total":2512,"records":[
            {"ticker":"ZZQ","companyName":"Example Widgets Inc","marketCap":4.2E9,"daysToCoverShort":3.5,"shortInterestPercentageChange":-9.3,"shortPercentageOfSharesOutstanding":12.4},
            {"ticker":"ZZB","companyName":"One Class Only","marketCap":4.1E9,"shortPercentageOfSharesOutstanding":148.0},
            {"ticker":"ZZR","marketCap":4.0E9}]}]}}"#;
        let (total, v) = parse_us_shorts(text).unwrap();
        assert_eq!((total, v.len()), (2512, 1));
        assert_eq!(v[0], UsShort { symbol: "ZZQ".into(), name: "Example Widgets Inc".into(), pct: 12.4, change: Some(-9.3), cover: Some(3.5), value: 4.2e9 });
        let q: serde_json::Value = serde_json::from_str(&short_query(250)).unwrap();
        assert_eq!((q["offset"].as_u64(), q["size"].as_u64()), (Some(250), Some(250)));
        assert_eq!(parse_short_day(r#"{"quoteSummary":{"result":[{"defaultKeyStatistics":{"dateShortInterest":{"raw":864000}}}]}}"#).unwrap(), 10);
        assert!(parse_short_day(r#"{"quoteSummary":{"result":[{"defaultKeyStatistics":{}}]}}"#).is_err());
    }
}

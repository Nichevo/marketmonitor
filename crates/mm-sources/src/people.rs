//! What insiders and analysts did (directors' and officers' share trades, rating and target
//! changes), and option prices. All from Yahoo Finance; fullest for US companies.

use crate::seen::{self, noted};
use crate::company::Session;
use crate::yahoo::HOSTS;
use crate::{Result, SourceError};
use mm_core::options::Quote;
use mm_core::symbols::is_valid_symbol;
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct InsiderTrade {
    pub at: i64,
    pub who: String,
    pub role: String,
    /// "buy", "sell", "gift", "award", "option" or "other".
    pub kind: String,
    pub shares: Option<f64>,
    pub value: Option<f64>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct RatingChange {
    pub at: i64,
    pub firm: String,
    /// "up", "down", "new" or "same".
    pub action: String,
    pub from: String,
    pub to: String,
    pub target: Option<f64>,
    pub target_before: Option<f64>,
}

/// How many analysts say what, this month or some months back.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Views {
    pub months_ago: i64,
    pub strong_buy: i64,
    pub buy: i64,
    pub hold: i64,
    pub sell: i64,
    pub strong_sell: i64,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct People {
    /// Newest first.
    pub trades: Vec<InsiderTrade>,
    pub ratings: Vec<RatingChange>,
    pub views: Vec<Views>,
}

/// Option prices for one expiry, with the list of every expiry.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Chain {
    pub price: Option<f64>,
    /// When the share last traded.
    pub price_at: Option<i64>,
    pub results_at: Option<i64>,
    pub expiries: Vec<i64>,
    pub expiry: i64,
    pub calls: Vec<Quote>,
    pub puts: Vec<Quote>,
}

fn json_of(text: &str) -> Result<Value> {
    serde_json::from_str(text).map_err(|e| SourceError::Parse(e.to_string()))
}

fn text(v: &Value) -> String {
    v.as_str().unwrap_or("").trim().to_string()
}

fn trade_kind(t: &str) -> &'static str {
    let t = t.to_lowercase();
    if t.starts_with("purchase") {
        "buy"
    } else if t.starts_with("sale") {
        "sell"
    } else if t.contains("gift") {
        "gift"
    } else if t.contains("award") || t.contains("grant") {
        "award"
    } else if t.contains("exercise") || t.contains("conversion") {
        "option"
    } else {
        "other"
    }
}

/// "BORDERS BEN" → "Borders Ben".
fn name_case(s: &str) -> String {
    s.split_whitespace()
        .map(|w| {
            let mut c = w.chars();
            c.next().map(|f| f.to_uppercase().collect::<String>() + &c.as_str().to_lowercase()).unwrap_or_default()
        })
        .collect::<Vec<_>>()
        .join(" ")
}

pub fn parse_people(body: &str) -> Result<People> {
    let v = json_of(body)?;
    let r = &v["quoteSummary"]["result"][0];
    if r.is_null() {
        return Err(SourceError::NoData("insiders and analysts".into()));
    }
    let list = |v: &Value| v.as_array().cloned().unwrap_or_default();
    let mut trades: Vec<InsiderTrade> = list(&r["insiderTransactions"]["transactions"])
        .iter()
        .filter_map(|t| {
            Some(InsiderTrade {
                at: t["startDate"]["raw"].as_i64()?,
                who: name_case(&text(&t["filerName"])),
                role: text(&t["filerRelation"]),
                kind: trade_kind(&text(&t["transactionText"])).into(),
                shares: t["shares"]["raw"].as_f64(),
                value: t["value"]["raw"].as_f64().filter(|x| *x > 0.0),
            })
        })
        .collect();
    trades.sort_by_key(|t| std::cmp::Reverse(t.at));
    let mut ratings: Vec<RatingChange> = list(&r["upgradeDowngradeHistory"]["history"])
        .iter()
        .filter_map(|h| {
            Some(RatingChange {
                at: h["epochGradeDate"].as_i64()?,
                firm: text(&h["firm"]),
                action: match h["action"].as_str().unwrap_or("") {
                    "up" => "up",
                    "down" => "down",
                    "init" => "new",
                    _ => "same",
                }
                .into(),
                from: text(&h["fromGrade"]),
                to: text(&h["toGrade"]),
                target: h["currentPriceTarget"].as_f64().filter(|x| *x > 0.0),
                target_before: h["priorPriceTarget"].as_f64().filter(|x| *x > 0.0),
            })
        })
        .collect();
    ratings.sort_by_key(|t| std::cmp::Reverse(t.at));
    // Two years is plenty; Yahoo goes back to 2012.
    if let Some(newest) = ratings.first().map(|r| r.at) {
        ratings.retain(|r| newest - r.at < 2 * 365 * 86_400);
    }
    let views = list(&r["recommendationTrend"]["trend"])
        .iter()
        .filter_map(|t| {
            let n = |k: &str| t[k].as_i64().unwrap_or(0);
            let v = Views { months_ago: -text(&t["period"]).trim_end_matches('m').parse::<i64>().ok()?, strong_buy: n("strongBuy"), buy: n("buy"), hold: n("hold"), sell: n("sell"), strong_sell: n("strongSell") };
            (v.strong_buy + v.buy + v.hold + v.sell + v.strong_sell > 0).then_some(v)
        })
        .collect();
    Ok(People { trades, ratings, views })
}

pub fn parse_chain(body: &str) -> Result<Chain> {
    let v = json_of(body)?;
    let r = &v["optionChain"]["result"][0];
    if r.is_null() {
        return Err(SourceError::NoData("options".into()));
    }
    let side = |k: &str| {
        r["options"][0][k].as_array().into_iter().flatten().filter_map(|c| Some(Quote { strike: c["strike"].as_f64()?, bid: c["bid"].as_f64(), ask: c["ask"].as_f64(), last: c["lastPrice"].as_f64(), open: c["openInterest"].as_f64(), traded: c["volume"].as_f64() })).collect::<Vec<_>>()
    };
    Ok(Chain {
        price: r["quote"]["regularMarketPrice"].as_f64().filter(|p| *p > 0.0),
        price_at: r["quote"]["regularMarketTime"].as_i64(),
        results_at: r["quote"]["earningsTimestampStart"].as_i64(),
        expiries: r["expirationDates"].as_array().into_iter().flatten().filter_map(|x| x.as_i64()).collect(),
        expiry: r["options"][0]["expirationDate"].as_i64().unwrap_or(0),
        calls: side("calls"),
        puts: side("puts"),
    })
}

impl Session {
    async fn page(&self, url: String, what: &'static str) -> Result<String> {
        let r = self.client.get(url).send().await?;
        if !r.status().is_success() {
            return Err(SourceError::Status { source_name: what, status: r.status().as_u16() });
        }
        Ok(r.text().await?)
    }

    /// Insider trades and analysts' changes for a company.
    pub async fn people(&self, symbol: &str) -> Result<People> {
        noted(&seen::YAHOO_COMPANIES, async {
            if !is_valid_symbol(symbol) {
                return Err(SourceError::BadSymbol(symbol.into()));
            }
            let url = format!("{}/v10/finance/quoteSummary/{symbol}?modules=insiderTransactions,upgradeDowngradeHistory,recommendationTrend&crumb={}", HOSTS[0], self.enc());
            parse_people(&self.page(url, "Yahoo insiders and analysts").await?)
        })
        .await
    }

    /// Option prices for one expiry (the nearest when None). No expiries: no options at Yahoo.
    pub async fn chain(&self, symbol: &str, expiry: Option<i64>) -> Result<Chain> {
        noted(&seen::YAHOO_COMPANIES, async {
            if !is_valid_symbol(symbol) {
                return Err(SourceError::BadSymbol(symbol.into()));
            }
            let date = expiry.map(|e| format!("date={e}&")).unwrap_or_default();
            parse_chain(&self.page(format!("{}/v7/finance/options/{symbol}?{date}crumb={}", HOSTS[0], self.enc()), "Yahoo options").await?)
        })
        .await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Every person, firm and figure here is made up.
    #[test]
    fn reads_trades_and_ratings() {
        let p = parse_people(
            r#"{"quoteSummary":{"result":[{"insiderTransactions":{"transactions":[
            {"startDate":{"raw":100},"filerName":"EXAMPLE ANN","filerRelation":"Director","transactionText":"Purchase at price 10.00 per share.","shares":{"raw":50},"value":{"raw":500}},
            {"startDate":{"raw":200},"filerName":"SAMPLE BO","filerRelation":"Officer","transactionText":"","shares":{"raw":9}}]},
            "upgradeDowngradeHistory":{"history":[{"epochGradeDate":999999999,"firm":"Example Bank","toGrade":"Buy","fromGrade":"Hold","action":"up","currentPriceTarget":12.0,"priorPriceTarget":0.0},{"epochGradeDate":5,"firm":"Old","action":"main"}]},
            "recommendationTrend":{"trend":[{"period":"0m","strongBuy":1,"buy":2,"hold":3,"sell":0,"strongSell":0},{"period":"-1m","strongBuy":0,"buy":0,"hold":0,"sell":0,"strongSell":0}]}}]}}"#,
        )
        .unwrap();
        assert_eq!((p.trades[0].who.as_str(), p.trades[0].kind.as_str()), ("Sample Bo", "other"));
        assert_eq!((p.trades[1].kind.as_str(), p.trades[1].value), ("buy", Some(500.0)));
        assert_eq!(p.ratings.len(), 1);
        assert_eq!((p.ratings[0].action.as_str(), p.ratings[0].target, p.ratings[0].target_before), ("up", Some(12.0), None));
        assert_eq!((p.views.len(), p.views[0].hold), (1, 3));
        assert!(parse_people(r#"{"quoteSummary":{"result":null}}"#).is_err());
        assert_eq!(trade_kind("Conversion of Exercise of derivative security at price 0"), "option");
        assert_eq!(trade_kind("Stock Award(Grant) at price 0"), "award");
    }

    #[test]
    fn reads_options() {
        let c = parse_chain(r#"{"optionChain":{"result":[{"expirationDates":[100,200],"quote":{"regularMarketPrice":50.0,"earningsTimestampStart":150},"options":[{"expirationDate":100,"calls":[{"strike":50.0,"bid":1.0,"ask":1.2,"lastPrice":1.1,"openInterest":40,"volume":7}],"puts":[{"strike":50.0,"lastPrice":0.9}]}]}]}}"#).unwrap();
        assert_eq!((c.price, c.expiries.len(), c.expiry), (Some(50.0), 2, 100));
        assert_eq!((c.calls[0].ask, c.puts[0].bid, c.puts[0].last), (Some(1.2), None, Some(0.9)));
        assert_eq!((c.calls[0].open, c.calls[0].traded, c.puts[0].open), (Some(40.0), Some(7.0), None));
        assert!(parse_chain(r#"{"optionChain":{"result":[{"expirationDates":[],"options":[]}]}}"#).unwrap().expiries.is_empty());
    }
}

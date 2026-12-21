//! Company details from Yahoo: what the company does, size and valuation, margins, analysts'
//! view (`quoteSummary`, needs the crumb [`crate::company::Session`]), and figures by year from
//! the fundamentals time series (revenue, profit, cash flow, debt, cash, equity, shares).

use crate::{Result, SourceError};
use serde::{Deserialize, Serialize};
use serde_json::Value;

pub const PROFILE_MODULES: &str = "assetProfile,summaryDetail,defaultKeyStatistics,financialData,price";

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Profile {
    pub symbol: String,
    pub name: Option<String>,
    pub exchange: Option<String>,
    pub currency: Option<String>,
    /// Currency of the accounts (can differ from the share price's).
    pub financial_currency: Option<String>,
    pub sector: Option<String>,
    pub industry: Option<String>,
    pub country: Option<String>,
    pub city: Option<String>,
    pub website: Option<String>,
    pub employees: Option<i64>,
    pub summary: Option<String>,
    /// Chief executive and the other named officers (name, title).
    pub officers: Vec<(String, String)>,
    pub market_cap: Option<f64>,
    pub enterprise_value: Option<f64>,
    pub pe: Option<f64>,
    pub forward_pe: Option<f64>,
    pub peg: Option<f64>,
    pub price_to_book: Option<f64>,
    pub ev_to_ebitda: Option<f64>,
    /// Fractions: 0.012 = 1.2%.
    pub dividend_yield: Option<f64>,
    pub payout_ratio: Option<f64>,
    pub beta: Option<f64>,
    pub low52: Option<f64>,
    pub high52: Option<f64>,
    pub revenue: Option<f64>,
    pub revenue_growth: Option<f64>,
    pub earnings_growth: Option<f64>,
    pub gross_margin: Option<f64>,
    pub operating_margin: Option<f64>,
    pub profit_margin: Option<f64>,
    pub return_on_equity: Option<f64>,
    pub cash: Option<f64>,
    pub debt: Option<f64>,
    pub free_cash_flow: Option<f64>,
    pub shares: Option<f64>,
    pub insiders: Option<f64>,
    pub institutions: Option<f64>,
    pub short_ratio: Option<f64>,
    pub target_low: Option<f64>,
    pub target_mean: Option<f64>,
    pub target_high: Option<f64>,
    /// "buy", "hold", "strong_buy"...
    pub recommendation: Option<String>,
    pub analysts: Option<i64>,
}

fn raw(v: &Value) -> Option<f64> {
    v["raw"].as_f64().or_else(|| v.as_f64()).filter(|x| x.is_finite())
}

fn text(v: &Value) -> Option<String> {
    v.as_str().map(str::trim).filter(|s| !s.is_empty()).map(String::from)
}

pub fn profile_url(host: &str, symbol: &str, crumb: &str) -> String {
    let sym = symbol.replace('^', "%5E").replace('=', "%3D");
    format!("{host}/v10/finance/quoteSummary/{sym}?modules={PROFILE_MODULES}&crumb={crumb}")
}

pub fn parse_profile(body: &str, symbol: &str) -> Result<Profile> {
    let v: Value = serde_json::from_str(body).map_err(|e| SourceError::Parse(e.to_string()))?;
    let r = &v["quoteSummary"]["result"][0];
    if r.is_null() {
        return Err(SourceError::NoData(symbol.into()));
    }
    let (a, s, k, f, p) = (&r["assetProfile"], &r["summaryDetail"], &r["defaultKeyStatistics"], &r["financialData"], &r["price"]);
    let officers = a["companyOfficers"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|o| Some((text(&o["name"])?, text(&o["title"]).unwrap_or_default())))
        .take(6)
        .collect();
    Ok(Profile {
        symbol: symbol.into(),
        name: text(&p["longName"]).or_else(|| text(&p["shortName"])),
        exchange: text(&p["exchangeName"]),
        currency: text(&p["currency"]).or_else(|| text(&s["currency"])),
        financial_currency: text(&f["financialCurrency"]),
        sector: text(&a["sector"]),
        industry: text(&a["industry"]),
        country: text(&a["country"]),
        city: text(&a["city"]),
        website: text(&a["website"]).filter(|w| w.starts_with("https://") || w.starts_with("http://")),
        employees: a["fullTimeEmployees"].as_i64(),
        summary: text(&a["longBusinessSummary"]),
        officers,
        market_cap: raw(&s["marketCap"]).or_else(|| raw(&p["marketCap"])),
        enterprise_value: raw(&k["enterpriseValue"]),
        pe: raw(&s["trailingPE"]),
        forward_pe: raw(&s["forwardPE"]).or_else(|| raw(&k["forwardPE"])),
        peg: raw(&k["pegRatio"]),
        price_to_book: raw(&k["priceToBook"]),
        ev_to_ebitda: raw(&k["enterpriseToEbitda"]),
        dividend_yield: raw(&s["dividendYield"]).or_else(|| raw(&s["trailingAnnualDividendYield"])),
        payout_ratio: raw(&s["payoutRatio"]),
        beta: raw(&s["beta"]),
        low52: raw(&s["fiftyTwoWeekLow"]),
        high52: raw(&s["fiftyTwoWeekHigh"]),
        revenue: raw(&f["totalRevenue"]),
        revenue_growth: raw(&f["revenueGrowth"]),
        earnings_growth: raw(&f["earningsGrowth"]),
        gross_margin: raw(&f["grossMargins"]),
        operating_margin: raw(&f["operatingMargins"]),
        profit_margin: raw(&f["profitMargins"]).or_else(|| raw(&k["profitMargins"])),
        return_on_equity: raw(&f["returnOnEquity"]),
        cash: raw(&f["totalCash"]),
        debt: raw(&f["totalDebt"]),
        free_cash_flow: raw(&f["freeCashflow"]),
        shares: raw(&k["sharesOutstanding"]),
        insiders: raw(&k["heldPercentInsiders"]),
        institutions: raw(&k["heldPercentInstitutions"]),
        short_ratio: raw(&k["shortRatio"]),
        target_low: raw(&f["targetLowPrice"]),
        target_mean: raw(&f["targetMeanPrice"]),
        target_high: raw(&f["targetHighPrice"]),
        recommendation: text(&f["recommendationKey"]).filter(|x| x != "none"),
        analysts: f["numberOfAnalystOpinions"]["raw"].as_i64(),
    })
}

/// One financial year (or quarter) of figures, in the accounts' currency.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Period {
    /// The period's end date (YYYY-MM-DD).
    pub end: String,
    pub revenue: Option<f64>,
    pub gross_profit: Option<f64>,
    pub operating_income: Option<f64>,
    pub net_income: Option<f64>,
    pub free_cash_flow: Option<f64>,
    pub research: Option<f64>,
    pub dividends_paid: Option<f64>,
    pub cash: Option<f64>,
    pub debt: Option<f64>,
    pub equity: Option<f64>,
    pub shares: Option<f64>,
    pub currency: Option<String>,
}

const FIELDS: &[&str] = &[
    "TotalRevenue", "OperatingRevenue", "GrossProfit", "OperatingIncome", "NetIncome", "NetIncomeCommonStockholders", "FreeCashFlow",
    "ResearchAndDevelopment", "CashDividendsPaid", "CashAndCashEquivalents", "CashCashEquivalentsAndShortTermInvestments", "TotalDebt",
    "StockholdersEquity", "OrdinarySharesNumber",
];

/// The fundamentals address: `annual` or `quarterly` figures between two Unix times.
pub fn timeseries_url(host: &str, symbol: &str, prefix: &str, from: i64, to: i64) -> String {
    let sym = symbol.replace('^', "%5E").replace('=', "%3D");
    let types: Vec<String> = FIELDS.iter().map(|f| format!("{prefix}{f}")).collect();
    format!("{host}/ws/fundamentals-timeseries/v1/finance/timeseries/{sym}?type={}&period1={from}&period2={to}", types.join(","))
}

/// Reads the fundamentals answer into periods, oldest first.
pub fn parse_timeseries(body: &str) -> Result<Vec<Period>> {
    let v: Value = serde_json::from_str(body).map_err(|e| SourceError::Parse(e.to_string()))?;
    let mut by_end: std::collections::BTreeMap<String, Period> = Default::default();
    for r in v["timeseries"]["result"].as_array().into_iter().flatten() {
        let Some(t) = r["meta"]["type"][0].as_str() else { continue };
        let field = t.trim_start_matches("annual").trim_start_matches("quarterly");
        for x in r[t].as_array().into_iter().flatten() {
            let (Some(end), Some(val)) = (x["asOfDate"].as_str(), raw(&x["reportedValue"])) else { continue };
            let p = by_end.entry(end.to_string()).or_insert_with(|| Period { end: end.to_string(), ..Default::default() });
            if p.currency.is_none() {
                p.currency = text(&x["currencyCode"]);
            }
            let slot = match field {
                "TotalRevenue" => &mut p.revenue,
                "OperatingRevenue" => {
                    if p.revenue.is_some() {
                        continue;
                    }
                    &mut p.revenue
                }
                "GrossProfit" => &mut p.gross_profit,
                "OperatingIncome" => &mut p.operating_income,
                "NetIncome" => &mut p.net_income,
                "NetIncomeCommonStockholders" => {
                    if p.net_income.is_some() {
                        continue;
                    }
                    &mut p.net_income
                }
                "FreeCashFlow" => &mut p.free_cash_flow,
                "ResearchAndDevelopment" => &mut p.research,
                "CashDividendsPaid" => {
                    p.dividends_paid = Some(val.abs());
                    continue;
                }
                "CashAndCashEquivalents" => &mut p.cash,
                "CashCashEquivalentsAndShortTermInvestments" => {
                    // The wider measure wins.
                    p.cash = Some(val);
                    continue;
                }
                "TotalDebt" => &mut p.debt,
                "StockholdersEquity" => &mut p.equity,
                "OrdinarySharesNumber" => &mut p.shares,
                _ => continue,
            };
            if field == "TotalRevenue" || field == "NetIncome" || slot.is_none() {
                *slot = Some(val);
            }
        }
    }
    Ok(by_end.into_values().collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_profile() {
        let j = r#"{"quoteSummary":{"result":[{
          "assetProfile":{"sector":"Technology","industry":"Widgets","country":"New Zealand","website":"https://example.com","fullTimeEmployees":1200,
             "longBusinessSummary":"Example Co makes widgets.","companyOfficers":[{"name":"A. Person","title":"CEO"}]},
          "summaryDetail":{"marketCap":{"raw":5.0e9},"trailingPE":{"raw":21.5},"dividendYield":{"raw":0.031},"fiftyTwoWeekLow":{"raw":4.1},"fiftyTwoWeekHigh":{"raw":6.2},"currency":"NZD"},
          "defaultKeyStatistics":{"priceToBook":{"raw":3.2},"sharesOutstanding":{"raw":1.0e9}},
          "financialData":{"totalRevenue":{"raw":1.5e9},"grossMargins":{"raw":0.4},"recommendationKey":"hold","numberOfAnalystOpinions":{"raw":7},"financialCurrency":"NZD","targetMeanPrice":{"raw":5.5}},
          "price":{"longName":"Example Co Ltd","exchangeName":"NZX","currency":"NZD"}}],"error":null}}"#;
        let p = parse_profile(j, "ZZZQ.NZ").unwrap();
        assert_eq!(p.name.as_deref(), Some("Example Co Ltd"));
        assert_eq!(p.employees, Some(1200));
        assert_eq!(p.pe, Some(21.5));
        assert_eq!(p.analysts, Some(7));
        assert_eq!(p.officers, vec![("A. Person".to_string(), "CEO".to_string())]);
        assert!(parse_profile(r#"{"quoteSummary":{"result":null}}"#, "X").is_err());
    }

    #[test]
    fn reads_years() {
        let j = r#"{"timeseries":{"result":[
          {"meta":{"type":["annualOperatingRevenue"]},"annualOperatingRevenue":[{"asOfDate":"2030-03-31","currencyCode":"NZD","reportedValue":{"raw":100.0}},{"asOfDate":"2031-03-31","currencyCode":"NZD","reportedValue":{"raw":120.0}}]},
          {"meta":{"type":["annualNetIncome"]},"annualNetIncome":[null,{"asOfDate":"2031-03-31","reportedValue":{"raw":12.0}}]},
          {"meta":{"type":["annualCashDividendsPaid"]},"annualCashDividendsPaid":[{"asOfDate":"2031-03-31","reportedValue":{"raw":-5.0}}]},
          {"meta":{"type":["annualTotalRevenue"]}}]}}"#;
        let y = parse_timeseries(j).unwrap();
        assert_eq!(y.len(), 2);
        assert_eq!(y[1].revenue, Some(120.0));
        assert_eq!(y[1].net_income, Some(12.0));
        assert_eq!(y[1].dividends_paid, Some(5.0));
        assert_eq!(y[0].currency.as_deref(), Some("NZD"));
        assert!(timeseries_url("https://h", "^ZZ", "annual", 1, 2).contains("/%5EZZ?type=annualTotalRevenue,annualOperatingRevenue"));
    }
}

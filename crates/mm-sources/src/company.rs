//! Company dates from Yahoo: past and coming results (earnings) and other company events,
//! the next results date and ex-dividend date, and past dividends and share splits.
//!
//! Results and the next dates need Yahoo's "crumb": a token handed out with a cookie. A
//! [`Session`] gets both once and reuses them.

use crate::seen::{self, noted};
use crate::yahoo::{chart_url, Interval, Span, HOSTS};
use crate::{Result, SourceError};
use chrono::DateTime;
use mm_core::calendar::{country_of_symbol, nz_date, Event, Kind};
use mm_core::symbols::is_valid_symbol;
use serde_json::Value;

fn parse_json(text: &str) -> Result<Value> {
    serde_json::from_str(text).map_err(|e| SourceError::Parse(e.to_string()))
}

fn fmt_num(x: f64) -> String {
    let s = format!("{x:.2}");
    s.trim_end_matches('0').trim_end_matches('.').to_string()
}

fn company_event(ts: i64, symbol: &str, title: &str, kind: Kind, impact: u8) -> Event {
    let mut e = Event::new(nz_date(ts), country_of_symbol(symbol), title, kind, impact, "yahoo");
    e.symbol = Some(symbol.to_string());
    e.at = Some(ts);
    e
}

/// The body of the results-history question for one symbol.
pub fn earnings_query(symbol: &str, size: usize) -> String {
    serde_json::json!({
        "sortType": "DESC", "entityIdType": "earnings", "sortField": "startdatetime",
        "includeFields": ["ticker", "companyshortname", "eventname", "startdatetime", "startdatetimetype", "epsestimate", "epsactual", "epssurprisepct"],
        "query": {"operator": "eq", "operands": ["ticker", symbol]},
        "offset": 0, "size": size
    })
    .to_string()
}

/// Reads the results history: one event per results date (with the earnings per share
/// expected and reported) plus other company events such as annual meetings.
pub fn parse_earnings(text: &str, symbol: &str) -> Result<Vec<Event>> {
    let v = parse_json(text)?;
    let doc = &v["finance"]["result"][0]["documents"][0];
    let cols: Vec<&str> = doc["columns"].as_array().map(|c| c.iter().filter_map(|x| x["id"].as_str()).collect()).unwrap_or_default();
    let col = |name: &str| cols.iter().position(|c| *c == name);
    let (Some(when), Some(name)) = (col("startdatetime"), col("eventname")) else { return Ok(vec![]) };
    let (est, act, sur) = (col("epsestimate"), col("epsactual"), col("epssurprisepct"));
    let mut out = Vec::new();
    for row in doc["rows"].as_array().into_iter().flatten() {
        let Some(ts) = row[when].as_str().and_then(|s| DateTime::parse_from_rfc3339(s).ok()).map(|t| t.timestamp()) else { continue };
        let num = |i: Option<usize>| i.and_then(|i| row[i].as_f64());
        let event_name = row[name].as_str().map(str::trim).filter(|s| !s.is_empty());
        let mut e = match event_name {
            Some(n) if !n.to_lowercase().contains("earnings") => company_event(ts, symbol, n, Kind::Company, 1),
            _ => {
                let mut e = company_event(ts, symbol, "Results", Kind::Results, 3);
                e.forecast = num(est).map(|x| format!("EPS {}", fmt_num(x)));
                e.actual = num(act).map(|x| match num(sur) {
                    Some(s) => format!("EPS {} ({}{}%)", fmt_num(x), if s >= 0.0 { "+" } else { "" }, fmt_num(s)),
                    None => format!("EPS {}", fmt_num(x)),
                });
                e
            }
        };
        e.confirmed = true;
        out.push(e);
    }
    Ok(out)
}

/// The quoteSummary modules [`parse_summary`] reads.
pub const SUMMARY_MODULES: &str = "calendarEvents,earnings,secFilings";

/// Reads `quoteSummary` (modules [`SUMMARY_MODULES`]): the next results date (or the window it
/// is expected in), the last results call, the last four quarters' results with the earnings
/// per share expected and reported, the next ex-dividend date, and US annual and quarterly
/// report filings (10-K, 10-Q).
pub fn parse_summary(text: &str, symbol: &str) -> Result<Vec<Event>> {
    let v = parse_json(text)?;
    let r = &v["quoteSummary"]["result"][0];
    let c = &r["calendarEvents"];
    let mut out = Vec::new();
    let earn = &c["earnings"];
    let dates: Vec<i64> = earn["earningsDate"].as_array().map(|a| a.iter().filter_map(|d| d["raw"].as_i64()).collect()).unwrap_or_default();
    let estimate = earn["isEarningsDateEstimate"].as_bool().unwrap_or(false) || dates.len() > 1;
    if let Some(&first) = dates.first() {
        let mut e = company_event(first, symbol, if estimate { "Results (expected)" } else { "Results" }, Kind::Results, 3);
        e.confirmed = !estimate;
        if estimate {
            e.at = None;
        }
        e.forecast = earn["earningsAverage"]["raw"].as_f64().map(|x| format!("EPS {}", fmt_num(x)));
        out.push(e);
    }
    for call in earn["earningsCallDate"].as_array().into_iter().flatten() {
        if let Some(ts) = call["raw"].as_i64() {
            out.push(company_event(ts, symbol, "Results", Kind::Results, 3));
        }
    }
    for q in r["earnings"]["earningsChart"]["quarterly"].as_array().into_iter().flatten() {
        let Some(ts) = q["reportedDate"]["raw"].as_i64() else { continue };
        let mut e = company_event(ts, symbol, "Results", Kind::Results, 3);
        let quarter = q["fiscalQuarter"].as_str().or(q["date"].as_str()).map(|s| format!(" {s}")).unwrap_or_default();
        e.title = format!("Results{quarter}");
        e.forecast = q["estimate"]["raw"].as_f64().map(|x| format!("EPS {}", fmt_num(x)));
        e.actual = q["actual"]["raw"].as_f64().map(|x| match q["surprisePct"].as_str().and_then(|s| s.parse::<f64>().ok()) {
            Some(sp) => format!("EPS {} ({}{}%)", fmt_num(x), if sp >= 0.0 { "+" } else { "" }, fmt_num(sp)),
            None => format!("EPS {}", fmt_num(x)),
        });
        out.push(e);
    }
    if let Some(ts) = c["exDividendDate"]["raw"].as_i64() {
        let mut e = company_event(ts, symbol, "Ex-dividend", Kind::Dividend, 2);
        e.at = None;
        out.push(e);
    }
    if let Some(ts) = c["dividendDate"]["raw"].as_i64() {
        let mut e = company_event(ts, symbol, "Dividend paid", Kind::Dividend, 1);
        e.at = None;
        out.push(e);
    }
    for f in r["secFilings"]["filings"].as_array().into_iter().flatten() {
        let (Some(date), Some(kind)) = (f["date"].as_str().and_then(|d| chrono::NaiveDate::parse_from_str(d, "%Y-%m-%d").ok()), f["type"].as_str()) else { continue };
        let (title, impact) = match kind {
            "10-K" => ("Annual report filed (10-K)", 2),
            "10-Q" => ("Quarterly report filed (10-Q)", 1),
            "20-F" => ("Annual report filed (20-F)", 2),
            _ => continue,
        };
        let mut e = Event::new(date, country_of_symbol(symbol), title, Kind::Company, impact, "yahoo");
        e.symbol = Some(symbol.to_string());
        out.push(e);
    }
    Ok(out)
}

/// Reads past dividends and share splits from a chart answer (`events=div,splits`).
pub fn parse_chart_events(text: &str, symbol: &str) -> Result<Vec<Event>> {
    let v = parse_json(text)?;
    let ev = &v["chart"]["result"][0]["events"];
    let currency = v["chart"]["result"][0]["meta"]["currency"].as_str().unwrap_or("");
    let mut out = Vec::new();
    for d in ev["dividends"].as_object().into_iter().flat_map(|m| m.values()) {
        let (Some(ts), Some(amount)) = (d["date"].as_i64(), d["amount"].as_f64()) else { continue };
        let mut e = company_event(ts, symbol, "Ex-dividend", Kind::Dividend, 2);
        e.at = None;
        e.actual = Some(format!("{} {currency}", fmt_num_long(amount)).trim().to_string());
        out.push(e);
    }
    for s in ev["splits"].as_object().into_iter().flat_map(|m| m.values()) {
        let Some(ts) = s["date"].as_i64() else { continue };
        let ratio = s["splitRatio"].as_str().map(str::to_string).or_else(|| Some(format!("{}:{}", s["numerator"].as_f64()?, s["denominator"].as_f64()?))).unwrap_or_default();
        let mut e = company_event(ts, symbol, &format!("Share split {ratio}"), Kind::Split, 2);
        e.at = None;
        out.push(e);
    }
    out.sort_by_key(|e| e.date);
    Ok(out)
}

fn fmt_num_long(x: f64) -> String {
    let s = format!("{x:.4}");
    s.trim_end_matches('0').trim_end_matches('.').to_string()
}

/// A Yahoo session with its cookie and crumb.
pub struct Session {
    pub(crate) client: reqwest::Client,
    crumb: String,
}

impl Session {
    /// Gets a cookie and a crumb. The client must keep cookies (see [`cookie_client`]).
    pub async fn connect(client: reqwest::Client) -> Result<Self> {
        noted(&seen::YAHOO_COMPANIES, async {
            // This answers 404 but sets the cookie.
            let _ = client.get("https://fc.yahoo.com").send().await;
            // One of the two often turns callers away for a while when the other does not.
            let mut r = client.get(format!("{}/v1/test/getcrumb", HOSTS[0])).send().await?;
            if !r.status().is_success() {
                r = client.get(format!("{}/v1/test/getcrumb", HOSTS[1])).send().await?;
            }
            if !r.status().is_success() {
                return Err(SourceError::Status { source_name: "Yahoo crumb", status: r.status().as_u16() });
            }
            let crumb = r.text().await?.trim().to_string();
            if crumb.is_empty() || crumb.contains(['<', ' ', '{']) {
                return Err(SourceError::Parse("no crumb".into()));
            }
            Ok(Self { client, crumb })
        })
        .await
    }

    pub(crate) fn enc(&self) -> String {
        self.crumb.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-_.".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect()
    }

    /// Sends a question (JSON) with this session's cookie.
    pub(crate) async fn post(&self, url: &str, body: String) -> Result<reqwest::Response> {
        Ok(self.client.post(url).header("content-type", "application/json").body(body).send().await?)
    }

    /// Past and coming results and company events, newest first.
    pub async fn earnings(&self, symbol: &str, size: usize) -> Result<Vec<Event>> {
        noted(&seen::YAHOO_COMPANIES, async {
            if !is_valid_symbol(symbol) {
                return Err(SourceError::BadSymbol(symbol.into()));
            }
            let url = format!("{}/v1/finance/visualization?crumb={}&lang=en-US&region=US", HOSTS[0], self.enc());
            let r = self.post(&url, earnings_query(symbol, size)).await?;
            if !r.status().is_success() {
                return Err(SourceError::Status { source_name: "Yahoo results", status: r.status().as_u16() });
            }
            parse_earnings(&r.text().await?, symbol)
        })
        .await
    }

    /// The next results and dividend dates, the last four results and report filings.
    pub async fn summary(&self, symbol: &str) -> Result<Vec<Event>> {
        noted(&seen::YAHOO_COMPANIES, async {
            if !is_valid_symbol(symbol) {
                return Err(SourceError::BadSymbol(symbol.into()));
            }
            let sym = symbol.replace('^', "%5E").replace('=', "%3D");
            let url = format!("{}/v10/finance/quoteSummary/{sym}?modules={SUMMARY_MODULES}&crumb={}", HOSTS[0], self.enc());
            let r = self.client.get(url).send().await?;
            if r.status().as_u16() == 404 {
                return Ok(vec![]);
            }
            if !r.status().is_success() {
                return Err(SourceError::Status { source_name: "Yahoo summary", status: r.status().as_u16() });
            }
            parse_summary(&r.text().await?, symbol)
        })
        .await
    }
}

impl Session {
    /// What the company does, its size, valuation, margins and analysts' view.
    pub async fn profile(&self, symbol: &str) -> Result<crate::profile::Profile> {
        noted(&seen::YAHOO_COMPANIES, async {
            if !is_valid_symbol(symbol) {
                return Err(SourceError::BadSymbol(symbol.into()));
            }
            let r = self.client.get(crate::profile::profile_url(HOSTS[0], symbol, &self.enc())).send().await?;
            if !r.status().is_success() {
                return Err(SourceError::Status { source_name: "Yahoo profile", status: r.status().as_u16() });
            }
            crate::profile::parse_profile(&r.text().await?, symbol)
        })
        .await
    }

    /// Figures by year (`annual`) or quarter (`quarterly`) since `from` (Unix seconds).
    pub async fn periods(&self, symbol: &str, prefix: &str, from: i64) -> Result<Vec<crate::profile::Period>> {
        noted(&seen::YAHOO_COMPANIES, async {
            if !is_valid_symbol(symbol) {
                return Err(SourceError::BadSymbol(symbol.into()));
            }
            let to = chrono::Utc::now().timestamp() + 86_400;
            let r = self.client.get(crate::profile::timeseries_url(HOSTS[0], symbol, prefix, from, to)).send().await?;
            if !r.status().is_success() {
                return Err(SourceError::Status { source_name: "Yahoo figures", status: r.status().as_u16() });
            }
            crate::profile::parse_timeseries(&r.text().await?)
        })
        .await
    }
}

/// An HTTP client like [`crate::client`] that keeps cookies, for [`Session`].
pub fn cookie_client() -> reqwest::Client {
    reqwest::Client::builder()
        .user_agent("Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0 Safari/537.36")
        .timeout(std::time::Duration::from_secs(20))
        .gzip(true)
        .cookie_store(true)
        .build()
        .expect("http client")
}

/// Past dividends and splits, from the monthly chart (one small download).
pub async fn fetch_dividends_splits(client: &reqwest::Client, symbol: &str) -> Result<Vec<Event>> {
    noted(&seen::YAHOO_COMPANIES, async {
        let url = chart_url(HOSTS[0], symbol, Interval::Mo1, Span::Range("max"))?;
        let r = client.get(url).send().await?;
        if !r.status().is_success() {
            return Err(SourceError::Status { source_name: "Yahoo", status: r.status().as_u16() });
        }
        parse_chart_events(&r.text().await?, symbol)
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::NaiveDate;

    fn d(s: &str) -> NaiveDate {
        NaiveDate::parse_from_str(s, "%Y-%m-%d").unwrap()
    }

    #[test]
    fn reads_results_history() {
        // Made-up company and figures.
        let j = r#"{"finance":{"result":[{"documents":[{"columns":[{"id":"ticker"},{"id":"companyshortname"},{"id":"eventname"},{"id":"startdatetime"},{"id":"startdatetimetype"},{"id":"epsestimate"},{"id":"epsactual"},{"id":"epssurprisepct"}],
          "rows":[["ZZZQ","Example Co"," Annual Shareholders Meeting","2031-06-20T16:00:00.000Z","TAS",1.0,null,null],
                  ["ZZZQ","Example Co",null,"2031-05-20T20:20:00.000Z","TAS",0.5,0.55,10.0],
                  ["ZZZQ","Example Co","Q1 2031 Earnings Call","2031-02-18T21:20:00.000Z","TAS",0.4,0.38,-5.0]]}]}],"error":null}}"#;
        let ev = parse_earnings(j, "ZZZQ").unwrap();
        assert_eq!(ev.len(), 3);
        assert_eq!((ev[0].kind, ev[0].title.as_str()), (Kind::Company, "Annual Shareholders Meeting"));
        assert_eq!(ev[1].kind, Kind::Results);
        // 20:20 UTC on 20 May is 21 May in New Zealand.
        assert_eq!(ev[1].date, d("2031-05-21"));
        assert_eq!(ev[1].actual.as_deref(), Some("EPS 0.55 (+10%)"));
        assert_eq!(ev[1].forecast.as_deref(), Some("EPS 0.5"));
        assert_eq!(ev[2].actual.as_deref(), Some("EPS 0.38 (-5%)"));
        assert_eq!(ev[1].country, "US");
        assert!(parse_earnings(r#"{"finance":{"result":[]}}"#, "ZZZQ").unwrap().is_empty());
    }

    #[test]
    fn reads_summary() {
        let j = r#"{"quoteSummary":{"result":[{"calendarEvents":{"earnings":{"earningsDate":[{"raw":1952035200,"fmt":"2031-11-09"},{"raw":1952467200,"fmt":"2031-11-14"}],"earningsCallDate":[{"raw":1945000000}],"isEarningsDateEstimate":true,"earningsAverage":{"raw":0.61}},
          "exDividendDate":{"raw":1950000000},"dividendDate":{}},
          "earnings":{"earningsChart":{"quarterly":[{"date":"2Q2031","fiscalQuarter":"3Q2032","actual":{"raw":0.6},"estimate":{"raw":0.5},"surprisePct":"20.0","reportedDate":{"raw":1940000000}}]}},
          "secFilings":{"filings":[{"date":"2031-03-01","type":"10-K","title":"Annual"},{"date":"2031-02-01","type":"8-K","title":"Other"}]}}],"error":null}}"#;
        let ev = parse_summary(j, "ZZZQ.NZ").unwrap();
        assert_eq!(ev.len(), 5);
        assert_eq!(ev[0].title, "Results (expected)");
        assert!(!ev[0].confirmed);
        assert_eq!(ev[0].country, "NZ");
        assert_eq!(ev[0].forecast.as_deref(), Some("EPS 0.61"));
        assert_eq!((ev[1].kind, ev[1].at), (Kind::Results, Some(1945000000)));
        assert_eq!(ev[2].title, "Results 3Q2032");
        assert_eq!(ev[2].actual.as_deref(), Some("EPS 0.6 (+20%)"));
        assert_eq!(ev[3].kind, Kind::Dividend);
        assert_eq!((ev[4].title.as_str(), ev[4].kind), ("Annual report filed (10-K)", Kind::Company));
    }

    #[test]
    fn reads_dividends_and_splits() {
        let j = r#"{"chart":{"result":[{"meta":{"currency":"USD","symbol":"ZZZQ"},"events":{
          "dividends":{"1900000000":{"amount":0.125,"date":1900000000},"1890000000":{"amount":0.12,"date":1890000000}},
          "splits":{"1880000000":{"date":1880000000,"numerator":4.0,"denominator":1.0,"splitRatio":"4:1"}}}}],"error":null}}"#;
        let ev = parse_chart_events(j, "ZZZQ").unwrap();
        assert_eq!(ev.len(), 3);
        assert_eq!(ev[0].title, "Share split 4:1");
        assert_eq!(ev[1].actual.as_deref(), Some("0.12 USD"));
        assert_eq!(ev[2].actual.as_deref(), Some("0.125 USD"));
        assert!(parse_chart_events(r#"{"chart":{"result":[{"meta":{}}]}}"#, "ZZZQ").unwrap().is_empty());
    }

    #[test]
    fn query_names_the_symbol() {
        assert!(earnings_query("ZZZQ", 40).contains(r#"["ticker","ZZZQ"]"#));
    }
}

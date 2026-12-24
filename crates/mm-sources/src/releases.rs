//! Yahoo's economic calendar: releases in about 70 countries with the result, the figure before
//! it and, when that was changed later, what it was first published as. It reaches about five
//! weeks ahead and keeps only the latest result of each release. What to show of it, and how, is
//! in [`mm_core::releases`].

use crate::seen::{self, noted};
use crate::company::Session;
use crate::yahoo::HOSTS;
use crate::{Result, SourceError};
use chrono::{DateTime, NaiveDate};
use mm_core::releases::{countries, Release};
use serde_json::{json, Value};

/// Most rows in one answer.
const PAGE: usize = 250;
/// Stop here, whatever the answer says is left.
const MOST: usize = 5000;

/// The question for the releases from `from` up to (not including) `to`, UTC days.
pub fn query(from: NaiveDate, to: NaiveDate, offset: usize) -> String {
    let places: Vec<Value> = countries().iter().map(|c| json!({"operator": "eq", "operands": ["country_code", c]})).collect();
    json!({
        "entityIdType": "economic_event", "sortType": "ASC", "sortField": "startdatetime",
        "includeFields": ["econ_release", "country_code", "startdatetime", "period", "after_release_actual", "prior_release_actual", "originally_reported_actual"],
        "query": {"operator": "and", "operands": [
            {"operator": "gte", "operands": ["startdatetime", from.to_string()]},
            {"operator": "lt", "operands": ["startdatetime", to.to_string()]},
            {"operator": "or", "operands": places}
        ]},
        "offset": offset, "size": PAGE
    })
    .to_string()
}

/// Reads one answer: how many rows there are in all, how many this answer holds, and the ones
/// that could be read.
pub fn parse(text: &str) -> Result<(usize, usize, Vec<Release>)> {
    let v: Value = serde_json::from_str(text).map_err(|e| SourceError::Parse(e.to_string()))?;
    let result = &v["finance"]["result"][0];
    let doc = &result["documents"][0];
    let Some(rows) = doc["rows"].as_array() else {
        return Err(SourceError::Parse("no economic calendar in the answer".into()));
    };
    let cols: Vec<&str> = doc["columns"].as_array().map(|c| c.iter().map(|x| x["id"].as_str().unwrap_or("")).collect()).unwrap_or_default();
    let col = |name: &str| cols.iter().position(|c| *c == name);
    let (Some(name), Some(country), Some(when)) = (col("econ_release"), col("country_code"), col("startdatetime")) else {
        return Err(SourceError::Parse("the economic calendar has other columns now".into()));
    };
    // Figures come as text, but a number would do too.
    let text_of = |row: &Value, i: Option<usize>| -> Option<String> {
        let x = &row[i?];
        let s = x.as_str().map(|s| s.trim().to_string()).or_else(|| x.as_f64().map(|n| n.to_string()))?;
        Some(s).filter(|s| !s.is_empty())
    };
    let list = rows
        .iter()
        .filter_map(|r| {
            Some(Release {
                country: text_of(r, Some(country))?.to_uppercase(),
                name: text_of(r, Some(name))?,
                at: DateTime::parse_from_rfc3339(r[when].as_str()?).ok()?.timestamp(),
                period: text_of(r, col("period")),
                actual: text_of(r, col("after_release_actual")),
                previous: text_of(r, col("prior_release_actual")),
                first: text_of(r, col("originally_reported_actual")),
            })
        })
        .collect();
    let total = result["total"].as_u64().map_or(rows.len(), |n| n as usize);
    Ok((total, rows.len(), list))
}

impl Session {
    /// Every release from `from` up to (not including) `to`. An error when any page fails, so
    /// that a part is never taken for the whole.
    pub async fn releases(&self, from: NaiveDate, to: NaiveDate) -> Result<Vec<Release>> {
        noted(&seen::YAHOO_CALENDAR, async {
            let mut out = Vec::new();
            let mut offset = 0;
            loop {
                let r = self.post(&format!("{}/v1/finance/visualization?crumb={}&lang=en-US&region=US", HOSTS[0], self.enc()), query(from, to, offset)).await?;
                if !r.status().is_success() {
                    return Err(SourceError::Status { source_name: "Yahoo calendar", status: r.status().as_u16() });
                }
                let (total, got, list) = parse(&r.text().await?)?;
                out.extend(list);
                offset += got;
                if got == 0 || offset >= total.min(MOST) {
                    return Ok(out);
                }
            }
        })
        .await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn asks_for_the_listed_countries() {
        let q: Value = serde_json::from_str(&query("2031-01-10".parse().unwrap(), "2031-01-20".parse().unwrap(), 250)).unwrap();
        assert_eq!(q["offset"], 250);
        let ops = &q["query"]["operands"];
        assert_eq!(ops[0]["operands"][1], "2031-01-10");
        assert_eq!(ops[1]["operands"][1], "2031-01-20");
        assert_eq!(ops[2]["operands"].as_array().unwrap().len(), countries().len());
    }

    #[test]
    fn reads_releases() {
        // Made-up figures in the shape of the real answer.
        let j = r#"{"finance":{"result":[{"total":612,"documents":[{"columns":[{"id":"econ_release"},{"id":"country_code"},{"id":"startdatetime"},{"id":"period"},{"id":"after_release_actual"},{"id":"prior_release_actual"},{"id":"originally_reported_actual"}],
          "rows":[["CPI MM, SA *","US","2031-01-15T13:30:00.000Z","Dec","0.4","0.2","0.1"],
                  ["Initial Jobless Clm","US","2031-01-16T13:30:00.000Z",null,null,200,null],
                  ["No date","US",null,"Dec",null,null,null]]}]}],"error":null}}"#;
        let (total, got, list) = parse(j).unwrap();
        assert_eq!((total, got, list.len()), (612, 3, 2));
        assert_eq!(list[0], Release { country: "US".into(), name: "CPI MM, SA *".into(), at: 1_926_250_200, period: Some("Dec".into()), actual: Some("0.4".into()), previous: Some("0.2".into()), first: Some("0.1".into()) });
        assert_eq!((list[1].actual.as_deref(), list[1].previous.as_deref()), (None, Some("200")));
        // An error page is an error, not an empty calendar.
        assert!(parse(r#"{"finance":{"result":null,"error":{"code":"Unauthorized"}}}"#).is_err());
    }

    /// The real thing: `cargo test -p mm-sources -- --ignored yahoo_calendar --nocapture`.
    #[tokio::test]
    #[ignore]
    async fn live_yahoo_calendar() {
        let s = Session::connect(crate::company::cookie_client()).await.unwrap();
        let today = chrono::Utc::now().date_naive();
        let raw = s.releases(today - chrono::Duration::days(10), today + chrono::Duration::days(40)).await.unwrap();
        let ev = mm_core::releases::events(&raw);
        println!("{} rows, {} shown", raw.len(), ev.len());
        for e in &ev {
            println!("{} {:?} {} {} [{}] {:?} | {:?} {:?} was {:?}", e.date, e.at.is_some(), e.country, e.title, e.impact, e.period, e.actual, e.previous, e.revised);
        }
        assert!(ev.len() > 100);
    }
}

//! US company announcements from the SEC's EDGAR: the ticker → CIK list and each company's
//! filings list (form type, when it was accepted, and for 8-K reports the item codes that say
//! what was announced). EDGAR asks programs to name themselves in the User-Agent.

use crate::seen::{self, noted};
use crate::{Result, SourceError};
use chrono::NaiveDate;
use mm_core::accounts::{self, Fact};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

pub const TICKERS: &str = "https://www.sec.gov/files/company_tickers.json";

pub fn submissions_url(cik: u64) -> String {
    format!("https://data.sec.gov/submissions/CIK{cik:010}.json")
}

/// The larger US-listed companies' numbers, for when the SEC's full list can't be had (sec.gov
/// refuses programs that name no contact). A line each: ticker, number.
const KNOWN: &str = include_str!("sec_ciks.txt");

pub fn known_cik(symbol: &str) -> Option<u64> {
    KNOWN.lines().filter_map(|l| l.split_once(' ')).find(|(t, _)| *t == symbol).and_then(|(_, c)| c.trim().parse().ok())
}

/// A User-Agent EDGAR accepts: the app's name and, when set, a contact the person chose.
pub fn user_agent(contact: &str) -> String {
    let c = contact.trim();
    if c.is_empty() {
        "MarketMonitor desktop app".into()
    } else {
        format!("MarketMonitor desktop app {c}")
    }
}

/// What an 8-K item means, in plain words; None for items not worth measuring (exhibits...).
pub fn item_name(code: &str) -> Option<&'static str> {
    Some(match code {
        "1.01" => "Major agreement signed",
        "1.02" => "Major agreement ended",
        "1.03" => "Bankruptcy",
        "1.05" => "Cyber security incident",
        "2.01" => "Takeover or sale completed",
        "2.02" => "Results announced",
        "2.03" => "New debt",
        "2.05" => "Job cuts or closures",
        "2.06" => "Write-down",
        "3.01" => "Delisting warning",
        "3.02" => "Shares sold privately",
        "4.01" => "Auditor change",
        "4.02" => "Past accounts unreliable",
        "5.01" => "Change of control",
        "5.02" => "Directors or bosses change",
        "5.07" => "Shareholder vote results",
        "7.01" => "Other public announcement",
        "8.01" => "Other event",
        _ => return None,
    })
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Filing {
    pub form: String,
    /// YYYY-MM-DD.
    pub filed: String,
    /// When EDGAR accepted it (Unix seconds).
    pub at: i64,
    pub items: Vec<String>,
}

/// Reads company_tickers.json into ticker → CIK.
pub fn parse_tickers(json: &str) -> Result<HashMap<String, u64>> {
    let v: serde_json::Value = serde_json::from_str(json).map_err(|e| SourceError::Parse(format!("SEC tickers: {e}")))?;
    let obj = v.as_object().ok_or_else(|| SourceError::Parse("SEC tickers: not an object".into()))?;
    Ok(obj
        .values()
        .filter_map(|r| Some((r["ticker"].as_str()?.to_uppercase().replace('.', "-"), r["cik_str"].as_u64()?)))
        .collect())
}

/// Reads a company's recent filings, keeping 8-K reports (and their amendments' first filing).
pub fn parse_submissions(json: &str) -> Result<Vec<Filing>> {
    let v: serde_json::Value = serde_json::from_str(json).map_err(|e| SourceError::Parse(format!("SEC filings: {e}")))?;
    let r = &v["filings"]["recent"];
    let col = |k: &str| r[k].as_array().cloned().unwrap_or_default();
    let (form, filed, acc, items) = (col("form"), col("filingDate"), col("acceptanceDateTime"), col("items"));
    let mut out = Vec::new();
    for (i, f) in form.iter().enumerate() {
        let f = f.as_str().unwrap_or("");
        if f != "8-K" {
            continue;
        }
        let at = acc.get(i).and_then(|x| x.as_str()).and_then(|s| chrono::DateTime::parse_from_rfc3339(s).ok()).map(|t| t.timestamp());
        let Some(at) = at else { continue };
        out.push(Filing {
            form: f.into(),
            filed: filed.get(i).and_then(|x| x.as_str()).unwrap_or("").into(),
            at,
            items: items.get(i).and_then(|x| x.as_str()).unwrap_or("").split(',').map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect(),
        });
    }
    Ok(out)
}

pub fn facts_url(cik: u64) -> String {
    format!("https://data.sec.gov/api/xbrl/companyfacts/CIK{cik:010}.json")
}

/// Reads everything a company has reported in tagged form: its name and the figures the
/// accounts page uses, one entry for each filing a figure appears in.
pub fn parse_facts(json: &str) -> Result<(String, Vec<Fact>)> {
    let v: serde_json::Value = serde_json::from_str(json).map_err(|e| SourceError::Parse(format!("SEC accounts: {e}")))?;
    let books = v["facts"].as_object().ok_or_else(|| SourceError::Parse("SEC accounts: no figures".into()))?;
    let day = |x: &serde_json::Value| x.as_str().and_then(|s| NaiveDate::parse_from_str(s, "%Y-%m-%d").ok());
    let mut out = Vec::new();
    for (tag, t) in books.values().filter_map(|b| b.as_object()).flatten().filter(|(k, _)| accounts::wanted(k)) {
        for (unit, list) in t["units"].as_object().into_iter().flatten() {
            for x in list.as_array().into_iter().flatten() {
                let (Some(end), Some(val), Some(filed)) = (day(&x["end"]), x["val"].as_f64(), day(&x["filed"])) else { continue };
                out.push(Fact { tag: tag.clone(), unit: unit.clone(), start: day(&x["start"]), end, val, form: x["form"].as_str().unwrap_or("").into(), filed });
            }
        }
    }
    Ok((v["entityName"].as_str().unwrap_or("").to_string(), out))
}

pub async fn fetch_facts(client: &reqwest::Client, ua: &str, cik: u64) -> Result<(String, Vec<Fact>)> {
    noted(&seen::SEC, async {
        parse_facts(&get(client, ua, &facts_url(cik)).await?)
    })
    .await
}

/// Any page or file on sec.gov. Annual reports run to tens of megabytes, so it gets longer.
pub(crate) async fn get(client: &reqwest::Client, ua: &str, url: &str) -> Result<String> {
    let r = client.get(url).header("User-Agent", ua).timeout(std::time::Duration::from_secs(120)).send().await?;
    if !r.status().is_success() {
        return Err(SourceError::Status { source_name: "SEC", status: r.status().as_u16() });
    }
    Ok(r.text().await?)
}

pub async fn fetch_tickers(client: &reqwest::Client, ua: &str) -> Result<HashMap<String, u64>> {
    noted(&seen::SEC, async {
        let r = client.get(TICKERS).header("User-Agent", ua).send().await?;
        if !r.status().is_success() {
            return Err(SourceError::Status { source_name: "SEC", status: r.status().as_u16() });
        }
        parse_tickers(&r.text().await?)
    })
    .await
}

pub async fn fetch_filings(client: &reqwest::Client, ua: &str, cik: u64) -> Result<Vec<Filing>> {
    noted(&seen::SEC, async {
        let r = client.get(submissions_url(cik)).header("User-Agent", ua).send().await?;
        if !r.status().is_success() {
            return Err(SourceError::Status { source_name: "SEC", status: r.status().as_u16() });
        }
        parse_submissions(&r.text().await?)
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tickers() {
        let m = parse_tickers(r#"{"0":{"cik_str":1234567,"ticker":"ZZZQ","title":"Zedcorp"},"1":{"cik_str":7654321,"ticker":"ZZW.B","title":"Demo Widgets"}}"#).unwrap();
        assert_eq!(m["ZZZQ"], 1234567);
        assert_eq!(m["ZZW-B"], 7654321);
        assert_eq!(submissions_url(1234567), "https://data.sec.gov/submissions/CIK0001234567.json");
    }

    #[test]
    fn known_companies() {
        assert_eq!(known_cik("MSFT"), Some(789019));
        assert_eq!(known_cik("NOTATICKER"), None);
        assert!(KNOWN.lines().all(|l| l.split_once(' ').is_some_and(|(t, c)| !t.is_empty() && c.parse::<u64>().is_ok())));
    }

    #[test]
    fn accounts() {
        let j = r#"{"cik":1,"entityName":"Zedcorp","facts":{"us-gaap":{
            "Revenues":{"units":{"USD":[{"start":"2030-01-01","end":"2030-12-31","val":120,"form":"10-K","filed":"2031-02-20"},{"end":"bad","val":1}]}},
            "SomethingElse":{"units":{"USD":[{"end":"2030-12-31","val":5,"form":"10-K","filed":"2031-02-20"}]}}},
            "dei":{"EntityNumberOfEmployees":{"units":{"employee":[{"end":"2030-12-31","val":40,"form":"10-K","filed":"2031-02-20"}]}}}}}"#;
        let (name, f) = parse_facts(j).unwrap();
        assert_eq!((name.as_str(), f.len()), ("Zedcorp", 2));
        assert!(f.iter().any(|x| x.tag == "Revenues" && x.val == 120.0 && x.start.is_some()));
        assert!(parse_facts("{}").is_err());
    }

    #[test]
    fn filings() {
        let j = r#"{"cik":"1234567","filings":{"recent":{
            "form":["8-K","10-Q","8-K","4"],
            "filingDate":["2026-02-05","2026-02-01","2026-01-10","2026-01-09"],
            "acceptanceDateTime":["2026-02-05T21:05:11.000Z","2026-02-01T12:00:00.000Z","2026-01-10T13:30:00.000Z","2026-01-09T20:00:00.000Z"],
            "items":["2.02,9.01","","5.02","" ]}}}"#;
        let f = parse_submissions(j).unwrap();
        assert_eq!(f.len(), 2);
        assert_eq!(f[0].items, ["2.02", "9.01"]);
        assert_eq!(f[1].filed, "2026-01-10");
        assert_eq!(item_name("5.02"), Some("Directors or bosses change"));
        assert_eq!(item_name("9.01"), None);
        assert_eq!(user_agent(""), "MarketMonitor desktop app");
    }
}

//! Worldmodel, the owner's economy and commodity app on this PC or the home network: its app API
//! (port 8000, no key) gives monthly and quarterly figures by country from the OECD, BIS, IMF and
//! FRED, so the Economy page does not depend on FRED's web site.

use crate::seen::{self, noted};
use crate::{Result, SourceError};
use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;

pub const DEFAULT_URL: &str = "http://127.0.0.1:8000";

/// Only this PC or the home network.
pub fn base_ok(base: &str) -> bool {
    crate::newsdesk::base_ok(base)
}

fn id_ok(s: &str) -> bool {
    !s.is_empty() && s.len() <= 40 && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
}

/// Several figures for several places in one call.
pub fn series_many_url(base: &str, indicators: &[&str], entities: &[&str], start: i32) -> Option<String> {
    if !base_ok(base) || indicators.is_empty() || entities.is_empty() || !indicators.iter().chain(entities).all(|x| id_ok(x)) {
        return None;
    }
    Some(format!("{}/api/v1/series-many?indicators={}&entities={}&start={start}", base.trim_end_matches('/'), indicators.join(","), entities.join(",")))
}

/// (indicator, entity) -> dated values, oldest first. Only published figures: the source's own
/// projections (status P) and Worldmodel's estimates (status I) are left out.
pub type Figures = BTreeMap<(String, String), Vec<(NaiveDate, f64)>>;

/// Reads `{"indicator": [{"entity_id", "period_start", "value", "status"}, ...], ...}`.
pub fn parse_series_many(body: &str) -> Result<Figures> {
    let v: Value = serde_json::from_str(body).map_err(|e| SourceError::Parse(e.to_string()))?;
    let Some(obj) = v.as_object() else {
        return Err(SourceError::Parse("not a Worldmodel answer".into()));
    };
    let mut out = Figures::new();
    for (ind, rows) in obj {
        for r in rows.as_array().into_iter().flatten() {
            if matches!(r["status"].as_str(), Some("P" | "I")) {
                continue;
            }
            let (Some(e), Some(d), Some(x)) = (r["entity_id"].as_str(), r["period_start"].as_str(), r["value"].as_f64()) else { continue };
            let Ok(d) = NaiveDate::parse_from_str(d.get(..10).unwrap_or(d), "%Y-%m-%d") else { continue };
            if x.is_finite() {
                out.entry((ind.clone(), e.to_string())).or_default().push((d, x));
            }
        }
    }
    for s in out.values_mut() {
        s.sort_by_key(|x| x.0);
        s.dedup_by_key(|x| x.0);
    }
    Ok(out)
}

pub async fn series_many(client: &reqwest::Client, base: &str, indicators: &[&str], entities: &[&str], start: i32) -> Result<Figures> {
    noted(&seen::WORLDMODEL, async {
        let u = series_many_url(base, indicators, entities, start).ok_or_else(|| SourceError::BadSymbol("worldmodel address".into()))?;
        let r = client.get(u).timeout(std::time::Duration::from_secs(60)).send().await?;
        if !r.status().is_success() {
            return Err(SourceError::Status { source_name: "Worldmodel", status: r.status().as_u16() });
        }
        parse_series_many(&r.text().await?)
    })
    .await
}

/// A release on Worldmodel's calendar, with what it expects.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Expected {
    /// Worldmodel's place id: "NZL", "eu".
    pub country: String,
    pub title: String,
    /// The figure it is about ("GDP growth on the quarter"), or empty.
    pub what: String,
    /// The New Zealand date.
    pub date: NaiveDate,
    /// The date is a guess from the usual timing.
    pub estimated: bool,
    pub before: Option<String>,
    /// None where it only assumes no change.
    pub value: Option<String>,
    /// How far off this forecast has been on average.
    pub miss: Option<String>,
}

pub fn expected_url(base: &str, places: &[&str]) -> Option<String> {
    if !base_ok(base) || places.is_empty() || !places.iter().all(|x| id_ok(x)) {
        return None;
    }
    Some(format!("{}/api/v1/outlook/calendar?countries={}&days_back=0&days_ahead=60", base.trim_end_matches('/'), places.join(",")))
}

/// Reads `{"items": [{"country", "title", "nz_date", "estimated", "figure": {...},
/// "worldmodel_forecast", "worldmodel_track_record"}, ...]}`.
pub fn parse_expected(body: &str) -> Result<Vec<Expected>> {
    let v: Value = serde_json::from_str(body).map_err(|e| SourceError::Parse(e.to_string()))?;
    let items = v["items"].as_array().ok_or_else(|| SourceError::Parse("not a Worldmodel calendar".into()))?;
    let read = |r: &Value| {
        let date = r["nz_date"].as_str().or(r["date"].as_str())?;
        // Releases without a headline figure have nothing to expect.
        let f = r.get("figure").filter(|f| f.is_object())?;
        let unit = if f["unit"].as_str().is_some_and(|u| u.starts_with('%') || u == "percent") { "%" } else { "" };
        let digits = f["decimals"].as_u64().unwrap_or(1).min(2) as usize;
        let show = |x: &Value| x.as_f64().filter(|x| x.is_finite()).map(|x| format!("{x:.digits$}{unit}"));
        // For rate decisions Worldmodel only assumes no change: not a forecast worth showing.
        let assumed = r["kind"].as_str() == Some("rates");
        Some(Expected {
            country: r["country"].as_str()?.into(),
            title: r["title"].as_str()?.into(),
            what: f["label"].as_str().filter(|_| !assumed).unwrap_or_default().into(),
            date: NaiveDate::parse_from_str(date.get(..10)?, "%Y-%m-%d").ok()?,
            estimated: r["estimated"].as_bool().unwrap_or(false),
            before: show(&f["before"]["value"]),
            value: if assumed { None } else { show(&r["worldmodel_forecast"]) },
            miss: r["worldmodel_track_record"]["mean_miss"].as_f64().map(|x| format!("{x:.1}")),
        })
    };
    Ok(items.iter().filter_map(read).collect())
}

pub async fn expected(client: &reqwest::Client, base: &str, places: &[&str]) -> Result<Vec<Expected>> {
    noted(&seen::WORLDMODEL, async {
        let u = expected_url(base, places).ok_or_else(|| SourceError::BadSymbol("worldmodel address".into()))?;
        let r = client.get(u).timeout(std::time::Duration::from_secs(60)).send().await?;
        if !r.status().is_success() {
            return Err(SourceError::Status { source_name: "Worldmodel", status: r.status().as_u16() });
        }
        parse_expected(&r.text().await?)
    })
    .await
}

/// Every central bank Worldmodel follows (BIS monthly rates).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct WorldBanks {
    pub banks: Vec<WorldBank>,
    /// How many of them cut and raised in each month: ("2031-05", cut, raised).
    pub moves: Vec<(String, u32, u32)>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WorldBank {
    /// Worldmodel's place id: "NZL", "eu".
    pub place: String,
    pub name: String,
    pub rate: f64,
    /// "2031-05"
    pub month: String,
    pub moved: Option<String>,
    pub moved_by: Option<f64>,
    pub year_change: Option<f64>,
}

/// Reads `{"banks": [{"entity_id", "name", "rate", "month", "last_move": {"month", "change"},
/// "year_change"}, ...], "moves": [["2031-05", 1, 2], ...]}`.
pub fn parse_central_banks(body: &str) -> Result<WorldBanks> {
    let v: Value = serde_json::from_str(body).map_err(|e| SourceError::Parse(e.to_string()))?;
    let list = |k: &str| v[k].as_array().ok_or_else(|| SourceError::Parse("not Worldmodel's central banks".into()));
    let bank = |b: &Value| {
        Some(WorldBank {
            place: b["entity_id"].as_str()?.into(),
            name: b["name"].as_str()?.into(),
            rate: b["rate"].as_f64()?,
            month: b["month"].as_str()?.into(),
            moved: b["last_move"]["month"].as_str().map(Into::into),
            moved_by: b["last_move"]["change"].as_f64(),
            year_change: b["year_change"].as_f64(),
        })
    };
    let count = |x: &Value| x.as_u64().map(|n| n as u32);
    Ok(WorldBanks {
        banks: list("banks")?.iter().filter_map(bank).collect(),
        moves: list("moves")?.iter().filter_map(|m| Some((m[0].as_str()?.to_string(), count(&m[1])?, count(&m[2])?))).collect(),
    })
}

pub async fn central_banks(client: &reqwest::Client, base: &str) -> Result<WorldBanks> {
    noted(&seen::WORLDMODEL, async {
        if !base_ok(base) {
            return Err(SourceError::BadSymbol("worldmodel address".into()));
        }
        let r = client.get(format!("{}/api/v1/economy/central-banks", base.trim_end_matches('/'))).timeout(std::time::Duration::from_secs(60)).send().await?;
        if !r.status().is_success() {
            return Err(SourceError::Status { source_name: "Worldmodel", status: r.status().as_u16() });
        }
        parse_central_banks(&r.text().await?)
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_central_banks() {
        let j = r#"{"banks":[
            {"entity_id":"AAA","name":"Alpha","rate":3.5,"month":"2031-05","last_move":{"month":"2031-04","change":-0.25},"year_change":-1.0,"inflation":2.0,"real_rate":1.5,"next":null},
            {"entity_id":"BBB","name":"Beta","rate":0.1,"month":"2031-05","last_move":null,"year_change":null},
            {"entity_id":"CCC","name":"No rate"}],"moves":[["2031-04",1,0],["2031-05",0,2]]}"#;
        let x = parse_central_banks(j).unwrap();
        assert_eq!(x.banks.len(), 2);
        assert_eq!((x.banks[0].moved.as_deref(), x.banks[0].moved_by), (Some("2031-04"), Some(-0.25)));
        assert_eq!((x.banks[1].moved.as_deref(), x.banks[1].year_change), (None, None));
        assert_eq!(x.moves[1], ("2031-05".to_string(), 0, 2));
        assert!(parse_central_banks("{}").is_err());
    }

    #[test]
    fn reads_the_calendar() {
        let j = r#"{"items":[
            {"country":"AAA","title":"Price index","date":"2031-01-20","nz_date":"2031-01-21","kind":"prices","estimated":true,
             "worldmodel_forecast":2.24,"worldmodel_track_record":{"mean_miss":0.417},
             "figure":{"label":"Inflation","unit":"%","decimals":1,"before":{"value":2.1}}},
            {"country":"AAA","title":"Rate decision","date":"2031-02-10","kind":"rates","worldmodel_forecast":2.75,
             "figure":{"label":"Policy rate","unit":"percent","decimals":2,"before":{"value":2.75}}},
            {"country":"AAA","title":"Building approvals","date":"2031-02-11","kind":"building","worldmodel_forecast":null},
            {"country":"AAA","title":"No date","figure":{"label":"Growth"}}]}"#;
        let x = parse_expected(j).unwrap();
        assert_eq!(x.len(), 2);
        assert_eq!((x[0].what.as_str(), x[0].value.as_deref(), x[0].before.as_deref(), x[0].miss.as_deref()), ("Inflation", Some("2.2%"), Some("2.1%"), Some("0.4")));
        assert_eq!(x[0].date, NaiveDate::from_ymd_opt(2031, 1, 21).unwrap());
        assert!(x[0].estimated);
        assert_eq!((x[1].value.as_deref(), x[1].before.as_deref(), x[1].what.as_str()), (None, Some("2.75%"), ""));
        assert!(parse_expected("[]").is_err());
        assert!(expected_url("https://example.com", &["NZL"]).is_none());
    }

    #[test]
    fn urls() {
        assert_eq!(
            series_many_url("http://127.0.0.1:8000/", &["m_cpi_yoy", "m_rate_3m"], &["NZL", "eu"], 1990).unwrap(),
            "http://127.0.0.1:8000/api/v1/series-many?indicators=m_cpi_yoy,m_rate_3m&entities=NZL,eu&start=1990"
        );
        assert!(series_many_url("https://example.com", &["x"], &["NZL"], 1990).is_none());
        assert!(series_many_url(DEFAULT_URL, &["x&y=1"], &["NZL"], 1990).is_none());
    }

    #[test]
    fn reads_figures() {
        let j = r#"{"zz_rate":[
            {"entity_id":"AAA","period":"2031-02","period_start":"2031-02-01","value":2.5,"status":"E"},
            {"entity_id":"AAA","period":"2031-01","period_start":"2031-01-01","value":2.0,"status":"E"},
            {"entity_id":"AAA","period":"2031-03","period_start":"2031-03-01","value":9.0,"status":"P"},
            {"entity_id":"BBB","period":"2031-Q1","period_start":"2031-01-01T00:00:00","value":1.0,"status":null}],
          "zz_empty":[]}"#;
        let f = parse_series_many(j).unwrap();
        let a = &f[&("zz_rate".to_string(), "AAA".to_string())];
        assert_eq!(a.len(), 2);
        assert_eq!(a[0].1, 2.0);
        assert_eq!(f[&("zz_rate".to_string(), "BBB".to_string())][0].1, 1.0);
        assert!(parse_series_many("[]").is_err());
    }
}

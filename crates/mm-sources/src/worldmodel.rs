//! Worldmodel, the owner's economy and commodity app on this PC or the home network: its app API
//! (port 8000, no key) gives monthly and quarterly figures by country from the OECD, BIS, IMF and
//! FRED, so the Economy page does not depend on FRED's web site.

use crate::{Result, SourceError};
use chrono::NaiveDate;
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
    let u = series_many_url(base, indicators, entities, start).ok_or_else(|| SourceError::BadSymbol("worldmodel address".into()))?;
    let r = client.get(u).timeout(std::time::Duration::from_secs(60)).send().await?;
    if !r.status().is_success() {
        return Err(SourceError::Status { source_name: "Worldmodel", status: r.status().as_u16() });
    }
    parse_series_many(&r.text().await?)
}

#[cfg(test)]
mod tests {
    use super::*;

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

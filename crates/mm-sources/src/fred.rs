//! FRED (St. Louis Fed): free CSV downloads of economic series, no key needed. Most non-US
//! series there are copies of OECD, BIS and IMF figures.

use crate::seen::{self, noted};
use crate::{Result, SourceError};
use chrono::NaiveDate;

/// The CSV address for one series. Codes are letters and digits only.
pub fn csv_url(series: &str) -> Option<String> {
    if series.is_empty() || series.len() > 40 || !series.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
        return None;
    }
    Some(format!("https://fred.stlouisfed.org/graph/fredgraph.csv?id={}", series.to_ascii_uppercase()))
}

/// Reads FRED's CSV: a header line ("observation_date,CODE" or "DATE,CODE") then
/// "YYYY-MM-DD,value" lines. Missing values (".") are skipped.
pub fn parse_csv(text: &str) -> Result<Vec<(NaiveDate, f64)>> {
    let mut lines = text.lines();
    let head = lines.next().unwrap_or("").trim_start_matches('\u{feff}').to_ascii_lowercase();
    if !(head.starts_with("observation_date,") || head.starts_with("date,")) {
        return Err(SourceError::Parse("not a FRED series".into()));
    }
    let mut out = vec![];
    for l in lines {
        let mut parts = l.split(',');
        let (Some(d), Some(v)) = (parts.next(), parts.next()) else { continue };
        let (Ok(d), Ok(v)) = (NaiveDate::parse_from_str(d.trim(), "%Y-%m-%d"), v.trim().parse::<f64>()) else { continue };
        if v.is_finite() {
            out.push((d, v));
        }
    }
    out.sort_by_key(|x| x.0);
    out.dedup_by_key(|x| x.0);
    Ok(out)
}

/// The official API address (needs a free key from fredaccount.stlouisfed.org). FRED's web
/// site turns away programs that download the CSV directly; the API does not.
pub fn api_url(series: &str, key: &str) -> Option<String> {
    csv_url(series)?;
    if key.len() != 32 || !key.chars().all(|c| c.is_ascii_alphanumeric()) {
        return None;
    }
    Some(format!("https://api.stlouisfed.org/fred/series/observations?series_id={}&api_key={key}&file_type=json", series.to_ascii_uppercase()))
}

/// Reads the API's answer: `{"observations":[{"date":"YYYY-MM-DD","value":"1.5"},...]}`.
pub fn parse_api(text: &str) -> Result<Vec<(NaiveDate, f64)>> {
    let v: serde_json::Value = serde_json::from_str(text).map_err(|e| SourceError::Parse(e.to_string()))?;
    if let Some(msg) = v["error_message"].as_str() {
        return Err(SourceError::Parse(format!("FRED: {msg}")));
    }
    let Some(obs) = v["observations"].as_array() else {
        return Err(SourceError::Parse("not a FRED answer".into()));
    };
    let mut out: Vec<(NaiveDate, f64)> = obs
        .iter()
        .filter_map(|o| {
            let d = NaiveDate::parse_from_str(o["date"].as_str()?, "%Y-%m-%d").ok()?;
            let x = o["value"].as_str()?.trim().parse::<f64>().ok().filter(|x| x.is_finite())?;
            Some((d, x))
        })
        .collect();
    out.sort_by_key(|x| x.0);
    out.dedup_by_key(|x| x.0);
    Ok(out)
}

/// Downloads a series: through the API when a key is set, else the CSV.
pub async fn fetch(client: &reqwest::Client, series: &str, key: Option<&str>) -> Result<Vec<(NaiveDate, f64)>> {
    noted(&seen::FRED, async {
        if let Some(k) = key.map(str::trim).filter(|k| !k.is_empty()) {
            let url = api_url(series, k).ok_or_else(|| SourceError::Parse("the FRED API key should be 32 letters and digits".into()))?;
            let r = client.get(url).timeout(std::time::Duration::from_secs(30)).send().await?;
            let status = r.status().as_u16();
            let text = r.text().await?;
            let s = parse_api(&text).map_err(|e| if (200..300).contains(&status) { e } else { SourceError::Status { source_name: "FRED API", status } })?;
            if s.is_empty() {
                return Err(SourceError::NoData(series.into()));
            }
            return Ok(s);
        }
        let url = csv_url(series).ok_or_else(|| SourceError::BadSymbol(series.into()))?;
        let r = client.get(url).timeout(std::time::Duration::from_secs(30)).send().await?;
        if !r.status().is_success() {
            return Err(SourceError::Status { source_name: "FRED", status: r.status().as_u16() });
        }
        let s = parse_csv(&r.text().await?)?;
        if s.is_empty() {
            return Err(SourceError::NoData(series.into()));
        }
        Ok(s)
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn urls() {
        assert_eq!(csv_url("zzzq01").unwrap(), "https://fred.stlouisfed.org/graph/fredgraph.csv?id=ZZZQ01");
        assert!(csv_url("../x").is_none());
        assert!(csv_url("").is_none());
        let k = "a".repeat(32);
        assert!(api_url("unrate", &k).unwrap().contains("series_id=UNRATE&api_key=aaaa"));
        assert!(api_url("UNRATE", "short").is_none());
        assert!(api_url("UNRATE", &format!("{}&", "a".repeat(31))).is_none());
    }

    #[test]
    fn reads_api() {
        let j = r#"{"observations":[{"date":"2031-02-01","value":"4.5"},{"date":"2031-01-01","value":"4.2"},{"date":"2031-03-01","value":"."}]}"#;
        assert_eq!(parse_api(j).unwrap().len(), 2);
        assert_eq!(parse_api(j).unwrap()[0].1, 4.2);
        assert!(parse_api(r#"{"error_code":400,"error_message":"Bad Request.  The value for variable api_key is not registered."}"#).unwrap_err().to_string().contains("not registered"));
    }

    #[test]
    fn reads_csv() {
        let t = "observation_date,ZZZQ\n2031-01-01,1.5\n2031-02-01,.\n2031-03-01,2\nbad line\n";
        let s = parse_csv(t).unwrap();
        assert_eq!(s.len(), 2);
        assert_eq!(s[1], (NaiveDate::from_ymd_opt(2031, 3, 1).unwrap(), 2.0));
        assert!(parse_csv("<html>Access Denied</html>").is_err());
        assert_eq!(parse_csv("DATE,ZZZQ\n2031-01-01,3\n").unwrap().len(), 1);
    }
}

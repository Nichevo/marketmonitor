//! FRED (St. Louis Fed): free CSV downloads of economic series, no key needed. Most non-US
//! series there are copies of OECD, BIS and IMF figures.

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

pub async fn fetch(client: &reqwest::Client, series: &str) -> Result<Vec<(NaiveDate, f64)>> {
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
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn urls() {
        assert_eq!(csv_url("zzzq01").unwrap(), "https://fred.stlouisfed.org/graph/fredgraph.csv?id=ZZZQ01");
        assert!(csv_url("../x").is_none());
        assert!(csv_url("").is_none());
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

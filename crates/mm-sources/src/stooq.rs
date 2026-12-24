//! Stooq's free daily price CSV, a fallback for US shares when Yahoo refuses.

use crate::seen::{self, noted};
use crate::{Result, SourceError};
use mm_core::Bar;

pub fn daily_url(us_symbol: &str) -> Option<String> {
    let s = us_symbol.trim().to_lowercase();
    if s.is_empty() || s.len() > 10 || !s.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') {
        return None;
    }
    Some(format!("https://stooq.com/q/d/l/?s={s}.us&i=d"))
}

/// Reads `Date,Open,High,Low,Close,Volume` rows into daily bars at midnight UTC.
pub fn parse_daily(csv: &str) -> Result<Vec<Bar>> {
    let mut lines = csv.lines();
    let head = lines.next().unwrap_or_default();
    if !head.to_lowercase().starts_with("date,") {
        return Err(SourceError::Parse("not a Stooq CSV".into()));
    }
    let mut out = Vec::new();
    for line in lines {
        let f: Vec<&str> = line.split(',').collect();
        if f.len() < 5 {
            continue;
        }
        let d: Vec<i64> = f[0].split('-').filter_map(|x| x.parse().ok()).collect();
        if d.len() != 3 {
            continue;
        }
        let num = |i: usize| f.get(i).and_then(|x| x.parse::<f64>().ok());
        let (Some(o), Some(h), Some(l), Some(c)) = (num(1), num(2), num(3), num(4)) else { continue };
        out.push(Bar { t: days_from_civil(d[0], d[1], d[2]) * 86400, o, h, l, c, v: num(5).unwrap_or(0.0) });
    }
    Ok(out)
}

/// Days since 1970-01-01 for a calendar date (Howard Hinnant's algorithm).
fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let doy = (153 * (m + if m > 2 { -3 } else { 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146097 + doe - 719468
}

/// Years of daily prices. An answer without any means it doesn't know the share.
pub async fn fetch_daily(client: &reqwest::Client, symbol: &str) -> Result<Vec<Bar>> {
    noted(&seen::STOOQ, async {
        let url = daily_url(symbol).ok_or_else(|| SourceError::BadSymbol(symbol.into()))?;
        let r = client.get(url).send().await?;
        if !r.status().is_success() {
            return Err(SourceError::Status { source_name: "Stooq", status: r.status().as_u16() });
        }
        let text = r.text().await?;
        if text.trim_start().starts_with("No data") {
            return Err(SourceError::NoData(symbol.into()));
        }
        parse_daily(&text)
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_rows() {
        let csv = "Date,Open,High,Low,Close,Volume\n2026-12-18,10,12,9,11,1000\n2026-12-19,11,13,10,12.5,\nbad\n";
        let b = parse_daily(csv).unwrap();
        assert_eq!(b.len(), 2);
        assert_eq!(b[0].t, 1_797_552_000);
        assert_eq!(b[1].c, 12.5);
        assert_eq!(b[1].v, 0.0);
        assert!(parse_daily("No data").is_err());
    }

    #[test]
    fn url() {
        assert_eq!(daily_url("AAPL").unwrap(), "https://stooq.com/q/d/l/?s=aapl.us&i=d");
        assert!(daily_url("a/b").is_none());
    }
}

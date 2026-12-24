//! Short selling in Australia. ASIC, the companies regulator, publishes one table for each trading
//! day about four working days later: every share with any of it sold short, how many, and how
//! many there are. A small list says which days are out.

use crate::seen::{self, noted};
use crate::{Result, SourceError};
use chrono::NaiveDate;
use mm_core::shorts::Short;
use std::collections::BTreeMap;

const PLACE: &str = "https://download.asic.gov.au/short-selling";

fn day_number(d: NaiveDate) -> i64 {
    d.signed_duration_since(NaiveDate::default()).num_days()
}

/// Where a day's table is. A corrected one gets the next version ("002").
fn url(day: i64, version: &str) -> String {
    let d = NaiveDate::default() + chrono::Duration::days(day);
    format!("{PLACE}/RR{}-{version}-SSDailyAggShortPos.csv", d.format("%Y%m%d"))
}

/// The days that are out, each with its newest version.
pub fn parse_list(json: &str) -> Result<BTreeMap<i64, String>> {
    let bad = || SourceError::Parse("ASIC's list of days".into());
    let v: serde_json::Value = serde_json::from_str(json.trim_start_matches('\u{feff}')).map_err(|_| bad())?;
    let word = |x: &serde_json::Value| x.as_str().map(str::to_string).unwrap_or_else(|| x.to_string());
    let mut out: BTreeMap<i64, String> = BTreeMap::new();
    for x in v.as_array().ok_or_else(bad)? {
        let date: String = word(&x["date"]).chars().filter(char::is_ascii_digit).collect();
        let Ok(d) = NaiveDate::parse_from_str(&date, "%Y%m%d") else { continue };
        let digits: String = word(&x["version"]).chars().filter(char::is_ascii_digit).collect();
        let version = format!("{:0>3}", if digits.is_empty() { "1" } else { &digits });
        let kept = out.entry(day_number(d)).or_default();
        if *kept < version {
            *kept = version;
        }
    }
    if out.is_empty() { Err(bad()) } else { Ok(out) }
}

/// Text from a file that may be UTF-16, as these tables were for years.
fn decode(bytes: &[u8]) -> String {
    let wide = |big: bool, b: &[u8]| {
        let units: Vec<u16> = b.chunks_exact(2).map(|p| if big { u16::from_be_bytes([p[0], p[1]]) } else { u16::from_le_bytes([p[0], p[1]]) }).collect();
        String::from_utf16_lossy(&units)
    };
    match bytes {
        [0xff, 0xfe, rest @ ..] => wide(false, rest),
        [0xfe, 0xff, rest @ ..] => wide(true, rest),
        [_, 0, _, 0, ..] => wide(false, bytes),
        _ => String::from_utf8_lossy(bytes).trim_start_matches('\u{feff}').to_string(),
    }
}

/// One line of a table, with commas inside quotes left alone.
fn cells(line: &str, by: char) -> Vec<String> {
    let (mut out, mut quoted) = (vec![String::new()], false);
    for c in line.chars() {
        match c {
            '"' => quoted = !quoted,
            c if c == by && !quoted => out.push(String::new()),
            c => out.last_mut().unwrap().push(c),
        }
    }
    out.iter().map(|c| c.trim().to_string()).collect()
}

/// "WIDGETS GROUP LIMITED ORDINARY" as one would write it.
fn tidy(name: &str) -> String {
    let name = name.split_whitespace().collect::<Vec<_>>().join(" ");
    let name = [" ORDINARY FULLY PAID", " ORDINARY", " FPO"].iter().find_map(|e| name.strip_suffix(e)).unwrap_or(&name);
    name.split(' ')
        .map(|w| match w {
            "LIMITED" | "LTD" => "Ltd".to_string(),
            "LTD." => "Ltd.".to_string(),
            // Initials stay as they are.
            w if w.chars().count() <= 3 && !["THE", "AND", "OF", "FOR", "OIL", "BAY", "NEW"].contains(&w) => w.to_string(),
            w => w.chars().enumerate().map(|(i, c)| if i == 0 { c } else { c.to_ascii_lowercase() }).collect(),
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// A day's table. The columns are found by their headings.
pub fn parse_day(bytes: &[u8]) -> Result<Vec<Short>> {
    let text = decode(bytes);
    let mut lines = text.lines();
    let bad = || SourceError::Parse("ASIC's table of short positions".into());
    let head = lines.by_ref().find(|l| l.to_lowercase().contains("product code")).ok_or_else(bad)?;
    let by = if head.contains('\t') { '\t' } else { ',' };
    let heads: Vec<String> = cells(head, by).iter().map(|h| h.to_lowercase()).collect();
    let find = |is: &dyn Fn(&str) -> bool| heads.iter().position(|h| is(h));
    let code = find(&|h| h.contains("product code")).ok_or_else(bad)?;
    let name = find(&|h| h.starts_with("product") && !h.contains("code"));
    let sold = find(&|h| h.contains("short position") && !h.contains('%')).ok_or_else(bad)?;
    let issued = find(&|h| h.contains("issue") && !h.contains('%')).ok_or_else(bad)?;
    let rows: Vec<Short> = lines
        .filter_map(|l| {
            let c = cells(l, by);
            let number = |i: usize| c.get(i)?.replace(',', "").parse::<f64>().ok().filter(|x| x.is_finite() && *x >= 0.0);
            let id = c.get(code).filter(|s| (1..=8).contains(&s.len()) && s.chars().all(|x| x.is_ascii_alphanumeric()))?;
            let (sold, issued) = (number(sold)?, number(issued).filter(|n| *n > 0.0)?);
            // Worked out here: the table's own column comes in more than one form.
            let pct = sold / issued * 100.0;
            (pct <= 100.0).then(|| Short { symbol: format!("{}.AX", id.to_uppercase()), name: name.and_then(|n| c.get(n)).map(|n| tidy(n)).unwrap_or_default(), sold, issued, pct })
        })
        .collect();
    if rows.is_empty() { Err(bad()) } else { Ok(rows) }
}

async fn get(client: &reqwest::Client, url: &str) -> Result<Vec<u8>> {
    let r = client.get(url).send().await?;
    if !r.status().is_success() {
        return Err(SourceError::Status { source_name: "ASIC", status: r.status().as_u16() });
    }
    Ok(r.bytes().await?.to_vec())
}

pub async fn fetch_list(client: &reqwest::Client) -> Result<BTreeMap<i64, String>> {
    noted(&seen::ASIC, async { parse_list(&decode(&get(client, &format!("{PLACE}/short-selling-data.json")).await?)) }).await
}

pub async fn fetch_day(client: &reqwest::Client, day: i64, version: &str) -> Result<Vec<Short>> {
    noted(&seen::ASIC, async { parse_day(&get(client, &url(day, version)).await?) }).await
}

#[cfg(test)]
mod tests {
    use super::*;

    const TABLE: &str = "Product\tProduct Code\tReported Short Positions\tTotal Product in Issue\t% of Total Product in Issue Reported as Short Positions\r\n\
        EXAMPLE WIDGETS LIMITED ORDINARY\tZZQ\t5000000\t100000000\t5.00\r\n\
        THE NEW OIL GROUP LTD ORDINARY\tZ1Z\t1234\t1000000\t0.12\r\n\
        BROKEN LINE\tZZX\tn/a\t10\t\r\n\r\n";

    #[test]
    fn a_table_in_either_alphabet() {
        let wide: Vec<u8> = TABLE.encode_utf16().flat_map(u16::to_le_bytes).collect();
        let marked = [&[0xff, 0xfe][..], &wide].concat();
        let big: Vec<u8> = [vec![0xfe, 0xff], TABLE.encode_utf16().flat_map(u16::to_be_bytes).collect()].concat();
        let commas = TABLE.replace("5000000\t100000000", "\"5,000,000\"\t\"100,000,000\"").replace('\t', ",");
        for bytes in [TABLE.as_bytes(), &wide, &marked, &big, commas.as_bytes(), format!("\u{feff}{commas}").as_bytes()] {
            let got = parse_day(bytes).unwrap();
            assert_eq!(got.len(), 2);
            assert_eq!(got[0], Short { symbol: "ZZQ.AX".into(), name: "Example Widgets Ltd".into(), sold: 5e6, issued: 1e8, pct: 5.0 });
            assert_eq!((got[1].symbol.as_str(), got[1].name.as_str()), ("Z1Z.AX", "The New Oil Group Ltd"));
            assert!((got[1].pct - 0.1234).abs() < 1e-9);
        }
    }

    #[test]
    fn anything_else_is_an_error() {
        for t in ["", "<html>Sorry</html>", "Product,Product Code,Reported Short Positions,Total Product in Issue\n"] {
            assert!(parse_day(t.as_bytes()).is_err(), "{t}");
        }
        assert!(parse_list("<html>").is_err() && parse_list("[]").is_err() && parse_list("{}").is_err());
    }

    #[test]
    fn the_days_that_are_out() {
        let got = parse_list(r#"[{"date":20310205,"version":"001"},{"date":"20310206","version":"001"},{"date":20310206,"version":2},{"date":"soon"}]"#).unwrap();
        let days: Vec<(i64, &str)> = got.iter().map(|(d, v)| (*d, v.as_str())).collect();
        assert_eq!(days, [(22_315, "001"), (22_316, "002")]);
        assert_eq!(url(22_316, "002"), "https://download.asic.gov.au/short-selling/RR20310206-002-SSDailyAggShortPos.csv");
    }
}

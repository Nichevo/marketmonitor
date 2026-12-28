//! US Congress members' share trades, from the official disclosure sites:
//! - House: the Clerk's yearly index (a zip holding an XML list of filings) and each Periodic
//!   Transaction Report as a PDF (only electronically filed ones have text to read).
//! - Senate: the eFD search site (accept its terms, then search for Periodic Transaction
//!   Reports); electronically filed reports are HTML tables, paper ones are scans and skipped.
//! - Party and state come from the public congress-legislators list.

use crate::seen::{self, noted};
use crate::{Result, SourceError};
use mm_core::congress::{parse_amount, price_symbol, us_date, Side, Trade};
use regex::Regex;
use std::io::Read;
use std::sync::OnceLock;

pub const HOUSE: &str = "https://disclosures-clerk.house.gov";
pub const SENATE: &str = "https://efdsearch.senate.gov";
pub const LEGISLATORS: &str = "https://raw.githubusercontent.com/unitedstates/congress-legislators/gh-pages/legislators-current.json";

// ── House ────────────────────────────────────────────────────────────────

/// One filing in the House index.
#[derive(Debug, Clone, PartialEq)]
pub struct HouseFiling {
    pub doc_id: String,
    pub name: String,
    pub state_dst: String,
    /// YYYY-MM-DD.
    pub filed: String,
    pub year: i32,
}

pub fn house_index_url(year: i32) -> String {
    format!("{HOUSE}/public_disc/financial-pdfs/{year}FD.zip")
}

pub fn house_ptr_url(year: i32, doc_id: &str) -> String {
    format!("{HOUSE}/public_disc/ptr-pdfs/{year}/{doc_id}.pdf")
}

fn tag<'a>(block: &'a str, name: &str) -> &'a str {
    let open = format!("<{name}>");
    let close = format!("</{name}>");
    block.find(&open).and_then(|a| block[a + open.len()..].find(&close).map(|b| block[a + open.len()..a + open.len() + b].trim())).unwrap_or("")
}

/// Reads the index XML, keeping only Periodic Transaction Reports (FilingType P).
pub fn parse_house_index(xml: &str) -> Vec<HouseFiling> {
    xml.split("<Member>")
        .skip(1)
        .filter(|m| tag(m, "FilingType") == "P")
        .filter_map(|m| {
            let doc_id = tag(m, "DocID").to_string();
            if doc_id.is_empty() || !doc_id.chars().all(|c| c.is_ascii_alphanumeric()) {
                return None;
            }
            let name = [tag(m, "First"), tag(m, "Last"), tag(m, "Suffix")].iter().filter(|s| !s.is_empty()).cloned().collect::<Vec<_>>().join(" ");
            Some(HouseFiling { doc_id, name, state_dst: tag(m, "StateDst").to_string(), filed: us_date(tag(m, "FilingDate")).unwrap_or_default(), year: tag(m, "Year").parse().unwrap_or(0) })
        })
        .collect()
}

/// Takes the index XML out of the yearly zip.
pub fn unzip_index(bytes: &[u8]) -> Result<String> {
    let mut z = zip::ZipArchive::new(std::io::Cursor::new(bytes)).map_err(|e| SourceError::Parse(format!("House index zip: {e}")))?;
    for i in 0..z.len() {
        let mut f = z.by_index(i).map_err(|e| SourceError::Parse(e.to_string()))?;
        if f.name().to_lowercase().ends_with(".xml") {
            let mut s = String::new();
            f.read_to_string(&mut s).map_err(|e| SourceError::Parse(e.to_string()))?;
            return Ok(s);
        }
    }
    Err(SourceError::Parse("no XML in the House index zip".into()))
}

fn house_row() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| {
        Regex::new(r"\(([A-Za-z][A-Za-z0-9.\-/]{0,9})\)\s*\[([A-Z]{2})\]\s*(P|S\s*\(partial\)|S|E)\s+(\d{1,2}/\d{1,2}/\d{4})\s+(\d{1,2}/\d{1,2}/\d{4})\s+(\$[\d,]+\s*-\s*\$[\d,]+|(?:[A-Za-z/ ]*)?Over\s+\$[\d,]+)")
            .expect("regex")
    })
}

/// Lines in a House report that are not part of an asset name.
fn noise(line: &str) -> bool {
    let l = line.trim();
    l.is_empty() || l.contains(':') || l.starts_with('$') || l.starts_with("ID ") || l.starts_with("Type") || l.starts_with("Date") || l.starts_with("Gains") || l.starts_with("Amount") || l.ends_with("$200?") || l.contains("Filing ID")
}

/// Reads the trades from the text of an electronically filed House report.
pub fn parse_house_ptr(text: &str, f: &HouseFiling) -> Vec<Trade> {
    let mut out = Vec::new();
    let mut prev_end = 0;
    for c in house_row().captures_iter(text) {
        let m = c.get(0).unwrap();
        // The asset name is on the line with the ticker, perhaps wrapped from the line above.
        let before = &text[prev_end..m.start()];
        prev_end = m.end();
        let mut lines: Vec<&str> = before.lines().collect();
        let mut name = lines.pop().unwrap_or("").trim().to_string();
        if let Some(up) = lines.pop() {
            if !noise(up) && (name.split_whitespace().count() < 3 || up.trim_end().ends_with('-')) {
                name = format!("{} {}", up.trim(), name);
            }
        }
        let mut owner = "Self";
        for (code, who) in [("SP ", "Spouse"), ("JT ", "Joint"), ("DC ", "Child")] {
            if let Some(rest) = name.strip_prefix(code) {
                owner = who;
                name = rest.to_string();
                break;
            }
        }
        let kind = c[3].replace(' ', "");
        let side = match kind.chars().next() {
            Some('P') => Side::Buy,
            Some('S') => Side::Sell,
            _ => Side::Exchange,
        };
        let Some((low, high)) = parse_amount(&c[6]) else { continue };
        let Some(traded) = us_date(&c[4]) else { continue };
        let ticker = c[1].to_uppercase();
        let asset_type = &c[2];
        out.push(Trade {
            chamber: "House".into(),
            member: f.name.clone(),
            state: f.state_dst.clone(),
            party: String::new(),
            symbol: price_symbol(&ticker),
            ticker,
            asset: if asset_type == "OP" { format!("{} (options)", name.trim()) } else { name.trim().to_string() },
            side,
            partial: kind.contains("partial"),
            owner: owner.into(),
            traded,
            filed: if f.filed.is_empty() { us_date(&c[5]).unwrap_or_default() } else { f.filed.clone() },
            low,
            high,
            doc: f.doc_id.clone(),
        });
    }
    out
}

/// The list of members, as it comes, once it is known to be readable.
pub async fn fetch_legislators(client: &reqwest::Client) -> Result<String> {
    noted(&seen::LISTS, async {
        let r = client.get(LEGISLATORS).send().await?;
        if !r.status().is_success() {
            return Err(SourceError::Status { source_name: "Members of Congress", status: r.status().as_u16() });
        }
        let text = r.text().await?;
        parse_legislators(&text)?;
        Ok(text)
    })
    .await
}

pub async fn fetch_house_index(client: &reqwest::Client, year: i32) -> Result<Vec<HouseFiling>> {
    noted(&seen::HOUSE, async {
        let r = client.get(house_index_url(year)).send().await?;
        if !r.status().is_success() {
            return Err(SourceError::Status { source_name: "House disclosures", status: r.status().as_u16() });
        }
        Ok(parse_house_index(&unzip_index(&r.bytes().await?)?))
    })
    .await
}

pub async fn fetch_house_pdf(client: &reqwest::Client, f: &HouseFiling) -> Result<Vec<u8>> {
    noted(&seen::HOUSE, async {
        let r = client.get(house_ptr_url(f.year, &f.doc_id)).send().await?;
        if !r.status().is_success() {
            return Err(SourceError::Status { source_name: "House disclosures", status: r.status().as_u16() });
        }
        Ok(r.bytes().await?.to_vec())
    })
    .await
}

// ── Senate ───────────────────────────────────────────────────────────────

#[derive(Debug, Clone, PartialEq)]
pub struct SenateFiling {
    pub name: String,
    /// Path of the report, e.g. /search/view/ptr/<id>/ (paper reports: /search/view/paper/...).
    pub path: String,
    pub filed: String,
}

impl SenateFiling {
    pub fn is_paper(&self) -> bool {
        self.path.contains("/paper/")
    }
    pub fn id(&self) -> String {
        self.path.trim_end_matches('/').rsplit('/').next().unwrap_or("").to_string()
    }
}

fn strip_tags(s: &str) -> String {
    let mut out = String::new();
    let mut inside = false;
    for ch in s.chars() {
        match ch {
            '<' => inside = true,
            '>' => inside = false,
            c if !inside => out.push(c),
            _ => {}
        }
    }
    out.replace("&amp;", "&").replace("&#39;", "'").replace("&quot;", "\"").replace("&nbsp;", " ").split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The csrf token in the search page's form.
pub fn parse_csrf(html: &str) -> Option<String> {
    let i = html.find("name=\"csrfmiddlewaretoken\"")?;
    let rest = &html[i..];
    let v = rest.find("value=\"")? + 7;
    Some(rest[v..v + rest[v..].find('"')?].to_string())
}

/// Reads one page of search results. Returns (total, filings).
pub fn parse_senate_list(json: &str) -> Result<(usize, Vec<SenateFiling>)> {
    let v: serde_json::Value = serde_json::from_str(json).map_err(|e| SourceError::Parse(format!("Senate search: {e}")))?;
    let total = v["recordsFiltered"].as_u64().or(v["recordsTotal"].as_u64()).unwrap_or(0) as usize;
    let rows = v["data"].as_array().ok_or_else(|| SourceError::Parse("Senate search: no data".into()))?;
    let mut out = Vec::new();
    for r in rows {
        let cells: Vec<String> = r.as_array().map(|a| a.iter().map(|x| x.as_str().unwrap_or("").to_string()).collect()).unwrap_or_default();
        let Some(link) = cells.iter().find(|c| c.contains("href=")) else { continue };
        let Some(h) = link.find("href=\"") else { continue };
        let path = link[h + 6..].split('"').next().unwrap_or("").to_string();
        if !path.starts_with("/search/view/") {
            continue;
        }
        let name = format!("{} {}", cells.first().map(|s| strip_tags(s)).unwrap_or_default(), cells.get(1).map(|s| strip_tags(s)).unwrap_or_default()).trim().to_string();
        let filed = cells.iter().rev().find_map(|c| us_date(c)).unwrap_or_default();
        out.push(SenateFiling { name, path, filed });
    }
    Ok((total, out))
}

/// Reads the trades table of an electronically filed Senate report.
pub fn parse_senate_ptr(html: &str, f: &SenateFiling) -> Vec<Trade> {
    let Some(body) = html.find("<tbody").map(|i| &html[i..]) else { return vec![] };
    let body = &body[..body.find("</tbody>").unwrap_or(body.len())];
    let mut out = Vec::new();
    for row in body.split("<tr").skip(1) {
        let cells: Vec<String> = row.split("<td").skip(1).map(|c| strip_tags(&format!("<td{c}"))).collect();
        // #, Transaction Date, Owner, Ticker, Asset Name, Asset Type, Type, Amount, Comment
        if cells.len() < 8 {
            continue;
        }
        let ticker = cells[3].trim().to_uppercase();
        if ticker.is_empty() || ticker == "--" || ticker.contains(' ') {
            continue;
        }
        let ty = cells[6].to_lowercase();
        let side = if ty.starts_with("purchase") {
            Side::Buy
        } else if ty.starts_with("sale") {
            Side::Sell
        } else {
            Side::Exchange
        };
        let Some((low, high)) = parse_amount(&cells[7]) else { continue };
        let Some(traded) = us_date(&cells[1]) else { continue };
        let asset = if cells[5].to_lowercase().contains("option") { format!("{} (options)", cells[4]) } else { cells[4].clone() };
        out.push(Trade {
            chamber: "Senate".into(),
            member: f.name.clone(),
            state: String::new(),
            party: String::new(),
            symbol: price_symbol(&ticker),
            ticker,
            asset,
            side,
            partial: ty.contains("partial"),
            owner: cells[2].clone(),
            traded,
            filed: f.filed.clone(),
            low,
            high,
            doc: f.id(),
        });
    }
    out
}

/// A session on the Senate search site, after accepting its terms.
pub struct SenateSession {
    client: reqwest::Client,
    csrf: String,
}

impl SenateSession {
    pub async fn open() -> Result<Self> {
        noted(&seen::SENATE, async {
            let client = crate::company::cookie_client();
            let home = format!("{SENATE}/search/home/");
            let r = client.get(&home).send().await?;
            if !r.status().is_success() {
                return Err(SourceError::Status { source_name: "Senate disclosures", status: r.status().as_u16() });
            }
            let html = r.text().await?;
            let token = parse_csrf(&html).ok_or_else(|| SourceError::Parse("Senate search: no form token".into()))?;
            let r = client.post(&home).header("Referer", &home).form(&[("prohibition_agreement", "1"), ("csrfmiddlewaretoken", token.as_str())]).send().await?;
            if !r.status().is_success() {
                return Err(SourceError::Status { source_name: "Senate disclosures", status: r.status().as_u16() });
            }
            // After accepting, the search page carries a fresh token.
            let html = client.get(format!("{SENATE}/search/")).send().await?.text().await?;
            let csrf = parse_csrf(&html).unwrap_or(token);
            Ok(Self { client, csrf })
        })
        .await
    }

    /// Periodic Transaction Reports filed since `since` (MM/DD/YYYY), newest first.
    pub async fn list(&self, start: usize, length: usize, since: &str) -> Result<(usize, Vec<SenateFiling>)> {
        noted(&seen::SENATE, async {
            let (s, l) = (start.to_string(), length.to_string());
            let since = format!("{since} 00:00:00");
            let form = [
                ("start", s.as_str()),
                ("length", l.as_str()),
                ("report_types", "[11]"),
                ("filer_types", "[]"),
                ("submitted_start_date", since.as_str()),
                ("submitted_end_date", ""),
                ("candidate_state", ""),
                ("senator_state", ""),
                ("office_id", ""),
                ("first_name", ""),
                ("last_name", ""),
                ("order[0][column]", "4"),
                ("order[0][dir]", "desc"),
                ("csrfmiddlewaretoken", self.csrf.as_str()),
            ];
            let r = self.client.post(format!("{SENATE}/search/report/data/")).header("Referer", format!("{SENATE}/search/")).header("X-CSRFToken", &self.csrf).form(&form).send().await?;
            if !r.status().is_success() {
                return Err(SourceError::Status { source_name: "Senate disclosures", status: r.status().as_u16() });
            }
            parse_senate_list(&r.text().await?)
        })
        .await
    }

    pub async fn report(&self, f: &SenateFiling) -> Result<Vec<Trade>> {
        noted(&seen::SENATE, async {
            let r = self.client.get(format!("{SENATE}{}", f.path)).header("Referer", format!("{SENATE}/search/")).send().await?;
            if !r.status().is_success() {
                return Err(SourceError::Status { source_name: "Senate disclosures", status: r.status().as_u16() });
            }
            Ok(parse_senate_ptr(&r.text().await?, f))
        })
        .await
    }
}

// ── Members ──────────────────────────────────────────────────────────────

#[derive(Debug, Clone, PartialEq)]
pub struct Member {
    pub first: String,
    pub last: String,
    pub nickname: String,
    pub state: String,
    pub district: Option<u32>,
    /// "House" or "Senate".
    pub chamber: String,
    /// "D", "R" or "I".
    pub party: String,
}

/// Reads the congress-legislators list (current members, their latest term).
pub fn parse_legislators(json: &str) -> Result<Vec<Member>> {
    let v: serde_json::Value = serde_json::from_str(json).map_err(|e| SourceError::Parse(format!("legislators: {e}")))?;
    let list = v.as_array().ok_or_else(|| SourceError::Parse("legislators: not a list".into()))?;
    Ok(list
        .iter()
        .filter_map(|m| {
            let term = m["terms"].as_array()?.last()?;
            let s = |x: &serde_json::Value| x.as_str().unwrap_or("").to_string();
            Some(Member {
                first: s(&m["name"]["first"]),
                last: s(&m["name"]["last"]),
                nickname: s(&m["name"]["nickname"]),
                state: s(&term["state"]),
                district: term["district"].as_u64().map(|d| d as u32),
                chamber: if s(&term["type"]) == "sen" { "Senate".into() } else { "House".into() },
                party: s(&term["party"]).chars().next().map(|c| c.to_string()).unwrap_or_default(),
            })
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    const INDEX: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<FinancialDisclosure>
  <Member><Prefix>Hon.</Prefix><Last>Demo</Last><First>Alex</First><Suffix /><FilingType>P</FilingType><StateDst>ZZ03</StateDst><Year>2026</Year><FilingDate>2/3/2026</FilingDate><DocID>20099001</DocID></Member>
  <Member><Prefix>Hon.</Prefix><Last>Sample</Last><First>Sam</First><Suffix>Jr.</Suffix><FilingType>O</FilingType><StateDst>ZZ01</StateDst><Year>2026</Year><FilingDate>5/15/2026</FilingDate><DocID>10099002</DocID></Member>
</FinancialDisclosure>"#;

    // Made-up report text laid out like a House PTR read from its PDF.
    const PTR: &str = "Filing ID #20099001
ID Owner Asset Transaction
Type
Date Notification
Date
Amount Cap.
Gains >
$200?
SP Zedcorp Holdings Inc. - Common
Stock (ZZZQ) [ST]
P 01/14/2026 01/15/2026 $1,001 - $15,000
F S : New
JT Demo Widgets Ltd (ZZW.B) [ST] S (partial) 01/20/2026 01/21/2026 $250,001 -
$500,000
F S : New
D : Sold part of a holding.
Made Up Motors (ZZMM) [OP]
P 02/02/2026 02/02/2026 $15,001 - $50,000
";

    #[test]
    fn house_index() {
        let f = parse_house_index(INDEX);
        assert_eq!(f.len(), 1);
        assert_eq!(f[0], HouseFiling { doc_id: "20099001".into(), name: "Alex Demo".into(), state_dst: "ZZ03".into(), filed: "2026-02-03".into(), year: 2026 });
        assert_eq!(house_ptr_url(2026, "20099001"), "https://disclosures-clerk.house.gov/public_disc/ptr-pdfs/2026/20099001.pdf");
    }

    #[test]
    fn house_report() {
        let f = &parse_house_index(INDEX)[0];
        let t = parse_house_ptr(PTR, f);
        assert_eq!(t.len(), 3);
        assert_eq!(t[0].ticker, "ZZZQ");
        assert_eq!(t[0].asset, "Zedcorp Holdings Inc. - Common Stock");
        assert_eq!(t[0].owner, "Spouse");
        assert_eq!(t[0].side, Side::Buy);
        assert_eq!(t[0].traded, "2026-01-14");
        assert_eq!(t[0].filed, "2026-02-03");
        assert_eq!((t[0].low, t[0].high), (1001.0, 15000.0));
        assert_eq!(t[1].symbol, "ZZW-B");
        assert_eq!(t[1].owner, "Joint");
        assert_eq!(t[1].asset, "Demo Widgets Ltd");
        assert!(t[1].partial && t[1].side == Side::Sell);
        assert_eq!(t[1].high, 500000.0);
        assert_eq!(t[2].asset, "Made Up Motors (options)");
        assert_eq!(t[2].owner, "Self");
    }

    const LIST: &str = r#"{"draw":1,"recordsTotal":2,"recordsFiltered":2,"data":[
      ["Pat","Example","Senator","<a href=\"/search/view/ptr/0a1b2c3d-0000-0000-0000-000000000001/\" target=\"_blank\">Periodic Transaction Report for 03/02/2026</a>","03/04/2026"],
      ["Pat","Example","Senator","<a href=\"/search/view/paper/0a1b2c3d-0000-0000-0000-000000000002/\" target=\"_blank\">Periodic Transaction Report (paper)</a>","02/01/2026"]]}"#;

    const REPORT: &str = r#"<html><table class="table"><thead><tr><th>#</th><th>Transaction Date</th></tr></thead><tbody>
      <tr><td>1</td><td>02/27/2026</td><td>Spouse</td><td><a href="https://finance.example/q?s=ZZZQ" target="_blank">ZZZQ</a></td><td>Zedcorp Holdings Inc.</td><td>Stock</td><td>Purchase</td><td>$15,001 - $50,000</td><td>--</td></tr>
      <tr><td>2</td><td>02/28/2026</td><td>Self</td><td>--</td><td>Demo Municipal Bond</td><td>Municipal Security</td><td>Sale (Full)</td><td>$1,001 - $15,000</td><td>--</td></tr>
      <tr><td>3</td><td>03/01/2026</td><td>Self</td><td>ZZMM</td><td>Made Up Motors &amp; Co</td><td>Stock Option</td><td>Sale (Partial)</td><td>$1,001 - $15,000</td><td>--</td></tr>
    </tbody></table></html>"#;

    #[test]
    fn senate() {
        assert_eq!(parse_csrf(r#"<form><input type="hidden" name="csrfmiddlewaretoken" value="abc123"></form>"#).as_deref(), Some("abc123"));
        let (n, f) = parse_senate_list(LIST).unwrap();
        assert_eq!(n, 2);
        assert_eq!(f[0].name, "Pat Example");
        assert_eq!(f[0].filed, "2026-03-04");
        assert!(!f[0].is_paper() && f[1].is_paper());
        assert_eq!(f[0].id(), "0a1b2c3d-0000-0000-0000-000000000001");
        let t = parse_senate_ptr(REPORT, &f[0]);
        assert_eq!(t.len(), 2);
        assert_eq!((t[0].ticker.as_str(), t[0].side, t[0].owner.as_str(), t[0].low), ("ZZZQ", Side::Buy, "Spouse", 15001.0));
        assert_eq!(t[1].asset, "Made Up Motors & Co (options)");
        assert!(t[1].partial);
    }

    #[test]
    fn legislators() {
        let j = r#"[{"name":{"first":"Pat","last":"Example"},"terms":[{"type":"rep","state":"ZZ","district":2,"party":"Republican"},{"type":"sen","state":"ZZ","party":"Democrat"}]},
                   {"name":{"first":"Alexandra","last":"Demo","nickname":"Alex"},"terms":[{"type":"rep","state":"ZZ","district":3,"party":"Independent"}]}]"#;
        let m = parse_legislators(j).unwrap();
        assert_eq!((m[0].chamber.as_str(), m[0].party.as_str(), m[0].district), ("Senate", "D", None));
        assert_eq!((m[1].nickname.as_str(), m[1].district, m[1].party.as_str()), ("Alex", Some(3), "I"));
    }
}

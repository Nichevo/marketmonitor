//! Annual reports from the SEC's EDGAR: which ones a company has filed, the report's own text
//! (from its web page), and sales divided by division, product and region, which are only in the
//! data file that comes with each report.

use crate::seen::{self, noted};
use crate::sec::get;
use crate::{Result, SourceError};
use chrono::NaiveDate;
use mm_core::accounts::{Axis, PartFact};
use quick_xml::events::Event;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashMap;

/// One annual report as filed.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AnnualReport {
    pub form: String,
    /// The last day of the year it covers, and the day it was filed (YYYY-MM-DD).
    pub year_end: String,
    pub filed: String,
    pub accession: String,
    /// The report's web page within the filing.
    pub document: String,
}

/// The annual reports in a list of filings (the main list, or one of the older ones it names).
pub fn parse_annual(json: &str) -> Result<(Vec<AnnualReport>, Vec<String>)> {
    let v: Value = serde_json::from_str(json).map_err(|e| SourceError::Parse(format!("SEC filings: {e}")))?;
    let r = if v["filings"]["recent"].is_object() { &v["filings"]["recent"] } else { &v };
    let at = |k: &str, i: usize| r[k][i].as_str().unwrap_or("").to_string();
    let n = r["form"].as_array().map_or(0, |a| a.len());
    let out = (0..n)
        .filter(|i| matches!(r["form"][*i].as_str(), Some("10-K" | "20-F" | "40-F" | "10-K405")))
        .map(|i| AnnualReport { form: at("form", i), year_end: at("reportDate", i), filed: at("filingDate", i), accession: at("accessionNumber", i), document: at("primaryDocument", i) })
        .filter(|a| !a.year_end.is_empty() && !a.document.is_empty() && a.accession.chars().all(|c| c.is_ascii_digit() || c == '-'))
        .collect();
    let older = v["filings"]["files"].as_array().into_iter().flatten().filter_map(|f| f["name"].as_str()).map(String::from).collect();
    Ok((out, older))
}

pub fn folder_url(cik: u64, accession: &str) -> String {
    format!("https://www.sec.gov/Archives/edgar/data/{cik}/{}", accession.replace('-', ""))
}

/// The last `keep` annual reports, newest first.
pub async fn fetch_annual(client: &reqwest::Client, ua: &str, cik: u64, keep: usize) -> Result<Vec<AnnualReport>> {
    noted(&seen::SEC, async {
        let (mut all, older) = parse_annual(&get(client, ua, &crate::sec::submissions_url(cik)).await?)?;
        for name in older {
            if all.len() >= keep || !name.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '.')) {
                break;
            }
            all.extend(parse_annual(&get(client, ua, &format!("https://data.sec.gov/submissions/{name}")).await?)?.0);
        }
        all.sort_by(|a, b| b.year_end.cmp(&a.year_end).then(a.filed.cmp(&b.filed)));
        all.dedup_by(|a, b| a.year_end == b.year_end);
        all.truncate(keep);
        Ok(all)
    })
    .await
}

/// The data file in a filing's folder listing (`index.json`).
pub fn data_file(index: &str) -> Option<String> {
    let v: Value = serde_json::from_str(index).ok()?;
    let names: Vec<&str> = v["directory"]["item"].as_array()?.iter().filter_map(|x| x["name"].as_str()).collect();
    let plain = |n: &&&str| {
        let l = n.to_lowercase();
        l.ends_with(".xml") && !["_cal.xml", "_def.xml", "_lab.xml", "_pre.xml", "_ref.xml"].iter().any(|s| l.ends_with(s)) && l != "filingsummary.xml" && !l.starts_with("primary_doc")
            && !(l.starts_with('r') && l[1..l.len() - 4].chars().all(|c| c.is_ascii_digit()))
    };
    names.iter().find(|n| n.to_lowercase().ends_with("_htm.xml")).or_else(|| names.iter().find(plain)).map(|n| n.to_string())
}

/// A name without its prefix: "us-gaap:Revenues" is "Revenues".
fn local(name: &str) -> String {
    name.rsplit(':').next().unwrap_or("").to_string()
}

const SALES: &[&str] = &["Revenues", "RevenueFromContractWithCustomerExcludingAssessedTax", "RevenueFromContractWithCustomerIncludingAssessedTax", "SalesRevenueNet", "SalesRevenueGoodsNet", "RevenuesNetOfInterestExpense", "Revenue", "RevenueFromContractsWithCustomers"];
const PROFIT: &[&str] = &["OperatingIncomeLoss", "ProfitLossFromOperatingActivities"];

fn axis(dimension: &str) -> Option<Axis> {
    Some(match dimension {
        "StatementBusinessSegmentsAxis" | "SegmentsAxis" => Axis::Division,
        "ProductOrServiceAxis" | "ProductsAndServicesAxis" => Axis::Product,
        "StatementGeographicalAxis" | "GeographicalAreasAxis" => Axis::Region,
        _ => return None,
    })
}

/// Reads yearly sales and operating profit by division, product and region out of a report's
/// data file. Only figures split one way are kept (a division's sales in one country are not).
pub fn parse_parts(xml: &str) -> Result<Vec<PartFact>> {
    struct Ctx {
        dims: Vec<(String, String)>,
        start: Option<NaiveDate>,
        end: Option<NaiveDate>,
    }
    let mut r = quick_xml::Reader::from_str(xml);
    let mut contexts: HashMap<String, Ctx> = HashMap::new();
    // Facts can come before the contexts they point at.
    let mut facts: Vec<(bool, String, String, f64)> = Vec::new();
    let mut ctx: Option<(String, Ctx)> = None;
    let mut dimension: Option<String> = None;
    let mut open: Option<(String, Option<(String, String)>)> = None;
    let mut text = String::new();
    loop {
        match r.read_event().map_err(|e| SourceError::Parse(format!("SEC data file: {e}")))? {
            Event::Eof => break,
            Event::Start(e) => {
                let name = local(e.name().as_ref());
                text.clear();
                let attr = |k: &str| e.attributes().flatten().find(|a| local(a.key.as_ref()) == k).map(|a| a.value.to_string());
                match name.as_str() {
                    "context" => ctx = Some((attr("id").unwrap_or_default(), Ctx { dims: vec![], start: None, end: None })),
                    "explicitMember" | "typedMember" => dimension = attr("dimension"),
                    _ => {}
                }
                open = Some((name, attr("contextRef").map(|c| (c, attr("unitRef").unwrap_or_default()))));
            }
            Event::Text(t) => text.push_str(&t),
            Event::End(e) => {
                let name = local(e.name().as_ref());
                let said = text.trim().to_string();
                if let Some((_, c)) = ctx.as_mut() {
                    let day = || NaiveDate::parse_from_str(said.get(..10).unwrap_or(""), "%Y-%m-%d").ok();
                    match name.as_str() {
                        "explicitMember" | "typedMember" => {
                            let d = dimension.take().unwrap_or_default();
                            c.dims.push((d.rsplit(':').next().unwrap_or("").to_string(), said));
                        }
                        "startDate" => c.start = day(),
                        "endDate" => c.end = day(),
                        "context" => {
                            if let Some((id, c)) = ctx.take() {
                                contexts.insert(id, c);
                            }
                        }
                        _ => {}
                    }
                } else if let Some((opened, Some((context, unit)))) = open.take() {
                    let profit = PROFIT.contains(&name.as_str());
                    if opened == name && (profit || SALES.contains(&name.as_str())) {
                        if let Ok(v) = said.parse::<f64>() {
                            facts.push((profit, context, unit, v));
                        }
                    }
                }
                open = None;
                text.clear();
            }
            _ => {}
        }
    }
    let mut out = Vec::new();
    for (profit, context, unit, value) in facts {
        let Some(c) = contexts.get(&context) else { continue };
        let (Some(start), Some(end)) = (c.start, c.end) else { continue };
        if !(350..=380).contains(&(end - start).num_days()) || unit.to_lowercase().contains("share") {
            continue;
        }
        // "The operating segments" is how a division's own figures are often marked, not a
        // second way of splitting them.
        let dims: Vec<&(String, String)> = c.dims.iter().filter(|(d, m)| !(d == "ConsolidationItemsAxis" && m.ends_with(":OperatingSegmentsMember"))).collect();
        if let [(d, member)] = dims[..] {
            if let Some(axis) = axis(d) {
                out.push(PartFact { axis, profit, member: member.clone(), end, value });
            }
        }
    }
    Ok(out)
}

/// Yearly sales and operating profit by part, from one annual report's data file.
pub async fn fetch_parts(client: &reqwest::Client, ua: &str, cik: u64, report: &AnnualReport) -> Result<Vec<PartFact>> {
    noted(&seen::SEC, async {
        let folder = folder_url(cik, &report.accession);
        let index = get(client, ua, &format!("{folder}/index.json")).await?;
        let file = data_file(&index).ok_or_else(|| SourceError::NoData(format!("the data file of the report for {}", report.year_end)))?;
        parse_parts(&get(client, ua, &format!("{folder}/{file}")).await?)
    })
    .await
}

/// The report's web page.
pub async fn fetch_report(client: &reqwest::Client, ua: &str, cik: u64, report: &AnnualReport) -> Result<String> {
    noted(&seen::SEC, async {
        get(client, ua, &format!("{}/{}", folder_url(cik, &report.accession), report.document)).await
    })
    .await
}

const BLOCKS: &[&str] = &["p", "div", "tr", "table", "br", "li", "ul", "ol", "h1", "h2", "h3", "h4", "h5", "h6", "hr"];
/// A page of text for the reader, when the report's own page breaks can't be found.
const PAGE_CHARS: usize = 5_000;

/// The report's web page as plain text, page by page: at its own page breaks where it marks
/// them, otherwise every few thousand characters at a line's end. Table cells are kept apart.
pub fn pages(html: &str) -> Vec<String> {
    let mut text = String::with_capacity(html.len() / 4);
    let mut rest = html;
    let mut skip_to: Option<&str> = None;
    while let Some(i) = rest.find('<') {
        if skip_to.is_none() {
            push_text(&mut text, &rest[..i]);
        }
        rest = &rest[i..];
        if rest.starts_with("<!--") {
            rest = rest.find("-->").map_or("", |j| &rest[j + 3..]);
            continue;
        }
        let Some(j) = tag_end(rest) else { break };
        let tag = &rest[1..j];
        rest = &rest[j + 1..];
        let closing = tag.starts_with('/');
        let name: String = tag.trim_start_matches('/').chars().take_while(|c| c.is_ascii_alphanumeric() || *c == ':').collect::<String>().to_lowercase();
        if let Some(until) = skip_to {
            if closing && name == until {
                skip_to = None;
            }
            continue;
        }
        if !closing && !tag.ends_with('/') {
            // Scripts, styles and the hidden block of tagged data at the top.
            if let Some(s) = ["script", "style", "ix:header", "title"].into_iter().find(|s| *s == name) {
                skip_to = Some(s);
                continue;
            }
        }
        let flat = tag.to_lowercase().replace(' ', "");
        if !closing && (flat.contains("page-break-before:always") || flat.contains("page-break-after:always") || flat.contains("break-before:page")) {
            text.push('\u{c}');
        }
        if BLOCKS.contains(&name.as_str()) {
            text.push('\n');
        } else if name == "td" || name == "th" {
            text.push(' ');
        }
    }
    if skip_to.is_none() {
        push_text(&mut text, rest);
    }
    let mut out: Vec<String> = Vec::new();
    for page in text.split('\u{c}') {
        let mut cur = String::new();
        for line in mm_core::report::clean_page(page).lines() {
            if cur.len() + line.len() > PAGE_CHARS * 2 && !cur.is_empty() {
                out.push(std::mem::take(&mut cur));
            }
            if !cur.is_empty() {
                cur.push('\n');
            }
            cur.push_str(line);
        }
        if !cur.trim().is_empty() {
            out.push(cur);
        }
    }
    out
}

/// Where a tag ends, minding ">" inside quotes.
fn tag_end(s: &str) -> Option<usize> {
    let mut quote: Option<char> = None;
    for (i, c) in s.char_indices() {
        match (quote, c) {
            (Some(q), c) if c == q => quote = None,
            (None, '"' | '\'') => quote = Some(c),
            (None, '>') => return Some(i),
            _ => {}
        }
    }
    None
}

/// Adds text with its entities (&amp;, &#8217;...) turned into characters. Line ends in the
/// source are only spaces.
fn push_text(out: &mut String, s: &str) {
    let mut rest = s;
    while let Some(i) = rest.find('&') {
        out.extend(rest[..i].chars().map(|c| if c == '\n' || c == '\r' { ' ' } else { c }));
        rest = &rest[i..];
        let end = rest.char_indices().take(12).find(|(_, c)| *c == ';').map(|(k, _)| k);
        let ch = end.and_then(|k| match &rest[1..k] {
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" => Some('\''),
            "nbsp" => Some(' '),
            "ndash" => Some('–'),
            "mdash" => Some('—'),
            "rsquo" => Some('’'),
            "lsquo" => Some('‘'),
            "ldquo" => Some('“'),
            "rdquo" => Some('”'),
            "bull" => Some('•'),
            "reg" => Some('®'),
            "trade" => Some('™'),
            e => e.strip_prefix('#').and_then(|n| n.strip_prefix(['x', 'X']).map_or_else(|| n.parse().ok(), |h| u32::from_str_radix(h, 16).ok())).and_then(char::from_u32).map(|c| if c == '\u{a0}' { ' ' } else { c }),
        });
        match (ch, end) {
            (Some(c), Some(k)) => {
                out.push(c);
                rest = &rest[k + 1..];
            }
            _ => {
                out.push('&');
                rest = &rest[1..];
            }
        }
    }
    out.extend(rest.chars().map(|c| if c == '\n' || c == '\r' { ' ' } else { c }));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn annual_reports_are_picked_out() {
        let j = r#"{"filings":{"recent":{"form":["8-K","10-K","10-K/A","10-Q"],"reportDate":["","2031-06-30","2031-06-30","2031-03-31"],"filingDate":["2031-08-01","2031-07-30","2031-09-01","2031-04-30"],
            "accessionNumber":["1","0001234567-31-000009","2","3"],"primaryDocument":["a.htm","zz-20310630.htm","b.htm","c.htm"]},"files":[{"name":"CIK0001234567-submissions-001.json"}]}}"#;
        let (a, older) = parse_annual(j).unwrap();
        assert_eq!(a.len(), 1);
        assert_eq!((a[0].year_end.as_str(), a[0].document.as_str()), ("2031-06-30", "zz-20310630.htm"));
        assert_eq!(older, ["CIK0001234567-submissions-001.json"]);
        assert_eq!(folder_url(1234567, &a[0].accession), "https://www.sec.gov/Archives/edgar/data/1234567/000123456731000009");
        // An older list has the same columns at the top level.
        let (b, _) = parse_annual(r#"{"form":["10-K"],"reportDate":["2020-06-30"],"filingDate":["2020-07-30"],"accessionNumber":["0001234567-20-000001"],"primaryDocument":["z.htm"]}"#).unwrap();
        assert_eq!(b[0].filed, "2020-07-30");
    }

    #[test]
    fn data_files() {
        let j = |names: &[&str]| serde_json::json!({"directory":{"item": names.iter().map(|n| serde_json::json!({"name": n})).collect::<Vec<_>>()}}).to_string();
        assert_eq!(data_file(&j(&["R1.xml", "zz_lab.xml", "zz-20310630_htm.xml", "FilingSummary.xml"])).as_deref(), Some("zz-20310630_htm.xml"));
        assert_eq!(data_file(&j(&["R1.htm", "R2.xml", "zz-20150630_cal.xml", "zz-20150630.xml"])).as_deref(), Some("zz-20150630.xml"));
        assert_eq!(data_file(&j(&["zz.htm"])), None);
    }

    #[test]
    fn sales_by_part() {
        let ctx = |id: &str, dims: &str, from: &str, to: &str| format!(r#"<context id="{id}"><entity><identifier scheme="x">1</identifier>{}</entity><period><startDate>{from}</startDate><endDate>{to}</endDate></period></context>"#, if dims.is_empty() { String::new() } else { format!("<segment>{dims}</segment>") });
        let dim = |d: &str, m: &str| format!(r#"<xbrldi:explicitMember dimension="{d}">{m}</xbrldi:explicitMember>"#);
        let seg = dim("us-gaap:StatementBusinessSegmentsAxis", "zz:WidgetsMember");
        let xml = format!(
            r#"<?xml version="1.0"?><xbrl xmlns:us-gaap="u" xmlns:zz="z" xmlns:xbrldi="d">{}{}{}{}{}
              <us-gaap:Revenues contextRef="all" unitRef="usd" decimals="-6">900</us-gaap:Revenues>
              <us-gaap:Revenues contextRef="w" unitRef="usd" decimals="-6">600</us-gaap:Revenues>
              <us-gaap:OperatingIncomeLoss contextRef="wop" unitRef="usd" decimals="-6">-50</us-gaap:OperatingIncomeLoss>
              <us-gaap:Revenues contextRef="both" unitRef="usd" decimals="-6">70</us-gaap:Revenues>
              <us-gaap:Revenues contextRef="quarter" unitRef="usd" decimals="-6">150</us-gaap:Revenues>
              <us-gaap:Goodwill contextRef="w" unitRef="usd">5</us-gaap:Goodwill></xbrl>"#,
            ctx("all", "", "2030-07-01", "2031-06-30"),
            ctx("w", &seg, "2030-07-01", "2031-06-30"),
            ctx("wop", &format!("{}{seg}", dim("srt:ConsolidationItemsAxis", "us-gaap:OperatingSegmentsMember")), "2030-07-01", "2031-06-30"),
            ctx("both", &format!("{seg}{}", dim("srt:StatementGeographicalAxis", "country:NZ")), "2030-07-01", "2031-06-30"),
            ctx("quarter", &seg, "2031-04-01", "2031-06-30"),
        );
        let p = parse_parts(&xml).unwrap();
        assert_eq!(p.len(), 2, "{p:?}");
        assert_eq!((p[0].axis, p[0].profit, p[0].value, p[0].member.as_str()), (Axis::Division, false, 600.0, "zz:WidgetsMember"));
        assert_eq!((p[1].profit, p[1].value), (true, -50.0));
        assert!(parse_parts("<a><b></a>").is_err());
    }

    #[test]
    fn web_page_to_pages() {
        let html = r#"<html><head><title>x</title><style>p{}</style></head><body><div style="display:none"><ix:header><ix:hidden>123</ix:hidden></ix:header></div>
            <p>Item 1. Business&#8212;We make <b>widgets</b> &amp; more.</p><table><tr><td>Revenue</td><td>1,200</td></tr><tr><td title="a>b">Profit</td><td>300</td></tr></table>
            <hr style="page-break-after: always"/><p>Second&nbsp;page</p><!-- note --></body></html>"#;
        let p = pages(html);
        assert_eq!(p, ["Item 1. Business—We make widgets & more.\nRevenue 1,200\nProfit 300", "Second page"]);
        let long = format!("<div>{}</div>", "<p>words and more words</p>".repeat(2000));
        assert!(pages(&long).len() > 3);
        assert!(pages(&long).iter().all(|x| x.len() <= PAGE_CHARS * 2));
    }
}

//! Finding a company's new annual report outside the US: on the Australian exchange's list of
//! announcements (which has most larger New Zealand companies too), or on a page of the company's
//! own that its file in the data folder names.

use crate::seen::{self, noted};
use crate::{Result, SourceError};
use chrono::NaiveDate;
use mm_core::accounts::ReportPlace;
use std::time::Duration;

const ASX: &str = "https://www.asx.com.au";
const MAX_BYTES: usize = 120 * 1024 * 1024;

/// New Zealand companies whose code in Australia is another one.
pub fn asx_code(symbol: &str) -> Option<String> {
    const OTHER: &[(&str, &str)] = &[("ATM", "A2M"), ("SML", "SM1"), ("AIR", "AIZ")];
    let (code, country) = symbol.rsplit_once('.')?;
    match country {
        "AX" => Some(code.into()),
        "NZ" => Some(OTHER.iter().find(|o| o.0 == code).map_or(code, |o| o.1).into()),
        _ => None,
    }
}

/// One announcement.
#[derive(Debug, Clone, PartialEq)]
pub struct Filing {
    /// The exchange's number for it, or its address.
    pub id: String,
    pub date: Option<NaiveDate>,
    pub title: String,
    pub pages: u32,
    pub url: String,
}

/// The words of a piece of a web page.
pub(crate) fn plain(html: &str) -> String {
    let mut out = String::new();
    let mut inside = false;
    for c in html.chars() {
        match c {
            '<' => inside = true,
            '>' if inside => {
                inside = false;
                out.push(' ');
            }
            _ if !inside => out.push(c),
            _ => {}
        }
    }
    let out = out.replace("&amp;", "&").replace("&nbsp;", " ").replace("&#39;", "'").replace("&#x27;", "'").replace("&quot;", "\"").replace("&gt;", ">").replace("&lt;", "<");
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The exchange's list of a company's announcements in a year.
pub fn asx_url(code: &str, year: i32) -> String {
    format!("{ASX}/asx/v2/statistics/announcements.do?by=asxCode&asxCode={code}&timeframe=Y&year={year}")
}

/// The company named above its list; nothing when the exchange has none by that code.
pub(crate) fn company_named(html: &str) -> String {
    html.split_once("Company announcements for").and_then(|(_, r)| r.split_once("<span")).map(|(n, _)| plain(n)).unwrap_or_default()
}

/// The company named above the list, and its announcements.
pub fn parse_asx(html: &str) -> (String, Vec<Filing>) {
    let name = company_named(html);
    let rows = html
        .split("<tr")
        .filter_map(|row| {
            let id: String = row.split_once("idsId=")?.1.chars().take_while(|c| c.is_ascii_digit()).collect();
            let text = plain(row.split_once('>')?.1);
            let date = NaiveDate::parse_from_str(text.split(' ').next()?, "%d/%m/%Y").ok();
            let link = row.split_once("idsId=")?.1.split_once('>')?.1;
            let title = plain(link.split("<br").next()?);
            let pages = plain(link.split_once("class=\"page\"")?.1.split_once('>')?.1).split(' ').next()?.parse().unwrap_or(0);
            (!id.is_empty()).then(|| Filing { url: format!("{ASX}/asx/v2/statistics/displayAnnouncement.do?display=pdf&idsId={id}"), id, date, title, pages })
        })
        .collect();
    (name, rows)
}

/// The PDF's address on the page that shows an announcement.
pub fn asx_pdf(html: &str) -> Option<String> {
    let tag = html.split('<').find(|t| t.contains("name=\"pdfURL\""))?;
    let url = tag.split_once("value=\"")?.1.split('"').next()?;
    url.starts_with("https://announcements.asx.com.au/").then(|| url.to_string())
}

/// Is this the same company? A code can belong to another company on the other exchange.
pub fn same_company(ours: &str, theirs: &str) -> bool {
    const COMMON: &[&str] = &["limited", "ltd", "group", "company", "corporation", "corp", "holdings", "the", "and", "new", "zealand", "international", "inc", "plc"];
    let words = |s: &str| -> Vec<String> { s.to_lowercase().split(|c: char| !c.is_alphanumeric()).filter(|w| w.len() > 1 && !COMMON.contains(w)).map(String::from).collect() };
    let (a, b) = (words(ours), words(theirs));
    let both = a.iter().filter(|w| b.contains(w)).count();
    both > 0 && both * 2 >= a.len().min(b.len())
}

/// How useful an announcement is for the year's accounts: 2 for the annual report itself, 1 for
/// the results with their financial statements, 0 for anything else.
pub fn rank(f: &Filing) -> u8 {
    let t = f.title.to_lowercase();
    const NOT: &[&str] = &["half", "interim", "quarter", "meeting", "notice", "date of", "presentation", "recording", "webcast", "invitation", "to announce", "transcript", "governance statement", "1h", "h1", "hy2", "appendix 4g"];
    if f.pages < 30 || NOT.iter().any(|n| t.contains(n)) && !t.contains("updated") {
        return 0;
    }
    if t.contains("annual report") || t.contains("annual integrated report") {
        2
    } else if ["full year", "annual results", "preliminary final report", "results announcement", "financial statements", "financial report", "appendix 4e"].iter().any(|x| t.contains(x)) || (t.contains("fy") && t.contains("results") && f.pages >= 60) {
        1
    } else {
        0
    }
}

/// Fills in `{year}` and `{next}`.
fn filled(s: &str, year: i32) -> String {
    s.replace("{year}", &year.to_string()).replace("{next}", &(year + 1).to_string())
}

fn whole_url(link: &str, page: &str) -> Option<String> {
    let link = link.replace("&amp;", "&");
    let full = reqwest::Url::parse(page).ok()?.join(&link).ok()?;
    (full.scheme() == "https").then(|| full.to_string())
}

/// Every link in a web page or a site map, first to last.
pub fn links(text: &str, page: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for (open, close) in [("href=\"", '"'), ("<loc>", '<'), ("downloadPdfUrl\":\"", '"')] {
        for piece in text.split(open).skip(1) {
            let link: String = piece.split(close).next().unwrap_or("").trim().replace("\\/", "/");
            if let Some(u) = whole_url(&link, page) {
                if !out.contains(&u) {
                    out.push(u);
                }
            }
        }
    }
    out
}

/// The link that fits the place's rules for a year.
pub fn pick(all: &[String], place: &ReportPlace, year: i32) -> Option<String> {
    let need: Vec<String> = place.link.iter().map(|l| filled(l, year).to_lowercase()).collect();
    all.iter().find(|u| {
        let u = u.to_lowercase();
        need.iter().all(|n| n.split('|').any(|x| u.contains(x)))
    }).cloned()
}

fn is_pdf(url: &str) -> bool {
    reqwest::Url::parse(url).is_ok_and(|u| u.path().to_lowercase().ends_with(".pdf"))
}

async fn get(client: &reqwest::Client, url: &str) -> Result<Vec<u8>> {
    let mut r = client.get(url).timeout(Duration::from_secs(300)).send().await?;
    if !r.status().is_success() {
        return Err(SourceError::Status { source_name: "The report's site", status: r.status().as_u16() });
    }
    let mut out = Vec::new();
    while let Some(piece) = r.chunk().await? {
        out.extend_from_slice(&piece);
        if out.len() > MAX_BYTES {
            return Err(SourceError::NoData("a report that size (over 120 MB)".into()));
        }
    }
    Ok(out)
}

pub(crate) async fn text(client: &reqwest::Client, url: &str) -> Result<String> {
    Ok(String::from_utf8_lossy(&get(client, url).await?).into_owned())
}

pub async fn fetch_asx(client: &reqwest::Client, code: &str, year: i32) -> Result<(String, Vec<Filing>)> {
    noted(&seen::ASX, async {
        if code.is_empty() || !code.chars().all(|c| c.is_ascii_alphanumeric()) {
            return Err(SourceError::BadSymbol(code.into()));
        }
        Ok(parse_asx(&text(client, &asx_url(code, year)).await?))
    })
    .await
}

/// An announcement's PDF, and its address.
pub async fn fetch_asx_pdf(client: &reqwest::Client, f: &Filing) -> Result<(Vec<u8>, String)> {
    noted(&seen::ASX, async {
        let page = text(client, &f.url).await?;
        let url = asx_pdf(&page).ok_or_else(|| SourceError::Parse("the ASX page has no PDF link".into()))?;
        Ok((get(client, &url).await?, url))
    })
    .await
}

/// The year's report at a place of the company's own: its address, and the file (a PDF, or a web
/// page). `None` when it is not out yet.
pub async fn fetch_place(client: &reqwest::Client, place: &ReportPlace, year: i32) -> Result<Option<(String, Vec<u8>)>> {
    noted(&seen::WEBSITES, async {
        let page = filled(&place.page, year);
        if !page.starts_with("https://") {
            return Err(SourceError::BadSymbol(page));
        }
        let mut url = page.clone();
        if !place.link.is_empty() {
            match pick(&links(&text(client, &page).await?, &page), place, year) {
                Some(u) => url = u,
                None => return Ok(None),
            }
        }
        let body = match get(client, &url).await {
            Ok(b) => b,
            Err(e) if e.is_final() => return Ok(None),
            Err(e) => return Err(e),
        };
        if body.starts_with(b"%PDF") {
            return Ok(Some((url, body)));
        }
        // The report's own page: the PDF on it, if there is one.
        let inside = links(&String::from_utf8_lossy(&body), &url).into_iter().find(|u| is_pdf(u));
        if let Some(pdf) = inside {
            let file = get(client, &pdf).await?;
            if file.starts_with(b"%PDF") {
                return Ok(Some((pdf, file)));
            }
        }
        Ok(Some((url, body)))
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    const LIST: &str = r#"<h2>Search results: Company announcements for <br> WIDGETS &amp; SONS LIMITED (ZZQ)<br> <span class="searchperiod">x</span></h2>
    <table><tr><th>Date</th></tr>
    <tr> <td> 21/12/2031<br> <span class="dates-time">7:30 am</span></td><td class="pricesens"></td>
      <td><a target="_blank" href="/asx/v2/statistics/displayAnnouncement.do?display=pdf&amp;idsId=03180001"> FY31 Annual Report and Other Disclosures<br>
      <img src="x.png"><span class="page">110 pages </span><span class="filesize">6.2MB</span></a></td></tr>
    <tr> <td> 23/11/2031<br> <span class="dates-time">7:30 am</span></td><td class="pricesens"><img></td>
      <td><a href="/asx/v2/statistics/displayAnnouncement.do?display=pdf&amp;idsId=03180002">FY31 Results Announcement<br><span class="page">86 pages</span></a></td></tr></table>"#;

    #[test]
    fn reads_the_exchange_list() {
        let (name, v) = parse_asx(LIST);
        assert_eq!(name, "WIDGETS & SONS LIMITED (ZZQ)");
        assert_eq!(v.len(), 2);
        assert_eq!((v[0].id.as_str(), v[0].pages, v[0].title.as_str()), ("03180001", 110, "FY31 Annual Report and Other Disclosures"));
        assert_eq!(v[0].date, NaiveDate::from_ymd_opt(2031, 12, 21));
        assert_eq!(v.iter().map(rank).collect::<Vec<_>>(), [2, 1]);
        let page = r#"<form><input value="Decline" type="submit"><input name="pdfURL" value="https://announcements.asx.com.au/asxpdf/20311221/pdf/zz.pdf" type="hidden"></form>"#;
        assert_eq!(asx_pdf(page).as_deref(), Some("https://announcements.asx.com.au/asxpdf/20311221/pdf/zz.pdf"));
        assert_eq!(asx_pdf(&page.replace("announcements.asx.com.au", "elsewhere.test")), None);
    }

    #[test]
    fn only_the_years_accounts_count() {
        let f = |title: &str, pages| rank(&Filing { id: "1".into(), date: None, title: title.into(), pages, url: String::new() });
        assert_eq!(f("Preliminary Final Report", 226), 1);
        assert_eq!(f("UPDATED FY2031 Annual Report", 118), 2);
        assert_eq!((f("Widgets Limited FY31 Results", 278), f("Widgets Limited FY31 Results", 33), f("Widgets H1 FY31 Results", 90)), (1, 0, 0));
        for no in ["2031 Annual Meeting: notice", "Half Year Results", "Date of full year results", "Full Year Results Presentation"] {
            assert_eq!(f(no, 60), 0, "{no}");
        }
        assert_eq!(f("Annual Report to shareholders: how to get it", 2), 0);
    }

    #[test]
    fn knows_the_company() {
        assert!(same_company("Widgets & Sons Limited", "WIDGETS & SONS LIMITED (ZZQ)"));
        assert!(!same_company("Widgets & Sons Limited", "ZEBRA QUARRIES LIMITED (ZZQ)"));
        assert!(!same_company("New Zealand Group Limited", "NEW GROUP LIMITED"));
    }

    #[test]
    fn finds_the_link_for_a_year() {
        let map = "<urlset><loc>https://zz.test/en/news/2031/03/widgets-financial-figures-2030</loc><loc>https://zz.test/en/news/2032/03/widgets-annual-report-for-2031</loc></urlset>";
        let place = ReportPlace { page: "https://zz.test/sitemap.xml".into(), link: vec!["/news/{next}/".into(), "annual-report|financial-figures".into()] };
        let all = links(map, &place.page);
        assert_eq!(pick(&all, &place, 2031).as_deref(), Some("https://zz.test/en/news/2032/03/widgets-annual-report-for-2031"));
        assert_eq!(pick(&all, &place, 2032), None);
        let page = r#"<a href="/r/a.pdf?x=1&amp;y=2">x</a><a href="http://plain.test/b.pdf">y</a>{"downloadPdfUrl":"https:\/\/zz.test\/c.pdf?d=1"}"#;
        assert_eq!(links(page, "https://zz.test/x/"), ["https://zz.test/r/a.pdf?x=1&y=2", "https://zz.test/c.pdf?d=1"]);
    }
}

//! What companies tell the exchanges in New Zealand and Australia. NZX's page has the last 200 for
//! every company, about two days' worth. The ASX has a page for today, one for the working day
//! before, and a list for each company by year. Only the headlines are read; the announcement
//! itself opens in the web browser.

use crate::newreports::{asx_url, company_named, plain, text};
use crate::seen::{self, noted};
use crate::{Result, SourceError};
use chrono::{NaiveDateTime, TimeZone};
use chrono_tz::Tz;
use mm_core::announce::Announcement;

const NZX: &str = "https://announcements.nzx.com";
const ASX_LISTS: &str = "https://www.asx.com.au/asx/v2/statistics";

/// The page to open for an announcement; `None` for anything that isn't the number of one.
pub fn page_of(id: &str) -> Option<String> {
    let (exchange, n) = id.split_once(':')?;
    if n.is_empty() || n.len() > 12 || !n.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    match exchange {
        "nzx" => Some(format!("{NZX}/announcement/{n}")),
        "asx" => Some(format!("{ASX_LISTS}/displayAnnouncement.do?display=pdf&idsId={n}")),
        _ => None,
    }
}

/// A time as the exchange's own clock had it.
fn time(text: &str, format: &str, tz: Tz) -> Option<i64> {
    let t = NaiveDateTime::parse_from_str(text, format).ok()?;
    tz.from_local_datetime(&t).earliest().map(|d| d.timestamp())
}

/// A company's code on the exchange as Yahoo writes it.
fn symbol(code: &str, country: &str) -> Option<String> {
    (!code.is_empty() && code.len() <= 8 && code.chars().all(|c| c.is_ascii_alphanumeric())).then(|| format!("{}.{country}", code.to_uppercase()))
}

/// NZX's list of the latest announcements.
pub fn parse_nzx(html: &str) -> Vec<Announcement> {
    let cell = |row: &str, name: &str| -> Option<String> { Some(plain(row.split_once(&format!("<td class=\"{name}\">"))?.1.split("</td>").next()?)) };
    html.split("<tr class=\"announcement\">")
        .skip(1)
        .filter_map(|row| {
            let id = cell(row, "id").filter(|n| !n.is_empty() && n.chars().all(|c| c.is_ascii_digit()))?;
            // "24/12/2031 11:56 NZDT": the letters only say whether it is summer time.
            let when = cell(row, "date")?;
            let when = when.rsplit_once(' ').filter(|w| w.1.starts_with("NZ")).map_or(when.as_str(), |w| w.0);
            Some(Announcement {
                id: format!("nzx:{id}"),
                symbol: symbol(&cell(row, "code")?, "NZ")?,
                at: time(when, "%d/%m/%Y %H:%M", Tz::Pacific__Auckland)?,
                title: cell(row, "title").filter(|t| !t.is_empty())?,
                sort: cell(row, "type").unwrap_or_default(),
                sensitive: row.contains("class=\"flag PS\""),
            })
        })
        .collect()
}

/// A list from the ASX: every company's for a day, or with `of` one company's (whose list doesn't
/// repeat its code).
pub fn parse_asx(html: &str, of: Option<&str>) -> Vec<Announcement> {
    html.split("<tr")
        .filter_map(|row| {
            let (before, link) = row.split_once("idsId=")?;
            let id: String = link.chars().take_while(char::is_ascii_digit).collect();
            let words = plain(before.split_once('>')?.1);
            let mut words = words.split(' ');
            let symbol = match of {
                Some(s) => s.to_string(),
                None => symbol(words.next()?, "AX")?,
            };
            let when = format!("{} {} {}", words.next()?, words.next()?, words.next()?);
            Some(Announcement {
                id: format!("asx:{id}"),
                symbol,
                at: time(&when, "%d/%m/%Y %I:%M %p", Tz::Australia__Sydney)?,
                title: Some(plain(link.split_once('>')?.1.split("<br").next()?)).filter(|t| !t.is_empty())?,
                sort: String::new(),
                sensitive: before.contains("icon-price-sensitive"),
            })
        })
        .collect()
}

/// A list that came back without a single row: a working day always has some, so the page has
/// changed.
fn some(list: Vec<Announcement>, whose: &str) -> Result<Vec<Announcement>> {
    if list.is_empty() { Err(SourceError::Parse(format!("no announcements on {whose}"))) } else { Ok(list) }
}

pub async fn fetch_nzx(client: &reqwest::Client) -> Result<Vec<Announcement>> {
    noted(&seen::NZX, async { some(parse_nzx(&text(client, &format!("{NZX}/")).await?), "NZX's page") }).await
}

/// Every company's announcements today at the ASX, or on the working day before. Early in the
/// morning, at weekends and on holidays there are none.
pub async fn fetch_asx(client: &reqwest::Client, day_before: bool) -> Result<Vec<Announcement>> {
    noted(&seen::ASX, async {
        let page = text(client, &format!("{ASX_LISTS}/{}.do", if day_before { "prevBusDayAnns" } else { "todayAnns" })).await?;
        let list = parse_asx(&page, None);
        if day_before || !page.contains("nnouncements") { some(list, "the ASX's page") } else { Ok(list) }
    })
    .await
}

/// One company's announcements at the ASX in a year, given under `symbol`, and the name the
/// exchange has for that code.
pub async fn fetch_asx_company(client: &reqwest::Client, code: &str, symbol: &str, year: i32) -> Result<(String, Vec<Announcement>)> {
    noted(&seen::ASX, async {
        if code.is_empty() || !code.chars().all(|c| c.is_ascii_alphanumeric()) {
            return Err(SourceError::BadSymbol(code.into()));
        }
        let page = text(client, &asx_url(code, year)).await?;
        Ok((company_named(&page), parse_asx(&page, Some(symbol))))
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    const NZX_PAGE: &str = r#"<table><tr><th>#</th></tr><tr class="announcement"><td class="index">1</td><td class="id">900001</td><td class="code">ZZQ</td><td class="title"><a href="announcement/900001">Widgets &amp; Sons &gt; trading update</a></td><td class="date"><span title="NZ Time">24/12/2031 11:56 NZDT</span></td><td class="type">MKTUPDTE</td><td class="flags"><ul class="flags"><span class="flag PS" title="Material or Prescribed announcements"><span>P</span></span></ul></td></tr><tr class="announcement"><td class="index">2</td><td class="id">900002</td><td class="code">ZZR010</td><td class="title"><a href="announcement/900002">Interest rate set</a></td><td class="date"><span title="NZ Time">02/07/2031 08:30 NZST</span></td><td class="type">GENERAL</td><td class="flags"><span class="na">―</span></td></tr><tr class="announcement"><td class="id">not one</td></tr></table>"#;

    #[test]
    fn reads_the_nzx_page() {
        let a = parse_nzx(NZX_PAGE);
        assert_eq!(a.len(), 2);
        assert_eq!((a[0].id.as_str(), a[0].symbol.as_str(), a[0].title.as_str(), a[0].sort.as_str(), a[0].sensitive), ("nzx:900001", "ZZQ.NZ", "Widgets & Sons > trading update", "MKTUPDTE", true));
        // Summer time is 13 hours ahead of London, winter 12.
        assert_eq!(chrono::DateTime::from_timestamp(a[0].at, 0).unwrap().to_rfc3339(), "2031-12-23T22:56:00+00:00");
        assert_eq!(chrono::DateTime::from_timestamp(a[1].at, 0).unwrap().to_rfc3339(), "2031-07-01T20:30:00+00:00");
        assert!(!a[1].sensitive && a[1].symbol == "ZZR010.NZ");
        assert!(some(parse_nzx("<html>Sorry</html>"), "x").is_err());
    }

    fn row(code: &str, mark: &str) -> String {
        format!(
            r#"<tr class="altrow">{code}<td>
            24/12/2031<br><span class="dates-time">2:16 pm</span></td>{mark}<td>
            <a target="_blank" href="/asx/v2/statistics/displayAnnouncement.do?display=pdf&amp;idsId=09000001">
              Widget contract won<br><!-- <span>PDF</span> --><img src="/x.png"><span class="page">2 pages</span></a></td></tr>"#
        )
    }

    #[test]
    fn reads_the_asx_pages() {
        let marked = r#"<td class="pricesens"><img src="/asx/v2/markets/image/icon-price-sensitive.svg" class="pricesens" alt="asterix" title="price sensitive"></td>"#;
        let page = format!("<table><tr><th>ASX Code</th></tr>{}{}</table>", row("<td>ZZQ</td>", marked), row("<td>ZZR</td>", "<td> </td>"));
        let a = parse_asx(&page, None);
        assert_eq!(a.len(), 2);
        assert_eq!((a[0].id.as_str(), a[0].symbol.as_str(), a[0].title.as_str(), a[0].sensitive), ("asx:09000001", "ZZQ.AX", "Widget contract won", true));
        assert_eq!(chrono::DateTime::from_timestamp(a[0].at, 0).unwrap().to_rfc3339(), "2031-12-24T03:16:00+00:00");
        assert!(!a[1].sensitive);
        // A company's own list has no code, and an empty mark still has its class.
        let own = parse_asx(&row("", r#"<td class="pricesens"> </td>"#), Some("ZZQ.NZ"));
        assert_eq!((own[0].symbol.as_str(), own[0].at, own[0].sensitive), ("ZZQ.NZ", a[0].at, false));
    }

    #[test]
    fn opens_only_announcements() {
        assert_eq!(page_of("nzx:900001").as_deref(), Some("https://announcements.nzx.com/announcement/900001"));
        assert!(page_of("asx:09000001").unwrap().ends_with("&idsId=09000001"));
        for bad in ["nzx:", "nzx:1/../x", "http://x", "asx:12 34", "x:1"] {
            assert_eq!(page_of(bad), None, "{bad}");
        }
    }

    #[tokio::test]
    #[ignore = "asks the exchanges"]
    async fn the_real_lists() {
        let c = crate::client();
        let show = |what: &str, l: &[Announcement]| {
            let n = |w| l.iter().filter(|a| a.weight() == w).count();
            use mm_core::announce::Weight::*;
            println!("{what}: {} ({} sensitive, {} news, {} routine)", l.len(), n(Sensitive), n(News), n(Routine));
            for a in l.iter().filter(|a| a.weight() == News).take(60) {
                println!("  {} {} {}", a.symbol, a.about(), a.title);
            }
        };
        show("NZX", &fetch_nzx(&c).await.unwrap());
        show("ASX today", &fetch_asx(&c, false).await.unwrap());
        show("ASX before", &fetch_asx(&c, true).await.unwrap());
        let (name, l) = fetch_asx_company(&c, "BHP", "BHP.AX", 2026).await.unwrap();
        show(&name, &l);
    }
}

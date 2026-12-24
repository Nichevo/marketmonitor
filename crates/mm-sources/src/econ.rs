//! Economic calendar feeds:
//!
//! - ForexFactory's weekly calendar file (this week and next): every major economy's releases
//!   with an impact rating, forecast and previous figure.
//! - interest.co.nz's NZ calendar: New Zealand releases with the actual figure, back for years,
//!   one week per page.
//! - Nager.Date: public holidays by country.
//!
//! All dates become New Zealand dates (holidays keep their own country's date).

use crate::seen::{self, noted};
use crate::{Result, SourceError};
use chrono::{DateTime, Datelike, Duration, NaiveDate, NaiveTime, TimeZone};
use mm_core::calendar::{country_of_currency, nz_date, tz_of, Event, Kind};
use serde::Deserialize;

pub const FF_THIS_WEEK: &str = "https://nfs.faireconomy.media/ff_calendar_thisweek.json";
pub const FF_NEXT_WEEK: &str = "https://nfs.faireconomy.media/ff_calendar_nextweek.json";

#[derive(Deserialize)]
struct FfItem {
    title: String,
    country: String,
    date: String,
    impact: String,
    #[serde(default)]
    forecast: Option<String>,
    #[serde(default)]
    previous: Option<String>,
}

fn some_text(s: Option<String>) -> Option<String> {
    s.map(|x| x.trim().to_string()).filter(|x| !x.is_empty())
}

/// Is this title a central bank rate decision?
pub fn is_rate_decision(title: &str) -> bool {
    let t = title.to_lowercase();
    (t.contains("rate") && (t.contains("cash") || t.contains("funds") || t.contains("main refinancing") || t.contains("policy rate") || t.contains("official bank") || t.contains("overnight")))
        || t.contains("rate decision")
        || t.contains("rate statement")
}

/// Reads a ForexFactory weekly file.
pub fn parse_ff(text: &str) -> Result<Vec<Event>> {
    let items: Vec<FfItem> = serde_json::from_str(text).map_err(|e| SourceError::Parse(e.to_string()))?;
    let mut out = Vec::new();
    for it in items {
        let Ok(when) = DateTime::parse_from_rfc3339(&it.date) else { continue };
        let country = country_of_currency(&it.country);
        let (kind, impact) = match it.impact.as_str() {
            "Holiday" => (Kind::Holiday, 1),
            "High" => (Kind::Data, 3),
            "Medium" => (Kind::Data, 2),
            _ => (Kind::Data, 1),
        };
        let kind = if kind == Kind::Data && is_rate_decision(&it.title) { Kind::Rates } else { kind };
        let mut e = if kind == Kind::Holiday {
            // Holidays carry a made-up time: the country's own date at that time.
            let local = when.with_timezone(&tz_of(&country)).date_naive();
            let title = if it.title.starts_with("Bank Holiday") { format!("{country} {}", it.title) } else { it.title.clone() };
            Event::new(local, &country, &title, kind, impact, "forexfactory")
        } else {
            let mut e = Event::new(nz_date(when.timestamp()), &country, &it.title, kind, impact, "forexfactory");
            // "All day" and tentative items come at midnight New York time.
            if when.time() != NaiveTime::MIN {
                e.at = Some(when.timestamp());
            }
            e
        };
        e.forecast = some_text(it.forecast);
        e.previous = some_text(it.previous);
        out.push(e);
    }
    Ok(out)
}

/// The interest.co.nz page for the week holding `day`.
pub fn ic_url(day: NaiveDate) -> String {
    format!("https://www.interest.co.nz/economic-calendar/{day}")
}

fn strip_tags(s: &str) -> String {
    let mut out = String::new();
    let mut in_tag = false;
    let mut tag = String::new();
    for c in s.chars() {
        match c {
            '<' => {
                in_tag = true;
                tag.clear();
            }
            '>' if in_tag => {
                in_tag = false;
                if tag.to_lowercase().starts_with("br") {
                    out.push(' ');
                }
            }
            _ if in_tag => tag.push(c),
            _ => out.push(c),
        }
    }
    let out = out.replace("&nbsp;", " ").replace("&amp;", "&").replace("&#39;", "'").replace("&#039;", "'").replace("&rsquo;", "\u{2019}").replace("&quot;", "\"").replace("&lt;", "<").replace("&gt;", ">");
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The `<td>` cells of one table row: (raw inner HTML, plain text).
fn cells(row: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let mut rest = row;
    while let Some(i) = rest.find("<td") {
        let after = &rest[i..];
        let Some(open_end) = after.find('>') else { break };
        let body = &after[open_end + 1..];
        let end = body.find("</td>").unwrap_or(body.len());
        out.push((body[..end].to_string(), strip_tags(&body[..end])));
        rest = &body[end..];
    }
    out
}

/// Reads one interest.co.nz week page. `week` is the date the page was asked for; it sets the
/// year of each "Mon Jan 5" date cell. Times on the page are New Zealand times.
pub fn parse_ic(html: &str, week: NaiveDate) -> Vec<Event> {
    let Some(start) = html.find("economic-calendar-table") else { return vec![] };
    let body = &html[start..];
    let body = &body[..body.find("</table>").unwrap_or(body.len())];
    let nz = chrono_tz::Pacific::Auckland;
    let mut out = Vec::new();
    let mut day: Option<NaiveDate> = None;
    for row in body.split("<tr").skip(1) {
        let c = cells(row);
        if c.len() < 7 {
            continue;
        }
        // "Thu Jan 22" (blank when the same day as the row above).
        let words: Vec<&str> = c[0].1.split_whitespace().collect();
        if words.len() >= 3 {
            let found = [week.year() - 1, week.year(), week.year() + 1]
                .into_iter()
                .filter_map(|y| NaiveDate::parse_from_str(&format!("{} {} {y}", words[1], words[2]), "%b %d %Y").ok())
                .min_by_key(|d| (*d - week).num_days().abs());
            if found.is_some() {
                day = found;
            }
        }
        let Some(date) = day else { continue };
        let title = c[3].1.clone();
        if title.is_empty() {
            continue;
        }
        let country = c[2].0.split("/images/").nth(1).and_then(|s| s.split('.').next()).map(|s| s.to_uppercase()).filter(|s| s.len() == 2).unwrap_or_else(|| "NZ".into());
        let country = if country == "UK" { "GB".to_string() } else { country };
        let kind = if is_rate_decision(&title) || title.to_lowercase().contains("ocr") { Kind::Rates } else { Kind::Data };
        let mut e = Event::new(date, &country, &title, kind, if kind == Kind::Rates { 3 } else { 2 }, "interest.co.nz");
        let time = c[1].1.replace(' ', "");
        if let Ok(t) = NaiveTime::parse_from_str(&time.to_uppercase(), "%I:%M%p") {
            if let Some(local) = nz.from_local_datetime(&date.and_time(t)).earliest() {
                e.at = Some(local.timestamp());
            }
        }
        e.actual = Some(c[4].1.clone()).filter(|s| !s.is_empty());
        e.forecast = Some(c[5].1.clone()).filter(|s| !s.is_empty());
        e.previous = Some(c[6].1.clone()).filter(|s| !s.is_empty());
        out.push(e);
    }
    out
}

/// The Thursday of the week holding `day` (interest.co.nz weeks are picked by any day in them).
pub fn ic_week(day: NaiveDate) -> NaiveDate {
    day - Duration::days(day.weekday().num_days_from_monday() as i64) + Duration::days(3)
}

/// Countries whose public holidays the calendar shows.
pub const HOLIDAY_COUNTRIES: [&str; 7] = ["NZ", "AU", "US", "GB", "JP", "CN", "DE"];

pub fn nager_url(year: i32, country: &str) -> String {
    format!("https://date.nager.at/api/v3/PublicHolidays/{year}/{country}")
}

#[derive(Deserialize)]
struct NagerItem {
    date: String,
    name: String,
    #[serde(default)]
    global: bool,
    #[serde(default)]
    types: Vec<String>,
}

/// Reads Nager.Date's holidays: nationwide public holidays only (regional ones are left out).
pub fn parse_nager(text: &str, country: &str) -> Result<Vec<Event>> {
    let items: Vec<NagerItem> = serde_json::from_str(text).map_err(|e| SourceError::Parse(e.to_string()))?;
    let area = if country == "DE" { "EU" } else { country };
    Ok(items
        .into_iter()
        .filter(|i| i.global && (i.types.is_empty() || i.types.iter().any(|t| t == "Public" || t == "Bank")))
        .filter_map(|i| {
            let date = NaiveDate::parse_from_str(&i.date, "%Y-%m-%d").ok()?;
            let label = if country == "DE" { "Germany" } else { country };
            Some(Event::new(date, area, &format!("{label} holiday: {}", i.name), Kind::Holiday, 1, "nager"))
        })
        .collect())
}

async fn get_text(client: &reqwest::Client, url: &str, name: &'static str) -> Result<String> {
    let r = client.get(url).send().await?;
    if !r.status().is_success() {
        return Err(SourceError::Status { source_name: name, status: r.status().as_u16() });
    }
    Ok(r.text().await?)
}

/// One ForexFactory week. Next week's file only appears late in the week: until then it is
/// an empty list.
pub async fn fetch_ff(client: &reqwest::Client, url: &str) -> Result<Vec<Event>> {
    noted(&seen::FOREXFACTORY, async {
        match get_text(client, url, "ForexFactory").await {
            Err(SourceError::Status { status: 404, .. }) if url == FF_NEXT_WEEK => Ok(vec![]),
            r => parse_ff(&r?),
        }
    })
    .await
}

pub async fn fetch_ic(client: &reqwest::Client, week: NaiveDate) -> Result<Vec<Event>> {
    noted(&seen::INTEREST, async {
        Ok(parse_ic(&get_text(client, &ic_url(week), "interest.co.nz").await?, week))
    })
    .await
}

pub async fn fetch_holidays(client: &reqwest::Client, year: i32, country: &str) -> Result<Vec<Event>> {
    noted(&seen::HOLIDAYS, async {
        parse_nager(&get_text(client, &nager_url(year, country), "Nager.Date").await?, country)
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(s: &str) -> NaiveDate {
        NaiveDate::parse_from_str(s, "%Y-%m-%d").unwrap()
    }

    // Made-up answers in each feed's shape.
    const FF: &str = r#"[
      {"title":"Retail Sales m/m","country":"USD","date":"2031-03-04T08:30:00-05:00","impact":"High","forecast":"0.2%","previous":"0.4%"},
      {"title":"Official Cash Rate","country":"NZD","date":"2031-03-04T20:00:00-05:00","impact":"High","forecast":"3.00%","previous":"3.00%"},
      {"title":"Bank Holiday","country":"GBP","date":"2031-03-06T03:00:00-05:00","impact":"Holiday","forecast":"","previous":""},
      {"title":"Bank Holiday","country":"NZD","date":"2031-03-05T15:00:00-05:00","impact":"Holiday","forecast":"","previous":""},
      {"title":"OPEC Meetings","country":"USD","date":"2031-03-07T00:00:00-05:00","impact":"Low","forecast":"","previous":""}
    ]"#;

    #[test]
    fn reads_forexfactory() {
        let ev = parse_ff(FF).unwrap();
        assert_eq!(ev.len(), 5);
        // 15:00 New York on 5 Mar is 6 Mar in New Zealand.
        assert_eq!(ev[3].date, d("2031-03-06"));
        // 08:30 New York on 4 Mar is 02:30 on 5 Mar in Auckland.
        assert_eq!(ev[0].date, d("2031-03-05"));
        assert_eq!((ev[0].impact, ev[0].kind, ev[0].country.as_str()), (3, Kind::Data, "US"));
        assert_eq!(ev[0].forecast.as_deref(), Some("0.2%"));
        assert_eq!(ev[1].kind, Kind::Rates);
        assert_eq!((ev[2].kind, ev[2].date, ev[2].title.as_str()), (Kind::Holiday, d("2031-03-06"), "GB Bank Holiday"));
        assert_eq!(ev[2].forecast, None);
        assert_eq!(ev[4].at, None);
    }

    const IC: &str = r#"<html><table id="economic-calendar-table"><thead><tr><th>Date</th></tr></thead><tbody>
      <tr><td> Tue<br>Jan 6 </td><td> 10:45<br>AM&nbsp; </td><td><img src="/modules/custom/economic_calendar/images/NZ.png"/></td>
        <td><a href="https://example.com/a">Example&#039;s building consents</a></td><td class="center"> -2.1% </td><td class="center">  </td><td class="center"> +1.5% </td><td></td></tr>
      <tr><td> </td><td> 2:00<br>PM&nbsp; </td><td><img src="/modules/custom/economic_calendar/images/NZ.png"/></td>
        <td><a href="https://example.com/b">RBNZ OCR announcement</a></td><td class="center"> 3.00% </td><td class="center"> 3.00% </td><td class="center"> 3.25% </td><td></td></tr>
      <tr><td> Wed<br>Dec 31 </td><td> 8:30<br>AM&nbsp; </td><td><img src="/modules/custom/economic_calendar/images/AU.png"/></td>
        <td>Private sector credit</td><td class="center">  </td><td class="center"> 0.5% </td><td class="center"> 0.6% </td><td></td></tr>
    </tbody></table></html>"#;

    #[test]
    fn reads_interest_week() {
        let ev = parse_ic(IC, d("2031-01-02"));
        assert_eq!(ev.len(), 3);
        assert_eq!((ev[0].date, ev[0].title.as_str()), (d("2031-01-06"), "Example's building consents"));
        assert_eq!(ev[0].actual.as_deref(), Some("-2.1%"));
        assert_eq!(ev[0].forecast, None);
        // The second row has no date cell: same day as the row above. 14:00 NZDT = 01:00 UTC.
        assert_eq!(ev[1].date, d("2031-01-06"));
        assert_eq!(ev[1].kind, Kind::Rates);
        assert_eq!(ev[1].at, Some(chrono::Utc.with_ymd_and_hms(2031, 1, 6, 1, 0, 0).unwrap().timestamp()));
        // "Dec 31" near a January week is the year before.
        assert_eq!((ev[2].date, ev[2].country.as_str()), (d("2030-12-31"), "AU"));
        assert!(parse_ic("<html>nothing</html>", d("2031-01-02")).is_empty());
    }

    #[test]
    fn week_is_thursday() {
        assert_eq!(ic_week(d("2031-01-06")), d("2031-01-09"));
        assert_eq!(ic_week(d("2031-01-12")), d("2031-01-09"));
    }

    #[test]
    fn reads_holidays() {
        let j = r#"[{"date":"2031-02-06","localName":"Day A","name":"Day A","countryCode":"NZ","fixed":true,"global":true,"counties":null,"launchYear":null,"types":["Public"]},
                   {"date":"2031-03-10","localName":"Day B","name":"Regional Day","countryCode":"NZ","fixed":false,"global":false,"counties":["NZ-AUK"],"launchYear":null,"types":["Public"]}]"#;
        let ev = parse_nager(j, "NZ").unwrap();
        assert_eq!(ev.len(), 1);
        assert_eq!((ev[0].kind, ev[0].title.as_str()), (Kind::Holiday, "NZ holiday: Day A"));
    }

    #[test]
    fn rate_titles() {
        assert!(is_rate_decision("Federal Funds Rate"));
        assert!(is_rate_decision("Cash Rate"));
        assert!(is_rate_decision("Main Refinancing Rate"));
        assert!(is_rate_decision("Official Bank Rate"));
        assert!(!is_rate_decision("Unemployment Rate"));
    }
}

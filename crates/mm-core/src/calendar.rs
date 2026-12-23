//! The economic and company calendar: central bank decisions, data releases, public holidays,
//! company results, dividends and splits. Built-in dates for the big central banks (checked
//! against each bank's published schedule), merged with what the data feeds report.

use chrono::{Datelike, Duration, NaiveDate, Weekday};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, PartialOrd, Ord, Hash)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    /// A central bank rate decision.
    Rates,
    /// An economic data release.
    #[default]
    Data,
    /// A public holiday (markets usually shut).
    Holiday,
    /// Company results (earnings).
    Results,
    /// Shares go ex-dividend.
    Dividend,
    /// A share split.
    Split,
    /// Any other company date (annual meeting...).
    Company,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Event {
    /// The New Zealand calendar date of the event (YYYY-MM-DD). Holidays keep their own
    /// country's date.
    pub date: NaiveDate,
    /// The exact time as Unix seconds, when known.
    pub at: Option<i64>,
    /// Two-letter area: NZ, AU, US, EU, GB, JP, CN, CA, CH; or the company's symbol's area.
    pub country: String,
    pub title: String,
    pub kind: Kind,
    /// 1 low, 2 medium, 3 high.
    pub impact: u8,
    pub actual: Option<String>,
    pub forecast: Option<String>,
    pub previous: Option<String>,
    /// Company events: the Yahoo symbol.
    pub symbol: Option<String>,
    /// Where it came from: "built-in", "forexfactory", "interest.co.nz", "nager", "yahoo".
    pub source: String,
    /// False for estimated dates.
    pub confirmed: bool,
}

impl Event {
    pub fn new(date: NaiveDate, country: &str, title: &str, kind: Kind, impact: u8, source: &str) -> Self {
        Event { date, at: None, country: country.into(), title: title.into(), kind, impact, actual: None, forecast: None, previous: None, symbol: None, source: source.into(), confirmed: true }
    }

    /// A key that stays the same when a feed reports the same event again.
    pub fn key(&self) -> String {
        format!("{}|{}|{}|{}|{}", self.source, self.date, self.country, self.symbol.as_deref().unwrap_or(""), norm(&self.title))
    }
}

fn norm(s: &str) -> String {
    s.to_lowercase().chars().filter(|c| c.is_alphanumeric()).collect()
}

fn d(s: &str) -> NaiveDate {
    NaiveDate::parse_from_str(s, "%Y-%m-%d").expect("built-in date")
}

/// Central bank decision dates, as each bank published them (checked Dec 2026). Dates are the
/// bank's local day; [`built_in`] moves them to the New Zealand day.
const RBNZ: &[(&str, bool)] = &[
    ("2026-12-09", true), ("2027-02-10", false), ("2027-03-17", true),
    ("2027-05-05", false), ("2027-06-16", true), ("2027-08-04", false), ("2027-09-15", true), ("2027-10-27", false),
    ("2027-12-08", true), ("2028-02-09", false),
];
const RBA: &[&str] = &["2026-12-08", "2027-02-09", "2027-03-23", "2027-05-04", "2027-06-22", "2027-08-10", "2027-09-28", "2027-11-02", "2027-12-14"];
/// FOMC: the second (decision) day, New York date. The October 2027 meeting is about strategy only,
/// with no decision on rates.
const FED: &[&str] = &["2026-12-09", "2027-01-27", "2027-03-17", "2027-04-28", "2027-06-09", "2027-07-28", "2027-09-15", "2027-11-17"];
const ECB: &[&str] = &["2027-02-04", "2027-03-18", "2027-04-29", "2027-06-10", "2027-07-22", "2027-09-09", "2027-10-28", "2027-12-16"];
/// The Bank of Canada's fixed announcement dates.
const BOC: &[&str] = &["2026-12-09", "2027-01-27", "2027-03-03", "2027-04-28", "2027-06-02", "2027-07-21", "2027-09-08", "2027-10-27", "2027-12-08"];
const BOE: &[&str] = &["2027-02-04", "2027-03-18", "2027-04-29", "2027-06-17", "2027-07-29", "2027-09-16", "2027-11-04", "2027-12-16"];
/// BoJ: the second (decision) day.
const BOJ: &[&str] = &["2026-12-18", "2027-01-22", "2027-03-18", "2027-04-28", "2027-06-11", "2027-07-22", "2027-09-22", "2027-10-29", "2027-12-17"];
/// BLS release days (New York date).
const US_CPI: &[&str] = &["2026-12-10", "2027-01-13", "2027-02-11", "2027-03-10", "2027-04-13", "2027-05-12", "2027-06-10", "2027-07-14", "2027-08-11", "2027-09-14", "2027-10-14", "2027-11-10", "2027-12-10"];
const US_JOBS: &[&str] = &["2026-12-04", "2027-01-08", "2027-02-05", "2027-03-05", "2027-04-02", "2027-05-07", "2027-06-04", "2027-07-02", "2027-08-06", "2027-09-03", "2027-10-08", "2027-11-05", "2027-12-03"];

/// The New Zealand date when it is noon in London.
fn london_noon(day: NaiveDate) -> NaiveDate {
    use chrono::TimeZone;
    let noon = day.and_hms_opt(12, 0, 0).and_then(|t| chrono_tz::Europe::London.from_local_datetime(&t).single());
    noon.map_or(day, |t| nz_date(t.timestamp()))
}

/// The last day the built-in lists cover.
pub fn built_in_until() -> NaiveDate {
    d("2028-02-09")
}

/// The built-in calendar: central bank decisions, US CPI and jobs, and Global Dairy Trade
/// auctions (estimated: first and third Tuesday of each month, results in NZ on the Wednesday).
pub fn built_in(from: NaiveDate, to: NaiveDate) -> Vec<Event> {
    let mut out = Vec::new();
    let mut push = |date: &str, country: &str, title: &str, kind: Kind, impact: u8| {
        // North American and euro area announcements land overnight in New Zealand: the next NZ
        // day. London's come at noon there: 11 pm the same day here in our winter.
        let dt = match country {
            "US" | "CA" | "EU" => d(date) + Duration::days(1),
            "GB" => london_noon(d(date)),
            _ => d(date),
        };
        if dt >= from && dt <= to {
            out.push(Event::new(dt, country, title, kind, impact, "built-in"));
        }
    };
    for (date, mps) in RBNZ {
        push(date, "NZ", if *mps { "RBNZ cash rate decision + Monetary Policy Statement" } else { "RBNZ cash rate decision" }, Kind::Rates, 3);
    }
    for date in RBA {
        push(date, "AU", "RBA cash rate decision", Kind::Rates, 3);
    }
    for date in FED {
        push(date, "US", "Fed (FOMC) rate decision", Kind::Rates, 3);
    }
    for date in ECB {
        push(date, "EU", "ECB rate decision", Kind::Rates, 3);
    }
    for date in BOC {
        push(date, "CA", "Bank of Canada rate decision", Kind::Rates, 3);
    }
    for date in BOE {
        push(date, "GB", "Bank of England rate decision", Kind::Rates, 3);
    }
    for date in BOJ {
        push(date, "JP", "Bank of Japan rate decision", Kind::Rates, 3);
    }
    for date in US_CPI {
        push(date, "US", "US inflation (CPI)", Kind::Data, 3);
    }
    for date in US_JOBS {
        push(date, "US", "US jobs report (payrolls, unemployment)", Kind::Data, 3);
    }
    // Global Dairy Trade: estimated, so flagged as such.
    let mut m = NaiveDate::from_ymd_opt(from.year(), from.month(), 1).unwrap();
    while m <= to {
        for nth in [1u8, 3] {
            if let Some(tue) = NaiveDate::from_weekday_of_month_opt(m.year(), m.month(), Weekday::Tue, nth) {
                let wed = tue + Duration::days(1);
                if wed >= from && wed <= to {
                    let mut e = Event::new(wed, "NZ", "Global Dairy Trade auction results", Kind::Data, 2, "built-in");
                    e.confirmed = false;
                    out.push(e);
                }
            }
        }
        m = if m.month() == 12 { NaiveDate::from_ymd_opt(m.year() + 1, 1, 1).unwrap() } else { NaiveDate::from_ymd_opt(m.year(), m.month() + 1, 1).unwrap() };
    }
    out
}

/// The time zone of an area's markets and statistics offices.
pub fn tz_of(country: &str) -> chrono_tz::Tz {
    use chrono_tz::*;
    match country {
        "NZ" => Pacific::Auckland,
        "AU" => Australia::Sydney,
        "JP" => Asia::Tokyo,
        "CN" => Asia::Shanghai,
        "EU" => Europe::Berlin,
        "GB" => Europe::London,
        "CA" => America::Toronto,
        "CH" => Europe::Zurich,
        _ => America::New_York,
    }
}

/// The New Zealand date of a moment.
pub fn nz_date(ts: i64) -> NaiveDate {
    use chrono::TimeZone;
    chrono_tz::Pacific::Auckland.timestamp_opt(ts, 0).single().map(|t| t.date_naive()).unwrap_or_default()
}

/// Words that mark a release as one of the big ones, whatever the feed says.
fn big_words(title: &str) -> bool {
    let t = title.to_lowercase();
    ["cpi", "inflation", "gdp", "employment change", "non-farm", "nonfarm", "unemployment rate", "cash rate", "rate decision", "monetary policy statement", "payrolls", "labour market", "labor market"]
        .iter()
        .any(|w| t.contains(w))
}

/// Same event reported twice (a feed and the built-in list, or two feeds)?
fn same(a: &Event, b: &Event) -> bool {
    if a.country != b.country || a.symbol != b.symbol || a.kind != b.kind {
        return false;
    }
    if (a.date - b.date).num_days().abs() > 1 {
        return false;
    }
    let (x, y) = (norm(&a.title), norm(&b.title));
    if x == y {
        return a.date == b.date;
    }
    // Rate decisions: one per bank per meeting; results: one per company per report. So any
    // two within a day are the same.
    if a.kind == Kind::Rates || (a.kind == Kind::Results && a.symbol.is_some()) {
        return true;
    }
    // One holiday line per country per day.
    if a.kind == Kind::Holiday {
        return a.date == b.date;
    }
    let words = |s: &str| s.to_lowercase().split(|c: char| !c.is_alphanumeric()).filter(|w| w.len() >= 3).map(str::to_string).collect::<std::collections::HashSet<_>>();
    let (wa, wb) = (words(&a.title), words(&b.title));
    let common = wa.intersection(&wb).count();
    a.date == b.date && common >= 2.min(wa.len()).min(wb.len()).max(1) && (big_words(&a.title) == big_words(&b.title))
}

/// Merges events from several sources: a feed's entry (with a time and figures) replaces the
/// built-in or estimated one for the same event. Sorted by date, then time, then impact.
pub fn merge(mut all: Vec<Event>) -> Vec<Event> {
    // Feeds first, then built-in, so the richer entry wins.
    let rank = |e: &Event| match e.source.as_str() {
        "built-in" => 2,
        // Holiday names from Nager.Date read better than "Bank Holiday".
        "forexfactory" if e.kind == Kind::Holiday => 1,
        _ if !e.confirmed => 3,
        _ => 0,
    };
    all.sort_by_key(|e| (rank(e), std::cmp::Reverse(e.actual.is_some() as u8 + e.at.is_some() as u8)));
    let mut out: Vec<Event> = Vec::new();
    for mut e in all {
        if big_words(&e.title) && e.kind == Kind::Data {
            e.impact = e.impact.max(3);
        }
        if let Some(have) = out.iter_mut().find(|o| same(o, &e)) {
            have.impact = have.impact.max(e.impact);
            if have.at.is_none() {
                have.at = e.at;
            }
            for (mine, theirs) in [(&mut have.actual, &e.actual), (&mut have.forecast, &e.forecast), (&mut have.previous, &e.previous)] {
                if mine.is_none() {
                    mine.clone_from(theirs);
                }
            }
            continue;
        }
        out.push(e);
    }
    out.sort_by(|a, b| (a.date, a.at.unwrap_or(i64::MAX), std::cmp::Reverse(a.impact), &a.title).cmp(&(b.date, b.at.unwrap_or(i64::MAX), std::cmp::Reverse(b.impact), &b.title)));
    out
}

/// The country code for a ForexFactory currency ("NZD" -> "NZ").
pub fn country_of_currency(cur: &str) -> String {
    match cur {
        "NZD" => "NZ",
        "AUD" => "AU",
        "USD" => "US",
        "EUR" => "EU",
        "GBP" => "GB",
        "JPY" => "JP",
        "CNY" => "CN",
        "CAD" => "CA",
        "CHF" => "CH",
        other => other,
    }
    .to_string()
}

/// The area whose economy moves a symbol most: NZ shares follow NZ data, and so on.
pub fn country_of_symbol(symbol: &str) -> &'static str {
    let s = symbol.to_uppercase();
    if s == "^NZ50" || s.starts_with("NZD") {
        return "NZ";
    }
    if s == "^AXJO" || s.starts_with("AUD") {
        return "AU";
    }
    if ["^N225"].contains(&s.as_str()) || s == "JPY=X" {
        return "JP";
    }
    if s == "^FTSE" {
        return "GB";
    }
    if ["^GDAXI", "^STOXX50E"].contains(&s.as_str()) {
        return "EU";
    }
    if s == "^HSI" {
        return "CN";
    }
    match s.rsplit_once('.').map(|(_, x)| x) {
        Some("NZ") => "NZ",
        Some("AX") => "AU",
        Some("T") => "JP",
        Some("L") => "GB",
        Some("DE") | Some("PA") | Some("AS") | Some("MI") | Some("MC") => "EU",
        Some("HK") | Some("SS") | Some("SZ") => "CN",
        Some("TO") => "CA",
        Some("SW") => "CH",
        _ => "US",
    }
}

/// One day of the month grid.
#[derive(Debug, Clone, Serialize)]
pub struct Day {
    pub date: NaiveDate,
    pub in_month: bool,
    pub events: Vec<Event>,
}

/// Weeks (Monday first) covering a month, with each day's events.
pub fn month_grid(year: i32, month: u32, events: &[Event]) -> Vec<Vec<Day>> {
    let first = NaiveDate::from_ymd_opt(year, month, 1).expect("month");
    let start = first - Duration::days(first.weekday().num_days_from_monday() as i64);
    let mut weeks = Vec::new();
    let mut day = start;
    loop {
        let mut week = Vec::new();
        for _ in 0..7 {
            week.push(Day { date: day, in_month: day.month() == month, events: events.iter().filter(|e| e.date == day).cloned().collect() });
            day += Duration::days(1);
        }
        weeks.push(week);
        if day.month() != month || day.year() != year {
            break;
        }
    }
    weeks
}

/// Fills in actual figures the feed left out: the next release of the same figure lists this
/// one's result as its "previous". Returns the events that gained an actual.
pub fn actuals_from_previous(events: &[Event]) -> Vec<Event> {
    let mut by: std::collections::HashMap<(&str, &str), Vec<&Event>> = std::collections::HashMap::new();
    for e in events.iter().filter(|e| e.symbol.is_none() && e.kind == Kind::Data) {
        by.entry((e.country.as_str(), e.title.as_str())).or_default().push(e);
    }
    let mut out = vec![];
    for list in by.values_mut() {
        list.sort_by_key(|e| (e.date, e.at));
        for w in list.windows(2) {
            let (a, b) = (w[0], w[1]);
            let gap = (b.date - a.date).num_days();
            if a.actual.is_none() && b.date > a.date && gap <= 100 {
                if let Some(prev) = b.previous.as_ref().filter(|p| !p.trim().is_empty()) {
                    let mut x = a.clone();
                    x.actual = Some(prev.clone());
                    out.push(x);
                }
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn actuals_carry_back() {
        let d = |y, m, dd| NaiveDate::from_ymd_opt(y, m, dd).unwrap();
        let mut a = Event::new(d(2031, 1, 10), "US", "CPI m/m", Kind::Data, 3, "forexfactory");
        a.previous = Some("0.2%".into());
        let mut b = Event::new(d(2031, 2, 12), "US", "CPI m/m", Kind::Data, 3, "forexfactory");
        b.previous = Some("0.4%".into());
        let mut c = Event::new(d(2031, 2, 12), "US", "Retail Sales m/m", Kind::Data, 2, "forexfactory");
        c.previous = Some("1%".into());
        let mut done = Event::new(d(2030, 12, 10), "US", "CPI m/m", Kind::Data, 3, "forexfactory");
        done.actual = Some("0.1%".into());
        let got = actuals_from_previous(&[b.clone(), a.clone(), c, done]);
        assert_eq!(got.len(), 1);
        assert_eq!(got[0].date, d(2031, 1, 10));
        assert_eq!(got[0].actual.as_deref(), Some("0.4%"));
    }

    #[test]
    fn built_in_covers_banks_and_dairy() {
        let ev = built_in(d("2027-02-01"), d("2027-02-28"));
        assert!(ev.iter().any(|e| e.country == "NZ" && e.kind == Kind::Rates && e.date == d("2027-02-10")));
        // ECB and BoE on 4 Feb in Europe: 5 Feb in New Zealand.
        assert!(ev.iter().any(|e| e.country == "EU" && e.date == d("2027-02-05")));
        assert!(ev.iter().any(|e| e.country == "GB" && e.date == d("2027-02-05")));
        // Noon in London in June is 11 pm the same day in New Zealand.
        assert_eq!((london_noon(d("2027-06-17")), london_noon(d("2027-11-04"))), (d("2027-06-17"), d("2027-11-05")));
        assert!(built_in(d("2027-01-01"), d("2027-01-31")).iter().any(|e| e.country == "CA" && e.date == d("2027-01-28")));
        // GDT: 1st and 3rd Tuesday (2 and 16 Feb 2027), results the next day.
        let gdt: Vec<_> = ev.iter().filter(|e| e.title.contains("Dairy")).map(|e| e.date).collect();
        assert_eq!(gdt, [d("2027-02-03"), d("2027-02-17")]);
        assert!(ev.iter().all(|e| e.date.month() == 2));
    }

    #[test]
    fn feed_replaces_built_in() {
        let mut feed = Event::new(d("2027-01-14"), "US", "CPI m/m", Kind::Data, 3, "forexfactory");
        feed.at = Some(1_800_000_000);
        feed.forecast = Some("0.3%".into());
        let mut feed2 = Event::new(d("2027-01-14"), "US", "CPI y/y", Kind::Data, 3, "forexfactory");
        feed2.forecast = Some("2.9%".into());
        let fed = Event::new(d("2027-01-28"), "US", "Federal Funds Rate", Kind::Rates, 3, "forexfactory");
        let mut all = built_in(d("2027-01-01"), d("2027-01-31"));
        all.extend([feed, feed2, fed]);
        let m = merge(all);
        let cpi: Vec<_> = m.iter().filter(|e| e.date == d("2027-01-14") && e.country == "US").collect();
        // Two feed lines (m/m, y/y) plus the built-in line, which does not share two words with either.
        assert!(cpi.iter().any(|e| e.forecast.as_deref() == Some("0.3%")));
        // The Fed decision is one line, from the feed.
        let fed: Vec<_> = m.iter().filter(|e| e.kind == Kind::Rates && e.country == "US").collect();
        assert_eq!(fed.len(), 1);
        assert_eq!(fed[0].source, "forexfactory");
    }

    #[test]
    fn results_and_holidays_merge() {
        let mut a = Event::new(d("2031-05-21"), "US", "Results", Kind::Results, 3, "yahoo");
        a.symbol = Some("ZZZQ".into());
        let mut b = a.clone();
        b.title = "Results 1Q2032".into();
        b.actual = Some("EPS 1".into());
        let h1 = Event::new(d("2031-12-25"), "NZ", "NZ Bank Holiday", Kind::Holiday, 1, "forexfactory");
        let h2 = Event::new(d("2031-12-25"), "NZ", "NZ holiday: Christmas Day", Kind::Holiday, 1, "nager");
        let m = merge(vec![a, b, h1, h2]);
        assert_eq!(m.len(), 2);
        assert_eq!(m[0].title, "Results 1Q2032");
        assert_eq!(m[1].title, "NZ holiday: Christmas Day");
    }

    #[test]
    fn grid_is_whole_weeks() {
        let g = month_grid(2027, 2, &[Event::new(d("2027-02-10"), "NZ", "RBNZ", Kind::Rates, 3, "built-in")]);
        // Feb 2027 starts on a Monday and has exactly 4 weeks.
        assert_eq!(g.len(), 4);
        assert_eq!(g[0][0].date, d("2027-02-01"));
        assert_eq!(g[1][2].events.len(), 1);
        let g = month_grid(2027, 1, &[]);
        assert_eq!(g[0][0].date, d("2026-12-28"));
        assert!(!g[0][0].in_month);
    }

    #[test]
    fn countries() {
        assert_eq!(country_of_symbol("FPH.NZ"), "NZ");
        assert_eq!(country_of_symbol("NVDA"), "US");
        assert_eq!(country_of_symbol("RHM.DE"), "EU");
        assert_eq!(country_of_currency("NZD"), "NZ");
        // 20:00 UTC on 3 Feb 2027 is 09:00 on 4 Feb in Auckland.
        assert_eq!(nz_date(1801684800), d("2027-02-04"));
    }
}

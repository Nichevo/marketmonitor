//! Announcements made to the New Zealand and Australian exchanges: what each is about, how much
//! it matters, the day it could first move the price, and how often to look for new ones.

use crate::hours::{day_at, exchange_of, Exchange, ASX, NZX};
use chrono::{DateTime, Datelike, Timelike, Utc, Weekday};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Announcement {
    /// The exchange and its number for it: "nzx:123456", "asx:01234567".
    pub id: String,
    pub symbol: String,
    /// Unix seconds.
    pub at: i64,
    pub title: String,
    /// NZX's own word for the kind ("SHINTR"). The ASX list has none.
    #[serde(default)]
    pub sort: String,
    /// The exchange marked it as likely to move the price.
    #[serde(default)]
    pub sensitive: bool,
}

/// How much an announcement matters, least first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Weight {
    /// Fund values, share counts and other paperwork.
    Routine,
    /// Something a person may want to read.
    News,
    /// Marked price sensitive, or trading stopped or started again.
    Sensitive,
}

fn has(title: &str, any: &[&str]) -> bool {
    any.iter().any(|w| title.contains(w))
}

/// Whether the words stand in the title on their own: "nta" is not in "Fontana".
fn word(title: &str, any: &[&str]) -> bool {
    title.split(|c: char| !c.is_alphanumeric() && c != '&').any(|w| any.contains(&w))
}

impl Announcement {
    pub fn exchange(&self) -> &'static str {
        if self.id.starts_with("nzx:") { "NZX" } else { "ASX" }
    }

    /// What it is about, in a word. NZX says some of it; the rest is in the title.
    pub fn about(&self) -> &'static str {
        let t = self.title.to_lowercase();
        let t = t.replace('’', "'");
        if self.sort == "HALT" || has(&t, &["trading halt", "suspension from", "voluntary suspension", "pause in trading", "reinstatement to", "resumption of trading", "suspension of trading"]) {
            "halt"
        } else if self.sort == "SHINTR"
            || has(&t, &["substantial hold", "substantial product", "substantial share", "director's interest", "directors' interest", "directors interest", "director interest", "director & officer", "ongoing disclosure", "disclosure notice", "appendix 3x", "appendix 3y", "appendix 3z", "sph notice"])
            || word(&t, &["d&o"])
        {
            "holders"
        } else if has(&t, &["net tangible asset", "net asset value", "fund update", "estimated distribution", "distribution estimate", "distribution timetable", "daily estimate", "weekly estimate", "unit price", "factsheet", "fact sheet", "investor report", "n-port", "strike change"]) || word(&t, &["nta", "nav"]) {
            "fund"
        } else if has(
            &t,
            &[
                "quotation of securities", "quotation of", "unquoted securities", "cessation of securities", "issue of securities", "cleansing", "section 708a", "capital change", "buy-back", "buyback", "buy back", "own shares", "issue of equity",
                "repurchase of", "performance rights", "share rights", "issue of shares", "shares issued", "listed options", "appendix 2a", "appendix 3b", "appendix 3g", "appendix 3h", "appendix 3c", "despatch", "dispatch of",
            ],
        ) || self.sort == "SECISSUE"
        {
            "shares"
        } else if has(&t, &["half year", "half-year", "first half", "first-half", "second half", "full year", "full-year", "annual report", "interim report", "interim results", "annual results", "quarterly", "appendix 4c", "appendix 4d", "appendix 4e", "appendix 5b", "financial results", "results presentation", "financial statements", "earnings", "guidance", "trading update"]) {
            "results"
        } else if has(&t, &["dividend", "distribution"]) || self.sort == "CORPACT" {
            "dividend"
        } else if has(&t, &["meeting", "proxy"]) || word(&t, &["agm", "asm", "egm"]) {
            "meeting"
        } else if has(&t, &["appoint", "resign", "retire", "chief executive", "chief financial", "new director", "board change", "secretary"]) || word(&t, &["ceo", "cfo"]) || self.sort == "ADMIN" {
            "people"
        } else if has(&t, &["acqui", "takeover", "merger", "scheme of arrangement", "scheme booklet", "divest", "proposal", "capital raising", "placement", "rights offer", "entitlement offer"]) || self.sort == "TRANSACT" || self.sort == "OFFER" {
            "deal"
        } else {
            "news"
        }
    }

    pub fn weight(&self) -> Weight {
        let t = self.title.to_lowercase();
        match self.about() {
            _ if self.sensitive => Weight::Sensitive,
            "halt" => Weight::Sensitive,
            "holders" | "fund" | "shares" => Weight::Routine,
            // A fund's or a bond's payment, the same form every month or quarter.
            "dividend" if t.starts_with("nil ") => Weight::Routine,
            _ if has(&t, &["modern slavery", "governance statement", "appendix 4g", "section 708"]) => Weight::Routine,
            _ => Weight::News,
        }
    }

    /// The trading day whose price it could first move, as days since 1970: the same day, or the
    /// next when that day's trading was over.
    pub fn first_day(&self) -> i64 {
        let ex = exchange_of(&self.symbol);
        let shut = ex.sessions.last().map_or(24 * 60, |s| s.1);
        let late = local(&ex, self.at).is_some_and(|m| m >= shut);
        day_at(&self.symbol, self.at) + i64::from(late)
    }
}

/// Minutes since midnight at the exchange.
fn local(ex: &Exchange, t: i64) -> Option<u32> {
    DateTime::<Utc>::from_timestamp(t, 0).map(|d| d.with_timezone(&ex.tz)).map(|d| d.hour() * 60 + d.minute())
}

/// The change on the day an announcement could first move the price, from daily closes (days
/// since 1970, oldest first). None until there is a close for it, or when the next one is over a
/// week later.
pub fn change_on(closes: &[(i64, f64)], first_day: i64) -> Option<f64> {
    let i = closes.partition_point(|c| c.0 < first_day);
    let (day, close) = *closes.get(i)?;
    let (_, before) = *closes.get(i.checked_sub(1)?)?;
    (day - first_day <= 7 && before > 0.0).then_some(close / before - 1.0)
}

/// Leaves out what a company with shares on both exchanges told both of them: on a day NZX has
/// something from it, NZX's version stays. The Australian ones are there for the days before the
/// app read NZX's list.
pub fn one_exchange(mut all: Vec<Announcement>) -> Vec<Announcement> {
    let nz: Vec<(String, i64)> = all.iter().filter(|a| a.exchange() == "NZX").map(|a| (a.symbol.clone(), a.at)).collect();
    all.retain(|a| a.exchange() == "NZX" || !nz.iter().any(|(s, at)| *s == a.symbol && (at - a.at).abs() < 18 * 3600));
    all.sort_by_key(|a| std::cmp::Reverse(a.at));
    all
}

/// Seconds to wait between two looks at an exchange's list. Companies tell the exchanges from
/// early morning until the evening of a working day; the lists are asked seldom outside that.
pub fn wait(nzx: bool, now: DateTime<Utc>) -> i64 {
    let ex = if nzx { NZX } else { ASX };
    let d = now.with_timezone(&ex.tz);
    match (d.weekday(), d.hour()) {
        (Weekday::Sat | Weekday::Sun, _) => 6 * 3600,
        (_, 8..=17) => 600,
        (_, 7 | 18..=20) => 1800,
        _ => 3 * 3600,
    }
}

/// Whether it is another day at the Australian exchange than at the last look, so that what came
/// after that look is on yesterday's list.
pub fn new_asx_day(last: Option<i64>, now: i64) -> bool {
    let day = |t: i64| DateTime::<Utc>::from_timestamp(t, 0).map(|d| d.with_timezone(&ASX.tz).num_days_from_ce());
    last.is_none_or(|l| day(l) != day(now))
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;
    use chrono_tz::Tz;

    fn made(title: &str, sort: &str, sensitive: bool) -> Announcement {
        Announcement { id: if sort.is_empty() { "asx:1" } else { "nzx:1" }.into(), symbol: "ZZQ.NZ".into(), at: 0, title: title.into(), sort: sort.into(), sensitive }
    }

    #[test]
    fn says_what_it_is_about_and_how_much_it_matters() {
        for (title, sort, sensitive, about, weight) in [
            ("ZZQ NTA 23122031 $2.6300", "MKTUPDTE", false, "fund", Weight::Routine),
            ("Net Asset Value(s)", "MKTUPDTE", false, "fund", Weight::Routine),
            ("Fontana opens a second shop", "GENERAL", false, "news", Weight::News),
            ("Ongoing Disclosure Notice - A Person", "SHINTR", false, "holders", Weight::Routine),
            ("Change of Director’s Interest Notice", "", false, "holders", Weight::Routine),
            ("Becoming a substantial holder", "", false, "holders", Weight::Routine),
            ("Application for quotation of securities - ZZQ", "", false, "shares", Weight::Routine),
            ("Trading Halt of Securities", "HALT", false, "halt", Weight::Sensitive),
            ("Reinstatement to Official Quotation", "", false, "halt", Weight::Sensitive),
            ("Finance Update", "MKTUPDTE", true, "news", Weight::Sensitive),
            ("ZZQ reports a strong first half", "", false, "results", Weight::News),
            ("Half Year Results", "", true, "results", Weight::Sensitive),
            ("Update - Dividend/Distribution - ZZQ", "", false, "dividend", Weight::News),
            ("Nil distribution for the period ending 31 December 2031", "", false, "dividend", Weight::Routine),
            ("Change in Senior Management - Chief Financial Officer", "ADMIN", false, "people", Weight::News),
            ("Update on the offer for a warehouse", "TRANSACT", true, "deal", Weight::Sensitive),
            ("Notice of Annual Meeting", "GENERAL", false, "meeting", Weight::News),
            ("FY31 Modern Slavery Statement", "", false, "news", Weight::Routine),
        ] {
            let a = made(title, sort, sensitive);
            assert_eq!((a.about(), a.weight()), (about, weight), "{title}");
        }
        assert!(Weight::Routine < Weight::News && Weight::News < Weight::Sensitive);
    }

    fn nz(y: i32, m: u32, d: u32, h: u32, min: u32) -> i64 {
        Tz::Pacific__Auckland.with_ymd_and_hms(y, m, d, h, min, 0).unwrap().timestamp()
    }

    #[test]
    fn finds_the_day_it_could_move() {
        let mut a = made("x", "GENERAL", true);
        a.at = nz(2031, 3, 5, 8, 30);
        let day = a.first_day();
        assert_eq!(day, day_at("ZZQ.NZ", a.at));
        a.at = nz(2031, 3, 5, 17, 9);
        assert_eq!(a.first_day(), day + 1);
        let closes = [(day - 1, 2.0), (day, 2.1), (day + 5, 1.89)];
        assert!((change_on(&closes, day).unwrap() - 0.05).abs() < 1e-9);
        // The next close is a few days on, after a weekend.
        assert!((change_on(&closes, day + 1).unwrap() + 0.1).abs() < 1e-9);
        assert_eq!(change_on(&closes, day + 6), None);
        assert_eq!(change_on(&closes, day - 1), None);
        assert_eq!(change_on(&closes[..2], day - 40), None);
    }

    #[test]
    fn keeps_one_of_two_exchanges() {
        let one = |id: &str, symbol: &str, at: i64| Announcement { id: id.into(), symbol: symbol.into(), at, title: "x".into(), sort: String::new(), sensitive: false };
        let got = one_exchange(vec![one("asx:1", "ZZQ.NZ", 1000), one("nzx:2", "ZZQ.NZ", 400_000), one("asx:3", "ZZQ.NZ", 402_000), one("asx:4", "ZZR.AX", 402_000)]);
        assert_eq!(got.iter().map(|a| a.id.as_str()).collect::<Vec<_>>(), ["asx:4", "nzx:2", "asx:1"]);
    }

    #[test]
    fn asks_often_only_when_companies_speak() {
        let at = |d: u32, h: u32| DateTime::<Utc>::from_timestamp(nz(2031, 3, d, h, 15), 0).unwrap();
        assert_eq!(wait(true, at(5, 9)), 600);
        assert_eq!(wait(true, at(5, 19)), 1800);
        assert_eq!(wait(true, at(5, 2)), 3 * 3600);
        assert_eq!(wait(true, at(8, 11)), 6 * 3600);
        // Sydney is two hours behind.
        assert_eq!(wait(false, at(5, 9)), 1800);
        assert!(new_asx_day(None, 0));
        assert!(new_asx_day(Some(nz(2031, 3, 5, 16, 0)), nz(2031, 3, 6, 8, 0)));
        assert!(!new_asx_day(Some(nz(2031, 3, 5, 9, 0)), nz(2031, 3, 5, 16, 0)));
    }
}

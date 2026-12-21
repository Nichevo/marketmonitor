//! Whether a market is open, from each exchange's regular hours in its own time zone (so
//! daylight saving is handled). Weekends are closed; public holidays are not yet included.

use chrono::{DateTime, Datelike, NaiveTime, TimeZone, Timelike, Utc, Weekday};
use chrono_tz::Tz;
use serde::Serialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum Kind {
    Shares,
    /// Currencies trade from Sunday evening to Friday evening New York time.
    Fx,
    /// Futures: Sunday 6 pm to Friday 5 pm New York time, with a one-hour break each day.
    Futures,
    /// Crypto never closes.
    AllDay,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Exchange {
    pub code: &'static str,
    pub name: &'static str,
    #[serde(skip)]
    pub tz: Tz,
    /// Weekday sessions as minutes after local midnight.
    #[serde(skip)]
    pub sessions: &'static [(u32, u32)],
    pub kind: Kind,
}

const fn hm(h: u32, m: u32) -> u32 {
    h * 60 + m
}

macro_rules! ex {
    ($code:expr, $name:expr, $tz:expr, $kind:expr, [$($s:expr),*]) => {
        Exchange { code: $code, name: $name, tz: $tz, sessions: &[$($s),*], kind: $kind }
    };
}

pub const NZX: Exchange = ex!("NZX", "NZX", Tz::Pacific__Auckland, Kind::Shares, [(hm(10, 0), hm(16, 45))]);
pub const ASX: Exchange = ex!("ASX", "ASX", Tz::Australia__Sydney, Kind::Shares, [(hm(10, 0), hm(16, 0))]);
pub const US: Exchange = ex!("US", "New York", Tz::America__New_York, Kind::Shares, [(hm(9, 30), hm(16, 0))]);
pub const LSE: Exchange = ex!("LSE", "London", Tz::Europe__London, Kind::Shares, [(hm(8, 0), hm(16, 30))]);
pub const XETRA: Exchange = ex!("XETRA", "Frankfurt", Tz::Europe__Berlin, Kind::Shares, [(hm(9, 0), hm(17, 30))]);
pub const EURONEXT: Exchange = ex!("EURONEXT", "Euronext", Tz::Europe__Paris, Kind::Shares, [(hm(9, 0), hm(17, 30))]);
pub const TOKYO: Exchange = ex!("TSE", "Tokyo", Tz::Asia__Tokyo, Kind::Shares, [(hm(9, 0), hm(11, 30)), (hm(12, 30), hm(15, 30))]);
pub const HK: Exchange = ex!("HKEX", "Hong Kong", Tz::Asia__Hong_Kong, Kind::Shares, [(hm(9, 30), hm(12, 0)), (hm(13, 0), hm(16, 0))]);
pub const TAIWAN: Exchange = ex!("TWSE", "Taiwan", Tz::Asia__Taipei, Kind::Shares, [(hm(9, 0), hm(13, 30))]);
pub const KOREA: Exchange = ex!("KRX", "Seoul", Tz::Asia__Seoul, Kind::Shares, [(hm(9, 0), hm(15, 30))]);
pub const CHINA: Exchange = ex!("SSE", "Shanghai", Tz::Asia__Shanghai, Kind::Shares, [(hm(9, 30), hm(11, 30)), (hm(13, 0), hm(15, 0))]);
pub const INDIA: Exchange = ex!("NSE", "Mumbai", Tz::Asia__Kolkata, Kind::Shares, [(hm(9, 15), hm(15, 30))]);
pub const TORONTO: Exchange = ex!("TSX", "Toronto", Tz::America__Toronto, Kind::Shares, [(hm(9, 30), hm(16, 0))]);
pub const FX: Exchange = ex!("FX", "Currencies", Tz::America__New_York, Kind::Fx, []);
pub const FUTURES: Exchange = ex!("FUT", "Futures", Tz::America__New_York, Kind::Futures, []);
pub const CRYPTO: Exchange = ex!("CRYPTO", "Crypto", Tz::UTC, Kind::AllDay, []);

/// The exchange a Yahoo symbol trades on; New York hours for anything else.
pub fn exchange_of(symbol: &str) -> Exchange {
    let s = symbol.to_uppercase();
    match s.as_str() {
        "^NZ50" => return NZX,
        "^AXJO" | "^AORD" => return ASX,
        "^FTSE" => return LSE,
        "^GDAXI" | "^STOXX50E" => return XETRA,
        "^FCHI" => return EURONEXT,
        "^N225" => return TOKYO,
        "^HSI" => return HK,
        "^TWII" => return TAIWAN,
        "^KS11" => return KOREA,
        "^GSPTSE" => return TORONTO,
        "^NSEI" | "^BSESN" => return INDIA,
        _ => {}
    }
    if s.ends_with("=X") {
        return FX;
    }
    if s.ends_with("=F") {
        return FUTURES;
    }
    if s.ends_with("-USD") || s.ends_with("-NZD") {
        return CRYPTO;
    }
    match s.rsplit_once('.').map(|(_, x)| x) {
        Some("NZ") => NZX,
        Some("AX") => ASX,
        Some("L") => LSE,
        Some("DE") | Some("F") => XETRA,
        Some("PA") | Some("AS") | Some("BR") => EURONEXT,
        Some("T") => TOKYO,
        Some("HK") => HK,
        Some("TW") | Some("TWO") => TAIWAN,
        Some("KS") | Some("KQ") => KOREA,
        Some("SS") | Some("SZ") => CHINA,
        Some("NS") | Some("BO") => INDIA,
        Some("TO") | Some("V") => TORONTO,
        _ => US,
    }
}

/// The market a symbol belongs to, for grouping a watchlist: a country for shares, or
/// Currencies, Futures, Crypto.
pub fn market_name(symbol: &str) -> &'static str {
    // Private companies' estimated prices.
    if symbol.to_uppercase().ends_with(".PVT") {
        return "Private";
    }
    match exchange_of(symbol).code {
        "NZX" => "New Zealand",
        "ASX" => "Australia",
        "US" => "United States",
        "LSE" => "United Kingdom",
        "XETRA" | "EURONEXT" => "Europe",
        "TSE" => "Japan",
        "HKEX" => "Hong Kong",
        "TWSE" => "Taiwan",
        "KRX" => "Korea",
        "SSE" => "China",
        "NSE" => "India",
        "TSX" => "Canada",
        "FX" => "Currencies",
        "FUT" => "Futures",
        _ => "Crypto",
    }
}

/// Whether the exchange is in a trading session at `now`.
pub fn is_open(ex: &Exchange, now: DateTime<Utc>) -> bool {
    let local = now.with_timezone(&ex.tz);
    let wd = local.weekday();
    let mins = local.hour() * 60 + local.minute();
    match ex.kind {
        Kind::AllDay => true,
        Kind::Fx => match wd {
            Weekday::Sat => false,
            Weekday::Sun => mins >= hm(17, 0),
            Weekday::Fri => mins < hm(17, 0),
            _ => true,
        },
        Kind::Futures => match wd {
            Weekday::Sat => false,
            Weekday::Sun => mins >= hm(18, 0),
            Weekday::Fri => mins < hm(17, 0),
            _ => !(hm(17, 0)..hm(18, 0)).contains(&mins),
        },
        Kind::Shares => {
            !matches!(wd, Weekday::Sat | Weekday::Sun) && ex.sessions.iter().any(|(a, b)| mins >= *a && mins < *b)
        }
    }
}

/// The next moment the open/closed state changes, searched minute by minute up to 4 days ahead
/// (cheap enough: called a few times a minute at most).
pub fn next_change(ex: &Exchange, now: DateTime<Utc>) -> Option<DateTime<Utc>> {
    let open = is_open(ex, now);
    let start = now.with_second(0)?.with_nanosecond(0)?;
    (1..=4 * 24 * 60).map(|m| start + chrono::Duration::minutes(m)).find(|t| is_open(ex, *t) != open)
}

/// Local time of day at the exchange, for display.
pub fn local_time(ex: &Exchange, now: DateTime<Utc>) -> NaiveTime {
    ex.tz.from_utc_datetime(&now.naive_utc()).time()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn utc(s: &str) -> DateTime<Utc> {
        DateTime::parse_from_rfc3339(s).unwrap().with_timezone(&Utc)
    }

    #[test]
    fn suffixes() {
        assert_eq!(exchange_of("FPH.NZ").code, "NZX");
        assert_eq!(exchange_of("BHP.AX").code, "ASX");
        assert_eq!(exchange_of("2330.TW").code, "TWSE");
        assert_eq!(exchange_of("NVDA").code, "US");
        assert_eq!(exchange_of("NZDUSD=X").code, "FX");
        assert_eq!(exchange_of("GC=F").code, "FUT");
        assert_eq!(exchange_of("^NZ50").code, "NZX");
        assert_eq!(exchange_of("BTC-USD").code, "CRYPTO");
        assert_eq!(exchange_of("000300.SS").code, "SSE");
        assert_eq!(exchange_of("^NSEI").code, "NSE");
        assert_eq!(market_name("FPH.NZ"), "New Zealand");
        assert_eq!(market_name("NVDA"), "United States");
        assert_eq!(market_name("ASML.AS"), "Europe");
        assert_eq!(market_name("NZDUSD=X"), "Currencies");
    }

    #[test]
    fn nzx_hours_with_daylight_saving() {
        // Monday 21 Dec 2026, NZDT (UTC+13). 10:30 local = 21:30 UTC Sunday.
        assert!(is_open(&NZX, utc("2026-12-20T21:30:00Z")));
        // 17:00 local = 04:00 UTC: closed.
        assert!(!is_open(&NZX, utc("2026-12-21T04:00:00Z")));
        // Saturday.
        assert!(!is_open(&NZX, utc("2026-12-25T23:00:00Z")));
    }

    #[test]
    fn new_york_in_winter_and_summer() {
        // 10:00 EST = 15:00 UTC in December.
        assert!(is_open(&US, utc("2026-12-21T15:00:00Z")));
        assert!(!is_open(&US, utc("2026-12-21T14:00:00Z")));
        // 10:00 EDT = 14:00 UTC in July.
        assert!(is_open(&US, utc("2026-07-14T14:00:00Z")));
    }

    #[test]
    fn tokyo_lunch_break() {
        // 12:00 JST = 03:00 UTC.
        assert!(!is_open(&TOKYO, utc("2026-12-21T03:00:00Z")));
        assert!(is_open(&TOKYO, utc("2026-12-21T02:00:00Z")));
    }

    #[test]
    fn fx_weekend() {
        assert!(!is_open(&FX, utc("2026-12-19T12:00:00Z"))); // Saturday
        assert!(is_open(&FX, utc("2026-12-21T12:00:00Z"))); // Monday
    }

    #[test]
    fn next_change_for_nzx_is_close_time() {
        let t = next_change(&NZX, utc("2026-12-20T21:30:00Z")).unwrap();
        assert_eq!(t, utc("2026-12-21T03:45:00Z")); // 16:45 NZDT
    }
}

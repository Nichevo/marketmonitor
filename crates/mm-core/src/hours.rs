//! Whether a market is open, from each exchange's regular hours in its own time zone (so
//! daylight saving is handled). Weekends are closed. Public holidays aren't known here: see
//! [`crate::tape::trading`], which tells one by its old prices.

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
pub const ZURICH: Exchange = ex!("SIX", "Zurich", Tz::Europe__Zurich, Kind::Shares, [(hm(9, 0), hm(17, 30))]);
pub const MILAN: Exchange = ex!("MIL", "Milan", Tz::Europe__Rome, Kind::Shares, [(hm(9, 0), hm(17, 30))]);
pub const MADRID: Exchange = ex!("BME", "Madrid", Tz::Europe__Madrid, Kind::Shares, [(hm(9, 0), hm(17, 30))]);
pub const VIENNA: Exchange = ex!("VIE", "Vienna", Tz::Europe__Vienna, Kind::Shares, [(hm(9, 0), hm(17, 30))]);
pub const LISBON: Exchange = ex!("ELI", "Lisbon", Tz::Europe__Lisbon, Kind::Shares, [(hm(8, 0), hm(16, 30))]);
pub const DUBLIN: Exchange = ex!("ISE", "Dublin", Tz::Europe__Dublin, Kind::Shares, [(hm(8, 0), hm(16, 30))]);
pub const STOCKHOLM: Exchange = ex!("STO", "Stockholm", Tz::Europe__Stockholm, Kind::Shares, [(hm(9, 0), hm(17, 30))]);
pub const COPENHAGEN: Exchange = ex!("CPH", "Copenhagen", Tz::Europe__Copenhagen, Kind::Shares, [(hm(9, 0), hm(17, 0))]);
pub const HELSINKI: Exchange = ex!("HEL", "Helsinki", Tz::Europe__Helsinki, Kind::Shares, [(hm(10, 0), hm(18, 30))]);
pub const OSLO: Exchange = ex!("OSL", "Oslo", Tz::Europe__Oslo, Kind::Shares, [(hm(9, 0), hm(16, 30))]);
pub const SINGAPORE: Exchange = ex!("SGX", "Singapore", Tz::Asia__Singapore, Kind::Shares, [(hm(9, 0), hm(12, 0)), (hm(13, 0), hm(17, 0))]);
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
        "^FCHI" | "^AEX" | "^BFX" => return EURONEXT,
        "^SSMI" => return ZURICH,
        "^IBEX" => return MADRID,
        "^STI" => return SINGAPORE,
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
        // Simplicity's funds have prices by date in New Zealand.
        Some("NZ") | Some("SIMP") => NZX,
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
        Some("SW") => ZURICH,
        Some("MI") => MILAN,
        Some("MC") => MADRID,
        Some("VI") => VIENNA,
        Some("LS") => LISBON,
        Some("IR") => DUBLIN,
        Some("ST") => STOCKHOLM,
        Some("CO") => COPENHAGEN,
        Some("HE") => HELSINKI,
        Some("OL") => OSLO,
        Some("SI") => SINGAPORE,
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
        "XETRA" | "EURONEXT" | "SIX" | "MIL" | "BME" | "VIE" | "ELI" | "ISE" | "STO" | "CPH" | "HEL" | "OSL" => "Europe",
        "SGX" => "Singapore",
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

/// When the trading day that holds a moment started, as daily bars are stamped: the exchange's
/// opening time on its own date, or midnight UTC where trading goes on around the clock.
pub fn day_start(symbol: &str, t: i64) -> i64 {
    let ex = exchange_of(symbol);
    let midnight = t - t.rem_euclid(86_400);
    let Some((open, _)) = ex.sessions.first() else { return midnight };
    let local = DateTime::<Utc>::from_timestamp(t, 0).unwrap_or_default().with_timezone(&ex.tz).date_naive();
    local.and_hms_opt(open / 60, open % 60, 0).and_then(|x| ex.tz.from_local_datetime(&x).earliest()).map_or(midnight, |x| x.timestamp())
}

/// How long after its start a symbol's daily bar runs: the length of the trading day, or a whole
/// day where trading goes on around the clock.
pub fn day_length(symbol: &str) -> i64 {
    let s = exchange_of(symbol).sessions;
    match (s.first(), s.last()) {
        (Some(a), Some(b)) => i64::from(b.1 - a.0) * 60,
        _ => 86_400,
    }
}

/// The trading date of a price at `t`, as days since 1970: the exchange's own date. Daily bars for
/// currencies start at midnight in London, which is 23:00 UTC in its summer.
pub fn day_at(symbol: &str, t: i64) -> i64 {
    let ex = exchange_of(symbol);
    let tz = if ex.kind == Kind::Fx { Tz::Europe__London } else { ex.tz };
    DateTime::<Utc>::from_timestamp(t, 0).map_or(0, |d| i64::from(d.with_timezone(&tz).num_days_from_ce()) - 719_163)
}

/// The start of each `step`-second bar of a trading day (days since 1970), as Yahoo stamps them.
/// Empty at weekends, except where trading never stops.
pub fn slots(symbol: &str, day: i64, step: i64) -> Vec<i64> {
    let ex = exchange_of(symbol);
    if ex.kind != Kind::AllDay && (day + 3).rem_euclid(7) >= 5 {
        return vec![];
    }
    // Six in the morning UTC is on the same date from New York to Auckland.
    let start = day_start(symbol, day * 86_400 + 6 * 3600);
    let open = |t: &i64| DateTime::<Utc>::from_timestamp(*t, 0).is_some_and(|t| is_open(&ex, t));
    (start..start + day_length(symbol)).step_by(step.max(60) as usize).filter(open).collect()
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
        for s in ["ZZZQ.SW", "ZZZQ.ST", "ZZZQ.CO", "ZZZQ.HE", "ZZZQ.OL", "ZZZQ.MI", "ZZZQ.MC", "ZZZQ.VI", "ZZZQ.LS", "ZZZQ.IR"] {
            assert_eq!(market_name(s), "Europe", "{s}");
            // 10:00 in Zurich in winter: open across Europe, hours before New York.
            assert!(is_open(&exchange_of(s), utc("2026-12-21T09:00:00Z")), "{s}");
        }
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
    fn a_price_falls_on_the_exchanges_own_date() {
        use crate::bars::trading_day;
        // Friday 18 December 2026 is day 20805.
        let fri = 20_805 * 86_400;
        // New York: the bar at its open and the last price at 4 pm are both Friday's.
        assert_eq!((trading_day(fri + 52_200), day_at("ZZZQ", fri + 75_600)), (20_805, 20_805));
        // Auckland opens on Thursday evening UTC and closes early on Friday.
        assert_eq!((trading_day(fri - 10_800), day_at("ZZZQ.NZ", fri - 7_200), day_at("ZZZQ.NZ", fri + 13_500)), (20_805, 20_805, 20_805));
        assert_eq!(day_at("NZDUSD=X", fri + 40_000), 20_805);
        // The last hour before midnight in London: still the same day in winter, the next in summer.
        assert_eq!((day_at("NZDUSD=X", 20_818 * 86_400 - 1800), day_at("NZDUSD=X", 20_650 * 86_400 - 1800)), (20_817, 20_650));
    }

    #[test]
    fn bars_of_a_day() {
        // Tuesday 22 December 2026.
        let day = utc("2026-12-22T00:00:00Z").timestamp() / 86_400;
        let us = slots("ZZZQ", day, 900);
        assert_eq!((us.len(), us[0], us[25]), (26, utc("2026-12-22T14:30:00Z").timestamp(), utc("2026-12-22T20:45:00Z").timestamp()));
        let nz = slots("ZZZQ.NZ", day, 3600);
        assert_eq!((nz.len(), nz[0]), (7, utc("2026-12-21T21:00:00Z").timestamp()));
        // Tokyo's lunch is left out, and so are weekends.
        assert_eq!(slots("ZZZQ.T", day, 1800).len(), 11);
        assert!(slots("ZZZQ", day + 4, 900).is_empty());
        assert_eq!(slots("BTC-USD", day + 4, 3600).len(), 24);
    }

    #[test]
    fn trading_days_have_a_length() {
        assert_eq!(day_length("NVDA"), 23_400);
        assert_eq!(day_length("^N225"), 23_400);
        assert_eq!(day_length("NZDUSD=X"), 86_400);
        // The close in New York and Auckland belongs to the bar stamped at that day's open.
        assert_eq!(day_start("NVDA", utc("2026-12-22T21:00:01Z").timestamp()), utc("2026-12-22T14:30:00Z").timestamp());
        assert_eq!(day_start("^NZ50", utc("2026-12-22T03:45:00Z").timestamp()), utc("2026-12-21T21:00:00Z").timestamp());
        assert_eq!(day_start("BTC-USD", utc("2026-12-22T03:45:00Z").timestamp()), utc("2026-12-22T00:00:00Z").timestamp());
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

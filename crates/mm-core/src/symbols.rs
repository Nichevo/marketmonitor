//! Ticker formats. Watchlists hold tickers the way people write them (TPE:2330, PEB.NZX,
//! "AVGO US Equity"); prices are looked up with Yahoo Finance symbols (2330.TW, PEB.NZ, AVGO).
//! Same rules as the finance dashboard's `priceSymbol`.

/// Exchange codes people use, mapped to Yahoo's suffix ("" = a US listing, no suffix).
const EXCHANGES: &[(&str, &str)] = &[
    ("NASDAQ", ""), ("NYSE", ""), ("NYSEARCA", ""), ("NYSEAMERICAN", ""), ("AMEX", ""), ("ARCA", ""), ("BATS", ""), ("CBOE", ""), ("US", ""), ("OTC", ""), ("OTCMKTS", ""),
    ("NZX", "NZ"), ("NZE", "NZ"), ("NZSE", "NZ"), ("NZ", "NZ"),
    ("ASX", "AX"), ("AX", "AX"), ("AU", "AX"),
    ("TPE", "TW"), ("TWSE", "TW"), ("TW", "TW"), ("TT", "TW"), ("TPEX", "TWO"), ("TWO", "TWO"),
    ("LON", "L"), ("LSE", "L"), ("LN", "L"), ("L", "L"),
    ("TYO", "T"), ("TSE", "T"), ("JP", "T"), ("T", "T"),
    ("HKG", "HK"), ("HKEX", "HK"), ("HK", "HK"),
    ("TSX", "TO"), ("TO", "TO"), ("CN", "TO"), ("TSXV", "V"),
    ("AMS", "AS"), ("AS", "AS"), ("NA", "AS"), ("EPA", "PA"), ("PA", "PA"), ("FP", "PA"), ("ETR", "DE"), ("XETRA", "DE"), ("FRA", "F"), ("GR", "DE"), ("DE", "DE"),
    ("EBR", "BR"), ("BRU", "BR"), ("ELI", "LS"), ("BIT", "MI"), ("BME", "MC"), ("HEL", "HE"), ("OSL", "OL"), ("VIE", "VI"),
    ("SHA", "SS"), ("SHG", "SS"), ("SHE", "SZ"), ("NSE", "NS"), ("BOM", "BO"), ("BSE", "BO"), ("KOSDAQ", "KQ"),
    ("SWX", "SW"), ("VTX", "SW"), ("SW", "SW"), ("KRX", "KS"), ("KS", "KS"), ("SGX", "SI"), ("SI", "SI"), ("STO", "ST"), ("ST", "ST"), ("CPH", "CO"), ("CO", "CO"),
];

fn suffix(code: &str) -> Option<&'static str> {
    EXCHANGES.iter().find(|(k, _)| *k == code).map(|(_, v)| *v)
}

/// True for watchlist entries that mean "not listed" (private companies): no price lookups.
pub fn is_unlisted(t: &str) -> bool {
    matches!(t.trim().to_lowercase().as_str(), "private" | "unlisted" | "not listed" | "none" | "n/a" | "na" | "-" | "–" | "—")
}

fn is_code(s: &str, allow_dot: bool) -> bool {
    !s.is_empty() && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || (allow_dot && c == '.'))
}

/// A US share class the way Yahoo writes it: BRK.B is BRK-B.
pub fn us_class(t: &str) -> String {
    match t.rsplit_once('.') {
        Some((code, "A" | "B")) if (1..=5).contains(&code.len()) && code.chars().all(|c| c.is_ascii_uppercase()) => t.replace('.', "-"),
        _ => t.to_string(),
    }
}

/// The Yahoo symbol for a ticker as written, or `None` for an unlisted company.
/// `country` ("NZ", "Australia"...) adds .NZ / .AX to a bare code.
pub fn yahoo_symbol(ticker: &str, country: Option<&str>) -> Option<String> {
    let mut t = ticker.trim().to_uppercase();
    for tail in [" US EQUITY", " EQUITY"] {
        if let Some(s) = t.strip_suffix(tail) {
            t = s.trim().to_string();
            break;
        }
    }
    if t.is_empty() || is_unlisted(&t) {
        return None;
    }
    if t.starts_with('^') || t.contains('=') {
        return Some(t);
    }
    let with = |code: &str, sfx: &str| match sfx {
        "" => us_class(code),
        // Hong Kong's numbers have at least four digits: 5 is 0005.HK.
        "HK" if code.chars().all(|c| c.is_ascii_digit()) => format!("{code:0>4}.HK"),
        _ => format!("{code}.{sfx}"),
    };
    // EXCHANGE:CODE
    if let Some((ex, code)) = t.split_once(':') {
        let code = code.trim();
        if ex.chars().all(|c| c.is_ascii_alphabetic()) && is_code(code, true) {
            if let Some(s) = suffix(ex) {
                return Some(with(code, s));
            }
        }
    }
    // CODE.EXCHANGE or CODE EXCHANGE
    if let Some(pos) = t.rfind(['.', ' ']) {
        let (code, ex) = (&t[..pos], &t[pos + 1..]);
        if is_code(code, false) && ex.chars().all(|c| c.is_ascii_alphabetic()) {
            if let Some(s) = suffix(ex) {
                return Some(with(code, s));
            }
        }
    }
    if t.contains('.') {
        return Some(us_class(&t));
    }
    match country.map(|c| c.trim().to_lowercase()) {
        Some(c) if c == "nz" || c == "new zealand" => Some(format!("{t}.NZ")),
        Some(c) if c == "au" || c == "australia" => Some(format!("{t}.AX")),
        _ => Some(t),
    }
}

/// A symbol is safe to put in a Yahoo URL path.
pub fn is_valid_symbol(s: &str) -> bool {
    let b = s.as_bytes();
    !b.is_empty() && b.len() <= 20 && s.chars().enumerate().all(|(i, c)| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '=') || (i == 0 && c == '^'))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats() {
        let y = |t: &str| yahoo_symbol(t, None);
        assert_eq!(y("TPE:2330").as_deref(), Some("2330.TW"));
        assert_eq!(y("2330.TPE").as_deref(), Some("2330.TW"));
        assert_eq!(y("2330 TT").as_deref(), Some("2330.TW"));
        assert_eq!(y("NZE:PEB").as_deref(), Some("PEB.NZ"));
        assert_eq!(y("PEB.NZX").as_deref(), Some("PEB.NZ"));
        assert_eq!(y("NASDAQ:AMD").as_deref(), Some("AMD"));
        assert_eq!(y("AMD.US").as_deref(), Some("AMD"));
        assert_eq!(y("AVGO US Equity").as_deref(), Some("AVGO"));
        assert_eq!(y("fph.nz").as_deref(), Some("FPH.NZ"));
        assert_eq!(y("RHM.DE").as_deref(), Some("RHM.DE"));
        assert_eq!(y("^NZ50").as_deref(), Some("^NZ50"));
        assert_eq!(y("NZDUSD=X").as_deref(), Some("NZDUSD=X"));
        assert_eq!(y("nvda").as_deref(), Some("NVDA"));
        assert_eq!(y("BRK.B").as_deref(), Some("BRK-B"));
        assert_eq!(y("NYSE:BF.B").as_deref(), Some("BF-B"));
        assert_eq!(y("HKG:5").as_deref(), Some("0005.HK"));
        assert_eq!(y("700.HK").as_deref(), Some("0700.HK"));
        assert_eq!(y("9988 HK").as_deref(), Some("9988.HK"));
        assert_eq!(y("SHA:600000").as_deref(), Some("600000.SS"));
        assert_eq!(y("BIT:ZZZQ").as_deref(), Some("ZZZQ.MI"));
    }

    #[test]
    fn country_adds_suffix() {
        assert_eq!(yahoo_symbol("FPH", Some("NZ")).as_deref(), Some("FPH.NZ"));
        assert_eq!(yahoo_symbol("BHP", Some("Australia")).as_deref(), Some("BHP.AX"));
        assert_eq!(yahoo_symbol("FPH.NZ", Some("Australia")).as_deref(), Some("FPH.NZ"));
    }

    #[test]
    fn unlisted() {
        for t in ["private", "Unlisted", "-", "n/a", ""] {
            assert_eq!(yahoo_symbol(t, None), None, "{t}");
        }
    }

    #[test]
    fn validity() {
        assert!(is_valid_symbol("^NZ50"));
        assert!(is_valid_symbol("BRK-B"));
        assert!(is_valid_symbol("GC=F"));
        assert!(!is_valid_symbol("A/B"));
        assert!(!is_valid_symbol("X^"));
        assert!(!is_valid_symbol(""));
    }
}

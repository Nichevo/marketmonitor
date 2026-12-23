//! Symbols every install follows, whatever is in the watchlists: world share markets and the
//! macro board (currencies, rates, commodities, crypto).

use serde::Serialize;

#[derive(Debug, Clone, Copy, Serialize)]
pub struct Fixed {
    pub symbol: &'static str,
    pub label: &'static str,
    pub group: &'static str,
}

const fn f(symbol: &'static str, label: &'static str, group: &'static str) -> Fixed {
    Fixed { symbol, label, group }
}

pub const MARKETS: &[Fixed] = &[
    f("^NZ50", "NZX 50", "Asia-Pacific"),
    f("^AXJO", "ASX 200", "Asia-Pacific"),
    f("^N225", "Nikkei 225", "Asia-Pacific"),
    f("^HSI", "Hang Seng", "Asia-Pacific"),
    f("^TWII", "Taiwan", "Asia-Pacific"),
    f("^KS11", "KOSPI (Korea)", "Asia-Pacific"),
    f("000300.SS", "CSI 300 (China)", "Asia-Pacific"),
    f("^NSEI", "Nifty 50 (India)", "Asia-Pacific"),
    f("^FTSE", "FTSE 100", "Europe"),
    f("^GDAXI", "DAX", "Europe"),
    f("^STOXX50E", "Euro Stoxx 50", "Europe"),
    f("^GSPC", "S&P 500", "Americas"),
    f("^IXIC", "Nasdaq", "Americas"),
    f("^DJI", "Dow Jones", "Americas"),
    f("^SOX", "Chips (SOX)", "Americas"),
    f("^RUT", "Russell 2000", "Americas"),
    f("ES=F", "S&P futures", "Americas"),
    f("NQ=F", "Nasdaq futures", "Americas"),
    f("^VIX", "VIX (fear)", "Americas"),
];

pub const MACRO: &[Fixed] = &[
    f("NZDUSD=X", "NZD/USD", "Currencies"),
    f("NZDAUD=X", "NZD/AUD", "Currencies"),
    f("AUDUSD=X", "AUD/USD", "Currencies"),
    f("NZDEUR=X", "NZD/EUR", "Currencies"),
    f("NZDGBP=X", "NZD/GBP", "Currencies"),
    f("NZDCNY=X", "NZD/CNY", "Currencies"),
    f("EURUSD=X", "EUR/USD", "Currencies"),
    f("JPY=X", "USD/JPY", "Currencies"),
    f("DX-Y.NYB", "US dollar index", "Currencies"),
    f("^FVX", "US 5-yr yield", "Rates"),
    f("^TNX", "US 10-yr yield", "Rates"),
    f("^TYX", "US 30-yr yield", "Rates"),
    f("^IRX", "US 3-month yield", "Rates"),
    f("GC=F", "Gold", "Commodities"),
    f("SI=F", "Silver", "Commodities"),
    f("BZ=F", "Brent oil", "Commodities"),
    f("CL=F", "WTI oil", "Commodities"),
    f("NG=F", "Natural gas (US)", "Commodities"),
    f("HG=F", "Copper", "Commodities"),
    f("ALI=F", "Aluminium", "Commodities"),
    f("DC=F", "Milk (CME Class III)", "Commodities"),
    f("BTC-USD", "Bitcoin", "Crypto"),
    f("ETH-USD", "Ether", "Crypto"),
];

/// The index a symbol is compared with in the trend read ("vs S&P 500").
pub fn benchmark_for(symbol: &str) -> &'static str {
    let s = symbol.to_uppercase();
    match s.rsplit_once('.').map(|(_, x)| x) {
        _ if s.starts_with('^') || s.ends_with("=X") || s.ends_with("=F") || s.contains("-USD") => "^GSPC",
        Some("NZ") => "^NZ50",
        Some("AX") => "^AXJO",
        Some("T") => "^N225",
        Some("HK") => "^HSI",
        Some("TW") | Some("TWO") => "^TWII",
        Some("KS") | Some("KQ") => "^KS11",
        Some("SS") | Some("SZ") => "000300.SS",
        Some("NS") | Some("BO") => "^NSEI",
        Some("L") => "^FTSE",
        _ if mm_core::hours::market_name(&s) == "Europe" => "^STOXX50E",
        _ => "^GSPC",
    }
}

/// The fixed symbol meant by what someone typed: "NZ50", "nzx 50", "S&P 500" or "FTSE" all
/// mean an index whose Yahoo symbol starts with ^. Anything else comes back unchanged.
pub fn resolve(typed: &str) -> String {
    let t = typed.trim();
    let norm = |s: &str| s.to_uppercase().chars().filter(|c| c.is_ascii_alphanumeric()).collect::<String>();
    let n = norm(t);
    if n.is_empty() {
        return t.to_string();
    }
    for f in MARKETS.iter().chain(MACRO) {
        if f.symbol.eq_ignore_ascii_case(t) {
            return f.symbol.to_string();
        }
    }
    for f in MARKETS.iter().chain(MACRO) {
        let bare = f.symbol.trim_start_matches('^');
        if (f.symbol.starts_with('^') && bare.eq_ignore_ascii_case(t)) || norm(f.label) == n {
            return f.symbol.to_string();
        }
    }
    mm_core::symbols::us_class(&t.to_uppercase())
}

/// The Yahoo form of a market typed by name or without its prefix ("FTSE" -> "^FTSE",
/// "NZ50" -> "^NZ50"), or None for anything else (company tickers stay as typed).
pub fn market_symbol(typed: &str) -> Option<String> {
    let r = resolve(typed);
    (r != typed.trim() && (r.starts_with('^') || r.contains('='))).then_some(r)
}

/// Newsdesk searches for symbols that are not companies (indices, currencies, rates,
/// commodities, crypto): words in the headline, or a country's markets stories.
/// The Newsdesk entity kind for a fixed (non-company) symbol, once Newsdesk follows it.
pub fn news_kind(symbol: &str) -> Option<&'static str> {
    let group = MARKETS.iter().chain(MACRO).find(|x| x.symbol == symbol)?.group;
    Some(match group {
        "Currencies" => "currency",
        "Rates" => "rate",
        "Commodities" => "commodity",
        "Crypto" => "crypto",
        _ => "index",
    })
}

/// Newsdesk article search words for a fixed symbol, used until Newsdesk tags it: whole
/// phrases, so "gold" sports medals and "oil" recipes stay out.
pub fn news_search(symbol: &str) -> Option<&'static str> {
    Some(match symbol {
        "^NZ50" => r#""NZX 50" OR "NZ sharemarket" OR "New Zealand sharemarket" OR "NZ share market" OR "S&P/NZX""#,
        "^AXJO" => r#""ASX 200" OR "Australian shares" OR "Australian sharemarket" OR "ASX200""#,
        "^N225" => r#""Nikkei 225" OR "Nikkei average" OR "Nikkei index" OR "Japanese shares" OR "Tokyo stocks""#,
        "^HSI" => r#""Hang Seng index" OR "Hong Kong stocks" OR "Hong Kong shares""#,
        "^TWII" => r#"TAIEX OR "Taiwan stocks" OR "Taiwan shares" OR "Taiwan stock market""#,
        "^FTSE" => r#""FTSE 100" OR "London stocks" OR "London shares""#,
        "^GDAXI" => r#""DAX index" OR "German DAX" OR "German shares" OR "Frankfurt stocks""#,
        "^STOXX50E" => r#""Euro Stoxx" OR "STOXX 600" OR "European shares" OR "European stocks""#,
        "^KS11" => r#"KOSPI OR "Korean shares" OR "Seoul stocks" OR "South Korean stocks""#,
        "000300.SS" => r#""CSI 300" OR "Shanghai Composite" OR "China stocks" OR "Chinese stocks" OR "mainland stocks""#,
        "^NSEI" => r#""Nifty 50" OR Sensex OR "Indian shares" OR "Indian stocks""#,
        "^GSPC" | "ES=F" => r#""S&P 500" OR "Wall Street" OR "US stocks" OR "stock futures""#,
        "^IXIC" | "NQ=F" => r#""Nasdaq Composite" OR "Nasdaq index" OR "tech-heavy Nasdaq" OR "Nasdaq 100""#,
        "^DJI" => r#""Dow Jones" OR "blue-chip Dow""#,
        "^SOX" => r#""chip stocks" OR chipmakers OR "semiconductor stocks" OR "semiconductor index""#,
        "^RUT" => r#""Russell 2000" OR "small-cap stocks" OR "small caps""#,
        "^VIX" => r#"VIX OR "volatility index" OR "fear gauge""#,
        "NZDUSD=X" | "NZDAUD=X" => r#""New Zealand dollar" OR "kiwi dollar" OR "NZ dollar" OR RBNZ OR "Reserve Bank of New Zealand" OR "Official Cash Rate""#,
        "AUDUSD=X" => r#""Australian dollar" OR "Aussie dollar" OR "Reserve Bank of Australia""#,
        "NZDEUR=X" | "NZDGBP=X" | "NZDCNY=X" => r#""New Zealand dollar" OR "kiwi dollar" OR "NZ dollar""#,
        "EURUSD=X" => r#"euro OR "European Central Bank" OR ECB"#,
        "JPY=X" => r#""Japanese yen" OR "the yen" OR "Bank of Japan" OR BOJ"#,
        "DX-Y.NYB" => r#""dollar index" OR greenback OR "Federal Reserve""#,
        "^TNX" | "^IRX" | "^FVX" | "^TYX" => r#""Treasury yields" OR "bond yields" OR "10-year Treasury" OR "Federal Reserve" OR "Fed rate""#,
        "GC=F" => r#""gold price" OR "gold prices" OR "spot gold" OR bullion OR "gold futures""#,
        "SI=F" => r#""silver price" OR "silver prices" OR "silver futures""#,
        "NG=F" => r#""natural gas prices" OR "natural gas price" OR "Henry Hub" OR LNG"#,
        "ALI=F" => r#"aluminium OR aluminum OR "Tiwai Point""#,
        "DC=F" => r#""dairy prices" OR "milk price" OR "Global Dairy Trade" OR Fonterra"#,
        "BZ=F" | "CL=F" => r#""oil prices" OR "oil price" OR "Brent crude" OR "crude oil" OR OPEC"#,
        "HG=F" => r#""copper price" OR "copper prices" OR "copper futures" OR "LME copper""#,
        "BTC-USD" | "ETH-USD" => r#"bitcoin OR cryptocurrency OR "crypto market""#,
        _ => return None,
    })
}

pub fn label_for(symbol: &str) -> Option<&'static str> {
    MARKETS.iter().chain(MACRO).find(|x| x.symbol == symbol).map(|x| x.label)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_fixed_symbol_has_news_searches() {
        for f in MARKETS.iter().chain(MACRO) {
            assert!(news_search(f.symbol).is_some(), "{}", f.symbol);
            assert!(news_kind(f.symbol).is_some(), "{}", f.symbol);
        }
        assert_eq!(news_kind("NZDUSD=X"), Some("currency"));
        assert_eq!(news_kind("^NZ50"), Some("index"));
        assert_eq!(news_kind("ZZZQ.NZ"), None);
    }

    #[test]
    fn resolves_typed_index_names() {
        assert_eq!(resolve("NZ50"), "^NZ50");
        assert_eq!(resolve("ftse"), "^FTSE");
        assert_eq!(market_symbol("FTSE").as_deref(), Some("^FTSE"));
        assert_eq!(market_symbol("^FTSE"), None);
        assert_eq!(market_symbol("NVDA"), None);
        assert_eq!(resolve("NZX 50"), "^NZ50");
        assert_eq!(resolve("S&P 500"), "^GSPC");
        assert_eq!(resolve("ZZZQ.NZ"), "ZZZQ.NZ");
        assert_eq!(resolve("nzdusd=x"), "NZDUSD=X");
    }

    #[test]
    fn benchmarks() {
        assert_eq!(benchmark_for("FPH.NZ"), "^NZ50");
        assert_eq!(benchmark_for("NVDA"), "^GSPC");
        assert_eq!(benchmark_for("2330.TW"), "^TWII");
        assert_eq!(benchmark_for("^NZ50"), "^GSPC");
        assert_eq!(label_for("GC=F"), Some("Gold"));
    }

    #[test]
    fn fixed_symbols_are_valid() {
        for x in MARKETS.iter().chain(MACRO) {
            assert!(mm_core::symbols::is_valid_symbol(x.symbol), "{}", x.symbol);
        }
    }
}

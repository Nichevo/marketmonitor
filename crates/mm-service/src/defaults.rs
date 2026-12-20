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
    f("^FTSE", "FTSE 100", "Europe"),
    f("^GDAXI", "DAX", "Europe"),
    f("^STOXX50E", "Euro Stoxx 50", "Europe"),
    f("^GSPC", "S&P 500", "Americas"),
    f("^IXIC", "Nasdaq", "Americas"),
    f("^DJI", "Dow Jones", "Americas"),
    f("^SOX", "Chips (SOX)", "Americas"),
    f("^RUT", "Russell 2000", "Americas"),
    f("ES=F", "S&P futures", "Americas"),
    f("^VIX", "VIX (fear)", "Americas"),
];

pub const MACRO: &[Fixed] = &[
    f("NZDUSD=X", "NZD/USD", "Currencies"),
    f("NZDAUD=X", "NZD/AUD", "Currencies"),
    f("AUDUSD=X", "AUD/USD", "Currencies"),
    f("JPY=X", "USD/JPY", "Currencies"),
    f("DX-Y.NYB", "US dollar index", "Currencies"),
    f("^TNX", "US 10-yr yield", "Rates"),
    f("^IRX", "US 3-month yield", "Rates"),
    f("GC=F", "Gold", "Commodities"),
    f("BZ=F", "Brent oil", "Commodities"),
    f("HG=F", "Copper", "Commodities"),
    f("BTC-USD", "Bitcoin", "Crypto"),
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
        Some("TW") => "^TWII",
        Some("L") => "^FTSE",
        Some("DE") | Some("PA") | Some("AS") => "^STOXX50E",
        _ => "^GSPC",
    }
}

pub fn label_for(symbol: &str) -> Option<&'static str> {
    MARKETS.iter().chain(MACRO).find(|x| x.symbol == symbol).map(|x| x.label)
}

#[cfg(test)]
mod tests {
    use super::*;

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

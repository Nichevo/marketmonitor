//! The Economy page's figures that only Worldmodel has, and how the eight economies line up:
//! which indicator holds a row for each country, the inflation targets, and how a figure reads.

use crate::economy::{Indicator, COUNTRIES, INDICATORS};
use mm_core::{brief, econ::Make};

/// A figure for several countries: its key is the country and `row` ("nz_core").
pub(crate) struct More {
    pub row: &'static str,
    /// Country codes, or empty for all eight.
    countries: &'static [&'static str],
    group: &'static str,
    label: &'static str,
    unit: &'static str,
    pub ids: &'static [&'static str],
    pub scale: f64,
    why: &'static str,
}

#[allow(clippy::too_many_arguments)]
const fn m(row: &'static str, countries: &'static [&'static str], group: &'static str, label: &'static str, unit: &'static str, ids: &'static [&'static str], scale: f64, why: &'static str) -> More {
    More { row, countries, group, label, unit, ids, scale, why }
}

const MOOD: &str = "Mood and spending";
const JOBS: &str = "Jobs and growth";
const TRADE: &str = "Housing, trade and debt";

const MORE: &[More] = &[
    m("policy", &["NZ"], "Rates", "OCR", "%", &["rbnz_ocr_m", "bis_policy_rate_m"], 1.0, "The Reserve Bank's Official Cash Rate: floating and short fixed mortgages follow it."),
    m("policy", &["AU", "GB", "JP", "CN", "CA"], "Rates", "Policy rate", "%", &["bis_policy_rate_m"], 1.0, "The central bank's own rate."),
    m("swap", &["NZ"], "Rates", "2-year swap", "%", &["rbnz_swap_2y_m"], 1.0, "What banks pay to fix their own costs for two years: 2-year mortgage rates follow it."),
    m("mort2", &["NZ"], "Rates", "2-year mortgage", "%", &["rbnz_mortgage_2y_m"], 1.0, "The banks' average 2-year fixed rate (Reserve Bank)."),
    m("float", &["NZ"], "Rates", "Floating mortgage", "%", &["rbnz_mortgage_floating_m"], 1.0, "The banks' average floating rate (Reserve Bank)."),
    m("10y", &["CN"], "Rates", "10-year government bond", "%", &["m_bond_10y"], 1.0, "China's long-term borrowing cost."),
    m("core", &["NZ", "AU", "EU", "GB", "JP", "CA"], "Prices", "Core inflation (year)", "%", &["m_core_cpi_yoy"], 1.0, "Inflation without food and energy: the part that central banks can do most about."),
    m("food", &[], "Prices", "Food prices (year)", "%", &["m_food_cpi_yoy"], 1.0, "Food prices against a year earlier."),
    m("energy", &[], "Prices", "Energy prices (year)", "%", &["m_energy_cpi_yoy"], 1.0, "Petrol, power and gas prices against a year earlier."),
    m("petrol", &["NZ"], "Prices", "Petrol (cents a litre)", "", &["nz_petrol_price"], 1.0, "The average petrol price, weekly (MBIE)."),
    m("gdpq", &["US"], JOBS, "GDP growth (quarter)", "%", &["gdp_growth_q"], 1.0, "Growth over the quarter, not at a yearly pace, so it compares with other countries."),
    m("gdp", &["CN"], JOBS, "GDP growth (quarter)", "%", &["gdp_growth_q"], 1.0, "Growth in China's economy over the quarter."),
    m("under", &["NZ"], JOBS, "Underutilisation", "%", &["m_underutilisation"], 1.0, "People without work or who want more of it."),
    m("wage", &["NZ", "US", "AU", "EU", "GB", "JP", "CA"], JOBS, "Pay per worker (year)", "%", &["m_pay_yoy"], 1.0, "Pay per employee against a year earlier. Below inflation, pay buys less."),
    m("bci", &[], MOOD, "Business confidence", "", &["m_bci"], 1.0, "OECD measure: 100 is the long-run average."),
    m("cci", &[], MOOD, "Consumer confidence", "", &["m_cci"], 1.0, "OECD measure: 100 is the long-run average."),
    m("retail", &[], MOOD, "Retail volumes (year)", "%", &["m_retail_yoy"], 1.0, "How much more people bought than a year earlier, after price changes."),
    m("median", &["NZ"], TRADE, "Median house price ($000)", "", &["nzhouse_median_price_m"], 0.001, "The middle sale price, monthly."),
    m("dairy", &["NZ"], TRADE, "Dairy prices (ANZ index)", "", &["anz_dairy"], 1.0, "World prices for the dairy products New Zealand sells."),
    m("export", &["NZ"], TRADE, "Export prices (ANZ index)", "", &["anz_all"], 1.0, "World prices for the commodities New Zealand sells."),
    m("trade", &[], TRADE, "Goods trade balance (US$m)", "", &["m_trade_balance_usd"], 1e-6, "Exports less imports of goods in the month."),
    m("twi", &[], TRADE, "Real exchange rate", "", &["bis_eer_real_m"], 1.0, "The currency against its trading partners, after inflation; 2020 is 100."),
    m("shares", &["NZ", "US", "AU", "GB", "JP", "CN", "CA"], TRADE, "Share prices (year)", "%", &["m_share_prices_yoy"], 1.0, "The share market's change over a year, monthly average."),
    m("debt", &[], TRADE, "Government debt (% of GDP)", "", &["govt_debt_gdp"], 1.0, "What the government owes, yearly (IMF)."),
    m("ca", &[], TRADE, "Current account (% of GDP)", "", &["current_account_gdp"], 1.0, "What the country earns from the world less what it pays, yearly."),
];

impl More {
    fn covers(&self, country: &str) -> bool {
        self.countries.is_empty() || self.countries.contains(&country)
    }
}

/// The Worldmodel-only figure behind a key.
pub(crate) fn more(key: &str) -> Option<&'static More> {
    let (c, row) = key.split_once('_')?;
    MORE.iter().find(|x| x.row == row && x.covers(&c.to_uppercase()))
}

/// Every indicator: the ones FRED also has, then Worldmodel's, a row for each country.
pub fn indicators() -> &'static [Indicator] {
    static ALL: std::sync::LazyLock<Vec<Indicator>> = std::sync::LazyLock::new(|| {
        let mut all = INDICATORS.to_vec();
        for x in MORE {
            for (c, _) in COUNTRIES.iter().filter(|c| x.covers(c.0)) {
                // Made once for the life of the app, so the keys can be plain static text.
                let key: &'static str = Box::leak(format!("{}_{}", c.to_lowercase(), x.row).into_boxed_str());
                all.push(Indicator { key, country: c, group: x.group, label: x.label, series: "", make: Make::Level, unit: x.unit, why: x.why });
            }
        }
        all
    });
    &ALL
}

/// The key figures of the BRIEF view, in order. Countries without one skip it.
pub const KEY_ROWS: &[&str] = &["policy", "swap", "mort2", "10y", "cpi", "core", "unemp", "jobs", "wage", "gdp", "bci", "cci", "median", "dairy", "twi", "trade"];

/// The rows of the COMPARE view: (row, label, unit).
pub const COMPARE_ROWS: &[(&str, &str, &str)] = &[
    ("policy", "Central bank rate", "%"),
    ("cpi", "Inflation (year)", "%"),
    ("core", "Core inflation (year)", "%"),
    ("10y", "10-year government bond", "%"),
    ("gdp", "GDP growth (quarter)", "%"),
    ("unemp", "Unemployment", "%"),
    ("wage", "Pay per worker (year)", "%"),
    ("retail", "Retail volumes (year)", "%"),
    ("bci", "Business confidence", ""),
    ("cci", "Consumer confidence", ""),
    ("shares", "Share prices (year)", "%"),
    ("debt", "Government debt (% of GDP)", ""),
    ("ca", "Current account (% of GDP)", ""),
];

/// The indicator that holds a row for a country: the same thing measured the same way.
pub fn row_key(country: &str, row: &str) -> String {
    match (country, row) {
        ("US", "policy") => "us_fed".into(),
        ("EU", "policy") => "eu_ecb".into(),
        // us_gdp is at a yearly pace.
        ("US", "gdp") => "us_gdpq".into(),
        _ => format!("{}_{row}", country.to_lowercase()),
    }
}

/// The central bank's inflation target; the same number twice when it aims at a point.
pub fn target(country: &str) -> (f64, f64) {
    match country {
        "NZ" | "CA" => (1.0, 3.0),
        "AU" => (2.0, 3.0),
        _ => (2.0, 2.0),
    }
}

/// How a figure reads at a glance: "hot" or "hot2" (running hot, or weak), "cool" (low
/// inflation, or strong), "" for unremarkable.
pub fn tone(country: &str, row: &str, v: f64) -> &'static str {
    let e = brief::Economy { target: target(country), ..Default::default() };
    match row {
        "cpi" | "core" => match e.side(v) {
            1 if v >= 4.0 => "hot2",
            1 => "hot",
            -1 => "cool",
            _ => "",
        },
        "gdp" | "retail" | "shares" if v < 0.0 => "hot",
        "gdp" if v >= 1.0 => "cool",
        "unemp" if v >= 6.0 => "hot",
        "bci" | "cci" if v < 98.0 => "hot",
        "bci" | "cci" if v > 102.0 => "cool",
        "shares" if v >= 10.0 => "cool",
        "debt" if v >= 150.0 => "hot2",
        "debt" if v >= 100.0 => "hot",
        "ca" if v <= -3.0 => "hot",
        "ca" if v >= 3.0 => "cool",
        _ => "",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::economy::{indicator, wm_source};

    #[test]
    fn rows_line_up() {
        for (row, _, unit) in COMPARE_ROWS {
            let got: Vec<&Indicator> = COUNTRIES.iter().filter_map(|c| indicator(&row_key(c.0, row))).collect();
            assert!(got.len() >= 6, "{row}: {}", got.len());
            assert!(got.iter().all(|i| i.unit == *unit), "{row}");
        }
        assert!(KEY_ROWS.iter().all(|r| COUNTRIES.iter().any(|c| indicator(&row_key(c.0, r)).is_some())));
        assert_eq!(wm_source(indicator("nz_median").unwrap()).unwrap().scale, 0.001);
        assert_eq!(wm_source(indicator("cn_policy").unwrap()).unwrap().entity, "CHN");
        assert!(indicator("us_policy").is_none());
    }

    #[test]
    fn tones() {
        assert_eq!(tone("NZ", "cpi", 3.1), "hot");
        assert_eq!(tone("NZ", "cpi", 4.2), "hot2");
        assert_eq!(tone("US", "cpi", 2.4), "");
        assert_eq!(tone("CN", "cpi", 0.4), "cool");
        assert_eq!(tone("JP", "gdp", -0.1), "hot");
        assert_eq!(tone("NZ", "policy", 9.0), "");
    }
}

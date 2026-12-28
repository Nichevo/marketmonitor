//! The Economy page: indicators for eight economies with their whole history (from Worldmodel,
//! or FRED where that is newer; saved in the data folder), a short read of what they add up to
//! and what you might have missed, recent releases against forecast with how the currency and
//! share market moved, and what's next.

use crate::econ_figures::{indicators, more, row_key, target, KEY_ROWS};
use crate::sync::Service;
use chrono::{Datelike, Duration, NaiveDate, Utc};
use mm_core::calendar::{nz_date, Event, Kind};
use mm_core::hours::day_length;
use mm_core::econ::{self, Make, Point, Summary};
pub use mm_core::econ::number;
use mm_sources::{fred, imf, worldmodel, SourceError};
use serde::Serialize;

/// One indicator on the page.
#[derive(Debug, Clone, Copy)]
pub struct Indicator {
    pub key: &'static str,
    pub country: &'static str,
    pub group: &'static str,
    pub label: &'static str,
    /// The FRED series (the `econ_series` setting can swap it); empty when only Worldmodel has it.
    pub series: &'static str,
    pub make: Make,
    pub unit: &'static str,
    pub why: &'static str,
}

#[allow(clippy::too_many_arguments)]
const fn i(key: &'static str, country: &'static str, group: &'static str, label: &'static str, series: &'static str, make: Make, unit: &'static str, why: &'static str) -> Indicator {
    Indicator { key, country, group, label, series, make, unit, why }
}

pub const COUNTRIES: &[(&str, &str)] = &[
    ("NZ", "New Zealand"),
    ("US", "United States"),
    ("AU", "Australia"),
    ("EU", "Euro area"),
    ("GB", "United Kingdom"),
    ("JP", "Japan"),
    ("CN", "China"),
    ("CA", "Canada"),
];

pub const INDICATORS: &[Indicator] = &[
    i("nz_3m", "NZ", "Rates", "3-month rate", "IR3TIB01NZM156N", Make::Level, "%", "What banks lend to each other at for 3 months. Follows the RBNZ's cash rate and where markets think it is going; floating and short fixed mortgages follow it."),
    i("nz_10y", "NZ", "Rates", "10-year government bond", "IRLTLT01NZM156N", Make::Level, "%", "Long-term borrowing cost. Longer fixed mortgages and share valuations follow it."),
    i("nz_cpi", "NZ", "Prices", "Inflation (year)", "NZLCPALTT01CTGYQ", Make::Level, "%", "Prices against a year earlier. The RBNZ aims for 1-3%; above that, rate cuts are less likely."),
    i("nz_house", "NZ", "Prices", "House prices (year)", "QNZN628BIS", Make::Yoy, "%", "Change in house prices over a year (BIS index)."),
    i("nz_unemp", "NZ", "Jobs and growth", "Unemployment", "LRUNTTTTNZQ156S", Make::Level, "%", "Rising unemployment usually means slower spending and earlier rate cuts."),
    i("nz_gdp", "NZ", "Jobs and growth", "GDP growth (quarter)", "NAEXKP01NZQ657S", Make::Level, "%", "Growth in the economy over the quarter. Two falls in a row is a recession."),
    i("us_fed", "US", "Rates", "Fed rate (top of range)", "DFEDTARU", Make::Level, "%", "The Federal Reserve's policy rate. Moves the US dollar and every market."),
    i("us_2y", "US", "Rates", "2-year Treasury", "DGS2", Make::Level, "%", "Where markets think the Fed rate is heading over the next two years."),
    i("us_10y", "US", "Rates", "10-year Treasury", "DGS10", Make::Level, "%", "The world's benchmark long-term rate. When it rises, growth shares usually fall."),
    i("us_cpi", "US", "Prices", "Inflation (year)", "CPIAUCSL", Make::Yoy, "%", "US prices against a year earlier; drives what the Fed does."),
    i("us_core", "US", "Prices", "Core inflation (year)", "CPILFESL", Make::Yoy, "%", "Inflation without food and energy, which the Fed watches most closely."),
    i("us_house", "US", "Prices", "House prices (year)", "CSUSHPINSA", Make::Yoy, "%", "Case-Shiller national home price index, change over a year."),
    i("us_unemp", "US", "Jobs and growth", "Unemployment", "UNRATE", Make::Level, "%", "Part of the monthly jobs report."),
    i("us_jobs", "US", "Jobs and growth", "Jobs added (month)", "PAYEMS", Make::Change, "k", "Jobs added in the month, in thousands: the headline of the US jobs report."),
    i("us_gdp", "US", "Jobs and growth", "GDP growth (annualised)", "A191RL1Q225SBEA", Make::Level, "%", "Quarterly growth, shown at a yearly pace as the US reports it."),
    i("us_mood", "US", "Jobs and growth", "Consumer sentiment", "UMCSENT", Make::Level, "", "University of Michigan survey: how households feel about money and the economy."),
    i("au_3m", "AU", "Rates", "3-month rate", "IR3TIB01AUM156N", Make::Level, "%", "Follows the RBA's cash rate and where markets think it is going."),
    i("au_10y", "AU", "Rates", "10-year government bond", "IRLTLT01AUM156N", Make::Level, "%", "Australia's long-term borrowing cost."),
    i("au_cpi", "AU", "Prices", "Inflation (year)", "AUSCPALTT01CTGYQ", Make::Level, "%", "Prices against a year earlier. The RBA aims for 2-3%."),
    i("au_house", "AU", "Prices", "House prices (year)", "QAUN628BIS", Make::Yoy, "%", "Change in house prices over a year (BIS index)."),
    i("au_unemp", "AU", "Jobs and growth", "Unemployment", "LRUNTTTTAUM156S", Make::Level, "%", "Australia's jobless rate, out monthly."),
    i("au_gdp", "AU", "Jobs and growth", "GDP growth (quarter)", "NAEXKP01AUQ657S", Make::Level, "%", "Growth in the economy over the quarter."),
    i("eu_ecb", "EU", "Rates", "ECB deposit rate", "ECBDFR", Make::Level, "%", "The European Central Bank's main policy rate. Moves the euro."),
    i("eu_3m", "EU", "Rates", "3-month rate", "IR3TIB01EZM156N", Make::Level, "%", "Euro area interbank rate: where markets think the ECB is heading."),
    i("eu_10y", "EU", "Rates", "German 10-year bond", "IRLTLT01DEM156N", Make::Level, "%", "Europe's benchmark long-term rate."),
    i("eu_cpi", "EU", "Prices", "Inflation (year)", "CP0000EZ19M086NEST", Make::Yoy, "%", "Euro area consumer prices (HICP) against a year earlier. The ECB aims for 2%."),
    i("eu_unemp", "EU", "Jobs and growth", "Unemployment", "LRHUTTTTEZM156S", Make::Level, "%", "Euro area jobless rate."),
    i("eu_gdp", "EU", "Jobs and growth", "GDP growth (quarter)", "NAEXKP01EZQ657S", Make::Level, "%", "Growth in the euro area economy over the quarter."),
    i("gb_3m", "GB", "Rates", "3-month rate", "IR3TIB01GBM156N", Make::Level, "%", "Follows the Bank of England's Bank Rate and where markets think it is going."),
    i("gb_10y", "GB", "Rates", "10-year gilt", "IRLTLT01GBM156N", Make::Level, "%", "The UK's long-term borrowing cost."),
    i("gb_cpi", "GB", "Prices", "Inflation (year)", "GBRCPIALLMINMEI", Make::Yoy, "%", "UK consumer prices against a year earlier. The Bank of England aims for 2%."),
    i("gb_unemp", "GB", "Jobs and growth", "Unemployment", "LRHUTTTTGBM156S", Make::Level, "%", "The UK jobless rate."),
    i("gb_gdp", "GB", "Jobs and growth", "GDP growth (quarter)", "NAEXKP01GBQ657S", Make::Level, "%", "Growth in the UK economy over the quarter."),
    i("jp_3m", "JP", "Rates", "3-month rate", "IR3TIB01JPM156N", Make::Level, "%", "Follows the Bank of Japan's policy rate."),
    i("jp_10y", "JP", "Rates", "10-year JGB", "IRLTLT01JPM156N", Make::Level, "%", "Japan's long-term rate; when it rises the yen often firms."),
    i("jp_cpi", "JP", "Prices", "Inflation (year)", "JPNCPIALLMINMEI", Make::Yoy, "%", "Japanese consumer prices against a year earlier. The BOJ aims for 2%."),
    i("jp_unemp", "JP", "Jobs and growth", "Unemployment", "LRUNTTTTJPM156S", Make::Level, "%", "Japan's jobless rate."),
    i("jp_gdp", "JP", "Jobs and growth", "GDP growth (quarter)", "NAEXKP01JPQ657S", Make::Level, "%", "Growth in Japan's economy over the quarter."),
    i("cn_3m", "CN", "Rates", "3-month rate", "IR3TIB01CNM156N", Make::Level, "%", "China's interbank rate; falls when the central bank eases."),
    i("cn_cpi", "CN", "Prices", "Inflation (year)", "CHNCPIALLMINMEI", Make::Yoy, "%", "Chinese consumer prices against a year earlier; near zero means weak demand."),
    i("cn_exports", "CN", "Jobs and growth", "Exports (year)", "XTEXVA01CNM667S", Make::Yoy, "%", "Change in China's exports over a year: a read on world demand."),
    i("ca_3m", "CA", "Rates", "3-month rate", "IR3TIB01CAM156N", Make::Level, "%", "Follows the Bank of Canada's policy rate."),
    i("ca_10y", "CA", "Rates", "10-year bond", "IRLTLT01CAM156N", Make::Level, "%", "Canada's long-term borrowing cost."),
    i("ca_cpi", "CA", "Prices", "Inflation (year)", "CPALCY01CAM661N", Make::Yoy, "%", "Canadian consumer prices against a year earlier. The Bank of Canada aims for 2%."),
    i("ca_unemp", "CA", "Jobs and growth", "Unemployment", "LRUNTTTTCAM156S", Make::Level, "%", "Canada's jobless rate."),
    i("ca_gdp", "CA", "Jobs and growth", "GDP growth (quarter)", "NAEXKP01CAQ657S", Make::Level, "%", "Growth in Canada's economy over the quarter."),
];

/// The currency and share index that show how markets took a country's news.
pub(crate) fn market_pair(country: &str) -> (&'static str, &'static str, &'static str, &'static str) {
    match country {
        "NZ" => ("NZDUSD=X", "NZD", "^NZ50", "NZX 50"),
        "AU" => ("AUDUSD=X", "AUD", "^AXJO", "ASX 200"),
        "EU" => ("EURUSD=X", "EUR", "^STOXX50E", "Euro Stoxx 50"),
        "GB" => ("GBPUSD=X", "GBP", "^FTSE", "FTSE 100"),
        "JP" => ("JPY=X", "USD/JPY", "^N225", "Nikkei"),
        "CN" => ("CNY=X", "USD/CNY", "000001.SS", "Shanghai"),
        "CA" => ("CAD=X", "USD/CAD", "^GSPTSE", "TSX"),
        _ => ("DX-Y.NYB", "USD", "^GSPC", "S&P 500"),
    }
}

pub fn indicator(key: &str) -> Option<&'static Indicator> {
    indicators().iter().find(|x| x.key == key)
}

/// Where Worldmodel keeps an indicator: its figure ids (tried in order), the place, how to turn
/// it into the tile's figure, and a scale (Worldmodel counts payrolls in jobs, the tile in thousands).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WmSource {
    pub ids: &'static [&'static str],
    pub entity: &'static str,
    pub make: Make,
    pub scale: f64,
}

/// Worldmodel's place ids: ISO codes, and its euro-area group.
pub fn wm_entity(country: &str) -> Option<&'static str> {
    Some(match country {
        "NZ" => "NZL",
        "US" => "USA",
        "AU" => "AUS",
        "EU" => "eu",
        "GB" => "GBR",
        "JP" => "JPN",
        "CN" => "CHN",
        "CA" => "CAN",
        _ => return None,
    })
}

pub fn wm_source(ind: &Indicator) -> Option<WmSource> {
    let entity = wm_entity(ind.country)?;
    let w = |ids: &'static [&'static str], make: Make| Some(WmSource { ids, entity, make, scale: 1.0 });
    if let Some(x) = more(ind.key) {
        return Some(WmSource { ids: x.ids, entity, make: Make::Level, scale: x.scale });
    }
    match ind.key {
        // Not the same measure in Worldmodel (annualised GDP, Michigan sentiment) or not there.
        "us_gdp" | "us_mood" | "us_2y" => None,
        "us_fed" | "eu_ecb" => w(&["bis_policy_rate_m"], Make::Level),
        "us_10y" => w(&["mk_bond_10y_d", "m_bond_10y"], Make::Level),
        "eu_10y" => Some(WmSource { ids: &["m_bond_10y"], entity: "DEU", make: Make::Level, scale: 1.0 }),
        "us_jobs" => Some(WmSource { ids: &["us_payrolls"], entity, make: Make::Change, scale: 0.001 }),
        "cn_exports" => w(&["m_exports_usd"], Make::Yoy),
        k if k.ends_with("_3m") => w(&["m_rate_3m"], Make::Level),
        k if k.ends_with("_10y") => w(&["m_bond_10y"], Make::Level),
        k if k.ends_with("_core") => w(&["m_core_cpi_yoy"], Make::Level),
        k if k.ends_with("_cpi") => w(&["m_cpi_yoy"], Make::Level),
        k if k.ends_with("_house") => w(&["bis_house_price_nominal"], Make::Yoy),
        k if k.ends_with("_unemp") => w(&["m_unemployment"], Make::Level),
        k if k.ends_with("_gdp") => w(&["gdp_growth_q"], Make::Level),
        _ => None,
    }
}

/// The saved series name for a Worldmodel figure.
pub fn wm_key(id: &str, entity: &str) -> String {
    format!("wm:{id}:{entity}")
}

/// "nz_cpi=SERIES; us_house=SERIES" in the `econ_series` setting swaps the series behind a figure.
pub fn series_overrides(setting: &str) -> Vec<(String, String)> {
    setting
        .split([';', ',', '\n'])
        .filter_map(|p| {
            let (k, v) = p.split_once('=')?;
            let (k, v) = (k.trim().to_ascii_lowercase(), v.trim().to_ascii_uppercase());
            (indicator(&k).is_some() && fred::csv_url(&v).is_some()).then_some((k, v))
        })
        .collect()
}

#[derive(Debug, Clone, Serialize)]
pub struct Tile {
    pub key: String,
    pub country: String,
    pub group: String,
    pub label: String,
    pub unit: String,
    pub why: String,
    pub series: String,
    pub summary: Option<Summary>,
    /// Its place among the BRIEF view's key figures.
    pub order: Option<usize>,
    /// The last five years, thinned, for the small graph.
    pub spark: Vec<(String, f64)>,
    /// Why there are no figures (download failed).
    pub problem: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct Release {
    pub date: String,
    pub at: Option<i64>,
    pub title: String,
    pub impact: u8,
    pub kind: Kind,
    pub actual: Option<String>,
    pub forecast: Option<String>,
    pub previous: Option<String>,
    /// Actual minus forecast, when both are numbers.
    pub surprise: Option<f64>,
    /// How the currency and the share index moved that day (percent).
    pub fx_move: Option<f64>,
    pub index_move: Option<f64>,
    /// What Worldmodel expects ("3.8%"), and how far off it usually is.
    pub expects: Option<String>,
    pub usual_miss: Option<String>,
    /// The date is Worldmodel's guess from the usual timing.
    pub about: bool,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct EconomyPage {
    pub country: String,
    pub name: String,
    pub tiles: Vec<Tile>,
    pub releases: Vec<Release>,
    pub upcoming: Vec<Release>,
    pub fx_label: String,
    pub index_label: String,
    /// IMF outlook: yearly figures, the latest years and five ahead.
    pub outlook: Vec<OutlookRow>,
    pub outlook_years: Vec<i32>,
    /// From this year on the IMF figures are forecasts.
    pub outlook_from: i32,
    /// Shown when downloads are failing.
    pub note: Option<String>,
}

/// One IMF measure for a country, by year.
#[derive(Debug, Clone, Default, Serialize)]
pub struct OutlookRow {
    pub label: String,
    pub unit: String,
    pub values: Vec<Option<f64>>,
}

/// The IMF World Economic Outlook measures shown (DataMapper codes).
pub const IMF_MEASURES: &[(&str, &str, &str)] = &[
    ("NGDP_RPCH", "GDP growth", "%"),
    ("PCPIPCH", "Inflation (year average)", "%"),
    ("LUR", "Unemployment", "%"),
    ("GGXWDG_NGDP", "Government debt", "% of GDP"),
    ("BCA_NGDPD", "Current account", "% of GDP"),
];

/// When the IMF was last asked, and the name its trouble goes by.
const IMF_ASKED: &str = "imf:asked";
const IMF_EVERY: i64 = 7 * 86_400;
/// How long the IMF is left alone after it was asked, whatever came of it.
const IMF_AGAIN: i64 = 6 * 3600;
/// The page shows four years back.
const IMF_YEARS_BACK: i32 = 10;

/// The IMF's code for each country on the page.
pub fn imf_code(country: &str) -> Option<&'static str> {
    Some(match country {
        "NZ" => "NZL",
        "US" => "USA",
        "AU" => "AUS",
        "EU" => "EURO",
        "GB" => "GBR",
        "JP" => "JPN",
        "CN" => "CHN",
        "CA" => "CAN",
        _ => return None,
    })
}

/// One measure's label, unit and yearly figures (if downloaded).
pub type Measure<'a> = (&'a str, &'a str, Option<&'a Vec<(i32, f64)>>);

/// Rows for the years `from..=to` (missing years empty); measures with no figures are left out.
pub fn outlook_rows(measures: &[Measure], from: i32, to: i32) -> Vec<OutlookRow> {
    measures
        .iter()
        .filter_map(|(label, unit, ys)| {
            let ys = (*ys)?;
            let values: Vec<Option<f64>> = (from..=to).map(|y| ys.iter().find(|x| x.0 == y).map(|x| x.1)).collect();
            values.iter().any(Option::is_some).then(|| OutlookRow { label: (*label).into(), unit: (*unit).into(), values })
        })
        .collect()
}

#[derive(Debug, Clone, Serialize)]
pub struct EconHistory {
    pub key: String,
    pub label: String,
    pub unit: String,
    pub why: String,
    pub series: String,
    pub country: String,
    pub points: Vec<(String, f64)>,
    pub summary: Option<Summary>,
    /// The inflation target to draw, for inflation figures.
    pub target: Option<(f64, f64)>,
}

fn to_points(raw: Vec<(String, f64)>) -> Vec<Point> {
    raw.into_iter().filter_map(|(d, v)| NaiveDate::parse_from_str(&d, "%Y-%m-%d").ok().map(|d| (d, v))).collect()
}

fn as_strings(p: &[Point]) -> Vec<(String, f64)> {
    p.iter().map(|(d, v)| (d.to_string(), *v)).collect()
}

/// Close-to-close move (percent) of the first market day that closes after a release. `lasts` is
/// how long after its start a bar runs (see [`day_length`]): a figure out before New York opens
/// belongs to the day about to start, not to the one that closed the evening before.
pub(crate) fn day_move(bars: &[mm_core::Bar], at: i64, lasts: i64) -> Option<f64> {
    let i = bars.iter().position(|b| b.t + lasts > at)?;
    let prev = bars.get(i.checked_sub(1)?)?;
    (prev.c != 0.0).then(|| (bars[i].c / prev.c - 1.0) * 100.0)
}

/// When Worldmodel was last read. The name changes when the figures asked for do, so a new
/// version of the app reads them straight away.
const WM_MARK: &str = "worldmodel:3";

impl Service {
    fn series_for(&self, ind: &Indicator) -> String {
        let set = self.store().setting("econ_series").ok().flatten().unwrap_or_default();
        series_overrides(&set).into_iter().find(|(k, _)| k == ind.key).map(|(_, v)| v).unwrap_or_else(|| ind.series.to_string())
    }

    /// Downloads every indicator series that is more than 12 hours old, one at a time and
    /// spaced out (FRED turns away bursts). Returns how many were updated.
    pub async fn sync_indicators(&self) -> usize {
        let now = Utc::now().timestamp();
        let mut n = 0;
        let mut seen = std::collections::HashSet::new();
        let today = Utc::now().date_naive();
        for ind in indicators() {
            // Worldmodel's figures come first, unless they have stopped.
            if self.wm_points(ind).is_some_and(|(_, p)| !econ::is_stale(&p, today)) {
                continue;
            }
            let series = self.series_for(ind);
            if series.is_empty() || !seen.insert(series.clone()) {
                continue;
            }
            let key = format!("fred:{series}");
            if !self.store().fetched_at(&key).ok().flatten().is_none_or(|t| now - t >= 12 * 3600) {
                continue;
            }
            let api_key = self.store().setting("fred_api_key").ok().flatten();
            match fred::fetch(&self.client, &series, api_key.as_deref()).await {
                Ok(points) => {
                    let mut s = self.store();
                    if s.save_series(&series, &as_strings(&points)).is_ok() {
                        let _ = s.mark_fetch(&key, now);
                        n += 1;
                    }
                    drop(s);
                    self.problems.lock().unwrap_or_else(|e| e.into_inner()).remove(&key);
                }
                Err(e) => {
                    // Try again in an hour, not at every pass.
                    let _ = self.store().mark_fetch(&key, now - 11 * 3600);
                    self.problems.lock().unwrap_or_else(|e| e.into_inner()).insert(key, e.to_string());
                }
            }
            tokio::time::sleep(std::time::Duration::from_millis(1500)).await;
        }
        n
    }

    /// Makes every series that failed due again now (after the FRED API key is set).
    pub fn retry_failed_series(&self) {
        let keys: Vec<String> = self.problems.lock().unwrap_or_else(|e| e.into_inner()).keys().filter(|k| k.starts_with("fred:")).cloned().collect();
        let mut s = self.store();
        for k in keys {
            let _ = s.mark_fetch(&k, 0);
        }
        let _ = s.mark_fetch(WM_MARK, 0);
    }

    /// Downloads the IMF outlook once a week (it changes in April and October): every country, all
    /// measures at once. After a refusal the IMF is left alone for some hours.
    pub async fn sync_outlook(&self) -> usize {
        let now = Utc::now().timestamp();
        let asked = self.store().fetched_at(IMF_ASKED).ok().flatten();
        let old = |m: &str| self.store().blob(&format!("imfw:{m}")).ok().flatten().is_none_or(|(at, _)| now - at >= IMF_EVERY);
        if asked.is_some_and(|at| now - at < IMF_AGAIN) || !IMF_MEASURES.iter().any(|(m, _, _)| old(m)) {
            return 0;
        }
        let measures: Vec<&str> = IMF_MEASURES.iter().map(|(m, _, _)| *m).collect();
        let got = imf::fetch(&self.client, &measures, Utc::now().year() - IMF_YEARS_BACK).await;
        // Without a connection the IMF was never asked.
        if !matches!(&got, Err(SourceError::Network(e)) if e.is_connect()) {
            let _ = self.store().mark_fetch(IMF_ASKED, now);
        }
        let mut problems = self.problems.lock().unwrap_or_else(|e| e.into_inner());
        match got {
            Ok(all) => {
                problems.remove(IMF_ASKED);
                let mut n = 0;
                for (m, y) in &all {
                    if let Ok(j) = serde_json::to_string(y) {
                        n += usize::from(self.store().put_blob(&format!("imfw:{m}"), now, &j).is_ok());
                    }
                }
                n
            }
            Err(e) => {
                problems.insert(IMF_ASKED.into(), e.to_string());
                0
            }
        }
    }

    /// A saved IMF measure by country (`imf:` holds the page's own countries from older versions).
    pub(crate) fn imf_saved(&self, measure: &str) -> Option<imf::Yearly> {
        ["imfw", "imf"].iter().find_map(|k| {
            let (_, j) = self.store().blob(&format!("{k}:{measure}")).ok().flatten()?;
            serde_json::from_str(&j).ok()
        })
    }

    fn outlook(&self, country: &str, from: i32, to: i32) -> Vec<OutlookRow> {
        let Some(code) = imf_code(country) else { return vec![] };
        let saved: Vec<Option<imf::Yearly>> = IMF_MEASURES
            .iter()
            .map(|(m, _, _)| self.imf_saved(m))
            .collect();
        let measures: Vec<Measure> =
            IMF_MEASURES.iter().zip(&saved).map(|((_, l, u), y)| (*l, *u, y.as_ref().and_then(|y| y.get(code)))).collect();
        outlook_rows(&measures, from, to)
    }

    fn worldmodel_url(&self) -> String {
        self.store().setting("worldmodel_url").ok().flatten().filter(|s| !s.trim().is_empty()).unwrap_or_else(|| worldmodel::DEFAULT_URL.to_string())
    }

    /// Downloads the Economy page's figures from Worldmodel every 6 hours (a few calls a country).
    /// Returns how many series were saved; 0 when Worldmodel isn't running.
    pub async fn sync_worldmodel(&self) -> usize {
        let now = Utc::now().timestamp();
        if !self.store().fetched_at(WM_MARK).ok().flatten().is_none_or(|t| now - t >= 6 * 3600) {
            return 0;
        }
        let base = self.worldmodel_url();
        let mut by_entity: std::collections::BTreeMap<&str, Vec<&str>> = Default::default();
        for w in indicators().iter().filter_map(wm_source) {
            let ids = by_entity.entry(w.entity).or_default();
            for id in w.ids {
                if !ids.contains(id) {
                    ids.push(id);
                }
            }
        }
        let mut n = 0;
        // A dozen figures a call: Worldmodel looks monthly ones up one at a time.
        let calls: Vec<(&str, Vec<&str>)> = by_entity.iter().flat_map(|(e, ids)| ids.chunks(12).map(|c| (*e, c.to_vec()))).collect();
        for (entity, ids) in calls {
            match worldmodel::series_many(&self.client, &base, &ids, &[entity], 1960).await {
                Ok(figs) => {
                    let mut s = self.store();
                    for ((id, e), pts) in figs {
                        if s.save_series(&wm_key(&id, &e), &as_strings(&pts)).is_ok() {
                            n += 1;
                        }
                    }
                    drop(s);
                    self.problems.lock().unwrap_or_else(|e| e.into_inner()).remove("worldmodel");
                }
                Err(e) => {
                    // Not running: try again in half an hour.
                    let _ = self.store().mark_fetch(WM_MARK, now - 6 * 3600 + 1800);
                    self.problems.lock().unwrap_or_else(|e| e.into_inner()).insert("worldmodel".into(), e.to_string());
                    return n;
                }
            }
        }
        let _ = self.store().mark_fetch(WM_MARK, now);
        n + self.sync_expected(&base).await + self.sync_banks(&base).await
    }

    /// The indicator's figures from Worldmodel, if it has recent ones (and no FRED series was
    /// chosen for it in `econ_series`).
    fn wm_points(&self, ind: &Indicator) -> Option<(String, Vec<Point>)> {
        let w = wm_source(ind)?;
        let set = self.store().setting("econ_series").ok().flatten().unwrap_or_default();
        if series_overrides(&set).iter().any(|(k, _)| k == ind.key) {
            return None;
        }
        let today = Utc::now().date_naive();
        let recent = today - Duration::days(3 * 366);
        // The first that is up to date, or else the first that has recent figures at all.
        let mut old = None;
        for id in w.ids {
            let raw = to_points(self.store().series(&wm_key(id, w.entity)).unwrap_or_default());
            if raw.last().is_some_and(|p| p.0 >= recent) {
                let scaled: Vec<Point> = raw.iter().map(|(d, v)| (*d, v * w.scale)).collect();
                let got = (format!("Worldmodel {id}"), econ::transform(&scaled, w.make));
                if !econ::is_stale(&got.1, today) {
                    return Some(got);
                }
                old.get_or_insert(got);
            }
        }
        old
    }

    pub(crate) fn shown_points(&self, ind: &Indicator) -> (String, Vec<Point>) {
        let wm = self.wm_points(ind);
        if let Some(got) = wm.as_ref().filter(|w| !econ::is_stale(&w.1, Utc::now().date_naive())) {
            return got.clone();
        }
        let series = self.series_for(ind);
        if series.is_empty() {
            return wm.unwrap_or_else(|| ("Worldmodel".into(), vec![]));
        }
        let raw = to_points(self.store().series(&series).unwrap_or_default());
        let fred = econ::transform(&raw, ind.make);
        match wm {
            // Worldmodel's has stopped: use FRED's only if it goes further.
            Some(w) if fred.last().map(|p| p.0) <= w.1.last().map(|p| p.0) => w,
            _ => (series, fred),
        }
    }

    /// One country's page.
    pub fn economy(&self, country: &str) -> EconomyPage {
        // Events are saved under New Zealand dates, half a day ahead of UTC.
        let today = nz_date(Utc::now().timestamp());
        let name = COUNTRIES.iter().find(|c| c.0 == country).map(|c| c.1).unwrap_or(country).to_string();
        let problems = self.problems.lock().unwrap_or_else(|e| e.into_inner()).clone();
        let mut tiles = vec![];
        for ind in indicators().iter().filter(|x| x.country == country) {
            let (series, pts) = self.shown_points(ind);
            // Not every country has every Worldmodel figure: leave out the empty ones.
            if pts.is_empty() && ind.series.is_empty() {
                continue;
            }
            let summary = econ::summarize(&pts, today);
            let from = today - Duration::days(5 * 365 + 120);
            let recent: Vec<Point> = pts.iter().copied().filter(|p| p.0 >= from).collect();
            let recent = if econ::gap_days(&recent) < 7 { econ::monthly(&recent) } else { recent };
            tiles.push(Tile {
                key: ind.key.into(),
                country: ind.country.into(),
                group: ind.group.into(),
                label: ind.label.into(),
                unit: ind.unit.into(),
                why: ind.why.into(),
                spark: as_strings(&econ::thin(&recent, 60)),
                problem: if pts.is_empty() { problems.get(&format!("fred:{series}")).cloned().or_else(|| Some("Downloading…".into())) } else { None },
                series,
                summary,
                order: KEY_ROWS.iter().position(|r| row_key(country, r) == ind.key),
            });
        }
        let failing = tiles.iter().filter(|t| t.summary.is_none() && t.problem.as_deref() != Some("Downloading…")).count();
        let has_key = self.store().setting("fred_api_key").ok().flatten().is_some_and(|k| !k.trim().is_empty());
        let note = (failing > 0).then(|| {
            if has_key {
                format!("{failing} indicator(s) could not be downloaded from FRED; trying again within the hour.")
            } else {
                format!("{failing} indicator(s) missing: start Worldmodel, or add a free FRED API key in Settings (F9).")
            }
        });
        let imf = problems.iter().find(|(k, _)| k.as_str() == IMF_ASKED).map(|(_, e)| format!("The IMF outlook could not be downloaded ({e}); trying again later."));
        let note = Some([note, imf].into_iter().flatten().collect::<Vec<_>>().join(" ")).filter(|n| !n.is_empty());
        let (fx, fx_label, index, index_label) = market_pair(country);
        let (fx_bars, ix_bars) = {
            let s = self.store();
            (s.bars(fx, "1d", None).unwrap_or_default(), s.bars(index, "1d", None).unwrap_or_default())
        };
        let events = self.economy_between(today - Duration::days(120), today + Duration::days(35));
        let mut releases = vec![];
        let mut upcoming = vec![];
        for e in events.into_iter().filter(|e| e.country == country && matches!(e.kind, Kind::Data | Kind::Rates) && e.impact >= 2) {
            let r = release(&e, today, (&fx_bars, day_length(fx)), (&ix_bars, day_length(index)));
            if e.date > today || (e.date == today && e.actual.is_none()) {
                upcoming.push(r);
            } else if e.actual.is_some() || e.kind == Kind::Rates {
                releases.push(r);
            }
        }
        releases.sort_by(|a, b| b.date.cmp(&a.date).then(b.impact.cmp(&a.impact)));
        releases.dedup_by(|a, b| a.date == b.date && a.title == b.title);
        releases.truncate(40);
        self.add_expected(country, today, &mut upcoming);
        upcoming.sort_by(|a, b| a.date.cmp(&b.date).then(a.at.cmp(&b.at)));
        upcoming.dedup_by(|a, b| a.date == b.date && a.title == b.title);
        upcoming.truncate(20);
        let this_year = today.year();
        let (from, to) = (this_year - 4, this_year + 5);
        let outlook = self.outlook(country, from, to);
        EconomyPage {
            country: country.into(),
            name,
            tiles,
            releases,
            upcoming,
            fx_label: fx_label.into(),
            index_label: index_label.into(),
            outlook_years: if outlook.is_empty() { vec![] } else { (from..=to).collect() },
            outlook,
            outlook_from: this_year,
            note,
        }
    }

    /// One indicator's whole history, as shown.
    pub fn econ_history(&self, key: &str) -> Option<EconHistory> {
        let ind = indicator(key)?;
        let (series, pts) = self.shown_points(ind);
        Some(EconHistory {
            key: ind.key.into(),
            label: ind.label.into(),
            unit: ind.unit.into(),
            why: ind.why.into(),
            country: ind.country.into(),
            target: (ind.key.ends_with("_cpi") || ind.key.ends_with("_core")).then(|| target(ind.country)),
            summary: econ::summarize(&pts, Utc::now().date_naive()),
            points: as_strings(&pts),
            series,
        })
    }
}

/// `fx` and `ix`: the currency's and the share index's daily bars, and how long each bar runs.
fn release(e: &Event, today: NaiveDate, fx: (&[mm_core::Bar], i64), ix: (&[mm_core::Bar], i64)) -> Release {
    let surprise = match (e.actual.as_deref().and_then(number), e.forecast.as_deref().and_then(number)) {
        (Some(a), Some(f)) => Some(((a - f) * 1000.0).round() / 1000.0),
        _ => None,
    };
    let at = e.at.unwrap_or_else(|| e.date.and_hms_opt(0, 0, 0).map(|d| d.and_utc().timestamp()).unwrap_or(0) - 13 * 3600);
    let done = e.actual.is_some() || e.date < today;
    Release {
        date: e.date.to_string(),
        at: e.at,
        title: e.title.clone(),
        impact: e.impact,
        kind: e.kind,
        actual: e.actual.clone(),
        forecast: e.forecast.clone(),
        previous: e.previous.clone(),
        surprise,
        fx_move: if done { day_move(fx.0, at, fx.1) } else { None },
        index_move: if done { day_move(ix.0, at, ix.1) } else { None },
        ..Release::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn worldmodel_sources() {
        let src = |k: &str| wm_source(indicator(k).unwrap());
        assert_eq!(src("nz_cpi").unwrap().ids, &["m_cpi_yoy"]);
        assert_eq!(src("nz_cpi").unwrap().entity, "NZL");
        assert_eq!(src("eu_10y").unwrap().entity, "DEU");
        assert_eq!(src("us_jobs").unwrap().scale, 0.001);
        assert_eq!(src("au_house").unwrap().make, Make::Yoy);
        assert!(src("us_gdp").is_none());
        // Every other tile has a Worldmodel source.
        assert_eq!(INDICATORS.iter().filter(|i| wm_source(i).is_none()).count(), 3);
    }

    #[test]
    fn outlook_table() {
        let g = vec![(2029, 1.5), (2031, 2.0)];
        let rows = outlook_rows(&[("GDP growth", "%", Some(&g)), ("Debt", "%", None), ("Empty", "%", Some(&vec![(2000, 1.0)]))], 2029, 2031);
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].values, vec![Some(1.5), None, Some(2.0)]);
        assert!(COUNTRIES.iter().all(|c| imf_code(c.0).is_some()));
    }

    #[test]
    fn indicators_are_sound() {
        for x in indicators() {
            assert!(fred::csv_url(x.series).is_some() || (x.series.is_empty() && wm_source(x).is_some()), "{}", x.key);
            assert!(COUNTRIES.iter().any(|c| c.0 == x.country), "{}", x.key);
            assert_eq!(indicators().iter().filter(|y| y.key == x.key).count(), 1, "{}", x.key);
        }
    }

    #[test]
    fn overrides() {
        assert_eq!(series_overrides("nz_cpi=zzzq1; bad=X; us_10y = ../x"), vec![("nz_cpi".to_string(), "ZZZQ1".to_string())]);
    }

    #[test]
    fn moves_on_the_day() {
        let b = |t: i64, c: f64| mm_core::Bar::new(t, c, c, c, c, 0.0);
        let bars = vec![b(0, 100.0), b(86_400, 101.0), b(2 * 86_400, 99.99)];
        assert!((day_move(&bars, 86_400 + 3600, 86_400).unwrap() - 1.0).abs() < 1e-9);
        assert!(day_move(&bars, -10, 86_400).is_none());
        // Out an hour before the market opens: that day's move, not the day before's.
        assert!((day_move(&bars, 86_400 - 3600, 23_400).unwrap() - 1.0).abs() < 1e-9);
        assert!((day_move(&bars, 86_400 + 23_400, 23_400).unwrap() + 1.0).abs() < 1e-9);
    }
}

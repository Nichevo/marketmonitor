//! The Economy page's short read, its COMPARE view, and Worldmodel's expectations beside the
//! calendar's releases. The rules for what is worth saying are in `mm_core::brief`.

use crate::econ_figures::{row_key, target, tone, COMPARE_ROWS};
use crate::economy::{day_move, indicator, market_pair, number, wm_entity, Release, COUNTRIES};
use crate::sync::Service;
use chrono::{Duration, NaiveDate, Utc};
use mm_core::calendar::{nz_date, Kind};
use mm_core::hours::day_length;
use mm_core::econ::{self, Summary};
use mm_core::brief;
use mm_sources::worldmodel::{self, Expected};
use serde::Serialize;

/// Markets whose unusual months are worth a line.
const WATCHED: &[(&str, &str)] = &[
    ("^GSPC", "S&P 500"),
    ("^IXIC", "Nasdaq"),
    ("^NZ50", "NZX 50"),
    ("^AXJO", "ASX 200"),
    ("^STOXX50E", "Euro Stoxx 50"),
    ("^N225", "Nikkei"),
    ("000300.SS", "China's CSI 300"),
    ("NZDUSD=X", "NZ dollar"),
    ("AUDUSD=X", "Australian dollar"),
    ("DX-Y.NYB", "US dollar"),
    ("^TNX", "US 10-year yield"),
    ("BZ=F", "Brent oil"),
    ("GC=F", "Gold"),
    ("HG=F", "Copper"),
    ("NG=F", "US natural gas"),
    ("DC=F", "Milk futures"),
    ("BTC-USD", "Bitcoin"),
];

/// Figures only mentioned at a multi-year high or low.
const RECORDS: &[&str] = &["10y", "mort2", "wage", "under", "bci", "cci", "twi"];

/// How many things to list.
const MISSED: usize = 8;

/// The BRIEF view's words.
#[derive(Debug, Clone, Serialize)]
pub struct EconomyBrief {
    /// Up to four lines on where things stand.
    pub picture: Vec<brief::Line>,
    /// What changed or is unusual, most important first.
    pub missed: Vec<brief::Item>,
}

/// One country's figure in the COMPARE view.
#[derive(Debug, Clone, Serialize)]
pub struct CompareCell {
    pub country: String,
    pub key: String,
    pub summary: Option<Summary>,
    pub tone: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct CompareRow {
    pub row: String,
    pub label: String,
    pub unit: String,
    pub cells: Vec<CompareCell>,
}

/// A currency pair in words that say which way is up.
fn fx_name<'a>(symbol: &str, label: &'a str) -> &'a str {
    match symbol {
        "NZDUSD=X" => "the NZ dollar",
        "AUDUSD=X" => "the Australian dollar",
        "EURUSD=X" => "the euro",
        "GBPUSD=X" => "the pound",
        "DX-Y.NYB" => "the US dollar",
        _ => label,
    }
}

/// What a release is about, to match the two calendars' titles.
fn subject(title: &str) -> Option<&'static str> {
    let t = title.to_lowercase();
    let any = |w: &[&str]| w.iter().any(|x| t.contains(x));
    if any(&["cpi", "consumer price", "consumers price", "inflation"]) {
        Some("prices")
    } else if any(&["unemployment", "labour market", "labour force", "jobs report", "employment situation"]) {
        Some("jobs")
    } else if any(&["gdp", "gross domestic"]) {
        Some("gdp")
    } else if any(&["rate decision", "ocr", "cash rate", "bank rate", "funds rate", "fomc", "rate statement"]) {
        Some("rates")
    } else {
        None
    }
}

/// Whether Worldmodel's figure (yearly inflation, the jobless rate, growth on the quarter) is
/// the one a calendar title means.
fn same_figure(about: Option<&str>, title: &str) -> bool {
    let t = title.to_lowercase();
    match about {
        Some("prices") => t.contains("cpi y/y") && !t.contains("core"),
        Some("jobs") => t.contains("unemployment rate"),
        Some("gdp") => t.contains("gdp q/q"),
        _ => false,
    }
}

/// Puts what Worldmodel expects beside the same release, or on a line of its own when the
/// calendar has no such release or measures it differently.
pub(crate) fn merge_expected<'a>(expected: impl Iterator<Item = &'a Expected>, upcoming: &mut Vec<Release>) {
    for x in expected {
        let about = subject(&x.title);
        // The same subject within three days is the same release (guessed dates can be a little off).
        let near = |r: &Release| about.is_some() && subject(&r.title) == about && NaiveDate::parse_from_str(&r.date, "%Y-%m-%d").is_ok_and(|d| (d - x.date).num_days().abs() <= 3);
        if let Some(r) = upcoming.iter_mut().find(|r| near(r) && same_figure(about, &r.title)) {
            r.expects = x.value.clone();
            r.usual_miss = x.miss.clone();
            continue;
        }
        if x.value.is_none() && upcoming.iter().any(near) {
            continue;
        }
        upcoming.push(Release {
            date: x.date.to_string(),
            title: if x.what.is_empty() { x.title.clone() } else { x.what.clone() },
            impact: 3,
            kind: if about == Some("rates") { Kind::Rates } else { Kind::Data },
            previous: x.before.clone(),
            expects: x.value.clone(),
            usual_miss: x.miss.clone(),
            about: x.estimated,
            ..Release::default()
        });
    }
}

impl Service {
    /// Worldmodel's release calendar for the next two months, with what it expects.
    pub(crate) async fn sync_expected(&self, base: &str) -> usize {
        let places: Vec<&str> = COUNTRIES.iter().filter_map(|c| wm_entity(c.0)).collect();
        // An older Worldmodel may not have the call: the calendar then shows no expectations.
        let Ok(x) = worldmodel::expected(&self.client, base, &places).await else { return 0 };
        let Ok(j) = serde_json::to_string(&x) else { return 0 };
        self.store().put_blob("wm:expected", Utc::now().timestamp(), &j).is_ok() as usize
    }

    pub(crate) fn add_expected(&self, country: &str, today: NaiveDate, upcoming: &mut Vec<Release>) {
        let Some(place) = wm_entity(country) else { return };
        let saved: Vec<Expected> = self.store().blob("wm:expected").ok().flatten().and_then(|(_, j)| serde_json::from_str(&j).ok()).unwrap_or_default();
        merge_expected(saved.iter().filter(|x| x.country == place && x.date >= today && x.date <= today + Duration::days(60)), upcoming);
    }

    fn market(&self, symbol: &str, label: &str) -> brief::Market {
        // Two years is enough to know what a usual month is.
        let bars = self.store().bars(symbol, "1d", Some(Utc::now().timestamp() - 800 * 86_400)).unwrap_or_default();
        let closes = bars.iter().filter_map(|b| chrono::DateTime::from_timestamp(b.t, 0).map(|t| (t.date_naive(), b.c))).collect();
        brief::Market { symbol: symbol.into(), label: label.into(), is_yield: symbol == "^TNX", closes }
    }

    pub(crate) fn brief_economy(&self, code: &str, name: &str) -> brief::Economy {
        let pts = |row: &str| indicator(&row_key(code, row)).map(|i| self.shown_points(i).1).unwrap_or_default();
        brief::Economy {
            code: code.into(),
            place: match code {
                "US" => "the US",
                "GB" => "the UK",
                "EU" => "the euro area",
                _ => name,
            }
            .into(),
            rate_name: if code == "NZ" { "OCR" } else { "policy rate" }.into(),
            target: target(code),
            policy: self.policy_now(code, &econ::monthly(&pts("policy"))),
            inflation: pts("cpi"),
            unemployment: pts("unemp"),
            gdp: pts("gdp"),
            others: RECORDS
                .iter()
                .filter_map(|r| indicator(&row_key(code, r)).map(|i| (r, i)))
                .map(|(r, i)| ((*r).into(), i.label.into(), i.unit.into(), econ::monthly(&pts(r))))
                .collect(),
        }
    }

    /// Data that came out in the last two weeks with a forecast to set it against.
    fn surprises(&self, today: NaiveDate) -> Vec<brief::Surprise> {
        self.economy_between(today - Duration::days(14), today)
            .into_iter()
            .filter(|e| e.kind == Kind::Data && COUNTRIES.iter().any(|c| c.0 == e.country))
            .filter_map(|e| {
                let (actual, forecast) = (e.actual?, e.forecast?);
                let gap = number(&actual)? - number(&forecast)?;
                let (fx, label, _, _) = market_pair(&e.country);
                let bars = self.store().bars(fx, "1d", None).unwrap_or_default();
                let fx = e.at.and_then(|at| day_move(&bars, at, day_length(fx))).map(|m| (label.to_string(), m));
                Some(brief::Surprise { code: e.country, title: e.title, date: e.date, impact: e.impact, actual, forecast, gap, fx })
            })
            .collect()
    }

    /// The picture and the missed list, with `home` as the country being looked at.
    pub fn economy_brief(&self, home: &str) -> EconomyBrief {
        let today = nz_date(Utc::now().timestamp());
        let home = COUNTRIES.iter().map(|c| c.0).find(|c| *c == home).unwrap_or("NZ");
        let economies: Vec<brief::Economy> = COUNTRIES.iter().map(|(c, n)| self.brief_economy(c, n)).collect();
        let watched: Vec<brief::Market> = WATCHED.iter().map(|(s, l)| self.market(s, l)).collect();
        let (fx, fx_label, index, index_label) = market_pair(home);
        let mut shown = vec![self.market(index, index_label)];
        if index != "^GSPC" {
            shown.push(self.market("^GSPC", "the S&P 500"));
        }
        shown.push(self.market(fx, fx_name(fx, fx_label)));
        shown.push(self.market("BZ=F", "oil"));
        shown.push(self.market("^TNX", "the US 10-year yield"));
        EconomyBrief {
            picture: brief::picture(&economies, &shown, home, today),
            missed: brief::missed(&economies, &watched, &self.surprises(today), home, today, MISSED),
        }
    }

    /// Every economy side by side.
    pub fn economy_compare(&self) -> Vec<CompareRow> {
        let today = Utc::now().date_naive();
        let cell = |c: &str, row: &str| {
            let key = row_key(c, row);
            let summary = indicator(&key).and_then(|i| econ::summarize(&self.shown_points(i).1, today));
            let tone = summary.as_ref().filter(|s| !s.stale).map(|s| tone(c, row, s.value)).unwrap_or_default().into();
            CompareCell { country: c.into(), key, summary, tone }
        };
        COMPARE_ROWS
            .iter()
            .map(|(row, label, unit)| CompareRow { row: (*row).into(), label: (*label).into(), unit: (*unit).into(), cells: COUNTRIES.iter().map(|c| cell(c.0, row)).collect() })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn expectations_join_the_calendar() {
        let day = NaiveDate::from_ymd_opt(2031, 1, 21).unwrap();
        let r = |title: &str| Release { date: day.to_string(), title: title.into(), impact: 3, ..Release::default() };
        let mut up = vec![r("CPI q/q"), r("GDP q/q"), r("Official Cash Rate")];
        let x = |title: &str, what: &str, value: Option<&str>| Expected { country: "NZL".into(), title: title.into(), what: what.into(), date: day, estimated: true, before: None, value: value.map(Into::into), miss: None };
        let all = [x("GDP (demo)", "GDP growth", Some("0.4%")), x("Consumers price index", "Inflation (year)", Some("2.2%")), x("OCR decision", "", None)];
        merge_expected(all.iter(), &mut up);
        assert_eq!(up[1].expects.as_deref(), Some("0.4%"));
        // Quarterly CPI is not yearly inflation: its own line. The rate decision is already there.
        assert_eq!(up[0].expects, None);
        assert_eq!(up.iter().map(|r| r.title.as_str()).collect::<Vec<_>>(), ["CPI q/q", "GDP q/q", "Official Cash Rate", "Inflation (year)"]);
        assert!(up[3].about);
    }
}

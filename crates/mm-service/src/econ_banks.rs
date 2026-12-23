//! The Economy page's BANKS view: the eight central banks with their rate, direction, rate after
//! inflation and next decision, then every other bank Worldmodel follows. The calendar fills in
//! decisions made since the monthly rate figures.

use crate::economy::{number, wm_entity, COUNTRIES};
use crate::sync::Service;
use chrono::{Duration, NaiveDate, Utc};
use mm_core::banks::{self, Bank};
use mm_core::brief::{self, Line};
use mm_core::calendar::{nz_date, Event, Kind};
use mm_core::econ::Point;
use mm_sources::worldmodel::{self, WorldBank, WorldBanks};
use serde::Serialize;

/// How far ahead to look for a next meeting: they are at most about seven weeks apart.
const AHEAD: i64 = 100;

#[derive(Debug, Clone, Serialize)]
pub struct BanksPage {
    pub lines: Vec<Line>,
    pub banks: Vec<Bank>,
    /// The banks of other countries, from Worldmodel.
    pub others: Vec<WorldBank>,
    /// Banks that cut and raised by month ("2031-05", cut, raised), over the last ten years.
    pub moves: Vec<(String, u32, u32)>,
    /// How many banks the monthly count covers.
    pub counted: usize,
}

/// Decisions whose result is in the calendar: (day, change).
fn decided(events: &[Event], country: &str) -> Vec<(NaiveDate, f64)> {
    let percent = |s: &Option<String>| s.as_deref().filter(|x| x.contains('%')).and_then(number);
    let mut out: Vec<(NaiveDate, f64)> = events
        .iter()
        .filter(|e| e.country == country && e.kind == Kind::Rates)
        .filter_map(|e| Some((e.date, percent(&e.actual)? - percent(&e.previous)?)))
        // A bigger step is a misread line, not a decision.
        .filter(|x| x.1.abs() <= 2.0)
        .collect();
    out.sort_by_key(|x| x.0);
    // Two calendars can list one meeting a day apart.
    out.dedup_by(|b, a| (b.0 - a.0).num_days() <= 2);
    out
}

impl Service {
    pub(crate) async fn sync_banks(&self, base: &str) -> usize {
        // An older Worldmodel may not have the call: the page then shows the eight alone.
        let Ok(x) = worldmodel::central_banks(&self.client, base).await else { return 0 };
        let Ok(j) = serde_json::to_string(&x) else { return 0 };
        self.store().put_blob("wm:banks", Utc::now().timestamp(), &j).is_ok() as usize
    }

    /// A country's monthly policy rate, with decisions made since.
    pub(crate) fn policy_now(&self, country: &str, published: &[Point]) -> Vec<Point> {
        let Some(last) = published.last() else { return vec![] };
        let events = self.economy_between(last.0, nz_date(Utc::now().timestamp()));
        banks::with_decisions(published, &decided(&events, country))
    }

    /// The central banks, with `home` as the country being looked at.
    pub fn economy_banks(&self, home: &str) -> BanksPage {
        let today = Utc::now().with_timezone(&chrono_tz::Pacific::Auckland).date_naive();
        let all: Vec<brief::Economy> = COUNTRIES.iter().map(|(c, n)| self.brief_economy(c, n)).collect();
        let events = self.economy_between(today - Duration::days(AHEAD), today + Duration::days(AHEAD));
        let list: Vec<Bank> = all
            .iter()
            .filter_map(|e| {
                let days: Vec<NaiveDate> = events.iter().filter(|x| x.country == e.code && x.kind == Kind::Rates).map(|x| x.date).collect();
                banks::bank(e, &days, today)
            })
            .collect();
        let none = brief::Economy::default();
        let mut lines: Vec<Line> = brief::rates_line(&all, all.iter().find(|e| e.code == home).unwrap_or(&none), today).into_iter().collect();
        lines.extend(banks::lines(&all, &list, today));
        let saved: WorldBanks = self.store().blob("wm:banks").ok().flatten().and_then(|(_, j)| serde_json::from_str(&j).ok()).unwrap_or_default();
        let (moves, counted) = if saved.moves.is_empty() {
            let own = banks::moves(&all, today - Duration::days(3653));
            (own.into_iter().map(|(m, cut, up)| (m.format("%Y-%m").to_string(), cut, up)).collect(), list.len())
        } else {
            (saved.moves, saved.banks.len())
        };
        let ours: Vec<&str> = COUNTRIES.iter().filter_map(|c| wm_entity(c.0)).collect();
        let others = saved.banks.into_iter().filter(|b| !ours.contains(&b.place.as_str())).collect();
        BanksPage { lines, banks: list, others, moves, counted }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decisions_from_the_calendar() {
        let ev = |day: u32, country: &str, title: &str, actual: Option<&str>, previous: Option<&str>| {
            let mut e = Event::new(NaiveDate::from_ymd_opt(2031, 6, day).unwrap(), country, title, Kind::Rates, 3, "demo");
            e.actual = actual.map(Into::into);
            e.previous = previous.map(Into::into);
            e
        };
        let all = [
            ev(10, "NZ", "OCR", Some("3.50%"), Some("3.25%")),
            // The same meeting from another calendar, a statement without a rate, and a coming one.
            ev(11, "NZ", "Official Cash Rate", Some("3.50%"), Some("3.25%")),
            ev(10, "NZ", "Rate statement", None, None),
            ev(28, "NZ", "Official Cash Rate", None, Some("3.50%")),
            ev(12, "AU", "Cash Rate", Some("4.00%"), Some("4.00%")),
        ];
        assert_eq!(decided(&all, "NZ"), [(NaiveDate::from_ymd_opt(2031, 6, 10).unwrap(), 0.25)]);
        assert_eq!(decided(&all, "AU")[0].1, 0.0);
    }
}

//! The Rebalancing page: the days index and balanced funds have to trade, which way balanced
//! funds lean this month, and what markets did on such days before.

use crate::Service;
use anyhow::Result;
use chrono::{DateTime, Duration, NaiveDate, Utc};
use mm_core::bars::trading_day;
use mm_core::calendar::{nz_date, Event};
use mm_core::highlights::{leaning, Found};
use mm_core::rebalance::{self as rules, Lean, Record, Side, Study, What};
use mm_core::Bar;
use serde::Serialize;

const SHARES: &str = "^GSPC";
const BONDS: &str = "IEF";
/// The past days are counted from here: indexes followed other rules long before.
const SINCE: i32 = 2010;
/// Whose funds trade, and the market looked at. MSCI's day is one for every country.
const LOOKS: [(What, &str, &str); 9] = [
    (What::Sp, "^GSPC", "S&P 500"),
    (What::Russell, "^RUT", "Russell 2000"),
    (What::Msci, "^GSPC", "S&P 500"),
    (What::Msci, "^AXJO", "S&P/ASX 200"),
    (What::Msci, "^NZ50", "S&P/NZX 50"),
    (What::Asx, "^AXJO", "S&P/ASX 200"),
    (What::Nzx, "^NZ50", "S&P/NZX 50"),
    (What::MonthEnd, "^GSPC", "S&P 500"),
    (What::QuarterEnd, "^GSPC", "S&P 500"),
];

#[derive(Debug, Clone, Serialize)]
pub struct Date {
    pub what: What,
    /// The day on the market's own calendar; `event` has New Zealand's.
    pub day: NaiveDate,
    pub event: Event,
}

#[derive(Debug, Clone, Serialize)]
pub struct Looked {
    pub what: What,
    pub market: &'static str,
    pub study: Study,
}

#[derive(Debug, Clone, Serialize)]
pub struct RebalanceView {
    /// The next twelve months, the soonest first.
    pub dates: Vec<Date>,
    pub lean: Option<Lean>,
    /// The last trading day of the lean's month, and how many are left until then.
    pub month_end: Option<NaiveDate>,
    pub left: usize,
    pub record: Option<Record>,
    pub looked: Vec<Looked>,
    pub since: i32,
    pub note: Option<String>,
}

fn date_of(day: i64) -> NaiveDate {
    NaiveDate::default() + Duration::days(day)
}

/// The day it is in New York.
fn ny_today(now: DateTime<Utc>) -> NaiveDate {
    now.with_timezone(&chrono_tz::America::New_York).date_naive()
}

impl Service {
    fn year_bars(&self, symbol: &str, from: Option<i32>) -> Vec<Bar> {
        // A month more, for the days before the first one looked at.
        let since = from.and_then(|y| NaiveDate::from_ymd_opt(y - 1, 11, 1)).and_then(|d| d.and_hms_opt(0, 0, 0)).map(|t| t.and_utc().timestamp());
        self.store().bars(symbol, "1d", since).unwrap_or_default()
    }

    fn leaning(&self, now: DateTime<Utc>) -> (Option<Lean>, Option<Record>) {
        let (shares, bonds) = (self.year_bars(SHARES, None), self.year_bars(BONDS, None));
        let record = rules::record(&shares, &bonds);
        (rules::lean(&shares, &bonds, record.as_ref(), ny_today(now)), record)
    }

    /// The calendar's lines about rebalancing. This month's end says which way funds lean, where
    /// they do.
    pub(crate) fn rebalance_events(&self, from: NaiveDate, to: NaiveDate, now: DateTime<Utc>) -> Vec<Event> {
        let mut out = rules::events(from, to);
        let Some(l) = self.leaning(now).0.filter(|l| l.side != Side::Little) else { return out };
        let (end, _) = rules::month_left(date_of(l.day));
        for t in rules::trades(end, end).iter().filter(|t| matches!(t.what, What::MonthEnd | What::QuarterEnd)) {
            let own = rules::event(t);
            for e in out.iter_mut().filter(|e| e.date == own.date && e.title == own.title) {
                e.title = e.title.replace("funds rebalance", if l.side == Side::Buy { "funds lean to buying shares" } else { "funds lean to selling shares" });
            }
        }
        out
    }

    /// The Highlights page's line about balanced funds, in a month's last days.
    pub(crate) fn month_end_lean(&self, now: DateTime<Utc>) -> Option<Found> {
        let (lean, record) = self.leaning(now);
        let l = lean.filter(|l| l.side != Side::Little)?;
        // Counted from the last close, and only while the month isn't over.
        let (end, left) = rules::month_left(date_of(l.day));
        let past = record.as_ref().and_then(|r| r.thirds.iter().find(|t| t.side == l.side));
        leaning(&l, end, left, past, record.as_ref().map_or(0.0, |r| r.usual)).filter(|_| ny_today(now) <= end)
    }

    pub async fn rebalance_view(&self) -> Result<RebalanceView> {
        let now = Utc::now();
        let mut symbols: Vec<&str> = vec![SHARES, BONDS];
        symbols.extend(LOOKS.iter().map(|l| l.1));
        symbols.sort_unstable();
        symbols.dedup();
        let got = futures::future::join_all(symbols.iter().map(|s| self.ensure_daily(s))).await;
        // Saved prices do while Yahoo doesn't answer.
        let failed = got.into_iter().find_map(|r| r.err()).map(|e| e.to_string());
        let (lean, record) = self.leaning(now);
        let today = nz_date(now.timestamp());
        let mut dates: Vec<Date> = rules::trades(today - Duration::days(2), today + Duration::days(365)).iter().map(|t| Date { what: t.what, day: t.day, event: rules::event(t) }).filter(|d| d.event.date >= today).collect();
        dates.sort_by_key(|d| (d.event.date, d.event.at));
        let first = NaiveDate::from_ymd_opt(SINCE, 1, 1).unwrap_or_default();
        let past = rules::trades(first, today);
        let looked = LOOKS
            .iter()
            .filter_map(|(what, symbol, market)| {
                let bars = self.year_bars(symbol, Some(SINCE));
                let last = bars.last().map(|b| trading_day(b.t))?;
                let days: Vec<NaiveDate> = past.iter().filter(|t| t.what == *what && t.day <= date_of(last)).map(|t| t.day).collect();
                Some(Looked { what: *what, market, study: rules::study(&bars, &days)? })
            })
            .collect();
        let (month_end, left) = lean.as_ref().map(|l| rules::month_left(date_of(l.day))).map_or((None, 0), |(d, n)| (Some(d), n));
        let note = failed.filter(|_| lean.is_none());
        Ok(RebalanceView { dates, lean, month_end, left, record, looked, since: SINCE, note })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::{Datelike, TimeZone, Weekday};
    use mm_store::Store;
    use std::path::PathBuf;

    /// Four years of weekdays up to a day; shares rise each month but the last, when they fall.
    fn service(last: NaiveDate) -> Service {
        let svc = Service::with_store(Store::open_in_memory().unwrap(), PathBuf::from("/tmp"));
        let (mut shares, mut bonds) = (vec![], vec![]);
        let mut p = 100.0;
        for i in (0..1460).rev() {
            let day = last - Duration::days(i);
            if matches!(day.weekday(), Weekday::Sat | Weekday::Sun) {
                continue;
            }
            let this = (day.year(), day.month()) == (last.year(), last.month());
            p *= if this { 0.99 } else { 1.0 + 0.001 * ((day.month() % 4) as f64 - 1.0) };
            let t = Utc.from_utc_datetime(&day.and_hms_opt(14, 30, 0).unwrap()).timestamp();
            shares.push(Bar::new(t, p, p, p, p, 1e6));
            bonds.push(Bar::new(t, 90.0, 90.0, 90.0, 90.0, 1e6));
        }
        svc.store().put_bars(SHARES, "1d", &shares).unwrap();
        svc.store().put_bars(BONDS, "1d", &bonds).unwrap();
        svc
    }

    #[test]
    fn the_calendar_says_which_way_this_month() {
        let last = NaiveDate::from_ymd_opt(2031, 5, 20).unwrap();
        let svc = service(last);
        let now = Utc.with_ymd_and_hms(2031, 5, 20, 22, 0, 0).unwrap();
        let (lean, record) = svc.leaning(now);
        assert_eq!(lean.unwrap().side, Side::Buy);
        assert!(record.unwrap().cases.len() > 40);
        let e = svc.rebalance_events(NaiveDate::from_ymd_opt(2031, 5, 1).unwrap(), NaiveDate::from_ymd_opt(2031, 7, 5).unwrap(), now);
        let ends: Vec<(&str, NaiveDate)> = e.iter().filter(|e| e.title.contains(" end")).map(|e| (e.title.as_str(), e.date)).collect();
        // New Zealand's day after, so April's is here too; only this month's says which way.
        assert_eq!(ends[0].0, "Month end: funds rebalance");
        assert_eq!(ends[1], ("Month end: funds lean to buying shares", NaiveDate::from_ymd_opt(2031, 5, 31).unwrap()));
        assert_eq!(ends[2].0, "Quarter end: funds rebalance");
        // Prices that stopped say nothing.
        let later = Utc.with_ymd_and_hms(2031, 6, 20, 22, 0, 0).unwrap();
        assert!(svc.leaning(later).0.is_none());
    }

    /// Real prices: `cargo test -p mm-service live_rebalance -- --ignored --nocapture`.
    #[tokio::test]
    #[ignore]
    async fn live_rebalance() {
        let svc = Service::with_store(Store::open_in_memory().unwrap(), PathBuf::from("/tmp"));
        let v = svc.rebalance_view().await.unwrap();
        println!("{:?}\n{:?} {} left, note {:?}", v.lean, v.month_end, v.left, v.note);
        if let Some(r) = &v.record {
            println!("{} months, usual {:.3}% rose {:.0}%, apart {:.1}", r.cases.len(), r.usual * 100.0, r.usual_rose * 100.0, r.apart);
            for t in &r.thirds {
                println!("{:?}", t);
            }
        }
        for l in &v.looked {
            println!("{:?} {} {:?}", l.what, l.market, l.study);
        }
        for d in v.dates.iter().take(12) {
            println!("{} {} {}", d.event.date, d.day, d.event.title);
        }
    }
}

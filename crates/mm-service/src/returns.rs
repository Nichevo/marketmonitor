//! Since bought, on the My shares page: what your shares have earned from the days you bought
//! them, dividends and sales counted, next to the same money in the S&P 500 and the NZX 50.
//! Trades are kept only in this PC's database, like the holdings.

use crate::calendar::has_company_dates;
use crate::holdings::{fx_symbol, NZX50, PARALLEL};
use crate::Service;
use anyhow::{anyhow, Result};
use chrono::{Datelike, Duration, NaiveDate, Utc};
use futures::stream::{self, StreamExt};
use mm_core::calendar::{nz_date, Event, Kind};
use mm_core::holdings::{on, together, unit, Closes, Held};
use mm_core::symbols::is_valid_symbol;
use mm_core::athome::steady;
use mm_core::trades::{change, course, currency_of, day_number, days_to_draw, earned, merge, story, twin, years, Earned, Past, Point, Rates, ReadTrades, Story, Trade};
use serde::Serialize;
use std::collections::BTreeSet;

const KEY: &str = "holdings:trades";
/// The S&P 500 with dividends counted, as they are for your shares and in the NZX 50.
const SP500_ALL: &str = "^SP500TR";
/// Far enough back for every trade.
const EVER: i64 = 40_000;
/// Points on the chart, at most.
const POINTS: i64 = 420;

#[derive(Debug, Clone, Serialize)]
pub struct ReturnLine {
    pub symbol: String,
    pub name: String,
    /// Now, by the trades.
    pub units: f64,
    /// In the holdings table, when that says something else.
    pub held: Option<f64>,
    #[serde(flatten)]
    pub all: Earned,
    /// The return on the same money in each index.
    pub sp500: Option<f64>,
    pub nzx50: Option<f64>,
    /// Trades without an amount.
    pub guessed: usize,
    /// More sold than bought: left out of the totals.
    pub short: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct YearLine {
    pub year: i32,
    #[serde(flatten)]
    pub all: Earned,
    pub sp500: Option<f64>,
    pub nzx50: Option<f64>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Paid {
    pub date: NaiveDate,
    pub symbol: String,
    pub amount: f64,
}

/// A share in the holdings table that no trade mentions.
#[derive(Debug, Clone, Serialize)]
pub struct Untraded {
    pub symbol: String,
    pub name: String,
    pub units: f64,
    pub cost: Option<f64>,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct ReturnsView {
    pub trades: Vec<Trade>,
    pub lines: Vec<ReturnLine>,
    /// The share looked at; None for all of them. What follows is about it.
    pub one: Option<String>,
    pub all: Earned,
    pub sp500: Option<Earned>,
    pub nzx50: Option<Earned>,
    pub course: Vec<Point>,
    /// The gain on the same money, on the days of `course`.
    pub sp500_course: Vec<f64>,
    pub nzx50_course: Vec<f64>,
    pub years: Vec<YearLine>,
    /// Newest first.
    pub dividends: Vec<Paid>,
    pub untraded: Vec<Untraded>,
    pub prices_at: Option<i64>,
    pub note: Option<String>,
}

/// The ex-dividend day where the share trades. Events have New Zealand's date, which is a day on
/// from the morning in the Americas.
fn local_day(symbol: &str, date: NaiveDate) -> i64 {
    let americas = !symbol.contains('.') || [".TO", ".V"].iter().any(|e| symbol.ends_with(e));
    day_number(date) - i64::from(americas)
}

/// Dividends (how much a unit) and splits (how many units each became) from a share's dates.
fn payouts(symbol: &str, events: &[Event]) -> (Closes, Closes) {
    let (mut dividends, mut splits) = (vec![], vec![]);
    for e in events {
        let day = local_day(symbol, e.date);
        match e.kind {
            Kind::Dividend if e.title.starts_with("Ex") => dividends.extend(e.actual.as_ref().and_then(|a| a.split(' ').next()?.parse::<f64>().ok()).filter(|x| *x > 0.0).map(|x| (day, x))),
            Kind::Split => splits.extend(e.title.rsplit(' ').next().and_then(|r| r.split_once(':')).and_then(|(a, b)| Some(a.parse::<f64>().ok()? / b.parse::<f64>().ok()?)).filter(|x| *x > 0.0 && x.is_finite()).map(|x| (day, x))),
            _ => {}
        }
    }
    (dividends, splits)
}

fn refs(s: &[Story]) -> Vec<&Story> {
    s.iter().collect()
}

/// Two counts of the same units; tables round.
fn same_units(a: f64, b: f64) -> bool {
    (a - b).abs() <= 0.005 * a.abs().max(b.abs())
}

impl Service {
    pub(crate) fn trades(&self) -> Vec<Trade> {
        self.store().blob(KEY).ok().flatten().and_then(|(_, j)| serde_json::from_str(&j).ok()).unwrap_or_default()
    }

    /// Reads trades from a pasted table without saving them.
    pub fn read_trades(&self, text: &str) -> Result<ReadTrades> {
        let held = self.holdings().map(|(_, rows)| together(&rows)).unwrap_or_default();
        mm_core::trades::parse(text, &held).map_err(|e| anyhow!(e))
    }

    /// Saves trades, in place of those before or added to them. Returns how many were new.
    pub fn save_trades(&self, mut new: Vec<Trade>, add: bool) -> Result<usize> {
        let latest = nz_date(Utc::now().timestamp()) + Duration::days(1);
        for t in &mut new {
            t.ticker = t.ticker.trim().to_string();
            if !is_valid_symbol(&t.ticker) {
                return Err(anyhow!("{} doesn't look like a ticker", if t.ticker.is_empty() { "An empty one" } else { &t.ticker }));
            }
            if t.date > latest || t.date.year() < 1970 {
                return Err(anyhow!("{}: a trade on {} can't be right", t.ticker, t.date));
            }
            if !t.units.is_finite() || t.units == 0.0 || t.cash.is_some_and(|c| !c.is_finite() || c < 0.0) {
                return Err(anyhow!("Check the units and amount of {} on {}", t.ticker, t.date));
            }
            if !(t.currency.len() == 3 && t.currency.chars().all(|c| c.is_ascii_alphabetic())) {
                return Err(anyhow!("{}: a currency has three letters, like NZD", t.ticker));
            }
        }
        let mut all = if add { self.trades() } else { vec![] };
        let n = merge(&mut all, new);
        let mut s = self.store();
        // The shares to price may be others now.
        s.delete_blob(crate::holdings::PRICES)?;
        if all.is_empty() {
            s.delete_blob(KEY)?;
        } else {
            s.put_blob(KEY, Utc::now().timestamp(), &serde_json::to_string(&all)?)?;
        }
        Ok(n)
    }

    pub async fn my_returns(&self, one: Option<&str>) -> Result<ReturnsView> {
        let trades = self.trades();
        let held: Vec<Held> = self.holdings().map(|(_, rows)| together(&rows)).unwrap_or_default();
        let traded: BTreeSet<String> = trades.iter().map(|t| t.ticker.clone()).collect();
        let mut v = ReturnsView {
            untraded: held.iter().filter(|h| !traded.contains(&h.ticker)).map(|h| Untraded { symbol: h.ticker.clone(), name: h.name.clone(), units: h.units, cost: h.cost }).collect(),
            one: one.filter(|s| traded.contains(*s)).map(str::to_string),
            ..Default::default()
        };
        if trades.is_empty() {
            return Ok(v);
        }
        let (prices, note) = self.holding_prices(&held).await;
        // What a share is quoted in: London's are in pence.
        let quoted = |s: &str| prices.get(s).and_then(|p| p.q.currency.clone()).unwrap_or_else(|| if s.ends_with(".L") { "GBp".into() } else { currency_of(s).into() });
        let codes: BTreeSet<String> = trades.iter().flat_map(|t| [quoted(&t.ticker), t.currency.clone()]).chain(["USD".into()]).map(|c| unit(&c).0.to_string()).collect();
        let fetch: BTreeSet<String> = traded.iter().cloned().chain(codes.iter().filter_map(|c| fx_symbol(c))).chain([SP500_ALL.into(), NZX50.into()]).collect();
        let all: Vec<String> = fetch.into_iter().collect();
        stream::iter(all)
            .map(|s| async move {
                let _ = self.ensure_daily(&s).await;
                if has_company_dates(&s) {
                    self.sync_company(&s).await;
                }
            })
            .buffer_unordered(PARALLEL)
            .collect::<Vec<_>>()
            .await;
        let rates = Rates(codes.iter().filter_map(|c| Some((c.clone(), steady(&self.closes_to_now(&prices, &fx_symbol(c)?, EVER))))).collect());
        let today = day_number(nz_date(Utc::now().timestamp()));
        // The indexes in NZ dollars.
        let sp: Closes = self.closes_to_now(&prices, SP500_ALL, EVER).into_iter().filter_map(|(d, c)| Some((d, c * rates.at("USD", d)?))).collect();
        let nz = self.closes_to_now(&prices, NZX50, EVER);
        let stories: Vec<(String, Story)> = traded
            .iter()
            .map(|s| {
                let events = self.store().events_for(s).unwrap_or_default();
                let (dividends, splits) = payouts(s, &events);
                let past = Past { currency: quoted(s), closes: self.closes_to_now(&prices, s, EVER), dividends, splits };
                let own: Vec<Trade> = trades.iter().filter(|t| t.ticker == *s).cloned().collect();
                (s.clone(), story(&own, &past, &rates, today))
            })
            .collect();
        let twins = [&sp, &nz].map(|index| stories.iter().map(|(_, s)| twin(s, index)).collect::<Vec<Option<Story>>>());
        let alone = |s: &Option<Story>| s.as_ref().and_then(|s| earned(&[s], -1, today).rate);
        v.lines = stories
            .iter()
            .enumerate()
            .map(|(i, (symbol, s))| {
                let units = s.units_on(today);
                let table = held.iter().find(|h| h.ticker == *symbol);
                ReturnLine {
                    symbol: symbol.clone(),
                    name: prices.get(symbol).map(|p| p.q.name.clone()).filter(|n| !n.is_empty() && n != symbol).or_else(|| table.map(|h| h.name.clone())).or_else(|| trades.iter().find(|t| t.ticker == *symbol && !t.name.is_empty()).map(|t| t.name.clone())).unwrap_or_default(),
                    units,
                    held: table.map(|h| h.units).filter(|h| !same_units(*h, units)),
                    all: earned(&[s], -1, today),
                    sp500: alone(&twins[0][i]),
                    nzx50: alone(&twins[1][i]),
                    guessed: s.guessed,
                    short: s.short,
                }
            })
            .collect();
        v.lines.sort_by(|a, b| b.all.worth.total_cmp(&a.all.worth).then(b.all.gain.total_cmp(&a.all.gain)));
        let counted = |i: &usize| match &v.one {
            Some(o) => stories[*i].0 == *o,
            None => !stories[*i].1.short,
        };
        let picked: Vec<usize> = (0..stories.len()).filter(counted).collect();
        let mine: Vec<&Story> = picked.iter().map(|i| &stories[*i].1).collect();
        // Every share's money or none of it: part of it can't be compared with the whole.
        let whole = |twins: &[Option<Story>]| picked.iter().map(|i| twins[*i].clone()).collect::<Option<Vec<Story>>>().filter(|t| !t.is_empty());
        let (sp_twin, nz_twin) = (whole(&twins[0]), whole(&twins[1]));
        v.all = earned(&mine, -1, today);
        v.sp500 = sp_twin.as_ref().map(|t| earned(&refs(t), -1, today));
        v.nzx50 = nz_twin.as_ref().map(|t| earned(&refs(t), -1, today));
        if let Some(first) = v.all.first {
            let days = days_to_draw(first, today, POINTS);
            v.course = course(&mine, &days);
            let gains = |t: Option<Vec<Story>>| t.map(|t| course(&refs(&t), &days).into_iter().map(|p| p.gain).collect()).unwrap_or_default();
            (v.sp500_course, v.nzx50_course) = (gains(sp_twin), gains(nz_twin));
            let index = |c: &Closes, from: i64, to: i64| if on(c, from).is_some() { change(c, from, to) } else { None };
            v.years = years(first, today).into_iter().map(|(year, from, to)| YearLine { year, all: earned(&mine, from, to), sp500: index(&sp, from.max(first), to), nzx50: index(&nz, from.max(first), to) }).collect();
        }
        v.dividends = picked.iter().flat_map(|i| stories[*i].1.dividends.iter().map(|(d, amount)| Paid { date: NaiveDate::default() + Duration::days(*d), symbol: stories[*i].0.clone(), amount: *amount })).collect();
        v.dividends.sort_by(|a, b| b.date.cmp(&a.date).then(b.amount.total_cmp(&a.amount)));
        v.prices_at = Some(prices.at).filter(|t| *t > 0);
        v.note = note;
        v.trades = trades;
        Ok(v)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn trade(ticker: &str, date: &str, units: f64) -> Trade {
        Trade { date: date.parse().unwrap(), ticker: ticker.into(), name: String::new(), units, cash: Some(100.0), currency: "NZD".into() }
    }

    #[test]
    fn payouts_come_from_the_saved_dates() {
        let event = |date: &str, title: &str, kind: Kind, actual: Option<&str>| {
            let mut e = Event::new(date.parse().unwrap(), "US", title, kind, 1, "yahoo");
            e.actual = actual.map(Into::into);
            e
        };
        let events = [event("2031-03-02", "Ex-dividend", Kind::Dividend, Some("0.24 USD")), event("2031-03-20", "Dividend paid", Kind::Dividend, None), event("2031-06-01", "Ex-dividend", Kind::Dividend, None), event("2031-05-02", "Share split 4:1", Kind::Split, None), event("2031-04-02", "Results", Kind::Results, Some("EPS 1"))];
        let day = |s: &str| day_number(s.parse().unwrap());
        // It was still the day before in New York.
        assert_eq!(payouts("DEMO1", &events), (vec![(day("2031-03-01"), 0.24)], vec![(day("2031-05-01"), 4.0)]));
        assert_eq!(payouts("DEMO1.NZ", &events).0[0].0, day("2031-03-02"));
    }

    #[tokio::test]
    async fn trades_are_saved_added_to_and_deleted() {
        let svc = Service::with_store(mm_store::Store::open_in_memory().unwrap(), std::env::temp_dir());
        assert!(svc.my_returns(None).await.unwrap().trades.is_empty());
        assert_eq!(svc.save_trades(vec![trade("DEMO1", "2024-01-05", 5.0)], true).unwrap(), 1);
        assert_eq!(svc.save_trades(vec![trade("DEMO1", "2024-01-05", 5.0), trade("DEMO1.NZ", "2024-01-04", 2.0)], true).unwrap(), 1);
        assert_eq!(svc.trades().iter().map(|t| t.ticker.as_str()).collect::<Vec<_>>(), ["DEMO1.NZ", "DEMO1"]);
        for bad in [trade("../x", "2024-01-05", 1.0), trade("DEMO1", "2999-01-05", 1.0), trade("DEMO1", "2024-01-05", 0.0), Trade { currency: "dollars".into(), ..trade("DEMO1", "2024-01-05", 1.0) }] {
            assert!(svc.save_trades(vec![bad], true).is_err());
        }
        assert_eq!(svc.trades().len(), 2);
        svc.save_trades(vec![], false).unwrap();
        assert!(svc.trades().is_empty());
    }

    /// Against the real Yahoo: `cargo test -p mm-service live_my_returns -- --ignored --nocapture`.
    #[tokio::test]
    #[ignore]
    async fn live_my_returns() {
        let svc = Service::with_store(mm_store::Store::open_in_memory().unwrap(), std::env::temp_dir());
        let t = "Date,Ticker,Exchange,Type,Units,Price,Currency\n2019-06-03,AAPL,NASDAQ,Buy,2,175,USD\n2021-01-05,AAPL,NASDAQ,Sell,4,,USD\n2020-03-20,AIR,NZX,Buy,1000,,NZD\n2022-07-01,BHP,ASX,Buy,10,41,AUD\n2023-01-10,VOD,LSE,Buy,100,0.85,GBP\n2026-06-01,VOO,NYSE,Buy,1,,USD";
        svc.save_trades(svc.read_trades(t).unwrap().trades, false).unwrap();
        for one in [None, Some("AAPL")] {
            let t0 = std::time::Instant::now();
            let v = svc.my_returns(one).await.unwrap();
            println!("took {:?} note {:?}\n all {:?}\n sp {:?}\n nz {:?}", t0.elapsed(), v.note, v.all, v.sp500, v.nzx50);
            v.lines.iter().for_each(|l| println!("  {:8} {:20} u {:8.3} guessed {} short {} sp {:?} nz {:?} {:?}", l.symbol, l.name, l.units, l.guessed, l.short, l.sp500, l.nzx50, l.all));
            v.years.iter().for_each(|y| println!("  {} {:?} sp {:?} nz {:?}", y.year, y.all.rate, y.sp500, y.nzx50));
            println!("  {} points, last {:?} {:?} {:?}; {} dividends, last {:?}", v.course.len(), v.course.last(), v.sp500_course.last(), v.nzx50_course.last(), v.dividends.len(), v.dividends.first());
        }
    }
}

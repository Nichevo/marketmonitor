//! Charts and trend reads in NZ dollars: which exchange rates a symbol needs, reading them from
//! the store, and what the rate did to the change on a chart. The sums are in
//! [`mm_core::athome`].

use crate::charts::{self, ChartData, Range};
use crate::holdings::fx_symbol;
use crate::sync::Service;
use anyhow::Result;
use chrono::{DateTime, Utc};
use mm_core::athome::{convert, currency, is_money, months, steady, through_dollar};
use mm_core::bars::trading_day;
use mm_core::holdings::{unit, Closes, HOME};
use mm_core::Bar;
use mm_store::Store;
use serde::Serialize;

/// Fewer daily rates than this is no history: Yahoo keeps only today's for the krona and a few
/// others against the NZ dollar, but all of it against the US dollar.
const SHORT: usize = 100;
/// The rate stands until this long after its day starts, for bars within a later day.
const DAY_ENDS: i64 = 21 * 3600;

/// How a chart shown in NZ dollars came about.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Abroad {
    /// The currency it trades in (GBP for a price in pence).
    pub currency: String,
    /// NZ dollars for one of that currency, as of each bar.
    pub rates: Vec<f64>,
    /// NZ dollars for one of the price's own units (a penny, for a price in pence), now.
    pub each: f64,
    /// The change over the chart in its own currency, and that currency's against the NZ dollar,
    /// in percent. Together they make the chart's change.
    pub own_pct: Option<f64>,
    pub rate_pct: Option<f64>,
    /// The first rate there is, when the share's own history starts before it.
    pub from: Option<i64>,
}

/// Exchange rates for a symbol, in NZ dollars for one of the currency.
pub(crate) struct Rates {
    currency: String,
    per: f64,
    /// By trading day.
    days: Closes,
    /// By time, for bars within the day.
    times: Closes,
}

impl Rates {
    /// Daily bars, each at its day's rate.
    pub fn days(&self, bars: &[Bar]) -> Vec<Bar> {
        convert(bars, &self.days, self.per, trading_day)
    }

    /// Bars within the day, each at the rate of the moment.
    fn times(&self, bars: &[Bar]) -> Vec<Bar> {
        convert(bars, &self.times, self.per, |t| t)
    }
}

pub(crate) enum InHome {
    /// It trades in NZ dollars.
    Already,
    Rates(Rates),
    /// Why it stays as it is.
    Not(String),
}

fn short(s: &Store, pair: &str) -> bool {
    s.bars(pair, "1d", None).is_ok_and(|b| b.len() < SHORT)
}

impl Service {
    /// What Yahoo quotes a symbol in.
    fn quoted_in(&self, s: &Store, symbol: &str) -> Result<Option<String>> {
        let said = s.quote(symbol)?.and_then(|q| q.currency);
        Ok(currency(symbol, said.as_deref()).map(str::to_string))
    }

    /// Asks for a price when the symbol's currency isn't known yet.
    pub async fn learn_currency(&self, symbol: &str) {
        let known = self.quoted_in(&self.store(), symbol).ok().flatten().is_some();
        if !known && is_money(symbol) {
            self.refresh(&[symbol.to_string()]).await;
        }
    }

    /// The exchange rates to have before a symbol can be shown in NZ dollars. Ask again once they
    /// are here: when Yahoo has no history for the pair, the way through the US dollar is needed.
    pub fn rates_needed(&self, symbol: &str) -> Vec<String> {
        let s = self.store();
        let Some(c) = self.quoted_in(&s, symbol).ok().flatten().filter(|_| is_money(symbol)) else { return vec![] };
        let Some(direct) = fx_symbol(&c) else { return vec![] };
        let tried = s.fetched(&direct, "1d").ok().flatten().is_some();
        let through = if tried && short(&s, &direct) { fx_symbol("USD").into_iter().chain([format!("{}=X", unit(&c).0)]).collect() } else { vec![] };
        std::iter::once(direct).chain(through).collect()
    }

    /// A symbol's exchange rates from the store. `since` is where bars within the day start, on
    /// charts that have them.
    pub(crate) fn in_home(&self, s: &Store, symbol: &str, since: Option<i64>) -> Result<InHome> {
        if !is_money(symbol) {
            return Ok(InHome::Not("This isn't an amount of money".into()));
        }
        let Some(c) = self.quoted_in(s, symbol)? else { return Ok(InHome::Not("Its currency isn't known yet".into())) };
        let (code, per) = unit(&c);
        if code == HOME && per == 1.0 {
            return Ok(InHome::Already);
        }
        let days = |sym: &str| -> Result<Closes> { Ok(steady(&self.daily_now(s, sym)?.iter().map(|b| (trading_day(b.t), b.c)).collect::<Vec<_>>())) };
        let within = |sym: &str, from: i64| -> Result<Closes> {
            let mut v = Closes::new();
            for iv in ["5m", "60m"] {
                // The hourly ones only from before the first 5-minute one.
                let until = v.first().map_or(i64::MAX, |x: &(i64, f64)| x.0);
                let more: Closes = s.bars(sym, iv, Some(from))?.iter().filter(|b| b.t < until).map(|b| (b.t, b.c)).collect();
                v.splice(0..0, more);
            }
            Ok(steady(&v))
        };
        let direct = format!("{code}{HOME}=X");
        let (dollar, foreign) = (format!("USD{HOME}=X"), format!("{code}=X"));
        let through = short(s, &direct) && !short(s, &foreign);
        let d = if through { through_dollar(&days(&dollar)?, &days(&foreign)?) } else { days(&direct)? };
        if d.is_empty() {
            return Ok(InHome::Not(format!("No exchange rates for {code} here yet")));
        }
        let mut times = Closes::new();
        if let Some(from) = since {
            let w = if through { through_dollar(&within(&dollar, from)?, &within(&foreign, from)?) } else { within(&direct, from)? };
            let first = w.first().map_or(i64::MAX, |x| x.0);
            // The days before the first of them, and all of them when there are none.
            times = d.iter().map(|(day, r)| (day * 86_400 + DAY_ENDS, *r)).filter(|x| x.0 < first).collect();
            times.extend(w);
        }
        Ok(InHome::Rates(Rates { currency: code.to_string(), per, days: d, times }))
    }

    /// A market's daily closes for the line beside a share's, in NZ dollars when that is how the
    /// share is shown. None when they can't be.
    pub(crate) fn market_at_home(&self, s: &Store, symbol: &str) -> Result<Option<Vec<Bar>>> {
        let daily = self.daily_now(s, symbol)?;
        Ok(match self.in_home(s, symbol, None)? {
            InHome::Already => Some(daily),
            InHome::Rates(r) => Some(r.days(&daily)),
            InHome::Not(_) => None,
        })
    }
}

/// A chart in NZ dollars from bars in the share's own currency. For MAX these are the daily ones,
/// so that every day counts at its own rate.
pub(crate) fn build(symbol: &str, range: Range, stored: &[Bar], extra: &[Bar], now: DateTime<Utc>, rates: &Rates) -> ChartData {
    let turn = |b: &[Bar]| if range.is_intraday() { rates.times(b) } else { rates.days(b) };
    let fold = |b: Vec<Bar>| if range == Range::Max { months(&b) } else { b };
    let (home, home_extra) = (turn(stored), turn(extra));
    // The share's own bars from where the rates begin, so that both start together.
    let start = home.first().map_or(i64::MAX, |b| b.t);
    let own: Vec<Bar> = stored.iter().filter(|b| b.t >= start).copied().collect();
    let cut = own.len() < stored.len();
    let own = charts::build(symbol, range, &fold(own), extra, now);
    let mut c = charts::build(symbol, range, &fold(home), &home_extra, now);
    let each: Vec<f64> = c.bars.iter().zip(&own.bars).map(|(h, o)| if o.c != 0.0 { h.c / o.c } else { f64::NAN }).collect();
    let from = c.bars.first().map(|b| b.t).filter(|t| cut && t - start < 32 * 86_400);
    c.abroad = Some(Abroad {
        currency: rates.currency.clone(),
        each: each.iter().rev().copied().find(|r| r.is_finite()).unwrap_or(0.0),
        rates: each.iter().map(|r| r * rates.per).collect(),
        own_pct: own.change_pct,
        rate_pct: c.change_pct.zip(own.change_pct).filter(|x| x.1 > -100.0).map(|(h, o)| ((1.0 + h / 100.0) / (1.0 + o / 100.0) - 1.0) * 100.0),
        from,
    });
    c
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sync::Service;
    use mm_store::Quote;
    use std::path::PathBuf;

    const DAY: i64 = 86_400;
    /// 20 September 2026.
    const NOW: i64 = 20_716 * DAY;

    /// `n` daily bars up to today, at half past two in the afternoon UTC.
    fn put(svc: &Service, symbol: &str, currency: Option<&str>, n: i64, price: impl Fn(i64) -> f64) {
        let bars: Vec<Bar> = (0..n).map(|i| { let p = price(i); Bar::new(NOW - (n - 1 - i) * DAY + 14 * 3600 + 1800, p, p, p, p, 1.0) }).collect();
        let mut s = svc.store();
        s.put_bars(symbol, "1d", &bars).unwrap();
        s.mark_fetched(symbol, "1d", NOW, true).unwrap();
        if currency.is_some() {
            s.put_quote(&Quote { symbol: symbol.into(), currency: currency.map(str::to_string), price: Some(price(n - 1)), prev_close: Some(price(n - 2)), ..Default::default() }).unwrap();
        }
    }

    fn service() -> Service {
        Service::with_store(Store::open_in_memory().unwrap(), PathBuf::from("/tmp"))
    }

    fn now() -> DateTime<Utc> {
        DateTime::from_timestamp(NOW + 22 * 3600, 0).unwrap()
    }

    #[test]
    fn a_flat_share_abroad_rises_as_the_nz_dollar_falls() {
        let svc = service();
        put(&svc, "ZZZA", Some("USD"), 800, |_| 100.0);
        put(&svc, "^GSPC", Some("USD"), 800, |i| 1000.0 + i as f64);
        put(&svc, "USDNZD=X", None, 800, |i| 1.0 + i as f64 / 1000.0);
        let own = svc.chart("ZZZA", Range::Y1, now()).unwrap();
        assert_eq!((own.change_pct, own.abroad.is_none(), own.as_is.clone()), (Some(0.0), true, None));
        let c = svc.chart_in("ZZZA", Range::Y1, now(), true).unwrap();
        let a = c.abroad.unwrap();
        assert_eq!(c.bars.len(), own.bars.len());
        assert!((c.bars.last().unwrap().c - 179.9).abs() < 1e-9);
        assert_eq!((a.currency.as_str(), a.rates.len(), a.from), ("USD", c.bars.len(), None));
        assert!((a.each - 1.799).abs() < 1e-9);
        // All of the change is the exchange rate's.
        assert_eq!(a.own_pct, Some(0.0));
        assert!((a.rate_pct.unwrap() - c.change_pct.unwrap()).abs() < 1e-9 && a.rate_pct.unwrap() > 20.0);
        // The line for the S&P 500 is in NZ dollars too, and says so.
        assert!((c.market.last().unwrap().unwrap() - 1799.0 * 1.799).abs() < 1e-6);
        assert_eq!(c.market_name.as_deref(), Some("S&P 500 in NZ$"));
        let t = svc.analysis("ZZZA", true).unwrap();
        let day = t.returns.iter().find(|r| r.0 == "1D").unwrap().1.unwrap();
        assert!(t.in_home && (day - (1.799 / 1.798 - 1.0) * 100.0).abs() < 1e-9);
        let t = svc.analysis("ZZZA", false).unwrap();
        assert!(!t.in_home && t.returns[0].1 == Some(0.0));
    }

    #[test]
    fn max_starts_where_the_rates_do_and_counts_months() {
        let svc = service();
        put(&svc, "ZZZB.L", Some("GBp"), 3000, |i| 500.0 + i as f64);
        put(&svc, "GBPNZD=X", None, 1000, |_| 2.0);
        let c = svc.chart_in("ZZZB.L", Range::Max, now(), true).unwrap();
        assert!((33..=34).contains(&c.bars.len()), "{}", c.bars.len());
        assert!((c.bars.last().unwrap().c - 69.98).abs() < 1e-9);
        let a = c.abroad.unwrap();
        assert_eq!((a.currency.as_str(), a.from), ("GBP", Some(c.bars[0].t)));
        assert!((a.rates[0] - 2.0).abs() < 1e-9 && (a.each - 0.02).abs() < 1e-12 && a.rate_pct.unwrap().abs() < 1e-9);
        // A year back there are rates for all of it.
        assert_eq!(svc.chart_in("ZZZB.L", Range::Y1, now(), true).unwrap().abroad.unwrap().from, None);
    }

    #[test]
    fn some_stay_as_they_are() {
        let svc = service();
        put(&svc, "ZZZC.NZ", Some("NZD"), 100, |_| 5.0);
        put(&svc, "^VIX", Some("USD"), 100, |_| 20.0);
        put(&svc, "ZZZD.AX", Some("AUD"), 100, |_| 3.0);
        put(&svc, "^GSPC", Some("USD"), 100, |_| 1000.0);
        put(&svc, "USDNZD=X", None, 200, |_| 1.5);
        let get = |s: &str| svc.chart_in(s, Range::M3, now(), true).unwrap();
        let nz = get("ZZZC.NZ");
        assert_eq!((nz.bars.last().unwrap().c, nz.abroad.is_none(), nz.as_is.as_deref()), (5.0, true, Some("It trades in NZ dollars")));
        // What it is compared with is in NZ dollars all the same.
        assert_eq!(nz.market.last().unwrap(), &Some(1500.0));
        let vix = get("^VIX");
        assert_eq!((vix.bars.last().unwrap().c, vix.market.last().unwrap()), (20.0, &Some(1000.0)));
        assert!(vix.as_is.is_some() && vix.market_name.as_deref() == Some("S&P 500"));
        assert_eq!(get("ZZZD.AX").as_is.as_deref(), Some("No exchange rates for AUD here yet"));
        assert_eq!(svc.rates_needed("ZZZD.AX"), ["AUDNZD=X"]);
        assert!(svc.rates_needed("ZZZC.NZ").is_empty() && svc.rates_needed("^VIX").is_empty() && svc.rates_needed("ZZZQ").is_empty());
    }

    #[test]
    fn a_currency_goes_through_the_us_dollar_when_it_must() {
        let svc = service();
        put(&svc, "ZZZE.ST", Some("SEK"), 300, |_| 200.0);
        assert_eq!(svc.rates_needed("ZZZE.ST"), ["SEKNZD=X"]);
        // Yahoo has only today's.
        put(&svc, "SEKNZD=X", None, 1, |_| 0.18);
        assert_eq!(svc.rates_needed("ZZZE.ST"), ["SEKNZD=X", "USDNZD=X", "SEK=X"]);
        put(&svc, "USDNZD=X", None, 300, |_| 1.8);
        put(&svc, "SEK=X", None, 300, |_| 10.0);
        let c = svc.chart_in("ZZZE.ST", Range::M6, now(), true).unwrap();
        assert!((c.bars[0].c - 36.0).abs() < 1e-9);
    }

    #[test]
    fn bars_within_the_day_go_by_the_moments_rate() {
        let svc = service();
        put(&svc, "ZZZF", Some("USD"), 100, |_| 10.0);
        put(&svc, "USDNZD=X", None, 100, |_| 1.5);
        let open = NOW + 14 * 3600 + 1800;
        let five = |c: f64| (0..12).map(|i| Bar::new(open + i * 300, c, c, c, c, 1.0)).collect::<Vec<_>>();
        svc.store().put_bars("ZZZF", "5m", &five(10.0)).unwrap();
        // No rates within the day: the day's before.
        let c = svc.chart_in("ZZZF", Range::D1, now(), true).unwrap();
        assert_eq!((c.bars.len(), c.bars[0].c), (12, 15.0));
        let rates: Vec<Bar> = five(0.0).iter().enumerate().map(|(i, b)| { let r = 1.5 + i as f64 / 100.0; Bar::new(b.t, r, r, r, r, 0.0) }).collect();
        svc.store().put_bars("USDNZD=X", "5m", &rates).unwrap();
        let c = svc.chart_in("ZZZF", Range::D1, now(), true).unwrap();
        assert!((c.bars[0].c - 15.0).abs() < 1e-9 && (c.bars[11].c - 16.1).abs() < 1e-9);
    }

    /// Real prices: `cargo test -p mm-service live_in_nz_dollars -- --ignored --nocapture`.
    #[tokio::test]
    #[ignore]
    async fn live_in_nz_dollars() {
        let svc = service();
        for s in ["AAPL", "SHEL.L", "VOLV-B.ST", "FPH.NZ", "^TNX"] {
            svc.ensure_history(s).await.unwrap();
            svc.learn_currency(s).await;
            for _ in 0..2 {
                for r in svc.rates_needed(s) {
                    println!("  {r}: {:?}", svc.ensure_history(&r).await);
                }
            }
            for r in [Range::D1, Range::M1, Range::Y1, Range::Y10, Range::Max] {
                let c = svc.chart_in(s, r, Utc::now(), true).unwrap();
                let a = c.abroad.unwrap_or_default();
                println!("{s} {} bars {} last {:?} change {:.2?} own {:.2?} rate {:.2?} each {:.5} {} from {:?} {:?}", r.code(), c.bars.len(), c.bars.last().map(|b| b.c), c.change_pct, a.own_pct, a.rate_pct, a.each, a.currency, a.from.and_then(|t| DateTime::from_timestamp(t, 0)).map(|d| d.date_naive()), c.as_is);
            }
            println!("  {:.1?}", svc.analysis(s, true).unwrap().returns);
        }
    }
}

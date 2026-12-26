//! Chart data for a range button (1D ... MAX): which stored bars to use, folded to a sensible
//! bar size, with moving averages, Bollinger bands, RSI and MACD worked out on the longer history
//! first so the lines are right from the first bar shown.

use crate::athome::Abroad;
use chrono::{DateTime, Datelike, NaiveDate, Utc};
use mm_core::bars::fold;
use mm_core::hours::exchange_of;
use mm_core::indicators::{bollinger, macd, rsi, sma, Band, Macd};
use mm_core::Bar;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Range {
    #[serde(rename = "1D")]
    D1,
    #[serde(rename = "5D")]
    D5,
    #[serde(rename = "1M")]
    M1,
    #[serde(rename = "3M")]
    M3,
    #[serde(rename = "6M")]
    M6,
    #[serde(rename = "YTD")]
    Ytd,
    #[serde(rename = "1Y")]
    Y1,
    #[serde(rename = "5Y")]
    Y5,
    #[serde(rename = "10Y")]
    Y10,
    #[serde(rename = "20Y")]
    Y20,
    #[serde(rename = "MAX")]
    Max,
}

impl Range {
    pub const ALL: [Range; 11] = [Range::D1, Range::D5, Range::M1, Range::M3, Range::M6, Range::Ytd, Range::Y1, Range::Y5, Range::Y10, Range::Y20, Range::Max];

    pub fn parse(s: &str) -> Option<Range> {
        Some(match s.to_uppercase().as_str() {
            "1D" => Range::D1,
            "5D" => Range::D5,
            "1M" => Range::M1,
            "3M" => Range::M3,
            "6M" => Range::M6,
            "YTD" => Range::Ytd,
            "1Y" => Range::Y1,
            "5Y" => Range::Y5,
            "10Y" => Range::Y10,
            "20Y" => Range::Y20,
            "MAX" => Range::Max,
            _ => return None,
        })
    }

    pub fn code(self) -> &'static str {
        match self {
            Range::D1 => "1D",
            Range::D5 => "5D",
            Range::M1 => "1M",
            Range::M3 => "3M",
            Range::M6 => "6M",
            Range::Ytd => "YTD",
            Range::Y1 => "1Y",
            Range::Y5 => "5Y",
            Range::Y10 => "10Y",
            Range::Y20 => "20Y",
            Range::Max => "MAX",
        }
    }

    /// The stored interval the range is drawn from.
    pub fn source(self) -> &'static str {
        match self {
            Range::D1 | Range::D5 => "5m",
            Range::M1 => "60m",
            Range::M3 | Range::M6 | Range::Ytd | Range::Y1 | Range::Y5 | Range::Y10 | Range::Y20 => "1d",
            Range::Max => "1mo",
        }
    }

    /// The bar size shown, for the label under the chart.
    pub fn bar_label(self) -> &'static str {
        match self {
            Range::D1 => "5 min",
            Range::D5 => "15 min",
            Range::M1 => "1 hour",
            Range::M3 | Range::M6 | Range::Ytd | Range::Y1 | Range::Y5 => "1 day",
            Range::Y10 | Range::Y20 => "1 week",
            Range::Max => "1 month",
        }
    }

    pub fn is_intraday(self) -> bool {
        matches!(self, Range::D1 | Range::D5 | Range::M1)
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct ChartData {
    pub symbol: String,
    pub range: Range,
    pub bar_label: &'static str,
    pub bars: Vec<Bar>,
    pub sma20: Vec<Option<f64>>,
    pub sma50: Vec<Option<f64>>,
    pub sma200: Vec<Option<f64>>,
    /// Kalman-filter trend: the smoothed price and its daily change in percent.
    pub kalman: Vec<Option<(f64, f64)>>,
    /// The market to compare with (S&P 500, or the home market) and its close as of each bar
    /// (empty on intraday charts and on the market's own chart).
    pub market_symbol: Option<String>,
    pub market_name: Option<String>,
    pub market: Vec<Option<f64>>,
    pub bands: Vec<Option<Band>>,
    pub rsi: Vec<Option<f64>>,
    pub macd: Vec<Option<Macd>>,
    /// Change from the first close shown to the last, in percent.
    pub change_pct: Option<f64>,
    pub high: Option<f64>,
    pub low: Option<f64>,
    /// Set when the chart was turned into NZ dollars.
    pub abroad: Option<Abroad>,
    /// NZ dollars were asked for, but it stays as it is: why.
    pub as_is: Option<String>,
}

/// Weekly bars starting on Mondays, from daily bars. Each day counts on its own trading date:
/// Monday's session in Auckland and Sydney starts on Sunday in UTC.
pub fn weekly(daily: &[Bar]) -> Vec<Bar> {
    const MONDAY: i64 = 4 * 86400; // 1970-01-05 was a Monday
    let shifted: Vec<Bar> = daily.iter().map(|b| Bar { t: mm_core::bars::trading_day(b.t) * 86400 - MONDAY, ..*b }).collect();
    fold(&shifted, 7 * 86400).into_iter().map(|b| Bar { t: b.t + MONDAY, ..b }).collect()
}

/// The exchange-local calendar date of a bar.
pub(crate) fn local_date(symbol: &str, t: i64) -> NaiveDate {
    let ex = exchange_of(symbol);
    DateTime::<Utc>::from_timestamp(t, 0).unwrap_or_default().with_timezone(&ex.tz).date_naive()
}

/// Bars from the last `days` trading dates (in the exchange's own time zone).
fn last_dates(symbol: &str, bars: &[Bar], days: usize) -> usize {
    let mut seen: Vec<NaiveDate> = Vec::new();
    for (i, b) in bars.iter().enumerate().rev() {
        let d = local_date(symbol, b.t);
        if seen.last() != Some(&d) {
            if seen.len() == days {
                return i + 1;
            }
            seen.push(d);
        }
    }
    0
}

/// Index of the first bar at or after `t`.
fn first_from(bars: &[Bar], t: i64) -> usize {
    bars.partition_point(|b| b.t < t)
}

/// Builds the chart for a range from the stored bars of [`Range::source`] (for 1M, the hourly bars
/// with any newer 5-minute bars folded in as `extra`). `now` sets where calendar ranges start.
pub fn build(symbol: &str, range: Range, stored: &[Bar], extra: &[Bar], now: DateTime<Utc>) -> ChartData {
    let mut series: Vec<Bar> = match range {
        Range::D1 => stored.to_vec(),
        Range::D5 => fold(stored, 900),
        Range::M1 => {
            let mut h = stored.to_vec();
            let recent = fold(extra, 3600);
            if let Some(first) = recent.first() {
                h.retain(|b| b.t < first.t);
            }
            h.extend(recent);
            h
        }
        Range::Y10 | Range::Y20 => weekly(stored),
        _ => stored.to_vec(),
    };
    series.dedup_by_key(|b| b.t);

    let day = 86400;
    let start = match range {
        Range::D1 => last_dates(symbol, &series, 1),
        Range::D5 => last_dates(symbol, &series, 5),
        Range::M1 => first_from(&series, now.timestamp() - 31 * day),
        Range::M3 => first_from(&series, now.timestamp() - 92 * day),
        Range::M6 => first_from(&series, now.timestamp() - 183 * day),
        Range::Ytd => {
            let jan1 = NaiveDate::from_ymd_opt(now.year(), 1, 1).unwrap().and_hms_opt(0, 0, 0).unwrap().and_utc().timestamp();
            first_from(&series, jan1)
        }
        Range::Y1 => first_from(&series, now.timestamp() - 366 * day),
        Range::Y5 => first_from(&series, now.timestamp() - (5 * 365 + 2) * day),
        Range::Y10 => first_from(&series, now.timestamp() - (10 * 365 + 3) * day),
        Range::Y20 => first_from(&series, now.timestamp() - (20 * 365 + 5) * day),
        Range::Max => 0,
    };

    let c = mm_core::bars::closes(&series);
    let cut = |v: Vec<Option<f64>>| v[start..].to_vec();
    let sma20 = cut(sma(&c, 20));
    let sma50 = cut(sma(&c, 50));
    let sma200 = cut(sma(&c, 200));
    let kalman = mm_core::models::kalman_trend(&c).into_iter().enumerate().map(|(i, (l, sl))| (i >= 10).then_some((l, sl * 100.0))).collect::<Vec<_>>();
    let kalman = if kalman.len() == c.len() { kalman[start..].to_vec() } else { vec![None; c.len() - start] };
    let bands = bollinger(&c, 20, 2.0)[start..].to_vec();
    let rsi = cut(rsi(&c, 14));
    let macd = macd(&c, 12, 26, 9)[start..].to_vec();
    let bars = series[start..].to_vec();

    // Change against the previous close where there is one (so 1D matches the quote's change).
    let base = if start > 0 { Some(series[start - 1].c) } else { bars.first().map(|b| b.o) };
    let change_pct = match (base, bars.last()) {
        (Some(a), Some(l)) if a != 0.0 => Some((l.c / a - 1.0) * 100.0),
        _ => None,
    };
    let high = bars.iter().map(|b| b.h).reduce(f64::max);
    let low = bars.iter().map(|b| b.l).reduce(f64::min);
    ChartData { symbol: symbol.to_string(), range, bar_label: range.bar_label(), bars, sma20, sma50, sma200, kalman, market_symbol: None, market_name: None, market: vec![], bands, rsi, macd, change_pct, high, low, abroad: None, as_is: None }
}

/// A market's close as of each bar: the last market close before the next bar starts (so a
/// weekly or monthly bar gets the market's close at the end of that week or month), carried
/// over days the market was shut.
pub fn align_closes(bars: &[Bar], market: &[Bar]) -> Vec<Option<f64>> {
    let day = mm_core::bars::trading_day;
    bars.iter()
        .enumerate()
        .map(|(i, b)| {
            let until = bars.get(i + 1).map(|n| day(n.t) - 1).unwrap_or(i64::MAX).max(day(b.t));
            let k = market.partition_point(|m| day(m.t) <= until);
            (k > 0).then(|| market[k - 1].c)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    #[test]
    fn market_closes_line_up_by_date() {
        let b = |d: i64, c: f64| Bar { t: d * 86_400, o: c, h: c, l: c, c, v: 0.0 };
        let share = vec![b(1, 10.0), b(2, 11.0), b(3, 12.0), b(10, 13.0)];
        let market = vec![b(0, 99.0), b(1, 100.0), b(3, 103.0), b(7, 107.0), b(9, 109.0)];
        let got = align_closes(&share, &market);
        // Day 2 the market was shut: day 1's close carried. Day 3's bar takes the market's last
        // close before day 10 (day 9), as a weekly bar would.
        assert_eq!(got, vec![Some(100.0), Some(100.0), Some(109.0), Some(109.0)]);
    }

    use super::*;

    fn daily(n: usize, from: i64) -> Vec<Bar> {
        (0..n).map(|i| {
            let p = 100.0 + i as f64;
            Bar::new(from + i as i64 * 86400, p, p + 1.0, p - 1.0, p + 0.5, 10.0)
        }).collect()
    }

    #[test]
    fn ranges_parse_both_ways() {
        for r in Range::ALL {
            assert_eq!(Range::parse(r.code()), Some(r));
        }
        assert_eq!(Range::parse("ytd"), Some(Range::Ytd));
        assert_eq!(Range::parse("2W"), None);
    }

    #[test]
    fn weeks_start_on_monday() {
        // 2024-01-01 was a Monday.
        let mon = 1704067200;
        let w = weekly(&daily(14, mon));
        assert_eq!(w.len(), 2);
        assert_eq!(w[0].t, mon);
        assert_eq!(w[1].t, mon + 7 * 86400);
        assert_eq!(w[0].o, 100.0);
        assert_eq!(w[0].c, 106.5);
    }

    #[test]
    fn one_year_keeps_warmup_for_averages() {
        let now = DateTime::from_timestamp(1704067200 + 600 * 86400, 0).unwrap();
        let bars = daily(600, 1704067200);
        let c = build("NVDA", Range::Y1, &bars, &[], now);
        assert!(c.bars.len() >= 365 && c.bars.len() <= 367);
        // The 200-day average already has values on the first bar shown.
        assert!(c.sma200[0].is_some());
        assert_eq!(c.bars.len(), c.rsi.len());
        assert!(c.change_pct.unwrap() > 0.0);
    }

    #[test]
    fn one_day_is_last_local_date() {
        // Two NZ trading days of 5-minute bars: 22:00 UTC is 10-11 am in Auckland.
        let d1 = 1733263200; // 2024-12-03 22:00 UTC = 4 Dec 11:00 NZDT
        let mut bars = Vec::new();
        for day in 0..2 {
            for k in 0..60 {
                let t = d1 + day * 86400 + k * 300;
                bars.push(Bar::new(t, 10.0, 10.0, 10.0, 10.0 + day as f64, 1.0));
            }
        }
        let now = DateTime::from_timestamp(d1 + 2 * 86400, 0).unwrap();
        let c = build("FPH.NZ", Range::D1, &bars, &[], now);
        assert_eq!(c.bars.len(), 60);
        assert_eq!(c.bars[0].t, d1 + 86400);
        // Change is against the day before's last close.
        assert!((c.change_pct.unwrap() - 10.0).abs() < 1e-9);
    }

    #[test]
    fn month_merges_hourly_and_recent_five_minute_bars() {
        let h: Vec<Bar> = (0..10).map(|i| Bar::new(i * 3600, 1.0, 1.0, 1.0, 1.0, 1.0)).collect();
        let m5: Vec<Bar> = (0..24).map(|i| Bar::new(9 * 3600 + i * 300, 2.0, 2.0, 2.0, 2.0, 1.0)).collect();
        let now = DateTime::from_timestamp(12 * 3600, 0).unwrap();
        let c = build("NVDA", Range::M1, &h, &m5, now);
        assert_eq!(c.bars.len(), 11);
        assert_eq!(c.bars[9].c, 2.0);
    }
}

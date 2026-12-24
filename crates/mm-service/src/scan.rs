//! The trend scanner (one row per symbol from its daily history) and the movers list.

use mm_core::indicators::rsi;
use mm_core::trend::{self, Direction, Signal};
use mm_core::Bar;
use mm_store::Quote;
use serde::Serialize;

#[derive(Debug, Clone, Serialize)]
pub struct ScanRow {
    pub symbol: String,
    pub short: Direction,
    pub medium: Direction,
    pub long: Option<Direction>,
    pub rsi: Option<f64>,
    /// Below the 52-week high, in percent (0 = at the high).
    pub from_high_pct: f64,
    /// Above the 52-week low, in percent.
    pub from_low_pct: f64,
    /// The most recent signal in the last 10 trading days.
    pub latest: Option<Signal>,
    /// 1 when short, medium and long all point up, -1 when all down, else 0.
    pub agree: i8,
}

pub fn row(symbol: &str, daily: &[Bar]) -> Option<ScanRow> {
    let read = trend::read(daily, None)?;
    let last = daily.last()?;
    let c = mm_core::bars::closes(daily);
    let r = rsi(&c, 14).last().copied().flatten();
    let cutoff = daily.get(daily.len().saturating_sub(10)).map(|b| b.t).unwrap_or(0);
    let latest = read.signals.iter().find(|s| s.t >= cutoff).cloned();
    let dirs = [Some(read.short), Some(read.medium), read.long];
    let agree = if dirs.iter().all(|d| *d == Some(Direction::Up)) {
        1
    } else if dirs.iter().all(|d| *d == Some(Direction::Down)) {
        -1
    } else {
        0
    };
    Some(ScanRow {
        symbol: symbol.to_string(),
        short: read.short,
        medium: read.medium,
        long: read.long,
        rsi: r,
        from_high_pct: (last.c / read.high_52w - 1.0) * 100.0,
        from_low_pct: (last.c / read.low_52w - 1.0) * 100.0,
        latest,
        agree,
    })
}

#[derive(Debug, Clone, Serialize)]
pub struct Movers {
    pub up: Vec<Quote>,
    pub down: Vec<Quote>,
    pub rising: usize,
    pub falling: usize,
}

/// Biggest rises and falls among `quotes`, `n` each, plus how many rose and fell.
pub fn movers(quotes: &[Quote], n: usize) -> Movers {
    let mut with: Vec<(f64, &Quote)> = quotes.iter().filter_map(|q| q.change_pct().map(|c| (c, q))).collect();
    with.sort_by(|a, b| b.0.total_cmp(&a.0));
    let rising = with.iter().filter(|(c, _)| *c > 0.0).count();
    let falling = with.iter().filter(|(c, _)| *c < 0.0).count();
    let up = with.iter().filter(|(c, _)| *c > 0.0).take(n).map(|(_, q)| (*q).clone()).collect();
    let down = with.iter().rev().filter(|(c, _)| *c < 0.0).take(n).map(|(_, q)| (*q).clone()).collect();
    Movers { up, down, rising, falling }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn q(s: &str, p: f64, prev: f64) -> Quote {
        Quote { symbol: s.into(), price: Some(p), prev_close: Some(prev), ..Default::default() }
    }

    #[test]
    fn movers_sorted_both_ways() {
        let m = movers(&[q("A", 101.0, 100.0), q("B", 95.0, 100.0), q("C", 110.0, 100.0), q("D", 99.0, 100.0), q("E", 100.0, 100.0)], 2);
        assert_eq!(m.up.iter().map(|q| q.symbol.as_str()).collect::<Vec<_>>(), ["C", "A"]);
        assert_eq!(m.down.iter().map(|q| q.symbol.as_str()).collect::<Vec<_>>(), ["B", "D"]);
        assert_eq!((m.rising, m.falling), (2, 2));
    }

    #[test]
    fn a_stopped_share_has_no_move_today() {
        let gone = Quote { stopped: Some(mm_core::stopped::Stopped::Gone), ..q("A", 101.0, 100.0) };
        assert_eq!(movers(&[gone, q("B", 95.0, 100.0)], 2).rising, 0);
    }

    #[test]
    fn steady_rise_scans_as_up() {
        let bars: Vec<Bar> = (0..300)
            .map(|i| {
                let p = 100.0 * 1.002f64.powi(i) + if i % 7 == 0 { -0.5 } else { 0.3 };
                Bar::new(i as i64 * 86400, p, p + 0.5, p - 0.5, p, 1000.0)
            })
            .collect();
        let r = row("X", &bars).unwrap();
        assert_eq!(r.medium, Direction::Up);
        assert!(r.from_high_pct <= 0.0 && r.from_high_pct > -2.0);
        assert!(r.from_low_pct > 0.0);
        // The newest of its signals, not the first found.
        let all = trend::read(&bars, None).unwrap().signals;
        assert_eq!(r.latest.unwrap().t, all.iter().map(|s| s.t).max().unwrap());
    }

    #[test]
    fn the_latest_signal_is_the_newest() {
        // Flat, then a jump over every average 5 days ago and a new high today.
        let bars: Vec<Bar> = (0..300)
            .map(|i| {
                let p = if i < 295 { 100.0 - (i % 3) as f64 * 0.1 } else { 110.0 + i as f64 / 100.0 };
                Bar::new(i as i64 * 86400, p, p + 0.1, p - 0.1, p, 1000.0)
            })
            .collect();
        let signals = trend::read(&bars, None).unwrap().signals;
        assert!(signals.len() > 1 && signals.last().unwrap().t < bars[299].t);
        assert_eq!(row("X", &bars).unwrap().latest.unwrap().t, bars[299].t);
    }
}

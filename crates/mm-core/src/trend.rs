//! The "trend read": short, medium and long trend, momentum, strength against a benchmark,
//! volatility, support and resistance, a trend line through swing points, and recent signals.
//! Works on daily bars in time order.

use crate::indicators::{atr, rsi, sma};
use crate::Bar;
use serde::Serialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum Direction {
    Up,
    Down,
    Sideways,
}

#[derive(Debug, Clone, Serialize)]
pub struct Line {
    pub kind: String,
    pub t1: i64,
    pub p1: f64,
    pub t2: i64,
    pub p2: f64,
    /// Where the line is at the last bar.
    pub now: f64,
}

#[derive(Debug, Clone, Serialize)]
pub struct Signal {
    pub t: i64,
    pub text: String,
    /// +1 good for the price, -1 bad, 0 neither.
    pub tone: i8,
}

#[derive(Debug, Clone, Serialize)]
pub struct Row {
    pub label: String,
    pub value: String,
    pub why: String,
    pub tone: i8,
}

#[derive(Debug, Clone, Serialize)]
pub struct TrendRead {
    pub short: Direction,
    pub medium: Direction,
    pub long: Option<Direction>,
    pub rows: Vec<Row>,
    pub support: Option<f64>,
    pub resistance: Option<f64>,
    pub trend_line: Option<Line>,
    /// Newest first.
    pub signals: Vec<Signal>,
    pub high_52w: f64,
    pub low_52w: f64,
}

const DAY: i64 = 86_400;

fn slope_dir(a: Option<f64>, b: Option<f64>) -> Option<f64> {
    Some(b? - a?)
}

/// Indexes of swing lows (`low == true`) or highs: bars whose low (high) is the extreme of the
/// `k` bars either side.
pub fn swings(bars: &[Bar], k: usize, low: bool) -> Vec<usize> {
    let mut out = Vec::new();
    if bars.len() < 2 * k + 1 {
        return out;
    }
    for i in k..bars.len() - k {
        let v = if low { bars[i].l } else { bars[i].h };
        let window = &bars[i - k..=i + k];
        let extreme = if low {
            window.iter().all(|b| b.l >= v)
        } else {
            window.iter().all(|b| b.h <= v)
        };
        if extreme {
            out.push(i);
        }
    }
    out
}

fn pct(a: f64, b: f64) -> f64 {
    (a / b - 1.0) * 100.0
}

/// The trend read for `bars` (daily), optionally against a benchmark's daily bars.
pub fn read(bars: &[Bar], benchmark: Option<(&str, &[Bar])>) -> Option<TrendRead> {
    if bars.len() < 30 {
        return None;
    }
    let c: Vec<f64> = bars.iter().map(|b| b.c).collect();
    let n = c.len();
    let last = c[n - 1];
    let s20 = sma(&c, 20);
    let s50 = sma(&c, 50);
    let s200 = sma(&c, 200);
    let mut rows = Vec::new();

    let short = match (s20[n - 1], slope_dir(s20[n - 6], s20[n - 1])) {
        (Some(m), Some(sl)) if last > m && sl > 0.0 => Direction::Up,
        (Some(m), Some(sl)) if last < m && sl < 0.0 => Direction::Down,
        _ => Direction::Sideways,
    };
    rows.push(Row {
        label: "Short (20 days)".into(),
        value: format!("{short:?}"),
        why: match s20[n - 1] {
            Some(m) => format!("Price {} 20-day average ({:+.1}%)", if last >= m { "above" } else { "below" }, pct(last, m)),
            None => "Not enough history".into(),
        },
        tone: tone(short),
    });

    let medium = match (s20[n - 1], s50[n - 1]) {
        (Some(a), Some(b)) if a > b * 1.005 => Direction::Up,
        (Some(a), Some(b)) if a < b * 0.995 => Direction::Down,
        (Some(_), Some(_)) => Direction::Sideways,
        _ => short,
    };
    rows.push(Row {
        label: "Medium (50 days)".into(),
        value: format!("{medium:?}"),
        why: match (s20[n - 1], s50[n - 1]) {
            (Some(a), Some(b)) => format!("20-day average {} 50-day", if a >= b { "above" } else { "below" }),
            _ => "Not enough history".into(),
        },
        tone: tone(medium),
    });

    let long = s200[n - 1].map(|m| {
        let rising = slope_dir(s200[n - 21], s200[n - 1]).unwrap_or(0.0) >= 0.0;
        if last > m && rising {
            Direction::Up
        } else if last < m && !rising {
            Direction::Down
        } else {
            Direction::Sideways
        }
    });
    rows.push(Row {
        label: "Long (200 days)".into(),
        value: long.map(|d| format!("{d:?}")).unwrap_or_else(|| "-".into()),
        why: match s200[n - 1] {
            Some(m) => format!("{} 200-day average by {:.1}%", if last >= m { "Above" } else { "Below" }, pct(last, m).abs()),
            None => "Needs 200 days of history".into(),
        },
        tone: long.map(tone).unwrap_or(0),
    });

    let r = rsi(&c, 14);
    if let Some(rv) = r[n - 1] {
        let (value, t) = match rv {
            v if v >= 70.0 => ("Overbought", -1),
            v if v >= 55.0 => ("Strong", 1),
            v if v > 45.0 => ("Neutral", 0),
            v if v > 30.0 => ("Weak", -1),
            _ => ("Oversold", 1),
        };
        rows.push(Row { label: "Momentum".into(), value: value.into(), why: format!("RSI 14 is {rv:.0}"), tone: t });
    }

    if let Some((name, b)) = benchmark {
        // By date, not by count of bars: crypto trades every day, and holidays differ.
        let ret = |x: &[Bar]| -> Option<f64> {
            let k = x.partition_point(|b| b.t <= bars[n - 1].t - 91 * DAY).checked_sub(1)?;
            Some(pct(x[x.len() - 1].c, x[k].c))
        };
        if let (Some(a), Some(bm)) = (ret(bars), ret(b)) {
            let d = a - bm;
            rows.push(Row {
                label: format!("vs {name}"),
                value: if d > 2.0 { "Leading" } else if d < -2.0 { "Lagging" } else { "In line" }.into(),
                why: format!("{d:+.1}% over 3 months"),
                tone: if d > 2.0 { 1 } else if d < -2.0 { -1 } else { 0 },
            });
        }
    }

    let a = atr(bars, 14);
    if let Some(av) = a[n - 1] {
        let now = av / last * 100.0;
        let mut hist: Vec<f64> = a.iter().zip(&c).skip(n.saturating_sub(250)).filter_map(|(x, p)| x.map(|x| x / p * 100.0)).collect();
        hist.sort_by(f64::total_cmp);
        let med = hist[hist.len() / 2];
        rows.push(Row {
            label: "Volatility".into(),
            value: if now > med * 1.3 { "High" } else if now < med * 0.75 { "Low" } else { "Normal" }.into(),
            why: format!("Daily range {now:.1}% of price"),
            tone: 0,
        });
    }

    let recent = bars.partition_point(|b| b.t <= bars[n - 1].t - 365 * DAY);
    let year = &bars[recent..];
    let high_52w = year.iter().map(|b| b.h).fold(f64::MIN, f64::max);
    let low_52w = year.iter().map(|b| b.l).fold(f64::MAX, f64::min);

    let lows = swings(bars, 5, true);
    let highs = swings(bars, 5, false);
    let support = lows.iter().rev().filter(|&&i| i >= recent).map(|&i| bars[i].l).filter(|&p| p < last).fold(None, |m: Option<f64>, p| Some(m.map_or(p, |m| m.max(p))));
    let resistance = highs.iter().rev().filter(|&&i| i >= recent).map(|&i| bars[i].h).filter(|&p| p > last).fold(None, |m: Option<f64>, p| Some(m.map_or(p, |m| m.min(p))));

    let trend_line = line_through(bars, &lows, true).or_else(|| line_through(bars, &highs, false));

    let mut signals = Vec::new();
    let from = n.saturating_sub(15);
    for i in from.max(1)..n {
        let cross = |a: &[Option<f64>], b: &[Option<f64>]| -> Option<i8> {
            let (a0, b0, a1, b1) = (a[i - 1]?, b[i - 1]?, a[i]?, b[i]?);
            if a0 <= b0 && a1 > b1 {
                Some(1)
            } else if a0 >= b0 && a1 < b1 {
                Some(-1)
            } else {
                None
            }
        };
        if let Some(d) = cross(&s20, &s50) {
            signals.push(Signal { t: bars[i].t, text: format!("20/50 cross {}", if d > 0 { "up" } else { "down" }), tone: d });
        }
        if let Some(d) = cross(&s50, &s200) {
            signals.push(Signal { t: bars[i].t, text: if d > 0 { "Golden cross (50/200)" } else { "Death cross (50/200)" }.into(), tone: d });
        }
        let px: Vec<Option<f64>> = c.iter().map(|v| Some(*v)).collect();
        if let Some(d) = cross(&px, &s200) {
            signals.push(Signal { t: bars[i].t, text: format!("Crossed {} 200-day", if d > 0 { "above" } else { "below" }), tone: d });
        }
    }
    if bars[n - 1].h >= high_52w && year.len() >= 200 {
        signals.push(Signal { t: bars[n - 1].t, text: "New 52-week high".into(), tone: 1 });
    }
    if bars[n - 1].l <= low_52w && year.len() >= 200 {
        signals.push(Signal { t: bars[n - 1].t, text: "New 52-week low".into(), tone: -1 });
    }
    if let Some(r) = r[n - 1] {
        if r >= 70.0 {
            signals.push(Signal { t: bars[n - 1].t, text: format!("RSI {r:.0}, overbought"), tone: -1 });
        } else if r <= 30.0 {
            signals.push(Signal { t: bars[n - 1].t, text: format!("RSI {r:.0}, oversold"), tone: 1 });
        }
    }
    signals.sort_by_key(|s| std::cmp::Reverse(s.t));

    Some(TrendRead { short, medium, long, rows, support, resistance, trend_line, signals, high_52w, low_52w })
}

fn tone(d: Direction) -> i8 {
    match d {
        Direction::Up => 1,
        Direction::Down => -1,
        Direction::Sideways => 0,
    }
}

/// A line through the last two swing lows if the second is higher (an uptrend), or the last two
/// swing highs if the second is lower (a downtrend).
fn line_through(bars: &[Bar], idx: &[usize], lows: bool) -> Option<Line> {
    let n = bars.len();
    let pts: Vec<usize> = idx.iter().copied().filter(|&i| i + 150 >= n).collect();
    let (&i1, &i2) = (pts.get(pts.len().checked_sub(2)?)?, pts.last()?);
    let p = |i: usize| if lows { bars[i].l } else { bars[i].h };
    let (p1, p2) = (p(i1), p(i2));
    let ok = if lows { p2 > p1 } else { p2 < p1 };
    if !ok || i2 == i1 {
        return None;
    }
    let slope = (p2 - p1) / (i2 - i1) as f64;
    Some(Line {
        kind: if lows { "uptrend" } else { "downtrend" }.into(),
        t1: bars[i1].t,
        p1,
        t2: bars[i2].t,
        p2,
        now: p1 + slope * (n - 1 - i1) as f64,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn series(f: impl Fn(usize) -> f64, n: usize) -> Vec<Bar> {
        (0..n).map(|i| { let c = f(i); Bar::new(i as i64 * 86400, c, c * 1.01, c * 0.99, c, 1000.0) }).collect()
    }

    #[test]
    fn steady_rise_reads_up_on_every_timeframe() {
        let b = series(|i| 100.0 + i as f64 * 0.5 + (i as f64 * 0.7).sin() * 2.0, 260);
        let r = read(&b, None).unwrap();
        assert_eq!(r.short, Direction::Up);
        assert_eq!(r.medium, Direction::Up);
        assert_eq!(r.long, Some(Direction::Up));
        assert!(r.rows.iter().any(|x| x.label == "Momentum"));
    }

    #[test]
    fn steady_fall_reads_down() {
        let b = series(|i| 300.0 - i as f64 * 0.5 + (i as f64 * 0.7).sin() * 2.0, 260);
        let r = read(&b, None).unwrap();
        assert_eq!(r.short, Direction::Down);
        assert_eq!(r.medium, Direction::Down);
        assert_eq!(r.long, Some(Direction::Down));
    }

    #[test]
    fn short_history_has_no_long_trend() {
        let b = series(|i| 100.0 + i as f64, 60);
        let r = read(&b, None).unwrap();
        assert_eq!(r.long, None);
        assert!(read(&b[..20], None).is_none());
    }

    #[test]
    fn swing_lows_are_found() {
        let b = series(|i| 100.0 + ((i as f64) / 6.0).sin() * 10.0, 80);
        let lows = swings(&b, 5, true);
        assert!(!lows.is_empty());
        for &i in &lows {
            assert!(b[i - 5..=i + 5].iter().all(|x| x.l >= b[i].l));
        }
    }

    #[test]
    fn rising_wave_gets_an_uptrend_line() {
        let b = series(|i| 100.0 + i as f64 * 0.3 + ((i as f64) / 5.0).sin() * 6.0, 200);
        let r = read(&b, None).unwrap();
        let l = r.trend_line.expect("trend line");
        assert_eq!(l.kind, "uptrend");
        assert!(l.p2 > l.p1);
    }

    #[test]
    fn benchmark_comparison() {
        let a = series(|i| 100.0 + i as f64, 120);
        let b = series(|_| 100.0, 120);
        let r = read(&a, Some(("SOX", &b))).unwrap();
        let row = r.rows.iter().find(|x| x.label == "vs SOX").unwrap();
        assert_eq!(row.value, "Leading");
    }

    #[test]
    fn cross_signal_is_reported() {
        // Falls for 100 days then rises sharply: the 20-day crosses above the 50-day near the end.
        let b = series(|i| if i < 100 { 200.0 - i as f64 } else { 100.0 + (i - 100) as f64 * 3.0 }, 118);
        let r = read(&b, None).unwrap();
        assert!(r.signals.iter().any(|s| s.text == "20/50 cross up"), "{:?}", r.signals);
    }
}

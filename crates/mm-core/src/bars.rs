use serde::{Deserialize, Serialize};

/// One price bar. `t` is the bar's start as Unix seconds (UTC).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Bar {
    pub t: i64,
    pub o: f64,
    pub h: f64,
    pub l: f64,
    pub c: f64,
    pub v: f64,
}

impl Bar {
    pub fn new(t: i64, o: f64, h: f64, l: f64, c: f64, v: f64) -> Self {
        Self { t, o, h, l, c, v }
    }
}

/// The trading date of a daily bar, as days since 1970. Yahoo stamps a daily bar at the open: 9 or
/// 10 in the evening UTC the day before in New Zealand, half past two in the afternoon in New York.
/// Nine hours on puts both on their own date.
pub fn trading_day(t: i64) -> i64 {
    (t + 9 * 3600).div_euclid(86_400)
}

/// The previous close behind today's change. Yahoo's own figure is days old for many indexes (the
/// S&P 500, NZX 50, ASX 200, DAX and more), while the change it gives in percent is right, so the
/// close is worked back from the change when the two disagree. A change that would put the close
/// more than a quarter away from the one given is left out: Yahoo sometimes sends a wild one.
pub fn previous_close(price: Option<f64>, given: Option<f64>, change_pct: Option<f64>) -> Option<f64> {
    let given = given.filter(|g| g.is_finite() && *g > 0.0);
    let implied = match (price, change_pct) {
        (Some(p), Some(c)) if p > 0.0 && c.is_finite() && c > -100.0 => Some(p / (1.0 + c / 100.0)),
        _ => None,
    };
    match (given, implied) {
        (Some(g), Some(i)) => Some(if (1e-4..0.25).contains(&(i / g - 1.0).abs()) { i } else { g }),
        (g, i) => g.or(i),
    }
}

/// Closing prices of a run of bars.
pub fn closes(bars: &[Bar]) -> Vec<f64> {
    bars.iter().map(|b| b.c).collect()
}

/// The lowest and highest price of the last year: `year` holds its daily bars and `price` is the
/// latest price. None when the bars cover too little of the year to say.
pub fn year_range(year: &[Bar], price: Option<f64>) -> Option<(f64, f64)> {
    let good: Vec<&Bar> = year.iter().filter(|b| b.l > 0.0 && b.h >= b.l).collect();
    if good.len() < 200 {
        return None;
    }
    let price = price.filter(|p| *p > 0.0);
    let lo = good.iter().map(|b| b.l).chain(price).fold(f64::INFINITY, f64::min);
    let hi = good.iter().map(|b| b.h).chain(price).fold(0.0, f64::max);
    Some((lo, hi))
}

/// Where a price sits in a range: 0 at the low, 1 at the high.
pub fn place_in(price: f64, (lo, hi): (f64, f64)) -> Option<f64> {
    (hi > lo).then(|| ((price - lo) / (hi - lo)).clamp(0.0, 1.0))
}

/// Folds bars into longer bars that start every `secs` seconds (for example 5-minute bars into
/// hourly ones). Bars must be in time order.
pub fn fold(bars: &[Bar], secs: i64) -> Vec<Bar> {
    let mut out: Vec<Bar> = Vec::new();
    for b in bars {
        let start = b.t - b.t.rem_euclid(secs);
        match out.last_mut() {
            Some(last) if last.t == start => {
                last.h = last.h.max(b.h);
                last.l = last.l.min(b.l);
                last.c = b.c;
                last.v += b.v;
            }
            _ => out.push(Bar { t: start, ..*b }),
        }
    }
    out
}

/// Daily bars closer together than this are for the same day. Real ones are a day apart, or a bit
/// over half a day around a short holiday session on the futures markets.
pub const SAME_DAY: i64 = 12 * 3600;

/// Yahoo ends daily and monthly history with a bar for the latest trade, stamped with the time of
/// that trade, often beside the real bar for the same day. Real bars start on a whole 5 minutes.
fn is_live(b: &Bar) -> bool {
    b.t.rem_euclid(300) != 0
}

/// Short bars (`secs` long) with Yahoo's live bar put where it belongs. An answer ends with a bar
/// for the latest trade, stamped with the time of that trade; saved as it is, a new one would be
/// added at every check. It goes into the bar it falls in, or starts that bar.
pub fn settle(bars: &[Bar], secs: i64) -> Vec<Bar> {
    let mut out: Vec<Bar> = Vec::with_capacity(bars.len());
    for b in bars {
        match out.last_mut() {
            _ if !is_live(b) => out.push(*b),
            Some(last) if b.t - last.t < secs => {
                last.h = last.h.max(b.h);
                last.l = last.l.min(b.l);
                last.c = b.c;
            }
            // Counted from the bar before, as New York's hourly bars start on the half hour.
            Some(last) => {
                let t = b.t - (b.t - last.t).rem_euclid(secs);
                out.push(Bar { t, ..*b });
            }
            None => out.push(Bar { t: b.t - b.t.rem_euclid(secs), ..*b }),
        }
    }
    out
}

/// Runs of bars that belong to one day or month: each real bar with the live ones after it.
/// `near` is the closest two real bars can be and `far` the longest a day or month lasts.
fn periods(bars: &[Bar], near: i64, far: i64) -> Vec<&[Bar]> {
    let mut out = Vec::new();
    let mut from = 0;
    for i in 1..bars.len() {
        let gap = bars[i].t - bars[from].t;
        let joins = if is_live(&bars[i]) { gap < far } else { gap < near && !is_live(&bars[from]) };
        if !joins {
            out.push(&bars[from..i]);
            from = i;
        }
    }
    if from < bars.len() {
        out.push(&bars[from..]);
    }
    out
}

/// Daily bars with one bar a day. The day's real bar is kept; where there is none yet, the newest
/// live one is. Bars must be in time order.
pub fn one_a_day(bars: &[Bar]) -> Vec<Bar> {
    let pick = |p: &[Bar]| if is_live(&p[0]) { Bar { t: p[0].t, ..p[p.len() - 1] } } else { p[0] };
    periods(bars, SAME_DAY, 86_400).into_iter().map(pick).collect()
}

/// Monthly bars with one bar a month, the latest month brought up to the newest live bar.
pub fn one_a_month(bars: &[Bar]) -> Vec<Bar> {
    let periods = periods(bars, 27 * 86_400, 31 * 86_400);
    let mut out: Vec<Bar> = periods.iter().map(|p| p[0]).collect();
    if let (Some(last), Some([_, .., live])) = (out.last_mut(), periods.last()) {
        last.h = last.h.max(live.h);
        last.l = last.l.min(live.l);
        last.c = live.c;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_bar_falls_on_its_own_trading_date() {
        let day = 20_800;
        // New York's open in winter and summer, Auckland's (the evening before), Sydney's, London's.
        for hour in [14.5, 13.5, -3.0, -2.0, -1.0, 8.0] {
            assert_eq!(trading_day(day * 86_400 + (hour * 3600.0) as i64), day, "{hour}");
        }
    }

    #[test]
    fn previous_close_follows_the_change_given() {
        let near = |a: Option<f64>, b: f64| (a.unwrap() - b).abs() < 1e-6;
        // They agree: the figure given, to the cent.
        assert_eq!(previous_close(Some(101.0), Some(100.0), Some(1.0)), Some(100.0));
        // The close given is a day old.
        assert!(near(previous_close(Some(99.0), Some(98.0), Some(-1.0)), 100.0));
        // A wild change is not believed.
        assert_eq!(previous_close(Some(15.0), Some(14.8), Some(-49.5)), Some(14.8));
        assert_eq!(previous_close(Some(15.0), Some(14.8), None), Some(14.8));
        assert!(near(previous_close(Some(110.0), None, Some(10.0)), 100.0));
        assert_eq!(previous_close(None, None, Some(1.0)), None);
        assert_eq!(previous_close(Some(5.0), Some(0.0), None), None);
    }

    #[test]
    fn a_live_bar_joins_the_bar_it_falls_in() {
        let b = |t: i64, c: f64| Bar::new(t, c, c, c, c, 1.0);
        // In the 14:30 hourly bar; then past its end, in the 15:30 one.
        let half = 14 * 3600 + 1800;
        assert_eq!(settle(&[b(half, 10.0), b(half + 1207, 12.0)], 3600), vec![Bar::new(half, 10.0, 12.0, 10.0, 12.0, 1.0)]);
        assert_eq!(settle(&[b(half, 10.0), b(half + 3661, 12.0)], 3600), vec![b(half, 10.0), b(half + 3600, 12.0)]);
        // The next morning.
        assert_eq!(settle(&[b(half, 10.0), b(half + 86_400 + 31, 12.0)], 3600)[1].t, half + 86_400);
        assert_eq!(settle(&[b(645, 9.0)], 300), vec![b(600, 9.0)]);
        assert_eq!(settle(&[b(300, 9.0), b(600, 9.5)], 300).len(), 2);
    }

    #[test]
    fn live_bars_do_not_repeat_a_day() {
        let day = 86_400;
        let b = |t: i64, c: f64| Bar::new(t, c, c, c, c, 1.0);
        // Real bars at 21:00; live ones at the close, one of them on a whole hour.
        let o = 21 * 3600;
        let bars = [b(o, 10.0), b(o + 7 * 3600, 10.5), b(o + day, 11.0), b(o + day + 7 * 3600 + 17, 11.5), b(o + 2 * day, 12.0)];
        assert_eq!(one_a_day(&bars), vec![bars[0], bars[2], bars[4]]);
        // A market open all day, with a live bar late in it.
        let fx = [b(0, 1.0), b(23 * 3600 + 7, 1.1), b(day, 1.2)];
        assert_eq!(one_a_day(&fx), vec![fx[0], fx[2]]);
        // No real bar yet: the newest live one. The next day's real bar still counts.
        let live = [b(day + 7, 1.0), b(day + 607, 2.0), b(day + 18 * 3600, 3.0)];
        assert_eq!(one_a_day(&live), vec![b(day + 7, 2.0), live[2]].into_iter().map(|x| Bar { o: x.c, h: x.c, l: x.c, ..x }).collect::<Vec<_>>());
        // Daylight saving makes a 23-hour day: both bars are real.
        assert_eq!(one_a_day(&[b(0, 1.0), b(23 * 3600, 2.0)]).len(), 2);
        assert!(one_a_day(&[]).is_empty());
    }

    #[test]
    fn live_bars_do_not_repeat_a_month() {
        let day = 86_400;
        let b = |t: i64, c: f64| Bar::new(t, c, c + 1.0, c - 1.0, c, 1.0);
        let bars = [b(0, 10.0), b(20 * day + 7, 50.0), b(31 * day, 11.0), b(40 * day + 7, 30.0), b(41 * day + 7, 12.0)];
        let got = one_a_month(&bars);
        assert_eq!(got.len(), 2);
        assert_eq!(got[0], bars[0]);
        assert_eq!((got[1].t, got[1].o, got[1].h, got[1].c), (31 * day, 11.0, 13.0, 12.0));
    }

    #[test]
    fn year_range_includes_today() {
        let day = |i: i64, c: f64| Bar::new(i * 86_400, c, c + 1.0, c - 1.0, c, 1.0);
        let mut b: Vec<Bar> = (0..250).map(|i| day(i, 50.0 + (i % 10) as f64)).collect();
        assert_eq!(year_range(&b, Some(55.0)), Some((49.0, 60.0)));
        // A price past the saved bars stretches the range.
        assert_eq!(year_range(&b, Some(70.0)), Some((49.0, 70.0)));
        // A bar with no real low is skipped.
        b.push(Bar::new(0, 0.0, 0.0, 0.0, 0.0, 0.0));
        assert_eq!(year_range(&b, None), Some((49.0, 60.0)));
        assert_eq!(year_range(&b[..100], None), None);
        assert_eq!(place_in(55.0, (50.0, 60.0)), Some(0.5));
        assert_eq!(place_in(65.0, (50.0, 60.0)), Some(1.0));
        assert_eq!(place_in(50.0, (50.0, 50.0)), None);
    }

    #[test]
    fn fold_makes_hourly_bars() {
        let bars: Vec<Bar> = (0..24)
            .map(|i| Bar::new(i * 300, 10.0 + i as f64, 11.0 + i as f64, 9.0 + i as f64, 10.5 + i as f64, 1.0))
            .collect();
        let h = fold(&bars, 3600);
        assert_eq!(h.len(), 2);
        assert_eq!(h[0].t, 0);
        assert_eq!(h[0].o, 10.0);
        assert_eq!(h[0].h, 22.0);
        assert_eq!(h[0].l, 9.0);
        assert_eq!(h[0].c, 21.5);
        assert_eq!(h[0].v, 12.0);
        assert_eq!(h[1].t, 3600);
    }
}

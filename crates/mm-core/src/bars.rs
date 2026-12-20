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

/// Closing prices of a run of bars.
pub fn closes(bars: &[Bar]) -> Vec<f64> {
    bars.iter().map(|b| b.c).collect()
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

#[cfg(test)]
mod tests {
    use super::*;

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

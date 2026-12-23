//! Chart indicators. Each returns one value per input, `None` until there is enough history.

/// Simple moving average over `n` values.
pub fn sma(x: &[f64], n: usize) -> Vec<Option<f64>> {
    let mut out = vec![None; x.len()];
    if n == 0 {
        return out;
    }
    let mut sum = 0.0;
    for i in 0..x.len() {
        sum += x[i];
        if i >= n {
            sum -= x[i - n];
        }
        if i + 1 >= n {
            out[i] = Some(sum / n as f64);
        }
    }
    out
}

/// Exponential moving average, seeded with the simple average of the first `n` values.
pub fn ema(x: &[f64], n: usize) -> Vec<Option<f64>> {
    let mut out = vec![None; x.len()];
    if n == 0 || x.len() < n {
        return out;
    }
    let k = 2.0 / (n as f64 + 1.0);
    let mut e = x[..n].iter().sum::<f64>() / n as f64;
    out[n - 1] = Some(e);
    for i in n..x.len() {
        e = x[i] * k + e * (1.0 - k);
        out[i] = Some(e);
    }
    out
}

#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct Band {
    pub mid: f64,
    pub upper: f64,
    pub lower: f64,
}

/// Bollinger bands: `n`-period average plus and minus `k` standard deviations.
pub fn bollinger(x: &[f64], n: usize, k: f64) -> Vec<Option<Band>> {
    let m = sma(x, n);
    (0..x.len())
        .map(|i| {
            let mid = m[i]?;
            let var = x[i + 1 - n..=i].iter().map(|v| (v - mid).powi(2)).sum::<f64>() / n as f64;
            let sd = var.sqrt();
            Some(Band { mid, upper: mid + k * sd, lower: mid - k * sd })
        })
        .collect()
}

/// Relative strength index with Wilder's smoothing, 0 to 100.
pub fn rsi(x: &[f64], n: usize) -> Vec<Option<f64>> {
    let mut out = vec![None; x.len()];
    if n == 0 || x.len() <= n {
        return out;
    }
    let (mut gain, mut loss) = (0.0, 0.0);
    for i in 1..=n {
        let d = x[i] - x[i - 1];
        if d > 0.0 { gain += d } else { loss -= d }
    }
    gain /= n as f64;
    loss /= n as f64;
    // A price that hasn't moved is neither strong nor weak.
    let val = |g: f64, l: f64| if g + l == 0.0 { 50.0 } else { 100.0 * g / (g + l) };
    out[n] = Some(val(gain, loss));
    for i in n + 1..x.len() {
        let d = x[i] - x[i - 1];
        gain = (gain * (n as f64 - 1.0) + d.max(0.0)) / n as f64;
        loss = (loss * (n as f64 - 1.0) + (-d).max(0.0)) / n as f64;
        out[i] = Some(val(gain, loss));
    }
    out
}

#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct Macd {
    pub macd: f64,
    pub signal: f64,
    pub hist: f64,
}

/// MACD: fast EMA minus slow EMA, its `signal`-period EMA, and the gap between them.
pub fn macd(x: &[f64], fast: usize, slow: usize, signal: usize) -> Vec<Option<Macd>> {
    let f = ema(x, fast);
    let s = ema(x, slow);
    let line: Vec<Option<f64>> = f.iter().zip(&s).map(|(a, b)| Some((*a)? - (*b)?)).collect();
    let start = line.iter().position(|v| v.is_some());
    let mut out = vec![None; x.len()];
    if let Some(start) = start {
        let vals: Vec<f64> = line[start..].iter().map(|v| v.unwrap()).collect();
        let sig = ema(&vals, signal);
        for (j, sv) in sig.into_iter().enumerate() {
            if let Some(sv) = sv {
                let m = vals[j];
                out[start + j] = Some(Macd { macd: m, signal: sv, hist: m - sv });
            }
        }
    }
    out
}

/// Average true range with Wilder's smoothing.
pub fn atr(bars: &[crate::Bar], n: usize) -> Vec<Option<f64>> {
    let mut out = vec![None; bars.len()];
    if n == 0 || bars.len() <= n {
        return out;
    }
    let tr = |i: usize| {
        let b = bars[i];
        if i == 0 {
            b.h - b.l
        } else {
            let pc = bars[i - 1].c;
            (b.h - b.l).max((b.h - pc).abs()).max((b.l - pc).abs())
        }
    };
    let mut a = (1..=n).map(tr).sum::<f64>() / n as f64;
    out[n] = Some(a);
    for (i, slot) in out.iter_mut().enumerate().skip(n + 1) {
        a = (a * (n as f64 - 1.0) + tr(i)) / n as f64;
        *slot = Some(a);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Bar;

    fn close(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-6
    }

    #[test]
    fn sma_matches_hand_sums() {
        let s = sma(&[1.0, 2.0, 3.0, 4.0, 5.0], 3);
        assert_eq!(s, vec![None, None, Some(2.0), Some(3.0), Some(4.0)]);
    }

    #[test]
    fn ema_is_seeded_with_the_average() {
        let e = ema(&[2.0, 4.0, 6.0, 8.0], 3);
        assert_eq!(e[2], Some(4.0));
        // k = 0.5: 8*0.5 + 4*0.5
        assert_eq!(e[3], Some(6.0));
    }

    #[test]
    fn bollinger_of_a_flat_line_has_no_width() {
        let b = bollinger(&[5.0; 25], 20, 2.0);
        let last = b[24].clone().unwrap();
        assert!(close(last.upper, 5.0) && close(last.lower, 5.0));
        assert!(b[18].is_none());
    }

    #[test]
    fn rsi_is_100_when_only_rising_and_0_when_only_falling() {
        let up: Vec<f64> = (0..30).map(|i| i as f64).collect();
        assert_eq!(rsi(&up, 14)[29], Some(100.0));
        let down: Vec<f64> = (0..30).map(|i| 100.0 - i as f64).collect();
        assert!(close(rsi(&down, 14)[29].unwrap(), 0.0));
        assert_eq!(rsi(&[2.5; 30], 14)[29], Some(50.0));
    }

    #[test]
    fn rsi_known_value() {
        // Wilder's own 14-day example closes; his book gives about 70.5 on day 15.
        let c = [
            44.34, 44.09, 44.15, 43.61, 44.33, 44.83, 45.10, 45.42, 45.84, 46.08, 45.89, 46.03, 45.61, 46.28, 46.28,
        ];
        let r = rsi(&c, 14)[14].unwrap();
        assert!((r - 70.46).abs() < 0.1, "{r}");
    }

    #[test]
    fn macd_of_a_straight_line_settles_on_a_constant_gap() {
        let x: Vec<f64> = (0..200).map(|i| i as f64).collect();
        let m = macd(&x, 12, 26, 9);
        let last = m[199].clone().unwrap();
        assert!(close(last.macd, 7.0), "{}", last.macd);
        assert!(last.hist.abs() < 1e-6);
        assert!(m[30].is_none());
    }

    #[test]
    fn atr_of_equal_bars() {
        let bars: Vec<Bar> = (0..20).map(|i| Bar::new(i, 10.0, 11.0, 9.0, 10.0, 0.0)).collect();
        assert_eq!(atr(&bars, 14)[19], Some(2.0));
    }
}

//! Market models on daily prices, all computed on this PC:
//! - EWMA volatility (RiskMetrics): how jumpy a share is now, weighting recent days most.
//! - Ornstein-Uhlenbeck stretch: how far the price is from its own recent mean, in units of its
//!   usual spread, and how fast such gaps have closed (half-life).
//! - Kalman trend: a smooth trend line that follows the price without the lag of a moving average.
//! - Hidden Markov regimes: calm / normal / stressed market states from daily returns.
//! - GARCH(1,1) and DCC: correlations between shares that change over time.
//! - Markowitz and Black-Litterman: suggested mixes of the shares in a list.

use serde::Serialize;

pub const DAYS_A_YEAR: f64 = 252.0;

/// Daily log returns from closes.
pub fn log_returns(closes: &[f64]) -> Vec<f64> {
    closes.windows(2).filter(|w| w[0] > 0.0 && w[1] > 0.0).map(|w| (w[1] / w[0]).ln()).collect()
}

fn mean(x: &[f64]) -> f64 {
    if x.is_empty() { 0.0 } else { x.iter().sum::<f64>() / x.len() as f64 }
}

fn var(x: &[f64]) -> f64 {
    if x.len() < 2 {
        return 0.0;
    }
    let m = mean(x);
    x.iter().map(|v| (v - m).powi(2)).sum::<f64>() / (x.len() - 1) as f64
}

// ── EWMA volatility ─────────────────────────────────────────────────────────

/// Daily volatility after each return, RiskMetrics style (lambda 0.94), started from the first
/// 20 days' variance.
pub fn ewma_vol(r: &[f64], lambda: f64) -> Vec<f64> {
    if r.len() < 20 {
        return vec![];
    }
    let mut v = r[..20].iter().map(|x| x * x).sum::<f64>() / 20.0;
    r.iter()
        .map(|x| {
            v = lambda * v + (1.0 - lambda) * x * x;
            v.sqrt()
        })
        .collect()
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct VolRead {
    /// Yearly volatility now (0.25 = 25%).
    pub now: f64,
    /// Its average over the last year, and where now sits in the last year's range (0..1).
    pub year_avg: f64,
    pub place: f64,
}

pub fn vol_read(closes: &[f64]) -> Option<VolRead> {
    let v = ewma_vol(&log_returns(closes), 0.94);
    if v.len() < 60 {
        return None;
    }
    let ann = DAYS_A_YEAR.sqrt();
    let last: Vec<f64> = v[v.len().saturating_sub(252)..].iter().map(|x| x * ann).collect();
    let now = *last.last()?;
    let (lo, hi) = last.iter().fold((f64::MAX, f64::MIN), |(a, b), x| (a.min(*x), b.max(*x)));
    Some(VolRead { now, year_avg: mean(&last), place: if hi > lo { (now - lo) / (hi - lo) } else { 0.5 } })
}

// ── Ornstein-Uhlenbeck stretch ─────────────────────────────────────────────

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Stretch {
    /// How many usual spreads the price sits above (+) or below (−) its mean.
    pub z: f64,
    /// Days for half of a gap to close, as fitted; None when the price isn't pulled back.
    pub half_life: Option<f64>,
    /// The mean price it is pulled towards.
    pub mean_price: f64,
}

/// Fits x_t = a + b·x_{t-1} + e on log prices of the last `window` days.
pub fn stretch(closes: &[f64], window: usize) -> Option<Stretch> {
    if closes.len() < window.max(30) + 1 {
        return None;
    }
    let x: Vec<f64> = closes[closes.len() - window - 1..].iter().map(|c| c.max(1e-9).ln()).collect();
    let (x0, x1) = (&x[..x.len() - 1], &x[1..]);
    let (m0, m1) = (mean(x0), mean(x1));
    let cov: f64 = x0.iter().zip(x1).map(|(a, b)| (a - m0) * (b - m1)).sum();
    let v0: f64 = x0.iter().map(|a| (a - m0).powi(2)).sum();
    if v0 <= 0.0 {
        return None;
    }
    let b = cov / v0;
    let a = m1 - b * m0;
    let resid: Vec<f64> = x0.iter().zip(x1).map(|(p, c)| c - a - b * p).collect();
    let se = var(&resid).sqrt();
    let last = *x.last()?;
    if b > 0.0 && b < 1.0 {
        let mu = a / (1.0 - b);
        let eq = se / (1.0 - b * b).sqrt();
        Some(Stretch { z: (last - mu) / eq, half_life: Some(std::f64::consts::LN_2 / -b.ln()), mean_price: mu.exp() })
    } else {
        // No pull back to a mean (a trend or a random walk): stretch from the window's average.
        let mu = mean(&x);
        let sd = var(&x).sqrt();
        Some(Stretch { z: if sd > 0.0 { (last - mu) / sd } else { 0.0 }, half_life: None, mean_price: mu.exp() })
    }
}

// ── Kalman trend ────────────────────────────────────────────────────────────

/// A local linear trend filtered through log prices: level and daily slope after each day,
/// using only the days up to it. Noise sizes come from the data, so it suits any share.
pub fn kalman_trend(closes: &[f64]) -> Vec<(f64, f64)> {
    let y: Vec<f64> = closes.iter().map(|c| c.max(1e-9).ln()).collect();
    if y.len() < 10 {
        return vec![];
    }
    let r = var(&log_returns(closes)).max(1e-10);
    let (q_level, q_slope) = (r * 0.05, r * 1e-4);
    // State [level, slope]; covariance P (2×2).
    let (mut l, mut s) = (y[0], 0.0);
    let mut p = [[r * 10.0, 0.0], [0.0, r]];
    let mut out = Vec::with_capacity(y.len());
    for &obs in &y {
        // Predict.
        l += s;
        p = [[p[0][0] + 2.0 * p[0][1] + p[1][1] + q_level, p[0][1] + p[1][1]], [p[1][0] + p[1][1], p[1][1] + q_slope]];
        // Update with the day's price.
        let k_den = p[0][0] + r;
        let (k0, k1) = (p[0][0] / k_den, p[1][0] / k_den);
        let innov = obs - l;
        l += k0 * innov;
        s += k1 * innov;
        p = [[(1.0 - k0) * p[0][0], (1.0 - k0) * p[0][1]], [p[1][0] - k1 * p[0][0], p[1][1] - k1 * p[0][1]]];
        out.push((l.exp(), s));
    }
    out
}

// ── Hidden Markov regimes ──────────────────────────────────────────────────

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Regimes {
    /// Per state, calmest first: yearly return and yearly volatility.
    pub ret: Vec<f64>,
    pub vol: Vec<f64>,
    /// Chance of staying in each state from one day to the next.
    pub stay: Vec<f64>,
    /// For each day, the chance of each state given the days up to it.
    pub probs: Vec<Vec<f64>>,
}

fn normal_pdf(x: f64, m: f64, v: f64) -> f64 {
    (-(x - m).powi(2) / (2.0 * v)).exp() / (2.0 * std::f64::consts::PI * v).sqrt()
}

/// Fits a Gaussian hidden Markov model with `k` states to daily returns (Baum-Welch, `iters`
/// rounds), then sorts the states by volatility.
pub fn regimes(r: &[f64], k: usize, iters: usize) -> Option<Regimes> {
    let n = r.len();
    if n < 250 || k < 2 {
        return None;
    }
    // Start: states split by the size of the move.
    let mut abs: Vec<f64> = r.iter().map(|x| x.abs()).collect();
    abs.sort_by(f64::total_cmp);
    let v0 = var(r);
    let mut mu = vec![mean(r); k];
    let mut va: Vec<f64> = (0..k).map(|i| (v0 * (0.3 + 1.7 * i as f64 / (k - 1) as f64).powi(2)).max(1e-10)).collect();
    let mut pi = vec![1.0 / k as f64; k];
    let mut a = vec![vec![0.05 / (k - 1) as f64; k]; k];
    for (i, row) in a.iter_mut().enumerate() {
        row[i] = 0.95;
    }
    let mut alpha = vec![vec![0.0; k]; n];
    let mut scale = vec![0.0; n];
    for _ in 0..iters {
        // Forward (scaled).
        for t in 0..n {
            for j in 0..k {
                let prior = if t == 0 { pi[j] } else { (0..k).map(|i| alpha[t - 1][i] * a[i][j]).sum() };
                alpha[t][j] = prior * normal_pdf(r[t], mu[j], va[j]).max(1e-300);
            }
            let c: f64 = alpha[t].iter().sum::<f64>().max(1e-300);
            scale[t] = c;
            alpha[t].iter_mut().for_each(|x| *x /= c);
        }
        // Backward (scaled).
        let mut beta = vec![vec![1.0; k]; n];
        for t in (0..n - 1).rev() {
            for i in 0..k {
                beta[t][i] = (0..k).map(|j| a[i][j] * normal_pdf(r[t + 1], mu[j], va[j]).max(1e-300) * beta[t + 1][j]).sum::<f64>() / scale[t + 1];
            }
        }
        // Expected states and moves.
        let gamma: Vec<Vec<f64>> = (0..n)
            .map(|t| {
                let g: Vec<f64> = (0..k).map(|i| alpha[t][i] * beta[t][i]).collect();
                let s: f64 = g.iter().sum::<f64>().max(1e-300);
                g.into_iter().map(|x| x / s).collect()
            })
            .collect();
        let mut xi = vec![vec![0.0; k]; k];
        for t in 0..n - 1 {
            let mut tot = 0.0;
            let mut m = vec![vec![0.0; k]; k];
            for i in 0..k {
                for j in 0..k {
                    m[i][j] = alpha[t][i] * a[i][j] * normal_pdf(r[t + 1], mu[j], va[j]).max(1e-300) * beta[t + 1][j];
                    tot += m[i][j];
                }
            }
            for i in 0..k {
                for j in 0..k {
                    xi[i][j] += m[i][j] / tot.max(1e-300);
                }
            }
        }
        pi = gamma[0].clone();
        for i in 0..k {
            let row: f64 = xi[i].iter().sum::<f64>().max(1e-300);
            for j in 0..k {
                a[i][j] = (xi[i][j] / row).max(1e-6);
            }
            let w: f64 = gamma.iter().map(|g| g[i]).sum::<f64>().max(1e-300);
            mu[i] = gamma.iter().zip(r).map(|(g, x)| g[i] * x).sum::<f64>() / w;
            va[i] = (gamma.iter().zip(r).map(|(g, x)| g[i] * (x - mu[i]).powi(2)).sum::<f64>() / w).max(1e-10);
        }
    }
    // Sort states calm → stressed.
    let mut order: Vec<usize> = (0..k).collect();
    order.sort_by(|&x, &y| va[x].total_cmp(&va[y]));
    Some(Regimes {
        ret: order.iter().map(|&i| mu[i] * DAYS_A_YEAR).collect(),
        vol: order.iter().map(|&i| (va[i] * DAYS_A_YEAR).sqrt()).collect(),
        stay: order.iter().map(|&i| a[i][i]).collect(),
        probs: alpha.iter().map(|p| order.iter().map(|&i| p[i]).collect()).collect(),
    })
}

// ── GARCH and DCC ──────────────────────────────────────────────────────────

/// GARCH(1,1) daily variances with the long-run variance held at the sample's; alpha and beta
/// chosen from a grid by likelihood. Returns (alpha, beta, variances).
pub fn garch11(r: &[f64]) -> (f64, f64, Vec<f64>) {
    let v0 = var(r).max(1e-12);
    let run = |al: f64, be: f64| -> (f64, Vec<f64>) {
        let om = v0 * (1.0 - al - be);
        let mut h = v0;
        let mut ll = 0.0;
        let mut hs = Vec::with_capacity(r.len());
        for x in r {
            hs.push(h);
            ll += -(h.ln() + x * x / h);
            h = om + al * x * x + be * h;
        }
        (ll, hs)
    };
    let mut best = (f64::MIN, 0.05, 0.9);
    for al in [0.02, 0.04, 0.06, 0.08, 0.1, 0.13, 0.16] {
        for be in [0.8, 0.84, 0.87, 0.9, 0.92, 0.94, 0.96] {
            if al + be < 0.995 {
                let (ll, _) = run(al, be);
                if ll > best.0 {
                    best = (ll, al, be);
                }
            }
        }
    }
    let (_, hs) = run(best.1, best.2);
    (best.1, best.2, hs)
}

/// Dynamic conditional correlations from returns (rows = days, columns = shares). Each column
/// is standardised by its GARCH(1,1) volatility; the DCC(1,1) a and b come from a grid by
/// likelihood. Returns (a, b, correlation matrix for each day).
/// A correlation matrix for each day.
pub type Matrices = Vec<Vec<Vec<f64>>>;

pub fn dcc(returns: &[Vec<f64>]) -> Option<(f64, f64, Matrices)> {
    let t = returns.len();
    let n = returns.first()?.len();
    if t < 100 || n < 2 {
        return None;
    }
    let mut z = vec![vec![0.0; n]; t];
    for j in 0..n {
        let col: Vec<f64> = returns.iter().map(|r| r[j]).collect();
        let (_, _, h) = garch11(&col);
        for i in 0..t {
            z[i][j] = col[i] / h[i].sqrt();
        }
    }
    // Long-run correlation of the standardised returns.
    let mut qbar = vec![vec![0.0; n]; n];
    for row in &z {
        for i in 0..n {
            for j in 0..n {
                qbar[i][j] += row[i] * row[j] / t as f64;
            }
        }
    }
    let run = |a: f64, b: f64, keep: bool| -> (f64, Vec<Vec<Vec<f64>>>) {
        let mut q = qbar.clone();
        let mut ll = 0.0;
        let mut out = Vec::new();
        for row in &z {
            let d: Vec<f64> = (0..n).map(|i| q[i][i].max(1e-12).sqrt()).collect();
            let rm: Vec<Vec<f64>> = (0..n).map(|i| (0..n).map(|j| q[i][j] / (d[i] * d[j])).collect()).collect();
            // Two-share terms of the likelihood (pairwise, which is robust and quick).
            for i in 0..n {
                for j in i + 1..n {
                    let rho = rm[i][j].clamp(-0.999, 0.999);
                    let (x, y) = (row[i], row[j]);
                    ll += -(1.0 - rho * rho).ln() - (x * x + y * y - 2.0 * rho * x * y) / (1.0 - rho * rho);
                }
            }
            if keep {
                out.push(rm);
            }
            for i in 0..n {
                for j in 0..n {
                    q[i][j] = (1.0 - a - b) * qbar[i][j] + a * row[i] * row[j] + b * q[i][j];
                }
            }
        }
        (ll, out)
    };
    let mut best = (f64::MIN, 0.02, 0.95);
    for a in [0.005, 0.01, 0.02, 0.03, 0.05, 0.08] {
        for b in [0.85, 0.9, 0.93, 0.95, 0.97, 0.98] {
            if a + b < 0.999 {
                let (ll, _) = run(a, b, false);
                if ll > best.0 {
                    best = (ll, a, b);
                }
            }
        }
    }
    let (_, rs) = run(best.1, best.2, true);
    Some((best.1, best.2, rs))
}

// ── Mixes: Markowitz and Black-Litterman ───────────────────────────────────

/// Solves A·x = b (Gaussian elimination with pivoting).
pub fn solve(a: &[Vec<f64>], b: &[f64]) -> Option<Vec<f64>> {
    let n = b.len();
    let mut m: Vec<Vec<f64>> = a.iter().zip(b).map(|(r, v)| { let mut r = r.clone(); r.push(*v); r }).collect();
    for c in 0..n {
        let p = (c..n).max_by(|&i, &j| m[i][c].abs().total_cmp(&m[j][c].abs()))?;
        if m[p][c].abs() < 1e-14 {
            return None;
        }
        m.swap(c, p);
        let pivot = m[c].clone();
        for (r, row) in m.iter_mut().enumerate() {
            if r != c {
                let f = row[c] / pivot[c];
                for (x, p) in row.iter_mut().zip(&pivot).skip(c) {
                    *x -= f * p;
                }
            }
        }
    }
    Some((0..n).map(|i| m[i][n] / m[i][i]).collect())
}

fn mat_vec(a: &[Vec<f64>], x: &[f64]) -> Vec<f64> {
    a.iter().map(|r| r.iter().zip(x).map(|(p, q)| p * q).sum()).collect()
}

/// Projects onto {w ≥ 0, w ≤ cap, Σw = 1}.
pub fn project_capped(v: &[f64], cap: f64) -> Vec<f64> {
    let cap = cap.max(1.0 / v.len() as f64);
    let (mut lo, mut hi) = (v.iter().cloned().fold(f64::MAX, f64::min) - cap - 1.0, v.iter().cloned().fold(f64::MIN, f64::max) + 1.0);
    for _ in 0..100 {
        let tau = (lo + hi) / 2.0;
        let s: f64 = v.iter().map(|x| (x - tau).clamp(0.0, cap)).sum();
        if s > 1.0 { lo = tau } else { hi = tau }
    }
    let tau = (lo + hi) / 2.0;
    v.iter().map(|x| (x - tau).clamp(0.0, cap)).collect()
}

/// Long-only weights (each at most `cap`) maximising mu·w − (risk/2)·wᵀΣw, by projected
/// gradient steps. risk = 0 is not allowed; a very large risk gives the least-risk mix.
pub fn mean_variance(mu: &[f64], cov: &[Vec<f64>], risk: f64, cap: f64) -> Vec<f64> {
    let n = mu.len();
    let mut w = project_capped(&vec![1.0 / n as f64; n], cap);
    let lmax: f64 = cov.iter().map(|r| r.iter().map(|x| x.abs()).sum::<f64>()).fold(0.0, f64::max).max(1e-12);
    let step = 1.0 / (risk * lmax);
    for _ in 0..3000 {
        let g: Vec<f64> = mat_vec(cov, &w).iter().zip(mu).map(|(cw, m)| m - risk * cw).collect();
        let next = project_capped(&w.iter().zip(&g).map(|(x, d)| x + step * d).collect::<Vec<_>>(), cap);
        let moved: f64 = next.iter().zip(&w).map(|(a, b)| (a - b).abs()).sum();
        w = next;
        if moved < 1e-10 {
            break;
        }
    }
    w
}

/// The long-only mix with the best return per unit of risk, found by trying risk levels.
pub fn max_sharpe(mu: &[f64], cov: &[Vec<f64>], cap: f64) -> Vec<f64> {
    let mut best = (f64::MIN, mean_variance(mu, cov, 1e6, cap));
    for k in 0..40 {
        let risk = 0.5 * 1.25f64.powi(k);
        let w = mean_variance(mu, cov, risk, cap);
        let (r, v) = mix_stats(&w, mu, cov);
        if v > 0.0 && r / v > best.0 {
            best = (r / v, w);
        }
    }
    best.1
}

/// Expected return and volatility of a mix.
pub fn mix_stats(w: &[f64], mu: &[f64], cov: &[Vec<f64>]) -> (f64, f64) {
    let r = w.iter().zip(mu).map(|(a, b)| a * b).sum();
    let v: f64 = w.iter().zip(mat_vec(cov, w)).map(|(a, b)| a * b).sum();
    (r, v.max(0.0).sqrt())
}

/// A view: share `i` returns `ret` a year, held with `confidence` (0..1).
#[derive(Debug, Clone, PartialEq)]
pub struct View {
    pub i: usize,
    pub ret: f64,
    pub confidence: f64,
}

/// Black-Litterman: the returns the market's own mix implies (δΣw), moved towards the views by
/// how sure each is. Returns the blended expected returns.
pub fn black_litterman(cov: &[Vec<f64>], w_mkt: &[f64], delta: f64, tau: f64, views: &[View]) -> Option<Vec<f64>> {
    let n = w_mkt.len();
    let pi: Vec<f64> = mat_vec(cov, w_mkt).iter().map(|x| delta * x).collect();
    if views.is_empty() {
        return Some(pi);
    }
    // Absolute views on single shares: P rows are unit vectors; Ω from confidence (Idzorek-like).
    let ts: Vec<Vec<f64>> = cov.iter().map(|r| r.iter().map(|x| tau * x).collect()).collect();
    // posterior = π + τΣPᵀ (PτΣPᵀ + Ω)⁻¹ (q − Pπ)
    let k = views.len();
    let mut m = vec![vec![0.0; k]; k];
    for (a, va) in views.iter().enumerate() {
        for (b, vb) in views.iter().enumerate() {
            m[a][b] = ts[va.i][vb.i];
        }
        let c = va.confidence.clamp(0.01, 0.99);
        m[a][a] += ts[va.i][va.i] * (1.0 - c) / c;
    }
    let diff: Vec<f64> = views.iter().map(|v| v.ret - pi[v.i]).collect();
    let x = solve(&m, &diff)?;
    Some((0..n).map(|i| pi[i] + views.iter().zip(&x).map(|(v, xv)| ts[i][v.i] * xv).sum::<f64>()).collect())
}

/// Shrinks a covariance towards its diagonal (more stable mixes from short histories).
pub fn shrink(cov: &[Vec<f64>], s: f64) -> Vec<Vec<f64>> {
    cov.iter().enumerate().map(|(i, r)| r.iter().enumerate().map(|(j, x)| if i == j { *x } else { x * (1.0 - s) }).collect()).collect()
}

/// Sample covariance of returns (rows = days), yearly.
pub fn covariance(returns: &[Vec<f64>]) -> Vec<Vec<f64>> {
    let n = returns.first().map(|r| r.len()).unwrap_or(0);
    let t = returns.len() as f64;
    let m: Vec<f64> = (0..n).map(|j| returns.iter().map(|r| r[j]).sum::<f64>() / t).collect();
    (0..n).map(|i| (0..n).map(|j| returns.iter().map(|r| (r[i] - m[i]) * (r[j] - m[j])).sum::<f64>() / (t - 1.0) * DAYS_A_YEAR).collect()).collect()
}

// ── Against the market ─────────────────────────────────────────────────────

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct VsMarket {
    /// Total change of the share and the market over the period, and the difference.
    pub ret: f64,
    pub market: f64,
    pub excess: f64,
    /// How much it moved with the market (daily beta) and how closely (correlation).
    pub beta: f64,
    pub corr: f64,
    /// On each market date: the share's change since the start, and its lead over the market.
    pub path: Vec<f64>,
    pub lead: Vec<f64>,
}

/// A share's (day, close) series against a market's, on the market's dates from its first
/// shared one (the share's last close carried over days it didn't trade).
pub fn vs_market(share: &[(i64, f64)], market: &[(i64, f64)]) -> Option<VsMarket> {
    let first = share.first()?.0.max(market.first()?.0);
    let mkt: Vec<(i64, f64)> = market.iter().copied().filter(|x| x.0 >= first && x.1 > 0.0).collect();
    let mut j = 0;
    let mut last: Option<f64> = None;
    let mut pairs = Vec::with_capacity(mkt.len());
    for (d, m) in &mkt {
        while j < share.len() && share[j].0 <= *d {
            if share[j].1 > 0.0 {
                last = Some(share[j].1);
            }
            j += 1;
        }
        if let Some(s) = last {
            pairs.push((s, *m));
        }
    }
    if pairs.len() < 5 {
        return None;
    }
    let (s0, m0) = pairs[0];
    let path: Vec<f64> = pairs.iter().map(|(s, _)| s / s0 - 1.0).collect();
    let lead: Vec<f64> = pairs.iter().map(|(s, m)| (s / s0) / (m / m0) - 1.0).collect();
    let rs: Vec<f64> = pairs.windows(2).map(|w| (w[1].0 / w[0].0).ln()).collect();
    let rm: Vec<f64> = pairs.windows(2).map(|w| (w[1].1 / w[0].1).ln()).collect();
    let (ms, mm) = (mean(&rs), mean(&rm));
    let cov: f64 = rs.iter().zip(&rm).map(|(a, b)| (a - ms) * (b - mm)).sum::<f64>() / (rs.len().max(2) - 1) as f64;
    let (vs, vm) = (var(&rs), var(&rm));
    let ret = *path.last()?;
    let market = pairs.last()?.1 / m0 - 1.0;
    Some(VsMarket {
        ret,
        market,
        excess: ret - market,
        beta: if vm > 0.0 { cov / vm } else { 0.0 },
        corr: if vs > 0.0 && vm > 0.0 { cov / (vs * vm).sqrt() } else { 0.0 },
        path,
        lead,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A made-up random-looking series from a simple generator (no crates needed).
    fn noise(n: usize, seed: u64) -> Vec<f64> {
        let mut s = seed;
        (0..n)
            .map(|_| {
                // Sum of uniforms ≈ normal.
                (0..6).map(|_| { s = s.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407); (s >> 11) as f64 / (1u64 << 53) as f64 }).sum::<f64>() - 3.0
            })
            .collect()
    }

    #[test]
    fn vol_and_stretch() {
        let r: Vec<f64> = noise(400, 1).iter().map(|x| x * 0.01).collect();
        let mut c = vec![100.0];
        for x in &r { c.push(c.last().unwrap() * x.exp()); }
        let v = vol_read(&c).unwrap();
        assert!(v.now > 0.05 && v.now < 0.4, "{v:?}");
        // A price pulled back to 100, now stretched well above.
        let mut p = vec![100.0];
        for x in noise(300, 2) { let last: f64 = *p.last().unwrap(); p.push((last.ln() + 0.2 * (100f64.ln() - last.ln()) + 0.01 * x).exp()); }
        p.push(115.0);
        let s = stretch(&p, 250).unwrap();
        assert!(s.z > 3.0, "{s:?}");
        assert!(s.half_life.unwrap() < 10.0);
    }

    #[test]
    fn kalman_follows_a_trend() {
        let c: Vec<f64> = (0..200).map(|i| 100.0 * (0.002 * i as f64).exp()).collect();
        let k = kalman_trend(&c);
        let (l, s) = k[199];
        assert!((l / c[199] - 1.0).abs() < 0.01);
        assert!((s - 0.002).abs() < 0.001);
    }

    #[test]
    fn regimes_find_calm_and_stress() {
        let calm: Vec<f64> = noise(400, 3).iter().map(|x| x * 0.005).collect();
        let wild: Vec<f64> = noise(200, 4).iter().map(|x| x * 0.03).collect();
        let r: Vec<f64> = calm.iter().chain(&wild).chain(&calm).cloned().collect();
        let g = regimes(&r, 2, 30).unwrap();
        assert!(g.vol[0] < g.vol[1]);
        assert!(g.probs[100][0] > 0.8, "{:?}", g.probs[100]);
        assert!(g.probs[500][1] > 0.8, "{:?}", g.probs[500]);
    }

    #[test]
    fn dcc_sees_correlation() {
        let a = noise(500, 5);
        let b = noise(500, 6);
        let rows: Vec<Vec<f64>> = (0..500).map(|i| vec![a[i] * 0.01, (0.8 * a[i] + 0.6 * b[i]) * 0.01, b[i] * 0.01]).collect();
        let (_, _, rs) = dcc(&rows).unwrap();
        let last = rs.last().unwrap();
        assert!(last[0][1] > 0.5, "{}", last[0][1]);
        assert!(last[0][2].abs() < 0.35);
    }

    #[test]
    fn mixes() {
        let cov = vec![vec![0.04, 0.0, 0.0], vec![0.0, 0.09, 0.0], vec![0.0, 0.0, 0.16]];
        let mu = vec![0.05, 0.08, 0.30];
        let mv = mean_variance(&mu, &cov, 1e6, 1.0);
        // Least risk: weights ∝ 1/variance.
        assert!((mv[0] - 0.5901).abs() < 0.01, "{mv:?}");
        let ms = max_sharpe(&mu, &cov, 0.5);
        assert!(ms.iter().all(|w| *w <= 0.5 + 1e-9));
        assert!((ms.iter().sum::<f64>() - 1.0).abs() < 1e-9);
        assert!(ms[2] > ms[0]);
        let w = [0.5, 0.3, 0.2];
        let pi = black_litterman(&cov, &w, 2.5, 0.05, &[]).unwrap();
        assert!((pi[0] - 2.5 * 0.04 * 0.5).abs() < 1e-12);
        let post = black_litterman(&cov, &w, 2.5, 0.05, &[View { i: 1, ret: 0.3, confidence: 0.9 }]).unwrap();
        assert!(post[1] > pi[1] + 0.1 && post[0] == pi[0]);
        assert_eq!(solve(&[vec![2.0, 1.0], vec![1.0, 3.0]], &[3.0, 5.0]).map(|x| (x[0] * 100.0).round() / 100.0), Some(0.8));
    }

    #[test]
    fn against_the_market() {
        let m: Vec<(i64, f64)> = (0..10).map(|d| (d, 100.0 + d as f64)).collect();
        // The share skips day 3 and doubles the market's rise by the end.
        let s: Vec<(i64, f64)> = (0..10).filter(|d| *d != 3).map(|d| (d, 50.0 + d as f64)).collect();
        let v = vs_market(&s, &m).unwrap();
        assert_eq!(v.path.len(), 10);
        assert!((v.path[3] - v.path[2]).abs() < 1e-12, "carried over");
        assert!((v.ret - 0.18).abs() < 1e-9);
        assert!((v.market - 0.09).abs() < 1e-9);
        assert!((v.excess - 0.09).abs() < 1e-9);
        assert!(v.beta > 0.0 && v.corr > 0.0);
    }
}

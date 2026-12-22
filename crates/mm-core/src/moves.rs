//! Why a share moved: how much of a move the market explains, how much its sector, and how much
//! is its own; how unusual it was; and the biggest moves of the past year. Closes are
//! (day number, close), oldest first.

use serde::{Deserialize, Serialize};

/// Trading days needed before a share's usual sensitivity to its market is worked out.
const MIN_DAYS: usize = 60;

/// A move split three ways; the parts add up to `total`.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Parts {
    pub total: f64,
    /// The market's move times how strongly this share usually follows it.
    pub market: f64,
    /// What the rest of its sector did beyond the market.
    pub sector: Option<f64>,
    /// What is left: about the company itself (or not explained).
    pub own: f64,
}

pub fn split(total: f64, index: f64, sector: Option<f64>, beta: f64) -> Parts {
    let market = beta * index;
    let sector = sector.map(|s| s - index);
    Parts { total, market, sector, own: total - market - sector.unwrap_or(0.0) }
}

/// The last close on or before `day`, no more than five days old.
fn on(c: &[(i64, f64)], day: i64) -> Option<f64> {
    let i = c.partition_point(|x| x.0 <= day);
    (i > 0 && day - c[i - 1].0 <= 5).then(|| c[i - 1].1)
}

/// Each day's (day, share's change, market's change over the same days).
fn pairs(share: &[(i64, f64)], market: &[(i64, f64)]) -> Vec<(i64, f64, Option<f64>)> {
    share
        .windows(2)
        .map(|w| {
            let m = on(market, w[0].0).zip(on(market, w[1].0)).map(|(a, b)| b / a - 1.0);
            (w[1].0, w[1].1 / w[0].1 - 1.0, m)
        })
        .collect()
}

/// How far the share usually moves for each 1% in its market (daily changes, least squares).
/// Kept between 0 and 3: beyond that a year of days says more about luck than about the share.
pub fn beta(share: &[(i64, f64)], market: &[(i64, f64)]) -> Option<f64> {
    let p: Vec<(f64, f64)> = pairs(share, market).into_iter().filter_map(|(_, s, m)| Some((s, m?))).collect();
    if p.len() < MIN_DAYS {
        return None;
    }
    let n = p.len() as f64;
    let (ms, mm) = (p.iter().map(|x| x.0).sum::<f64>() / n, p.iter().map(|x| x.1).sum::<f64>() / n);
    let var: f64 = p.iter().map(|x| (x.1 - mm).powi(2)).sum();
    (var > 0.0).then(|| (p.iter().map(|x| (x.0 - ms) * (x.1 - mm)).sum::<f64>() / var).clamp(0.0, 3.0))
}

/// The size of an ordinary day's move (the standard deviation of daily changes). The biggest
/// one in twenty days are left out, so a few shocks don't make every shock look ordinary.
pub fn usual_day(closes: &[(i64, f64)]) -> Option<f64> {
    let mut r: Vec<f64> = closes.windows(2).map(|w| (w[1].1 / w[0].1 - 1.0).abs()).collect();
    if r.len() < MIN_DAYS {
        return None;
    }
    r.sort_by(f64::total_cmp);
    r.truncate(r.len() * 95 / 100);
    let sd = (r.iter().map(|x| x * x).sum::<f64>() / r.len() as f64).sqrt();
    (sd > 0.0).then_some(sd)
}

/// One day that stood out.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct BigMove {
    pub day: i64,
    pub change: f64,
    pub market: Option<f64>,
    /// The change beyond what the market explains.
    pub own: f64,
    /// `own` against an ordinary day's move.
    pub times: f64,
}

/// The `n` days that stood out most once the market is taken away, newest first. Days under
/// twice an ordinary day's move are left out.
pub fn big_moves(share: &[(i64, f64)], market: &[(i64, f64)], beta: f64, n: usize) -> Vec<BigMove> {
    let Some(sd) = usual_day(share) else { return vec![] };
    let mut out: Vec<BigMove> = pairs(share, market)
        .into_iter()
        .map(|(day, change, m)| {
            let own = change - beta * m.unwrap_or(0.0);
            BigMove { day, change, market: m, own, times: own.abs() / sd }
        })
        .filter(|b| b.times >= 2.0)
        .collect();
    out.sort_by(|a, b| b.times.total_cmp(&a.times));
    out.truncate(n);
    out.sort_by_key(|b| std::cmp::Reverse(b.day));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn near(a: f64, b: f64) {
        assert!((a - b).abs() < 1e-9, "{a} vs {b}");
    }

    type Days = Vec<(i64, f64)>;

    /// A made-up market that wobbles, and a share that moves twice as far each day.
    fn sample() -> (Days, Days) {
        let (mut m, mut s) = (vec![(0, 100.0)], vec![(0, 50.0)]);
        for d in 1..200 {
            let r = 0.01 * ((d * 7 % 11) as f64 - 5.0) / 5.0;
            m.push((d, m[d as usize - 1].1 * (1.0 + r)));
            let own = if d == 150 { 0.2 } else { 0.0 };
            s.push((d, s[d as usize - 1].1 * (1.0 + 2.0 * r + own)));
        }
        (s, m)
    }

    #[test]
    fn parts_add_up() {
        let p = split(0.05, 0.02, Some(0.03), 1.5);
        near(p.market, 0.03);
        near(p.sector.unwrap(), 0.01);
        near(p.own, 0.01);
        near(split(-0.05, 0.0, None, 1.0).own, -0.05);
    }

    #[test]
    fn beta_and_big_days() {
        let (s, m) = sample();
        let quiet = beta(&s[..150], &m).unwrap();
        near(quiet, 2.0);
        assert_eq!(beta(&s[..40], &m), None);
        let b = big_moves(&s, &m, 2.0, 5);
        assert_eq!(b.len(), 1);
        assert_eq!(b[0].day, 150);
        near(b[0].own, 0.2);
        assert!(b[0].times > 8.0);
        assert!(big_moves(&s[..30], &m, 2.0, 5).is_empty());
    }

    #[test]
    fn missing_market_days_are_no_guess() {
        let p = pairs(&[(10, 1.0), (11, 2.0)], &[(1, 5.0)]);
        assert_eq!(p[0].2, None);
    }
}

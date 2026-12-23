//! Market models on the daily prices already saved: volatility and stretch per share (watchlist
//! columns), market regimes (workspace box), changing correlations between the shares in a
//! list, and suggested mixes of them. All computed on this PC; nothing is sent anywhere.

use crate::sync::Service;
use crate::watchinfo::fixed_sector;
use chrono::Utc;
use mm_core::models::{self, Regimes, Stretch, View, VolRead};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::Arc;

/// Markets read for regimes unless the setting `regime_symbols` lists others.
pub const REGIME_DEFAULT: &str = "^GSPC,^IXIC,^NZ50,^AXJO,^FTSE,^GDAXI,^N225,^HSI,^KS11,GC=F,BZ=F,NZDUSD=X,BTC-USD";
/// Most shares in one correlation or mix.
pub const MAX_SHARES: usize = 25;
/// How sure the market's own mix is taken to be (risk aversion), and the Black-Litterman tau.
const DELTA: f64 = 2.5;
const TAU: f64 = 0.05;

/// The trading date of a daily bar, as a day number (bars are stamped at the session's open).
pub(crate) fn day_of(t: i64) -> i64 {
    (t + 43_200).div_euclid(86_400)
}

fn label(symbol: &str) -> String {
    crate::defaults::label_for(symbol).map(String::from).unwrap_or_else(|| symbol.to_string())
}

/// Closes of several shares on the dates they all traded, and the shares left out for having
/// too little history.
pub fn align(series: &[(String, Vec<(i64, f64)>)], min_points: usize) -> (Vec<String>, Vec<i64>, Vec<Vec<f64>>, Vec<String>) {
    let (kept, short): (Vec<_>, Vec<_>) = series.iter().partition(|(_, v)| v.len() >= min_points);
    let mut days: Option<HashSet<i64>> = None;
    for (_, v) in &kept {
        let d: HashSet<i64> = v.iter().map(|x| x.0).collect();
        days = Some(match days {
            None => d,
            Some(prev) => prev.intersection(&d).copied().collect(),
        });
    }
    let mut days: Vec<i64> = days.unwrap_or_default().into_iter().collect();
    days.sort();
    let maps: Vec<HashMap<i64, f64>> = kept.iter().map(|(_, v)| v.iter().copied().collect()).collect();
    let rows = days.iter().map(|d| maps.iter().map(|m| m[d]).collect()).collect();
    (kept.iter().map(|x| x.0.clone()).collect(), days, rows, short.iter().map(|x| x.0.clone()).collect())
}

/// Log returns between aligned rows, every `step` rows (5 = weekly).
pub fn row_returns(rows: &[Vec<f64>], step: usize) -> Vec<Vec<f64>> {
    let picked: Vec<&Vec<f64>> = rows.iter().rev().step_by(step.max(1)).collect::<Vec<_>>().into_iter().rev().collect();
    picked.windows(2).map(|w| w[0].iter().zip(w[1].iter()).map(|(a, b)| if *a > 0.0 && *b > 0.0 { (b / a).ln() } else { 0.0 }).collect()).collect()
}

// ── Regimes ────────────────────────────────────────────────────────────────

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RegimeRead {
    pub symbol: String,
    pub name: String,
    /// 0 calm, 1 normal, 2 stressed: the most likely state today.
    pub state: usize,
    /// Today's chance of each state.
    pub probs: Vec<f64>,
    /// Trading days the market has mostly been in today's state.
    pub days_in: usize,
    /// Per state: yearly return, yearly volatility, chance of staying from one day to the next.
    pub ret: Vec<f64>,
    pub vol: Vec<f64>,
    pub stay: Vec<f64>,
    /// The most likely state on each of the last 250 trading days, oldest first.
    pub strip: Vec<u8>,
    /// Day number of the last close used, and the years of history the model was fitted on.
    pub last_day: i64,
    pub years: f64,
    /// The last close used, which moves until the market shuts.
    #[serde(default)]
    pub last_close: f64,
    /// Set when the market can't be read yet (too little history).
    #[serde(default)]
    pub note: Option<String>,
}

pub fn regime_read(symbol: &str, closes: &[(i64, f64)]) -> Option<RegimeRead> {
    let c: Vec<f64> = closes.iter().map(|x| x.1).collect();
    let r = models::log_returns(&c);
    let Regimes { ret, vol, stay, probs } = models::regimes(&r, 3, 60)?;
    let most = |p: &Vec<f64>| p.iter().enumerate().max_by(|a, b| a.1.total_cmp(b.1)).map(|x| x.0).unwrap_or(0);
    let states: Vec<usize> = probs.iter().map(most).collect();
    let state = *states.last()?;
    let days_in = states.iter().rev().take_while(|s| **s == state).count();
    Some(RegimeRead {
        symbol: symbol.into(),
        name: label(symbol),
        state,
        probs: probs.last()?.clone(),
        days_in,
        ret,
        vol,
        stay,
        strip: states[states.len().saturating_sub(250)..].iter().map(|s| *s as u8).collect(),
        last_day: closes.last()?.0,
        last_close: closes.last()?.1,
        years: r.len() as f64 / models::DAYS_A_YEAR,
        note: None,
    })
}

// ── Correlations ───────────────────────────────────────────────────────────

#[derive(Debug, Clone, Default, Deserialize)]
pub struct CorrQuery {
    pub symbols: Vec<String>,
    /// Calendar days of history (default 3 years).
    pub days: Option<i64>,
    /// Weekly returns (better for shares on markets that close at different times).
    #[serde(default)]
    pub weekly: bool,
    /// A pair to follow over time (indexes into the answer's symbols).
    pub pair: Option<(usize, usize)>,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct CorrView {
    pub symbols: Vec<String>,
    /// Left out: too little shared history, or too many shares.
    pub missing: Vec<String>,
    pub returns: usize,
    pub weekly: bool,
    /// DCC settings: how much a day's surprise moves correlations (a) and how long it lasts (b).
    pub a: f64,
    pub b: f64,
    pub now: Vec<Vec<f64>>,
    pub year_ago: Vec<Vec<f64>>,
    /// The average over the whole period.
    pub usual: Vec<Vec<f64>>,
    /// Day numbers and the average correlation between all pairs on each.
    pub days: Vec<i64>,
    pub average: Vec<f64>,
    pub pair: Option<Vec<f64>>,
    pub status: String,
}

pub(crate) struct CorrCache {
    key: String,
    symbols: Vec<String>,
    missing: Vec<String>,
    days: Vec<i64>,
    a: f64,
    b: f64,
    mats: Vec<Vec<Vec<f64>>>,
}

fn avg_offdiag(m: &[Vec<f64>]) -> f64 {
    let n = m.len();
    if n < 2 {
        return 0.0;
    }
    let s: f64 = m.iter().enumerate().map(|(i, row)| row[i + 1..].iter().sum::<f64>()).sum();
    s / (n * (n - 1) / 2) as f64
}

// ── Mixes ──────────────────────────────────────────────────────────────────

#[derive(Debug, Clone, Deserialize)]
pub struct ViewIn {
    pub symbol: String,
    /// Expected yearly return (0.1 = 10%).
    pub ret: f64,
    /// 0..1.
    pub confidence: f64,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct MixQuery {
    pub symbols: Vec<String>,
    /// Most in any one share (0.25 = 25%).
    pub cap: Option<f64>,
    #[serde(default)]
    pub views: Vec<ViewIn>,
    /// Use the analysts' average price targets as views (low confidence).
    #[serde(default)]
    pub use_targets: bool,
    pub days: Option<i64>,
}

#[derive(Debug, Clone, Serialize)]
pub struct MixRow {
    pub symbol: String,
    /// Yearly: past return, volatility, the return the market's own mix implies, and after
    /// views are blended in.
    pub past: f64,
    pub vol: f64,
    pub implied: f64,
    pub blended: f64,
    /// Share of the list's market value, and the view used (if any).
    pub market_w: f64,
    pub view: Option<f64>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Mix {
    pub key: &'static str,
    pub name: &'static str,
    pub note: &'static str,
    pub weights: Vec<f64>,
    /// Expected yearly return (blended returns) and volatility; the past return of the mix.
    pub ret: f64,
    pub vol: f64,
    pub past: f64,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct MixView {
    pub symbols: Vec<String>,
    pub missing: Vec<String>,
    /// Not shares (indices, currencies, commodities), so left out of mixes.
    pub skipped: Vec<String>,
    pub rows: Vec<MixRow>,
    pub mixes: Vec<Mix>,
    /// Weighted correlation between the shares, to judge how much mixing helps.
    pub avg_corr: f64,
    pub years: f64,
    pub cap: f64,
    pub status: String,
}

/// The suggested mixes from yearly covariance, market weights and blended returns.
pub fn mixes(cov: &[Vec<f64>], w_mkt: &[f64], blended: &[f64], past: &[f64], cap: f64) -> Vec<Mix> {
    let n = w_mkt.len();
    let zero = vec![0.0; n];
    let make = |key, name, note, w: Vec<f64>| {
        let (ret, vol) = models::mix_stats(&w, blended, cov);
        let past_ret = w.iter().zip(past).map(|(a, b)| a * b).sum();
        Mix { key, name, note, weights: w, ret, vol, past: past_ret }
    };
    vec![
        make("equal", "Equal", "The same in each share", models::project_capped(&vec![1.0 / n as f64; n], cap)),
        make("market", "By market value", "Like an index of these shares: bigger companies get more", models::project_capped(w_mkt, cap)),
        make("least", "Least risk", "The mix that has swung the least, from how the shares moved together (Markowitz)", models::mean_variance(&zero, cov, 1.0, cap)),
        make("bl", "Black-Litterman", "Starts from the market-value mix and leans towards your views by how sure you are", models::mean_variance(blended, cov, DELTA, cap)),
        make("sharpe", "Best return for risk", "Most expected return per unit of risk, using the blended returns", models::max_sharpe(blended, cov, cap)),
        make("past", "Best on past returns", "Most return per unit of risk over the period measured: past winners, a poor guide alone", models::max_sharpe(past, cov, cap)),
    ]
}

// ── All companies against the market ───────────────────────────────────────

/// Periods for the VS MARKET page: label and calendar days (0 = since 1 January).
pub const VS_PERIODS: [(&str, i64); 6] = [("1W", 7), ("1M", 30), ("3M", 91), ("YTD", 0), ("1Y", 365), ("5Y", 1826)];
/// Most points in a line sent to the window.
const MAX_POINTS: usize = 320;

#[derive(Debug, Clone, Default, Deserialize)]
pub struct VsQuery {
    pub symbols: Vec<String>,
    /// Index into VS_PERIODS for the chart.
    pub period: Option<usize>,
    /// Measure each share against its home market (NZX 50 for NZ shares) instead of the S&P 500.
    #[serde(default)]
    pub own_market: bool,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct VsRow {
    pub symbol: String,
    pub market: String,
    /// Lead over the market for each period (None: too new).
    pub excess: Vec<Option<f64>>,
    /// The share's own change for each period.
    pub ret: Vec<Option<f64>>,
    /// For the chart's period: beta, correlation, and lines (change since start; lead over market).
    pub beta: Option<f64>,
    pub corr: Option<f64>,
    pub path: Vec<f64>,
    pub lead: Vec<f64>,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct VsView {
    pub periods: Vec<&'static str>,
    pub period: usize,
    pub market: String,
    pub own_market: bool,
    /// The market's change for each period, and its line for the chart's period.
    pub market_ret: Vec<Option<f64>>,
    pub days: Vec<i64>,
    pub market_path: Vec<f64>,
    pub rows: Vec<VsRow>,
    /// Indices, currencies and commodities left out.
    pub skipped: Vec<String>,
    pub status: String,
}

fn period_start(last_day: i64, days: i64) -> i64 {
    if days > 0 {
        return last_day - days;
    }
    let d = chrono::DateTime::from_timestamp(last_day * 86_400, 0).unwrap_or_default().date_naive();
    let jan1 = chrono::NaiveDate::from_ymd_opt(chrono::Datelike::year(&d), 1, 1).unwrap_or(d);
    // The last close of the old year is the starting point.
    jan1.and_hms_opt(0, 0, 0).map(|x| x.and_utc().timestamp() / 86_400 - 1).unwrap_or(last_day)
}

/// Days the label of a symbol's closes (see [`day_of`]) is ahead of the trading date: one in New
/// York and Toronto, whose evening close is already the next day in UTC and in New Zealand.
fn day_late(symbol: &str) -> i64 {
    matches!(mm_core::hours::exchange_of(symbol).code, "US" | "TSX") as i64
}

/// Where each of [`VS_PERIODS`] starts for a symbol, given the S&P 500's latest day.
fn vs_starts(last: i64, symbol: &str) -> Vec<i64> {
    VS_PERIODS.iter().map(|(_, days)| if *days == 0 { period_start(last - day_late("^GSPC"), 0) + day_late(symbol) } else { period_start(last, *days) }).collect()
}

/// Closes from the last one on or before `start` onwards; None when the history starts later
/// (with a few days' grace for holidays).
fn from_start(v: &[(i64, f64)], start: i64) -> Option<&[(i64, f64)]> {
    let i = v.partition_point(|x| x.0 <= start);
    if i == 0 {
        return (v.first()?.0 <= start + 5).then_some(v);
    }
    Some(&v[i - 1..])
}

fn thin(v: &[f64], every: usize) -> Vec<f64> {
    let mut out: Vec<f64> = v.iter().step_by(every.max(1)).copied().collect();
    if !(v.len() - 1).is_multiple_of(every.max(1)) {
        out.extend(v.last());
    }
    out
}

impl Service {
    /// Every share in a list against the S&P 500 (or each one's home market) over several periods.
    pub fn vs_market_view(&self, q: &VsQuery) -> VsView {
        let period = q.period.unwrap_or(4).min(VS_PERIODS.len() - 1);
        let (shares, skipped): (Vec<String>, Vec<String>) = q.symbols.iter().cloned().partition(|s| fixed_sector(s).is_none());
        let mut seen = HashSet::new();
        let shares: Vec<String> = shares.into_iter().filter(|s| seen.insert(s.clone())).collect();
        let span = VS_PERIODS.iter().map(|p| p.1).max().unwrap_or(365) + 30;
        let mut markets: HashMap<String, Vec<(i64, f64)>> = HashMap::new();
        let gspc = self.daily_closes("^GSPC", span);
        let Some(last) = gspc.last().map(|x| x.0) else {
            return VsView { periods: VS_PERIODS.iter().map(|p| p.0).collect(), period, skipped, status: "Waiting for the S&P 500's daily history to download.".into(), ..Default::default() };
        };
        markets.insert("^GSPC".into(), gspc);
        let starts = vs_starts(last, "^GSPC");
        let market_ret = |m: &[(i64, f64)]| -> Vec<Option<f64>> {
            starts.iter().map(|st| from_start(m, *st).and_then(|w| Some(w.last()?.1 / w.first()?.1 - 1.0))).collect()
        };
        let sp = &markets["^GSPC"];
        let chart_m = from_start(sp, starts[period]).unwrap_or(sp);
        let every = chart_m.len().div_ceil(MAX_POINTS);
        let base = chart_m.first().map(|x| x.1).unwrap_or(1.0);
        let days = chart_m.iter().step_by(every.max(1)).map(|x| x.0).chain(if !(chart_m.len().max(1) - 1).is_multiple_of(every.max(1)) { chart_m.last().map(|x| x.0) } else { None }).collect();
        let market_path = thin(&chart_m.iter().map(|x| x.1 / base - 1.0).collect::<Vec<_>>(), every);
        let sp_ret = market_ret(sp);
        let mut rows = Vec::new();
        for sym in &shares {
            let mk = if q.own_market { crate::defaults::benchmark_for(sym) } else { "^GSPC" };
            if !markets.contains_key(mk) {
                let c = self.daily_closes(mk, span);
                markets.insert(mk.to_string(), c);
            }
            let m = &markets[mk];
            let s = self.daily_closes(sym, span);
            if s.is_empty() || m.is_empty() {
                rows.push(VsRow { symbol: sym.clone(), market: mk.into(), excess: vec![None; starts.len()], ret: vec![None; starts.len()], ..Default::default() });
                continue;
            }
            let mut row = VsRow { symbol: sym.clone(), market: mk.into(), ..Default::default() };
            for (k, (st, mst)) in vs_starts(last, sym).iter().zip(vs_starts(last, mk)).enumerate() {
                let v = from_start(&s, *st).zip(from_start(m, mst)).and_then(|(a, b)| models::vs_market(a, b));
                row.excess.push(v.as_ref().map(|x| x.excess));
                row.ret.push(v.as_ref().map(|x| x.ret));
                if k == period {
                    if let Some(v) = v {
                        row.beta = Some(v.beta);
                        row.corr = Some(v.corr);
                        let ev = v.path.len().div_ceil(MAX_POINTS);
                        row.path = thin(&v.path, ev);
                        row.lead = thin(&v.lead, ev);
                    }
                }
            }
            rows.push(row);
        }
        VsView {
            periods: VS_PERIODS.iter().map(|p| p.0).collect(),
            period,
            market: if q.own_market { "home market".into() } else { "S&P 500".into() },
            own_market: q.own_market,
            market_ret: sp_ret,
            days,
            market_path,
            rows,
            skipped,
            status: String::new(),
        }
    }

    /// Daily closes as (day number, close) for roughly the last `days` calendar days.
    pub(crate) fn daily_closes(&self, symbol: &str, days: i64) -> Vec<(i64, f64)> {
        let since = Utc::now().timestamp() - days * 86_400;
        let bars = self.store().bars(symbol, "1d", Some(since)).unwrap_or_default();
        let mut out: Vec<(i64, f64)> = bars.iter().filter(|b| b.c > 0.0).map(|b| (day_of(b.t), b.c)).collect();
        out.dedup_by_key(|x| x.0);
        out
    }

    /// Volatility now (EWMA) and stretch from the mean (Ornstein-Uhlenbeck over ~6 months).
    pub fn sym_models(&self, symbol: &str) -> (Option<VolRead>, Option<Stretch>) {
        let c: Vec<f64> = self.daily_closes(symbol, 800).into_iter().map(|x| x.1).collect();
        (models::vol_read(&c), models::stretch(&c, 120))
    }

    pub fn regime_symbols(&self) -> Vec<String> {
        let v = self.store().setting("regime_symbols").ok().flatten().unwrap_or_default();
        let v = if v.trim().is_empty() { REGIME_DEFAULT.to_string() } else { v };
        v.split([',', ' ']).map(|s| crate::defaults::resolve(s.trim())).filter(|s| !s.is_empty()).collect()
    }

    /// Calm / normal / stressed for each regime market, refitted when the latest close changes
    /// (saved as `regime:SYMBOL`).
    pub fn regime_view(&self) -> Vec<RegimeRead> {
        self.regime_symbols()
            .iter()
            .map(|sym| {
                let closes = self.daily_closes(sym, 11 * 365);
                let waiting = || RegimeRead { symbol: sym.clone(), name: label(sym), state: 1, probs: vec![], days_in: 0, ret: vec![], vol: vec![], stay: vec![], strip: vec![], last_day: 0, last_close: 0.0, years: 0.0, note: Some("not enough history yet (a year of daily prices needed)".into()) };
                let Some((last, close)) = closes.last().copied() else { return waiting() };
                let key = format!("regime:{sym}");
                let saved = self.store().blob(&key).ok().flatten();
                if let Some((at, j)) = saved {
                    if at == last {
                        // Read during trading: the close has moved since.
                        if let Some(r) = serde_json::from_str::<RegimeRead>(&j).ok().filter(|r| r.last_close == close) {
                            return r;
                        }
                    }
                }
                let Some(r) = regime_read(sym, &closes) else { return waiting() };
                if let Ok(j) = serde_json::to_string(&r) {
                    let _ = self.store().put_blob(&key, last, &j);
                }
                r
            })
            .collect()
    }

    fn closes_for(&self, symbols: &[String], days: i64) -> Vec<(String, Vec<(i64, f64)>)> {
        let mut seen = HashSet::new();
        symbols.iter().filter(|s| !s.is_empty() && seen.insert((*s).clone())).map(|s| (s.clone(), self.daily_closes(s, days))).collect()
    }

    /// Changing (DCC-GARCH) correlations between shares. The fit is kept until the shares or
    /// the latest close change.
    pub fn correlations(&self, q: &CorrQuery) -> CorrView {
        let days = q.days.unwrap_or(3 * 365).clamp(200, 20 * 365);
        let (syms, extra): (Vec<String>, Vec<String>) = {
            let mut v: Vec<String> = q.symbols.clone();
            v.dedup();
            let rest = if v.len() > MAX_SHARES { v.split_off(MAX_SHARES) } else { vec![] };
            (v, rest)
        };
        let series = self.closes_for(&syms, days);
        let last: i64 = series.iter().filter_map(|s| s.1.last().map(|x| x.0)).max().unwrap_or(0);
        let key = format!("{}|{days}|{}|{last}", syms.join(","), q.weekly);
        let cached = self.corr.lock().unwrap().as_ref().filter(|c| c.key == key).cloned();
        let cache = match cached {
            Some(c) => c,
            None => {
                let (kept, dates, rows, mut short) = align(&series, 120);
                short.extend(extra);
                let step = if q.weekly { 5 } else { 1 };
                let r = row_returns(&rows, step);
                let Some((a, b, mats)) = models::dcc(&r) else {
                    return CorrView {
                        symbols: kept,
                        missing: short,
                        weekly: q.weekly,
                        status: if syms.len() < 2 {
                            "Pick at least two shares.".into()
                        } else {
                            format!("Not enough shared history yet ({} {} in common; 100 needed). Daily prices download in the background.", r.len(), if q.weekly { "weeks" } else { "days" })
                        },
                        ..Default::default()
                    };
                };
                let picked: Vec<i64> = dates.iter().rev().step_by(step).copied().collect::<Vec<_>>().into_iter().rev().skip(1).collect();
                let c = Arc::new(CorrCache { key, symbols: kept, missing: short, days: picked, a, b, mats });
                *self.corr.lock().unwrap() = Some(c.clone());
                c
            }
        };
        let n = cache.symbols.len();
        let per_year = if q.weekly { 52 } else { 252 };
        let mats = &cache.mats;
        let mut usual = vec![vec![0.0; n]; n];
        for m in mats {
            for i in 0..n {
                for j in 0..n {
                    usual[i][j] += m[i][j] / mats.len() as f64;
                }
            }
        }
        CorrView {
            symbols: cache.symbols.clone(),
            missing: cache.missing.clone(),
            returns: mats.len(),
            weekly: q.weekly,
            a: cache.a,
            b: cache.b,
            now: mats.last().cloned().unwrap_or_default(),
            year_ago: mats.get(mats.len().saturating_sub(per_year + 1)).cloned().unwrap_or_default(),
            usual,
            days: cache.days.clone(),
            average: mats.iter().map(|m| avg_offdiag(m)).collect(),
            pair: q.pair.filter(|(i, j)| *i < n && *j < n && i != j).map(|(i, j)| mats.iter().map(|m| m[i][j]).collect()),
            status: String::new(),
        }
    }

    /// Suggested mixes of the shares in a list (indices, currencies and commodities left out).
    pub fn mix(&self, q: &MixQuery) -> MixView {
        let cap = q.cap.unwrap_or(0.25).clamp(0.05, 1.0);
        let (shares, skipped): (Vec<String>, Vec<String>) = q.symbols.iter().cloned().partition(|s| fixed_sector(s).is_none());
        let mut shares = shares;
        shares.dedup();
        let extra = if shares.len() > MAX_SHARES { shares.split_off(MAX_SHARES) } else { vec![] };
        let days = q.days.unwrap_or(3 * 365).clamp(200, 20 * 365);
        let (kept, _, rows, mut missing) = align(&self.closes_for(&shares, days), 120);
        missing.extend(extra);
        let r = row_returns(&rows, 1);
        if kept.len() < 2 || r.len() < 100 {
            return MixView {
                symbols: kept,
                missing,
                skipped,
                cap,
                status: if shares.len() < 2 { "Mixes need at least two shares in the list.".into() } else { "Not enough shared history yet (100 days needed). Daily prices download in the background.".into() },
                ..Default::default()
            };
        }
        let n = kept.len();
        let cov = models::shrink(&models::covariance(&r), 0.2);
        let years = r.len() as f64 / models::DAYS_A_YEAR;
        let past: Vec<f64> = (0..n).map(|j| r.iter().map(|x| x[j]).sum::<f64>() / years).map(|x: f64| x.exp() - 1.0).collect();
        // Market weights from market values in US dollars; a share with none gets the median.
        let info = self.watch_info(&kept);
        let caps: Vec<Option<f64>> = info.iter().map(|i| i.market_cap_usd.filter(|x| *x > 0.0)).collect();
        let mut known: Vec<f64> = caps.iter().flatten().copied().collect();
        known.sort_by(f64::total_cmp);
        let median = known.get(known.len() / 2).copied().unwrap_or(1.0);
        let raw: Vec<f64> = caps.iter().map(|c| c.unwrap_or(median)).collect();
        let total: f64 = raw.iter().sum();
        let w_mkt: Vec<f64> = raw.iter().map(|x| x / total).collect();
        // Views: typed ones win over analysts' targets.
        let mut views: BTreeMap<usize, View> = BTreeMap::new();
        if q.use_targets {
            for (i, inf) in info.iter().enumerate() {
                if let Some(t) = inf.to_target {
                    views.insert(i, View { i, ret: t, confidence: 0.25 });
                }
            }
        }
        for v in &q.views {
            if let Some(i) = kept.iter().position(|s| s == &v.symbol) {
                views.insert(i, View { i, ret: v.ret, confidence: v.confidence });
            }
        }
        let views: Vec<View> = views.into_values().collect();
        let implied = models::black_litterman(&cov, &w_mkt, DELTA, TAU, &[]).unwrap_or_else(|| vec![0.0; n]);
        let blended = models::black_litterman(&cov, &w_mkt, DELTA, TAU, &views).unwrap_or_else(|| implied.clone());
        let mixes = mixes(&cov, &w_mkt, &blended, &past, cap);
        let corr_w: f64 = {
            let mut s = 0.0;
            let mut ws = 0.0;
            for i in 0..n {
                for j in i + 1..n {
                    let w = w_mkt[i] * w_mkt[j];
                    s += w * cov[i][j] / (cov[i][i] * cov[j][j]).sqrt();
                    ws += w;
                }
            }
            if ws > 0.0 { s / ws } else { 0.0 }
        };
        MixView {
            rows: (0..n)
                .map(|i| MixRow {
                    symbol: kept[i].clone(),
                    past: past[i],
                    vol: cov[i][i].sqrt(),
                    implied: implied[i],
                    blended: blended[i],
                    market_w: w_mkt[i],
                    view: views.iter().find(|v| v.i == i).map(|v| v.ret),
                })
                .collect(),
            symbols: kept,
            missing,
            skipped,
            mixes,
            avg_corr: corr_w,
            years,
            cap,
            status: String::new(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn aligns_on_shared_dates() {
        let a = ("A".to_string(), vec![(1, 10.0), (2, 11.0), (3, 12.0), (4, 13.0)]);
        let b = ("B".to_string(), vec![(2, 20.0), (3, 21.0), (4, 22.0), (5, 23.0)]);
        let c = ("C".to_string(), vec![(2, 5.0)]);
        let (kept, days, rows, short) = align(&[a, b, c], 3);
        assert_eq!(kept, vec!["A", "B"]);
        assert_eq!(days, vec![2, 3, 4]);
        assert_eq!(rows[0], vec![11.0, 20.0]);
        assert_eq!(short, vec!["C"]);
    }

    #[test]
    fn weekly_returns_step_back_from_the_latest() {
        let rows: Vec<Vec<f64>> = (1..=11).map(|i| vec![i as f64]).collect();
        let r = row_returns(&rows, 5);
        // Rows 1, 6, 11 -> two returns ending at the latest row.
        assert_eq!(r.len(), 2);
        assert!((r[1][0] - (11.0f64 / 6.0).ln()).abs() < 1e-12);
    }

    #[test]
    fn mixes_add_up_and_respect_the_cap() {
        let cov = vec![vec![0.04, 0.01, 0.0], vec![0.01, 0.09, 0.02], vec![0.0, 0.02, 0.16]];
        let w = vec![0.5, 0.3, 0.2];
        let pi = models::black_litterman(&cov, &w, DELTA, TAU, &[]).unwrap();
        for m in mixes(&cov, &w, &pi, &[0.1, 0.2, 0.3], 0.45) {
            let s: f64 = m.weights.iter().sum();
            assert!((s - 1.0).abs() < 1e-6, "{} sums to {s}", m.key);
            assert!(m.weights.iter().all(|x| *x <= 0.45 + 1e-9 && *x >= -1e-12), "{}: {:?}", m.key, m.weights);
        }
    }

    #[test]
    fn the_year_so_far_starts_from_the_old_years_last_close() {
        let day = |y: i32, m: u32, d: u32| chrono::NaiveDate::from_ymd_opt(y, m, d).unwrap().and_hms_opt(0, 0, 0).unwrap().and_utc().timestamp() / 86_400;
        // New York's session of 22 December counts as the 23rd, and that of 31 December as 1 January.
        let last = day_of(day(2030, 12, 22) * 86_400 + 52_200);
        assert_eq!(last, day(2030, 12, 23));
        assert_eq!(vs_starts(last, "^GSPC")[3], day(2030, 1, 1));
        assert_eq!(vs_starts(last, "ZZZQ")[3], day(2030, 1, 1));
        assert_eq!(vs_starts(last, "ZZZQ.NZ")[3], day(2029, 12, 31));
        assert_eq!(vs_starts(last, "ZZZQ.NZ")[0], last - 7);
        // Until the new year's first session, the year so far is still the old one.
        assert_eq!(vs_starts(day(2031, 1, 1), "^GSPC")[3], day(2030, 1, 1));
    }

    #[test]
    fn regime_read_needs_a_year_of_history() {
        let short: Vec<(i64, f64)> = (0..100).map(|i| (i, 100.0 + i as f64)).collect();
        assert!(regime_read("^GSPC", &short).is_none());
    }
}

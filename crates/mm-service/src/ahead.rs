//! Forecast lines for the chart studio, and the forecasts saved each week for the week to come
//! with how each did.
//!
//! A week's forecast only uses closes from before that week's Monday, and once saved it is never
//! changed. Weeks from before a share was followed (or when this PC was off) are worked out later
//! from the prices known at the time, and marked so.

use crate::calendar::has_company_dates;
use crate::charts::Range;
use crate::defaults::{label_for, resolve};
use crate::Service;
use anyhow::{anyhow, Result};
use chrono::{DateTime, Datelike, Months, NaiveDate, Timelike, Utc};
use mm_core::ahead::{self, monday, move_by, next_days, tally, Method, Tally, Test, Tried, Z50, Z80};
use mm_core::bars::trading_day;
use mm_core::hours::{exchange_of, Kind};
use mm_store::Weekly;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};

const DAY: i64 = 86_400;
/// Weeks kept filled in behind the current one.
const WEEKS: i64 = 52;
/// Trading days in the year analysts' price targets look ahead.
const YEAR: f64 = 252.0;

/// One method's line, range, or both, at each date of [`ChartForecast::days`]. Prices.
#[derive(Debug, Clone, Default, Serialize)]
pub struct Path {
    pub key: &'static str,
    pub mid: Vec<f64>,
    pub low: Vec<f64>,
    pub high: Vec<f64>,
    /// The inner range, where half of outcomes fall ("range" only).
    pub low50: Vec<f64>,
    pub high50: Vec<f64>,
    /// How it got there, in words.
    pub how: String,
    pub test: Option<Test>,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct ChartForecast {
    pub symbol: String,
    /// The close it starts from, and its date (days since 1970).
    pub start: f64,
    pub start_day: i64,
    /// The dates forecast (days since 1970), spaced like the chart's bars.
    pub days: Vec<i64>,
    /// Trading days ahead of the last one.
    pub ahead: usize,
    pub paths: Vec<Path>,
    /// Methods with nothing to show, and why.
    pub missing: Vec<(&'static str, String)>,
    pub note: Option<String>,
    /// Set for a saved weekly forecast.
    pub week: Option<Week>,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct Week {
    pub monday: i64,
    pub made_at: i64,
    pub made_ahead: bool,
    pub finished: bool,
    /// The move so far, or over the whole week once finished (fraction).
    pub real: Option<f64>,
    /// Older and newer saved weeks there are to step to.
    pub older: bool,
    pub newer: bool,
}

/// What is saved of a week's forecast: log moves from the last close before it, by weekday.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
struct Made {
    /// The date of the close it starts from.
    from: i64,
    lines: BTreeMap<String, Vec<f64>>,
    spread: Vec<f64>,
}

/// One saved week beside what happened.
#[derive(Debug, Clone, Serialize)]
pub struct WeekRow {
    pub week: i64,
    pub ahead: bool,
    pub finished: bool,
    /// Moves (fractions) each method gave for the end of the week, and the real one.
    pub said: BTreeMap<String, f64>,
    pub low: f64,
    pub high: f64,
    pub real: Option<f64>,
    pub inside: Option<bool>,
}

/// Average misses over one week's shares, or one share's weeks.
#[derive(Debug, Clone, Default, Serialize)]
pub struct Group {
    /// The Monday, for a week.
    pub week: i64,
    /// The symbol and name, for a share.
    pub symbol: String,
    pub name: String,
    pub tries: usize,
    pub ahead: usize,
    pub miss: BTreeMap<String, f64>,
    pub still: f64,
    pub inside: f64,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct Scores {
    /// The share, or empty for many.
    pub symbol: String,
    pub name: String,
    pub methods: Vec<(String, Tally)>,
    /// Share of weeks that ended inside the 80% range.
    pub inside: Option<f64>,
    /// Finished forecasts counted, and how many of them were made before their week began.
    pub tries: usize,
    pub ahead: usize,
    /// One share: its weeks, newest first. Many: averages by week and by share.
    pub rows: Vec<WeekRow>,
    pub weeks: Vec<Group>,
    pub shares: Vec<Group>,
}

/// Trading days in a week.
fn week_len(symbol: &str) -> usize {
    if exchange_of(symbol).kind == Kind::AllDay { 7 } else { 5 }
}

/// Trading days ahead for a choice ("1M", "3M", "6M", "1Y"), or one that suits the chart's range.
fn days_ahead(choice: &str, range: Range, week: usize) -> usize {
    let months = match (choice, range) {
        ("1M", _) => 1,
        ("3M", _) => 3,
        ("6M", _) => 6,
        ("1Y", _) => 12,
        (_, Range::M3) => 1,
        (_, Range::M6 | Range::Ytd | Range::Y1) => 3,
        _ => 12,
    };
    months * if week == 7 { 30 } else { 21 }
}

/// The closes (all above zero) with their dates.
fn dated(bars: &[mm_core::Bar]) -> Vec<(i64, f64)> {
    let mut out: Vec<(i64, f64)> = bars.iter().filter(|b| b.c > 0.0).map(|b| (trading_day(b.t), b.c)).collect();
    out.dedup_by_key(|x| x.0);
    out
}

fn how(m: Method, days: usize) -> String {
    match m {
        Method::Trend => format!("The pace of the last {} trading days carries on.", ahead::trend_window(days)),
        Method::Growth => "Its average growth over up to ten years carries on.".into(),
        Method::Pull => "Drawn back to its own average of the last year, as fast as such gaps have been closing.".into(),
        Method::Similar => format!("The middle of what followed the {} past stretches most like its last three months.", ahead::ALIKE),
        Method::Blend => "The average of trend, growth, pull back and look-alikes.".into(),
    }
}

/// The saved lines and range as prices from `start`.
fn priced(start: f64, key: &'static str, line: &[f64]) -> Path {
    Path { key, mid: line.iter().map(|x| start * x.exp()).collect(), ..Default::default() }
}

fn range_path(start: f64, spread: &[f64]) -> Path {
    let at = |z: f64| spread.iter().map(|s| start * (z * s).exp()).collect::<Vec<f64>>();
    Path { key: "range", low: at(-Z80), high: at(Z80), low50: at(-Z50), high50: at(Z50), how: "From how jumpy it is now (GARCH), settling back to its usual. Four times in five the price should end inside the lighter band, half the time inside the darker one. It says how far, never which way.".into(), ..Default::default() }
}

/// The forecast for the week starting `week` from closes dated before it.
fn make(closes: &[(i64, f64)], week: i64, len: usize) -> Option<Made> {
    let n = closes.partition_point(|x| x.0 < week);
    let c: Vec<f64> = closes[..n].iter().map(|x| x.1).collect();
    // A share that hasn't traded for over a week has no price to start from.
    let from = closes[..n].last().map(|x| x.0).filter(|d| week - d <= 10)?;
    let spread = ahead::spread(&c, len)?;
    let lines = Method::ALL.iter().filter_map(|m| Some((m.key().to_string(), ahead::path(*m, &c, len)?))).collect();
    Some(Made { from, lines, spread })
}

/// The last close within the week and the weekday (0 = Monday) it fell on, with the start price.
fn outcome(closes: &[(i64, f64)], from: i64, week: i64, len: usize) -> Option<(f64, usize, f64)> {
    let start = closes.iter().rfind(|x| x.0 <= from)?.1;
    let end = closes.iter().rfind(|x| x.0 < week + len as i64).filter(|x| x.0 >= week)?;
    Some((start, (end.0 - week) as usize, end.1))
}

fn row(w: &Weekly, m: &Made, closes: &[(i64, f64)], len: usize, settled: i64) -> WeekRow {
    let got = outcome(closes, m.from, w.week, len);
    // A week cut short by a holiday is measured on its last trading day.
    let at = got.map_or(len - 1, |g| g.1);
    let finished = got.is_some() && settled >= (w.week + len as i64) * DAY;
    let at = if finished { at } else { len - 1 };
    let s = m.spread.get(at).copied().unwrap_or(0.0) * Z80;
    let real = got.map(|(a, _, b)| (b / a).ln());
    WeekRow {
        week: w.week,
        ahead: w.ahead,
        finished,
        said: m.lines.iter().filter_map(|(k, v)| Some((k.clone(), v.get(at)?.exp_m1()))).collect(),
        low: (-s).exp_m1(),
        high: s.exp_m1(),
        real: real.map(f64::exp_m1),
        inside: real.filter(|_| finished).map(|r| r.abs() <= s),
    }
}

/// Averages over finished rows.
fn group(rows: &[&WeekRow]) -> Group {
    let n = rows.len().max(1) as f64;
    let mut sums: BTreeMap<String, (f64, f64)> = BTreeMap::new();
    let mut g = Group { tries: rows.len(), ahead: rows.iter().filter(|r| r.ahead).count(), ..Default::default() };
    for r in rows {
        let real = r.real.unwrap_or(0.0);
        for (k, s) in &r.said {
            let e = sums.entry(k.clone()).or_default();
            e.0 += ((1.0 + s) / (1.0 + real) - 1.0).abs();
            e.1 += 1.0;
        }
        g.still += (1.0 / (1.0 + real) - 1.0).abs() / n;
        g.inside += f64::from(u8::from(r.inside == Some(true))) / n;
    }
    g.miss = sums.into_iter().map(|(k, (s, c))| (k, s / c)).collect();
    g
}

impl Service {
    fn name_of(&self, symbol: &str) -> String {
        label_for(symbol).map(String::from).or_else(|| self.store().quote(symbol).ok().flatten().and_then(|q| q.name)).unwrap_or_else(|| symbol.to_string())
    }

    /// Daily closes with their dates, and when they were last downloaded.
    fn dated_closes(&self, symbol: &str) -> Result<(Vec<(i64, f64)>, i64)> {
        let s = self.store();
        let at = s.fetched(symbol, "1d")?.map_or(0, |f| f.0);
        Ok((dated(&self.daily_now(&s, symbol)?), at))
    }

    /// New forecast lines from the latest close. Analysts' targets and option prices are only
    /// asked for when wanted, since they may need a download.
    pub async fn chart_forecast(&self, typed: &str, range: Range, choice: &str, analysts: bool, options: bool) -> Result<ChartForecast> {
        let symbol = resolve(typed);
        let mut out = ChartForecast { symbol: symbol.clone(), ..Default::default() };
        if range.is_intraday() {
            out.note = Some("Forecasts show on 3M and longer charts.".into());
            return Ok(out);
        }
        let (dated, _) = self.dated_closes(&symbol)?;
        let c: Vec<f64> = dated.iter().map(|x| x.1).collect();
        let len = week_len(&symbol);
        let ahead = days_ahead(choice, range, len);
        let Some(spread) = ahead::spread(&c, ahead) else {
            out.note = Some("Forecasts need about two years of daily prices.".into());
            return Ok(out);
        };
        let start = c[c.len() - 1];
        // Trading days between the dates shown, and the dates: days, weeks or months on from the
        // chart's last bar.
        let last_bar = self.chart(&symbol, range, Utc::now())?.bars;
        let Some(last) = last_bar.last().map(|b| trading_day(b.t)) else { return Ok(out) };
        let gap = last_bar.len().checked_sub(2).map_or(1, |i| last - trading_day(last_bar[i].t));
        let monthly = range == Range::Max && gap >= 20;
        let step = if monthly { days_ahead("1M", range, len) } else if matches!(range, Range::Y10 | Range::Y20 | Range::Max) { len } else { 1 };
        let n = (ahead / step).max(1);
        out.days = if monthly {
            // Yahoo's months start at the exchange's own midnight, which can be the day before.
            let first = NaiveDate::from_ymd_opt(1970, 1, 1).unwrap() + chrono::Days::new((last + 1).max(0) as u64);
            let first = first.with_day(1).unwrap_or(first);
            (1..=n as u32).filter_map(|k| Some((first.checked_add_months(Months::new(k))? - NaiveDate::from_ymd_opt(1970, 1, 1)?).num_days())).collect()
        } else if step > 1 {
            (1..=n as i64).map(|k| last + 7 * k).collect()
        } else {
            next_days(last, n, len)
        };
        let pick = |v: &[f64]| -> Vec<f64> { (1..=n).filter_map(|k| v.get(k * step - 1).copied()).collect() };
        out.start = start;
        out.start_day = last;
        out.ahead = ahead;

        out.paths.push(Path { test: ahead::test_range(&c, ahead), ..range_path(start, &pick(&spread)) });
        for m in Method::ALL {
            match ahead::path(m, &c, ahead) {
                Some(p) => out.paths.push(Path { how: how(m, ahead), test: ahead::test_line(m, &c, ahead), ..priced(start, m.key(), &pick(&p)) }),
                None => out.missing.push((m.key(), match m {
                    Method::Pull => "It has been trending rather than going back to an average.".into(),
                    _ => "Needs a longer price history.".into(),
                })),
            }
        }
        if analysts {
            let p = if has_company_dates(&symbol) { self.profile_of(&symbol).await } else { None };
            match p.as_ref().and_then(|p| p.target_mean).filter(|t| *t > 0.0) {
                Some(mean) => {
                    let p = p.unwrap_or_default();
                    // Straight there over the year the targets are for.
                    let to = |t: f64| (1..=n).map(|k| start * ((t / start).ln() * ((k * step) as f64 / YEAR).min(1.0)).exp()).collect::<Vec<f64>>();
                    let side = |t: Option<f64>| t.filter(|t| *t > 0.0).map(to).unwrap_or_default();
                    let who = p.analysts.map(|a| format!("{a} analysts' ")).unwrap_or_else(|| "Analysts' ".into());
                    out.paths.push(Path { key: "analysts", mid: to(mean), low: side(p.target_low), high: side(p.target_high), how: format!("On the way to {who}average price target for a year from now, {mean:.2}. The dotted lines go to their lowest and highest."), ..Default::default() });
                }
                None => out.missing.push(("analysts", "No analysts' price target for this one.".into())),
            }
        }
        if options {
            let v = if has_company_dates(&symbol) { self.expected_moves(&symbol).await.ok() } else { None };
            // Calendar days to trading days.
            let pts: Vec<(f64, f64)> = v.iter().flat_map(|v| &v.points).filter(|p| p.days > 0.0).map(|p| (p.days * 5.0 / 7.0, p.size)).collect();
            let sizes: Vec<f64> = (1..=n).map_while(|k| move_by(&pts, (k * step) as f64)).collect();
            if sizes.is_empty() {
                out.missing.push(("options", v.and_then(|v| v.note).unwrap_or_else(|| "No option prices for this one.".into())));
            } else {
                out.paths.push(Path { key: "options", low: sizes.iter().map(|s| start * (1.0 - s)).collect(), high: sizes.iter().map(|s| start * (1.0 + s)).collect(), how: "The move option buyers are paying for. The price ends inside a bit more than half the time.".into(), ..Default::default() });
            }
        }
        Ok(out)
    }

    /// Saves the forecasts a share is missing: the week to come (from Saturday, once Friday's
    /// prices are in) and the weeks before. Returns how many were added.
    pub fn save_weekly(&self, symbol: &str, now: DateTime<Utc>) -> Result<usize> {
        let len = week_len(symbol);
        // On a Saturday or Sunday the week to come is next week.
        let next = monday(now.timestamp().div_euclid(DAY) + if len == 5 { 2 } else { 0 });
        let have: HashSet<i64> = self.store().weekly(symbol)?.into_iter().map(|w| w.week).collect();
        let want: Vec<i64> = (0..=WEEKS).map(|k| next - 7 * k).filter(|w| !have.contains(w)).collect();
        if want.is_empty() {
            return Ok(0);
        }
        let (closes, fetched) = self.dated_closes(symbol)?;
        let ex = exchange_of(symbol);
        let local = now.with_timezone(&ex.tz);
        let today = (local.date_naive() - NaiveDate::from_ymd_opt(1970, 1, 1).unwrap()).num_days();
        let rows: Vec<Weekly> = want
            .into_iter()
            // The last price before the week must be a finished day's.
            .filter(|w| fetched >= (w - if len == 5 { 2 } else { 0 }) * DAY)
            .filter_map(|week| {
                let m = make(&closes, week, len)?;
                let ahead = today < week || (today == week && local.hour() < 9);
                Some(Weekly { week, made_at: now.timestamp(), ahead, json: serde_json::to_string(&m).ok()? })
            })
            .collect();
        self.store().add_weekly(symbol, &rows)
    }

    /// Saves the missing weekly forecasts of everything followed. Slow the first time.
    pub fn save_all_weekly(&self) -> usize {
        let all = self.followed_symbols().unwrap_or_default();
        all.iter().map(|s| self.save_weekly(s, Utc::now()).unwrap_or(0)).sum()
    }

    fn made(&self, symbol: &str) -> Result<Vec<(Weekly, Made)>> {
        let rows = self.store().weekly(symbol)?;
        Ok(rows.into_iter().filter_map(|w| { let m = serde_json::from_str(&w.json).ok()?; Some((w, m)) }).collect())
    }

    /// The saved forecast for a week (the newest when None) as chart lines.
    pub fn weekly_forecast(&self, typed: &str, range: Range, week: Option<i64>) -> Result<ChartForecast> {
        let symbol = resolve(typed);
        let mut out = ChartForecast { symbol: symbol.clone(), ..Default::default() };
        if !matches!(range, Range::M3 | Range::M6 | Range::Ytd | Range::Y1 | Range::Y5) {
            out.note = Some("Weekly forecasts show on 3M to 5Y charts.".into());
            return Ok(out);
        }
        self.save_weekly(&symbol, Utc::now())?;
        let all = self.made(&symbol)?;
        let i = week.and_then(|w| all.iter().position(|x| x.0.week == w)).unwrap_or(all.len().saturating_sub(1));
        let Some((w, m)) = all.get(i) else {
            out.note = Some("No weekly forecast saved yet: it needs about two years of daily prices.".into());
            return Ok(out);
        };
        let (closes, fetched) = self.dated_closes(&symbol)?;
        let len = week_len(&symbol);
        let start = closes.iter().rfind(|x| x.0 <= m.from).ok_or_else(|| anyhow!("no price before that week"))?;
        let r = row(w, m, &closes, len, fetched);
        out.start = start.1;
        out.start_day = start.0;
        out.ahead = len;
        out.days = (0..len as i64).map(|d| w.week + d).collect();
        out.paths.push(range_path(start.1, &m.spread));
        for x in Method::ALL {
            match m.lines.get(x.key()) {
                Some(l) => out.paths.push(Path { how: how(x, len), ..priced(start.1, x.key(), l) }),
                None => out.missing.push((x.key(), "It had nothing to say that week.".into())),
            }
        }
        out.week = Some(Week { monday: w.week, made_at: w.made_at, made_ahead: w.ahead, finished: r.finished, real: r.real, older: i > 0, newer: i + 1 < all.len() });
        Ok(out)
    }

    fn week_rows(&self, symbol: &str) -> Result<Vec<WeekRow>> {
        let all = self.made(symbol)?;
        if all.is_empty() {
            return Ok(vec![]);
        }
        let (closes, fetched) = self.dated_closes(symbol)?;
        let len = week_len(symbol);
        Ok(all.iter().map(|(w, m)| row(w, m, &closes, len, fetched)).collect())
    }

    /// How the saved weekly forecasts did: for one share, the watchlists' ("watch") or all.
    /// `ahead_only` leaves out the weeks worked out later.
    pub fn forecast_scores(&self, scope: &str, ahead_only: bool) -> Result<Scores> {
        let one = !matches!(scope, "watch" | "all");
        let symbols = if one {
            let s = resolve(scope);
            self.save_weekly(&s, Utc::now())?;
            vec![s]
        } else {
            let mut v = self.store().weekly_symbols()?;
            if scope == "watch" {
                let watched: HashSet<String> = self.store().watched_symbols()?.into_iter().collect();
                v.retain(|s| watched.contains(s));
            }
            v
        };
        let mut all: Vec<(String, WeekRow)> = Vec::new();
        for s in &symbols {
            all.extend(self.week_rows(s)?.into_iter().filter(|r| r.ahead || !ahead_only).map(|r| (s.clone(), r)));
        }
        let done: Vec<&(String, WeekRow)> = all.iter().filter(|x| x.1.finished).collect();
        let mut out = Scores { tries: done.len(), ahead: done.iter().filter(|x| x.1.ahead).count(), ..Default::default() };
        for m in Method::ALL {
            let tried: Vec<Tried> = done.iter().filter_map(|(_, r)| Some(Tried { week: r.week, said: r.said.get(m.key())?.ln_1p(), real: r.real?.ln_1p() })).collect();
            if let Some(t) = tally(&tried) {
                out.methods.push((m.key().to_string(), t));
            }
        }
        out.inside = (!done.is_empty()).then(|| done.iter().filter(|x| x.1.inside == Some(true)).count() as f64 / done.len() as f64);
        if one {
            out.symbol = symbols[0].clone();
            out.name = self.name_of(&out.symbol);
            out.rows = all.into_iter().rev().map(|x| x.1).collect();
            return Ok(out);
        }
        let mut weeks: BTreeMap<i64, Vec<&WeekRow>> = BTreeMap::new();
        let mut shares: BTreeMap<&str, Vec<&WeekRow>> = BTreeMap::new();
        for (s, r) in &done {
            weeks.entry(r.week).or_default().push(r);
            shares.entry(s).or_default().push(r);
        }
        out.weeks = weeks.iter().rev().map(|(w, r)| Group { week: *w, ..group(r) }).collect();
        out.shares = shares.iter().map(|(s, r)| Group { symbol: s.to_string(), name: self.name_of(s), ..group(r) }).collect();
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mm_core::Bar;
    use mm_store::Store;

    /// A made-up US share with a close every weekday up to `last`.
    fn service(last: i64, fetched: i64) -> Service {
        let svc = Service::with_store(Store::open_in_memory().unwrap(), std::path::PathBuf::from("/tmp"));
        let mut p = 100.0;
        let bars: Vec<Bar> = (last - 1500..=last)
            .filter(|d| (d + 3).rem_euclid(7) < 5)
            .map(|d| {
                p *= 1.0 + 0.01 * ((d * d) as f64 * 0.37).sin();
                Bar::new(d * DAY + 52_200, p, p, p, p, 1.0)
            })
            .collect();
        svc.store().put_bars("ZZZQ", "1d", &bars).unwrap();
        svc.store().mark_fetched("ZZZQ", "1d", fetched, true).unwrap();
        svc
    }

    fn at(day: i64, hour: i64) -> DateTime<Utc> {
        DateTime::from_timestamp(day * DAY + hour * 3600, 0).unwrap()
    }

    #[test]
    fn next_week_is_saved_once_friday_is_in() {
        let mon = monday(20_800);
        // Saturday, but prices last came on Friday during trading: wait.
        let svc = service(mon - 3, (mon - 3) * DAY + 60_000);
        svc.save_weekly("ZZZQ", at(mon - 2, 10)).unwrap();
        assert!(svc.store().weekly("ZZZQ").unwrap().iter().all(|w| w.week < mon));
        svc.store().mark_fetched("ZZZQ", "1d", (mon - 2) * DAY + 7200, true).unwrap();
        assert_eq!(svc.save_weekly("ZZZQ", at(mon - 2, 10)).unwrap(), 1);
        assert_eq!(svc.save_weekly("ZZZQ", at(mon - 1, 10)).unwrap(), 0);
        let all = svc.store().weekly("ZZZQ").unwrap();
        assert_eq!(all.len(), WEEKS as usize + 1);
        let last = all.last().unwrap();
        assert!(last.week == mon && last.ahead);
        assert!(!all[0].ahead, "a year-old week was worked out later");
        let m: Made = serde_json::from_str(&last.json).unwrap();
        assert_eq!((m.from, m.spread.len()), (mon - 3, 5));
    }

    #[test]
    fn a_week_is_only_scored_when_it_is_over() {
        let mon = monday(20_800);
        // Wednesday of the week.
        let svc = service(mon + 2, (mon + 2) * DAY + 80_000);
        svc.save_weekly("ZZZQ", at(mon + 2, 23)).unwrap();
        let s = svc.forecast_scores("ZZZQ", false).unwrap();
        assert!(s.rows[0].week == mon && !s.rows[0].finished && s.rows[0].real.is_some() && s.rows[0].inside.is_none());
        assert_eq!((s.tries, s.ahead), (WEEKS as usize, 0));
        assert!(s.methods.iter().all(|m| m.1.weeks <= WEEKS as usize));
        // Nothing was made ahead.
        assert_eq!(svc.forecast_scores("ZZZQ", true).unwrap().tries, 0);
        let f = svc.weekly_forecast("ZZZQ", Range::M6, None).unwrap();
        assert_eq!(f.days, (0..5).map(|d| mon + d).collect::<Vec<_>>());
        assert_eq!(f.start_day, mon - 3);
        let w = f.week.unwrap();
        assert!(w.older && !w.newer && !w.finished);
        let old = svc.weekly_forecast("ZZZQ", Range::M6, Some(mon - 7)).unwrap().week.unwrap();
        assert!(old.finished && old.newer);
        assert!(svc.weekly_forecast("ZZZQ", Range::Y10, None).unwrap().note.is_some());
    }

    #[test]
    fn making_a_week_ignores_later_prices() {
        let c: Vec<(i64, f64)> = (0..900).map(|i| (i, 100.0 + (i as f64 * 0.7).sin())).collect();
        let mut d = c.clone();
        d[800..].iter_mut().for_each(|x| x.1 *= 5.0);
        assert_eq!(make(&c, 800, 5), make(&d, 800, 5));
        assert!(make(&c, 915, 5).is_none(), "no recent price to start from");
    }

    #[test]
    fn a_short_week_is_measured_on_its_last_day() {
        let c = vec![(97, 100.0), (100, 101.0), (102, 104.0)];
        assert_eq!(outcome(&c, 97, 100, 5), Some((100.0, 2, 104.0)));
        assert_eq!(outcome(&c, 97, 107, 5), None);
    }

    /// Real prices: `cargo test --release -p mm-service live_forecasts -- --ignored --nocapture`.
    #[tokio::test]
    #[ignore = "needs the internet"]
    async fn live_forecasts() {
        let svc = Service::with_store(Store::open_in_memory().unwrap(), std::path::PathBuf::from("/tmp"));
        for s in ["^GSPC", "^NZ50", "AAPL", "BTC-USD"] {
            svc.ensure_history(s).await.unwrap();
            for (r, pick) in [(Range::M3, ""), (Range::Y1, ""), (Range::Y5, ""), (Range::Max, "")] {
                let t = std::time::Instant::now();
                let f = svc.chart_forecast(s, r, pick, false, false).await.unwrap();
                println!("{s} {r:?} {} ahead, {} dates from {} in {:?}", f.ahead, f.days.len(), f.start_day, t.elapsed());
                for p in &f.paths {
                    println!("  {:8} {:?} {:?}", p.key, p.mid.last().map(|x| x / f.start - 1.0), p.test);
                }
            }
            let t = std::time::Instant::now();
            let n = svc.save_weekly(s, Utc::now()).unwrap();
            println!("{n} weeks saved in {:?}", t.elapsed());
        }
        let v = svc.forecast_scores("all", false).unwrap();
        println!("{} tries, inside {:?}\n{:#?}", v.tries, v.inside, v.methods);
        let f = svc.chart_forecast("AAPL", Range::M3, "", true, true).await.unwrap();
        println!("{:?} {:?}", f.paths.iter().map(|p| (p.key, p.mid.len(), p.low.len())).collect::<Vec<_>>(), f.missing);
        assert!(v.tries > 150);
    }
}

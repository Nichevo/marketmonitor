//! Forecast lines for the chart studio, and the forecasts saved each week for the week to come
//! with how each did.
//!
//! A week's forecast only uses closes from before that week's Monday, and once saved it is never
//! changed. Weeks from before a share was followed (or when this PC was off) are worked out later
//! from the prices known at the time, and marked so.

use crate::calendar::has_company_dates;
use crate::charts::Range;
use crate::defaults::{label_for, resolve};
use crate::markets::market_names;
use crate::Service;
use anyhow::{anyhow, Result};
use chrono::{DateTime, Datelike, Months, NaiveDate, Timelike, Utc};
use mm_core::ahead::{self, monday, move_by, next_days, tally, Method, Tally, Test, Tried, Z50, Z80};
use mm_core::bars::trading_day;
use mm_core::hours::{day_at, day_length, day_start, exchange_of, slots, Kind};
use mm_store::Weekly;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::Arc;

const DAY: i64 = 86_400;
/// Weeks kept filled in behind the current one.
const WEEKS: i64 = 52;
/// Trading days in the year analysts' price targets look ahead.
const YEAR: f64 = 252.0;

/// One method's line, range, or both, at each of [`ChartForecast::days`] or `times`. Prices.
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
    /// On 1D, 5D and 1M charts, the bars forecast instead (Unix seconds, each bar's start).
    pub times: Vec<i64>,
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
    /// What else there is to choose: markets whose members have forecasts, the watchlists' shares
    /// (symbol and name), and how many shares have forecasts in all.
    pub choices: Vec<Choice>,
    pub watched: Vec<(String, String)>,
    pub everything: usize,
}

#[derive(Debug, Clone, Serialize)]
pub struct Choice {
    pub scope: String,
    pub name: String,
    pub shares: usize,
}

/// Finished weeks by share and days measured, with the download time and number of weeks they
/// were worked out from.
pub(crate) type RowCache = HashMap<(String, Option<usize>), ((i64, usize), Arc<Vec<WeekRow>>)>;

/// Trading days in a week.
fn week_len(symbol: &str) -> usize {
    if exchange_of(symbol).kind == Kind::AllDay { 7 } else { 5 }
}

/// Trading days ahead for a choice ("1W", "1M", "3M", "6M", "1Y"), or one that suits the chart's range.
fn days_ahead(choice: &str, range: Range, week: usize) -> usize {
    // Charts within the day stop at a month: more would squash the prices.
    match (choice, range) {
        ("1W", _) => return week,
        ("" | "AUTO", Range::D1) => return 1,
        (_, Range::D1) | ("" | "AUTO", Range::D5 | Range::M1) => return week,
        _ => {}
    }
    let months = match (choice, range) {
        (_, Range::D5 | Range::M1) => 1,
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

/// Seconds in a bar of a chart that shows prices within the day.
fn bar_secs(range: Range) -> i64 {
    match range {
        Range::D1 => 300,
        Range::D5 => 900,
        _ => 3600,
    }
}

/// The bars still to come after `last` and `now`, over `want` trading days: their starts, how many
/// trading days ahead each ends, and whether they begin with the rest of the last bar's day.
fn bars_to_come(symbol: &str, step: i64, want: usize, last: i64, now: i64, open: f64) -> (Vec<i64>, Vec<f64>, bool) {
    let round_the_clock = exchange_of(symbol).sessions.is_empty();
    let first = day_at(symbol, last);
    let (mut times, mut days, mut started) = (Vec::new(), Vec::new(), false);
    // Long enough to get past a stretch without prices.
    for day in first..first + 40 + 2 * want as i64 {
        let all = slots(symbol, day, step);
        let left: Vec<i64> = all.iter().copied().filter(|t| *t > last && t + step > now).collect();
        if left.is_empty() {
            continue;
        }
        if days.is_empty() {
            started = day == first;
        }
        days.push((left.len(), all.len()));
        times.extend(left);
        // One day where trading never stops runs on past midnight, to make up the hours.
        if days.len() == want + usize::from(want == 1 && round_the_clock) {
            break;
        }
    }
    let mut at = ahead::days_on(&days, if round_the_clock { 1.0 } else { open }, started);
    if want == 1 && round_the_clock {
        // No end of the day to aim for: the next eight hours.
        let n = (8 * 3600 / step) as usize;
        times.truncate(n);
        at.truncate(n);
    }
    (times, at, started)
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
    // To a millionth, to keep what is saved small.
    let short = |v: Vec<f64>| v.into_iter().map(|x| (x * 1e6).round() / 1e6).collect::<Vec<f64>>();
    let spread = short(ahead::spread(&c, len)?);
    let lines = Method::ALL.iter().filter_map(|m| Some((m.key().to_string(), short(ahead::path(*m, &c, len)?)))).collect();
    Some(Made { from, lines, spread })
}

/// Where the price was `days` trading days into the week, or on its last day if it had fewer
/// (or has so far): the start price, the weekday (0 = Monday) and the close.
fn outcome(closes: &[(i64, f64)], from: i64, week: i64, len: usize, days: usize) -> Option<(f64, usize, f64)> {
    let start = closes.iter().rfind(|x| x.0 <= from)?.1;
    let end = closes.iter().filter(|x| x.0 >= week && x.0 < week + len as i64).take(days).last()?;
    Some((start, (end.0 - week) as usize, end.1))
}

/// A saved week beside what happened by `days` trading days into it (`len` for all of it).
fn row(w: &Weekly, m: &Made, closes: &[(i64, f64)], len: usize, days: usize, settled: i64) -> WeekRow {
    let got = outcome(closes, m.from, w.week, len, days);
    let had = closes.iter().filter(|x| x.0 >= w.week && x.0 < w.week + len as i64).count();
    // A week cut short by a holiday is measured on its last trading day.
    let over = |g: &(f64, usize, f64)| settled >= (w.week + if had >= days { g.1 as i64 + 1 } else { len as i64 }) * DAY;
    let done = got.filter(over);
    let finished = done.is_some();
    let at = done.map_or(days - 1, |g| g.1);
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

/// A price during the week beside the range its forecast gave it by then.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Drift {
    /// The Monday.
    pub week: i64,
    pub start: f64,
    pub now: f64,
    pub low: f64,
    pub high: f64,
}

/// `days`: how far into the week, 1 at the end of Monday. `odds`: how many weeks of 100 should
/// end inside.
fn drift(m: &Made, week: i64, start: f64, now: f64, days: f64, odds: u32) -> Option<Drift> {
    let z = match odds {
        80 => Z80,
        99 => 2.5758,
        _ => 1.96,
    };
    let s = z * ahead::spread_at(&m.spread, days)?;
    Some(Drift { week, start, now, low: start * (-s).exp(), high: start * s.exp() })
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

    fn open_part(&self, symbol: &str) -> Result<f64> {
        let s = self.store();
        let days: Vec<(f64, f64)> = self.daily_now(&s, symbol)?.iter().map(|b| (b.o, b.c)).collect();
        Ok(ahead::open_part(&days))
    }

    /// New forecast lines from the latest close. Analysts' targets and option prices are only
    /// asked for when wanted, since they may need a download.
    pub async fn chart_forecast(&self, typed: &str, range: Range, choice: &str, analysts: bool, options: bool) -> Result<ChartForecast> {
        let symbol = resolve(typed);
        let mut out = ChartForecast { symbol: symbol.clone(), ..Default::default() };
        let (dated, _) = self.dated_closes(&symbol)?;
        let c: Vec<f64> = dated.iter().map(|x| x.1).collect();
        let len = week_len(&symbol);
        let within = range.is_intraday();
        let ahead = days_ahead(choice, range, len);
        let Some(mut spread) = ahead::spread(&c, ahead) else {
            out.note = Some("Forecasts need about two years of daily prices.".into());
            return Ok(out);
        };
        let start = c[c.len() - 1];
        // Trading days between the dates shown, and the dates: days, weeks or months on from the
        // chart's last bar.
        let last_bar = self.chart(&symbol, range, Utc::now())?.bars;
        let Some(last) = last_bar.last().map(|b| if within { day_at(&symbol, b.t) } else { trading_day(b.t) }) else { return Ok(out) };
        let gap = last_bar.len().checked_sub(2).map_or(1, |i| last - trading_day(last_bar[i].t));
        let monthly = range == Range::Max && gap >= 20;
        let step = if monthly { days_ahead("1M", range, len) } else if matches!(range, Range::Y10 | Range::Y20 | Range::Max) { len } else { 1 };
        let n = (ahead / step).max(1);
        // How many trading days ahead each point is.
        let mut at: Vec<f64> = (1..=n).map(|k| (k * step) as f64).collect();
        let mut test = ahead::test_range(&c, ahead);
        if within {
            let open = self.open_part(&symbol)?;
            let last_t = last_bar.last().map_or(0, |b| b.t);
            // Longer bars when looking further than the chart goes back.
            let step = match () {
                _ if ahead <= 1 || (ahead <= len && range != Range::D1) => bar_secs(range),
                _ if exchange_of(&symbol).sessions.is_empty() => 4 * 3600,
                _ => 3600,
            };
            let (times, ends, started) = bars_to_come(&symbol, step, ahead, last_t, Utc::now().timestamp(), open);
            // Today's move so far says little about how jumpy a whole day is.
            if started && dated.last().is_some_and(|x| x.0 == last) {
                spread = ahead::spread(&c[..c.len() - 1], ahead).unwrap_or(spread);
            }
            if ahead == 1 {
                if ends.last().is_none_or(|x| *x < 0.999) {
                    // Only whole days can be tried on the past.
                    test = None;
                }
                out.note = Some(match () {
                    _ if exchange_of(&symbol).sessions.is_empty() => "The next eight hours. ",
                    _ if started => "The rest of today's trading. ",
                    _ => "The next trading day. ",
                }.to_string() + "Only the likely range: the other methods say nothing useful about one day.");
            }
            (out.times, at) = (times, ends);
        }
        out.days = if within { vec![] } else if monthly {
            // Yahoo's months start at the exchange's own midnight, which can be the day before.
            let first = NaiveDate::from_ymd_opt(1970, 1, 1).unwrap() + chrono::Days::new((last + 1).max(0) as u64);
            let first = first.with_day(1).unwrap_or(first);
            (1..=n as u32).filter_map(|k| Some((first.checked_add_months(Months::new(k))? - NaiveDate::from_ymd_opt(1970, 1, 1)?).num_days())).collect()
        } else if step > 1 {
            (1..=n as i64).map(|k| last + 7 * k).collect()
        } else {
            next_days(last, n, len)
        };
        let pick = |v: &[f64]| -> Vec<f64> { at.iter().filter_map(|x| ahead::line_at(v, *x)).collect() };
        out.start = start;
        out.start_day = last;
        out.ahead = ahead;

        let wide: Vec<f64> = at.iter().filter_map(|x| ahead::spread_at(&spread, *x)).collect();
        out.paths.push(Path { test, ..range_path(start, &wide) });
        if within && ahead == 1 {
            return Ok(out);
        }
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
                    let to = |t: f64| at.iter().map(|x| start * ((t / start).ln() * (x / YEAR).min(1.0)).exp()).collect::<Vec<f64>>();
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
            let sizes: Vec<f64> = at.iter().map_while(|x| move_by(&pts, *x)).collect();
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
        let have: HashSet<i64> = self.store().weekly_weeks(symbol)?.into_iter().collect();
        let fetched = self.store().fetched(symbol, "1d")?.map_or(0, |f| f.0);
        let want: Vec<i64> = (0..=WEEKS)
            .map(|k| next - 7 * k)
            // The last price before the week must be a finished day's.
            .filter(|w| !have.contains(w) && fetched >= (w - if len == 5 { 2 } else { 0 }) * DAY)
            .collect();
        if want.is_empty() {
            return Ok(0);
        }
        let (closes, _) = self.dated_closes(symbol)?;
        let ex = exchange_of(symbol);
        let local = now.with_timezone(&ex.tz);
        let today = (local.date_naive() - NaiveDate::from_ymd_opt(1970, 1, 1).unwrap()).num_days();
        let rows: Vec<Weekly> = want
            .into_iter()
            .filter_map(|week| {
                let m = make(&closes, week, len)?;
                let ahead = today < week || (today == week && local.hour() < 9);
                Some(Weekly { week, made_at: now.timestamp(), ahead, json: serde_json::to_string(&m).ok()? })
            })
            .collect();
        self.store().add_weekly(symbol, &rows)
    }

    /// Every share that gets a weekly forecast: what is followed first, then all the others whose
    /// prices are kept (the members of each market, shares in the news and so on).
    pub fn forecast_symbols(&self) -> Vec<String> {
        let mut all = self.followed_symbols().unwrap_or_default();
        all.extend(self.mentioned_symbols());
        all
    }

    /// Saves these shares' missing weekly forecasts. Slow the first time.
    pub fn save_weekly_for(&self, symbols: &[String]) -> usize {
        symbols.iter().map(|s| self.save_weekly(s, Utc::now()).unwrap_or(0)).sum()
    }

    fn made(&self, symbol: &str) -> Result<Vec<(Weekly, Made)>> {
        let rows = self.store().weekly(symbol)?;
        Ok(rows.into_iter().filter_map(|w| { let m = serde_json::from_str(&w.json).ok()?; Some((w, m)) }).collect())
    }

    /// The saved forecast for a week (the newest when None) as chart lines.
    pub fn weekly_forecast(&self, typed: &str, range: Range, week: Option<i64>) -> Result<ChartForecast> {
        self.weekly_forecast_at(typed, range, week, Utc::now())
    }

    fn weekly_forecast_at(&self, typed: &str, range: Range, week: Option<i64>, now: DateTime<Utc>) -> Result<ChartForecast> {
        let symbol = resolve(typed);
        let mut out = ChartForecast { symbol: symbol.clone(), ..Default::default() };
        if matches!(range, Range::Y10 | Range::Y20 | Range::Max) {
            out.note = Some("Weekly forecasts show on 1D to 5Y charts.".into());
            return Ok(out);
        }
        self.save_weekly(&symbol, now)?;
        let all = self.made(&symbol)?;
        let i = week.and_then(|w| all.iter().position(|x| x.0.week == w)).unwrap_or(all.len().saturating_sub(1));
        let Some((w, m)) = all.get(i) else {
            out.note = Some("No weekly forecast saved yet: it needs about two years of daily prices.".into());
            return Ok(out);
        };
        let (closes, fetched) = self.dated_closes(&symbol)?;
        let len = week_len(&symbol);
        let start = closes.iter().rfind(|x| x.0 <= m.from).ok_or_else(|| anyhow!("no price before that week"))?;
        let r = row(w, m, &closes, len, len, fetched);
        out.start = start.1;
        out.start_day = start.0;
        out.ahead = len;
        let mut at: Vec<f64> = (1..=len).map(|d| d as f64).collect();
        if range.is_intraday() {
            let step = bar_secs(range);
            let bars = self.chart(&symbol, range, now)?.bars;
            let last = bars.last().map_or(0, |b| b.t);
            let all_day = exchange_of(&symbol).sessions.is_empty();
            let open = if all_day { 1.0 } else { self.open_part(&symbol)? };
            // On a one-day chart, no further than the day it shows (or the first of a new week).
            let to = if range == Range::D1 { day_at(&symbol, last).max(w.week) } else { i64::MAX };
            at.clear();
            for d in 0..len as i64 {
                let day = w.week + d;
                if day > to {
                    break;
                }
                // The chart's own bars so far, which may not start on the same minutes, then those to come.
                let had = bars.iter().map(|b| b.t).filter(|t| day_at(&symbol, *t) == day);
                let mut times: Vec<i64> = had.chain(slots(&symbol, day, step).into_iter().filter(|t| *t > last)).collect();
                times.sort_unstable();
                let Some(from) = times.first().map(|t| day_start(&symbol, *t)) else { continue };
                at.extend(times.iter().map(|t| d as f64 + 1.0 - open + open * ((t + step - from) as f64 / day_length(&symbol) as f64).clamp(0.0, 1.0)));
                out.times.extend(times);
            }
            if out.times.is_empty() {
                out.note = Some("That week is before this chart starts: choose a longer one.".into());
            }
        } else {
            out.days = (0..len as i64).map(|d| w.week + d).collect();
        }
        let wide: Vec<f64> = at.iter().filter_map(|x| ahead::spread_at(&m.spread, *x)).collect();
        out.paths.push(range_path(start.1, &wide));
        for x in Method::ALL {
            match m.lines.get(x.key()) {
                Some(l) => out.paths.push(Path { how: how(x, len), ..priced(start.1, x.key(), &at.iter().filter_map(|d| ahead::line_at(l, *d)).collect::<Vec<_>>()) }),
                None => out.missing.push((x.key(), "It had nothing to say that week.".into())),
            }
        }
        out.week = Some(Week { monday: w.week, made_at: w.made_at, made_ahead: w.ahead, finished: r.finished, real: r.real, older: i > 0, newer: i + 1 < all.len() });
        Ok(out)
    }

    /// Where a price at a moment stands in this week's forecast; None without one made before
    /// the week began.
    pub(crate) fn drift(&self, symbol: &str, price: f64, at: i64, odds: u32) -> Option<Drift> {
        let day = day_at(symbol, at);
        let week = monday(day);
        let store = self.store();
        let saved = store.weekly(symbol).ok()?.into_iter().rfind(|w| w.week == week && w.ahead)?;
        let bars = store.bars(symbol, "1d", Some((week - 20) * DAY)).ok()?;
        drop(store);
        let m: Made = serde_json::from_str(&saved.json).ok()?;
        let start = dated(&bars).iter().rfind(|x| x.0 <= m.from)?.1;
        drift(&m, week, start, price, ((day - week + 1) as f64).min(week_len(symbol) as f64), odds)
    }

    fn week_rows(&self, symbol: &str, days: Option<usize>, live: bool) -> Result<Vec<WeekRow>> {
        let all = self.made(symbol)?;
        let Some(oldest) = all.first().map(|x| x.0.week) else { return Ok(vec![]) };
        let len = week_len(symbol);
        let recent = if live { vec![] } else { dated(&self.store().bars(symbol, "1d", Some((oldest - 20) * DAY))?) };
        // Some indexes have few daily prices of their own; the rest comes from hourly ones.
        let (closes, fetched) = if recent.len() < 60 { self.dated_closes(symbol)? } else { (recent, self.store().fetched(symbol, "1d")?.map_or(0, |f| f.0)) };
        Ok(all.iter().map(|(w, m)| row(w, m, &closes, len, days.unwrap_or(len).clamp(1, len), fetched)).collect())
    }

    /// A share's finished weeks, kept until its prices or saved weeks change.
    fn finished_rows(&self, symbol: &str, days: Option<usize>) -> Result<Arc<Vec<WeekRow>>> {
        let stamp = {
            let store = self.store();
            (store.fetched(symbol, "1d")?.map_or(0, |f| f.0), store.weekly_weeks(symbol)?.len())
        };
        let key = (symbol.to_string(), days);
        if let Some((_, rows)) = self.weeks.lock().unwrap_or_else(|e| e.into_inner()).get(&key).filter(|x| x.0 == stamp) {
            return Ok(rows.clone());
        }
        let rows = Arc::new(self.week_rows(symbol, days, false)?.into_iter().filter(|r| r.finished).collect::<Vec<_>>());
        self.weeks.lock().unwrap_or_else(|e| e.into_inner()).insert(key, (stamp, rows.clone()));
        Ok(rows)
    }

    /// How the saved weekly forecasts did: for one share, the watchlists' ("watch"), a market's
    /// members ("mk:^NZ50") or all. `ahead_only` leaves out the weeks worked out later. `days`
    /// measures them that many trading days into the week instead of at its end.
    pub fn forecast_scores(&self, scope: &str, ahead_only: bool, days: Option<usize>) -> Result<Scores> {
        let market = scope.strip_prefix("mk:");
        let one = market.is_none() && !matches!(scope, "watch" | "all");
        let saved = self.store().weekly_symbols()?;
        let have: HashSet<&str> = saved.iter().map(String::as_str).collect();
        let watched = self.store().watched_symbols()?;
        let mut names: HashMap<String, String> = HashMap::new();
        let mut members: Vec<String> = Vec::new();
        let mut choices = vec![];
        for m in market_names() {
            let list: Vec<_> = self.saved_market(m.symbol).map(|s| s.members).unwrap_or_default().into_iter().filter(|x| have.contains(x.q.symbol.as_str())).collect();
            if !list.is_empty() {
                choices.push(Choice { scope: format!("mk:{}", m.symbol), name: m.label.to_string(), shares: list.len() });
            }
            if market == Some(m.symbol) {
                members = list.iter().map(|x| x.q.symbol.clone()).collect();
            }
            names.extend(list.into_iter().map(|x| (x.q.symbol, x.q.name)));
        }
        let of = |s: &str| names.get(s).filter(|n| !n.is_empty()).cloned().unwrap_or_else(|| self.name_of(s));
        let mut out = Scores { choices, watched: watched.iter().map(|s| (s.clone(), of(s))).collect(), everything: saved.len(), ..Default::default() };

        let symbols = match (scope, market) {
            (_, Some(_)) => members,
            ("all", _) => saved,
            ("watch", _) => saved.into_iter().filter(|s| watched.contains(s)).collect(),
            _ => {
                let s = resolve(scope);
                self.save_weekly(&s, Utc::now())?;
                vec![s]
            }
        };
        let mut all: Vec<(String, WeekRow)> = Vec::new();
        for s in &symbols {
            let rows = if one { Arc::new(self.week_rows(s, days, true)?) } else { self.finished_rows(s, days)? };
            all.extend(rows.iter().filter(|r| r.ahead || !ahead_only).map(|r| (s.clone(), r.clone())));
        }
        let done: Vec<&(String, WeekRow)> = all.iter().filter(|x| x.1.finished).collect();
        out.tries = done.len();
        out.ahead = done.iter().filter(|x| x.1.ahead).count();
        for m in Method::ALL {
            let tried: Vec<Tried> = done.iter().filter_map(|(_, r)| Some(Tried { week: r.week, said: r.said.get(m.key())?.ln_1p(), real: r.real?.ln_1p() })).collect();
            if let Some(t) = tally(&tried) {
                out.methods.push((m.key().to_string(), t));
            }
        }
        out.inside = (!done.is_empty()).then(|| done.iter().filter(|x| x.1.inside == Some(true)).count() as f64 / done.len() as f64);
        if one {
            out.symbol = symbols[0].clone();
            out.name = of(&out.symbol);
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
        out.shares = shares.iter().map(|(s, r)| Group { symbol: s.to_string(), name: of(s), ..group(r) }).collect();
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
    fn a_price_beside_its_range() {
        let m = Made { from: 3, lines: BTreeMap::new(), spread: vec![0.01, 0.02, 0.03, 0.04, 0.05] };
        let d = drift(&m, 4, 100.0, 104.5, 2.0, 95).unwrap();
        assert!((d.high - 100.0 * 0.0392f64.exp()).abs() < 1e-9 && d.now > d.high && d.low < 100.0);
        // Not outside what happens 1 week in 100.
        assert!(drift(&m, 4, 100.0, 104.5, 2.0, 99).unwrap().high > 104.5);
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
        let s = svc.forecast_scores("ZZZQ", false, None).unwrap();
        assert!(s.rows[0].week == mon && !s.rows[0].finished && s.rows[0].real.is_some() && s.rows[0].inside.is_none());
        assert_eq!((s.tries, s.ahead), (WEEKS as usize, 0));
        assert!(s.methods.iter().all(|m| m.1.weeks <= WEEKS as usize));
        // Nothing was made ahead.
        assert_eq!(svc.forecast_scores("ZZZQ", true, None).unwrap().tries, 0);
        let show = |s: &str, r, week| svc.weekly_forecast_at(s, r, week, at(mon + 2, 23)).unwrap();
        let f = show("ZZZQ", Range::M6, None);
        assert_eq!(f.days, (0..5).map(|d| mon + d).collect::<Vec<_>>());
        assert_eq!(f.start_day, mon - 3);
        let w = f.week.unwrap();
        assert!(w.older && !w.newer && !w.finished);
        let old = show("ZZZQ", Range::M6, Some(mon - 7)).week.unwrap();
        assert!(old.finished && old.newer);
        assert!(show("ZZZQ", Range::Y10, None).note.is_some());
        // On a chart within the day: Wednesday's bars half gone, stamped on the hour as some are.
        let bars: Vec<Bar> = (0..12).map(|i| Bar::new((mon + 2) * DAY + 54_000 + i * 900, 100.0, 100.0, 100.0, 100.0, 1.0)).collect();
        svc.store().put_bars("ZZZQ", "5m", &bars).unwrap();
        let f = show("ZZZQ", Range::D5, None);
        assert!(f.note.is_none() && f.times.windows(2).all(|w| w[0] < w[1]));
        assert_eq!(f.times[..12], bars.iter().map(|b| b.t).collect::<Vec<_>>()[..]);
        assert_eq!(day_at("ZZZQ", *f.times.last().unwrap()), mon + 4);
        let (r, week) = (&f.paths[0], show("ZZZQ", Range::M6, None));
        assert!(r.high.len() == f.times.len() && (r.high.last().unwrap() - week.paths[0].high[4]).abs() < 1e-9);
        assert!(show("ZZZQ", Range::D5, Some(mon - 70)).note.is_some());
    }

    #[test]
    fn a_week_can_be_scored_after_its_first_day() {
        let mon = monday(20_800);
        // Wednesday of the week: its first day is over, the week isn't.
        let svc = service(mon + 2, (mon + 2) * DAY + 80_000);
        svc.save_weekly("ZZZQ", at(mon + 2, 23)).unwrap();
        let day = svc.forecast_scores("ZZZQ", false, Some(1)).unwrap();
        assert!(day.rows[0].week == mon && day.rows[0].finished);
        assert_eq!(day.tries, WEEKS as usize + 1);
        // The watchlist's scores are kept, but not for another number of days.
        for (d, n) in [(Some(1), WEEKS + 1), (None, WEEKS), (Some(1), WEEKS + 1)] {
            assert_eq!(svc.forecast_scores("all", false, d).unwrap().tries, n as usize);
        }
        // A day's range is narrower than a week's.
        assert!(day.rows[1].high < svc.forecast_scores("ZZZQ", false, None).unwrap().rows[1].high);
        assert!(!svc.forecast_scores("ZZZQ", false, Some(3)).unwrap().rows[0].finished, "Wednesday isn't settled yet");
    }

    #[test]
    fn bars_to_come_on_short_charts() {
        // Tuesday 22 December 2026, 19:00 UTC: two hours of New York's day left.
        let day = 20_809;
        let now = day * DAY + 19 * 3600;
        let (t, at, started) = bars_to_come("ZZZQ", 300, 1, now - 300, now, 0.8);
        assert!(started && t.len() == 24 && t[0] == now);
        assert!((at[23] - 0.8 * 24.0 / 78.0).abs() < 1e-9);
        // Once shut, the whole of the next day, ending a full day ahead.
        let (t, at, started) = bars_to_come("ZZZQ", 300, 1, day * DAY + 75_300, day * DAY + 80_000, 0.8);
        assert!(!started && t.len() == 78 && t[0] == (day + 1) * DAY + 52_200);
        assert!((at[77] - 1.0).abs() < 1e-9 && at[0] > 0.2);
        // A share that last traded at noon has nothing drawn before now.
        assert!(bars_to_come("ZZZQ", 900, 5, now - 7200, now, 0.8).0[0] >= now);
        // A week skips the weekend.
        let (t, _, _) = bars_to_come("ZZZQ", 3600, 5, day * DAY + 73_800, day * DAY + 80_000, 0.8);
        assert_eq!((t.len(), day_at("ZZZQ", t[34])), (35, day + 7));
        assert_eq!(bars_to_come("BTC-USD", 300, 1, now, now, 0.8).0.len(), 96);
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
        assert_eq!(outcome(&c, 97, 100, 5, 5), Some((100.0, 2, 104.0)));
        assert_eq!(outcome(&c, 97, 100, 5, 1), Some((100.0, 0, 101.0)));
        assert_eq!(outcome(&c, 97, 107, 5, 5), None);
    }

    /// Real prices: `cargo test --release -p mm-service live_forecasts -- --ignored --nocapture`.
    #[tokio::test]
    #[ignore = "needs the internet"]
    async fn live_forecasts() {
        let svc = Service::with_store(Store::open_in_memory().unwrap(), std::path::PathBuf::from("/tmp"));
        for s in ["^GSPC", "^NZ50", "AAPL", "BTC-USD"] {
            svc.ensure_history(s).await.unwrap();
            for (r, pick) in [(Range::D1, ""), (Range::D1, "1W"), (Range::D5, ""), (Range::D5, "1M"), (Range::M1, ""), (Range::M3, ""), (Range::Y1, ""), (Range::Y5, ""), (Range::Max, "")] {
                let t = std::time::Instant::now();
                let f = svc.chart_forecast(s, r, pick, false, false).await.unwrap();
                println!("{s} {r:?} {} ahead, {} points from {} in {:?}", f.ahead, f.days.len().max(f.times.len()), f.start_day, t.elapsed());
                for p in &f.paths {
                    println!("  {:8} {:?} {:?}", p.key, p.mid.last().map(|x| x / f.start - 1.0), p.test);
                }
            }
            let t = std::time::Instant::now();
            let n = svc.save_weekly(s, Utc::now()).unwrap();
            println!("{n} weeks saved in {:?}", t.elapsed());
            for r in [Range::D1, Range::D5, Range::M1] {
                let bars: HashSet<i64> = svc.chart(s, r, Utc::now()).unwrap().bars.iter().map(|b| b.t).collect();
                let f = svc.weekly_forecast(s, r, None).unwrap();
                println!("  week on {r:?}: {} points, {} of {} bars matched, {:?}", f.times.len(), f.times.iter().filter(|t| bars.contains(t)).count(), bars.len(), f.note);
            }
        }
        let t = std::time::Instant::now();
        let v = svc.forecast_scores("all", false, None).unwrap();
        println!("scores in {:?}", t.elapsed());
        let t = std::time::Instant::now();
        svc.forecast_scores("all", false, None).unwrap();
        println!("again in {:?}", t.elapsed());
        println!("{} tries, inside {:?}\n{:#?}", v.tries, v.inside, v.methods);
        let f = svc.chart_forecast("AAPL", Range::M3, "", true, true).await.unwrap();
        println!("{:?} {:?}", f.paths.iter().map(|p| (p.key, p.mid.len(), p.low.len())).collect::<Vec<_>>(), f.missing);
        assert!(v.tries > 150);
    }
}

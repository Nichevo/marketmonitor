//! Short selling: ASIC's daily tables for Australia and Yahoo's figures for US companies (new
//! every two weeks), fetched and kept; the Short selling page, the figure beside a share's price,
//! and the alert when short sellers pile in.

use crate::alerts::{Alert, Prefs};
use crate::Service;
use anyhow::Result;
use chrono::Utc;
use mm_core::crowd::top_average;
use mm_core::shorts::{days_to_cover, level, level_by_rank, month_change, piled_in, report_before, wanted, week_change, UsShort};
use mm_sources::asic;
use mm_sources::markets::SCREEN_MAX;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::time::Duration;

const READ: &str = "shorts:read";
const NAMES: &str = "shorts:names";
/// How often the list of days is looked at.
const EVERY: i64 = 6 * 3600;
/// Between two tables, so that the first year of them doesn't come as a rush.
const PAUSE: Duration = Duration::from_millis(400);
const MOST: usize = 150;

const US: &str = "shorts:us";
const US_READ: &str = "shorts:us:read";
/// Reports kept: a year of them.
const US_REPORTS: usize = 26;
/// Days between two reports, more or less.
const US_APART: i64 = 15;
/// The companies whose average stands for the whole market on the Crowd page.
const US_BIGGEST: usize = 500;
/// Below this, a rise or fall says little.
const SMALL: f64 = 0.5;

/// A share's figures by day, oldest first, in percent.
type Points = Vec<(i64, f64)>;

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct ShortQuery {
    /// "us" for US shares, otherwise Australia's.
    pub market: String,
    /// "top" (most sold short), "up" or "down" (over a month), or "mine" (followed or held).
    pub scope: String,
    /// Part of a code or a name; looks through every share.
    pub words: String,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct ShortRow {
    pub symbol: String,
    pub name: String,
    pub pct: f64,
    /// Points more or fewer than a week and a month before. For US shares a report before, about
    /// two weeks, and two reports before.
    pub week: Option<f64>,
    pub month: Option<f64>,
    /// The highest figure here, about a year.
    pub high: f64,
    /// Days of ordinary trading to buy them all back, where the trading is known.
    pub cover: Option<f64>,
    /// What the company is worth in US dollars, for US shares.
    pub value: Option<f64>,
    pub followed: bool,
    pub trail: Points,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct ShortView {
    /// The newest day there is a table for, and the first.
    pub day: Option<i64>,
    pub since: Option<i64>,
    /// How many shares have any sold short.
    pub of: usize,
    /// How many fit, when that is more than are shown.
    pub matched: usize,
    pub rows: Vec<ShortRow>,
    pub read: Option<i64>,
    pub note: Option<String>,
}

/// One share's, for its chart and its place on the page.
#[derive(Debug, Clone, Serialize)]
pub struct ShareShort {
    #[serde(flatten)]
    pub row: ShortRow,
    pub day: i64,
    /// Its place among all of them, the most sold short first.
    pub rank: usize,
    pub of: usize,
    /// How much that is, in words.
    pub level: &'static str,
}

/// A US share as it is kept.
#[derive(Debug, Clone, Default, Deserialize, Serialize)]
struct UsShare {
    name: String,
    cover: Option<f64>,
    value: f64,
    points: Points,
}

/// Every US share in the newest report, with its past ones.
#[derive(Debug, Clone, Default, Deserialize, Serialize)]
pub(crate) struct UsShares {
    /// The days of the reports, oldest first.
    days: Vec<i64>,
    shares: BTreeMap<String, UsShare>,
}

impl UsShares {
    /// Whether these are still the figures of the last report: Yahoo's date for the new one can
    /// come before its figures.
    fn same_as(&self, rows: &[UsShort]) -> bool {
        let same = rows.iter().filter(|r| self.shares.get(&r.symbol).and_then(|s| s.points.last()).is_some_and(|p| p.1 == r.pct)).count();
        same * 2 > rows.len()
    }

    fn add(&mut self, day: i64, rows: Vec<UsShort>) {
        let mut old = std::mem::take(&mut self.shares);
        for r in rows {
            let mut points = old.remove(&r.symbol).map(|s| s.points).unwrap_or_default();
            // The report before, for one that is new here.
            if let (true, Some(b)) = (points.is_empty(), report_before(r.pct, r.change)) {
                points.push((day - US_APART, b));
            }
            points.push((day, r.pct));
            points.drain(..points.len().saturating_sub(US_REPORTS));
            self.shares.insert(r.symbol, UsShare { name: r.name, cover: r.cover, value: r.value, points });
        }
        self.days.push(day);
        self.days.drain(..self.days.len().saturating_sub(US_REPORTS));
    }

    /// The average of the biggest companies.
    fn average(&self) -> Option<f64> {
        let mut v: Vec<(f64, f64)> = self.shares.values().filter_map(|s| Some((s.value, s.points.last()?.1))).collect();
        v.sort_by(|a, b| b.0.total_cmp(&a.0));
        (v.len() >= US_BIGGEST).then(|| v[..US_BIGGEST].iter().map(|x| x.1).sum::<f64>() / US_BIGGEST as f64)
    }

    fn row(&self, symbol: &str, mine: &BTreeSet<String>) -> Option<ShortRow> {
        let s = self.shares.get(symbol)?;
        let last = s.points.last()?.1;
        Some(ShortRow {
            symbol: symbol.into(),
            name: s.name.clone(),
            pct: last,
            week: s.points.iter().nth_back(1).map(|p| last - p.1),
            month: s.points.iter().nth_back(2).map(|p| last - p.1),
            high: s.points.iter().map(|p| p.1).fold(0.0, f64::max),
            cover: s.cover,
            value: Some(s.value).filter(|v| *v > 0.0),
            followed: mine.contains(symbol),
            trail: s.points.clone(),
        })
    }
}

/// Whether a symbol is one Yahoo lists in the US: no market's ending, no index or currency.
fn in_us(symbol: &str) -> bool {
    !symbol.contains(['.', '^', '='])
}

/// The first of a sorted list, by what the page asks for.
fn sorted_by(v: &mut [ShortRow], key: impl Fn(&ShortRow) -> f64) {
    v.sort_by(|a, b| key(b).total_cmp(&key(a)).then_with(|| a.symbol.cmp(&b.symbol)));
}

/// A figure for every day with a table since the share's first: none reported is none sold.
fn filled(days: &[i64], own: &HashMap<i64, f64>) -> Points {
    days.iter().skip_while(|d| !own.contains_key(d)).map(|d| (*d, own.get(d).copied().unwrap_or(0.0))).collect()
}

impl Service {
    /// Whether anything on the watchlists or the My shares page is on the ASX.
    fn asx_share(&self) -> bool {
        let watched = self.store().watched_symbols().unwrap_or_default();
        watched.iter().any(|s| s.ends_with(".AX")) || self.held_symbols().iter().any(|s| s.ends_with(".AX"))
    }

    /// Fetches the days that are missing, the newest first: a year of them the first time, then
    /// one a day. Only for somebody with a share on the ASX, or once the page was opened.
    pub async fn sync_shorts(&self) -> Result<usize> {
        let (days, read) = { let s = self.store(); (s.short_days()?.len(), s.fetched_at(READ)?) };
        // The page fetches only the newest table by itself.
        let recent = days > 1 && read.is_some_and(|at| Utc::now().timestamp() - at < EVERY);
        if recent || (days == 0 && !self.asx_share()) {
            return Ok(0);
        }
        self.read_shorts(usize::MAX).await
    }

    async fn read_shorts(&self, most: usize) -> Result<usize> {
        let out = asic::fetch_list(&self.client).await?;
        let here: BTreeSet<i64> = self.store().short_days()?.into_iter().collect();
        let days: Vec<i64> = out.keys().copied().collect();
        let mut n = 0;
        for day in wanted(&days, &here).into_iter().take(most) {
            // One day that can't be read shouldn't keep the others from coming.
            let rows = match asic::fetch_day(&self.client, day, &out[&day]).await {
                Ok(r) => r,
                Err(e) if n == 0 && here.is_empty() => return Err(e.into()),
                Err(_) => continue,
            };
            self.store().put_shorts(day, &rows)?;
            if n == 0 && here.last().is_none_or(|l| day > *l) {
                let names: BTreeMap<&str, &str> = rows.iter().map(|r| (r.symbol.as_str(), r.name.as_str())).collect();
                self.save_json(NAMES, &names);
            }
            n += 1;
            tokio::time::sleep(PAUSE).await;
        }
        self.store().mark_fetch(READ, Utc::now().timestamp())?;
        Ok(n)
    }

    pub(crate) fn us_shorts(&self) -> UsShares {
        self.saved_json(US)
    }

    /// The newest US report, when it isn't here yet. Looked for twice a day.
    pub async fn sync_us_shorts(&self) -> Result<usize> {
        let at = Utc::now().timestamp();
        if self.store().fetched_at(US_READ)?.is_some_and(|t| at - t < 2 * EVERY) {
            return Ok(0);
        }
        let n = self.read_us_shorts().await;
        let _ = self.store().mark_fetch(US_READ, if n.is_ok() { at } else { at - 2 * EVERY + 1800 });
        n
    }

    async fn read_us_shorts(&self) -> Result<usize> {
        let Some(session) = self.yahoo_session().await else { anyhow::bail!("Yahoo didn't answer") };
        let mut kept = self.us_shorts();
        let day = session.short_day().await?;
        if kept.days.last().is_some_and(|d| *d >= day) {
            return Ok(0);
        }
        let mut rows: Vec<UsShort> = Vec::new();
        let mut from = 0;
        loop {
            let (total, more) = session.us_shorts(from).await?;
            rows.extend(more);
            from += SCREEN_MAX;
            if from >= total || from > 20 * SCREEN_MAX {
                break;
            }
            tokio::time::sleep(PAUSE).await;
        }
        // Prices move the order between two pages, so a share can come twice.
        let mut seen = BTreeSet::new();
        rows.retain(|r| seen.insert(r.symbol.clone()));
        if rows.is_empty() || kept.same_as(&rows) {
            return Ok(0);
        }
        let n = rows.len();
        kept.add(day, rows);
        self.save_json(US, &kept);
        if let Some(a) = kept.average() {
            self.keep_reading(|k| &mut k.short_us, day, a);
        }
        Ok(n)
    }

    async fn us_view(&self, q: &ShortQuery) -> Result<ShortView> {
        let mut kept = self.us_shorts();
        let mut note = None;
        if kept.days.is_empty() {
            note = self.read_us_shorts().await.err().map(crate::positions::in_short);
            kept = self.us_shorts();
        }
        let mine = self.mine();
        let words = q.words.trim().to_lowercase();
        let change = |r: &ShortRow| r.week.unwrap_or(0.0);
        let mut rows: Vec<ShortRow> = kept
            .shares
            .iter()
            .filter(|(s, x)| if words.is_empty() { q.scope != "mine" || mine.contains(*s) } else { s.to_lowercase().starts_with(&words) || x.name.to_lowercase().contains(&words) })
            .filter_map(|(s, _)| kept.row(s, &mine))
            .collect();
        match q.scope.as_str() {
            "up" if words.is_empty() => {
                rows.retain(|r| change(r) >= SMALL);
                sorted_by(&mut rows, change);
            }
            "down" if words.is_empty() => {
                rows.retain(|r| change(r) <= -SMALL);
                sorted_by(&mut rows, |r| -change(r));
            }
            _ => sorted_by(&mut rows, |r| r.pct),
        }
        let matched = rows.len();
        rows.truncate(MOST);
        let read = self.store().fetched_at(US_READ)?;
        Ok(ShortView { day: kept.days.last().copied(), since: kept.days.first().copied(), of: kept.shares.len(), matched, rows, read, note })
    }

    fn us_share(&self, kept: &UsShares, symbol: &str, mine: &BTreeSet<String>) -> Option<ShareShort> {
        let row = kept.row(symbol, mine)?;
        let rank = kept.shares.values().filter(|s| s.points.last().is_some_and(|p| p.1 > row.pct)).count() + 1;
        let of = kept.shares.len();
        Some(ShareShort { level: level_by_rank(rank, of), day: *kept.days.last()?, rank, of, row })
    }

    /// The average of the most shorted shares on the ASX by day, for the Crowd page.
    pub(crate) fn asx_average(&self) -> Points {
        let s = self.store();
        let (days, rows) = (s.short_days().unwrap_or_default(), s.shorts(None).unwrap_or_default());
        drop(s);
        let mut by: HashMap<i64, Vec<f64>> = HashMap::new();
        for (day, _, sold, issued) in rows {
            by.entry(day).or_default().push(sold / issued * 100.0);
        }
        days.into_iter().filter_map(|d| Some((d, top_average(by.remove(&d)?, 200)?))).collect()
    }

    /// Every share's figures by day, and the days.
    fn all_shorts(&self) -> Result<(Vec<i64>, HashMap<String, Points>)> {
        let s = self.store();
        let days = s.short_days()?;
        let rows = s.shorts(None)?;
        drop(s);
        let mut by: HashMap<String, HashMap<i64, f64>> = HashMap::new();
        for (day, symbol, sold, issued) in rows {
            by.entry(symbol).or_default().insert(day, sold / issued * 100.0);
        }
        Ok((days.clone(), by.into_iter().map(|(s, own)| (s, filled(&days, &own))).collect()))
    }

    fn short_row(&self, symbol: &str, trail: Points, names: &BTreeMap<String, String>, mine: &BTreeSet<String>) -> ShortRow {
        let s = self.store();
        let name = s.quote(symbol).ok().flatten().and_then(|q| q.name).or_else(|| names.get(symbol).cloned()).unwrap_or_default();
        let sold = s.shorts(Some(symbol)).ok().and_then(|v| v.last().map(|x| (x.0, x.2)));
        let a_day = s.average_volume(symbol, 50).ok().flatten();
        let last = trail.last().copied().unwrap_or_default();
        ShortRow {
            symbol: symbol.into(),
            name,
            pct: last.1,
            week: week_change(&trail),
            month: month_change(&trail),
            high: trail.iter().map(|p| p.1).fold(0.0, f64::max),
            cover: sold.filter(|x| x.0 == last.0).and_then(|x| days_to_cover(x.1, a_day)),
            value: None,
            followed: mine.contains(symbol),
            trail,
        }
    }

    fn mine(&self) -> BTreeSet<String> {
        let watched = self.store().watched_symbols().unwrap_or_default();
        watched.into_iter().chain(self.held_symbols()).collect()
    }

    /// The Short selling page. The first time, the newest table is fetched at once and the rest
    /// of the year follows in the background.
    pub async fn short_view(&self, q: &ShortQuery) -> Result<ShortView> {
        if q.market == "us" {
            return self.us_view(q).await;
        }
        let mut note = None;
        if self.store().short_days()?.is_empty() {
            note = self.read_shorts(1).await.err().map(|e| e.to_string());
        }
        let (days, all) = self.all_shorts()?;
        let names: BTreeMap<String, String> = self.saved_json(NAMES);
        let mine = self.mine();
        let words = q.words.trim().to_lowercase();
        let now = |p: &Points| p.last().map_or(0.0, |x| x.1);
        let month = |p: &Points| month_change(p).unwrap_or(0.0);
        let mut v: Vec<(String, Points)> = all.into_iter().collect();
        let of = v.iter().filter(|x| now(&x.1) > 0.0).count();
        v.retain(|(s, p)| {
            if !words.is_empty() {
                let code = s.trim_end_matches(".AX").to_lowercase();
                return code.starts_with(&words) || names.get(s).is_some_and(|n| n.to_lowercase().contains(&words));
            }
            match q.scope.as_str() {
                "mine" => mine.contains(s),
                "up" => month(p) >= SMALL,
                "down" => month(p) <= -SMALL,
                _ => now(p) > 0.0,
            }
        });
        let key = |p: &Points| if words.is_empty() && (q.scope == "up" || q.scope == "down") { month(p).abs() } else { now(p) };
        v.sort_by(|a, b| key(&b.1).total_cmp(&key(&a.1)).then_with(|| a.0.cmp(&b.0)));
        let matched = v.len();
        v.truncate(MOST);
        let rows = v.into_iter().map(|(s, p)| self.short_row(&s, p, &names, &mine)).collect();
        let read = self.store().fetched_at(READ)?;
        Ok(ShortView { day: days.last().copied(), since: days.first().copied(), of, matched, rows, read, note })
    }

    /// How much of one ASX or US share is sold short; nothing when no table has it.
    pub fn share_short(&self, symbol: &str) -> Result<Option<ShareShort>> {
        if in_us(symbol) {
            return Ok(self.us_share(&self.us_shorts(), symbol, &self.mine()));
        }
        if !symbol.ends_with(".AX") {
            return Ok(None);
        }
        let s = self.store();
        let days = s.short_days()?;
        let own: HashMap<i64, f64> = s.shorts(Some(symbol))?.into_iter().map(|x| (x.0, x.2 / x.3 * 100.0)).collect();
        let Some(day) = days.last().copied().filter(|_| !own.is_empty()) else { return Ok(None) };
        let now = own.get(&day).copied().unwrap_or(0.0);
        let (of, above) = s.shorts_on(day)?.into_iter().fold((0, 0), |(n, a), x| (n + 1, a + usize::from(x > now)));
        drop(s);
        let row = self.short_row(symbol, filled(&days, &own), &self.saved_json(NAMES), &self.mine());
        Ok(Some(ShareShort { level: level(row.pct), row, day, rank: above + 1, of }))
    }

    /// Followed ASX and US shares that short sellers have piled into, by a key each: again at each
    /// whole percent more.
    pub(crate) fn short_rises(&self, p: &Prefs, scope: &BTreeSet<String>) -> Vec<(String, Alert)> {
        let mut out = Vec::new();
        let us = if scope.iter().any(|s| in_us(s)) { self.us_shorts() } else { UsShares::default() };
        for s in scope.iter().filter(|s| in_us(s) || s.ends_with(".AX")) {
            let found = if in_us(s) { self.us_share(&us, s, scope) } else { self.share_short(s).ok().flatten() };
            let Some(x) = found else { continue };
            let Some(rise) = piled_in(&x.row.trail, p.short_rise) else { continue };
            let name = if x.row.name.is_empty() { s.clone() } else { x.row.name.clone() };
            let day = (chrono::NaiveDate::default() + chrono::Duration::days(x.day)).format("%-d %b");
            let place = if in_us(s) { "in the US" } else { "on the ASX" };
            out.push((
                format!("short|{s}|{:.0}", x.row.pct.floor()),
                Alert {
                    kind: "short".into(),
                    symbol: s.clone(),
                    title: format!("More of {name} is being sold short"),
                    body: format!("{s}: {:.1}% of its shares on {day}, {rise:.1} points more than a month before. Number {} of {} {place}", x.row.pct, x.rank, x.of),
                    ..Default::default()
                },
            ));
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mm_core::shorts::Short;
    use mm_core::Bar;
    use mm_store::Store;
    use std::path::PathBuf;

    /// Tables for 40 days: ZZQ rises from 2% to 6% in the last month, ZZR stays at 9%, ZZS goes.
    fn service() -> Service {
        let svc = Service::with_store(Store::open_in_memory().unwrap(), PathBuf::from("/tmp"));
        let row = |s: &str, pct: f64| Short { symbol: s.into(), name: String::new(), sold: pct * 1e6, issued: 1e8, pct };
        for d in 0..=40 {
            let mut rows = vec![row("ZZQ.AX", if d < 10 { 2.0 } else { 2.0 + 4.0 * (d - 10) as f64 / 30.0 }), row("ZZR.AX", 9.0)];
            if d < 35 {
                rows.push(row("ZZS.AX", 1.5));
            }
            svc.store().put_shorts(20_000 + d, &rows).unwrap();
        }
        svc.save_json(NAMES, &BTreeMap::from([("ZZQ.AX", "Example Widgets Ltd"), ("ZZR.AX", "Made Up Mining Ltd")]));
        svc
    }

    #[tokio::test]
    async fn the_page_and_its_lists() {
        let svc = service();
        let id = svc.store().create_watchlist("x").unwrap();
        svc.store().add_items(id, &["ZZQ.AX".into()]).unwrap();
        let ask = |scope: &str, words: &str| ShortQuery { scope: scope.into(), words: words.into(), ..Default::default() };
        let v = svc.short_view(&ask("top", "")).await.unwrap();
        assert_eq!(v.rows.iter().map(|r| r.symbol.as_str()).collect::<Vec<_>>(), ["ZZR.AX", "ZZQ.AX"]);
        assert_eq!((v.day, v.since, v.of, v.note), (Some(20_040), Some(20_000), 2, None));
        let q = &v.rows[1];
        assert!((q.pct - 6.0).abs() < 1e-9 && (q.month.unwrap() - 4.0).abs() < 1e-9 && q.followed && q.trail.len() == 41);
        let one = |v: ShortView| v.rows.into_iter().map(|r| r.symbol).collect::<Vec<_>>();
        assert_eq!(one(svc.short_view(&ask("up", "")).await.unwrap()), ["ZZQ.AX"]);
        // No longer in the tables: nothing sold short.
        assert_eq!(one(svc.short_view(&ask("down", "")).await.unwrap()), ["ZZS.AX"]);
        assert_eq!(one(svc.short_view(&ask("mine", "")).await.unwrap()), ["ZZQ.AX"]);
        assert_eq!(one(svc.short_view(&ask("mine", "mining")).await.unwrap()), ["ZZR.AX"]);
    }

    #[test]
    fn one_share_and_its_alert() {
        let svc = service();
        let bars: Vec<Bar> = (0..60).map(|d| Bar::new(d * 86_400, 1.0, 1.0, 1.0, 1.0, 2e6)).collect();
        svc.store().put_bars("ZZQ.AX", "1d", &bars).unwrap();
        let x = svc.share_short("ZZQ.AX").unwrap().unwrap();
        assert_eq!((x.day, x.rank, x.of, x.level), (20_040, 2, 2, "a lot"));
        assert_eq!(x.row.cover, Some(3.0));
        assert!(svc.share_short("ZZX.AX").unwrap().is_none() && svc.share_short("ZZQ").unwrap().is_none());
        let scope: BTreeSet<String> = ["ZZQ.AX", "ZZR.AX", "ZZT.NZ"].map(String::from).into();
        let got = svc.short_rises(&Prefs::default(), &scope);
        assert_eq!(got.len(), 1);
        assert_eq!(got[0].0, "short|ZZQ.AX|6");
        assert_eq!(got[0].1.title, "More of Example Widgets Ltd is being sold short");
        assert_eq!(got[0].1.body, "ZZQ.AX: 6.0% of its shares on 13 Nov, 4.0 points more than a month before. Number 2 of 2 on the ASX");
        assert!(svc.short_rises(&Prefs { short_rise: 5.0, ..Default::default() }, &scope).is_empty());
    }

    #[tokio::test]
    async fn us_shares_report_by_report() {
        let svc = service();
        let id = svc.store().create_watchlist("x").unwrap();
        svc.store().add_items(id, &["ZZU".into()]).unwrap();
        let row = |s: &str, pct: f64, change: f64| UsShort { symbol: s.into(), name: format!("Example {s} Inc"), pct, change: Some(change), cover: Some(4.0), value: 1e9 };
        let mut us = UsShares::default();
        us.add(20_000, vec![row("ZZU", 10.0, 25.0), row("ZZV", 3.0, 0.0), row("ZZW", 5.0, 0.0)]);
        // The same figures under a new date are not a new report.
        assert!(us.same_as(&[row("ZZU", 10.0, 25.0), row("ZZV", 3.0, 0.0)]));
        us.add(20_015, vec![row("ZZU", 13.0, 30.0), row("ZZV", 2.0, -33.0)]);
        svc.save_json(US, &us);
        let ask = |scope: &str, words: &str| ShortQuery { market: "us".into(), scope: scope.into(), words: words.into() };
        let v = svc.short_view(&ask("top", "")).await.unwrap();
        assert_eq!(v.rows.iter().map(|r| r.symbol.as_str()).collect::<Vec<_>>(), ["ZZU", "ZZV"]);
        assert_eq!((v.day, v.of), (Some(20_015), 2));
        let u = &v.rows[0];
        assert_eq!((u.pct, u.week, u.month, u.followed, u.trail[0]), (13.0, Some(3.0), Some(5.0), true, (19_985, 8.0)));
        let one = |v: ShortView| v.rows.into_iter().map(|r| r.symbol).collect::<Vec<_>>();
        assert_eq!(one(svc.short_view(&ask("up", "")).await.unwrap()), ["ZZU"]);
        assert_eq!(one(svc.short_view(&ask("down", "")).await.unwrap()), ["ZZV"]);
        assert_eq!(one(svc.short_view(&ask("mine", "")).await.unwrap()), ["ZZU"]);
        assert_eq!(one(svc.short_view(&ask("mine", "zzv inc")).await.unwrap()), ["ZZV"]);
        assert_eq!(svc.share_short("ZZV").unwrap().map(|x| (x.rank, x.of)), Some((2, 2)));
        let got = svc.short_rises(&Prefs::default(), &["ZZU", "ZZV"].map(String::from).into());
        assert_eq!(got.len(), 1);
        assert!(got[0].1.body.ends_with("5.0 points more than a month before. Number 1 of 2 in the US"), "{}", got[0].1.body);
    }

    /// Yahoo's real figures: `cargo test -p mm-service live_us_shorts -- --ignored --nocapture`.
    #[tokio::test]
    #[ignore]
    async fn live_us_shorts() {
        let svc = Service::with_store(Store::open_in_memory().unwrap(), PathBuf::from("/tmp"));
        println!("{:?} shares", svc.sync_us_shorts().await);
        for scope in ["top", "up", "down"] {
            let v = svc.short_view(&ShortQuery { market: "us".into(), scope: scope.into(), ..Default::default() }).await.unwrap();
            println!("{scope} {:?} {} of {} {:?}", v.day, v.matched, v.of, v.note);
            for r in v.rows.iter().take(8) {
                println!("  {} {} {:.1}% {:+.1?} cover {:?} {:.1?}bn", r.symbol, r.name, r.pct, r.week, r.cover, r.value.map(|v| v / 1e9));
            }
        }
        println!("{:?} {} bytes", svc.us_shorts().average(), serde_json::to_string(&svc.us_shorts()).unwrap().len());
    }

    /// Real tables: `cargo test -p mm-service live_shorts -- --ignored --nocapture`.
    #[tokio::test]
    #[ignore]
    async fn live_shorts() {
        let svc = Service::with_store(Store::open_in_memory().unwrap(), PathBuf::from("/tmp"));
        println!("{:?} tables", svc.read_shorts(12).await);
        let v = svc.short_view(&ShortQuery::default()).await.unwrap();
        println!("{:?} to {:?}, {} shares, {:?}", v.since, v.day, v.of, v.note);
        for r in v.rows.iter().take(15) {
            println!("{} {} {:.2}% week {:.2?} month {:.2?} high {:.2}", r.symbol, r.name, r.pct, r.week, r.month, r.high);
        }
        println!("{:?}", svc.share_short("BHP.AX").unwrap().map(|x| (x.row.pct, x.rank, x.of, x.level)));
    }
}

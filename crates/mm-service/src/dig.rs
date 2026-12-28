//! One share looked into (pages WHY, PEERS, INS and MOVE): what was behind its move, how it
//! compares with its closest rivals, what insiders and analysts did, and how far option prices
//! say it could go.

use crate::alerts::Prefs;
use crate::calendar::has_company_dates;
use crate::defaults::{benchmark_for, label_for, resolve};
use crate::finder::facts;
use crate::markets::{analyse, change_of, def_for, Saved, Share, DEFS};
use crate::Service;
use anyhow::{anyhow, Result};
use chrono::{DateTime, Datelike, Duration, NaiveDate, Utc, Weekday};
use futures::stream::{self, StreamExt};
use mm_core::after::{day_num, start_index, Start};
use mm_core::announce::Weight;
use mm_core::calendar::{country_of_symbol, nz_date, Event, Kind};
use mm_core::market::{listed_sector, period_index, period_starts, start_closes, PERIODS};
use mm_core::hours::{exchange_of, is_open};
use mm_core::moves::{beta, big_moves, split, usual_day, BigMove, Parts};
use mm_core::options::{expected_move, guard, results_move, Guard, Sides};
use mm_core::screen::Facts;
use mm_sources::newsdesk::Story;
use mm_sources::people::{InsiderTrade, People, RatingChange};
use mm_sources::profile::Profile;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeSet, HashSet};

const DAY: i64 = 86_400;
/// Fewer other companies than this in a sector say little about the sector.
const MIN_SECTOR: usize = 3;
/// Peers shown.
const PEERS: usize = 10;
/// Option prices are kept this long.
const OPTIONS_KEEP: i64 = 20 * 60;

/// Something that happened around a move.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Reason {
    pub date: NaiveDate,
    /// "results", "rating", "dividend", "split", "report", "company", "insider" or "economy".
    pub kind: &'static str,
    pub text: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct DayMove {
    #[serde(flatten)]
    pub m: BigMove,
    pub reasons: Vec<Reason>,
}

#[derive(Debug, Clone, Serialize)]
pub struct WhyView {
    pub symbol: String,
    pub name: String,
    pub period: String,
    pub price: Option<f64>,
    pub currency: Option<String>,
    pub market: String,
    pub sector: Option<String>,
    pub index_change: Option<f64>,
    /// The rest of its sector in its market, and how many companies that is.
    pub sector_change: Option<f64>,
    pub sector_count: usize,
    /// How far it usually moves for each 1% in the market.
    pub beta: Option<f64>,
    pub parts: Option<Parts>,
    /// The move against an ordinary one over the same number of days.
    pub times: Option<f64>,
    pub usual_day: Option<f64>,
    pub volume_x: Option<f64>,
    pub from: NaiveDate,
    pub reasons: Vec<Reason>,
    pub stories: Vec<Story>,
    pub news_note: Option<String>,
    pub big: Vec<DayMove>,
    pub note: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Peer {
    pub f: Facts,
    pub margin: Option<f64>,
    pub revenue_growth: Option<f64>,
    pub return_on_equity: Option<f64>,
    /// Upside to the analysts' average target.
    pub to_target: Option<f64>,
}

#[derive(Debug, Clone, Serialize)]
pub struct PeersView {
    pub symbol: String,
    pub base: Peer,
    pub peers: Vec<Peer>,
    /// What the peers share: their industry, or their sector when too few share that.
    pub shared: String,
    pub private: Vec<crate::markets::PrivateRow>,
    pub waiting: Vec<String>,
}

/// An insider's trade or an analyst's change, for a list across companies.
#[derive(Debug, Clone, Serialize)]
pub struct FeedRow {
    pub symbol: String,
    pub name: String,
    pub trade: Option<InsiderTrade>,
    pub rating: Option<RatingChange>,
    pub at: i64,
}

#[derive(Debug, Clone, Serialize)]
pub struct PeopleView {
    pub symbol: String,
    pub name: String,
    pub people: People,
    /// Shares bought and sold on the market by insiders over six months: (trades, value).
    pub bought: (usize, f64),
    pub sold: (usize, f64),
    pub price: Option<f64>,
    pub currency: Option<String>,
    pub fetched_at: Option<i64>,
    pub note: Option<String>,
    pub feed: Vec<FeedRow>,
    /// Watched companies whose insiders and analysts have been read, of how many.
    pub read: usize,
    pub watched: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Point {
    pub expiry: i64,
    pub days: f64,
    /// Expected move, as a fraction.
    pub size: f64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct SavedOptions {
    price: f64,
    results_at: Option<i64>,
    points: Vec<Point>,
    #[serde(default)]
    sides: Sides,
    #[serde(default)]
    guard: Option<Guard>,
}

#[derive(Debug, Clone, Serialize)]
pub struct PastResults {
    pub date: NaiveDate,
    pub change: f64,
    pub detail: String,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct MoveView {
    pub symbol: String,
    pub name: String,
    pub currency: Option<String>,
    pub price: Option<f64>,
    pub points: Vec<Point>,
    pub results_at: Option<i64>,
    /// The move options put on the results alone.
    pub results_move: Option<f64>,
    pub past: Vec<PastResults>,
    /// The average size of the past moves on results.
    pub past_average: Option<f64>,
    /// Puts for each call, open and traded today, and the cost of insurance beside a bet on a rise.
    pub puts_open: Option<f64>,
    pub puts_traded: Option<f64>,
    pub guard: Option<Guard>,
    /// An ordinary day's move.
    pub usual_day: Option<f64>,
    pub fetched_at: Option<i64>,
    pub note: Option<String>,
}

fn date_of(t: i64) -> NaiveDate {
    DateTime::from_timestamp(t, 0).map(|d| d.date_naive()).unwrap_or_default()
}

fn day_date(day: i64) -> NaiveDate {
    date_of(day * DAY)
}

fn money(x: f64) -> String {
    let a = x.abs();
    if a >= 1e9 {
        format!("{:.1}B", x / 1e9)
    } else if a >= 1e6 {
        format!("{:.1}M", x / 1e6)
    } else {
        format!("{:.0}k", x / 1e3)
    }
}

/// An event in plain words. None for things that move no price.
fn event_reason(e: &Event) -> Option<Reason> {
    let (kind, text) = match e.kind {
        Kind::Results => {
            let act = e.actual.as_ref()?;
            ("results", format!("Results: {act}{}", e.forecast.as_ref().map(|f| format!(", expected {f}")).unwrap_or_default()))
        }
        Kind::Dividend if e.title.starts_with("Ex") => ("dividend", format!("Shares went ex-dividend{}: the price usually drops by about that much", e.actual.as_ref().map(|a| format!(" ({a} a share)")).unwrap_or_default())),
        Kind::Split => ("split", e.title.clone()),
        Kind::Company => (if e.title.contains("filed") { "report" } else { "company" }, e.title.clone()),
        Kind::Rates | Kind::Data => {
            let act = e.actual.as_ref().map(|a| format!(": {a}{}", e.forecast.as_ref().map(|f| format!(", expected {f}")).unwrap_or_default())).unwrap_or_default();
            ("economy", format!("{} {}{act}", e.country, e.title))
        }
        _ => return None,
    };
    Some(Reason { date: e.date, kind, text })
}

fn rating_reason(r: &RatingChange) -> Option<Reason> {
    let target = match (r.target, r.target_before) {
        (Some(t), Some(b)) if (t - b).abs() > 1e-9 => format!(", target {} from {b} to {t}", if t > b { "up" } else { "down" }),
        (Some(t), _) => format!(", target {t}"),
        _ => String::new(),
    };
    let what = match r.action.as_str() {
        "up" => format!("raised to {}", r.to),
        "down" => format!("cut to {}", r.to),
        "new" => format!("started at {}", r.to),
        // A changed target alone is worth a line only when it moved a good deal.
        _ if r.target.zip(r.target_before).is_some_and(|(t, b)| (t / b - 1.0).abs() >= 0.08) => format!("kept at {}", r.to),
        _ => return None,
    };
    Some(Reason { date: nz_date(r.at), kind: "rating", text: format!("{} {what}{target}", r.firm) })
}

fn trade_reason(t: &InsiderTrade) -> Option<Reason> {
    trade_worth(t, 100_000.0)
}

/// An insider's purchase or sale in words, when it is worth at least `least`.
fn trade_worth(t: &InsiderTrade, least: f64) -> Option<Reason> {
    let v = t.value.filter(|v| *v > 0.0 && *v >= least)?;
    let did = match t.kind.as_str() {
        "buy" => "bought",
        "sell" => "sold",
        _ => return None,
    };
    Some(Reason { date: nz_date(t.at), kind: "insider", text: format!("{} ({}) {did} {} worth", t.who, t.role.to_lowercase(), money(v)) })
}

/// The likelier a kind is to move a price, the earlier it is listed.
fn rank(kind: &str) -> usize {
    ["results", "split", "announced", "rating", "dividend", "company", "report", "economy", "insider"].iter().position(|k| *k == kind).unwrap_or(9)
}

pub(crate) fn tidy(mut r: Vec<Reason>, most: usize) -> Vec<Reason> {
    r.sort_by(|a, b| rank(a.kind).cmp(&rank(b.kind)).then(b.date.cmp(&a.date)));
    // Two feeds can date the same dividend a day apart; the one with the amount says more.
    let paid: Vec<NaiveDate> = r.iter().filter(|x| x.kind == "dividend" && x.text.contains('(')).map(|x| x.date).collect();
    r.retain(|x| x.kind != "dividend" || x.text.contains('(') || !paid.iter().any(|d| (*d - x.date).num_days().abs() <= 5));
    let mut seen = HashSet::new();
    r.retain(|x| seen.insert(if x.kind == "results" { x.date.to_string() } else { x.text.clone() }));
    r.truncate(most);
    r
}

/// The rest of a company's sector over a period, without the company itself.
pub(crate) fn sector_without(s: &Saved, symbol: &str, name: &str, sector: &str, p: usize) -> (Option<f64>, usize) {
    let mut rest = s.clone();
    rest.members.retain(|m| m.q.symbol != symbol && m.q.name != name);
    let Some(def) = DEFS.iter().find(|d| d.symbol == s.index.q.symbol) else { return (None, 0) };
    let (b, _) = analyse(def, &rest, p);
    match b.sectors.iter().find(|x| x.sector == sector) {
        Some(x) if x.count >= MIN_SECTOR => (x.change, x.count),
        Some(x) => (None, x.count),
        None => (None, 0),
    }
}

/// Lines of business a private company would call the same industry.
fn private_kin(industry: &str, sector: &str, business: &str) -> bool {
    let i = industry.to_lowercase();
    let any = |w: &[&str]| w.iter().any(|x| i.contains(x));
    if any(&["semiconductor", "hardware", "electronic"]) {
        ["Hardware", "Consumer Electronics"].contains(&business)
    } else if any(&["software", "information technology"]) {
        ["Software", "Artificial Intelligence", "Data and Analytics", "Privacy and Security", "Information Technology", "Apps"].contains(&business)
    } else if any(&["aerospace"]) {
        ["Space", "Government and Military"].contains(&business)
    } else {
        listed_sector(business) == sector
    }
}

fn peer(f: Facts, p: Option<&Profile>) -> Peer {
    Peer {
        margin: p.and_then(|p| p.profit_margin),
        revenue_growth: p.and_then(|p| p.revenue_growth),
        return_on_equity: p.and_then(|p| p.return_on_equity),
        to_target: p.and_then(|p| p.target_mean).zip(f.price).map(|(t, x)| t / x - 1.0),
        f,
    }
}

/// The companies nearest to `base`: same industry (or sector when fewer than four share it),
/// closest in size, its own market counting a little for it.
fn nearest(base: &Facts, all: Vec<Facts>) -> (Vec<Facts>, String) {
    let others: Vec<Facts> = all.into_iter().filter(|f| f.symbol != base.symbol && f.name != base.name && f.value_usd.is_some()).collect();
    let industry = base.industry.clone().unwrap_or_default();
    let same = others.iter().filter(|f| !industry.is_empty() && f.industry.as_deref() == Some(industry.as_str())).count();
    let by_industry = same >= 4;
    let gap = |f: &Facts| {
        let size = base.value_usd.zip(f.value_usd).map_or(0.0, |(a, b)| (a / b).ln().abs());
        size - if f.currency == base.currency { 0.7 } else { 0.0 }
    };
    let mut near: Vec<Facts> = others.into_iter().filter(|f| if by_industry { f.industry.as_deref() == Some(industry.as_str()) } else { f.sector == base.sector }).collect();
    near.sort_by(|a, b| gap(a).total_cmp(&gap(b)));
    // One line a company, whichever listing is closer.
    let mut seen = HashSet::new();
    near.retain(|f| seen.insert(f.name.to_lowercase()));
    near.truncate(PEERS);
    (near, if by_industry { industry } else { base.sector.clone() })
}

/// The expiries worth asking for: the next few, those either side of the results, and a
/// handful further out.
fn wanted(expiries: &[i64], results: Option<i64>, now: i64) -> Vec<i64> {
    let ahead: Vec<i64> = expiries.iter().copied().filter(|e| *e > now + DAY / 2).collect();
    let mut out: Vec<i64> = ahead.iter().copied().take(3).collect();
    if let Some(r) = results.filter(|r| *r > now) {
        out.extend(ahead.iter().rfind(|e| **e <= r));
        out.extend(ahead.iter().find(|e| **e > r));
    }
    for days in [30, 60, 90, 180] {
        out.extend(ahead.iter().find(|e| **e >= now + days * DAY));
    }
    out.sort_unstable();
    out.dedup();
    out
}

impl Service {
    fn company_only(&self, typed: &str) -> Result<String> {
        let s = resolve(typed);
        if !has_company_dates(&s) {
            return Err(anyhow!("{} is not a company. Type a share, such as WHY NVDA.", label_for(&s).unwrap_or(&s)));
        }
        Ok(s)
    }

    /// A share as the markets pages know it: from a downloaded market, else fetched on its own.
    async fn one_share(&self, symbol: &str) -> Result<Share> {
        for def in DEFS {
            if let Some(m) = self.saved_market(def.symbol).and_then(|s| s.members.into_iter().find(|m| m.q.symbol == symbol)) {
                return Ok(m);
            }
        }
        let session = self.yahoo_session().await.ok_or_else(|| anyhow!("Yahoo didn't answer. Try again in a minute."))?;
        let q = session.share_quotes(&[symbol.to_string()]).await?.into_iter().find(|q| q.price.is_some()).ok_or_else(|| anyhow!("Yahoo has no price for {symbol}"))?;
        let (daily, weekly) = self.closes(&[symbol.to_string()]).await?;
        let get = |c: &mm_sources::markets::Closes| c.get(symbol).cloned().unwrap_or_default();
        let starts = start_closes(q.time.unwrap_or_else(|| Utc::now().timestamp()), &get(&daily), &get(&weekly));
        Ok(Share { q, starts })
    }

    /// Insider trades and analysts' changes, at most a day old.
    async fn people_of(&self, symbol: &str) -> (People, Option<i64>, Option<String>) {
        let session = self.yahoo_session().await;
        let sym = symbol.to_string();
        let (p, at, e) = self.saved_or_fetch::<People, _, _>(&format!("people:{symbol}"), false, || async move { Some(session?.people(&sym).await.map_err(|e| e.to_string())) }).await;
        (p.unwrap_or_default(), at, e)
    }

    /// Everything on file that could have moved a company's shares, unsorted.
    pub(crate) async fn reasons_for(&self, symbol: &str) -> Vec<Reason> {
        let (people, _, _) = self.people_of(symbol).await;
        let events = self.store().events_for(symbol).unwrap_or_default();
        let mut own: Vec<Reason> = events.iter().filter_map(event_reason).collect();
        own.extend(people.ratings.iter().filter_map(rating_reason));
        own.extend(people.trades.iter().filter_map(trade_reason));
        own.extend(self.saved_announcements(symbol, 400).into_iter().filter(|a| a.weight() > Weight::Routine).map(|a| Reason {
            date: nz_date(a.at),
            kind: if a.weight() == Weight::Sensitive { "announced" } else { "company" },
            text: a.title,
        }));
        own
    }

    fn saved_people(&self, symbol: &str) -> Option<People> {
        let (_, j) = self.store().blob(&format!("people:{symbol}")).ok().flatten()?;
        serde_json::from_str(&j).ok()
    }

    /// Reads insiders and analysts for watched companies, up to 25 a pass, daily each.
    pub async fn sync_people(&self) -> usize {
        let now = Utc::now().timestamp();
        let watched = self.store().watched_symbols().unwrap_or_default();
        let due: Vec<String> = self.still_listed(watched).into_iter().filter(|s| has_company_dates(s)).filter(|s| !self.store().blob(&format!("people:{s}")).ok().flatten().is_some_and(|(at, _)| now - at < DAY)).take(25).collect();
        let mut n = 0;
        for s in due {
            n += usize::from(self.people_of(&s).await.2.is_none());
            tokio::time::sleep(std::time::Duration::from_millis(800)).await;
        }
        n
    }

    /// What was behind a share's move over a period.
    pub async fn why(&self, typed: &str, period: &str) -> Result<WhyView> {
        let symbol = self.company_only(typed)?;
        let p = period_index(period);
        let bench = benchmark_for(&symbol);
        let _ = tokio::join!(self.ensure_daily(&symbol), self.ensure_daily(bench), self.sync_company(&symbol), self.read_past_announcements(&symbol, 370));
        let (market, note) = match def_for(bench) {
            Some(def) => self.update_market(def).await,
            None => (None, None),
        };
        // From the same market when it is a member, so every change starts from the same day.
        let member = market.as_ref().and_then(|s| s.members.iter().find(|m| m.q.symbol == symbol).cloned());
        let share = match member {
            Some(m) => m,
            None => self.one_share(&symbol).await?,
        };
        let q = &share.q;
        let (closes, index_closes) = (self.daily_closes(&symbol, 400), self.daily_closes(bench, 400));
        let b = beta(&closes, &index_closes);
        let index_change = market.as_ref().and_then(|s| change_of(&s.index, p));
        let (sector_change, sector_count) = match (&market, &q.sector) {
            (Some(s), Some(sec)) => sector_without(s, &symbol, &q.name, sec, p),
            _ => (None, 0),
        };
        let change = change_of(&share, p);
        let parts = change.zip(index_change).map(|(c, i)| split(c, i, sector_change, b.unwrap_or(1.0)));
        let last = q.time.unwrap_or_else(|| Utc::now().timestamp());
        // A day's change is from the last close, which on a Monday was Friday's.
        let from_t = period_starts(last)[p].unwrap_or(last - if date_of(last).weekday() == Weekday::Mon { 3 } else { 1 } * DAY);
        let (from, to) = (date_of(from_t), date_of(last) + Duration::days(1));
        let usual = usual_day(&closes);
        let days = if p == 0 { 1.0 } else { ((last - from_t) as f64 / DAY as f64 * 5.0 / 7.0).max(1.0) };

        let own = self.reasons_for(&symbol).await;
        let country = country_of_symbol(&symbol);
        let within = |r: &Reason| r.date >= from && r.date <= to;
        let mut reasons: Vec<Reason> = own.iter().filter(|r| within(r)).cloned().collect();
        // The economy's big days only say something about a short move.
        if p <= 1 {
            reasons.extend(self.economy_between(from, to).iter().filter(|e| e.country == country && e.impact >= 3 && matches!(e.kind, Kind::Rates | Kind::Data) && (e.actual.is_some() || e.kind == Kind::Rates)).filter_map(event_reason));
        }
        let big = big_moves(&closes, &index_closes, b.unwrap_or(1.0), 12)
            .into_iter()
            .map(|m| {
                // From the trading day before (results after its close move this day) to the day
                // itself. What came later followed the move.
                let before = closes.iter().rev().find(|c| c.0 < m.day).map_or(m.day - 1, |c| c.0);
                let near = |r: &&Reason| r.kind != "insider" && r.date >= day_date(before) && r.date <= day_date(m.day);
                DayMove { reasons: tidy(own.iter().filter(near).cloned().collect(), 3), m }
            })
            .collect();
        let news_days = ((Utc::now().timestamp() - from_t) / DAY + 1).clamp(1, 90);
        let (mut stories, news_note) = match self.news(&symbol, news_days).await {
            Ok(s) => (s.into_iter().filter(|s| s.at >= from_t - DAY).collect::<Vec<_>>(), None),
            Err(e) => (vec![], Some(e)),
        };
        stories.sort_by_key(|s| std::cmp::Reverse((s.market_moving, s.articles)));
        stories.truncate(10);
        Ok(WhyView {
            name: q.name.clone(),
            period: PERIODS[p].into(),
            price: q.price,
            currency: q.currency.clone(),
            market: label_for(bench).unwrap_or(bench).into(),
            sector: q.sector.clone(),
            index_change,
            sector_change,
            sector_count,
            beta: b,
            parts,
            times: change.zip(usual).map(|(c, u)| c.abs() / (u * days.sqrt())),
            usual_day: usual,
            // Part of a day against a whole one says nothing.
            volume_x: q.volume.zip(q.avg_volume).filter(|_| p == 0 && !is_open(&exchange_of(&symbol), Utc::now())).map(|(v, a)| v / a),
            from,
            reasons: tidy(reasons, 14),
            stories,
            news_note,
            big,
            note,
            symbol,
        })
    }

    /// A company beside its closest rivals, listed and private.
    pub async fn peers(&self, typed: &str) -> Result<PeersView> {
        let symbol = self.company_only(typed)?;
        self.sync_usd().await;
        let (all, waiting, _) = self.every_company();
        let base = match all.iter().find(|f| f.symbol == symbol) {
            Some(f) => f.clone(),
            None => facts(&self.one_share(&symbol).await?, &self.usd_rates(), Utc::now().timestamp()),
        };
        let (near, shared) = nearest(&base, all);
        let session = self.yahoo_session().await;
        let profiles: Vec<(String, Option<Profile>)> = stream::iter(std::iter::once(&base).chain(&near).map(|f| f.symbol.clone()).collect::<Vec<_>>())
            .map(|s| {
                let session = session.clone();
                async move {
                    let sym = s.clone();
                    let (p, _, _) = self.saved_or_fetch::<Profile, _, _>(&format!("profile2:{s}"), false, || async move { Some(session?.profile(&sym).await.map_err(|e| e.to_string())) }).await;
                    (s, p)
                }
            })
            .buffer_unordered(4)
            .collect()
            .await;
        let of = |s: &str| profiles.iter().find(|p| p.0 == s).and_then(|p| p.1.as_ref());
        let mut private: Vec<crate::markets::PrivateRow> = self.private_market("1Y").await.companies.into_iter().filter(|c| private_kin(base.industry.as_deref().unwrap_or(""), &base.sector, &c.business)).collect();
        private.sort_by(|a, b| b.valuation.unwrap_or(0.0).total_cmp(&a.valuation.unwrap_or(0.0)));
        private.truncate(8);
        Ok(PeersView { base: peer(base.clone(), of(&symbol)), peers: near.into_iter().map(|f| { let p = of(&f.symbol); peer(f, p) }).collect(), shared, private, waiting, symbol })
    }

    /// Insiders and analysts for one company, and the latest across the watchlists.
    pub async fn people_view(&self, typed: &str) -> Result<PeopleView> {
        let symbol = resolve(typed);
        let company = has_company_dates(&symbol);
        let (people, fetched_at, note) = if company { self.people_of(&symbol).await } else { (People::default(), None, Some("Pick a company to see its insiders and analysts.".into())) };
        let now = Utc::now().timestamp();
        let sum = |kind: &str| people.trades.iter().filter(|t| t.kind == kind && now - t.at < 183 * DAY).fold((0, 0.0), |(n, v), t| (n + 1, v + t.value.unwrap_or(0.0)));
        let quote = if company { self.one_share(&symbol).await.ok().map(|m| m.q) } else { None };
        let name_of = |s: &str| self.store().quote(s).ok().flatten().and_then(|q| q.name).unwrap_or_else(|| s.to_string());
        let watched: Vec<String> = self.store().watched_symbols().unwrap_or_default().into_iter().filter(|s| has_company_dates(s)).collect();
        let mut feed = Vec::new();
        let mut read = 0;
        for s in &watched {
            let Some(p) = self.saved_people(s) else { continue };
            read += 1;
            let name = name_of(s);
            feed.extend(p.trades.iter().filter(|t| now - t.at < 90 * DAY && trade_reason(t).is_some()).map(|t| FeedRow { symbol: s.clone(), name: name.clone(), trade: Some(t.clone()), rating: None, at: t.at }));
            feed.extend(p.ratings.iter().filter(|r| now - r.at < 60 * DAY && r.action != "same").map(|r| FeedRow { symbol: s.clone(), name: name.clone(), trade: None, rating: Some(r.clone()), at: r.at }));
        }
        feed.sort_by_key(|f| std::cmp::Reverse(f.at));
        feed.truncate(200);
        Ok(PeopleView {
            name: quote.as_ref().map(|q| q.name.clone()).unwrap_or_else(|| name_of(&symbol)),
            bought: sum("buy"),
            sold: sum("sell"),
            price: quote.as_ref().and_then(|q| q.price),
            currency: quote.and_then(|q| q.currency),
            people,
            fetched_at,
            note,
            feed,
            read,
            watched: watched.len(),
            symbol,
        })
    }

    /// How far a share moved on each of its last results: from the close before to the close
    /// after.
    fn results_moves(&self, symbol: &str, most: usize) -> Vec<PastResults> {
        let bars = self.store().bars(symbol, "1d", Some(Utc::now().timestamp() - 5 * 365 * DAY)).unwrap_or_default();
        let mut events: Vec<Event> = self.store().events_for(symbol).unwrap_or_default().into_iter().filter(|e| e.kind == Kind::Results && e.actual.is_some()).collect();
        events.sort_by_key(|e| std::cmp::Reverse(e.date));
        // Two feeds can date the same results a day apart.
        events.dedup_by(|a, b| (b.date - a.date).num_days().abs() <= 5);
        events
            .iter()
            .filter_map(|e| {
                let at = e.at.unwrap_or_else(|| day_num(&e.date.to_string()).unwrap_or(0) * DAY);
                let i = start_index(&bars, Start::Before(at))?;
                let (a, b) = (bars.get(i)?, bars.get(i + 1)?);
                (a.c > 0.0).then(|| PastResults { date: e.date, change: b.c / a.c - 1.0, detail: format!("{}{}", e.actual.clone().unwrap_or_default(), e.forecast.as_ref().map(|f| format!(", expected {f}")).unwrap_or_default()) })
            })
            .take(most)
            .collect()
    }

    async fn option_points(&self, symbol: &str) -> std::result::Result<SavedOptions, String> {
        let session = self.yahoo_session().await.ok_or("Yahoo didn't answer. Try again in a minute.")?;
        let now = Utc::now().timestamp();
        let first = session.chain(symbol, None).await.map_err(|e| e.to_string())?;
        let price = first.price.ok_or("Yahoo has no price for this share")?;
        let want = wanted(&first.expiries, first.results_at, now);
        let chains: Vec<_> = stream::iter(want).map(|e| { let session = session.clone(); async move { session.chain(symbol, Some(e)).await } }).buffered(3).collect().await;
        let chains: Vec<_> = chains.into_iter().flatten().collect();
        let days = |expiry: i64| (expiry - now) as f64 / DAY as f64;
        let points = chains.iter().filter_map(|c| Some(Point { expiry: c.expiry, days: days(c.expiry), size: expected_move(price, &c.calls, &c.puts)? })).collect();
        let mut sides = Sides::default();
        chains.iter().for_each(|c| sides.add(&c.calls, &c.puts));
        // About a month ahead: nearer ones cost next to nothing this far from the price.
        let guard = chains.iter().filter(|c| days(c.expiry) >= 20.0).find_map(|c| guard(price, days(c.expiry), &c.calls, &c.puts));
        Ok(SavedOptions { price, results_at: first.results_at.filter(|r| *r > now), points, sides, guard })
    }

    /// How far option prices say a share could move, by date and on its next results.
    pub async fn expected_moves(&self, typed: &str) -> Result<MoveView> {
        let symbol = self.company_only(typed)?;
        let _ = tokio::join!(self.ensure_daily(&symbol), self.sync_company(&symbol));
        let past = self.results_moves(&symbol, 12);
        let q = self.one_share(&symbol).await?.q;
        let mut v = MoveView {
            name: q.name,
            currency: q.currency,
            price: q.price,
            past_average: (!past.is_empty()).then(|| past.iter().map(|p| p.change.abs()).sum::<f64>() / past.len() as f64),
            past,
            usual_day: usual_day(&self.daily_closes(&symbol, 400)),
            ..Default::default()
        };
        let (now, key) = (Utc::now().timestamp(), format!("options:{symbol}"));
        let saved = self.store().blob(&key).ok().flatten().filter(|(at, _)| now - at < OPTIONS_KEEP).and_then(|(at, j)| Some((at, serde_json::from_str::<SavedOptions>(&j).ok()?)));
        let got = match saved {
            Some(s) => Ok(s),
            None if symbol.contains('.') => Err(format!("Yahoo has option prices for US shares only, so there is no expected move here{}", if v.past.is_empty() { ", and it has no past results dates for this share either." } else { ". Its past moves on results still help." })),
            None => self.option_points(&symbol).await.map(|s| {
                if let (false, Ok(j)) = (s.points.is_empty(), serde_json::to_string(&s)) {
                    let _ = self.store().put_blob(&key, now, &j);
                }
                (now, s)
            }),
        };
        match got {
            Ok((at, s)) => {
                if s.points.is_empty() {
                    v.note = Some("No usable option prices for this share.".into());
                }
                v.price = Some(s.price);
                v.results_at = s.results_at;
                if let Some(r) = s.results_at {
                    let last = |p: Option<&Point>| p.map(|p| (p.size, p.days));
                    v.results_move = last(s.points.iter().find(|p| p.expiry > r)).map(|after| results_move(last(s.points.iter().rfind(|p| p.expiry <= r)), after));
                }
                v.points = s.points;
                (v.puts_open, v.puts_traded, v.guard) = (s.sides.open(), s.sides.traded(), s.guard);
                v.fetched_at = Some(at);
            }
            Err(e) => v.note = Some(e),
        }
        v.symbol = symbol;
        Ok(v)
    }

    /// The next results date among a company's saved dates.
    pub(crate) fn next_results(&self, symbol: &str) -> Option<Event> {
        let today = nz_date(Utc::now().timestamp());
        self.store().events_for(symbol).ok()?.into_iter().filter(|e| e.kind == Kind::Results && e.actual.is_none() && e.date >= today).min_by_key(|e| e.date)
    }

    /// New insider buying and rating changes among `shares` since `since`, in words, as chosen.
    pub(crate) fn people_news(&self, since: i64, shares: &BTreeSet<String>, p: &Prefs) -> Vec<(String, Reason)> {
        let mut out = Vec::new();
        for s in shares {
            let Some(x) = self.saved_people(s) else { continue };
            // Selling happens for many reasons; buying usually for one.
            if p.on("insider") {
                out.extend(x.trades.iter().filter(|t| t.at >= since && t.kind == "buy").filter_map(|t| trade_worth(t, p.insider_min)).map(|r| (s.clone(), r)));
            }
            if p.on("rating") {
                let wanted = |a: &str| ["up", "down"].contains(&a) && (p.ratings == "both" || p.ratings == a);
                out.extend(x.ratings.iter().filter(|r| r.at >= since && wanted(&r.action)).filter_map(rating_reason).map(|r| (s.clone(), r)));
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Made-up companies, people and figures.
    fn f(symbol: &str, industry: &str, sector: &str, value: f64) -> Facts {
        Facts { symbol: symbol.into(), name: format!("Example {symbol}"), industry: Some(industry.into()), sector: sector.into(), value_usd: Some(value), currency: Some("USD".into()), ..Default::default() }
    }

    #[test]
    fn peers_are_near_in_industry_and_size() {
        let base = f("ZZA", "Widgets", "Industrials", 100.0);
        let mut all: Vec<Facts> = [("ZZB", 90.0), ("ZZC", 10.0), ("ZZD", 5000.0), ("ZZE", 150.0)].iter().map(|(s, v)| f(s, "Widgets", "Industrials", *v)).collect();
        all.push(f("ZZF", "Bridges", "Industrials", 100.0));
        all.push(base.clone());
        let (p, shared) = nearest(&base, all.clone());
        assert_eq!(shared, "Widgets");
        assert_eq!(p.iter().map(|x| x.symbol.as_str()).collect::<Vec<_>>(), ["ZZB", "ZZE", "ZZC", "ZZD"]);
        // Too few in the industry: the whole sector.
        all.retain(|x| x.symbol != "ZZD");
        let (p, shared) = nearest(&base, all);
        assert_eq!((shared.as_str(), p[0].symbol.as_str()), ("Industrials", "ZZF"));
    }

    #[test]
    fn reasons_read_plainly() {
        let mut e = Event::new(NaiveDate::from_ymd_opt(2031, 5, 5).unwrap(), "US", "Results", Kind::Results, 3, "yahoo");
        assert_eq!(event_reason(&e), None);
        e.actual = Some("EPS 1.2 (+9%)".into());
        e.forecast = Some("EPS 1.1".into());
        assert_eq!(event_reason(&e).unwrap().text, "Results: EPS 1.2 (+9%), expected EPS 1.1");
        let mut r = RatingChange { firm: "Example Bank".into(), action: "same".into(), to: "Hold".into(), target: Some(10.0), target_before: Some(9.9), ..Default::default() };
        assert_eq!(rating_reason(&r), None);
        r.action = "up".into();
        assert_eq!(rating_reason(&r).unwrap().text, "Example Bank raised to Hold, target up from 9.9 to 10");
        let t = InsiderTrade { who: "Ann Example".into(), role: "Director".into(), kind: "buy".into(), value: Some(2.5e6), ..Default::default() };
        assert_eq!(trade_reason(&t).unwrap().text, "Ann Example (director) bought 2.5M worth");
        assert_eq!(trade_reason(&InsiderTrade { value: Some(500.0), ..t }), None);
        let list = tidy(vec![Reason { date: e.date, kind: "insider", text: "a".into() }, event_reason(&e).unwrap(), event_reason(&e).unwrap()], 5);
        assert_eq!(list.iter().map(|r| r.kind).collect::<Vec<_>>(), ["results", "insider"]);
    }

    #[test]
    fn expiries_sit_either_side_of_results() {
        let d = |n: i64| n * DAY;
        let all: Vec<i64> = [1, 3, 5, 8, 15, 22, 29, 36, 64, 92, 200].map(d).to_vec();
        let w = wanted(&all, Some(d(25)), 0);
        assert!(w.contains(&d(22)) && w.contains(&d(29)));
        assert_eq!(&w[..3], &[d(1), d(3), d(5)]);
        assert!(w.contains(&d(200)) && !w.contains(&d(8)));
        assert!(wanted(&[], None, 0).is_empty());
    }

    #[test]
    fn private_companies_match_the_line_of_business() {
        assert!(private_kin("Semiconductors", "Technology", "Hardware"));
        assert!(!private_kin("Semiconductors", "Technology", "Software"));
        assert!(private_kin("Banks - Regional", "Financial Services", "Payments"));
    }
}

//! The My shares page (MINE): what your own holdings are worth, what drove their gains over a
//! period, how they did against the market, how much sits in one place, and what happened to the
//! companies. Holdings are kept only in this PC's database: Yahoo is asked for prices by ticker
//! and never told how many you have.

use crate::calendar::has_company_dates;
use crate::defaults::{benchmark_for, label_for};
use crate::dig::{sector_without, tidy, Reason};
use crate::markets::{change_of, def_for, Saved, Share, STARTS_KEEP};
use crate::models::day_of;
use crate::Service;
use anyhow::{anyhow, Result};
use chrono::{DateTime, Datelike, Duration, NaiveDate, Utc, Weekday};
use futures::stream::{self, StreamExt};
use mm_core::calendar::{nz_date, Kind};
use mm_core::hours::day_start;
use mm_core::highlights::called;
use mm_core::holdings::{causes, mix, path, together, unit, Causes, Closes, Held, Item, Leg, Mix, Row, HOME};
use mm_core::market::{period_index, period_starts, start_closes, PERIODS};
use mm_core::moves::beta;
use mm_core::symbols::is_valid_symbol;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeSet, HashMap};

const DAY: i64 = 86_400;
/// Where the holdings are kept, and their latest prices.
const KEY: &str = "holdings";
pub(crate) const PRICES: &str = "holdings:prices";
/// Prices are asked for again after this long.
const QUOTES_KEEP: i64 = 60;
/// Enough for a year and the days before it.
const LEG_DAYS: i64 = 800;
const SP500: &str = "^GSPC";
pub(crate) const NZX50: &str = "^NZ50";
/// Downloads at once.
pub(crate) const PARALLEL: usize = 4;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub(crate) struct Prices {
    pub(crate) at: i64,
    starts_at: i64,
    shares: Vec<Share>,
}

impl Prices {
    pub(crate) fn get(&self, symbol: &str) -> Option<&Share> {
        self.shares.iter().find(|s| s.q.symbol == symbol && s.q.price.is_some())
    }
}

/// One share you hold.
#[derive(Debug, Clone, Serialize)]
pub struct Line {
    pub symbol: String,
    pub name: String,
    pub sector: String,
    pub fund: bool,
    pub units: f64,
    pub price: Option<f64>,
    pub currency: Option<String>,
    /// Over the period, in its own currency.
    pub change: Option<f64>,
    /// In NZ dollars. The pasted value when there is no price.
    pub value: Option<f64>,
    pub live: bool,
    pub cost: Option<f64>,
    pub causes: Option<Causes>,
    /// The index it is compared with, and how closely it follows it.
    pub market: String,
    pub beta: Option<f64>,
}

/// The last day of everything held together, in percent.
pub(crate) struct MyDay {
    /// When the latest price is from.
    pub at: i64,
    /// Counted in NZ dollars, like the S&P 500's.
    pub change: f64,
    pub sp500: Option<f64>,
    /// The share that did the most of it, with its own change.
    pub most: Option<(String, f64)>,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct Track {
    /// Day number, then changes since the start.
    pub mine: Vec<(i64, f64)>,
    pub sp500: Vec<(i64, f64)>,
    pub nzx50: Vec<(i64, f64)>,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct SharesView {
    /// When the holdings were pasted; None when there are none.
    pub saved_at: Option<i64>,
    /// As pasted, to look over and change.
    pub rows: Vec<Row>,
    pub period: String,
    pub lines: Vec<Line>,
    pub value: f64,
    /// Shares with a price at both ends of the period, added together.
    pub total: Causes,
    /// Shares whose cost is known: their value and cost.
    pub costed: (f64, f64),
    /// Over the period, in NZ dollars.
    pub sp500: Option<f64>,
    pub nzx50: Option<f64>,
    /// Of these shares, and of everything in the table.
    pub mix: Mix,
    pub mix_all: Mix,
    pub limit_company: f64,
    pub limit_group: f64,
    pub track: Track,
    /// Shares left out of the period: no price that far back.
    pub left_out: Vec<String>,
    pub prices_at: Option<i64>,
    pub note: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Happened {
    pub symbol: String,
    #[serde(flatten)]
    pub what: Reason,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct SharesEvents {
    pub past: Vec<Happened>,
    pub next: Vec<Happened>,
}

pub(crate) fn fx_symbol(currency: &str) -> Option<String> {
    let code = unit(currency).0;
    (code != HOME).then(|| format!("{code}{HOME}=X"))
}

/// A share's price at the start of a period.
fn start_of(s: &Share, p: usize) -> Option<f64> {
    if p == 0 { s.q.prev_close } else { s.starts[p] }.filter(|x| *x > 0.0)
}

/// NZ dollars for one of a currency's units: at the period's start, and now.
fn rates(prices: &Prices, currency: &str, p: usize) -> (Option<f64>, Option<f64>) {
    let per = unit(currency).1;
    match fx_symbol(currency) {
        None => (Some(1.0 / per), Some(1.0 / per)),
        Some(s) => {
            let f = prices.get(&s);
            (f.and_then(|f| start_of(f, p)).map(|x| x / per), f.and_then(|f| f.q.price).map(|x| x / per))
        }
    }
}

/// An index's change over a period in NZ dollars.
fn index_home(prices: &Prices, symbol: &str, currency: &str, p: usize) -> Option<f64> {
    let (then, now) = rates(prices, currency, p);
    Some((1.0 + change_of(prices.get(symbol)?, p)?) * now? / then? - 1.0)
}

/// One holding with everything known about it over a period.
fn line(h: &Held, prices: &Prices, markets: &HashMap<&str, Saved>, beta: Option<f64>, p: usize) -> Line {
    let bench = benchmark_for(&h.ticker);
    let share = prices.get(&h.ticker);
    let q = share.map(|s| &s.q);
    let currency = q.and_then(|q| q.currency.clone());
    let price = q.and_then(|q| q.price);
    let (fx0, fx1) = currency.as_deref().map_or((None, None), |c| rates(prices, c, p));
    let now = price.zip(fx1);
    let index = prices.get(bench).and_then(|s| change_of(s, p));
    let yahoo_sector = q.and_then(|q| q.sector.clone());
    let sector_change = markets.get(bench).zip(yahoo_sector.as_ref()).filter(|_| !h.fund).and_then(|(m, sec)| sector_without(m, &h.ticker, q.map_or("", |q| &q.name), sec, p).0);
    let causes = share.and_then(|s| start_of(s, p)).zip(fx0).zip(now).map(|(then, now)| causes(h.units, then, now, index, sector_change, beta.unwrap_or(1.0)));
    Line {
        symbol: h.ticker.clone(),
        name: q.map(|q| q.name.clone()).filter(|n| !n.is_empty() && *n != h.ticker).unwrap_or_else(|| h.name.clone()),
        sector: if h.sector.is_empty() { yahoo_sector.unwrap_or_default() } else { h.sector.clone() },
        fund: h.fund,
        units: h.units,
        price,
        change: share.and_then(|s| change_of(s, p)),
        value: now.map(|(a, b)| h.units * a * b).or(h.value),
        live: now.is_some(),
        cost: h.cost,
        causes,
        currency,
        market: label_for(bench).unwrap_or(bench).into(),
        beta,
    }
}

/// What the mix is worked out from. A share's value is split over the places it is held by units.
fn items(rows: &[Row], lines: &[Line], everything: bool) -> Vec<Item> {
    rows.iter()
        .filter_map(|r| {
            let Some(l) = lines.iter().find(|l| r.live() && l.symbol == r.ticker) else {
                return everything.then(|| Item { value: r.value.unwrap_or(0.0), platform: r.platform.clone(), company: None, sector: r.sector.clone(), currency: r.currency.clone() });
            };
            Some(Item {
                value: l.value? * r.units? / l.units,
                platform: r.platform.clone(),
                company: (!r.fund).then(|| l.name.clone()),
                sector: l.sector.clone(),
                currency: l.currency.as_deref().map_or(r.currency.as_str(), |c| unit(c).0).to_string(),
            })
        })
        .filter(|i| i.value != 0.0)
        .collect()
}

/// The day a period is measured from.
fn first_day(last: i64, p: usize) -> i64 {
    let monday = DateTime::from_timestamp(last, 0).is_some_and(|d| d.weekday() == Weekday::Mon);
    period_starts(last)[p].unwrap_or(last - if monday { 3 } else { 1 } * DAY)
}

impl Service {
    /// Saves holdings in place of any before; an empty list deletes them.
    pub fn save_holdings(&self, mut rows: Vec<Row>) -> Result<()> {
        for r in &mut rows {
            r.ticker = r.ticker.trim().to_string();
            if !r.ticker.is_empty() && !is_valid_symbol(&r.ticker) {
                return Err(anyhow!("{} doesn't look like a ticker", r.ticker));
            }
        }
        let mut s = self.store();
        s.delete_blob(PRICES)?;
        if rows.is_empty() {
            return s.delete_blob(KEY);
        }
        s.put_blob(KEY, Utc::now().timestamp(), &serde_json::to_string(&rows)?)
    }

    pub(crate) fn holdings(&self) -> Option<(i64, Vec<Row>)> {
        let (at, j) = self.store().blob(KEY).ok().flatten()?;
        Some((at, serde_json::from_str(&j).ok()?))
    }

    /// Tickers of the shares held.
    pub(crate) fn held_symbols(&self) -> Vec<String> {
        self.holdings().map(|(_, r)| r.into_iter().map(|r| r.ticker).filter(|t| !t.is_empty()).collect()).unwrap_or_default()
    }

    /// A limit from Settings, in percent there and as a fraction here.
    fn limit(&self, key: &str, default: f64) -> f64 {
        self.store().setting(key).ok().flatten().and_then(|v| v.trim().parse::<f64>().ok()).filter(|x| *x > 0.0 && *x <= 100.0).unwrap_or(default) / 100.0
    }

    /// Prices now and at the start of each period, for shares, their indexes and currencies.
    pub(crate) async fn holding_prices(&self, held: &[Held]) -> (Prices, Option<String>) {
        let _one = self.holdings_lock.lock().await;
        let now = Utc::now().timestamp();
        let mut saved: Prices = self.store().blob(PRICES).ok().flatten().and_then(|(_, j)| serde_json::from_str(&j).ok()).unwrap_or_default();
        if now - saved.at < QUOTES_KEEP {
            return (saved, None);
        }
        match self.fetch_prices(held, &saved, now).await {
            Ok(p) => {
                if let Ok(j) = serde_json::to_string(&p) {
                    let _ = self.store().put_blob(PRICES, now, &j);
                }
                saved = p;
                (saved, None)
            }
            Err(e) => (saved, Some(format!("Prices couldn't be updated: {e}"))),
        }
    }

    async fn fetch_prices(&self, held: &[Held], old: &Prices, now: i64) -> Result<Prices> {
        let session = self.yahoo_session().await.ok_or_else(|| anyhow!("Yahoo didn't answer"))?;
        let mut want: BTreeSet<String> = [SP500, NZX50, "USDNZD=X"].map(String::from).into();
        want.extend(held.iter().flat_map(|h| [h.ticker.clone(), benchmark_for(&h.ticker).to_string()]));
        // Shares since sold too: what they are quoted in is needed for their past.
        want.extend(self.trades().into_iter().map(|t| t.ticker));
        let list: Vec<String> = want.into_iter().collect();
        let mut quotes = match session.share_quotes(&list).await {
            Ok(q) => q,
            Err(e) => {
                // A stale sign-in: a new one is made next time.
                *self.session.lock().unwrap_or_else(|e| e.into_inner()) = None;
                return Err(e.into());
            }
        };
        if quotes.is_empty() {
            return Err(anyhow!("Yahoo sent no prices"));
        }
        // Which currencies are needed is known only once the shares' quotes are in.
        let fx: BTreeSet<String> = quotes.iter().filter(|q| !q.symbol.contains('=')).filter_map(|q| fx_symbol(q.currency.as_deref()?)).filter(|s| !list.contains(s)).collect();
        if !fx.is_empty() {
            quotes.extend(session.share_quotes(&fx.into_iter().collect::<Vec<_>>()).await?);
        }
        let symbols: Vec<String> = quotes.iter().map(|q| q.symbol.clone()).collect();
        // The start of each period moves once a trading day.
        let same_day = quotes.iter().all(|q| old.get(&q.symbol).is_some_and(|o| o.q.time.zip(q.time).is_some_and(|(a, b)| a / DAY == b / DAY)));
        let keep = same_day && now - old.starts_at < STARTS_KEEP;
        let (daily, weekly) = if keep { Default::default() } else { self.closes(&symbols).await? };
        let shares = quotes
            .into_iter()
            .map(|q| {
                let starts = if keep {
                    old.get(&q.symbol).map(|o| o.starts).unwrap_or_default()
                } else {
                    let get = |c: &mm_sources::markets::Closes| c.get(&q.symbol).cloned().unwrap_or_default();
                    let (mut a, b) = (get(&daily), get(&weekly));
                    // Yahoo has almost no daily closes for some indexes; the app's own history does.
                    if a.len() < 30 && q.symbol.starts_with('^') {
                        a = self.daily_closes(&q.symbol, 2_000).into_iter().map(|(day, c)| (day * DAY, c)).collect();
                    }
                    start_closes(q.time.unwrap_or(now), &a, &b)
                };
                Share { q, starts }
            })
            .collect();
        Ok(Prices { at: now, starts_at: if keep { old.starts_at } else { now }, shares })
    }

    /// Daily closes of the last `days` days, ending with the latest price.
    pub(crate) fn closes_to_now(&self, prices: &Prices, symbol: &str, days: i64) -> Closes {
        let mut c = self.daily_closes(symbol, days);
        if let Some((day, p)) = prices.get(symbol).and_then(|s| Some((day_of(day_start(symbol, s.q.time?)), s.q.price?))) {
            c.retain(|x| x.0 < day);
            c.push((day, p));
        }
        c
    }

    fn leg(&self, prices: &Prices, symbol: &str, units: f64) -> Option<Leg> {
        let currency = prices.get(symbol)?.q.currency.clone().unwrap_or_default();
        Some(Leg { units: units / unit(&currency).1, closes: self.closes_to_now(prices, symbol, LEG_DAYS), fx: fx_symbol(&currency).map(|f| self.closes_to_now(prices, &f, LEG_DAYS)) })
    }

    pub async fn my_shares(&self, period: &str) -> Result<SharesView> {
        // Longer than a year says little about shares that may not have been held then.
        let p = period_index(period).min(period_index("1Y"));
        let (limit_company, limit_group) = (self.limit("limit_company", 10.0), self.limit("limit_group", 25.0));
        let mut v = SharesView { period: PERIODS[p].into(), limit_company, limit_group, ..Default::default() };
        let Some((at, rows)) = self.holdings() else { return Ok(v) };
        v.saved_at = Some(at);
        let held = together(&rows);
        if held.is_empty() {
            v.mix_all = mix(&items(&rows, &[], true), limit_company, limit_group);
            v.rows = rows;
            return Ok(v);
        }
        let (prices, note) = self.holding_prices(&held).await;
        let benches: BTreeSet<&str> = held.iter().map(|h| benchmark_for(&h.ticker)).collect();
        // Sector moves need the whole market; the first time it downloads.
        let mut markets: HashMap<&str, Saved> = HashMap::new();
        for b in held.iter().filter(|h| !h.fund).map(|h| benchmark_for(&h.ticker)).collect::<BTreeSet<_>>() {
            if let Some(m) = match def_for(b) { Some(def) => self.update_market(def).await.0, None => None } {
                markets.insert(b, m);
            }
        }
        let known: Vec<String> = prices.shares.iter().filter(|s| s.q.price.is_some()).map(|s| s.q.symbol.clone()).collect();
        stream::iter(known).map(|s| async move { self.ensure_daily(&s).await.is_ok() }).buffer_unordered(PARALLEL).collect::<Vec<_>>().await;
        let index_closes: HashMap<&str, Closes> = benches.iter().map(|b| (*b, self.daily_closes(b, 400))).collect();
        v.lines = held.iter().map(|h| line(h, &prices, &markets, beta(&self.daily_closes(&h.ticker, 400), &index_closes[benchmark_for(&h.ticker)]), p)).collect();
        v.lines.sort_by(|a, b| b.value.unwrap_or(0.0).total_cmp(&a.value.unwrap_or(0.0)));
        v.value = v.lines.iter().filter_map(|l| l.value).sum();
        v.total = v.lines.iter().filter_map(|l| l.causes).sum();
        v.costed = v.lines.iter().filter_map(|l| l.value.zip(l.cost)).fold((0.0, 0.0), |a, b| (a.0 + b.0, a.1 + b.1));
        v.left_out = v.lines.iter().filter(|l| l.causes.is_none()).map(|l| l.symbol.clone()).collect();
        (v.sp500, v.nzx50) = (index_home(&prices, SP500, "USD", p), index_home(&prices, NZX50, HOME, p));
        v.mix = mix(&items(&rows, &v.lines, false), limit_company, limit_group);
        v.mix_all = mix(&items(&rows, &v.lines, true), limit_company, limit_group);
        if p > 0 {
            let last = prices.shares.iter().filter_map(|s| s.q.time).max().unwrap_or(at);
            let start = first_day(last, p) / DAY;
            let legs: Vec<Leg> = v.lines.iter().filter(|l| l.causes.is_some()).filter_map(|l| self.leg(&prices, &l.symbol, l.units)).collect();
            let one = |s: &str| self.leg(&prices, s, 1.0).map(|l| path(&[l], start, last / DAY)).unwrap_or_default();
            v.track = Track { mine: path(&legs, start, last / DAY), sp500: one(SP500), nzx50: one(NZX50) };
        }
        v.prices_at = Some(prices.at).filter(|t| *t > 0);
        v.note = note;
        v.rows = rows;
        Ok(v)
    }

    pub(crate) fn my_day(&self, prices: &Prices) -> Option<MyDay> {
        let held = together(&self.holdings()?.1);
        let lines: Vec<Line> = held.iter().map(|h| line(h, prices, &HashMap::new(), None, 0)).collect();
        let total: Causes = lines.iter().filter_map(|l| l.causes).sum();
        if total.before <= 0.0 {
            return None;
        }
        let most = lines.iter().filter_map(|l| Some((l, l.causes?.add * total.add.signum()))).max_by(|a, b| a.1.total_cmp(&b.1)).and_then(|(l, _)| Some((called(&l.name), l.change? * 100.0)));
        Some(MyDay {
            at: held.iter().filter_map(|h| prices.get(&h.ticker)?.q.time).max()?,
            change: total.add / total.before * 100.0,
            most: most.filter(|_| lines.len() > 1),
            sp500: index_home(prices, SP500, "USD", 0).map(|x| x * 100.0),
        })
    }

    /// How the shares held are spread, and the limits for one company and for a group.
    pub(crate) fn my_mix(&self, prices: &Prices) -> (Mix, f64, f64) {
        let (company, group) = (self.limit("limit_company", 10.0), self.limit("limit_group", 25.0));
        let rows = self.holdings().map(|h| h.1).unwrap_or_default();
        let lines: Vec<Line> = together(&rows).iter().map(|h| line(h, prices, &HashMap::new(), None, 0)).collect();
        (mix(&items(&rows, &lines, false), company, group), company, group)
    }

    /// What happened to the companies held over a period, newest first, and what is coming up in
    /// the next three months.
    pub async fn my_shares_events(&self, period: &str) -> SharesEvents {
        let Some((_, rows)) = self.holdings() else { return SharesEvents::default() };
        let held: Vec<Held> = together(&rows).into_iter().filter(|h| has_company_dates(&h.ticker)).collect();
        let now = Utc::now().timestamp();
        let from: NaiveDate = nz_date(first_day(now, period_index(period).min(period_index("1Y"))));
        let today = nz_date(now);
        let got: Vec<SharesEvents> = stream::iter(held)
            .map(|h| async move {
                self.sync_company(&h.ticker).await;
                let past = self.reasons_for(&h.ticker).await.into_iter().filter(|r| r.date >= from && r.date <= today).collect();
                let next = self.store().events_for(&h.ticker).unwrap_or_default().into_iter().filter(|e| e.date >= today && e.date <= today + Duration::days(92) && e.actual.is_none()).filter_map(|e| {
                    let kind = match e.kind { Kind::Results => "results", Kind::Dividend => "dividend", _ => return None };
                    Some(Reason { date: e.date, kind, text: format!("{}{}", e.title, if e.confirmed || e.title.contains("expected") { "" } else { " (date not confirmed)" }) })
                });
                // Two feeds can date the same results a day apart.
                let mut next: Vec<Reason> = next.collect();
                next.sort_by(|a, b| a.kind.cmp(b.kind).then(a.date.cmp(&b.date)));
                next.dedup_by(|b, a| a.kind == b.kind && (b.date - a.date).num_days() <= 5);
                let with = |r: Reason| Happened { symbol: h.ticker.clone(), what: r };
                SharesEvents { next: next.into_iter().map(with).collect(), past: tidy(past, 5).into_iter().map(with).collect() }
            })
            .buffer_unordered(PARALLEL)
            .collect()
            .await;
        let mut out = SharesEvents::default();
        for g in got {
            out.past.extend(g.past);
            out.next.extend(g.next);
        }
        out.past.sort_by(|a, b| b.what.date.cmp(&a.what.date).then(a.symbol.cmp(&b.symbol)));
        out.next.sort_by(|a, b| a.what.date.cmp(&b.what.date).then(a.symbol.cmp(&b.symbol)));
        out.past.truncate(60);
        out.next.truncate(20);
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mm_sources::markets::ShareQuote;

    fn share(symbol: &str, currency: &str, price: f64, start: f64) -> Share {
        Share { q: ShareQuote { symbol: symbol.into(), name: format!("{symbol} Ltd"), currency: Some(currency.into()), price: Some(price), prev_close: Some(price / 1.01), ..Default::default() }, starts: [Some(start); 9] }
    }

    fn row(platform: &str, ticker: &str, units: Option<f64>, value: f64) -> Row {
        Row { platform: platform.into(), name: "Demo".into(), ticker: ticker.into(), units, value: Some(value), currency: "USD".into(), ..Default::default() }
    }

    fn near(a: f64, b: f64) {
        assert!((a - b).abs() < 1e-9, "{a} vs {b}");
    }

    #[test]
    fn a_line_is_in_nz_dollars() {
        let prices = Prices { shares: vec![share("DEMO1", "USD", 110.0, 100.0), share("DEMO2.L", "GBp", 250.0, 200.0), share("USDNZD=X", "NZD", 1.8, 1.6), share("GBPNZD=X", "NZD", 2.2, 2.0), share("^GSPC", "USD", 105.0, 100.0)], ..Default::default() };
        let held = |t: &str| Held { ticker: t.into(), name: "Demo".into(), sector: String::new(), fund: false, units: 10.0, cost: None, value: Some(5.0) };
        let l = line(&held("DEMO1"), &prices, &HashMap::new(), Some(1.0), 2);
        near(l.value.unwrap(), 1980.0);
        let c = l.causes.unwrap();
        near(c.before, 1600.0);
        near(c.market, 80.0);
        near(c.fx, 220.0);
        near(c.market + c.sector + c.own + c.fx, c.add);
        // Pence.
        near(line(&held("DEMO2.L"), &prices, &HashMap::new(), None, 2).value.unwrap(), 55.0);
        // No price: the value that was pasted, and nothing said about the period.
        let l = line(&held("NOPE"), &prices, &HashMap::new(), None, 2);
        assert_eq!((l.value, l.live, l.causes.is_none(), l.name.as_str()), (Some(5.0), false, true, "Demo"));
        near(index_home(&prices, "^GSPC", "USD", 2).unwrap(), 1.05 * 1.8 / 1.6 - 1.0);
    }

    #[test]
    fn the_mix_splits_a_share_over_its_places() {
        let prices = Prices { shares: vec![share("DEMO1", "NZD", 10.0, 10.0)], ..Default::default() };
        let rows = vec![row("Broker A", "DEMO1", Some(30.0), 1.0), row("Broker B", "DEMO1", Some(10.0), 1.0), row("Bank", "", None, 600.0)];
        let lines: Vec<Line> = together(&rows).iter().map(|h| line(h, &prices, &HashMap::new(), None, 2)).collect();
        let shares = mix(&items(&rows, &lines, false), 0.1, 0.25);
        assert_eq!(shares.platform.iter().map(|s| (s.name.as_str(), s.value)).collect::<Vec<_>>(), [("Broker A", 300.0), ("Broker B", 100.0)]);
        // The share trades in NZ dollars whatever the table says.
        assert_eq!(shares.currency[0].name, "NZD");
        let all = mix(&items(&rows, &lines, true), 0.1, 0.25);
        near(all.company[0].share, 0.4);
        assert_eq!(all.platform[0].name, "Bank");
    }

    #[tokio::test]
    async fn holdings_are_saved_and_deleted() {
        let svc = Service::with_store(mm_store::Store::open_in_memory().unwrap(), std::env::temp_dir());
        assert!(svc.my_shares("1M").await.unwrap().saved_at.is_none());
        assert!(svc.save_holdings(vec![row("A", "../x", Some(1.0), 1.0)]).is_err());
        // Nothing to price, so nothing is asked of Yahoo.
        svc.save_holdings(vec![row("Bank", "", None, 600.0)]).unwrap();
        let v = svc.my_shares("5Y").await.unwrap();
        assert_eq!((v.rows.len(), v.period.as_str(), v.mix_all.platform[0].value), (1, "1Y", 600.0));
        assert!((v.limit_company - 0.1).abs() < 1e-9);
        svc.save_holdings(vec![]).unwrap();
        assert!(svc.holdings().is_none());
    }

    /// Against the real Yahoo: `cargo test -p mm-service live_my_shares -- --ignored --nocapture`.
    #[tokio::test]
    #[ignore]
    async fn live_my_shares() {
        let svc = Service::with_store(mm_store::Store::open_in_memory().unwrap(), std::env::temp_dir());
        let t = "Platform\tHolding\tUnits\tCost\tValue\nA\tOne (AAPL)\t2\t500\t1\nA\tTwo (AIR, NZX)\t1000\t\t1\nB\tThree (BHP, ASX)\t10\t600\t1\nB\tFour ETF (VOO)\t1\t\t1\nB\tFive (VOD, LSE)\t100\t\t1\nB\tBad (ZZZZQQ)\t1\t\t7\nC\tCash\t\t\t100";
        svc.save_holdings(mm_core::holdings::parse(t).unwrap().rows).unwrap();
        for p in ["1D", "1M", "1Y"] {
            let t0 = std::time::Instant::now();
            let v = svc.my_shares(p).await.unwrap();
            println!("{p} took {:?} value {:.0} total {:?} sp {:?} nz {:?} left {:?} note {:?}", t0.elapsed(), v.value, v.total, v.sp500, v.nzx50, v.left_out, v.note);
            for l in &v.lines {
                println!("  {:9} {:24} {:22} {:?} {:?} chg {:?} val {:?} beta {:?} {:?}", l.symbol, l.name, l.sector, l.price, l.currency, l.change, l.value, l.beta, l.causes);
            }
            println!("  path n={} last {:?} vs {:?}; sp {:?}; nz {:?}", v.track.mine.len(), v.track.mine.last(), v.total.add / v.total.before, v.track.sp500.last(), v.track.nzx50.last());
            assert!((v.total.market + v.total.sector + v.total.own + v.total.fx - v.total.add).abs() < 0.01);
        }
        let t0 = std::time::Instant::now();
        let e = svc.my_shares_events("6M").await;
        println!("events took {:?}: {} past, next {:?}", t0.elapsed(), e.past.len(), e.next);
        e.past.iter().take(8).for_each(|x| println!("  {} {} {}", x.what.date, x.symbol, x.what.text));
    }
}

//! Alerts beyond the day's move: price levels you set, results due tomorrow, insider buying and
//! rating changes, and a sector pulling away from its market (more in around.rs). Every alert is
//! also kept in a list, so one missed on screen can be read later (page ALERT).

use crate::alerts::{day_words, deliver, fresh, moves, together, trading_day, Alert, Delivery, DockAlert, Prefs, Told};
use crate::calendar::has_company_dates;
use crate::defaults::resolve;
use crate::markets::{analyse, change_of, def_for, OTHER};
use crate::Service;
use anyhow::{anyhow, Result};
use chrono::{Duration, Local, NaiveTime, TimeZone, Utc};
use mm_core::calendar::nz_date;
use mm_core::tape::trading;
use mm_store::Quote;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, HashMap};

const DAY: i64 = 86_400;
const LOG_MOST: usize = 200;
/// Sectors with fewer companies than this swing with one of them.
const MIN_SECTOR: usize = 3;
/// Among the keys told: Congress reports have been looked through before.
const CONGRESS_STARTED: &str = "congress|started";

/// A price level to be told about.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Rule {
    pub id: i64,
    pub symbol: String,
    /// Tell when the price is at or above the level (true) or at or below it.
    pub over: bool,
    pub level: f64,
    pub note: String,
    pub made: i64,
    /// When it went off. It stays quiet after that until it is set again.
    pub fired: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Logged {
    pub at: i64,
    /// One of [`crate::alerts::KINDS`] ("people" in lists from before insiders and ratings were
    /// told apart).
    pub kind: String,
    pub symbol: String,
    pub title: String,
    pub body: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct RuleRow {
    #[serde(flatten)]
    pub rule: Rule,
    pub name: Option<String>,
    pub price: Option<f64>,
    /// How far the price has to go, as a fraction of it.
    pub away: Option<f64>,
}

#[derive(Debug, Clone, Serialize)]
pub struct AlertsView {
    pub rules: Vec<RuleRow>,
    pub log: Vec<Logged>,
    pub prefs: Prefs,
    /// Shares with their own step (0 = muted), with their names.
    pub own: Vec<(String, Option<String>, f64)>,
    /// The watchlists to choose from.
    pub lists: Vec<(i64, String)>,
    pub paused_until: i64,
    /// Quiet hours are on right now.
    pub quiet: bool,
    /// Alerts waiting for a pause or quiet hours to end.
    pub waiting: usize,
}

/// Paused until started again.
pub const PAUSED: i64 = i64::MAX / 2;
/// "Until morning" ends at this hour.
const MORNING: u32 = 8;

/// Reads "NVDA 8%" as a share's own step for move alerts.
fn parse_step(text: &str) -> Option<(String, f64)> {
    let (name, n) = text.trim().strip_suffix('%')?.trim_end().rsplit_once(' ')?;
    let step = n.parse().ok().filter(|x: &f64| x.is_finite() && *x > 0.0)?;
    Some((name.trim().to_uppercase(), step)).filter(|(s, _)| !s.is_empty())
}

/// Reads "NVDA > 200 trim here", "FPH.NZ below 30" or "NVDA 200" (the side then follows from
/// where the price is now).
pub fn parse_rule(text: &str) -> Option<(String, Option<bool>, f64, String)> {
    let spaced = text.replace('>', " > ").replace('<', " < ").replace('=', " ");
    let words: Vec<&str> = spaced.split_whitespace().collect();
    let side = |w: &str| match w.to_lowercase().as_str() {
        ">" | "over" | "above" => Some(true),
        "<" | "under" | "below" => Some(false),
        _ => None,
    };
    // Everything before the side is the name ("S&P 500 > 7000"); without one, the first word.
    let at = words.iter().position(|w| side(w).is_some());
    let name = words.get(..at.unwrap_or(1))?.join(" ").to_uppercase();
    let symbol = Some(name).filter(|n| !n.is_empty())?;
    let over = at.and_then(|i| side(words[i]));
    let mut w = words[at.map_or(1, |i| i + 1)..].iter().copied();
    let level: f64 = w.next()?.trim_start_matches('$').replace(',', "").parse().ok().filter(|x: &f64| x.is_finite() && *x > 0.0)?;
    Some((symbol, over, level, w.collect::<Vec<_>>().join(" ")))
}

/// The rules a set of prices sets off, marked as fired.
fn crossed(rules: &mut [Rule], quotes: &[Quote], now: i64) -> Vec<Alert> {
    let mut out = Vec::new();
    for r in rules.iter_mut().filter(|r| r.fired.is_none()) {
        let Some((q, p)) = quotes.iter().find(|q| q.symbol == r.symbol && fresh(q, now)).and_then(|q| Some((q, q.price?))) else { continue };
        if (r.over && p >= r.level) || (!r.over && p <= r.level) {
            r.fired = Some(now);
            let name = q.name.clone().unwrap_or_else(|| r.symbol.clone());
            let did = if r.over { "reached" } else { "fell to" };
            let note = if r.note.is_empty() { String::new() } else { format!(". {}", r.note) };
            out.push(Alert {
                kind: "level".into(),
                symbol: r.symbol.clone(),
                title: format!("{name} {did} {}", r.level),
                body: format!("Now {} {}{}", crate::alerts::price_text(p), q.currency.clone().unwrap_or_default(), note),
                // With the time, so one set again the same day is a new alert.
                dock: Some(DockAlert {
                    id: format!("{} {} {} {} {now}", day_words(&r.symbol, now), r.symbol, if r.over { "above" } else { "below" }, r.level),
                    title: format!("{} {did} {}", r.symbol, r.level),
                    detail: format!("Now {}{note}", crate::alerts::price_text(p)),
                }),
            });
        }
    }
    out
}

/// Sectors at least `gap` (a fraction) ahead of or behind their market.
fn apart(market: f64, sectors: &[mm_core::market::SectorSum], gap: f64) -> Vec<(String, f64)> {
    sectors.iter().filter(|s| s.count >= MIN_SECTOR && s.sector != OTHER).filter_map(|s| Some((s.sector.clone(), s.change?))).filter(|(_, c)| (c - market).abs() >= gap).collect()
}

/// Alerts told once each, by a key.
struct Once {
    seen: BTreeMap<String, i64>,
    now: i64,
    out: Vec<Alert>,
}

impl Once {
    fn once(&mut self, key: String, a: Alert) {
        if self.seen.insert(key, self.now).is_none() {
            self.out.push(a);
        }
    }
}

impl Service {
    pub(crate) fn saved_json<T: serde::de::DeserializeOwned + Default>(&self, key: &str) -> T {
        self.store().blob(key).ok().flatten().and_then(|(_, j)| serde_json::from_str(&j).ok()).unwrap_or_default()
    }

    pub(crate) fn save_json<T: Serialize>(&self, key: &str, v: &T) {
        if let Ok(j) = serde_json::to_string(v) {
            let _ = self.store().put_blob(key, Utc::now().timestamp(), &j);
        }
    }

    /// Sets a level alert from what was typed. Returns it in words.
    pub fn add_alert(&self, text: &str) -> Result<String> {
        if let Some((name, step)) = parse_step(text) {
            return self.set_own_step(&name, Some(step));
        }
        let (symbol, over, level, note) = parse_rule(text).ok_or_else(|| anyhow!("Type a share, a side and a price: ALERT NVDA > 200"))?;
        let symbol = resolve(&symbol);
        if symbol.contains(' ') {
            return Err(anyhow!("{symbol} isn't a name I know. Use its ticker, such as NVDA or FPH.NZ"));
        }
        let quote = self.store().quote(&symbol).ok().flatten();
        let price = quote.as_ref().and_then(|q| q.price);
        let over = over.or_else(|| price.map(|p| level >= p)).ok_or_else(|| anyhow!("Say which side: ALERT {symbol} > {level} or < {level}"))?;
        let mut rules: Vec<Rule> = self.saved_json("alert:rules");
        let id = rules.iter().map(|r| r.id).max().unwrap_or(0) + 1;
        rules.push(Rule { id, symbol: symbol.clone(), over, level, note, made: Utc::now().timestamp(), fired: None });
        self.save_json("alert:rules", &rules);
        let there = price.is_some_and(|p| if over { p >= level } else { p <= level });
        Ok(format!("You'll be told when {symbol} is at or {} {level}{}", if over { "above" } else { "below" }, match (there, quote.is_some_and(|q| fresh(&q, Utc::now().timestamp()))) {
            (true, true) => ". It already is, so expect it now",
            (true, false) => ". It was at its last price, so expect it once it trades again",
            _ => "",
        }))
    }

    /// Removes a level alert, or (`again`) sets one that went off once more.
    pub fn change_alert(&self, id: i64, again: bool) {
        let mut rules: Vec<Rule> = self.saved_json("alert:rules");
        if again {
            rules.iter_mut().filter(|r| r.id == id).for_each(|r| r.fired = None);
        } else {
            rules.retain(|r| r.id != id);
        }
        self.save_json("alert:rules", &rules);
    }

    /// Shares with a level alert waiting or a step of their own (and those held, when they
    /// count), so their prices are followed even when they are on no watchlist.
    pub(crate) fn alert_symbols(&self) -> Vec<String> {
        let rules: Vec<Rule> = self.saved_json("alert:rules");
        let p = self.alert_prefs();
        let held = if p.held { self.held_symbols() } else { Vec::new() };
        rules.into_iter().filter(|r| r.fired.is_none()).map(|r| r.symbol).chain(p.own.into_iter().filter(|(_, x)| *x > 0.0).map(|(s, _)| s)).chain(held).collect()
    }

    pub fn alerts_view(&self) -> AlertsView {
        let rules: Vec<Rule> = self.saved_json("alert:rules");
        let mut rules: Vec<RuleRow> = rules
            .into_iter()
            .map(|rule| {
                let q = self.store().quote(&rule.symbol).ok().flatten();
                let price = q.as_ref().and_then(|q| q.price);
                RuleRow { name: q.and_then(|q| q.name), away: price.map(|p| rule.level / p - 1.0), price, rule }
            })
            .collect();
        rules.sort_by(|a, b| a.rule.fired.is_some().cmp(&b.rule.fired.is_some()).then(a.away.unwrap_or(9.0).abs().total_cmp(&b.away.unwrap_or(9.0).abs())));
        let mut log: Vec<Logged> = self.saved_json("alert:log");
        log.reverse();
        let prefs = self.alert_prefs();
        let name = |s: &str| self.store().quote(s).ok().flatten().and_then(|q| q.name);
        let own = prefs.own.iter().map(|(s, x)| (s.clone(), name(s), *x)).collect();
        let lists = self.store().watchlists().unwrap_or_default().into_iter().map(|w| (w.id, w.name)).collect();
        let waiting = self.waiting.lock().unwrap_or_else(|e| e.into_inner()).len();
        AlertsView { rules, log, own, lists, paused_until: self.paused_until(), quiet: prefs.quiet_at(Local::now().naive_local()), waiting, prefs }
    }

    /// The choices on the ALERT page. The step comes from the older setting until they are saved.
    pub fn alert_prefs(&self) -> Prefs {
        self.saved_json::<Option<Prefs>>("alert:prefs").unwrap_or_else(|| Prefs { step_pct: self.setting_f64("alert_step_pct", 3.0), ..Default::default() }).tidy()
    }

    pub fn save_alert_prefs(&self, p: Prefs) {
        self.save_json("alert:prefs", &Some(p.tidy()));
    }

    /// Gives a share its own step for move alerts, mutes it (0), or puts it back with the rest
    /// (`None`). Returns it in words.
    pub fn set_own_step(&self, symbol: &str, step: Option<f64>) -> Result<String> {
        let symbol = resolve(&symbol.trim().to_uppercase());
        if symbol.is_empty() || symbol.contains(' ') {
            return Err(anyhow!("{symbol} isn't a name I know. Use its ticker, such as NVDA or FPH.NZ"));
        }
        let mut p = self.alert_prefs();
        let said = match step {
            Some(x) if x > 0.0 && x.is_finite() => {
                p.own.insert(symbol.clone(), x);
                format!("You'll be told when {symbol} moves {x}% in a day{}", if p.on("move") { "" } else { ", once moves in a day are turned on" })
            }
            Some(_) => {
                p.own.insert(symbol.clone(), 0.0);
                format!("{symbol} is muted. Price levels set for it still go off")
            }
            None => {
                p.own.remove(&symbol);
                format!("{symbol} is back with the other shares")
            }
        };
        self.save_alert_prefs(p);
        Ok(said)
    }

    pub fn paused_until(&self) -> i64 {
        self.store().setting("alerts_paused_until").ok().flatten().and_then(|v| v.parse().ok()).unwrap_or(0)
    }

    /// Pauses alerts for some minutes, "morning" (8 am by this PC's clock) or "on" (until
    /// started again); anything else starts them again. Kept when the app restarts.
    pub fn pause_alerts(&self, how: &str) -> Result<()> {
        let now = Local::now();
        let until = match how {
            "on" => PAUSED,
            "morning" => {
                let t = NaiveTime::from_hms_opt(MORNING, 0, 0).unwrap_or_default();
                let day = now.date_naive() + Duration::days(i64::from(now.time() >= t));
                Local.from_local_datetime(&day.and_time(t)).earliest().map_or(now.timestamp() + DAY / 2, |d| d.timestamp())
            }
            m => m.parse::<i64>().ok().filter(|m| (1..=525_600).contains(m)).map_or(0, |m| now.timestamp() + m * 60),
        };
        self.store().set_setting("alerts_paused_until", &until.to_string())
    }

    fn holding_back(&self, p: &Prefs) -> (bool, bool) {
        (p.quiet_at(Local::now().naive_local()), Utc::now().timestamp() < self.paused_until())
    }

    /// Sorts alerts into pop-ups and notes in the window. While paused or in quiet hours they
    /// wait, to be summed up by [`Self::waited`].
    pub fn deliver(&self, alerts: Vec<Alert>) -> Delivery {
        let p = self.alert_prefs();
        let (quiet, paused) = self.holding_back(&p);
        let d = deliver(alerts, &p, quiet, paused);
        self.waiting.lock().unwrap_or_else(|e| e.into_inner()).extend(d.wait.iter().cloned());
        d
    }

    /// Once a pause or quiet hours end: one alert for all that waited.
    pub fn waited(&self) -> Delivery {
        if self.waiting.lock().unwrap_or_else(|e| e.into_inner()).is_empty() {
            return Delivery::default();
        }
        let p = self.alert_prefs();
        if self.holding_back(&p) != (false, false) {
            return Delivery::default();
        }
        let all = std::mem::take(&mut *self.waiting.lock().unwrap_or_else(|e| e.into_inner()));
        let one = together(&all, format!("{} alert{} while it was quiet", all.len(), if all.len() == 1 { "" } else { "s" }));
        let popup = all.iter().any(|a| p.how(&a.kind) == "popup");
        Delivery { popup: if popup { vec![one.clone()] } else { Vec::new() }, app: vec![one], wait: Vec::new() }
    }

    /// The shares that count for alerts: on the chosen watchlists, held if asked for, not muted.
    pub(crate) fn alert_scope(&self, p: &Prefs) -> BTreeSet<String> {
        let mut out: BTreeSet<String> = match &p.lists {
            None => self.store().watched_symbols().unwrap_or_default().into_iter().collect(),
            Some(ids) => self.store().watchlists().unwrap_or_default().into_iter().filter(|w| ids.contains(&w.id)).flat_map(|w| w.items).map(|i| i.symbol).filter(|s| !s.is_empty()).collect(),
        };
        if p.held {
            out.extend(self.held_symbols());
        }
        out.retain(|s| !p.muted(s));
        out
    }

    pub fn clear_alert_log(&self) {
        self.save_json("alert:log", &Vec::<Logged>::new());
    }

    /// Keeps alerts for the list.
    pub(crate) fn log_alerts(&self, alerts: &[Alert]) {
        if alerts.is_empty() {
            return;
        }
        let mut log: Vec<Logged> = self.saved_json("alert:log");
        let at = Utc::now().timestamp();
        log.extend(alerts.iter().map(|a| Logged { at, kind: a.kind.clone(), symbol: a.symbol.clone(), title: a.title.clone(), body: a.body.clone() }));
        let extra = log.len().saturating_sub(LOG_MOST);
        log.drain(..extra);
        self.save_json("alert:log", &log);
    }

    /// Everything fresh prices set off: the day's moves and price levels.
    pub fn price_alerts(&self, quotes: &[Quote]) -> Vec<Alert> {
        let p = self.alert_prefs();
        let mut out = Vec::new();
        if p.on("move") {
            let scope = self.alert_scope(&p);
            // A share given its own step counts whichever watchlists do.
            let mine: Vec<Quote> = quotes.iter().filter(|q| scope.contains(&q.symbol) || p.own.contains_key(&q.symbol)).cloned().collect();
            // Kept in the database, so restarting the app doesn't tell them all again.
            let mut told: HashMap<String, Told> = self.saved_json("alert:moves");
            out = moves(&mut told, &mine, &p, Utc::now().timestamp());
            if !out.is_empty() {
                self.save_json("alert:moves", &told);
            }
        }
        if p.on("level") {
            let mut rules: Vec<Rule> = self.saved_json("alert:rules");
            let levels = crossed(&mut rules, quotes, Utc::now().timestamp());
            if !levels.is_empty() {
                self.save_json("alert:rules", &rules);
                out.extend(levels);
            }
        }
        self.log_alerts(&out);
        out
    }

    /// The alerts that don't hang on one price: checked every half hour. Each is given once.
    pub async fn slow_alerts(&self) -> Vec<Alert> {
        let now = Utc::now().timestamp();
        let mut told = Once { seen: self.saved_json("alert:seen"), now, out: vec![] };
        told.seen.retain(|_, at| now - *at < 30 * DAY);
        let p = self.alert_prefs();
        let scope = self.alert_scope(&p);
        let name = |s: &str| self.store().quote(s).ok().flatten().and_then(|q| q.name).unwrap_or_else(|| s.to_string());

        if p.on("results") {
            let today = nz_date(now);
            for s in scope.iter().filter(|s| has_company_dates(s)) {
                let Some(e) = self.next_results(s).filter(|e| e.date <= today + Duration::days(p.results_days.into())) else { continue };
                let when = match (e.date - today).num_days() {
                    0 => "today".to_string(),
                    1 => "tomorrow".to_string(),
                    _ => e.date.format("on %a %-d %b").to_string(),
                };
                let body = format!("{s}{}{}", e.forecast.as_ref().map(|f| format!(", expected {f}")).unwrap_or_default(), if e.confirmed { "" } else { ". The date is an estimate" });
                told.once(format!("results|{s}|{}", e.date), Alert { kind: "results".into(), symbol: s.clone(), title: format!("{} reports {when}", name(s)), body, ..Default::default() });
            }
        }
        if p.on("insider") || p.on("rating") {
            for (s, r) in self.people_news(now - 5 * DAY, &scope, &p) {
                told.once(format!("people|{s}|{}", r.text), Alert { kind: r.kind.into(), title: format!("{}: {}", name(&s), if r.kind == "insider" { "insider buying" } else { "rating change" }), body: r.text, symbol: s, ..Default::default() });
            }
        }
        if p.on("congress") {
            // Reports from before this was first looked at are no news, nor is the backlog that
            // a new install reads through.
            let first = !told.seen.contains_key(CONGRESS_STARTED) || self.congress_waiting() > 0;
            for (key, a) in self.followed_congress(&p, &scope) {
                if first {
                    told.seen.insert(key, now);
                } else {
                    told.once(key, a);
                }
            }
            told.seen.insert(CONGRESS_STARTED.into(), now);
        }
        if p.on("stopped") {
            for (key, a) in self.stopped_shares(&scope) {
                // Told once for as long as it lasts, not again each month.
                if told.seen.insert(key, now).is_none() {
                    told.out.push(a);
                }
            }
        }
        if p.on("stress") {
            told.out.extend(self.stressed_markets(&p));
        }
        if p.on("range") {
            for (key, a) in self.left_ranges(&p, &scope) {
                told.once(key, a);
            }
        }
        if p.on("short") {
            for (key, a) in self.short_rises(&p, &scope) {
                told.once(key, a);
            }
        }
        let gap = p.sector_gap / 100.0;
        if p.on("sector") && gap > 0.0 {
            for def in p.sector_markets.split(',').filter_map(|m| def_for(&resolve(m))) {
                let last = self.store().quote(def.symbol).ok().flatten().and_then(|q| q.market_time);
                if !trading(def.symbol, last, Utc::now()) {
                    continue;
                }
                let (Some(s), None) = self.update_market(def).await else { continue };
                let (b, _) = analyse(def, &s, 0);
                let Some(m) = change_of(&s.index, 0).or(b.total.change) else { continue };
                for (sector, c) in apart(m, &b.sectors, gap) {
                    let side = if c > m { "ahead of" } else { "behind" };
                    told.once(
                        format!("sector|{}|{sector}|{side}|{}", def.symbol, trading_day(def.symbol, now)),
                        Alert { kind: "sector".into(), symbol: def.symbol.into(), title: format!("{sector} is pulling {} the {}", if c > m { "ahead of" } else { "behind" }, def.label), body: format!("{sector} {:+.1}% today, the {} {:+.1}%", c * 100.0, def.label, m * 100.0), ..Default::default() },
                    );
                }
            }
        }
        self.log_alerts(&told.out);
        self.save_json("alert:seen", &told.seen);
        told.out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mm_core::market::SectorSum;
    use mm_core::calendar::{Event, Kind};
    use mm_sources::people::{InsiderTrade, People};
    use mm_store::Store;

    fn svc() -> Service {
        Service::with_store(Store::open_in_memory().unwrap(), std::env::temp_dir())
    }

    fn quote(p: f64) -> Quote {
        Quote { symbol: "ZZZQ".into(), name: Some("Example".into()), price: Some(p), prev_close: Some(p), market_time: Some(Utc::now().timestamp()), ..Default::default() }
    }

    #[test]
    fn reads_typed_rules() {
        assert_eq!(parse_rule("zzzq > 200 trim here"), Some(("ZZZQ".into(), Some(true), 200.0, "trim here".into())));
        assert_eq!(parse_rule("ZZZQ.NZ below $1,250.5"), Some(("ZZZQ.NZ".into(), Some(false), 1250.5, String::new())));
        assert_eq!(parse_rule("ZZZQ<3"), Some(("ZZZQ".into(), Some(false), 3.0, String::new())));
        assert_eq!(parse_rule("ZZZQ 5"), Some(("ZZZQ".into(), None, 5.0, String::new())));
        assert_eq!(parse_rule("S&P 500 > 7,000"), Some(("S&P 500".into(), Some(true), 7000.0, String::new())));
        assert_eq!(parse_rule("ZZZQ"), None);
        assert_eq!(parse_rule("> 5"), None);
        assert_eq!(parse_rule(""), None);
        assert_eq!(parse_rule("ZZZQ > soon"), None);
    }

    #[test]
    fn a_level_goes_off_once_until_set_again() {
        let s = svc();
        assert!(s.add_alert("ZZZQ 5").is_err());
        s.add_alert("ZZZQ > 10 look again").unwrap();
        assert_eq!(s.alert_symbols(), ["ZZZQ"]);
        assert!(s.price_alerts(&[quote(9.9)]).is_empty());
        // Past the level, but on an old price or after a failed download.
        let old = Quote { market_time: Some(Utc::now().timestamp() - 5 * DAY), ..quote(12.0) };
        assert!(s.price_alerts(&[old, Quote { error: Some("no answer".into()), ..quote(12.0) }]).is_empty());
        let a = s.price_alerts(&[quote(10.0)]);
        assert_eq!(a[0].title, "Example reached 10");
        assert!(a[0].body.contains("look again"));
        let d = a[0].dock.clone().unwrap();
        assert_eq!((d.title.as_str(), d.detail.as_str()), ("ZZZQ reached 10", "Now 10.00. look again"));
        assert!(d.id.contains(" ZZZQ above 10 "));
        assert!(s.price_alerts(&[quote(11.0)]).is_empty());
        let v = s.alerts_view();
        assert_eq!((v.log.len(), v.log[0].kind.as_str()), (1, "level"));
        assert!(s.alert_symbols().is_empty());
        s.change_alert(1, true);
        assert_eq!(s.price_alerts(&[quote(11.0)]).len(), 1);
        s.change_alert(1, false);
        assert!(s.alerts_view().rules.is_empty());
        s.clear_alert_log();
        assert!(s.alerts_view().log.is_empty());
    }

    #[tokio::test]
    async fn results_and_people_are_told_once() {
        let s = svc();
        let now = Utc::now().timestamp();
        {
            let mut st = s.store();
            let id = st.create_watchlist("Example").unwrap();
            st.add_items(id, &["ZZZQ".to_string()]).unwrap();
            let date = nz_date(now) + Duration::days(1);
            st.put_events(&[Event { date, at: None, country: "US".into(), title: "Results (expected)".into(), kind: Kind::Results, impact: 3, actual: None, forecast: Some("EPS 1.00".into()), previous: None, symbol: Some("ZZZQ".into()), source: "yahoo".into(), confirmed: false, revised: None, period: None }]).unwrap();
            let trade = |kind: &str, value| InsiderTrade { at: now - DAY, who: "A. Example".into(), role: "Director".into(), kind: kind.into(), shares: Some(10.0), value: Some(value) };
            let people = People { trades: vec![trade("buy", 250_000.0), trade("buy", 5_000.0), trade("sell", 900_000.0)], ..Default::default() };
            st.put_blob("people:ZZZQ", now, &serde_json::to_string(&people).unwrap()).unwrap();
        }
        s.save_alert_prefs(Prefs { sector_gap: 0.0, ..Default::default() });
        let a = s.slow_alerts().await;
        assert_eq!(a.iter().map(|x| x.title.as_str()).collect::<Vec<_>>(), ["ZZZQ reports tomorrow", "ZZZQ: insider buying"]);
        assert!(a[1].body.contains("bought 250k"));
        assert!(s.slow_alerts().await.is_empty());
        assert_eq!(s.alerts_view().log.len(), 2);
    }

    #[tokio::test]
    async fn only_the_chosen_shares_and_kinds() {
        let s = svc();
        let now = Utc::now().timestamp();
        let (a, b) = {
            let mut st = s.store();
            let a = st.create_watchlist("One").unwrap();
            let b = st.create_watchlist("Two").unwrap();
            st.add_items(a, &["ZZZQ".to_string()]).unwrap();
            st.add_items(b, &["ZZZR".to_string()]).unwrap();
            let people = People { trades: vec![InsiderTrade { at: now - DAY, who: "A. Example".into(), role: "Director".into(), kind: "buy".into(), shares: None, value: Some(40_000.0) }], ..Default::default() };
            st.put_blob("people:ZZZQ", now, &serde_json::to_string(&people).unwrap()).unwrap();
            (a, b)
        };
        let q = |sym: &str| Quote { symbol: sym.into(), price: Some(110.0), prev_close: Some(100.0), market_time: Some(now), ..Default::default() };
        let both = [q("ZZZQ"), q("ZZZR")];
        let only = |l: i64| Prefs { lists: Some(vec![l]), sector_gap: 0.0, insider_min: 25_000.0, ..Default::default() };
        s.save_alert_prefs(only(b));
        assert_eq!(s.price_alerts(&both).iter().map(|x| x.symbol.as_str()).collect::<Vec<_>>(), ["ZZZR"]);
        assert!(s.slow_alerts().await.is_empty());
        // Its own step brings a share in from outside the chosen lists; muting takes one out.
        s.add_alert("zzzq 8%").unwrap();
        s.save_alert_prefs(Prefs { own: s.alert_prefs().own, ..only(b) });
        assert_eq!(s.alert_symbols(), ["ZZZQ"]);
        assert_eq!(s.price_alerts(&both)[0].symbol, "ZZZQ");
        s.save_alert_prefs(only(a));
        s.set_own_step("ZZZQ", Some(0.0)).unwrap();
        assert!(s.slow_alerts().await.is_empty());
        s.set_own_step("ZZZQ", None).unwrap();
        // The smaller purchase counts now that the least is 25k.
        assert_eq!(s.slow_alerts().await[0].kind, "insider");
        // Off is not even listed.
        s.clear_alert_log();
        s.save_alert_prefs(Prefs { how: [("move".to_string(), "off".to_string())].into(), ..only(a) });
        assert!(s.price_alerts(&[Quote { price: Some(150.0), ..q("ZZZQ") }]).is_empty() && s.alerts_view().log.is_empty());
    }

    #[test]
    fn a_pause_holds_alerts_then_sums_them_up() {
        let s = svc();
        s.save_alert_prefs(Prefs::default());
        s.add_alert("ZZZQ > 10").unwrap();
        s.pause_alerts("60").unwrap();
        let d = s.deliver(s.price_alerts(&[quote(11.0)]));
        assert!(d.popup.is_empty() && d.app.is_empty());
        let v = s.alerts_view();
        assert_eq!((v.log.len(), v.waiting), (1, 1));
        assert_eq!(s.waited(), Delivery::default());
        s.pause_alerts("off").unwrap();
        let d = s.waited();
        assert_eq!((d.popup[0].title.as_str(), d.popup[0].body.as_str()), ("1 alert while it was quiet", "Example reached 10"));
        assert_eq!(s.waited(), Delivery::default());
        s.pause_alerts("morning").unwrap();
        let left = s.paused_until() - Utc::now().timestamp();
        assert!(left > 0 && left <= DAY + 3600);
    }

    #[test]
    fn a_restart_doesnt_repeat_moves() {
        let dir = std::env::temp_dir().join(format!("mm-alerts-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let q = [Quote { symbol: "ZZZQ".into(), price: Some(104.0), prev_close: Some(100.0), market_time: Some(Utc::now().timestamp()), ..Default::default() }];
        for want in [1, 0] {
            let s = Service::open(&dir).unwrap();
            s.set_own_step("ZZZQ", Some(3.0)).unwrap();
            assert_eq!(s.price_alerts(&q).len(), want);
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn sectors_pull_away() {
        let sec = |n: &str, count, c| SectorSum { sector: n.into(), count, change: Some(c), ..Default::default() };
        let a = apart(0.01, &[sec("Energy", 5, 0.035), sec("Utilities", 5, 0.02), sec("Technology", 1, 0.2), sec("Healthcare", 9, -0.02)], 0.02);
        assert_eq!(a.iter().map(|x| x.0.as_str()).collect::<Vec<_>>(), ["Energy", "Healthcare"]);
    }
}

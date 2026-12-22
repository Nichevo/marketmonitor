//! Alerts beyond the day's move: price levels you set, results due tomorrow, insider buying and
//! rating changes, and a sector pulling away from its market. Every alert is also kept in a
//! list, so one missed on screen can be read later (page ALERT).

use crate::alerts::Alert;
use crate::calendar::has_company_dates;
use crate::defaults::resolve;
use crate::markets::{analyse, change_of, def_for, OTHER};
use crate::Service;
use anyhow::{anyhow, Result};
use chrono::{Duration, Utc};
use mm_core::calendar::nz_date;
use mm_core::hours::{exchange_of, is_open};
use mm_store::Quote;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

const DAY: i64 = 86_400;
const LOG_MOST: usize = 200;
/// Sectors with fewer companies than this swing with one of them.
const MIN_SECTOR: usize = 3;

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
    /// "move", "level", "results", "people" or "sector".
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
        let Some((q, p)) = quotes.iter().find(|q| q.symbol == r.symbol).and_then(|q| Some((q, q.price?))) else { continue };
        if (r.over && p >= r.level) || (!r.over && p <= r.level) {
            r.fired = Some(now);
            let name = q.name.clone().unwrap_or_else(|| r.symbol.clone());
            out.push(Alert {
                symbol: r.symbol.clone(),
                title: format!("{name} {} {}", if r.over { "reached" } else { "fell to" }, r.level),
                body: format!("Now {p:.2} {}{}", q.currency.clone().unwrap_or_default(), if r.note.is_empty() { String::new() } else { format!(". {}", r.note) }),
            });
        }
    }
    out
}

/// Sectors at least `gap` (a fraction) ahead of or behind their market.
fn apart(market: f64, sectors: &[mm_core::market::SectorSum], gap: f64) -> Vec<(String, f64)> {
    sectors.iter().filter(|s| s.count >= MIN_SECTOR && s.sector != OTHER).filter_map(|s| Some((s.sector.clone(), s.change?))).filter(|(_, c)| (c - market).abs() >= gap).collect()
}

impl Service {
    fn saved_json<T: serde::de::DeserializeOwned + Default>(&self, key: &str) -> T {
        self.store().blob(key).ok().flatten().and_then(|(_, j)| serde_json::from_str(&j).ok()).unwrap_or_default()
    }

    fn save_json<T: Serialize>(&self, key: &str, v: &T) {
        if let Ok(j) = serde_json::to_string(v) {
            let _ = self.store().put_blob(key, Utc::now().timestamp(), &j);
        }
    }

    /// Sets a level alert from what was typed. Returns it in words.
    pub fn add_alert(&self, text: &str) -> Result<String> {
        let (symbol, over, level, note) = parse_rule(text).ok_or_else(|| anyhow!("Type a share, a side and a price: ALERT NVDA > 200"))?;
        let symbol = resolve(&symbol);
        if symbol.contains(' ') {
            return Err(anyhow!("{symbol} isn't a name I know. Use its ticker, such as NVDA or FPH.NZ"));
        }
        let price = self.store().quote(&symbol).ok().flatten().and_then(|q| q.price);
        let over = over.or_else(|| price.map(|p| level >= p)).ok_or_else(|| anyhow!("Say which side: ALERT {symbol} > {level} or < {level}"))?;
        let mut rules: Vec<Rule> = self.saved_json("alert:rules");
        let id = rules.iter().map(|r| r.id).max().unwrap_or(0) + 1;
        rules.push(Rule { id, symbol: symbol.clone(), over, level, note, made: Utc::now().timestamp(), fired: None });
        self.save_json("alert:rules", &rules);
        let there = price.is_some_and(|p| if over { p >= level } else { p <= level });
        Ok(format!("You'll be told when {symbol} is at or {} {level}{}", if over { "above" } else { "below" }, if there { ". It already is, so expect it now" } else { "" }))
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

    /// Shares with a level alert waiting, so their prices are followed even when they are on no
    /// watchlist.
    pub(crate) fn alert_symbols(&self) -> Vec<String> {
        let rules: Vec<Rule> = self.saved_json("alert:rules");
        rules.into_iter().filter(|r| r.fired.is_none()).map(|r| r.symbol).collect()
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
        AlertsView { rules, log }
    }

    pub fn clear_alert_log(&self) {
        self.save_json("alert:log", &Vec::<Logged>::new());
    }

    /// Keeps alerts for the list.
    fn log_alerts(&self, kind: &str, alerts: &[Alert]) {
        if alerts.is_empty() {
            return;
        }
        let mut log: Vec<Logged> = self.saved_json("alert:log");
        let at = Utc::now().timestamp();
        log.extend(alerts.iter().map(|a| Logged { at, kind: kind.into(), symbol: a.symbol.clone(), title: a.title.clone(), body: a.body.clone() }));
        let extra = log.len().saturating_sub(LOG_MOST);
        log.drain(..extra);
        self.save_json("alert:log", &log);
    }

    /// Everything fresh prices set off: the day's moves and price levels.
    pub fn price_alerts(&self, quotes: &[Quote]) -> Vec<Alert> {
        let moves = self.check_alerts(quotes);
        self.log_alerts("move", &moves);
        let mut rules: Vec<Rule> = self.saved_json("alert:rules");
        let levels = crossed(&mut rules, quotes, Utc::now().timestamp());
        if !levels.is_empty() {
            self.save_json("alert:rules", &rules);
            self.log_alerts("level", &levels);
        }
        moves.into_iter().chain(levels).collect()
    }

    fn alert_on(&self, key: &str) -> bool {
        self.store().setting(key).ok().flatten().is_none_or(|v| v != "0")
    }

    /// The alerts that don't hang on one price: checked every half hour. Each is given once.
    pub async fn slow_alerts(&self) -> Vec<Alert> {
        let now = Utc::now().timestamp();
        let mut seen: BTreeMap<String, i64> = self.saved_json("alert:seen");
        seen.retain(|_, at| now - *at < 30 * DAY);
        let mut out = Vec::new();
        let mut once = |kind: &str, key: String, a: Alert| {
            if seen.insert(format!("{kind}|{key}"), now).is_none() {
                out.push((kind.to_string(), a));
            }
        };
        let name = |s: &str| self.store().quote(s).ok().flatten().and_then(|q| q.name).unwrap_or_else(|| s.to_string());

        if self.alert_on("alert_results") {
            let watched = self.store().watched_symbols().unwrap_or_default();
            let tomorrow = nz_date(now) + Duration::days(1);
            for s in watched.iter().filter(|s| has_company_dates(s)) {
                let Some(e) = self.next_results(s).filter(|e| e.date <= tomorrow) else { continue };
                let when = if e.date == tomorrow { "tomorrow" } else { "today" };
                let body = format!("{s}{}{}", e.forecast.as_ref().map(|f| format!(", expected {f}")).unwrap_or_default(), if e.confirmed { "" } else { ". The date is an estimate" });
                once("results", format!("{s}|{}", e.date), Alert { symbol: s.clone(), title: format!("{} reports {when}", name(s)), body });
            }
        }
        if self.alert_on("alert_people") {
            for (s, r) in self.people_news(now - 5 * DAY) {
                once("people", format!("{s}|{}", r.text), Alert { title: format!("{}: {}", name(&s), if r.kind == "insider" { "insider buying" } else { "rating change" }), body: r.text, symbol: s });
            }
        }
        let gap = self.setting_f64("alert_sector_gap", 2.0) / 100.0;
        if gap > 0.0 {
            let markets = self.store().setting("alert_sector_markets").ok().flatten().filter(|s| !s.trim().is_empty()).unwrap_or_else(|| "^NZ50, ^GSPC".into());
            for def in markets.split(',').filter_map(|m| def_for(&resolve(m))) {
                if !is_open(&exchange_of(def.symbol), Utc::now()) {
                    continue;
                }
                let (Some(s), None) = self.update_market(def).await else { continue };
                let (b, _) = analyse(def, &s, 0);
                let Some(m) = change_of(&s.index, 0).or(b.total.change) else { continue };
                for (sector, c) in apart(m, &b.sectors, gap) {
                    let side = if c > m { "ahead of" } else { "behind" };
                    once(
                        "sector",
                        format!("{}|{sector}|{side}|{}", def.symbol, now / DAY),
                        Alert { symbol: def.symbol.into(), title: format!("{sector} is pulling {} the {}", if c > m { "ahead of" } else { "behind" }, def.label), body: format!("{sector} {:+.1}% today, the {} {:+.1}%", c * 100.0, def.label, m * 100.0) },
                    );
                }
            }
        }
        for (kind, a) in &out {
            self.log_alerts(kind, std::slice::from_ref(a));
        }
        self.save_json("alert:seen", &seen);
        out.into_iter().map(|x| x.1).collect()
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
        Quote { symbol: "ZZZQ".into(), name: Some("Example".into()), price: Some(p), prev_close: Some(p), ..Default::default() }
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
        let a = s.price_alerts(&[quote(10.0)]);
        assert_eq!(a[0].title, "Example reached 10");
        assert!(a[0].body.contains("look again"));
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
            st.set_setting("alert_sector_gap", "0").unwrap();
            let date = nz_date(now) + Duration::days(1);
            st.put_events(&[Event { date, at: None, country: "US".into(), title: "Results (expected)".into(), kind: Kind::Results, impact: 3, actual: None, forecast: Some("EPS 1.00".into()), previous: None, symbol: Some("ZZZQ".into()), source: "yahoo".into(), confirmed: false }]).unwrap();
            let trade = |kind: &str, value| InsiderTrade { at: now - DAY, who: "A. Example".into(), role: "Director".into(), kind: kind.into(), shares: Some(10.0), value: Some(value) };
            let people = People { trades: vec![trade("buy", 250_000.0), trade("buy", 5_000.0), trade("sell", 900_000.0)], ..Default::default() };
            st.put_blob("people:ZZZQ", now, &serde_json::to_string(&people).unwrap()).unwrap();
        }
        let a = s.slow_alerts().await;
        assert_eq!(a.iter().map(|x| x.title.as_str()).collect::<Vec<_>>(), ["ZZZQ reports tomorrow", "ZZZQ: insider buying"]);
        assert!(a[1].body.contains("bought 250k"));
        assert!(s.slow_alerts().await.is_empty());
        assert_eq!(s.alerts_view().log.len(), 2);
    }

    #[test]
    fn sectors_pull_away() {
        let sec = |n: &str, count, c| SectorSum { sector: n.into(), count, change: Some(c), ..Default::default() };
        let a = apart(0.01, &[sec("Energy", 5, 0.035), sec("Utilities", 5, 0.02), sec("Technology", 1, 0.2), sec("Healthcare", 9, -0.02)], 0.02);
        assert_eq!(a.iter().map(|x| x.0.as_str()).collect::<Vec<_>>(), ["Energy", "Healthcare"]);
    }
}

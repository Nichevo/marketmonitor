//! What alerts are told about and how (pure, tested): the choices on the ALERT page, move alerts,
//! quiet hours, and which alerts pop up, show in the window, or wait.
//!
//! A move alert goes off when a share's day move first passes the threshold, and again each time
//! it passes another whole step (3%, 6%, 9%...). Each step goes off once a trading day, rises and
//! falls counted apart.

use chrono::{Datelike, NaiveDateTime, NaiveTime, Timelike, Weekday};
use mm_core::hours::exchange_of;
use mm_store::Quote;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};

/// The kinds of alert, each with its own way of telling.
pub const KINDS: [&str; 6] = ["move", "level", "results", "insider", "rating", "sector"];
/// A Windows pop-up (and in the window), in the window only, on the list only, or not at all.
pub const HOWS: [&str; 4] = ["popup", "app", "list", "off"];

#[derive(Debug, Clone, Default, Serialize, PartialEq)]
pub struct Alert {
    pub kind: String,
    pub symbol: String,
    pub title: String,
    pub body: String,
}

/// Everything chosen on the ALERT page.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Prefs {
    /// Kind -> one of [`HOWS`]. A kind not here pops up.
    pub how: BTreeMap<String, String>,
    pub step_pct: f64,
    /// "both", "up" or "down".
    pub direction: String,
    /// Tell again at each further step, or only the first time in a day.
    pub again: bool,
    /// Results due within this many days (0 = the day itself).
    pub results_days: u32,
    pub insider_min: f64,
    /// "both", "up" or "down".
    pub ratings: String,
    pub sector_gap: f64,
    pub sector_markets: String,
    /// The watchlists whose shares count; all of them when `None`.
    pub lists: Option<Vec<i64>>,
    /// Shares on the My shares page count too.
    pub held: bool,
    /// Symbol -> its own move step in percent; 0 mutes the share.
    pub own: BTreeMap<String, f64>,
    /// Nothing pops up between these times ("22:00" to "07:00"), by this PC's clock.
    pub quiet: bool,
    pub quiet_from: String,
    pub quiet_to: String,
    pub quiet_weekend: bool,
    /// Price levels are told about during quiet hours all the same.
    pub levels_through: bool,
    /// When more than this many come at once they are told as one.
    pub most: usize,
    pub sound: bool,
}

impl Default for Prefs {
    fn default() -> Self {
        Self {
            how: BTreeMap::new(),
            step_pct: 3.0,
            direction: "both".into(),
            again: true,
            results_days: 1,
            insider_min: 100_000.0,
            ratings: "both".into(),
            sector_gap: 2.0,
            sector_markets: "NZX 50, S&P 500".into(),
            lists: None,
            held: false,
            own: BTreeMap::new(),
            quiet: false,
            quiet_from: "22:00".into(),
            quiet_to: "07:00".into(),
            quiet_weekend: false,
            levels_through: true,
            most: 3,
            sound: false,
        }
    }
}

fn time(s: &str) -> Option<NaiveTime> {
    NaiveTime::parse_from_str(s.trim(), "%H:%M").ok()
}

impl Prefs {
    /// Puts anything out of range back to something that works.
    pub fn tidy(mut self) -> Self {
        let d = Self::default();
        let num = |x: f64, most: f64, or: f64| if x.is_finite() && x >= 0.0 { x.min(most) } else { or };
        self.how.retain(|k, v| KINDS.contains(&k.as_str()) && HOWS.contains(&v.as_str()));
        self.step_pct = num(self.step_pct, 100.0, d.step_pct);
        self.insider_min = num(self.insider_min, 1e12, d.insider_min);
        self.sector_gap = num(self.sector_gap, 100.0, d.sector_gap);
        self.results_days = self.results_days.min(30);
        self.most = self.most.clamp(1, 20);
        for s in [&mut self.direction, &mut self.ratings] {
            if !["both", "up", "down"].contains(&s.as_str()) {
                *s = "both".into();
            }
        }
        if time(&self.quiet_from).is_none() {
            self.quiet_from = d.quiet_from;
        }
        if time(&self.quiet_to).is_none() {
            self.quiet_to = d.quiet_to;
        }
        if self.sector_markets.trim().is_empty() {
            self.sector_markets = d.sector_markets;
        }
        self.own.retain(|s, x| !s.is_empty() && x.is_finite() && *x >= 0.0);
        self
    }

    pub fn how(&self, kind: &str) -> &str {
        self.how.get(kind).map_or("popup", String::as_str)
    }

    pub fn on(&self, kind: &str) -> bool {
        self.how(kind) != "off"
    }

    pub fn muted(&self, symbol: &str) -> bool {
        self.own.get(symbol) == Some(&0.0)
    }

    /// Whether it is quiet at this time by the PC's clock.
    pub fn quiet_at(&self, now: NaiveDateTime) -> bool {
        if self.quiet_weekend && matches!(now.weekday(), Weekday::Sat | Weekday::Sun) {
            return true;
        }
        let (true, Some(a), Some(b)) = (self.quiet, time(&self.quiet_from), time(&self.quiet_to)) else { return false };
        let t = now.time().with_second(0).unwrap_or(now.time());
        if a <= b { a <= t && t < b } else { t >= a || t < b }
    }
}

/// The biggest rise and fall (in percent) already told about on a share's trading day.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct Told {
    day: i32,
    up: f64,
    down: f64,
}

/// The trading day at the share's own exchange. A day in UTC would change in the middle of New
/// Zealand's session, and everything would be told twice.
pub fn trading_day(symbol: &str, t: i64) -> i32 {
    chrono::DateTime::from_timestamp(t, 0).map_or(0, |d| d.with_timezone(&exchange_of(symbol).tz).num_days_from_ce())
}

/// The move alerts fresh quotes set off; `told` remembers what has been said.
pub fn moves(told: &mut HashMap<String, Told>, quotes: &[Quote], p: &Prefs) -> Vec<Alert> {
    let mut out = Vec::new();
    for q in quotes {
        let (Some(c), Some(t)) = (q.change_pct(), q.market_time) else { continue };
        let step = p.own.get(&q.symbol).copied().unwrap_or(p.step_pct);
        let rise = c > 0.0;
        if step <= 0.0 || p.direction == if rise { "down" } else { "up" } {
            continue;
        }
        let reached = (c.abs() / step + 1e-9).floor() * step;
        if reached <= 0.0 {
            continue;
        }
        let day = trading_day(&q.symbol, t);
        let e = told.entry(q.symbol.clone()).or_default();
        if e.day != day {
            *e = Told { day, ..Default::default() };
        }
        let top = if rise { &mut e.up } else { &mut e.down };
        if reached <= *top + 1e-9 || (!p.again && *top > 0.0) {
            continue;
        }
        *top = reached;
        let price = q.price.map(|p| format!(" at {}", price_text(p))).unwrap_or_default();
        out.push(Alert {
            kind: "move".into(),
            symbol: q.symbol.clone(),
            title: format!("{} {} {:.1}%", q.name.as_ref().unwrap_or(&q.symbol), if rise { "up" } else { "down" }, c.abs()),
            body: format!("{}{price} {}", q.symbol, q.currency.clone().unwrap_or_default()).trim().to_string(),
        });
    }
    out
}

/// A price with enough decimals for its size: two would show a share worth 0.004 as 0.00.
pub(crate) fn price_text(p: f64) -> String {
    match p.abs() {
        a if a >= 1.0 => format!("{p:.2}"),
        a if a >= 0.1 => format!("{p:.3}"),
        _ => format!("{p:.4}"),
    }
}

/// Several alerts told as one.
pub fn together(alerts: &[Alert], title: String) -> Alert {
    let mut body = alerts.iter().take(3).map(|a| a.title.as_str()).collect::<Vec<_>>().join("; ");
    if alerts.len() > 3 {
        body += &format!("; and {} more on the ALERT page", alerts.len() - 3);
    }
    Alert { kind: "many".into(), symbol: String::new(), title, body }
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Delivery {
    /// Shown as Windows pop-ups.
    pub popup: Vec<Alert>,
    /// Shown in the window.
    pub app: Vec<Alert>,
    /// Kept until alerts are let through again.
    pub wait: Vec<Alert>,
}

fn grouped(a: Vec<Alert>, most: usize) -> Vec<Alert> {
    if a.len() <= most { a } else { vec![together(&a, format!("{} alerts", a.len()))] }
}

/// Sorts alerts into what shows now and what waits. All of them are on the list already.
pub fn deliver(alerts: Vec<Alert>, p: &Prefs, quiet: bool, paused: bool) -> Delivery {
    let mut d = Delivery::default();
    for a in alerts {
        let how = p.how(&a.kind);
        if !["popup", "app"].contains(&how) {
            continue;
        }
        if paused || (quiet && !(p.levels_through && a.kind == "level")) {
            d.wait.push(a);
            continue;
        }
        if how == "popup" {
            d.popup.push(a.clone());
        }
        d.app.push(a);
    }
    d.popup = grouped(d.popup, p.most);
    d.app = grouped(d.app, p.most);
    d
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::NaiveDate;

    const DAY: i64 = 86_400;

    fn q(c: f64, t: i64) -> Quote {
        Quote { symbol: "ZZZQ.NZ".into(), price: Some(100.0 + c), prev_close: Some(100.0), market_time: Some(t), ..Default::default() }
    }

    #[test]
    fn small_prices_keep_their_decimals() {
        assert_eq!([123.456, 0.456, 0.0042].map(price_text), ["123.46", "0.456", "0.0042"]);
    }

    fn a(kind: &str, title: &str) -> Alert {
        Alert { kind: kind.into(), title: title.into(), ..Default::default() }
    }

    fn how(kind: &str, how: &str) -> Prefs {
        Prefs { how: [(kind.to_string(), how.to_string())].into(), ..Default::default() }
    }

    #[test]
    fn moves_go_off_once_a_step_a_day() {
        let (mut m, mut p) = (HashMap::new(), Prefs::default());
        assert!(moves(&mut m, &[q(2.0, 1000)], &p).is_empty());
        assert_eq!(moves(&mut m, &[q(3.5, 1100)], &p).len(), 1);
        assert!(moves(&mut m, &[q(4.0, 1200)], &p).is_empty());
        assert_eq!(moves(&mut m, &[q(6.1, 1300)], &p)[0].title, "ZZZQ.NZ up 6.1%");
        // A fall is told apart from a rise, and swinging back says nothing new.
        assert_eq!(moves(&mut m, &[q(-3.2, 1400)], &p)[0].title, "ZZZQ.NZ down 3.2%");
        assert!(moves(&mut m, &[q(3.5, 1500)], &p).is_empty());
        // A wider step doesn't repeat what a narrower one said.
        p.step_pct = 5.0;
        assert!(moves(&mut m, &[q(6.5, 1600)], &p).is_empty());
        // A new day starts again; 0 turns them off.
        assert_eq!(moves(&mut m, &[q(5.2, 1000 + DAY)], &p).len(), 1);
        p.step_pct = 0.0;
        assert!(moves(&mut m, &[q(-9.0, 1000 + 3 * DAY)], &p).is_empty());
    }

    #[test]
    fn a_new_zealand_session_is_one_day() {
        // 11 am and 2 pm in Auckland on 2 January 2031, either side of midnight UTC.
        let t = 1_925_071_200;
        let (mut m, p) = (HashMap::new(), Prefs::default());
        assert_eq!(moves(&mut m, &[q(3.5, t)], &p).len(), 1);
        assert_ne!(t / DAY, (t + 3 * 3600) / DAY);
        assert!(moves(&mut m, &[q(3.6, t + 3 * 3600)], &p).is_empty());
    }

    #[test]
    fn direction_once_a_day_and_a_shares_own_step() {
        let mut p = Prefs { direction: "down".into(), again: false, ..Default::default() };
        let mut m = HashMap::new();
        assert!(moves(&mut m, &[q(9.0, 1000)], &p).is_empty());
        assert_eq!(moves(&mut m, &[q(-3.0, 1000)], &p).len(), 1);
        assert!(moves(&mut m, &[q(-9.0, 1000)], &p).is_empty());
        p.own.insert("ZZZQ.NZ".into(), 10.0);
        assert!(moves(&mut HashMap::new(), &[q(-9.0, 1000)], &p).is_empty());
        p.own.insert("ZZZQ.NZ".into(), 0.0);
        assert!(p.muted("ZZZQ.NZ"));
        assert!(moves(&mut HashMap::new(), &[q(-50.0, 1000)], &p).is_empty());
    }

    #[test]
    fn quiet_hours_over_midnight_and_at_weekends() {
        // 6 January 2031 is a Monday.
        let at = |d, h, m| NaiveDate::from_ymd_opt(2031, 1, d).unwrap().and_hms_opt(h, m, 30).unwrap();
        let mut p = Prefs { quiet: true, ..Default::default() };
        assert!(p.quiet_at(at(6, 22, 0)) && p.quiet_at(at(7, 3, 0)) && p.quiet_at(at(7, 6, 59)));
        assert!(!p.quiet_at(at(7, 7, 0)) && !p.quiet_at(at(6, 21, 59)));
        (p.quiet_from, p.quiet_to) = ("09:00".into(), "17:00".into());
        assert!(p.quiet_at(at(6, 9, 0)) && !p.quiet_at(at(6, 17, 0)));
        p.quiet = false;
        assert!(!p.quiet_at(at(6, 12, 0)) && !p.quiet_at(at(5, 12, 0)));
        p.quiet_weekend = true;
        assert!(p.quiet_at(at(5, 12, 0)) && !p.quiet_at(at(6, 12, 0)));
    }

    #[test]
    fn each_kind_is_told_its_own_way() {
        let all = || vec![a("move", "x"), a("level", "y")];
        let d = deliver(all(), &how("move", "app"), false, false);
        assert_eq!((d.popup.len(), d.app.len()), (1, 2));
        let d = deliver(all(), &how("move", "list"), false, false);
        assert_eq!((d.popup.len(), d.app.len(), d.wait.len()), (1, 1, 0));
        // Quiet: price levels come through, unless told not to. Paused: nothing does.
        let mut p = Prefs::default();
        let d = deliver(all(), &p, true, false);
        assert_eq!((d.popup[0].kind.as_str(), d.wait[0].kind.as_str()), ("level", "move"));
        assert_eq!(deliver(all(), &p, true, true).wait.len(), 2);
        p.levels_through = false;
        assert_eq!(deliver(all(), &p, true, false).wait.len(), 2);
    }

    #[test]
    fn many_at_once_are_one() {
        let five: Vec<Alert> = (1..=5).map(|i| a("move", &format!("n{i}"))).collect();
        let d = deliver(five.clone(), &Prefs::default(), false, false);
        assert_eq!((d.popup.len(), d.popup[0].title.as_str()), (1, "5 alerts"));
        assert_eq!(d.popup[0].body, "n1; n2; n3; and 2 more on the ALERT page");
        assert_eq!(deliver(five, &Prefs { most: 5, ..Default::default() }, false, false).popup.len(), 5);
    }

    #[test]
    fn odd_choices_are_put_right() {
        let mut p = how("move", "shout");
        (p.step_pct, p.direction, p.quiet_from, p.most) = (f64::NAN, "sideways".into(), "late".into(), 0);
        let p = p.tidy();
        assert_eq!((p.how("move"), p.step_pct, p.direction.as_str(), p.quiet_from.as_str(), p.most), ("popup", 3.0, "both", "22:00", 1));
        // Choices saved by an older version lack the newer ones.
        assert_eq!(serde_json::from_str::<Prefs>("{}").unwrap(), Prefs::default());
    }
}

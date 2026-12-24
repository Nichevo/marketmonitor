//! Alerts on what happens around your shares: an economic release that surprises, a member of
//! Congress trading a share you follow, a market turning stressed, and a price that has left the
//! range its weekly forecast gave it.

use crate::alerts::{fresh, price_text, Alert, Prefs};
use crate::ahead::Drift;
use crate::models::RegimeRead;
use crate::Service;
use chrono::{Duration, NaiveDate, Utc};
use mm_core::accounts::country;
use mm_core::calendar::{merge, nz_date, Event, Kind};
use mm_core::congress::{Side, Trade};
use mm_core::releases;
use mm_core::stopped::Stopped;
use mm_store::Quote;
use std::collections::{BTreeMap, BTreeSet, HashMap};

const HOUR: i64 = 3600;
const TOLD_RELEASES: &str = "alert:releases";
const TOLD_MARKETS: &str = "alert:markets";
/// A result from longer ago is old news.
const RELEASE_LATE: i64 = 24 * HOUR;
/// Congress reports filed within this many days count.
const REPORT_DAYS: i64 = 14;
/// A market counts as stressed from this chance on, and as calm again below the second. The gap
/// keeps one that hovers from being told over and over.
const STRESSED: f64 = 0.6;
const CALM: f64 = 0.3;

/// Short where people say it short: titles have little room.
fn place(code: &str) -> &str {
    match code {
        "US" | "NZ" => code,
        "GB" => "UK",
        "EU" => "Euro area",
        c => country(c),
    }
}

/// Congress reports give a range: "15k to 50k", or "over 50M".
fn worth(low: f64, high: f64) -> String {
    let short = |x: f64| if x >= 1e6 { format!("{}M", (x / 1e5).round() / 10.0) } else { format!("{}k", (x / 1e3).round()) };
    if high > low { format!("US${} to {}", short(low), short(high)) } else { format!("over US${}", short(low)) }
}

fn day_words(iso: &str) -> String {
    NaiveDate::parse_from_str(iso, "%Y-%m-%d").map_or_else(|_| iso.to_string(), |d| d.format("%-d %b").to_string())
}

/// One alert for each share a member traded in a report, however many lines it has: a key that
/// stays the same, and the alert.
fn congress_alerts(trades: &[Trade], scope: &BTreeSet<String>, p: &Prefs, since: &str, name: &dyn Fn(&str) -> String) -> Vec<(String, Alert)> {
    let mut all: BTreeMap<(String, String, String, bool), Vec<&Trade>> = BTreeMap::new();
    for t in trades.iter().filter(|t| t.filed.as_str() >= since && scope.contains(&t.symbol)) {
        let buy = match t.side {
            Side::Buy => true,
            Side::Sell => false,
            _ => continue,
        };
        if p.congress == "both" || p.congress == if buy { "buy" } else { "sell" } {
            all.entry((t.filed.clone(), t.doc.clone(), t.symbol.clone(), buy)).or_default().push(t);
        }
    }
    all.into_iter()
        .filter_map(|((filed, doc, symbol, buy), t)| {
            let (low, high) = t.iter().fold((0.0, 0.0), |(a, b), t| (a + t.low, b + t.high));
            // The reports' own steps start at a dollar over: 15,001.
            if high.max(low) < p.congress_min {
                return None;
            }
            let who = [t[0].party.as_str(), t[0].state.as_str()].into_iter().filter(|x| !x.is_empty()).collect::<Vec<_>>().join("-");
            let who = if who.is_empty() { t[0].member.clone() } else { format!("{} ({who})", t[0].member) };
            let last = t.iter().map(|t| t.traded.as_str()).max().unwrap_or("");
            Some((
                format!("congress|{doc}|{symbol}|{buy}"),
                Alert { kind: "congress".into(), title: format!("{who} {} {}", if buy { "bought" } else { "sold" }, name(&symbol)), body: format!("{symbol}, {} on {}, reported {}", worth(low, high), day_words(last), day_words(&filed)), symbol, ..Default::default() },
            ))
        })
        .collect()
}

/// Markets that turned stressed since last told, or calmed down. `told` holds the ones said to
/// be stressed; None the first time, when nothing is said about how things already are.
fn market_alerts(all: &[RegimeRead], told: &mut Option<BTreeSet<String>>, p: &Prefs) -> Vec<Alert> {
    let chance = |r: &RegimeRead| r.probs.get(2).copied();
    let Some(was) = told else {
        *told = Some(all.iter().filter(|r| chance(r).is_some_and(|c| c >= STRESSED)).map(|r| r.symbol.clone()).collect());
        return vec![];
    };
    let mut out = vec![];
    for r in all {
        let Some(c) = chance(r) else { continue };
        let swing = |i: usize| r.vol.get(i).map(|v| format!("{:.0}%", v * 100.0)).unwrap_or_default();
        let alert = |title: String, body: String| Alert { kind: "stress".into(), symbol: r.symbol.clone(), title, body, ..Default::default() };
        if c >= STRESSED && was.insert(r.symbol.clone()) {
            out.push(alert(format!("{} has turned stressed", r.name), format!("{:.0}% likely, from how it has been moving. In such spells it swings by about {} a year, against {} in calm ones", c * 100.0, swing(2), swing(0))));
        } else if c < CALM && was.remove(&r.symbol) && p.stress == "both" {
            out.push(alert(format!("{} has settled down", r.name), format!("The chance that it is still stressed is down to {:.0}%", c * 100.0)));
        }
    }
    out
}

/// The result of a release, in words; None when it isn't worth an alert.
fn release_alert(e: &Event, p: &Prefs, past: &[(String, String)]) -> Option<Alert> {
    let actual = e.actual.as_ref()?;
    let by = e.forecast.as_ref().and_then(|f| releases::surprise(actual, f, past));
    if by.is_none() && p.release != "all" && e.kind != Kind::Rates {
        return None;
    }
    let than = match by {
        Some(b) if b > 0.0 => ", higher than expected",
        Some(_) => ", lower than expected",
        None if e.forecast.is_some() => ", much as expected",
        None => "",
    };
    let body: Vec<String> = [e.period.as_ref().map(|x| format!("for {x}")), e.forecast.as_ref().map(|x| format!("expected {x}")), e.previous.as_ref().map(|x| format!("before {x}"))].into_iter().flatten().collect();
    Some(Alert { kind: "release".into(), title: format!("{}: {} {actual}{than}", place(&e.country), e.title), body: body.join(", "), ..Default::default() })
}

fn range_alert(symbol: &str, name: &str, d: &Drift, odds: u32) -> Alert {
    let often = match odds {
        80 => "4 weeks in 5",
        99 => "99 weeks in 100",
        _ => "19 weeks in 20",
    };
    Alert {
        kind: "range".into(),
        symbol: symbol.into(),
        title: format!("{name} is {} its forecast range", if d.now > d.high { "above" } else { "below" }),
        body: format!("{symbol} is at {}, {:+.1}% this week. The forecast made before Monday had it between {} and {} by now, {often}", price_text(d.now), (d.now / d.start - 1.0) * 100.0, price_text(d.low), price_text(d.high)),
        ..Default::default()
    }
}

fn stopped_alert(q: &Quote) -> Option<Alert> {
    let name = q.name.as_deref().unwrap_or(&q.symbol);
    let last = q.market_time.map(|t| nz_date(t).format("%-d %b %Y").to_string())?;
    let price = q.price.map(|p| format!(". Last price {}{}", price_text(p), q.currency.as_ref().map(|c| format!(" {c}")).unwrap_or_default())).unwrap_or_default();
    let (title, body) = match q.stopped? {
        Stopped::Gone => (format!("{name} is no longer listed"), format!("Yahoo no longer has {}: it was taken over, renamed or taken off the exchange{price}, from {last}", q.symbol)),
        Stopped::Quiet => (format!("{name} has stopped trading"), format!("{} has had no trades since {last}: halted, suspended or hardly ever traded{price}", q.symbol)),
        Stopped::Unknown => return None,
    };
    Some(Alert { kind: "stopped".into(), symbol: q.symbol.clone(), title, body, ..Default::default() })
}

impl Service {
    /// Followed shares that no longer trade, by a key each.
    pub(crate) fn stopped_shares(&self, scope: &BTreeSet<String>) -> Vec<(String, Alert)> {
        let quotes = self.store().quotes().unwrap_or_default();
        quotes.iter().filter(|q| scope.contains(&q.symbol)).filter_map(|q| Some((format!("stopped|{}|{:?}", q.symbol, q.stopped?), stopped_alert(q)?))).collect()
    }

    /// Results of economic releases that came in since the last look. Each is told once.
    pub fn release_alerts(&self) -> Vec<Alert> {
        let p = self.alert_prefs();
        if !p.on("release") {
            return vec![];
        }
        let now = Utc::now().timestamp();
        let today = nz_date(now);
        // Figure -> the date of the last one told.
        let mut told: BTreeMap<String, NaiveDate> = self.saved_json(TOLD_RELEASES);
        let around = self.store().events_between(&(today - Duration::days(3)).to_string(), &(today + Duration::days(1)).to_string()).unwrap_or_default();
        let counts = |c: &str| p.release_where == "ALL" || p.release_where.split(',').any(|w| w == c);
        let mut out = vec![];
        for e in merge(around).into_iter().filter(|e| e.symbol.is_none() && e.impact >= 3 && matches!(e.kind, Kind::Data | Kind::Rates) && e.actual.is_some() && counts(&e.country)) {
            if !e.at.is_some_and(|at| (0..RELEASE_LATE).contains(&(now - at))) {
                continue;
            }
            // Two feeds can put one release a day apart.
            let key = format!("{}|{}", e.country, e.title);
            if told.get(&key).is_some_and(|d| (e.date - *d).num_days().abs() < 3) {
                continue;
            }
            let past: Vec<(String, String)> = self.release_history(&e.country, &e.title).past.into_iter().filter(|x| x.date < e.date).filter_map(|x| Some((x.actual?, x.forecast?))).collect();
            told.insert(key, e.date);
            out.extend(release_alert(&e, &p, &past));
        }
        told.retain(|_, d| (today - *d).num_days() < 30);
        self.save_json(TOLD_RELEASES, &told);
        self.log_alerts(&out);
        out
    }

    /// Congress members' trades in followed shares, by a key each.
    pub(crate) fn followed_congress(&self, p: &Prefs, scope: &BTreeSet<String>) -> Vec<(String, Alert)> {
        // The law allows 45 days to report; some take longer.
        let today = Utc::now().date_naive();
        let trades = self.store().congress(&(today - Duration::days(200)).to_string(), None).unwrap_or_default();
        let name = |s: &str| self.store().quote(s).ok().flatten().and_then(|q| q.name).unwrap_or_else(|| s.to_string());
        congress_alerts(&trades, scope, p, &(today - Duration::days(REPORT_DAYS)).to_string(), &name)
    }

    pub(crate) fn stressed_markets(&self, p: &Prefs) -> Vec<Alert> {
        let mut told: Option<BTreeSet<String>> = self.saved_json(TOLD_MARKETS);
        let out = market_alerts(&self.regime_view(), &mut told, p);
        self.save_json(TOLD_MARKETS, &told);
        out
    }

    /// Shares now outside the range that this week's forecast gave them, by a key for the week.
    pub(crate) fn left_ranges(&self, p: &Prefs, scope: &BTreeSet<String>) -> Vec<(String, Alert)> {
        let now = Utc::now().timestamp();
        let quotes: HashMap<String, Quote> = self.store().quotes().unwrap_or_default().into_iter().map(|q| (q.symbol.clone(), q)).collect();
        let mut out = vec![];
        for s in scope {
            let Some((q, price)) = quotes.get(s).filter(|q| fresh(q, now)).and_then(|q| Some((q, q.price?))) else { continue };
            let Some(d) = self.drift(s, price, q.market_time.unwrap_or(now), p.range_odds) else { continue };
            if d.now < d.low || d.now > d.high {
                out.push((format!("range|{s}|{}", d.week), range_alert(s, q.name.as_deref().unwrap_or(s), &d, p.range_odds)));
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mm_store::Store;

    fn trade(member: &str, symbol: &str, side: Side, low: f64, high: f64, filed: &str, doc: &str) -> Trade {
        Trade { chamber: "House".into(), member: member.into(), state: "CA".into(), party: "D".into(), ticker: symbol.into(), symbol: symbol.into(), asset: "Example".into(), side, partial: false, owner: "Self".into(), traded: "2031-01-03".into(), filed: filed.into(), low, high, doc: doc.into() }
    }

    #[test]
    fn a_report_is_one_alert_for_each_share() {
        let all = [
            trade("Jane Example", "ZZZQ", Side::Buy, 1_001.0, 15_000.0, "2031-01-20", "a"),
            trade("Jane Example", "ZZZQ", Side::Buy, 15_001.0, 50_000.0, "2031-01-20", "a"),
            trade("Jane Example", "ZZZQ", Side::Sell, 1_001.0, 15_000.0, "2031-01-20", "a"),
            trade("Jane Example", "ZZZR", Side::Buy, 1e6, 5e6, "2031-01-20", "a"),
            trade("John Example", "ZZZQ", Side::Buy, 1e6, 5e6, "2030-12-20", "b"),
        ];
        let scope: BTreeSet<String> = ["ZZZQ".to_string()].into();
        let told = |p: &Prefs| congress_alerts(&all, &scope, p, "2031-01-10", &|_| "Example".into()).into_iter().map(|x| (x.0, x.1.title, x.1.body)).collect::<Vec<_>>();
        let buys = ("congress|a|ZZZQ|true".to_string(), "Jane Example (D-CA) bought Example".to_string(), "ZZZQ, US$16k to 65k on 3 Jan, reported 20 Jan".to_string());
        assert_eq!(told(&Prefs { congress_min: 20_000.0, ..Default::default() }), std::slice::from_ref(&buys));
        assert_eq!(told(&Prefs { congress: "buy".into(), congress_min: 0.0, ..Default::default() }), [buys]);
        assert_eq!(told(&Prefs { congress_min: 0.0, ..Default::default() }).len(), 2);
        assert_eq!(worth(5e7, 5e7), "over US$50M");
    }

    #[test]
    fn a_stopped_share_in_words() {
        let q = |stopped| Quote { symbol: "ZZZQ.NZ".into(), name: Some("Example".into()), price: Some(1.5), currency: Some("NZD".into()), market_time: Some(1_928_027_520), stopped, ..Default::default() };
        let a = stopped_alert(&q(Some(Stopped::Gone))).unwrap();
        assert_eq!((a.title.as_str(), a.body.as_str()), ("Example is no longer listed", "Yahoo no longer has ZZZQ.NZ: it was taken over, renamed or taken off the exchange. Last price 1.50 NZD, from 5 Feb 2031"));
        assert!(stopped_alert(&q(Some(Stopped::Quiet))).unwrap().body.contains("no trades since 5 Feb 2031"));
        assert!(stopped_alert(&q(Some(Stopped::Unknown))).is_none() && stopped_alert(&q(None)).is_none());
    }

    fn market(symbol: &str, stressed: f64) -> RegimeRead {
        RegimeRead { symbol: symbol.into(), name: "Example".into(), state: 0, probs: vec![0.0, 1.0 - stressed, stressed], days_in: 1, ret: vec![], vol: vec![0.1, 0.15, 0.32], stay: vec![], strip: vec![], last_day: 0, last_close: 1.0, years: 1.0, note: None }
    }

    #[test]
    fn a_market_is_told_when_it_turns() {
        let (mut told, p) = (None, Prefs { stress: "both".into(), ..Default::default() });
        // How things are the first time is no news.
        assert!(market_alerts(&[market("^A", 0.9), market("^B", 0.1)], &mut told, &p).is_empty());
        let a = market_alerts(&[market("^A", 0.9), market("^B", 0.7)], &mut told, &p);
        assert_eq!((a.len(), a[0].symbol.as_str(), a[0].title.as_str()), (1, "^B", "Example has turned stressed"));
        assert!(a[0].body.contains("about 32% a year, against 10%"));
        // Hovering says nothing; settling down is said when asked for.
        assert!(market_alerts(&[market("^A", 0.5), market("^B", 0.65)], &mut told, &p).is_empty());
        assert_eq!(market_alerts(&[market("^A", 0.2)], &mut told, &p)[0].title, "Example has settled down");
        assert!(market_alerts(&[market("^B", 0.2)], &mut told, &Prefs::default()).is_empty());
        assert_eq!(market_alerts(&[market("^B", 0.8)], &mut told, &Prefs::default()).len(), 1);
    }

    fn release(country: &str, title: &str, kind: Kind, hours: i64, actual: Option<&str>, forecast: Option<&str>) -> Event {
        let at = Utc::now().timestamp() - hours * HOUR;
        let mut e = Event::new(nz_date(at), country, title, kind, 3, releases::SOURCE);
        e.at = Some(at);
        e.actual = actual.map(Into::into);
        e.forecast = forecast.map(Into::into);
        e
    }

    #[test]
    fn releases_are_told_once_when_they_surprise() {
        let s = Service::with_store(Store::open_in_memory().unwrap(), std::env::temp_dir());
        s.store()
            .put_events(&[
                release("US", "Example Index m/m", Kind::Data, 2, Some("0.4%"), Some("0.3%")),
                release("US", "Example Sales m/m", Kind::Data, 2, Some("0.3%"), Some("0.3%")),
                release("NZ", "Example Cash Rate", Kind::Rates, 1, Some("2.25%"), Some("2.25%")),
                release("US", "Example Orders m/m", Kind::Data, 40, Some("0.9%"), Some("0.3%")),
                release("DE", "Example Output m/m", Kind::Data, 2, Some("0.9%"), Some("0.3%")),
                release("US", "Example Jobs", Kind::Data, 1, None, Some("150K")),
            ])
            .unwrap();
        let mut a: Vec<String> = s.release_alerts().into_iter().map(|a| a.title).collect();
        a.sort();
        assert_eq!(a, ["NZ: Example Cash Rate 2.25%, much as expected", "US: Example Index m/m 0.4%, higher than expected"]);
        assert!(s.release_alerts().is_empty());
        assert_eq!(s.alerts_view().log.len(), 2);
        s.save_alert_prefs(Prefs { release: "all".into(), release_where: "all".into(), ..Default::default() });
        // What was looked at once and passed over isn't brought up later.
        assert_eq!(s.release_alerts().into_iter().map(|a| a.title).collect::<Vec<_>>(), ["Germany: Example Output m/m 0.9%, higher than expected"]);
    }

    #[test]
    fn a_range_left_in_words() {
        let d = Drift { week: 1, start: 100.0, now: 112.0, low: 94.0, high: 106.5 };
        let a = range_alert("ZZZQ", "Example", &d, 95);
        assert_eq!(a.title, "Example is above its forecast range");
        assert_eq!(a.body, "ZZZQ is at 112.00, +12.0% this week. The forecast made before Monday had it between 94.00 and 106.50 by now, 19 weeks in 20");
    }

    /// Against the real sources: `cargo test -p mm-service live_around -- --ignored --nocapture`.
    #[tokio::test]
    #[ignore]
    async fn live_around() {
        let s = Service::with_store(Store::open_in_memory().unwrap(), std::env::temp_dir());
        println!("{} calendar lines", s.sync_economy().await + s.sync_releases().await);
        s.save_alert_prefs(Prefs { release: "all".into(), release_where: "all".into(), ..Default::default() });
        s.release_alerts().iter().for_each(|a| println!("{} | {}", a.title, a.body));
        for m in s.regime_symbols() {
            let _ = s.ensure_daily(&m).await;
        }
        let t = std::time::Instant::now();
        let all = s.regime_view();
        println!("regimes took {:?}", t.elapsed());
        all.iter().for_each(|r| println!("{:14} {:?} {} days, swings {:?}", r.name, r.probs, r.days_in, r.vol));
        market_alerts(&all, &mut Some(BTreeSet::new()), &Prefs::default()).iter().for_each(|a| println!("{} | {}", a.title, a.body));
    }
}

//! The Crowd page: what other people are buying, borrowing and paying to be safe from, each
//! measure beside its own past, and what shares did after it had been that far out. The job here
//! also fetches what that and the pages about positions and short selling need.

use crate::Service;
use anyhow::Result;
use chrono::{DateTime, NaiveDate, Timelike, Utc};
use mm_core::bars::trading_day;
use mm_core::crowd::{change_over, inflow, joined, look, stepped, Look, Points, Step};
use mm_core::hours::{exchange_of, is_open};
use mm_core::options::Sides;
use mm_core::positions::{followed, weekly, Past, Tested, MARKETS};
use mm_sources::fred;
use serde::{Deserialize, Serialize};
use std::time::Duration;

/// Daily readings that can only be had on the day itself, so they are also in the backup.
const KEPT: &str = "crowd:kept";
/// The fund whose options stand for the whole market.
const FUND: &str = "SPY";
/// Its options that run out within this many days are counted: most of what is traded.
const NEAR: i64 = 45;
const HOUR: i64 = 3600;
const PAUSE: Duration = Duration::from_millis(400);

/// The extra interest companies with a middling credit rating pay over the US government, daily.
const SPREAD: &str = "BAA10Y";
/// What people owe their brokers for shares bought on borrowed money, by quarter.
const BORROWED: &str = "BOGZ1FL663067003Q";
/// The shares US mutual funds and exchange-traded funds bought less those they sold, by quarter,
/// and what they held. They buy when people put money in, and sell when they take it out.
const BOUGHT: [&str; 2] = ["BOGZ1FU653064100Q", "BOGZ1FU563064100Q"];
const HELD: [&str; 2] = ["BOGZ1LM653064100Q", "BOGZ1FL563064100Q"];
/// What ordinary people keep in money market funds, by week.
const CASH: &str = "WRMFNS";

/// FRED's series that a measure is made of.
fn series_of(key: &str) -> Vec<&'static str> {
    match key {
        "credit" => vec![SPREAD],
        "margin" => vec![BORROWED],
        "flows" => [BOUGHT, HELD].concat(),
        "cash" => vec![CASH],
        _ => vec![],
    }
}

/// Prices the measures are made of. The daily history of each is topped up by the job here.
const PRICES: [&str; 6] = ["^VIX", "^VIX3M", "^SKEW", "HYG", "IEF", "^GSPC"];

#[derive(Debug, Clone, Default, PartialEq, Deserialize, Serialize)]
#[serde(default)]
pub(crate) struct Kept {
    /// Puts traded for each call in the S&P 500 fund.
    pub puts: Points,
    /// The average part of the 500 biggest US companies that is sold short, in percent.
    pub short_us: Points,
}

/// One measure. The page has the words for each key.
#[derive(Debug, Clone, Serialize)]
pub struct Gauge {
    pub key: &'static str,
    #[serde(flatten)]
    pub look: Look,
    /// How far back it is compared, in days.
    pub span: i64,
    /// What shares did after it had been in its top or bottom tenth.
    pub tested: Tested,
    pub source: &'static str,
}

#[derive(Debug, Clone, Serialize)]
pub struct CrowdView {
    pub gauges: Vec<Gauge>,
    /// Measures without figures yet, and why: "key" (needs FRED's), "soon", or what went wrong.
    pub missing: Vec<(&'static str, String)>,
}

/// How a measure is compared.
struct Rule {
    key: &'static str,
    step: Step,
    past: Past,
    /// Days until everyone can know it.
    late: i64,
    source: &'static str,
}

const YEARS10: Past = Past { most: 520, few: 104 };
const fn rule(key: &'static str, step: Step, past: Past, late: i64, source: &'static str) -> Rule {
    Rule { key, step, past, late, source }
}

const RULES: [Rule; 14] = [
    rule("big", Step::Week, Past { most: 156, few: 52 }, 4, "CFTC"),
    rule("hedge", Step::Week, Past { most: 156, few: 52 }, 4, "CFTC"),
    rule("small", Step::Week, Past { most: 156, few: 52 }, 4, "CFTC"),
    rule("flows", Step::Each, Past { most: 80, few: 20 }, 75, "the US Federal Reserve, by FRED"),
    // By week, but published once a month.
    rule("cash", Step::Week, YEARS10, 50, "the US Federal Reserve, by FRED"),
    rule("margin", Step::Each, Past { most: 80, few: 20 }, 75, "the US Federal Reserve, by FRED"),
    rule("vix", Step::Week, YEARS10, 1, "Yahoo"),
    rule("term", Step::Week, YEARS10, 1, "Yahoo"),
    rule("skew", Step::Week, YEARS10, 1, "Yahoo"),
    rule("puts", Step::Each, Past { most: 250, few: 40 }, 1, "Yahoo"),
    rule("credit", Step::Week, YEARS10, 1, "Moody's, by FRED"),
    rule("junk", Step::Week, YEARS10, 1, "Yahoo"),
    rule("short_us", Step::Each, Past { most: 72, few: 12 }, 10, "Yahoo"),
    rule("short_au", Step::Week, Past { most: 156, few: 26 }, 6, "ASIC"),
];

/// Whether New York has shut for the day, so that a day's trading is all in.
fn after_close(now: DateTime<Utc>) -> bool {
    let ny = now.with_timezone(&chrono_tz::America::New_York);
    let shut = !is_open(&exchange_of(FUND), now);
    // Options trade a quarter of an hour longer, and Yahoo's figures come as late again.
    shut && !(ny.hour() == 16 && ny.minute() < 40)
}

/// FRED dates a quarter by its first day, and these figures are of its last.
fn at_the_end(quarters: Points) -> Points {
    let end = |d: i64| {
        let first = NaiveDate::default() + chrono::Duration::days(d);
        first.checked_add_months(chrono::Months::new(3)).map_or(d, |e| e.signed_duration_since(NaiveDate::default()).num_days() - 1)
    };
    quarters.into_iter().map(|(d, v)| (end(d), v)).collect()
}

impl Service {
    /// Adds a reading for a day to one of the lists kept.
    pub(crate) fn keep_reading(&self, list: impl Fn(&mut Kept) -> &mut Points, day: i64, value: f64) {
        let mut k: Kept = self.saved_json(KEPT);
        let v = list(&mut k);
        v.retain(|p| p.0 != day);
        v.push((day, value));
        v.sort_by_key(|p| p.0);
        self.save_json(KEPT, &k);
    }

    /// Everything the pages about other people's money need, each when it is due. Returns how much
    /// is new.
    pub async fn sync_crowd(&self) -> usize {
        let mut n = self.sync_positions().await;
        n += self.sync_us_shorts().await.unwrap_or(0);
        n += usize::from(self.sync_puts().await.unwrap_or(false));
        n += self.sync_borrowing().await;
        for s in PRICES.iter().copied().chain(MARKETS.iter().map(|m| m.symbol)) {
            n += usize::from(self.ensure_daily(s).await.unwrap_or(false));
        }
        n
    }

    /// Whether something is to be asked for now; notes that it was.
    fn ask_now(&self, key: &str, every: i64) -> bool {
        let at = Utc::now().timestamp();
        let due = self.store().fetched_at(key).ok().flatten().is_none_or(|t| at - t >= every);
        if due {
            let _ = self.store().mark_fetch(key, at);
        }
        due
    }

    /// Puts and calls traded in the S&P 500 fund today, once a day after the close.
    async fn sync_puts(&self) -> Result<bool> {
        let now = Utc::now();
        if !after_close(now) || !self.ask_now("crowd:puts", HOUR) {
            return Ok(false);
        }
        let Some(session) = self.yahoo_session().await else { return Ok(false) };
        let first = session.chain(FUND, None).await?;
        let Some(day) = first.price_at.map(trading_day) else { return Ok(false) };
        if self.saved_json::<Kept>(KEPT).puts.last().is_some_and(|p| p.0 >= day) {
            return Ok(false);
        }
        let mut s = Sides::default();
        for e in first.expiries.iter().filter(|e| **e < now.timestamp() + NEAR * 86_400) {
            let c = session.chain(FUND, Some(*e)).await?;
            s.add(&c.calls, &c.puts);
            tokio::time::sleep(PAUSE).await;
        }
        if let Some(x) = s.traded() {
            self.keep_reading(|k| &mut k.puts, day, x);
        }
        Ok(s.traded().is_some())
    }

    /// FRED's series for this page. They only come with a FRED key.
    async fn sync_borrowing(&self) -> usize {
        let Some(key) = self.fred_key() else { return 0 };
        let mut n = 0;
        for series in RULES.iter().flat_map(|r| series_of(r.key)) {
            if !self.ask_now(&format!("crowd:{series}"), 12 * HOUR) {
                continue;
            }
            match fred::fetch(&self.client, series, Some(&key)).await {
                Ok(p) => {
                    let p: Vec<(String, f64)> = p.into_iter().map(|(d, v)| (d.to_string(), v)).collect();
                    n += usize::from(self.store().save_series(series, &p).is_ok());
                    self.save_json(&format!("crowd:problem:{series}"), &None::<String>);
                }
                Err(e) => {
                    let _ = self.store().mark_fetch(&format!("crowd:{series}"), Utc::now().timestamp() - 11 * HOUR);
                    self.save_json(&format!("crowd:problem:{series}"), &Some(crate::positions::in_short(e)));
                }
            }
            tokio::time::sleep(PAUSE).await;
        }
        n
    }

    fn fred_key(&self) -> Option<String> {
        self.store().setting("fred_api_key").ok().flatten().map(|k| k.trim().to_string()).filter(|k| !k.is_empty())
    }

    fn fred_points(&self, series: &str) -> Points {
        let day = |s: &str| s.parse::<NaiveDate>().ok().map(|d| d.signed_duration_since(NaiveDate::default()).num_days());
        self.store().series(series).unwrap_or_default().into_iter().filter_map(|(d, v)| Some((day(&d)?, v))).collect()
    }

    fn closes_of(&self, symbol: &str) -> Points {
        self.daily_closes(symbol, 40 * 366)
    }

    /// Every figure of one measure there is.
    fn measured(&self, key: &str) -> Points {
        let futures = |group: usize| weekly(&self.held_in("13874+")).into_iter().map(|(day, nets)| (day, nets[group])).collect();
        match key {
            "big" => futures(0),
            "hedge" => futures(1),
            "small" => futures(4),
            // Both kinds of fund together, over a year.
            "flows" => {
                let both = |s: [&str; 2]| joined(&self.fred_points(s[0]), &self.fred_points(s[1]), |a, b| a + b);
                at_the_end(inflow(&both(BOUGHT), &both(HELD), 4))
            }
            "cash" => change_over(&self.fred_points(CASH), 91),
            // Over a year.
            "margin" => at_the_end(change_over(&self.fred_points(BORROWED), 360)),
            "vix" => self.closes_of("^VIX"),
            "term" => joined(&self.closes_of("^VIX"), &self.closes_of("^VIX3M"), |a, b| a / b),
            "skew" => self.closes_of("^SKEW"),
            "puts" => self.saved_json::<Kept>(KEPT).puts,
            "credit" => self.fred_points(SPREAD),
            // How far risky companies' bonds fell behind the government's over three months.
            "junk" => joined(&change_over(&self.closes_of("HYG"), 91), &change_over(&self.closes_of("IEF"), 91), |a, b| a - b),
            "short_us" => self.saved_json::<Kept>(KEPT).short_us,
            "short_au" => self.asx_average(),
            _ => Points::new(),
        }
    }

    pub fn crowd_view(&self) -> CrowdView {
        let shares = self.store().bars("^GSPC", "1d", None).unwrap_or_default();
        let mut v = CrowdView { gauges: vec![], missing: vec![] };
        for r in &RULES {
            let all = self.measured(r.key);
            let Some(look) = look(&all, r.step, r.past) else {
                let series = series_of(r.key);
                let why = match r.key {
                    _ if !series.is_empty() && self.fred_key().is_none() => "key".into(),
                    _ if !series.is_empty() => series.iter().find_map(|s| self.saved_json::<Option<String>>(&format!("crowd:problem:{s}"))).unwrap_or_else(|| "soon".into()),
                    "big" | "hedge" | "small" => self.saved_json::<Option<String>>("cftc:problem").unwrap_or_else(|| "soon".into()),
                    _ => "soon".into(),
                };
                v.missing.push((r.key, why));
                continue;
            };
            let tested = followed(&stepped(&all, r.step), r.late, r.past, &shares, false);
            let span = look.day - look.trail.first().map_or(look.day, |p| p.0);
            v.gauges.push(Gauge { key: r.key, look, span, tested, source: r.source });
        }
        // Two measures of one thing: the second stands in while the first has no figures.
        if v.gauges.iter().any(|g| g.key == "credit") {
            v.gauges.retain(|g| g.key != "junk");
        } else if v.gauges.iter().any(|g| g.key == "junk") {
            v.missing.retain(|m| m.0 != "credit" || m.1 == "key");
        }
        v.missing.retain(|m| m.0 != "junk" && m.0 != "short_au");
        v
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;
    use mm_core::Bar;
    use mm_store::Store;
    use std::path::PathBuf;

    fn service() -> Service {
        Service::with_store(Store::open_in_memory().unwrap(), PathBuf::from("/tmp"))
    }

    /// Daily closes up to today, `f` of how many days ago.
    fn put(svc: &Service, symbol: &str, days: i64, f: impl Fn(i64) -> f64) {
        let today = Utc::now().timestamp().div_euclid(86_400);
        let bars: Vec<Bar> = (0..days).rev().map(|ago| { let c = f(ago); Bar::new((today - ago) * 86_400, c, c, c, c, 0.0) }).collect();
        svc.store().put_bars(symbol, "1d", &bars).unwrap();
    }

    #[test]
    fn each_measure_beside_its_past() {
        let svc = service();
        assert!(svc.crowd_view().gauges.is_empty());
        put(&svc, "^GSPC", 1500, |ago| 5000.0 - ago as f64);
        put(&svc, "^VIX", 1500, |ago| if ago == 0 { 45.0 } else { 15.0 + (ago % 7) as f64 });
        put(&svc, "^VIX3M", 1500, |_| 20.0);
        put(&svc, "HYG", 1500, |ago| 80.0 - ago as f64 * 0.001);
        put(&svc, "IEF", 1500, |_| 90.0);
        let v = svc.crowd_view();
        let of = |v: &CrowdView, k: &str| v.gauges.iter().find(|g| g.key == k).cloned();
        let vix = of(&v, "vix").unwrap();
        assert_eq!((vix.look.value, vix.look.place), (45.0, Some(1.0)));
        assert!((of(&v, "term").unwrap().look.value - 2.25).abs() < 1e-9);
        assert!(of(&v, "junk").is_some() && of(&v, "credit").is_none());
        let why = |v: &CrowdView, k: &str| v.missing.iter().find(|m| m.0 == k).map(|m| m.1.clone());
        assert_eq!((why(&v, "credit").as_deref(), why(&v, "margin").as_deref(), why(&v, "big").as_deref()), (Some("key"), Some("key"), Some("soon")));

        // With FRED's figures the stand-in goes.
        let day = |ago: i64| (Utc::now().date_naive() - chrono::Duration::days(ago)).to_string();
        svc.store().save_series(SPREAD, &(0..1500).rev().map(|a| (day(a), 2.0)).collect::<Vec<_>>()).unwrap();
        svc.store().save_series(BORROWED, &(0..40).rev().map(|q| (day(q * 91 + 60), 1000.0 * 1.02f64.powi(40 - q as i32))).collect::<Vec<_>>()).unwrap();
        for (s, x) in BOUGHT.iter().chain(&HELD).zip([-30.0, 40.0, 700.0, 300.0]) {
            svc.store().save_series(s, &(0..40).rev().map(|q| (day(q * 91 + 60), x)).collect::<Vec<_>>()).unwrap();
        }
        svc.store().save_series(CASH, &(0..200).rev().map(|w| (day(w * 7), 3000.0)).collect::<Vec<_>>()).unwrap();
        let v = svc.crowd_view();
        // Ten more a quarter than went out, for every thousand held.
        assert!((of(&v, "flows").unwrap().look.value - 4.0).abs() < 1e-9 && of(&v, "cash").unwrap().look.value == 0.0);
        assert!(v.missing.iter().all(|m| m.1 != "key"));
        assert!(of(&v, "junk").is_none() && of(&v, "credit").unwrap().look.place == Some(0.5));
        assert!((of(&v, "margin").unwrap().look.value - 8.2).abs() < 0.1);
    }

    #[test]
    fn readings_are_kept_by_day() {
        let svc = service();
        for (d, x) in [(11, 1.1), (10, 1.0), (11, 1.2)] {
            svc.keep_reading(|k| &mut k.puts, d, x);
        }
        svc.keep_reading(|k| &mut k.short_us, 10, 3.0);
        assert_eq!(svc.saved_json::<Kept>(KEPT), Kept { puts: vec![(10, 1.0), (11, 1.2)], short_us: vec![(10, 3.0)] });
    }

    #[test]
    fn a_quarter_is_dated_by_its_last_day() {
        let day = |y, m, d| NaiveDate::from_ymd_opt(y, m, d).unwrap().signed_duration_since(NaiveDate::default()).num_days();
        assert_eq!(at_the_end(vec![(day(2031, 1, 1), 1.0), (day(2031, 10, 1), 2.0)]), [(day(2031, 3, 31), 1.0), (day(2031, 12, 31), 2.0)]);
    }

    #[test]
    fn a_days_trading_is_all_in() {
        // Winter: New York is five hours behind.
        let at = |d, h, m| after_close(Utc.with_ymd_and_hms(2031, 1, d, h, m, 0).unwrap());
        // The 8th was a Wednesday.
        assert!(!at(8, 20, 0) && !at(8, 21, 15) && at(8, 21, 45) && at(9, 9, 0));
    }

    /// The real figures: `cargo test -p mm-service live_crowd -- --ignored --nocapture`. FRED's
    /// come with FRED_KEY set.
    #[tokio::test]
    #[ignore]
    async fn live_crowd() {
        let svc = service();
        if let Ok(k) = std::env::var("FRED_KEY") {
            svc.store().set_setting("fred_api_key", &k).unwrap();
        }
        println!("puts {:?}, US short selling {:?}", svc.sync_puts().await, svc.sync_us_shorts().await);
        println!("{} new, {:?}", svc.sync_crowd().await, svc.problems);
        let v = svc.crowd_view();
        for g in &v.gauges {
            println!("{:9} {:8.2} month before {:.2?} place {:.2?}, {} points over {} days", g.key, g.look.value, g.look.before, g.look.place, g.look.trail.len(), g.span);
            println!("          after high {:.3?}\n          after low {:.3?}\n          usual {:.3?}", g.tested.high, g.tested.low, g.tested.usual);
        }
        println!("{:?}", v.missing);
    }
}

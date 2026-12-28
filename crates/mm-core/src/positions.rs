//! Who holds the bets on the big markets: the positions in US futures that the regulator (CFTC)
//! publishes by type of trader. A group's bet is its longs less its shorts as a share of all
//! contracts, and is set against its own past three years: whether a level is unusual differs
//! from market to market.

use crate::bars::{trading_day, Bar};
use serde::{Deserialize, Serialize};

/// The CFTC's two reports sort traders differently: markets in money, and markets in things.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Report {
    Financial,
    Commodity,
}

pub struct Market {
    /// The CFTC's code for the contract.
    pub code: &'static str,
    pub name: &'static str,
    pub group: &'static str,
    pub report: Report,
    /// Yahoo's symbol for its price, and whether that runs the other way (yen per dollar).
    pub symbol: &'static str,
    pub upside_down: bool,
}

const fn m(code: &'static str, name: &'static str, group: &'static str, report: Report, symbol: &'static str) -> Market {
    Market { code, name, group, report, symbol, upside_down: false }
}

use Report::{Commodity, Financial};
/// "Consolidated" codes (with a +) add the small-sized contracts to the big ones.
pub const MARKETS: &[Market] = &[
    m("13874+", "S&P 500", "Shares", Financial, "^GSPC"),
    m("20974+", "Nasdaq-100", "Shares", Financial, "NQ=F"),
    m("239742", "US small companies", "Shares", Financial, "^RUT"),
    m("244042", "Emerging markets", "Shares", Financial, "EEM"),
    m("043602", "US 10-year bonds", "Bonds", Financial, "IEF"),
    m("020601", "US long bonds", "Bonds", Financial, "TLT"),
    m("112741", "NZ dollar", "Currencies", Financial, "NZDUSD=X"),
    m("232741", "Australian dollar", "Currencies", Financial, "AUDUSD=X"),
    m("099741", "Euro", "Currencies", Financial, "EURUSD=X"),
    m("096742", "British pound", "Currencies", Financial, "GBPUSD=X"),
    Market { upside_down: true, ..m("097741", "Japanese yen", "Currencies", Financial, "JPY=X") },
    m("133741", "Bitcoin", "Crypto", Financial, "BTC-USD"),
    m("088691", "Gold", "Commodities", Commodity, "GC=F"),
    m("084691", "Silver", "Commodities", Commodity, "SI=F"),
    m("085692", "Copper", "Commodities", Commodity, "HG=F"),
    m("067651", "Oil", "Commodities", Commodity, "CL=F"),
    m("023651", "Natural gas", "Commodities", Commodity, "NG=F"),
];

pub fn market(code: &str) -> Option<&'static Market> {
    MARKETS.iter().find(|m| m.code == code)
}

/// The groups in the order [`Held::nets`] has them.
pub const GROUPS: usize = 5;
pub fn groups(r: Report) -> [&'static str; GROUPS] {
    match r {
        Financial => ["Pension and other big funds", "Hedge funds", "Banks and dealers", "Other big traders", "Small traders"],
        Commodity => ["Hedge funds", "Producers and users", "Banks and dealers", "Other big traders", "Small traders"],
    }
}

/// One report on one market.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Held {
    /// The day the positions were counted (days since 1970).
    pub day: i64,
    /// All contracts open.
    pub open: f64,
    pub long: [f64; GROUPS],
    pub short: [f64; GROUPS],
}

/// A week, counted from Monday.
fn week(day: i64) -> i64 {
    (day + 3).div_euclid(7)
}

/// The last report of each week. They came weekly until December 2026 and twice a week since, and
/// a week should count once.
fn by_week(all: &[Held]) -> Vec<&Held> {
    let mut out: Vec<&Held> = Vec::new();
    for h in all {
        match out.last_mut() {
            Some(l) if week(l.day) == week(h.day) => *l = h,
            _ => out.push(h),
        }
    }
    out
}

/// A quarter of weekly reports.
const USUAL: usize = 13;

/// Every group's bet week by week: longs less shorts, as percent of the contracts usually open.
/// Usually, because every quarter there are a few weeks when traders swap contracts that run out
/// for later ones. Both are open then, so a bet that hasn't changed would look smaller.
pub fn weekly(all: &[Held]) -> Vec<(i64, [f64; GROUPS])> {
    let weeks = by_week(all);
    weeks
        .iter()
        .enumerate()
        .map(|(i, h)| {
            let mut open: Vec<f64> = weeks[(i + 1).saturating_sub(USUAL)..=i].iter().map(|w| w.open).collect();
            open.sort_by(f64::total_cmp);
            let usual = (open[(open.len() - 1) / 2] + open[open.len() / 2]) / 2.0;
            (h.day, std::array::from_fn(|g| (h.long[g] - h.short[g]) / usual * 100.0))
        })
        .collect()
}

/// Three years of weeks to compare with, and the fewest that say something.
const PAST: usize = 156;
const FEW: usize = 52;
/// The outer tenth at either end is unusual.
pub const HIGH: f64 = 0.9;
pub const LOW: f64 = 0.1;

/// Where the last value sits among the ones of the past `past` before it: 0 the lowest, 1 the
/// highest.
pub fn place(values: &[f64], past: usize, few: usize) -> Option<f64> {
    let (now, before) = values.split_last()?;
    let before = &before[before.len().saturating_sub(past)..];
    if before.len() < few {
        return None;
    }
    let (under, same) = before.iter().fold((0.0, 0.0), |(u, s), v| if v < now { (u + 1.0, s) } else if v == now { (u, s + 1.0) } else { (u, s) });
    Some((under + same / 2.0) / before.len() as f64)
}

/// One group in one market now.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Bet {
    pub long: f64,
    pub short: f64,
    /// Percent of the contracts usually open, longs less shorts.
    pub net: f64,
    /// Points more or fewer than about a week and four weeks before.
    pub week: Option<f64>,
    pub month: Option<f64>,
    pub place: Option<f64>,
}

/// What stood `days` before the last one, give or take.
fn before(points: &[(i64, f64)], days: i64) -> Option<f64> {
    let last = points.last()?.0;
    let i = points.partition_point(|p| p.0 <= last - days + 1);
    points.get(i.checked_sub(1)?).filter(|p| p.0 >= last - days - 10).map(|p| p.1)
}

/// Every group's bet in the newest report.
pub fn now(all: &[Held]) -> Option<[Bet; GROUPS]> {
    let last = all.last()?;
    let weeks = weekly(all);
    let nets = weeks.last()?.1;
    Some(std::array::from_fn(|i| {
        let trail: Vec<(i64, f64)> = weeks.iter().map(|w| (w.0, w.1[i])).collect();
        let values: Vec<f64> = trail.iter().map(|p| p.1).collect();
        Bet {
            long: last.long[i],
            short: last.short[i],
            net: nets[i],
            week: before(&trail, 7).map(|b| nets[i] - b),
            month: before(&trail, 28).map(|b| nets[i] - b),
            place: place(&values, PAST, FEW),
        }
    }))
}

/// What a market did after a group's bet had been unusual.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct After {
    /// Separate times: weeks in a row count once.
    pub times: usize,
    /// The average change over the next 4 and 13 weeks, as fractions, and how often it rose.
    pub month: f64,
    pub quarter: f64,
    pub rose: f64,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Tested {
    pub high: Option<After>,
    pub low: Option<After>,
    /// Any week in the same years.
    pub usual: Option<After>,
}

/// Days between two times that count as separate ones.
const APART: i64 = 91;
/// Days from counting the positions to everyone knowing them.
const KNOWN_AFTER: i64 = 4;
/// Fewer times than this are not worth an average.
const TIMES: usize = 5;

/// How far back a figure is compared with itself, and the fewest that say something.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Past {
    pub most: usize,
    pub few: usize,
}

/// The price changes that followed when a figure (by day, oldest first) entered the top or the
/// bottom tenth of its own past. Measured from the first close `known_after` days later, when
/// it was out for everyone to see.
pub fn followed(values: &[(i64, f64)], known_after: i64, past: Past, prices: &[Bar], upside_down: bool) -> Tested {
    let only: Vec<f64> = values.iter().map(|v| v.1).collect();
    let closes: Vec<(i64, f64)> = prices.iter().filter(|b| b.c > 0.0).map(|b| (trading_day(b.t), if upside_down { 1.0 / b.c } else { b.c })).collect();
    let from = |day: i64, days: i64| -> Option<f64> {
        let start = day + known_after;
        let a = closes.get(closes.partition_point(|c| c.0 < start)).filter(|c| c.0 < start + 7)?;
        let b = closes.get(closes.partition_point(|c| c.0 < a.0 + days)).filter(|c| c.0 < a.0 + days + 7)?;
        Some(b.1 / a.1 - 1.0)
    };
    let sum = |v: &[(f64, f64)]| {
        let n = v.len() as f64;
        (v.len() >= TIMES).then(|| After { times: v.len(), month: v.iter().map(|x| x.0).sum::<f64>() / n, quarter: v.iter().map(|x| x.1).sum::<f64>() / n, rose: v.iter().filter(|x| x.1 > 0.0).count() as f64 / n })
    };
    let (mut high, mut low, mut any) = (vec![], vec![], vec![]);
    let (mut last_high, mut last_low) = (None, None);
    for (i, (day, _)) in values.iter().enumerate() {
        let Some(p) = place(&only[..=i], past.most, past.few) else { continue };
        let Some(x) = from(*day, 28).zip(from(*day, 91)) else { continue };
        any.push(x);
        for (is, list, last) in [(p >= HIGH, &mut high, &mut last_high), (p <= LOW, &mut low, &mut last_low)] {
            if is && last.is_none_or(|l| day - l >= APART) {
                list.push(x);
                *last = Some(*day);
            }
        }
    }
    Tested { high: sum(&high), low: sum(&low), usual: sum(&any) }
}

/// What followed when a group's bet in a market had been unusual for its three years before.
pub fn tested(all: &[Held], group: usize, prices: &[Bar], upside_down: bool) -> Tested {
    let values: Vec<(i64, f64)> = weekly(all).iter().map(|w| (w.0, w.1[group])).collect();
    followed(&values, KNOWN_AFTER, Past { most: PAST, few: FEW }, prices, upside_down)
}

/// When the next report comes out: Wednesdays and Fridays at 3:30 pm in New York, a day or more
/// later around holidays.
pub fn next_out(now: chrono::DateTime<chrono::Utc>) -> i64 {
    use chrono::{Datelike, Duration, TimeZone, Weekday};
    let ny = chrono_tz::America::New_York;
    let today = now.with_timezone(&ny).date_naive();
    (0..8)
        .map(|d| today + Duration::days(d))
        .filter(|d| matches!(d.weekday(), Weekday::Wed | Weekday::Fri))
        .filter_map(|d| ny.from_local_datetime(&d.and_hms_opt(15, 30, 0)?).earliest())
        .map(|t| t.timestamp())
        .find(|t| *t > now.timestamp())
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn held(day: i64, net: f64) -> Held {
        Held { day, open: 1000.0, long: [500.0 + net * 10.0, 100.0, 0.0, 0.0, 50.0], short: [500.0, 300.0, 0.0, 0.0, 50.0] }
    }

    #[test]
    fn a_bet_is_longs_less_shorts() {
        let n = weekly(&[held(0, 12.0)])[0].1;
        assert!((n[0] - 12.0).abs() < 1e-9 && (n[1] + 20.0).abs() < 1e-9 && n[4] == 0.0);
    }

    #[test]
    fn swapping_contracts_is_no_change_of_mind() {
        // Every thirteenth week half as many again are open.
        let all: Vec<Held> = (0..60).map(|w| Held { open: if w % 13 == 12 { 1500.0 } else { 1000.0 }, ..held(5 + w * 7, 12.0) }).collect();
        assert!(weekly(&all).iter().skip(1).all(|w| (w.1[0] - 12.0).abs() < 1e-9));
    }

    #[test]
    fn two_reports_in_a_week_count_once() {
        // Day 5 was a Tuesday; from the third week on they come on Mondays and Wednesdays.
        let all: Vec<Held> = [5, 12, 18, 20, 25, 27].iter().map(|d| held(*d, *d as f64)).collect();
        assert_eq!(weekly(&all).iter().map(|w| w.0).collect::<Vec<_>>(), [5, 12, 20, 27]);
    }

    #[test]
    fn a_place_among_its_own_past() {
        let mut v: Vec<f64> = (0..100).map(f64::from).collect();
        assert_eq!(place(&v, 156, 52), Some(1.0));
        v.push(49.5);
        assert_eq!(place(&v, 156, 52), Some(0.5));
        v.push(-1.0);
        assert_eq!(place(&v, 156, 52), Some(0.0));
        assert_eq!(place(&v[..30], 156, 52), None);
        // Only the last few count.
        assert_eq!(place(&[50.0, 1.0, 1.0, 2.0], 2, 2), Some(1.0));
        // Never moved: in the middle, not at an end.
        assert_eq!(place(&[1.0; 60], 156, 52), Some(0.5));
    }

    #[test]
    fn now_and_before() {
        let all: Vec<Held> = (0..80).map(|w| held(5 + w * 7, w as f64 * 0.5)).collect();
        let b = &now(&all).unwrap()[0];
        assert!((b.net - 39.5).abs() < 1e-9 && b.place == Some(1.0));
        assert!((b.week.unwrap() - 0.5).abs() < 1e-9 && (b.month.unwrap() - 2.0).abs() < 1e-9);
        assert_eq!(now(&all[..1]).unwrap()[0].week, None);
        assert!(now(&[]).is_none());
    }

    #[test]
    fn what_followed_an_unusual_bet() {
        // A big bet for two weeks in every 26; the price then climbs for 13 weeks and is flat for 13.
        let all: Vec<Held> = (0..400).map(|w| held(5 + w * 7, if w % 26 < 2 { 30.0 } else { (w % 5) as f64 })).collect();
        let mut p = 100.0;
        let bars: Vec<Bar> = (0..400 * 7)
            .map(|d| {
                if (d / 7) % 26 < 14 { p *= 1.001 }
                Bar::new((5 + d) * 86_400, p, p, p, p, 0.0)
            })
            .collect();
        let t = tested(&all, 0, &bars, false);
        let (h, u) = (t.high.unwrap(), t.usual.unwrap());
        assert!((12..=14).contains(&h.times), "{}", h.times);
        assert!(h.quarter > u.quarter && h.rose == 1.0);
        // Turned over, a rise is a fall.
        assert!(tested(&all, 0, &bars, true).high.unwrap().quarter < 0.0);
        assert!(tested(&all[..60], 0, &bars, false).high.is_none());
    }

    #[test]
    fn the_next_report() {
        use chrono::{TimeZone, Utc};
        let next = |d, h| next_out(Utc.with_ymd_and_hms(2031, 1, d, h, 0, 0).unwrap());
        let at = |d| Utc.with_ymd_and_hms(2031, 1, d, 20, 30, 0).unwrap().timestamp();
        // The 6th was a Monday.
        assert_eq!((next(6, 12), next(8, 20), next(8, 21), next(10, 21)), (at(8), at(8), at(10), at(15)));
    }

    #[test]
    fn every_market_once() {
        let codes: std::collections::BTreeSet<_> = MARKETS.iter().map(|m| m.code).collect();
        assert_eq!(codes.len(), MARKETS.len());
        assert_eq!(market("112741").unwrap().name, "NZ dollar");
    }
}

//! Central banks side by side: each one's rate, which way it has been going, what is left of it
//! after inflation, and how many banks cut or raised in each month.

use crate::brief::{at, capital, list, rate, Economy, Line, MONTHS};
use crate::econ::{gap_days, summarize, Point};
use chrono::{Datelike, Duration, NaiveDate};
use serde::Serialize;

/// Smaller than any real rate change.
const TINY: f64 = 0.004;

/// Longer than this without a move and a bank is on hold.
const HOLD_DAYS: i64 = 183;

/// One central bank.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Bank {
    pub code: String,
    pub rate: f64,
    /// When the rate is for.
    pub date: NaiveDate,
    /// "raising", "cutting" or "hold".
    pub stance: String,
    pub moved: Option<NaiveDate>,
    pub moved_by: Option<f64>,
    pub year_change: Option<f64>,
    pub inflation: Option<f64>,
    pub inflation_date: Option<NaiveDate>,
    pub inflation_gap: Option<i64>,
    /// The rate less inflation; None when the inflation figure is out of date.
    pub real: Option<f64>,
    /// The path in words: "Raised 5 times since February, from 3.60%."
    pub path: String,
    pub next: Option<NaiveDate>,
    /// A meeting since the latest figure whose result is not known here yet.
    pub waiting: Option<NaiveDate>,
}

/// A month's count of banks: (first of the month, cut, raised).
pub type MonthMoves = (NaiveDate, u32, u32);

/// Whether a decision is after the period of the latest figure. A monthly figure covers its month.
pub fn after_figures(p: &[Point], d: NaiveDate) -> bool {
    p.last().is_some_and(|l| if gap_days(p) >= 20 { (d.year(), d.month()) > (l.0.year(), l.0.month()) } else { d > l.0 })
}

/// The published rate with decisions made since added: (day, change). Changes rather than levels,
/// because calendars and rate tables can follow different rates of the same bank.
pub fn with_decisions(p: &[Point], decisions: &[(NaiveDate, f64)]) -> Vec<Point> {
    let mut out = p.to_vec();
    for &(d, by) in decisions.iter().filter(|x| after_figures(p, x.0)) {
        if let Some(l) = out.last().copied().filter(|l| d > l.0) {
            out.push((d, l.1 + by));
        }
    }
    out
}

/// Every move, oldest first: (day, rate before, change).
fn steps(p: &[Point]) -> Vec<(NaiveDate, f64, f64)> {
    p.windows(2).map(|w| (w[1].0, w[0].1, w[1].1 - w[0].1)).filter(|s| s.2.abs() > TINY).collect()
}

/// "November", or "May 2025" when it was not in the last eleven months.
fn month(d: NaiveDate, today: NaiveDate) -> String {
    let name = MONTHS[d.month0() as usize];
    if (today - d).num_days() < 335 { name.to_string() } else { format!("{name} {}", d.year()) }
}

/// "10 February"
fn day(d: NaiveDate) -> String {
    format!("{} {}", d.day(), MONTHS[d.month0() as usize])
}

fn path(steps: &[(NaiveDate, f64, f64)], hold: bool, today: NaiveDate) -> String {
    let Some(last) = steps.last() else { return "No change on record.".into() };
    if hold {
        return format!("Unchanged since {}.", month(last.0, today));
    }
    let up = last.2 > 0.0;
    // Back through moves the same way, as long as they are part of one run.
    let mut first = steps.len() - 1;
    while first > 0 && (steps[first - 1].2 > 0.0) == up && (steps[first].0 - steps[first - 1].0).num_days() <= 400 {
        first -= 1;
    }
    let n = steps.len() - first;
    let from = rate(steps[first].1);
    match n {
        1 if first > 0 && (steps[first - 1].2 > 0.0) != up => format!("First {} after {} to {from}.", if up { "rise" } else { "cut" }, if up { "cuts" } else { "rises" }),
        1 => format!("{} once, from {from}.", if up { "Raised" } else { "Cut" }),
        2 => format!("{} twice since {}, from {from}.", if up { "Raised" } else { "Cut" }, month(steps[first].0, today)),
        _ => format!("{} {n} times since {}, from {from}.", if up { "Raised" } else { "Cut" }, month(steps[first].0, today)),
    }
}

/// One bank, or None without a current rate. `meetings` are its decision days, past and coming.
pub fn bank(e: &Economy, meetings: &[NaiveDate], today: NaiveDate) -> Option<Bank> {
    let s = summarize(&e.policy, today).filter(|s| !s.stale)?;
    let steps = steps(&e.policy);
    let last = steps.last();
    let hold = last.is_none_or(|l| (today - l.0).num_days() > HOLD_DAYS);
    let i = summarize(&e.inflation, today);
    Some(Bank {
        code: e.code.clone(),
        rate: s.value,
        date: s.date,
        stance: match last {
            _ if hold => "hold",
            Some(l) if l.2 > 0.0 => "raising",
            _ => "cutting",
        }
        .into(),
        moved: last.map(|l| l.0),
        moved_by: last.map(|l| l.2),
        year_change: at(&e.policy, s.date - Duration::days(365)).map(|v| s.value - v),
        real: i.as_ref().filter(|i| !i.stale).map(|i| s.value - i.value),
        inflation: i.as_ref().map(|i| i.value),
        inflation_date: i.as_ref().map(|i| i.date),
        inflation_gap: i.as_ref().map(|i| i.gap),
        path: path(&steps, hold, today),
        // Not today's once its result is in.
        next: meetings.iter().copied().filter(|d| *d >= today && *d > s.date).min(),
        waiting: meetings.iter().copied().filter(|d| *d < today && after_figures(&e.policy, *d)).max(),
    })
}

/// How many of these banks cut and raised in each month from `from`.
pub fn moves(all: &[Economy], from: NaiveDate) -> Vec<MonthMoves> {
    let mut by: std::collections::BTreeMap<NaiveDate, (u32, u32)> = Default::default();
    for e in all {
        let mut months: Vec<(NaiveDate, bool)> = steps(&e.policy).iter().filter_map(|s| Some((s.0.with_day(1)?, s.2 > 0.0))).collect();
        // A bank counts once a month.
        months.dedup();
        for (m, up) in months.into_iter().filter(|x| x.0 >= from) {
            let n = by.entry(m).or_default();
            if up { n.1 += 1 } else { n.0 += 1 }
        }
    }
    by.into_iter().map(|(m, (cut, up))| (m, cut, up)).collect()
}

/// What the table adds up to: the rates against inflation, and who decides next.
pub fn lines(all: &[Economy], banks: &[Bank], today: NaiveDate) -> Vec<Line> {
    let place = |code: &str| all.iter().find(|e| e.code == code).map(|e| e.place.clone()).unwrap_or_default();
    let mut out = vec![];
    let real: Vec<(&Bank, f64)> = banks.iter().filter_map(|b| b.real.map(|r| (b, r))).collect();
    if let (true, Some(top)) = (real.len() > 1, real.iter().max_by(|a, b| a.1.total_cmp(&b.1))) {
        let below: Vec<String> = real.iter().filter(|x| x.1 < -0.05).map(|x| place(&x.0.code)).collect();
        let mut text = match below.len() {
            0 => format!("No rate is below inflation among the {} with current figures.", real.len()),
            n if n == real.len() => format!("Every rate is below inflation among the {n} with current figures."),
            n => format!("{} below inflation in {}.", if n == 1 { "The rate is" } else { "Rates are" }, list(&below)),
        };
        if top.1 > 0.05 {
            text += &format!(" {} has the highest after inflation, at {:.1}%.", capital(&place(&top.0.code)), top.1);
        }
        out.push(Line { title: "After inflation".into(), text });
    }
    let mut next: Vec<(NaiveDate, String)> = banks.iter().filter_map(|b| b.next.map(|d| (d, place(&b.code)))).collect();
    next.sort();
    let mut days: Vec<(NaiveDate, Vec<String>)> = vec![];
    for (d, p) in next {
        match days.last_mut() {
            Some(l) if l.0 == d => l.1.push(p),
            _ => days.push((d, vec![p])),
        }
    }
    if !days.is_empty() {
        let text: Vec<String> = days.iter().take(3).map(|(d, p)| format!("{} {}", list(p), if *d == today { "today".into() } else { format!("on {}", day(*d)) })).collect();
        out.push(Line { title: "Next decisions".into(), text: format!("{} (New Zealand dates).", capital(&text.join("; "))) });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(y: i32, m: u32, day: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, day).unwrap()
    }

    /// Monthly rates ending in May 2031.
    fn economy(code: &str, place: &str, v: &[f64]) -> Economy {
        let last = 2031 * 12 + 4;
        let policy = v.iter().enumerate().map(|(i, &x)| { let k = last - (v.len() - 1 - i) as i32; (d(k.div_euclid(12), k.rem_euclid(12) as u32 + 1, 1), x) }).collect();
        Economy { code: code.into(), place: place.into(), target: (1.0, 3.0), policy, ..Default::default() }
    }

    const TODAY: (i32, u32, u32) = (2031, 6, 20);
    fn today() -> NaiveDate {
        d(TODAY.0, TODAY.1, TODAY.2)
    }

    fn one(v: &[f64]) -> Bank {
        bank(&economy("AA", "Alpha", v), &[], today()).unwrap()
    }

    #[test]
    fn stances_and_paths() {
        let b = one(&[4.0, 4.0, 3.5, 3.0, 3.0, 3.25, 3.5, 3.75]);
        assert_eq!((b.stance.as_str(), b.path.as_str()), ("raising", "Raised 3 times since March, from 3.00%."));
        assert_eq!((b.moved, b.moved_by), (Some(d(2031, 5, 1)), Some(0.25)));
        assert_eq!(one(&[4.0, 3.5, 3.5, 3.75]).path, "First rise after cuts to 3.50%.");
        assert_eq!(one(&[3.5, 3.5, 3.25]).path, "Cut once, from 3.50%.");
        assert_eq!(one(&[3.5, 3.5, 3.25]).stance, "cutting");
        let mut v = vec![3.0, 2.5];
        v.extend([2.5; 14]);
        let b = one(&v);
        assert_eq!((b.stance.as_str(), b.path.as_str()), ("hold", "Unchanged since March 2030."));
        assert_eq!(b.year_change, Some(0.0));
        assert_eq!(one(&[2.0; 5]).path, "No change on record.");
    }

    #[test]
    fn decisions_after_the_last_figure() {
        let mut e = economy("AA", "Alpha", &[3.0, 3.0, 3.25]);
        // The May decision is in May's figure already; June's is not.
        e.policy = with_decisions(&e.policy, &[(d(2031, 5, 20), 0.25), (d(2031, 6, 10), 0.25)]);
        assert_eq!(e.policy.last(), Some(&(d(2031, 6, 10), 3.5)));
        let b = bank(&e, &[d(2031, 6, 10), d(2031, 7, 22)], today()).unwrap();
        assert_eq!((b.rate, b.next, b.waiting), (3.5, Some(d(2031, 7, 22)), None));
        // Met, but the result is not known here.
        let e = economy("AA", "Alpha", &[3.0, 3.0, 3.25]);
        assert_eq!(bank(&e, &[d(2031, 5, 20), d(2031, 6, 10)], today()).unwrap().waiting, Some(d(2031, 6, 10)));
    }

    #[test]
    fn counting_moves() {
        let all = [economy("AA", "Alpha", &[3.0, 3.25, 3.5]), economy("BB", "Beta", &[3.0, 3.0, 2.5])];
        assert_eq!(moves(&all, d(2031, 1, 1)), [(d(2031, 4, 1), 0, 1), (d(2031, 5, 1), 1, 1)]);
        assert_eq!(moves(&all, d(2031, 5, 1)).len(), 1);
    }

    #[test]
    fn the_lines() {
        let mut a = economy("AA", "Alpha", &[3.0, 3.25, 3.5]);
        a.inflation = vec![(d(2031, 4, 1), 4.0), (d(2031, 5, 1), 4.2)];
        let mut b = economy("BB", "the Beta", &[3.0, 3.0, 3.0]);
        b.inflation = vec![(d(2031, 4, 1), 1.0), (d(2031, 5, 1), 1.0)];
        let day = [d(2031, 7, 1)];
        let banks = [bank(&a, &day, today()).unwrap(), bank(&b, &day, today()).unwrap()];
        let got = lines(&[a, b], &banks, today());
        assert_eq!(got[0].text, "The rate is below inflation in Alpha. The Beta has the highest after inflation, at 2.0%.");
        assert_eq!(got[1].text, "Alpha and the Beta on 1 July (New Zealand dates).");
    }
}

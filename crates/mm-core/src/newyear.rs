//! Adds a year to a company's accounts from its new report, without anyone typing it in.
//!
//! A report prints last year's figures beside this year's. So for each figure already held for
//! last year, this looks for the places the report prints it, and takes the number next to it, on
//! the side the page's own year headings say is the new year. Several places have to agree, or the
//! row's name has to fit, and totals have to add up; anything doubtful is left blank rather than
//! guessed. Years already held are never changed.

use crate::accounts::{Accounts, Split, Unit, Year};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};

/// A figure found in the report.
#[derive(Debug, Clone, PartialEq)]
pub struct Found {
    pub value: f64,
    /// Counted from 1.
    pub page: u32,
    pub weight: f64,
}

/// The new year's figures: accounts lines by key, then the company's own measures and the parts
/// of each split in the order the accounts hold them.
#[derive(Debug, Clone, Default)]
pub struct NewYear {
    pub lines: HashMap<String, Found>,
    pub extras: Vec<Option<Found>>,
    pub splits: Vec<Vec<Option<Found>>>,
}

impl NewYear {
    /// By name, to be kept.
    pub fn named(self, a: &Accounts, label: &str, end: &str, from: ReadFrom) -> AddedYear {
        let fig = |f: Found| Figure { value: f.value, page: Some(f.page) };
        AddedYear {
            label: label.into(),
            end: end.into(),
            reports: vec![from],
            lines: self.lines.into_iter().map(|(k, f)| (k, fig(f))).collect(),
            extras: a.extras.iter().zip(self.extras).filter_map(|(e, f)| Some((e.label.clone(), fig(f?)))).collect(),
            splits: a
                .splits
                .iter()
                .zip(self.splits)
                .map(|(s, fs)| (s.title.clone(), s.parts.iter().zip(fs).filter_map(|(p, f)| Some((p.name.clone(), fig(f?)))).collect::<BTreeMap<_, _>>()))
                .filter(|(_, p)| !p.is_empty())
                .collect(),
        }
    }
}

/// A figure kept, and the page of the report it is on.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Figure {
    pub value: f64,
    #[serde(default)]
    pub page: Option<u32>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ReadFrom {
    pub title: String,
    #[serde(default)]
    pub url: Option<String>,
    /// YYYY-MM-DD.
    pub read_on: String,
}

/// A year read from its report, kept apart from the company's own file.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct AddedYear {
    pub label: String,
    pub end: String,
    #[serde(default)]
    pub reports: Vec<ReadFrom>,
    #[serde(default)]
    pub lines: BTreeMap<String, Figure>,
    #[serde(default)]
    pub extras: BTreeMap<String, Figure>,
    /// By the split's title, then the part's name.
    #[serde(default)]
    pub splits: BTreeMap<String, BTreeMap<String, Figure>>,
}

impl AddedYear {
    pub fn count(&self) -> usize {
        self.lines.len() + self.extras.len() + self.splits.values().map(|s| s.len()).sum::<usize>()
    }

    /// Enough of the accounts to believe the report was understood.
    pub fn worth_keeping(&self) -> bool {
        const MAIN: &[&str] = &["revenue", "net_profit", "pretax_profit", "operating_profit", "operating_cash", "total_assets", "equity"];
        self.count() >= 4 && (self.lines.contains_key("revenue") || MAIN.iter().filter(|k| self.lines.contains_key(**k)).count() >= 2)
    }
}

/// Every year the app has added to a company's accounts by itself.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Added {
    #[serde(default)]
    pub symbol: String,
    #[serde(default)]
    pub years: Vec<AddedYear>,
}

impl Added {
    /// Takes in what another report of the same year says. What is already here stays as it is.
    pub fn take(&mut self, new: AddedYear) {
        let Some(y) = self.years.iter_mut().find(|y| y.label == new.label) else {
            self.years.push(new);
            self.years.sort_by(|a, b| a.end.cmp(&b.end));
            return;
        };
        for (k, v) in new.lines {
            y.lines.entry(k).or_insert(v);
        }
        for (k, v) in new.extras {
            y.extras.entry(k).or_insert(v);
        }
        for (k, v) in new.splits {
            y.splits.entry(k).or_insert(v);
        }
        y.reports.extend(new.reports);
    }

    /// Puts the added years into the accounts. A figure already there always stays. `check` is
    /// another source for the same years: a line it disagrees with by more than a quarter was
    /// probably misread, and is left out.
    pub fn put_into(&self, a: &mut Accounts, check: Option<&Accounts>) {
        for y in &self.years {
            let from = y.reports.first().cloned().unwrap_or_default();
            let i = a.slot(&Year { label: y.label.clone(), end: y.end.clone(), source: from.title, url: from.url });
            let other = check.filter(|c| c.currency == a.currency).and_then(|c| c.years.iter().position(|m| m.label == y.label).map(|k| (c, k)));
            for (key, f) in &y.lines {
                let doubted = other.and_then(|(c, k)| c.get(key, k)).is_some_and(|v| (v - f.value).abs() > 0.25 * v.abs().max(f.value.abs()));
                if a.get(key, i).is_none() && !doubted {
                    a.set(key, i, Some(f.value));
                }
            }
            for e in &mut a.extras {
                if let (None, Some(f)) = (e.values[i], y.extras.get(&e.label)) {
                    e.values[i] = Some(f.value);
                }
            }
            for s in &mut a.splits {
                let Some(new) = y.splits.get(&s.title) else { continue };
                // All of a year's parts come from one place.
                if s.parts.iter().all(|p| p.values[i].is_none()) {
                    s.parts.iter_mut().for_each(|p| p.values[i] = new.get(&p.name).map(|f| f.value));
                }
            }
        }
    }
}

#[derive(Debug, Clone, Copy)]
struct Num {
    value: f64,
    decimals: i32,
    digits: usize,
    percent: bool,
    commas: bool,
}

/// Numbers printed one after another with no words between them, and the words before them.
#[derive(Debug)]
struct Run {
    label: String,
    nums: Vec<Num>,
}

/// One figure and noughts, such as "$1,000 million" in a sentence.
fn rough(n: &Num) -> bool {
    let d = format!("{}", (n.value.abs() * 10f64.powi(n.decimals)).round());
    d.trim_end_matches('0').len() < 2 && (n.digits > 2 || n.decimals == 0)
}

fn year_of(n: &Num) -> Option<i32> {
    (n.decimals == 0 && !n.commas && !n.percent && (1990.0..2100.0).contains(&n.value)).then_some(n.value as i32)
}

/// Cuts a page into runs of numbers.
fn runs(page: &str) -> Vec<Run> {
    let c: Vec<char> = page.chars().collect();
    let mut out: Vec<Run> = vec![];
    let (mut label, mut nums) = (String::new(), Vec::<Num>::new());
    let mut i = 0;
    while i < c.len() {
        let ch = c[i];
        let joined = i > 0 && c[i - 1].is_alphabetic();
        if ch.is_ascii_digit() && !joined {
            let start = i;
            let (mut text, mut commas) = (String::new(), false);
            while i < c.len() {
                let next = |k: usize| c.get(i + k).is_some_and(|x| x.is_ascii_digit());
                if c[i].is_ascii_digit() {
                    text.push(c[i]);
                } else if c[i] == ',' && next(1) && next(2) && next(3) && !next(4) && !text.contains('.') {
                    commas = true;
                } else if c[i] == '.' && next(1) && !text.contains('.') {
                    text.push('.');
                } else {
                    break;
                }
                i += 1;
            }
            // "2nd", "10x" and dates such as 31/03 are not figures; "$5.2m" is.
            let word: String = c[i..].iter().take_while(|x| x.is_alphabetic()).collect();
            let part_of_date = matches!(c.get(i), Some('/')) || (start > 0 && c[start - 1] == '/');
            let suffix = matches!(word.to_lowercase().as_str(), "" | "m" | "bn" | "b" | "k" | "c" | "cps" | "cents" | "million" | "billion");
            if part_of_date || !suffix {
                label.push_str(&text);
                continue;
            }
            let mut back = start;
            let mut minus = false;
            while back > 0 && matches!(c[back - 1], '$' | '€' | '£' | '(' | '-' | '−' | '–' | ' ') && start - back < 4 {
                back -= 1;
                // A dash with a space after it is a blank column or a range, not a minus.
                minus |= c[back] == '(' || (matches!(c[back], '-' | '−' | '–') && c.get(back + 1).is_some_and(|x| *x != ' ') && (back == 0 || c[back - 1].is_whitespace()));
                if c[back] == '(' {
                    break;
                }
            }
            let mut after = i;
            while c.get(after).is_some_and(|x| *x == ' ') {
                after += 1;
            }
            let percent = c.get(after) == Some(&'%');
            let decimals = text.split_once('.').map_or(0, |(_, d)| d.len() as i32);
            let v: f64 = text.parse().unwrap_or(0.0);
            // A year at the start of a line heads the next table.
            let heads = start > 0 && c[start - 1] == '\n' && text.len() == 4 && !commas && (1990.0..2100.0).contains(&v);
            if heads && nums.last().is_some_and(|n| year_of(n).is_none()) {
                out.push(Run { label: std::mem::take(&mut label), nums: std::mem::take(&mut nums) });
            }
            nums.push(Num { value: if minus { -v } else { v }, decimals, digits: text.chars().filter(|x| x.is_ascii_digit()).skip_while(|x| *x == '0').count(), percent, commas });
            continue;
        }
        if ch.is_alphabetic() {
            if !nums.is_empty() {
                out.push(Run { label: std::mem::take(&mut label), nums: std::mem::take(&mut nums) });
            }
            label.push(ch);
        } else if nums.is_empty() {
            label.push(if ch == '\n' { ' ' } else { ch });
        }
        i += 1;
    }
    if !nums.is_empty() {
        out.push(Run { label, nums });
    }
    out
}

/// Which side of last year's figure the new one is on: -1 before it, 1 after it.
fn direction(page: &str, year: i32) -> Option<i32> {
    let mut seen: Vec<i32> = vec![];
    let c: Vec<char> = page.chars().collect();
    let mut i = 0;
    while i < c.len() {
        if c[i].is_ascii_digit() && (i == 0 || !c[i - 1].is_ascii_digit()) {
            let n: String = c[i..].iter().take_while(|x| x.is_ascii_digit()).collect();
            let end = i + n.len();
            let alone = !matches!(c.get(end), Some(',' | '.')) || !c.get(end + 1).is_some_and(|x| x.is_ascii_digit());
            let before: String = c[i.saturating_sub(2)..i].iter().collect::<String>().to_uppercase();
            let y = n.parse::<i32>().unwrap_or(0);
            if n.len() == 4 && alone && (2000..2100).contains(&y) && !(i > 0 && matches!(c[i - 1], ',' | '.')) {
                seen.push(y);
            } else if n.len() == 2 && before == "FY" {
                seen.push(2000 + y);
            }
            i = end;
        } else {
            i += 1;
        }
    }
    let new_first = seen.windows(2).filter(|w| w[0] == year && w[1] == year - 1).count();
    let old_first = seen.windows(2).filter(|w| w[0] == year - 1 && w[1] == year).count();
    match new_first.cmp(&old_first) {
        std::cmp::Ordering::Greater => Some(-1),
        std::cmp::Ordering::Less => Some(1),
        std::cmp::Ordering::Equal => None,
    }
}

/// For a page whose headings do not say: in a table of two years, last year's figures have a
/// neighbour only on the new year's side.
fn side_by_figures(a: &Accounts, last: usize, page: &Page) -> Option<i32> {
    let count = |side: i32| {
        a.lines
            .iter()
            .filter(|(key, values)| {
                let unit = crate::accounts::unit_of(key);
                let held = values.get(last).copied().flatten().unwrap_or(0.0);
                held != 0.0 && matches!(unit, Unit::Money | Unit::Shares) && on_page(page, 0, side, held, &past(values, last), unit, &[], true).iter().any(|h| h.2 >= 0.8)
            })
            .count()
    };
    let (before, after) = (count(-1), count(1));
    if before >= 2 && before >= 3 * after {
        Some(-1)
    } else if after >= 2 && after >= 3 * before {
        Some(1)
    } else {
        None
    }
}

/// Words a row is likely to carry, for the accounts' own lines.
fn names(key: &str) -> &'static [&'static str] {
    match key {
        "revenue" => &["revenue", "sales", "income"],
        "cost_of_sales" => &["cost of", "laboratory"],
        "gross_profit" => &["gross"],
        "research" => &["research", "r&d"],
        "overheads" => &["selling", "administrat", "sg&a", "overhead"],
        "operating_profit" => &["operating profit", "ebit", "before financing", "operating income"],
        "interest_cost" => &["interest", "financ"],
        "pretax_profit" => &["before tax", "before income tax", "before taxation"],
        "tax" => &["tax"],
        "net_profit" => &["profit", "loss", "surplus", "earnings"],
        "operating_cash" => &["operating activities", "operating cash", "from operations"],
        "depreciation" => &["depreciation"],
        "cash" => &["cash"],
        "receivables" => &["receivable"],
        "stock_on_hand" => &["inventor"],
        "current_assets" => &["current assets"],
        "current_liabilities" => &["current liabilities"],
        "total_assets" => &["total assets"],
        "property" => &["property"],
        "goodwill" => &["goodwill"],
        "deferred_revenue" => &["contract liabilities", "deferred"],
        "equity" => &["equity", "net assets"],
        "shares" => &["shares"],
        "staff" => &["employee", "staff", "people", "equivalent"],
        _ => &[],
    }
}

/// Lines that swing from year to year; the rest are taken only when the change is believable.
const SWINGS: &[&str] = &["net_profit", "pretax_profit", "tax", "operating_profit", "operating_cash", "cash", "acquisitions", "shares_sold", "write_downs"];

fn scales(unit: Unit) -> &'static [f64] {
    match unit {
        Unit::Money | Unit::Shares => &[1e6, 1e3, 1.0, 1e9],
        Unit::Count => &[1.0, 1e3, 1e6],
        Unit::Each => &[1.0, 0.01],
        Unit::Percent => &[0.01],
        Unit::Times | Unit::Days => &[1.0],
    }
}

struct Page {
    runs: Vec<Run>,
    side: Option<i32>,
}

/// (value, page, weight, digits, named)
type Hit = (f64, u32, f64, usize, bool);

/// The figures beside last year's on one page, on one side of it.
#[allow(clippy::too_many_arguments)]
fn on_page(page: &Page, number: u32, side: i32, held: f64, before: &[f64], unit: Unit, words: &[String], swings: bool) -> Vec<Hit> {
    let mut hits: Vec<Hit> = vec![];
    for run in &page.runs {
        let tail: String = run.label.chars().rev().take(110).collect::<String>().chars().rev().collect::<String>().to_lowercase();
        // Divisions side by side with their total at the end: no other year in this row.
        if let Some((total, parts)) = run.nums.split_last().filter(|(_, parts)| parts.len() > 1) {
            if total.digits > 2 && (parts.iter().map(|n| n.value).sum::<f64>() - total.value).abs() <= 1.01 * 10f64.powi(-total.decimals) {
                continue;
            }
        }
        let named = words.iter().any(|w| tail.contains(w.as_str()));
        for (i, old) in run.nums.iter().enumerate() {
            if (old.percent && unit != Unit::Percent) || (year_of(old).is_some() && unit != Unit::Count) {
                continue;
            }
            let Some(scale) = scales(unit).iter().find(|s| {
                let near = 0.5 * 10f64.powi(-old.decimals) * **s;
                // Held figures are sometimes rounded more than the report prints them.
                let gap = (old.value.abs() * **s - held.abs()).abs();
                gap <= near * 1.001 || (gap <= held.abs() * 2e-4 && old.digits >= 5)
            }) else {
                continue;
            };
            let Some(new) = i.checked_add_signed(side as isize).and_then(|k| run.nums.get(k)) else { continue };
            // This year is printed the way last year is.
            if (year_of(new).is_some() && unit != Unit::Count) || new.percent != old.percent || (new.decimals - old.decimals).abs() > 1 {
                continue;
            }
            if new.value.abs() >= 1000.0 && new.commas != (old.commas || old.value.abs() < 1000.0) {
                continue;
            }
            let value = new.value * scale * if old.value * held < 0.0 { -1.0 } else { 1.0 };
            let ratio = (value / held).abs();
            let same = |x: f64| (x.abs() - value.abs()).abs() <= 1e-4 * x.abs();
            if new.value == 0.0 || (rough(new) && !rough(old)) || (old.digits > 2 && (same(held) || before.iter().any(|b| same(*b)))) {
                continue;
            }
            if !swings && !(0.4..=2.5).contains(&ratio) {
                continue;
            }
            let mut w = match old.digits {
                0 | 1 => 0.1,
                2 => 0.4,
                3 => 1.0,
                4 => 2.0,
                _ => 3.0,
            };
            if named {
                w *= 2.0;
            }
            if page.side.is_none() {
                w *= 0.4;
            }
            hits.push((value, number, w, new.digits, named));
        }
    }
    hits
}

/// All the parts of a split, read together from one page. When last year's parts make up all of
/// its revenue, this year's have to as well, which is proof enough for small parts too.
fn find_split(pages: &[Page], s: &Split, last: usize, revenue: Option<(f64, f64)>) -> Option<Vec<Option<Found>>> {
    let unit = s.unit.unwrap_or(Unit::Money);
    let held: Vec<f64> = s.parts.iter().map(|p| p.values.get(last).copied().flatten().unwrap_or(0.0)).collect();
    let wanted = held.iter().filter(|h| **h != 0.0).count();
    let whole = revenue.filter(|(old, _)| (held.iter().sum::<f64>() / old - 1.0).abs() < 0.015).map(|(_, new)| new);
    let mut best: Option<(f64, Vec<Option<Found>>)> = None;
    for (n, page) in pages.iter().enumerate() {
        for side in [-1, 1] {
            if whole.is_none() && page.side != Some(side) {
                continue;
            }
            let (mut found, mut weight, mut sum) = (vec![], 0.0, 0.0);
            let mut named = 0;
            for (p, h) in s.parts.iter().zip(&held) {
                let mut hits = if *h == 0.0 { vec![] } else { on_page(page, n as u32 + 1, side, *h, &past(&p.values, last), unit, &label_words(&p.name), whole.is_some() || *h < 0.0) };
                hits.sort_by(|a, b| b.4.cmp(&a.4).then(b.2.total_cmp(&a.2)));
                let hit = hits.first().filter(|x| whole.is_some() || (x.4 && x.3 > 1) || x.3 > 2);
                named += hit.is_some_and(|x| x.4) as usize;
                weight += hit.map_or(0.0, |x| x.2);
                sum += hit.map_or(0.0, |x| x.0);
                found.push(hit.map(|x| Found { value: x.0, page: x.1, weight: x.2 }));
            }
            // "Other" is often several small rows: it is what is left once the rest are found.
            if let (Some(r), Some(at)) = (whole, held.iter().zip(&s.parts).position(|(h, p)| *h > 0.0 && is_rest(&p.name))) {
                let left = r - (sum - found[at].as_ref().map_or(0.0, |f: &Found| f.value));
                let others = found.iter().enumerate().filter(|(i, f)| *i != at && f.is_some()).count();
                if (sum / r - 1.0).abs() >= 0.006 && others + 1 == wanted && others > 1 && named * 2 >= others && (0.4..=2.5).contains(&(left / held[at])) {
                    sum = r;
                    found[at] = Some(Found { value: left, page: n as u32 + 1, weight: 1.0 });
                }
            }
            let adds = (whole.is_some() || named * 2 >= wanted) && whole.is_none_or(|r| (sum / r - 1.0).abs() < 0.006);
            if adds && found.iter().flatten().count() == wanted && wanted > 1 && best.as_ref().is_none_or(|b| weight > b.0) {
                best = Some((weight, found));
            }
        }
    }
    best.map(|b| b.1).or_else(|| across(pages, s, &held, whole?))
}

fn is_rest(name: &str) -> bool {
    let n = name.to_lowercase();
    n.starts_with("other") || n.starts_with("rest") || n.ends_with(" other")
}

/// The parts as columns: last year's in one row, and this year's in the same places of a row with
/// the same name, on the same page or the one before or after.
fn across(pages: &[Page], s: &Split, held: &[f64], whole: f64) -> Option<Vec<Option<Found>>> {
    let end = |r: &Run| r.label.trim().chars().rev().take(12).collect::<String>().to_lowercase();
    let scale_of = |n: &Num, h: f64| [1e6, 1e3, 1.0].into_iter().find(|s| (n.value * s - h).abs() <= 0.5 * 10f64.powi(-n.decimals) * s * 1.001 && n.digits > 2);
    for (n, page) in pages.iter().enumerate() {
        for old in &page.runs {
            let spots: Vec<Option<(usize, f64)>> = held.iter().map(|h| if *h == 0.0 { None } else { old.nums.iter().enumerate().find_map(|(i, x)| scale_of(x, *h).map(|s| (i, s))) }).collect();
            if spots.iter().flatten().count() != held.iter().filter(|h| **h != 0.0).count() || spots.iter().flatten().count() < 2 {
                continue;
            }
            for (m, other) in pages.iter().enumerate().skip(n.saturating_sub(1)).take(if n == 0 { 2 } else { 3 }) {
                for new in other.runs.iter().filter(|r| !std::ptr::eq(*r, old) && r.nums.len() == old.nums.len() && end(r) == end(old)) {
                    let found: Vec<Option<Found>> = spots.iter().map(|x| x.map(|(i, s)| Found { value: new.nums[i].value * s, page: m as u32 + 1, weight: 2.0 })).collect();
                    let sum: f64 = found.iter().flatten().map(|f| f.value).sum();
                    if (sum / whole - 1.0).abs() < 0.002 && s.parts.len() == found.len() {
                        return Some(found);
                    }
                }
            }
        }
    }
    None
}

/// Finds the new figure for one row.
///
/// `before` holds the figures of earlier years: meeting one of those beside last year's means the
/// column on the other side was read.
fn find(pages: &[Page], side: i32, held: f64, before: &[f64], unit: Unit, words: &[String], swings: bool) -> Option<Found> {
    if held == 0.0 || !held.is_finite() {
        return None;
    }
    let mut hits: Vec<Hit> = vec![];
    for (p, page) in pages.iter().enumerate() {
        hits.extend(on_page(page, p as u32 + 1, page.side.unwrap_or(side), held, before, unit, words, swings));
    }
    // One or two digits ("$0.4 billion") fit too many figures to prove anything.
    hits.retain(|h| unit != Unit::Money || h.2 > 0.2);
    // The same figure printed to the thousand and to the million counts together.
    let mut groups: Vec<(f64, u32, f64, usize, bool, usize)> = vec![];
    hits.sort_by(|a, b| b.3.cmp(&a.3).then(a.1.cmp(&b.1)));
    for (v, p, w, d, named) in hits {
        let close = |g: f64| (g - v).abs() <= 0.5 * 10f64.powi(-(d as i32) + 1 + v.abs().max(1e-12).log10().floor() as i32) * 1.001 || g == v;
        match groups.iter_mut().find(|g| close(g.0)) {
            Some(g) => {
                g.2 += w;
                g.4 |= named;
                g.5 += 1;
            }
            None => groups.push((v, p, w, d, named, 1)),
        }
    }
    groups.sort_by(|a, b| b.2.total_cmp(&a.2));
    let best = *groups.first()?;
    let second = groups.get(1).map_or(0.0, |g| g.2);
    let sure = best.2 >= 1.6 * second && ((best.4 && best.2 >= 2.0) || (best.5 >= 2 && best.2 >= 5.0));
    sure.then_some(Found { value: best.0, page: best.1, weight: best.2 })
}

/// The figures of the other years held.
fn past(values: &[Option<f64>], at: usize) -> Vec<f64> {
    values.iter().enumerate().filter(|(i, _)| *i != at).filter_map(|(_, v)| *v).filter(|v| *v != 0.0).collect()
}

fn label_words(label: &str) -> Vec<String> {
    const DULL: &[&str] = &["the", "and", "was", "for", "per", "new", "other", "rest", "world", "total", "company", "figure", "share", "from", "with", "without", "this", "that", "their", "every", "each", "where", "money", "number"];
    label.to_lowercase().split(|c: char| !c.is_alphanumeric()).filter(|w| w.len() > 2 && !DULL.contains(w)).map(|w| w.trim_end_matches('s').to_string()).collect()
}

/// Lines a report prints in several ways that are easy to mistake for each other (dividends
/// declared and paid, debt with and without leases). Yahoo has these for the companies it covers.
const LEAVE: &[&str] = &["capital_spending", "dividends_paid", "dividend", "debt", "short_investments", "eps", "free_cash", "net_cash"];

/// "€9.9 million (previous year: €7.7 million)" as two numbers side by side, as in a table.
fn side_by_side(page: &str, year: i32) -> String {
    let mut out = page.to_string();
    for phrase in ["(previous year: ".to_string(), "(prior year: ".into(), "(last year: ".into(), format!("({}: ", year - 1)] {
        for unit in [" million ", " billion ", " "] {
            out = out.replace(&format!("{unit}{phrase}"), "  ");
        }
    }
    out
}

/// Reads the year after the last one held from its report's pages.
pub fn read(a: &Accounts, pages: &[String], year: i32) -> NewYear {
    match a.years.len().checked_sub(1) {
        Some(last) => beside(a, last, pages, year, false),
        None => NewYear::default(),
    }
}

/// Reads the year before the first one held, `year`, from that first year's report, which prints
/// the two side by side.
pub fn read_back(a: &Accounts, pages: &[String], year: i32) -> NewYear {
    if a.years.is_empty() {
        return NewYear::default();
    }
    beside(a, 0, pages, year, true)
}

/// Reads the figures beside those held for year `at`. `year` is the later one of the two, which
/// the report is about.
fn beside(a: &Accounts, at: usize, pages: &[String], year: i32, back: bool) -> NewYear {
    // The side the wanted year is on: where the new year is, or the other one.
    let turn = if back { -1 } else { 1 };
    let mut pages: Vec<Page> = pages.iter().map(|p| Page { runs: runs(&side_by_side(p, year)), side: direction(p, year).map(|s| s * turn) }).collect();
    for p in pages.iter_mut().filter(|p| p.side.is_none()) {
        p.side = side_by_figures(a, at, p);
    }
    let mut out = NewYear::default();
    for (key, values) in a.lines.iter().filter(|(k, _)| !LEAVE.contains(&k.as_str())) {
        let Some(held) = values.get(at).copied().flatten() else { continue };
        let words: Vec<String> = names(key).iter().map(|s| s.to_string()).collect();
        if let Some(f) = find(&pages, -turn, held, &past(values, at), crate::accounts::unit_of(key), &words, SWINGS.contains(&key.as_str())) {
            out.lines.insert(key.clone(), f);
        }
    }
    for e in &a.extras {
        let held = e.values.get(at).copied().flatten();
        out.extras.push(held.and_then(|h| find(&pages, -turn, h, &past(&e.values, at), e.unit, &label_words(&e.label), h < 0.0)));
    }
    settle(a, at, &mut out);
    let revenue = a.get("revenue", at).zip(out.lines.get("revenue").map(|f| f.value));
    for s in &a.splits {
        out.splits.push(find_split(&pages, s, at, revenue).unwrap_or_else(|| vec![None; s.parts.len()]));
    }
    out
}

/// Drops what does not add up.
fn settle(a: &Accounts, last: usize, n: &mut NewYear) {
    let got = |n: &NewYear, k: &str| n.lines.get(k).map(|f| f.value);
    let off = |x: f64, y: f64| (x - y).abs() > 0.006 * x.abs().max(y.abs());
    if let (Some(r), Some(c), Some(g)) = (got(n, "revenue"), got(n, "cost_of_sales"), got(n, "gross_profit")) {
        if off(r - c.abs(), g) {
            n.lines.remove("cost_of_sales");
            n.lines.remove("gross_profit");
        }
    }
    if let (Some(p), Some(t), Some(net)) = (got(n, "pretax_profit"), got(n, "tax"), got(n, "net_profit")) {
        let held = |k: &str| a.get(k, last);
        let tied = matches!((held("pretax_profit"), held("tax"), held("net_profit")), (Some(p), Some(t), Some(n)) if !off(p - t, n));
        if tied && off(p - t, net) {
            n.lines.remove("tax");
            n.lines.remove("pretax_profit");
        }
    }
    if let (Some(e), Some(t)) = (got(n, "equity"), got(n, "total_assets")) {
        if e > t {
            n.lines.remove("equity");
            n.lines.remove("total_assets");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::accounts::{Extra, Part};

    fn held() -> Accounts {
        let year = |y: i32| Year { label: format!("FY{y}"), end: format!("{y}-06-30"), ..Default::default() };
        let two = |a: f64, b: f64| vec![Some(a), Some(b)];
        Accounts {
            currency: "NZD".into(),
            years: vec![year(2030), year(2031)],
            lines: [
                ("revenue".to_string(), two(181_310e3, 213_242e3)),
                ("net_profit".to_string(), two(-5_120e3, 14_233e3)),
                ("total_assets".to_string(), two(390_111e3, 402_377e3)),
                ("equity".to_string(), two(240_010e3, 251_930e3)),
            ]
            .into(),
            extras: vec![Extra { label: "Passengers".into(), unit: Unit::Count, about: None, values: two(17_100_000.0, 18_530_000.0) }],
            splits: vec![Split { title: "Revenue by division".into(), unit: None, parts: vec![Part { name: "Gears".into(), values: two(150_000e3, 181_310e3) }, Part { name: "Cogs".into(), values: two(31_310e3, 31_932e3) }] }],
            ..Default::default()
        }
    }

    fn value(n: &NewYear, k: &str) -> Option<f64> {
        n.lines.get(k).map(|f| f.value.round())
    }

    #[test]
    fn takes_the_new_years_column_whichever_side_it_is_on() {
        for (heads, page) in [
            ("2032 2031", "Total revenue 230,194 213,242\nProfit / (loss) after tax (9,871) 14,233\nTotal assets 411,802 402,377\nTotal equity 243,118 251,930"),
            ("2031 2032", "Total revenue 213,242 230,194\nProfit / (loss) after tax 14,233 (9,871)\nTotal assets 402,377 411,802\nTotal equity 251,930 243,118"),
        ] {
            let n = read(&held(), &[format!("$000 $000\n{heads}\n{page}")], 2032);
            assert_eq!((value(&n, "revenue"), value(&n, "net_profit"), value(&n, "total_assets"), value(&n, "equity")), (Some(230_194e3), Some(-9_871e3), Some(411_802e3), Some(243_118e3)), "{heads}");
        }
    }

    #[test]
    fn goes_back_a_year_from_an_older_report() {
        let page = |heads: &str, a: &str| format!("$000 $000\n{heads}\n{a}");
        // The 2030 report, with 2029 beside it.
        for text in [
            page("2030 2029", "Total revenue 181,310 160,240\nProfit / (loss) after tax (5,120) 7,318\nTotal assets 390,111 371,905\nTotal equity 240,010 245,130"),
            page("2029 2030", "Total revenue 160,240 181,310\nProfit / (loss) after tax 7,318 (5,120)\nTotal assets 371,905 390,111\nTotal equity 245,130 240,010"),
        ] {
            let n = read_back(&held(), &[text], 2030);
            assert_eq!((value(&n, "revenue"), value(&n, "net_profit"), value(&n, "total_assets"), value(&n, "equity")), (Some(160_240e3), Some(7_318e3), Some(371_905e3), Some(245_130e3)));
        }
        // The year after is never taken for the year before.
        assert!(read_back(&held(), &[page("2031 2030", "Total revenue 213,242 181,310")], 2030).lines.is_empty());
        // Too few digits to prove anything.
        assert!(read_back(&held(), &["$ billions\n2030 2029\nTotal revenue 0.2 0.1".into()], 2030).lines.is_empty());
    }

    #[test]
    fn a_five_year_table_does_not_give_an_older_year() {
        // The headings are missing, and the year before last year is the neighbour.
        let n = read(&held(), &["Total revenue 181,310 213,242\nTotal assets 390,111 402,377".into()], 2032);
        assert!(n.lines.is_empty(), "{n:?}");
    }

    #[test]
    fn reads_divisions_set_out_as_columns() {
        let pages = [
            "2032 2031\nTotal revenue 230,194 213,242\nTotal assets 411,802 402,377".to_string(),
            "2032 Gears Cogs Total\nOver time 163,420 32,377 195,797\nTotal revenue 193,401 36,793 230,194\n2031 Gears Cogs Total\nOver time 152,285 25,133 177,418\nTotal revenue 181,310 31,932 213,242".to_string(),
        ];
        let n = read(&held(), &pages, 2032);
        let got: Vec<Option<f64>> = n.splits[0].iter().map(|f| f.as_ref().map(|f| f.value)).collect();
        assert_eq!(got, [Some(193_401e3), Some(36_793e3)]);
        // Parts that do not add up to the revenue are left out.
        let wrong = [pages[0].clone(), pages[1].replace("193,401", "173,401")];
        assert!(read(&held(), &wrong, 2032).splits[0].iter().all(|f| f.is_none()));
    }

    #[test]
    fn a_doubtful_or_missing_figure_stays_blank() {
        let n = read(&held(), &["2032 2031\nTotal revenue 230,194 213,242\nA ratio of 2.1 1.9".into()], 2032);
        assert_eq!(value(&n, "revenue"), Some(230_194e3));
        assert_eq!((value(&n, "equity"), n.extras[0].is_none()), (None, true));
    }

    #[test]
    fn reads_figures_given_with_last_years_in_brackets() {
        let t = "Sales grew to €230.2 million (previous year: €213.2 million). Net profit was €16.4 million (2031: €14.2 million) and total assets €411.8 million (previous year: €402.4 million).";
        let n = read(&held(), &[t.into()], 2032);
        assert_eq!(value(&n, "revenue"), Some(230.2e6));
        assert_eq!(value(&n, "total_assets"), Some(411.8e6));
    }

    #[test]
    fn added_figures_never_replace_held_ones() {
        let mut a = held();
        let fig = |v| Figure { value: v, page: Some(3) };
        let year = |revenue: f64| AddedYear {
            label: "FY2032".into(),
            end: "2032-06-30".into(),
            reports: vec![ReadFrom { title: "Annual report".into(), ..Default::default() }],
            lines: [("revenue".to_string(), fig(revenue)), ("equity".to_string(), fig(9.0e6))].into(),
            splits: [("Revenue by division".to_string(), [("Gears".to_string(), fig(190e6)), ("Cogs".to_string(), fig(40e6))].into())].into(),
            ..Default::default()
        };
        let mut added = Added::default();
        added.take(year(230e6));
        added.take(year(999e6));
        assert_eq!((added.years.len(), added.years[0].lines["revenue"].value, added.years[0].reports.len()), (1, 230e6, 2));
        // The other source says equity is far higher: ours was misread.
        let check = Accounts { currency: "NZD".into(), years: vec![Year { label: "FY2032".into(), end: "2032-06-30".into(), ..Default::default() }], lines: [("equity".to_string(), vec![Some(243e6)])].into(), ..Default::default() };
        added.put_into(&mut a, Some(&check));
        assert_eq!((a.get("revenue", 2), a.get("equity", 2)), (Some(230e6), None));
        assert_eq!(a.splits[0].parts[1].values[2], Some(40e6));
        assert!(a.sound());
        assert_eq!(a.before("2032-06-30"), held());
        // An added year the accounts already have changes nothing.
        let mut old = Added::default();
        old.take(AddedYear { label: "FY2031".into(), end: "2031-06-30".into(), ..year(1.0) });
        let mut b = held();
        old.put_into(&mut b, None);
        assert_eq!(b, held());
    }
}

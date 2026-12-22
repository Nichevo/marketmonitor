//! Report reading helpers: cutting a report's pages into pieces a local model can read, finding
//! the pages that answer a question, and checking that a figure the model quotes really is on
//! the page it cites.

use serde::{Deserialize, Serialize};
use std::collections::HashMap;

/// Tidies a page of extracted PDF text: joins hyphenated line ends, squeezes spaces, drops
/// empty lines.
pub fn clean_page(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for line in text.lines() {
        let l = line.split_whitespace().collect::<Vec<_>>().join(" ");
        if l.is_empty() {
            continue;
        }
        if out.ends_with('-') && l.chars().next().is_some_and(|c| c.is_lowercase()) {
            out.pop();
        } else if !out.is_empty() {
            out.push('\n');
        }
        out.push_str(&l);
    }
    out
}

/// A piece of the report for one model call: pages `first..=last` (counted from 1), each
/// marked `[p.N]`.
#[derive(Debug, Clone, PartialEq)]
pub struct Chunk {
    pub first: usize,
    pub last: usize,
    pub text: String,
}

/// Cuts pages into chunks of at most about `max_chars`. A page longer than that is cut too.
pub fn chunks(pages: &[String], max_chars: usize) -> Vec<Chunk> {
    let mut out: Vec<Chunk> = vec![];
    let mut cur = Chunk { first: 1, last: 0, text: String::new() };
    for (i, p) in pages.iter().enumerate() {
        let n = i + 1;
        if p.trim().is_empty() {
            continue;
        }
        let mut body: &str = p;
        loop {
            let room = max_chars.saturating_sub(cur.text.len()).max(1);
            if !cur.text.is_empty() && body.len() + 10 > room {
                out.push(std::mem::replace(&mut cur, Chunk { first: n, last: 0, text: String::new() }));
                continue;
            }
            if cur.text.is_empty() {
                cur.first = n;
            }
            let cut = if body.len() + 10 > max_chars { floor_char(body, max_chars.saturating_sub(10).max(1)) } else { body.len() };
            cur.text.push_str(&format!("[p.{n}]\n{}\n", &body[..cut]));
            cur.last = n;
            body = &body[cut..];
            if body.is_empty() {
                break;
            }
            out.push(std::mem::replace(&mut cur, Chunk { first: n, last: 0, text: String::new() }));
        }
    }
    if !cur.text.is_empty() {
        out.push(cur);
    }
    out
}

/// The pages of a US annual report worth a careful read: what the business does and how
/// management explains the year. The accounts and the long legal parts are blanked, so page
/// numbers stay right. A report whose parts can't be found is returned whole.
pub fn main_part(pages: &[String]) -> Vec<String> {
    let heading = |line: &str| -> Option<String> {
        let l = line.trim().to_lowercase();
        let rest = l.strip_prefix("item").filter(|_| l.len() < 160)?.trim_start();
        let n: String = rest.chars().take_while(|c| c.is_ascii_alphanumeric()).collect();
        n.starts_with(|c: char| c.is_ascii_digit()).then_some(n)
    };
    let found: Vec<Vec<String>> = pages.iter().map(|p| p.lines().filter_map(heading).collect()).collect();
    // A page naming many items is the table of contents.
    let from = found.iter().take(12).rposition(|h| h.len() >= 6).map_or(0, |i| i + 1);
    let page_of = |item: &str, after: usize| (after..pages.len()).find(|i| found[*i].iter().any(|h| h == item));
    let range = |start: &str, end: &[&str]| -> Option<(usize, usize)> {
        let s = page_of(start, from)?;
        let e = end.iter().filter_map(|x| page_of(x, s)).min()?;
        (e > s).then_some((s, e))
    };
    // 10-K: business, then management's discussion. 20-F: the company, then its review.
    let parts = match (range("1", &["1a", "1b", "2"]), range("7", &["8"])) {
        (Some(a), Some(b)) => vec![a, b],
        _ => match range("4", &["6"]) {
            Some(a) => vec![a],
            None => return pages.to_vec(),
        },
    };
    pages.iter().enumerate().map(|(i, p)| if parts.iter().any(|(s, e)| i >= *s && i <= *e) { p.clone() } else { String::new() }).collect()
}

fn floor_char(s: &str, mut i: usize) -> usize {
    while i > 0 && !s.is_char_boundary(i) {
        i -= 1;
    }
    i
}

fn words(s: &str) -> Vec<String> {
    s.split(|c: char| !c.is_alphanumeric()).filter(|w| w.len() > 2).map(|w| w.to_lowercase()).collect()
}

const STOP: &[&str] = &["the", "and", "for", "are", "was", "were", "what", "how", "did", "does", "this", "that", "with", "about", "they", "their", "from", "have", "has", "say", "said", "which", "when", "why", "will", "its"];

/// The `k` pages (counted from 1) that best match a question, best first: word matches
/// weighted by how rare the word is in the report.
pub fn best_pages(pages: &[String], question: &str, k: usize) -> Vec<usize> {
    let q: Vec<String> = words(question).into_iter().filter(|w| !STOP.contains(&w.as_str())).collect();
    if q.is_empty() {
        return vec![];
    }
    let page_words: Vec<HashMap<String, usize>> = pages
        .iter()
        .map(|p| {
            let mut m = HashMap::new();
            for w in words(p) {
                *m.entry(w).or_insert(0) += 1;
            }
            m
        })
        .collect();
    let n = pages.len().max(1) as f64;
    let mut scored: Vec<(f64, usize)> = page_words
        .iter()
        .enumerate()
        .map(|(i, m)| {
            let s: f64 = q
                .iter()
                .map(|w| {
                    let df = page_words.iter().filter(|pm| pm.contains_key(w)).count() as f64;
                    let tf = *m.get(w).unwrap_or(&0) as f64;
                    if tf == 0.0 { 0.0 } else { (1.0 + tf.ln()) * (n / df).ln().max(0.1) }
                })
                .sum();
            (s, i + 1)
        })
        .filter(|(s, _)| *s > 0.0)
        .collect();
    scored.sort_by(|a, b| b.0.total_cmp(&a.0));
    scored.into_iter().take(k).map(|(_, p)| p).collect()
}

/// The digits of a figure as written ("$1,234.5m" -> "1234.5"), for checking it against a page.
fn digits(s: &str) -> String {
    let t: String = s.chars().filter(|c| c.is_ascii_digit() || *c == '.').collect();
    t.trim_matches('.').to_string()
}

/// Is the figure printed on the page? Commas and spaces inside numbers are ignored; a figure
/// with no digits counts as found.
pub fn figure_on_page(figure: &str, page: &str) -> bool {
    let f = digits(figure);
    if f.is_empty() {
        return true;
    }
    let squeezed: String = page.chars().filter(|c| !matches!(c, ',' | ' ' | '\u{a0}')).collect();
    let mut from = 0;
    while let Some(i) = squeezed[from..].find(&f) {
        let at = from + i;
        // Not part of a longer number (1234 inside 21234.5).
        let before = squeezed[..at].chars().last();
        let after = squeezed[at + f.len()..].chars().next();
        let edge = |c: Option<char>| !c.is_some_and(|c| c.is_ascii_digit());
        let after_ok = edge(after) && !(after == Some('.') && squeezed[at + f.len() + 1..].chars().next().is_some_and(|c| c.is_ascii_digit()));
        if edge(before) && after_ok {
            return true;
        }
        from = at + 1;
    }
    false
}

/// One point the model made, with the page it cites.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Point {
    pub text: String,
    #[serde(default)]
    pub page: Option<usize>,
    /// Filled in after checking: the page exists and any figure in the text is printed on it.
    #[serde(default)]
    pub checked: Option<bool>,
}

/// A figure for this period against the comparison period.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Figure {
    pub measure: String,
    #[serde(default)]
    pub this: String,
    #[serde(default)]
    pub last: String,
    #[serde(default)]
    pub change: String,
    #[serde(default)]
    pub page: Option<usize>,
    #[serde(default)]
    pub checked: Option<bool>,
}

/// What the model made of a report.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Summary {
    #[serde(default)]
    pub period: String,
    #[serde(default)]
    pub headline: String,
    #[serde(default)]
    pub figures: Vec<Figure>,
    #[serde(default)]
    pub outlook: Vec<Point>,
    #[serde(default)]
    pub dividends: Vec<Point>,
    #[serde(default)]
    pub debt: Vec<Point>,
    #[serde(default)]
    pub risks: Vec<Point>,
    #[serde(default)]
    pub changes: Vec<Point>,
    #[serde(default)]
    pub tone: String,
}

fn check_point(p: &mut Point, pages: &[String]) {
    p.checked = Some(match p.page.and_then(|n| n.checked_sub(1)).and_then(|i| pages.get(i)) {
        None => false,
        Some(page) => p.text.split_whitespace().filter(|w| w.chars().any(|c| c.is_ascii_digit())).all(|w| figure_on_page(w, page)),
    });
}

/// Marks every figure and point as checked or not against the report's pages.
pub fn check(summary: &mut Summary, pages: &[String]) {
    for f in &mut summary.figures {
        f.checked = Some(match f.page.and_then(|n| n.checked_sub(1)).and_then(|i| pages.get(i)) {
            None => false,
            Some(page) => figure_on_page(&f.this, page) && (f.last.is_empty() || figure_on_page(&f.last, page)),
        });
    }
    for list in [&mut summary.outlook, &mut summary.dividends, &mut summary.debt, &mut summary.risks, &mut summary.changes] {
        for p in list.iter_mut() {
            check_point(p, pages);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cleaning() {
        assert_eq!(clean_page("  Revenue   rose\n\n to new-\nhighs  "), "Revenue rose\nto newhighs");
    }

    #[test]
    fn chunking() {
        let pages: Vec<String> = vec!["a".repeat(30), String::new(), "b".repeat(30), "c".repeat(120)];
        let c = chunks(&pages, 60);
        assert_eq!((c[0].first, c[0].last), (1, 1));
        assert!(c[0].text.starts_with("[p.1]\n"));
        assert_eq!((c[1].first, c[1].last), (3, 3));
        assert!(c.iter().all(|x| x.text.len() <= 70), "{c:?}");
        assert!(c.iter().filter(|x| x.first == 4).count() >= 2);
        assert_eq!(c.iter().map(|x| x.text.matches('c').count()).sum::<usize>(), 120);
    }

    #[test]
    fn the_parts_worth_reading() {
        let p = |s: &str| s.to_string();
        let report = vec![
            p("Annual report\nItem 1. Business 3\nItem 1A. Risk Factors 9\nItem 2. Properties\nItem 3. Legal\nItem 7. Management's Discussion 20\nItem 8. Accounts 40"),
            p("Item 1. Business\nWe make widgets"),
            p("More about widgets"),
            p("Item 1A. Risk Factors\nMany"),
            p("Even more risks"),
            p("ITEM 7. MANAGEMENT'S DISCUSSION\nRevenue rose"),
            p("Item 8. Financial Statements"),
            p("Notes"),
        ];
        let m = main_part(&report);
        assert_eq!(m.iter().map(|x| !x.is_empty()).collect::<Vec<_>>(), [false, true, true, true, false, true, true, false]);
        assert_eq!(chunks(&m, 10_000)[0].first, 2);
        let other = vec![p("Chair's letter"), p("Results")];
        assert_eq!(main_part(&other), other);
    }

    #[test]
    fn finding_pages() {
        let pages = vec!["Revenue rose on widget sales".to_string(), "The board declared a final dividend of 12 cents".to_string(), "Dividend policy and capital".to_string(), "Other matters".to_string()];
        assert_eq!(best_pages(&pages, "What did they say about the final dividend?", 2), vec![2, 3]);
        assert!(best_pages(&pages, "the and", 2).is_empty());
    }

    #[test]
    fn figures_on_pages() {
        let page = "Revenue was $1,234.5 million, up 12% on last year's 1,102.0m. Net profit 21,234.";
        assert!(figure_on_page("$1,234.5m", page));
        assert!(figure_on_page("12%", page));
        assert!(figure_on_page("1102.0", page));
        assert!(!figure_on_page("1234", page));
        assert!(!figure_on_page("999", page));
        assert!(figure_on_page("strong", page));
    }

    #[test]
    fn checking() {
        let pages = vec!["Revenue 1,200 (last year 1,000). Dividend 8 cents.".to_string()];
        let mut s = Summary {
            figures: vec![
                Figure { measure: "Revenue".into(), this: "1,200".into(), last: "1,000".into(), page: Some(1), ..Default::default() },
                Figure { measure: "Profit".into(), this: "300".into(), page: Some(1), ..Default::default() },
                Figure { measure: "Cash".into(), this: "1,200".into(), page: Some(9), ..Default::default() },
            ],
            dividends: vec![Point { text: "Dividend of 8 cents".into(), page: Some(1), checked: None }, Point { text: "Dividend of 9 cents".into(), page: Some(1), checked: None }],
            ..Default::default()
        };
        check(&mut s, &pages);
        assert_eq!(s.figures.iter().map(|f| f.checked).collect::<Vec<_>>(), vec![Some(true), Some(false), Some(false)]);
        assert_eq!(s.dividends.iter().map(|f| f.checked).collect::<Vec<_>>(), vec![Some(true), Some(false)]);
    }
}

//! The companies worth holding beside each one followed: its rivals and the leaders of its
//! industry. They come from `data/related.json` where that names some, otherwise from the
//! downloaded markets: the nearest in size in the same industry, and the industry's largest.

use crate::calendar::has_company_dates;
use crate::defaults::resolve;
use crate::Service;
use mm_core::screen::Facts;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

const NEAR: usize = 3;
const LARGEST: usize = 2;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Related {
    pub symbol: String,
    /// What makes it related, in a few words.
    #[serde(default)]
    pub why: String,
    #[serde(default)]
    pub name: String,
}

/// Rivals out of the downloaded markets. Only companies of the same industry count.
fn from_markets(base: &Facts, all: &[Facts]) -> Vec<Related> {
    let Some(industry) = base.industry.as_deref().filter(|i| !i.is_empty()) else { return vec![] };
    let mut seen: HashSet<String> = HashSet::from([base.name.to_lowercase()]);
    let mut same: Vec<&Facts> = all.iter().filter(|f| f.symbol != base.symbol && f.industry.as_deref() == Some(industry) && f.value_usd.is_some_and(|v| v > 0.0)).collect();
    same.sort_by(|a, b| b.value_usd.unwrap_or(0.0).total_cmp(&a.value_usd.unwrap_or(0.0)));
    // One line a company, whichever of its shares is worth more.
    same.retain(|f| seen.insert(f.name.to_lowercase()));
    let mut out: Vec<Related> = same.iter().take(LARGEST).map(|f| Related { symbol: f.symbol.clone(), why: format!("One of the largest in {}", industry.to_lowercase()), name: f.name.clone() }).collect();
    if let Some(size) = base.value_usd.filter(|v| *v > 0.0) {
        let gap = |f: &&Facts| (f.value_usd.unwrap_or(1.0) / size).ln().abs();
        let mut near: Vec<&Facts> = same.into_iter().skip(LARGEST).collect();
        near.sort_by(|a, b| gap(a).total_cmp(&gap(b)));
        out.extend(near.into_iter().take(NEAR).map(|f| Related { symbol: f.symbol.clone(), why: format!("Near in size, also in {}", industry.to_lowercase()), name: f.name.clone() }));
    }
    out
}

impl Service {
    fn related_file(&self) -> HashMap<String, Vec<Related>> {
        let path = self.home.join("data").join("related.json");
        std::fs::read_to_string(path).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
    }

    /// The related companies of each of these.
    pub(crate) fn related_to(&self, symbols: &[String]) -> HashMap<String, Vec<Related>> {
        let file = self.related_file();
        let all = if symbols.iter().all(|s| file.contains_key(s)) { vec![] } else { self.every_company().0 };
        symbols
            .iter()
            .map(|s| {
                let mut v = match file.get(s) {
                    Some(v) => v.iter().map(|r| Related { symbol: resolve(&r.symbol), why: r.why.clone(), name: r.name.clone() }).collect(),
                    None => all.iter().find(|f| f.symbol == *s).map(|b| from_markets(b, &all)).unwrap_or_default(),
                };
                let mut seen = HashSet::from([s.clone()]);
                v.retain(|r| has_company_dates(&r.symbol) && !r.symbol.ends_with(".PVT") && seen.insert(r.symbol.clone()));
                (s.clone(), v)
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Made-up companies.
    fn f(symbol: &str, industry: &str, value: f64) -> Facts {
        Facts { symbol: symbol.into(), name: format!("Example {symbol}"), industry: Some(industry.into()), value_usd: Some(value), ..Default::default() }
    }

    #[test]
    fn the_largest_and_the_nearest_in_the_industry() {
        let base = f("ZZA", "Widgets", 100.0);
        let mut all: Vec<Facts> = [("ZZB", 90.0), ("ZZC", 5.0), ("ZZD", 5000.0), ("ZZE", 150.0), ("ZZF", 3000.0), ("ZZG", 40.0)].iter().map(|(s, v)| f(s, "Widgets", *v)).collect();
        all.push(f("ZZH", "Bridges", 100.0));
        all.push(base.clone());
        let r = from_markets(&base, &all);
        assert_eq!(r.iter().map(|x| x.symbol.as_str()).collect::<Vec<_>>(), ["ZZD", "ZZF", "ZZB", "ZZE", "ZZG"]);
        assert_eq!(r[0].why, "One of the largest in widgets");
        assert!(from_markets(&Facts { industry: None, ..base }, &all).is_empty());
    }

    #[test]
    fn a_file_names_them() {
        let dir = std::env::temp_dir().join(format!("mm-related-{}", std::process::id()));
        let svc = Service::open(&dir).unwrap();
        std::fs::create_dir_all(dir.join("data")).unwrap();
        std::fs::write(dir.join("data/related.json"), r#"{"ZZQ.NZ":[{"symbol":"ZZB","why":"Makes the same widgets","name":"Zed Widgets"},{"symbol":"ZZB"},{"symbol":"ZZQ.NZ"},{"symbol":"^GSPC"}]}"#).unwrap();
        let r = svc.related_to(&["ZZQ.NZ".into(), "ZZX".into()]);
        assert_eq!(r["ZZQ.NZ"], [Related { symbol: "ZZB".into(), why: "Makes the same widgets".into(), name: "Zed Widgets".into() }]);
        assert!(r["ZZX"].is_empty());
        let _ = std::fs::remove_dir_all(dir);
    }
}

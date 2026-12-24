//! New versions of the app itself: which there are, and which are newer than this one.

use serde::{Deserialize, Serialize};

/// A version published on GitHub.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Release {
    pub version: String,
    /// What is new in it, in a line.
    pub what: String,
    pub at: i64,
    /// Its page on GitHub.
    pub page: String,
    /// The installer: where it is, its size, and its SHA-256 as GitHub worked it out.
    pub url: String,
    pub bytes: u64,
    pub sha256: String,
}

/// "0.2.178", with or without a v in front, as numbers to compare.
pub fn number(version: &str) -> Option<[u32; 3]> {
    let mut parts = version.trim().trim_start_matches('v').split('.').map(|p| p.parse::<u32>().ok());
    let n = [parts.next()??, parts.next()??, parts.next()??];
    parts.next().is_none().then_some(n)
}

/// The versions newer than this one, newest first.
pub fn newer(all: &[Release], mine: &str) -> Vec<Release> {
    let Some(mine) = number(mine) else { return vec![] };
    let mut out: Vec<_> = all.iter().filter_map(|r| Some((number(&r.version)?, r))).filter(|r| r.0 > mine).collect();
    out.sort_by_key(|r| std::cmp::Reverse(r.0));
    out.into_iter().map(|r| r.1.clone()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_compare_as_numbers() {
        assert_eq!(number("v0.2.178"), Some([0, 2, 178]));
        assert_eq!([number("0.2"), number("0.2.1-beta"), number("0.2.1.5"), number("")], [None; 4]);
        let r = |v: &str| Release { version: v.into(), what: String::new(), at: 0, page: String::new(), url: String::new(), bytes: 0, sha256: String::new() };
        let all = [r("0.2.9"), r("0.2.100"), r("0.2.20"), r("nightly")];
        let got = |mine: &str| newer(&all, mine).into_iter().map(|r| r.version).collect::<Vec<_>>();
        assert_eq!(got("0.2.9"), ["0.2.100", "0.2.20"]);
        assert!(got("0.2.100").is_empty() && got("demo").is_empty());
    }
}

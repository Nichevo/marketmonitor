//! Newsdesk, the news app on the same PC (local API, default http://127.0.0.1:8020): stories
//! that name a company, for the chart's news markers. Companies are entities `company:SYMBOL`.

use crate::{Result, SourceError};
use chrono::{DateTime, NaiveDateTime};
use serde::{Deserialize, Serialize};

pub const DEFAULT_URL: &str = "http://127.0.0.1:8020";

/// One story: a group of articles about the same thing.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Story {
    /// Watchlist symbols the story is about (filled in by the caller).
    #[serde(default)]
    pub symbols: Vec<String>,
    pub id: String,
    pub title: String,
    /// When it started (Unix seconds).
    pub at: i64,
    pub articles: i64,
    pub outlets: i64,
    pub score: Option<f64>,
    pub market_moving: bool,
    pub outlet_names: Vec<String>,
    pub link: String,
}

/// Only local addresses: the news app runs on this PC or the home network.
pub fn base_ok(base: &str) -> bool {
    let b = base.trim_end_matches('/');
    let host = b.strip_prefix("http://").or_else(|| b.strip_prefix("https://")).unwrap_or("");
    let host = host.split([':', '/']).next().unwrap_or("");
    host == "localhost" || host == "127.0.0.1" || host.starts_with("192.168.") || host.starts_with("10.") || host.ends_with(".local")
}

/// The stories address for a symbol: since is "7d", "365d" or an ISO date.
pub fn stories_url(base: &str, symbol: &str, since: &str, limit: usize) -> Option<String> {
    if !base_ok(base) || symbol.is_empty() || !symbol.chars().all(|c| c.is_ascii_alphanumeric() || "^=.-".contains(c)) {
        return None;
    }
    let sym = symbol.replace('^', "%5E").replace('=', "%3D");
    Some(format!("{}/api/entity/company:{sym}/stories?since={since}&min_outlets=1&limit={limit}", base.trim_end_matches('/')))
}

/// Times in Newsdesk answers: ISO with or without a zone.
pub fn parse_time(s: &str) -> Option<i64> {
    if let Ok(t) = DateTime::parse_from_rfc3339(s) {
        return Some(t.timestamp());
    }
    for f in ["%Y-%m-%dT%H:%M:%S%.f", "%Y-%m-%d %H:%M:%S%.f", "%Y-%m-%dT%H:%M:%S", "%Y-%m-%d %H:%M:%S"] {
        if let Ok(t) = NaiveDateTime::parse_from_str(s, f) {
            return Some(t.and_utc().timestamp());
        }
    }
    None
}

#[derive(Deserialize)]
struct Answer {
    /// `/api/entity/{id}/stories` answers `stories`; `/api/stories` answers `rows`.
    #[serde(default, alias = "rows")]
    stories: Vec<RawStory>,
}

#[derive(Deserialize)]
struct RawStory {
    id: serde_json::Value,
    #[serde(default)]
    title: Option<String>,
    #[serde(default)]
    started_at: Option<String>,
    #[serde(default)]
    first_seen: Option<String>,
    #[serde(default)]
    articles: Option<i64>,
    #[serde(default)]
    outlets: Option<i64>,
    #[serde(default)]
    score: Option<f64>,
    #[serde(default)]
    market_moving: Option<serde_json::Value>,
    #[serde(default)]
    outlet_names: Vec<String>,
    #[serde(default)]
    link: Option<String>,
}

/// Reads a stories answer. `base` makes the story link when the answer has none.
pub fn parse_stories_from(text: &str, base: &str) -> Result<Vec<Story>> {
    let mut s = parse_stories(text)?;
    for x in &mut s {
        if x.link.is_empty() {
            x.link = format!("{}/story/{}", base.trim_end_matches('/'), x.id);
        }
    }
    Ok(s)
}

pub fn parse_stories(text: &str) -> Result<Vec<Story>> {
    let a: Answer = serde_json::from_str(text).map_err(|e| SourceError::Parse(e.to_string()))?;
    let mut out: Vec<Story> = a
        .stories
        .into_iter()
        .filter_map(|r| {
            let at = r.started_at.as_deref().and_then(parse_time).or_else(|| r.first_seen.as_deref().and_then(parse_time))?;
            Some(Story {
                symbols: vec![],
                id: match r.id {
                    serde_json::Value::String(s) => s,
                    other => other.to_string(),
                },
                title: r.title.unwrap_or_default(),
                at,
                articles: r.articles.unwrap_or(0),
                outlets: r.outlets.unwrap_or(0),
                score: r.score,
                market_moving: matches!(r.market_moving, Some(serde_json::Value::Bool(true))) || r.market_moving.as_ref().and_then(|v| v.as_i64()).is_some_and(|n| n != 0),
                outlet_names: r.outlet_names,
                link: r.link.unwrap_or_default(),
            })
        })
        .collect();
    out.sort_by_key(|s| s.at);
    Ok(out)
}

/// Newsdesk's "Markets and finance" topic (`/api/stories?theme=markets`), most important first.
pub fn market_url(base: &str, days: f64) -> Option<String> {
    if !base_ok(base) {
        return None;
    }
    Some(format!("{}/api/stories?days={days}&min_outlets=1&theme=markets&sort=score", base.trim_end_matches('/')))
}

pub async fn fetch_market(client: &reqwest::Client, base: &str, days: f64) -> Result<Vec<Story>> {
    let url = market_url(base, days).ok_or_else(|| SourceError::BadSymbol(base.into()))?;
    let r = client.get(url).timeout(std::time::Duration::from_secs(8)).send().await?;
    if !r.status().is_success() {
        return Err(SourceError::Status { source_name: "Newsdesk", status: r.status().as_u16() });
    }
    parse_stories_from(&r.text().await?, base)
}

pub async fn fetch_stories(client: &reqwest::Client, base: &str, symbol: &str, since: &str) -> Result<Vec<Story>> {
    let url = stories_url(base, symbol, since, 200).ok_or_else(|| SourceError::BadSymbol(symbol.into()))?;
    let r = client.get(url).timeout(std::time::Duration::from_secs(5)).send().await?;
    if r.status().as_u16() == 404 {
        // The news app does not follow this company.
        return Ok(vec![]);
    }
    if !r.status().is_success() {
        return Err(SourceError::Status { source_name: "Newsdesk", status: r.status().as_u16() });
    }
    parse_stories_from(&r.text().await?, base)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn urls_stay_local() {
        assert_eq!(stories_url(DEFAULT_URL, "ZZZQ.NZ", "30d", 50).unwrap(), "http://127.0.0.1:8020/api/entity/company:ZZZQ.NZ/stories?since=30d&min_outlets=1&limit=50");
        assert!(stories_url("https://example.com", "ZZZQ", "7d", 50).is_none());
        assert!(stories_url(DEFAULT_URL, "../x", "7d", 50).is_none());
        assert!(base_ok("http://localhost:8020/"));
    }

    #[test]
    fn reads_stories() {
        let j = r#"{"entity":{"id":"company:ZZZQ"},"since":"2031-01-01","stories":[
          {"id":12,"title":"Example Co wins big order","started_at":"2031-01-05T03:00:00+00:00","first_seen":"2031-01-05T03:10:00","articles":9,"outlets":5,"score":7.5,"market_moving":true,"outlet_names":["Paper A","Paper B"],"link":"http://127.0.0.1:8020/story/12"},
          {"id":10,"title":"Example Co chief speaks","started_at":null,"first_seen":"2031-01-02 08:00:00","articles":2,"outlets":1,"score":null,"market_moving":false,"outlet_names":[],"link":"http://127.0.0.1:8020/story/10"},
          {"id":11,"title":"No time","started_at":null,"first_seen":null}]}"#;
        let s = parse_stories(j).unwrap();
        assert_eq!(s.len(), 2);
        assert_eq!(s[0].id, "10");
        assert_eq!(s[1].title, "Example Co wins big order");
        assert!(s[1].market_moving);
        assert_eq!(parse_time("2031-01-05T03:00:00Z"), Some(1925348400));
    }

    #[test]
    fn reads_market_rows() {
        let j = r#"{"rows":[{"id":7,"title":"Example central bank surprises","started_at":"2031-01-05T03:00:00","articles":20,"outlets":12,"market_moving":1}],"total":1}"#;
        let s = parse_stories_from(j, "http://127.0.0.1:8020/").unwrap();
        assert_eq!(s.len(), 1);
        assert!(s[0].market_moving);
        assert_eq!(s[0].link, "http://127.0.0.1:8020/story/7");
        assert!(market_url("http://127.0.0.1:8020", 2.0).unwrap().ends_with("/api/stories?days=2&min_outlets=1&theme=markets&sort=score"));
    }
}

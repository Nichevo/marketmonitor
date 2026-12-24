//! Newsdesk, the news app on the same PC (local API, default http://127.0.0.1:8020): stories
//! that name a company, for the chart's news markers. Companies are entities `company:SYMBOL`.

use crate::seen::{self, noted};
use crate::{Result, SourceError};
use chrono::{DateTime, NaiveDateTime};
use serde::{Deserialize, Serialize};

pub const DEFAULT_URL: &str = "http://127.0.0.1:8020";

/// One story: a group of articles about the same thing.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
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
    /// Newsdesk's themes (markets, economy, ...).
    #[serde(default)]
    pub themes: Vec<String>,
    /// "NZX" or "ASX": not a story but a company's announcement there (its number is the link).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub exchange: Option<String>,
}

/// Only local addresses: the news app runs on this PC or the home network.
pub fn base_ok(base: &str) -> bool {
    let b = base.trim_end_matches('/');
    let host = b.strip_prefix("http://").or_else(|| b.strip_prefix("https://")).unwrap_or("");
    let host = host.split([':', '/']).next().unwrap_or("");
    host == "localhost" || host == "127.0.0.1" || host.starts_with("192.168.") || host.starts_with("10.") || host.ends_with(".local")
}

/// The stories address for a company: since is "7d", "365d" or an ISO date.
pub fn stories_url(base: &str, symbol: &str, since: &str, limit: usize) -> Option<String> {
    entity_url(base, "company", symbol, since, limit)
}

/// The stories address for any entity `kind:symbol` (company, index, currency, rate, ...).
pub fn entity_url(base: &str, kind: &str, symbol: &str, since: &str, limit: usize) -> Option<String> {
    if !base_ok(base) || symbol.is_empty() || !symbol.chars().all(|c| c.is_ascii_alphanumeric() || "^=.-".contains(c)) || !kind.chars().all(|c| c.is_ascii_lowercase()) {
        return None;
    }
    let sym = symbol.replace('^', "%5E").replace('=', "%3D");
    Some(format!("{}/api/entity/{kind}:{sym}/stories?since={since}&min_outlets=1&limit={limit}", base.trim_end_matches('/')))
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
    /// A list, or a comma list.
    #[serde(default)]
    themes: Option<serde_json::Value>,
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
                themes: match r.themes {
                    Some(serde_json::Value::Array(a)) => a.iter().filter_map(|x| x.as_str()).map(String::from).collect(),
                    Some(serde_json::Value::String(s)) => s.split(',').map(str::trim).filter(|x| !x.is_empty()).map(String::from).collect(),
                    _ => vec![],
                },
                exchange: None,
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

/// Newsdesk's article search (`/api/search`): `query` uses its search words, such as
/// `"New Zealand dollar" OR RBNZ`. `since` is an ISO date.
pub fn search_url(base: &str, query: &str, since: &str, limit: usize) -> Option<String> {
    if !base_ok(base) || query.trim().is_empty() {
        return None;
    }
    let url = format!("{}/api/search", base.trim_end_matches('/'));
    let limit = limit.to_string();
    reqwest::Url::parse_with_params(&url, [("q", query), ("since", since), ("sort", "newest"), ("limit", limit.as_str()), ("field", "all")])
        .ok()
        .map(|u| u.to_string())
}

#[derive(Deserialize)]
struct SearchAnswer {
    #[serde(default)]
    rows: Vec<RawArticle>,
}

#[derive(Deserialize)]
struct RawArticle {
    id: serde_json::Value,
    #[serde(default)]
    headline: Option<String>,
    #[serde(default)]
    en_headline: Option<String>,
    #[serde(default)]
    seen_at: Option<String>,
    #[serde(default)]
    published_at: Option<String>,
    #[serde(default)]
    copies: Option<i64>,
}

/// Reads a search answer as one-article stories (same headline only once), opening in
/// Newsdesk's reader.
pub fn parse_search(text: &str, base: &str) -> Result<Vec<Story>> {
    let a: SearchAnswer = serde_json::from_str(text).map_err(|e| SourceError::Parse(e.to_string()))?;
    let mut seen = std::collections::HashSet::new();
    let mut out = vec![];
    for r in a.rows {
        let Some(at) = r.seen_at.as_deref().and_then(parse_time).or_else(|| r.published_at.as_deref().and_then(parse_time)) else { continue };
        let title = r.en_headline.filter(|t| !t.trim().is_empty()).or(r.headline).unwrap_or_default();
        if title.trim().is_empty() || !seen.insert(title.trim().to_lowercase()) {
            continue;
        }
        let id = match r.id {
            serde_json::Value::String(s) => s,
            other => other.to_string(),
        };
        out.push(Story {
            symbols: vec![],
            link: format!("{}/read/{id}", base.trim_end_matches('/')),
            id: format!("a{id}"),
            title,
            at,
            articles: 1 + r.copies.unwrap_or(0),
            outlets: 1,
            score: None,
            market_moving: false,
            outlet_names: vec![],
            themes: vec![],
            exchange: None,
        });
    }
    out.sort_by_key(|s| s.at);
    Ok(out)
}

pub async fn fetch_search(client: &reqwest::Client, base: &str, query: &str, since: &str, limit: usize) -> Result<Vec<Story>> {
    noted(&seen::NEWSDESK, async {
        let url = search_url(base, query, since, limit).ok_or_else(|| SourceError::BadSymbol(query.into()))?;
        let r = client.get(url).timeout(std::time::Duration::from_secs(8)).send().await?;
        if !r.status().is_success() {
            return Err(SourceError::Status { source_name: "Newsdesk", status: r.status().as_u16() });
        }
        parse_search(&r.text().await?, base)
    })
    .await
}

pub async fn fetch_market(client: &reqwest::Client, base: &str, days: f64) -> Result<Vec<Story>> {
    noted(&seen::NEWSDESK, async {
        let url = market_url(base, days).ok_or_else(|| SourceError::BadSymbol(base.into()))?;
        let r = client.get(url).timeout(std::time::Duration::from_secs(8)).send().await?;
        if !r.status().is_success() {
            return Err(SourceError::Status { source_name: "Newsdesk", status: r.status().as_u16() });
        }
        parse_stories_from(&r.text().await?, base)
    })
    .await
}

pub async fn fetch_stories(client: &reqwest::Client, base: &str, symbol: &str, since: &str) -> Result<Vec<Story>> {
    fetch_entity(client, base, "company", symbol, since).await
}

/// Stories tagged with `kind:symbol`; none when Newsdesk does not follow it.
pub async fn fetch_entity(client: &reqwest::Client, base: &str, kind: &str, symbol: &str, since: &str) -> Result<Vec<Story>> {
    noted(&seen::NEWSDESK, async {
        let url = entity_url(base, kind, symbol, since, 200).ok_or_else(|| SourceError::BadSymbol(symbol.into()))?;
        let r = client.get(url).timeout(std::time::Duration::from_secs(5)).send().await?;
        if r.status().as_u16() == 404 {
            // The news app does not follow this company.
            return Ok(vec![]);
        }
        if !r.status().is_success() {
            return Err(SourceError::Status { source_name: "Newsdesk", status: r.status().as_u16() });
        }
        parse_stories_from(&r.text().await?, base)
    })
    .await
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
    fn search_urls() {
        let u = search_url(DEFAULT_URL, "\"Example dollar\" OR EXB", "2031-01-01", 20).unwrap();
        assert!(u.starts_with("http://127.0.0.1:8020/api/search?q=%22Example+dollar%22+OR+EXB&since=2031-01-01"), "{u}");
        assert!(search_url("https://example.com", "gold", "2031-01-01", 20).is_none());
        assert_eq!(entity_url(DEFAULT_URL, "currency", "ZZZUSD=X", "7d", 5).unwrap(), "http://127.0.0.1:8020/api/entity/currency:ZZZUSD%3DX/stories?since=7d&min_outlets=1&limit=5");
        assert!(entity_url(DEFAULT_URL, "Bad:", "X", "7d", 5).is_none());
    }

    #[test]
    fn reads_search() {
        let j = r#"{"total":3,"rows":[
          {"id":7,"url":"https://example.com/a","headline":"Example dollar slips","seen_at":"2031-01-05T03:00:00+00:00","copies":2},
          {"id":8,"url":"https://example.com/b","headline":"Example dollar slips","seen_at":"2031-01-05T04:00:00+00:00"},
          {"id":9,"headline":"Ejemplo","en_headline":"Example bank holds","seen_at":"2031-01-04 01:00:00"}]}"#;
        let s = parse_search(j, DEFAULT_URL).unwrap();
        assert_eq!(s.len(), 2);
        assert_eq!(s[0].title, "Example bank holds");
        assert_eq!(s[1].link, "http://127.0.0.1:8020/read/7");
        assert_eq!(s[1].articles, 3);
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

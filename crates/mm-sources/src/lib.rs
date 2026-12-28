//! Outside data sources. Each source has a pure part (building URLs, reading answers), which is
//! tested on saved answers, and a small async part that fetches.

pub mod announcements;
pub mod asic;
pub mod cftc;
pub mod company;
pub mod congress;
pub mod econ;
pub mod fred;
pub mod imf;
pub mod markets;
pub mod newreports;
pub mod newsdesk;
pub mod ollama;
pub mod people;
pub mod profile;
pub mod releases;
pub mod sec;
pub mod seen;
pub mod sec_reports;
pub mod worldmodel;
pub mod simplicity;
pub mod stooq;
pub mod updates;
pub mod yahoo;

#[derive(Debug, thiserror::Error)]
pub enum SourceError {
    #[error("not a symbol we can look up: {0}")]
    BadSymbol(String),
    #[error("network: {0}")]
    Network(#[from] reqwest::Error),
    #[error("{source_name} answered {status}")]
    Status { source_name: &'static str, status: u16 },
    #[error("unexpected answer: {0}")]
    Parse(String),
    #[error("no data for {0}")]
    NoData(String),
}

impl SourceError {
    /// The source answered and has nothing for this symbol (delisted, renamed, or an interval it
    /// doesn't keep), so asking again soon is pointless. Anything else (no network, too many
    /// requests) is worth another try.
    pub fn is_final(&self) -> bool {
        match self {
            SourceError::BadSymbol(_) | SourceError::NoData(_) => true,
            SourceError::Status { status, .. } => matches!(status, 400 | 404 | 422),
            SourceError::Network(_) | SourceError::Parse(_) => false,
        }
    }
}

pub type Result<T> = std::result::Result<T, SourceError>;

/// The HTTP client every source shares: rustls, gzip, a 20-second timeout and a plain browser
/// User-Agent (Yahoo refuses clients without one). Nothing about the person is sent.
pub fn client() -> reqwest::Client {
    reqwest::Client::builder()
        .user_agent("Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0 Safari/537.36")
        .timeout(std::time::Duration::from_secs(20))
        .gzip(true)
        .build()
        .expect("http client")
}

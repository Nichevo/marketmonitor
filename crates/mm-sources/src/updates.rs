//! New versions of the app, from its public page on GitHub. The installer is only kept when it is,
//! byte for byte, the file whose SHA-256 GitHub gives for it.

use crate::seen::{self, noted};
use crate::{Result, SourceError};
use mm_core::updates::{number, Release};
use reqwest::Client;
use sha2::{Digest, Sha256};
use std::io::Write;
use std::path::Path;
use std::time::Duration;

/// An installer is about 10 MB; anything near this is something else.
const TOO_BIG: u64 = 300_000_000;

/// Where versions are listed, and what every installer's address starts with.
#[derive(Debug, Clone, PartialEq)]
pub struct Place {
    pub list: String,
    pub files: String,
}

impl Place {
    /// `other` is for tests: a stand-in on this PC. An address anywhere else is ignored.
    pub fn new(other: Option<&str>) -> Self {
        match other.map(|o| o.trim_end_matches('/')).filter(|o| o.strip_prefix("http://127.0.0.1:").is_some_and(|port| port.parse::<u16>().is_ok())) {
            Some(o) => Self { list: format!("{o}/releases"), files: format!("{o}/") },
            None => Self { list: "https://api.github.com/repos/Nichevo/marketmonitor/releases?per_page=50".into(), files: "https://github.com/Nichevo/marketmonitor/releases/download/".into() },
        }
    }
}

/// GitHub's list of releases. Drafts, trial versions and ones without an installer that can be
/// checked are left out.
pub fn parse_releases(json: &str, files: &str) -> Result<Vec<Release>> {
    let all: Vec<serde_json::Value> = serde_json::from_str(json).map_err(|e| SourceError::Parse(e.to_string()))?;
    let read = |r: &serde_json::Value| -> Option<Release> {
        if r["draft"].as_bool()? || r["prerelease"].as_bool()? {
            return None;
        }
        let version = r["tag_name"].as_str()?.trim_start_matches('v').to_string();
        number(&version)?;
        let setup = r["assets"].as_array()?.iter().find(|a| a["name"].as_str().is_some_and(|n| n.ends_with("-setup.exe")))?;
        let sha256 = setup["digest"].as_str()?.strip_prefix("sha256:")?.to_lowercase();
        let url = setup["browser_download_url"].as_str()?.to_string();
        if sha256.len() != 64 || !url.starts_with(files) {
            return None;
        }
        Some(Release {
            version,
            what: r["body"].as_str().unwrap_or_default().lines().map(str::trim).find(|l| !l.is_empty()).unwrap_or_default().chars().take(200).collect(),
            at: chrono::DateTime::parse_from_rfc3339(r["published_at"].as_str()?).ok()?.timestamp(),
            page: r["html_url"].as_str().unwrap_or_default().to_string(),
            url,
            bytes: setup["size"].as_u64()?,
            sha256,
        })
    };
    Ok(all.iter().filter_map(read).collect())
}

pub async fn fetch_releases(client: &Client, place: &Place) -> Result<Vec<Release>> {
    noted(&seen::VERSIONS, async {
        let r = client.get(&place.list).header("Accept", "application/vnd.github+json").send().await?;
        if !r.status().is_success() {
            return Err(SourceError::Status { source_name: "GitHub", status: r.status().as_u16() });
        }
        parse_releases(&r.text().await?, &place.files)
    })
    .await
}

/// Downloads an installer to a file. `told` hears how many bytes have come. A file that isn't the
/// one published is deleted.
pub async fn download(client: &Client, release: &Release, to: &Path, told: &(dyn Fn(u64) + Send + Sync)) -> Result<()> {
    let odd = |e: std::io::Error| SourceError::Parse(format!("the new version can't be saved: {e}"));
    let mut r = client.get(&release.url).timeout(Duration::from_secs(1800)).send().await?;
    if !r.status().is_success() {
        return Err(SourceError::Status { source_name: "GitHub", status: r.status().as_u16() });
    }
    let part = to.with_extension("part");
    let mut file = std::fs::File::create(&part).map_err(odd)?;
    let (mut sum, mut bytes) = (Sha256::new(), 0u64);
    while let Some(piece) = r.chunk().await? {
        bytes += piece.len() as u64;
        if bytes > TOO_BIG {
            break;
        }
        sum.update(&piece);
        file.write_all(&piece).map_err(odd)?;
        told(bytes);
    }
    file.sync_all().map_err(odd)?;
    drop(file);
    if hex(&sum.finalize()) != release.sha256 {
        let _ = std::fs::remove_file(&part);
        return Err(SourceError::Parse("the download is not the file that was published, so it was deleted".into()));
    }
    std::fs::rename(&part, to).map_err(odd)
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const FILES: &str = "https://example.com/download/";

    fn release(tag: &str, draft: bool, name: &str, digest: &str, url: &str) -> serde_json::Value {
        serde_json::json!({
            "tag_name": tag, "draft": draft, "prerelease": false, "published_at": "2031-02-05T03:12:00Z", "html_url": "https://example.com/v",
            "body": "\n  A new page about widgets \nand more", "assets": [
                { "name": "notes.txt", "digest": digest, "browser_download_url": url, "size": 5 },
                { "name": name, "digest": digest, "browser_download_url": url, "size": 9_000_000 },
            ]
        })
    }

    #[test]
    fn only_versions_that_can_be_checked() {
        let sum = format!("sha256:{}", "Ab".repeat(32));
        let good = format!("{FILES}v0.2.7/Example_0.2.7_x64-setup.exe");
        let all = serde_json::json!([
            release("v0.2.7", false, "Example_0.2.7_x64-setup.exe", &sum, &good),
            release("v0.2.8", true, "Example_0.2.8_x64-setup.exe", &sum, &good),
            release("latest", false, "Example_0.2.8_x64-setup.exe", &sum, &good),
            release("v0.2.9", false, "Example.zip", &sum, &good),
            release("v0.2.10", false, "Example_x64-setup.exe", "", &good),
            release("v0.2.11", false, "Example_x64-setup.exe", &sum, "https://example.org/x64-setup.exe"),
        ]);
        let got = parse_releases(&all.to_string(), FILES).unwrap();
        assert_eq!(got, [Release { version: "0.2.7".into(), what: "A new page about widgets".into(), at: 1_928_027_520, page: "https://example.com/v".into(), url: good, bytes: 9_000_000, sha256: "ab".repeat(32) }]);
        assert!(parse_releases(r#"{"message":"rate limit"}"#, FILES).is_err());
        assert!(parse_releases("[]", FILES).unwrap().is_empty());
    }

    #[test]
    fn only_this_pc_can_stand_in_for_github() {
        assert_eq!(Place::new(Some("http://127.0.0.1:8123/")).files, "http://127.0.0.1:8123/");
        for x in ["http://127.0.0.1:80@example.com", "http://127.0.0.1.example.com:80", "https://example.com", "http://127.0.0.1:"] {
            assert_eq!(Place::new(Some(x)), Place::new(None), "{x}");
        }
    }

    /// One answer to one request, then the server is gone.
    fn serve(body: &'static [u8]) -> String {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let at = format!("http://{}/x64-setup.exe", l.local_addr().unwrap());
        std::thread::spawn(move || {
            let (mut s, _) = l.accept().unwrap();
            let _ = std::io::Read::read(&mut s, &mut [0; 4096]);
            let _ = s.write_all(format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len()).as_bytes()).and_then(|_| s.write_all(body));
        });
        at
    }

    #[tokio::test]
    async fn a_file_that_was_changed_is_not_kept() {
        let dir = std::env::temp_dir().join(format!("mm-update-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let to = dir.join("setup.exe");
        let client = Client::builder().no_proxy().build().unwrap();
        let r = |url: String| Release { version: "0.2.7".into(), what: String::new(), at: 0, page: String::new(), url, bytes: 11, sha256: hex(&Sha256::digest(b"hello world")) };
        let e = download(&client, &r(serve(b"hello w0rld")), &to, &|_| ()).await.unwrap_err();
        assert!(e.to_string().contains("not the file that was published"));
        assert!(std::fs::read_dir(&dir).unwrap().next().is_none(), "nothing left behind");
        let seen = std::sync::atomic::AtomicU64::new(0);
        download(&client, &r(serve(b"hello world")), &to, &|n| seen.store(n, std::sync::atomic::Ordering::SeqCst)).await.unwrap();
        assert_eq!((std::fs::read(&to).unwrap(), seen.into_inner()), (b"hello world".to_vec(), 11));
        std::fs::remove_dir_all(dir).unwrap();
    }
}

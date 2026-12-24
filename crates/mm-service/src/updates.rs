//! Newer versions of the app: looking for them, fetching the installer, and noticing afterwards
//! that this is a new version.

use crate::{paths, upkeep, Service};
use anyhow::{bail, Result};
use chrono::Utc;
use mm_core::updates::{newer, Release};
use mm_sources::updates::{download, fetch_releases, Place};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

const LIST: &str = "update:list";
const RAN: &str = "update:ran";

/// The version that ran last, and the one before it.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Ran {
    pub now: String,
    pub before: Option<String>,
    /// When this version first ran.
    pub since: i64,
}

#[derive(Debug, Clone, Serialize)]
pub struct UpdateView {
    pub ran: Ran,
    /// Newer versions, newest first.
    pub ready: Vec<Release>,
    /// What the last update brought: the versions since the one before, newest first.
    pub got: Vec<Release>,
    /// When GitHub was last asked.
    pub checked: Option<i64>,
    /// Whether they are looked for by themselves.
    pub auto: bool,
    /// Installing from inside the app works on Windows.
    pub can_install: bool,
}

impl Service {
    /// Notes which version is running. Called once, at the start.
    pub fn started(&self, version: &str) {
        let was: Ran = self.saved_json(RAN);
        if was.now == version {
            return;
        }
        let before = Some(was.now).filter(|v| !v.is_empty());
        if let Some(b) = &before {
            upkeep::info(&format!("Changed from version {b} to {version}"));
        }
        self.save_json(RAN, &Ran { now: version.into(), before, since: Utc::now().timestamp() });
        // What was fetched to get here has done its work.
        let _ = std::fs::remove_dir_all(self.updates_folder());
    }

    fn updates_folder(&self) -> PathBuf {
        paths::data_dir(&self.home).join("updates")
    }

    pub fn looks_for_updates(&self) -> bool {
        self.store().setting("update_check").ok().flatten().as_deref() != Some("0")
    }

    pub fn update_view(&self) -> UpdateView {
        let ran: Ran = self.saved_json(RAN);
        let auto = self.looks_for_updates();
        let saved = self.store().blob(LIST).ok().flatten();
        let all: Vec<Release> = saved.as_ref().and_then(|b| serde_json::from_str(&b.1).ok()).unwrap_or_default();
        let ready = newer(&all, &ran.now);
        let mut got = ran.before.as_ref().map(|b| newer(&all, b)).unwrap_or_default();
        got.retain(|r| !ready.contains(r));
        UpdateView { ready, got, ran, checked: saved.map(|b| b.0), auto, can_install: cfg!(windows) }
    }

    /// Asks GitHub which versions there are.
    pub async fn look_for_updates(&self, place: &Place) -> Result<UpdateView> {
        let all = fetch_releases(&self.client, place).await?;
        self.store().put_blob(LIST, Utc::now().timestamp(), &serde_json::to_string(&all)?)?;
        Ok(self.update_view())
    }

    /// Fetches the newest version's installer, ready to run. `told` hears how far it is, from 0
    /// to 1.
    pub async fn fetch_update(&self, place: &Place, told: &(dyn Fn(f64) + Send + Sync)) -> Result<PathBuf> {
        // Asked again, so that it's the newest and its checksum comes straight from GitHub.
        let Some(r) = self.look_for_updates(place).await?.ready.into_iter().next() else { bail!("This is the newest version") };
        let folder = self.updates_folder();
        // Halves of earlier tries.
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder)?;
        let file = folder.join(format!("marketmonitor-{}-setup.exe", r.version));
        upkeep::info(&format!("Fetching version {}", r.version));
        if let Err(e) = download(&self.client, &r, &file, &|n| told(n as f64 / r.bytes.max(1) as f64)).await {
            upkeep::problem(&format!("Version {} could not be fetched: {e}", r.version));
            return Err(e.into());
        }
        Ok(file)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mm_store::Store;

    #[test]
    fn a_new_version_is_noticed_once() {
        let home = std::env::temp_dir().join(format!("mm-updates-{}", std::process::id()));
        let s = Service::with_store(Store::open_in_memory().unwrap(), home.clone());
        s.started("0.2.5");
        assert_eq!(s.update_view().ran.before, None, "a new install has nothing before it");
        let r = |v: &str| Release { version: v.into(), what: "Widgets".into(), at: 0, page: String::new(), url: String::new(), bytes: 1, sha256: String::new() };
        s.save_json(LIST, &vec![r("0.2.5"), r("0.2.7"), r("0.2.6")]);
        assert_eq!(s.update_view().ready.iter().map(|r| r.version.as_str()).collect::<Vec<_>>(), ["0.2.7", "0.2.6"]);
        std::fs::create_dir_all(s.updates_folder()).unwrap();
        s.started("0.2.7");
        let v = s.update_view();
        assert_eq!((v.ran.now.as_str(), v.ran.before.as_deref(), v.ready.len(), v.auto), ("0.2.7", Some("0.2.5"), 0, true));
        assert_eq!(v.got.iter().map(|r| r.version.as_str()).collect::<Vec<_>>(), ["0.2.7", "0.2.6"]);
        assert!(!s.updates_folder().exists());
        s.started("0.2.7");
        assert_eq!(s.update_view().ran.before.as_deref(), Some("0.2.5"));
        std::fs::remove_dir_all(home).unwrap();
    }
}

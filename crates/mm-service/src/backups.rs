//! Backups: one small file a day with what can't be downloaded again, and putting one back.

use crate::paths;
use crate::reports::{pdf_pages, safe_name};
use crate::sync::Service;
use crate::upkeep;
use anyhow::{bail, Result};
use chrono::{Local, NaiveDateTime, Utc};
use mm_core::backups;
use mm_store::backup::{self, Contents, LostReport, SmallFile};
use serde::Serialize;
use std::path::{Path, PathBuf};

/// The window's layout and choices, as it last sent them.
const UI: &str = "ui";
pub(crate) const PROBLEM: &str = "backup";

/// One backup in the folder.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Saved {
    pub file: String,
    /// When it was made, in this PC's time: "2031-02-05T03:12:00".
    pub at: String,
    pub bytes: u64,
    /// What it holds; none if it can't be read.
    pub holds: Option<Contents>,
}

#[derive(Debug, Clone, Serialize)]
pub struct BackupsView {
    pub folder: String,
    /// In the data folder, so on the same disk as the rest.
    pub usual_folder: bool,
    /// Newest first.
    pub list: Vec<Saved>,
    pub now: Contents,
    /// Nothing of the person's is here yet, but there is a backup.
    pub offer: bool,
    pub problem: Option<String>,
}

/// What a restore did.
#[derive(Debug, Clone, Default, Serialize)]
pub struct Restored {
    /// The window's layout and choices, for it to put back.
    pub ui: Option<String>,
    /// Reports being added again from their files, and those whose file is gone.
    pub reports: usize,
    pub gone: usize,
}

/// Nothing worth a backup: a new install.
fn empty(c: &Contents) -> bool {
    c.shares == 0 && c.holdings == 0 && c.alerts == 0
}

/// Moves a damaged database out of the way, with the files SQLite keeps beside it.
pub(crate) fn set_aside(file: &Path) -> Result<PathBuf> {
    let to = file.with_file_name(format!("damaged-{}.db", Local::now().format("%Y-%m-%d-%H%M%S")));
    std::fs::rename(file, &to)?;
    for end in ["-wal", "-shm"] {
        let beside = |f: &Path| PathBuf::from(format!("{}{end}", f.display()));
        if beside(file).exists() {
            std::fs::rename(beside(file), beside(&to))?;
        }
    }
    Ok(to)
}

fn made(folder: &Path) -> Vec<(NaiveDateTime, PathBuf)> {
    let mut out: Vec<_> = std::fs::read_dir(folder)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|f| Some((backups::made_at(f.file_name().to_str()?)?, f.path())))
        .collect();
    out.sort();
    out.reverse();
    out
}

fn saved((at, path): (NaiveDateTime, PathBuf)) -> Saved {
    Saved { file: path.to_string_lossy().into_owned(), at: at.format("%Y-%m-%dT%H:%M:%S").to_string(), bytes: std::fs::metadata(&path).map_or(0, |m| m.len()), holds: backup::look_in(&path).ok() }
}

/// The accounts files and the list of rivals: made by hand or read from reports.
fn small_files(data: &Path) -> Vec<SmallFile> {
    ["related.json", "history", "history/added"]
        .iter()
        .flat_map(|at| {
            let path = data.join(at);
            let names: Vec<String> = if path.is_dir() {
                std::fs::read_dir(&path).into_iter().flatten().flatten().filter_map(|f| f.file_name().into_string().ok()).filter(|n| n.ends_with(".json")).map(|n| format!("{at}/{n}")).collect()
            } else {
                vec![at.to_string()]
            };
            names
        })
        .filter_map(|name| Some((name.clone(), std::fs::read(data.join(&name)).ok()?)))
        .collect()
}

/// Puts back the ones that are missing; one that is there is left as it is.
fn put_back_files(data: &Path, files: &[SmallFile]) -> Result<()> {
    for (name, body) in files {
        // Only plain names inside the data folder.
        if name.split('/').any(|p| p.is_empty() || p == ".." || p.contains(['\\', ':'])) {
            continue;
        }
        let path = data.join(name);
        if !path.exists() {
            std::fs::create_dir_all(path.parent().unwrap_or(data))?;
            std::fs::write(&path, body)?;
        }
    }
    Ok(())
}

impl Service {
    fn data(&self) -> PathBuf {
        paths::data_dir(&self.home)
    }

    /// Where backups go: the chosen folder, otherwise `backups` in the data folder.
    fn backup_folder(&self) -> (PathBuf, bool) {
        let chosen = self.store().setting("backup_dir").ok().flatten().map(|v| v.trim().to_string()).filter(|v| !v.is_empty());
        chosen.map_or_else(|| (self.data().join("backups"), true), |d| (PathBuf::from(d), false))
    }

    pub(crate) fn backup_problem(&self) -> Option<String> {
        self.problems.lock().unwrap_or_else(|e| e.into_inner()).get(PROBLEM).cloned()
    }

    pub(crate) fn last_backup(&self) -> Option<Saved> {
        made(&self.backup_folder().0).into_iter().next().map(saved)
    }

    pub fn backups(&self) -> BackupsView {
        let (folder, usual_folder) = self.backup_folder();
        let list: Vec<Saved> = made(&folder).into_iter().map(saved).collect();
        let now = self.store().contents();
        let problem = self.backup_problem();
        BackupsView { folder: folder.to_string_lossy().into_owned(), usual_folder, offer: empty(&now) && list.iter().any(|b| b.holds.as_ref().is_some_and(|h| !empty(h))), list, now, problem }
    }

    /// Makes a backup now. Slow enough (a second or two) to keep off the window's thread.
    pub fn back_up(&self) -> Result<PathBuf> {
        let done = self.make_backup();
        match &done {
            Ok(_) => {
                self.clear_problem(PROBLEM);
                upkeep::info("Backed up");
            }
            Err(e) => {
                upkeep::problem(&format!("The backup failed: {e:#}"));
                self.note_problem(PROBLEM, format!("The last backup failed: {e:#}. It will be tried again."));
            }
        }
        done
    }

    /// Before something bigger than usual, such as a new version. One that fails is in the log and
    /// in Settings, and holds nothing up.
    pub fn back_up_first(&self) {
        if !empty(&self.store().contents()) {
            let _ = self.back_up();
        }
    }

    fn make_backup(&self) -> Result<PathBuf> {
        let (folder, usual) = self.backup_folder();
        if usual {
            std::fs::create_dir_all(&folder)?;
        } else if !folder.is_dir() {
            // Not made anew: a drive that isn't plugged in must not turn into a folder elsewhere.
            bail!("{} can't be found", folder.display());
        }
        let have: Vec<_> = made(&folder).into_iter().map(|m| m.0).collect();
        let to = folder.join(backups::name_of(backups::free(&have, Local::now().naive_local())));
        let files = small_files(&self.data());
        let database = self.store().file();
        match database {
            Some(db) => backup::back_up(&db, &files, &to)?,
            None => self.store().back_up(&files, &to)?,
        };
        Ok(to)
    }

    /// The daily backup, when today's is still to be made; then thins out the old ones. Returns
    /// whether it made one.
    pub fn back_up_if_due(&self) -> Result<bool> {
        let today = Local::now().date_naive();
        let folder = self.backup_folder().0;
        let times = |folder: &Path| made(folder).into_iter().map(|m| m.0).collect::<Vec<_>>();
        // A new install has nothing to save, and must not push out the backups of an old one.
        if !backups::due(&times(&folder), today) || empty(&self.store().contents()) {
            return Ok(false);
        }
        self.back_up()?;
        for old in backups::surplus(&times(&folder), today) {
            std::fs::remove_file(folder.join(backups::name_of(old)))?;
        }
        Ok(true)
    }

    /// Keeps the window's layout and choices for the next backup.
    pub fn keep_ui(&self, json: &str) -> Result<()> {
        let mut s = self.store();
        if s.blob(UI)?.is_none_or(|(_, old)| old != json) {
            s.put_blob(UI, Utc::now().timestamp(), json)?;
        }
        Ok(())
    }

    /// Puts a backup back, after backing up what is here now. Returns what was done, and the
    /// reports to add again with [`Service::read_lost_reports`].
    pub fn restore(&self, file: &Path) -> Result<(Restored, Vec<LostReport>)> {
        backup::look_in(file)?;
        if !empty(&self.store().contents()) {
            self.back_up()?;
        }
        let left = self.store().restore(file)?;
        upkeep::info(&format!("Restored the backup {}", file.file_name().unwrap_or_default().to_string_lossy()));
        put_back_files(&self.data(), &left.files)?;
        let mut s = self.store();
        // The backup may come from a PC with other drives.
        if s.setting("backup_dir")?.is_some_and(|d| !d.trim().is_empty() && !Path::new(d.trim()).is_dir()) {
            s.set_setting("backup_dir", "")?;
        }
        let ui = s.blob(UI)?.map(|(_, j)| j);
        drop(s);
        let (found, gone): (Vec<_>, Vec<_>) = left.reports.into_iter().map(|r| self.find_report(r)).partition(|r| Path::new(&r.file).is_file());
        Ok((Restored { ui, reports: found.len(), gone: gone.len() }, found))
    }

    /// The data folder may have moved since: look for the file where it would be now.
    fn find_report(&self, mut r: LostReport) -> LostReport {
        if !Path::new(&r.file).is_file() {
            let name = r.file.rsplit(['/', '\\']).next().unwrap_or_default();
            let here = self.data().join("reports").join(safe_name(&r.symbol)).join(name);
            if here.is_file() {
                r.file = here.to_string_lossy().into_owned();
            }
        }
        r
    }

    /// Reads the text of reports again and adds them, with what was read from them before. Some
    /// seconds each.
    pub fn read_lost_reports(&self, list: &[LostReport]) -> usize {
        let read = |r: &LostReport| -> Result<bool> {
            let bytes = std::fs::read(&r.file)?;
            let pages = if bytes.starts_with(b"%PDF") { pdf_pages(&bytes)? } else { mm_sources::sec_reports::pages(&String::from_utf8_lossy(&bytes)) };
            let text = serde_json::to_string(&pages)?;
            self.store().add_lost_report(r, &text)
        };
        list.iter().filter(|r| read(r).unwrap_or(false)).count()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Duration;
    use mm_store::Store;

    fn service(name: &str) -> (Service, PathBuf) {
        let home = std::env::temp_dir().join(format!("mm-backups-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&home);
        std::fs::create_dir_all(home.join("data/history/added")).unwrap();
        (Service::open(&home).unwrap(), home)
    }

    fn follow(svc: &Service, symbols: &[&str]) {
        let mut s = svc.store();
        let id = match s.watchlists().unwrap().first() {
            Some(w) => w.id,
            None => s.create_watchlist("Example").unwrap(),
        };
        s.add_items(id, &symbols.iter().map(|s| s.to_string()).collect::<Vec<_>>()).unwrap();
    }

    #[test]
    fn one_backup_a_day_and_old_ones_go() {
        let (svc, home) = service("daily");
        assert!(!svc.back_up_if_due().unwrap(), "nothing to save yet");
        follow(&svc, &["ZZZQ"]);
        let dir = home.join("data/backups");
        std::fs::create_dir_all(&dir).unwrap();
        let today = Local::now().naive_local();
        for n in 1..=30 {
            std::fs::write(dir.join(backups::name_of(today - Duration::days(n))), "").unwrap();
        }
        std::fs::write(dir.join("my notes.db"), "").unwrap();
        assert!(svc.back_up_if_due().unwrap());
        assert!(!svc.back_up_if_due().unwrap());
        let v = svc.backups();
        assert!((10..=13).contains(&v.list.len()), "{} left", v.list.len());
        assert_eq!(v.list[0].holds.as_ref().unwrap().shares, 1);
        assert!(v.list[1].holds.is_none(), "an empty file is shown as unreadable");
        assert!(dir.join("my notes.db").exists() && !v.offer && v.usual_folder && v.problem.is_none());
        std::fs::remove_dir_all(home).unwrap();
    }

    #[test]
    fn restoring_on_a_new_install() {
        let (old, home) = service("old");
        follow(&old, &["ZZZQ", "ZZZR"]);
        old.keep_ui(r#"{"mm.list":"1"}"#).unwrap();
        old.store().set_setting("backup_dir", "/no/such/folder").unwrap();
        std::fs::write(home.join("data/related.json"), r#"{"old":1}"#).unwrap();
        std::fs::write(home.join("data/history/added/ZZZQ.json"), "{}").unwrap();
        let page = home.join("data/reports/ZZZQ/FY2031-1.html");
        std::fs::create_dir_all(page.parent().unwrap()).unwrap();
        std::fs::write(&page, "<p>A made-up report about widgets.</p>").unwrap();
        for f in [page.to_str().unwrap(), "D:\\old\\data\\reports\\ZZZQ\\gone.html"] {
            old.store().add_report("ZZZQ", "FY2031", f, 9, "[]").unwrap();
        }
        // A chosen folder that isn't there is reported, not made.
        assert!(old.back_up().unwrap_err().to_string().contains("can't be found"));
        assert!(old.backups().problem.is_some());
        let away = home.join("away");
        std::fs::create_dir_all(&away).unwrap();
        old.store().set_setting("backup_dir", away.to_str().unwrap()).unwrap();
        let file = old.back_up().unwrap();
        assert!(file.starts_with(&away) && old.backups().problem.is_none());

        let (new, home2) = service("new");
        std::fs::write(home2.join("data/related.json"), r#"{"new":1}"#).unwrap();
        // The old data folder's reports were copied across, to another place.
        let copied = home2.join("data/reports/ZZZQ/FY2031-1.html");
        std::fs::create_dir_all(copied.parent().unwrap()).unwrap();
        std::fs::rename(&page, &copied).unwrap();
        new.store().set_setting("backup_dir", away.to_str().unwrap()).unwrap();
        assert!(new.backups().offer);
        std::fs::remove_dir_all(home.join("data")).unwrap();
        let (r, lost) = new.restore(&file).unwrap();
        assert_eq!((r.ui.as_deref(), r.reports, r.gone), (Some(r#"{"mm.list":"1"}"#), 1, 1));
        assert_eq!(new.read_lost_reports(&lost), 1);
        assert_eq!(new.store().reports("ZZZQ").unwrap()[0].file, copied.to_str().unwrap());
        assert_eq!(new.store().watchlists().unwrap()[0].items.len(), 2);
        assert!(home2.join("data/history/added/ZZZQ.json").exists());
        assert_eq!(std::fs::read_to_string(home2.join("data/related.json")).unwrap(), r#"{"new":1}"#, "a file that is there stays");
        assert_eq!(new.backups().list.len(), 1, "nothing here was worth a backup first");
        assert!(!new.backups().offer);

        // Going back a day: what was here is backed up first.
        follow(&new, &["ZZZS"]);
        new.restore(&file).unwrap();
        let v = new.backups();
        assert_eq!((v.now.shares, v.list.len(), v.list[0].holds.as_ref().unwrap().shares), (2, 2, 3));
        std::fs::remove_dir_all(home).unwrap();
        std::fs::remove_dir_all(home2).unwrap();
    }

    #[test]
    fn a_damaged_database_is_set_aside() {
        let (svc, home) = service("broken");
        follow(&svc, &["ZZZQ"]);
        svc.back_up().unwrap();
        drop(svc);
        std::fs::write(home.join("data/marketmonitor.db"), "x".repeat(9000)).unwrap();
        let svc = Service::open(&home).unwrap();
        svc.first_run_setup().unwrap();
        let v = svc.backups();
        assert!(v.offer && v.problem.unwrap().contains("damaged-"));
        svc.restore(Path::new(&v.list[0].file)).unwrap();
        assert_eq!(svc.store().watchlists().unwrap()[0].items.len(), 1);
        assert!(std::fs::read_dir(home.join("data")).unwrap().flatten().any(|f| f.file_name().to_string_lossy().starts_with("damaged-")));
        std::fs::remove_dir_all(home).unwrap();
    }

    #[test]
    fn small_files_stay_in_the_data_folder() {
        let (_, home) = service("names");
        let data = home.join("data");
        let bad = |n: &str| (n.to_string(), b"x".to_vec());
        put_back_files(&data, &[bad("../out.json"), bad("/tmp/mm-out.json"), bad("C:\\out.json"), bad("history/ok.json")]).unwrap();
        assert!(data.join("history/ok.json").exists() && !home.join("out.json").exists() && !Path::new("/tmp/mm-out.json").exists());
        std::fs::remove_dir_all(home).unwrap();
    }

    #[test]
    fn the_layout_is_kept_once() {
        let svc = Service::with_store(Store::open_in_memory().unwrap(), PathBuf::from("/tmp"));
        svc.keep_ui("{}").unwrap();
        svc.store().put_blob("ui", 5, "{}").unwrap();
        svc.keep_ui("{}").unwrap();
        assert_eq!(svc.store().blob("ui").unwrap().unwrap().0, 5, "the same again is not saved");
        svc.keep_ui(r#"{"a":"1"}"#).unwrap();
        assert!(svc.store().blob("ui").unwrap().unwrap().0 > 5);
    }
}

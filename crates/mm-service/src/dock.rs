//! The price alerts Window Dock shows as a red dot: one small JSON file, rewritten when the
//! alerts change and every [`BEAT`] so the dock can tell the app is alive, and deleted on quitting.
//!
//! The file is written on a thread of its own, so a slow disk or a reader holding the file never
//! holds up prices or the screens.

use crate::alerts::DockAlert;
use chrono::Utc;
use serde::Serialize;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Condvar, Mutex, MutexGuard};
use std::time::Duration;

/// Window Dock looks for a new file at least every 20 seconds.
const BEAT: Duration = Duration::from_secs(15);
/// After a failed write (the dock was reading the file).
const RETRY: Duration = Duration::from_secs(1);
const MOST: usize = 10;
const KEEP_SECS: i64 = 86_400;

/// What the file holds.
#[derive(Serialize)]
struct File<'a> {
    app: &'static str,
    pid: u32,
    open: &'a str,
    alerts: Vec<DockAlert>,
}

#[derive(Default)]
struct State {
    /// Newest first, with when each came.
    alerts: Vec<(i64, DockAlert)>,
    changed: bool,
    closed: bool,
}

pub struct Feed {
    /// Nowhere on a PC without a local app data folder: nothing is written then.
    path: Option<PathBuf>,
    /// The program Window Dock runs when an alert is clicked.
    open: String,
    state: Mutex<State>,
    wake: Condvar,
    /// Held while the file is written or deleted, never together with `state`.
    io: Mutex<()>,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// `%LOCALAPPDATA%\WindowDock\feeds\marketmonitor.json`.
pub fn default_path() -> Option<PathBuf> {
    let base = std::env::var_os("LOCALAPPDATA").filter(|v| !v.is_empty())?;
    Some(Path::new(&base).join("WindowDock").join("feeds").join("marketmonitor.json"))
}

impl Feed {
    pub fn new(path: Option<PathBuf>, open: String) -> Self {
        Self { path, open, state: Mutex::default(), wake: Condvar::new(), io: Mutex::new(()) }
    }

    fn change(&self, f: impl FnOnce(&mut State)) {
        let mut s = lock(&self.state);
        f(&mut s);
        s.changed = true;
        self.wake.notify_all();
    }

    /// Adds alerts, oldest first. One already there stays as it is.
    pub fn add(&self, new: Vec<DockAlert>) {
        if new.is_empty() {
            return;
        }
        let now = Utc::now().timestamp();
        self.change(|s| {
            for a in new {
                if !s.alerts.iter().any(|(_, x)| x.id == a.id) {
                    s.alerts.insert(0, (now, a));
                }
            }
            s.alerts.truncate(MOST);
        });
    }

    /// The main window was opened: nothing is unseen any more.
    pub fn seen(&self) {
        if !lock(&self.state).alerts.is_empty() {
            self.change(|s| s.alerts.clear());
        }
    }

    /// Writes the file beside its place, then swaps it in, so a reader never sees half of one.
    fn write(&self, now: i64) -> io::Result<()> {
        let Some(path) = &self.path else { return Ok(()) };
        let _one = lock(&self.io);
        let alerts = {
            let mut s = lock(&self.state);
            if s.closed {
                return Ok(());
            }
            s.changed = false;
            s.alerts.retain(|(at, _)| now - at < KEEP_SECS);
            s.alerts.iter().map(|(_, a)| a.clone()).collect()
        };
        let json = serde_json::to_vec_pretty(&File { app: "MarketMonitor", pid: std::process::id(), open: &self.open, alerts })?;
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let tmp = path.with_extension("json.tmp");
        std::fs::write(&tmp, json)?;
        std::fs::rename(&tmp, path)
    }

    /// Keeps the file up to date until [`Self::close`]. Runs on its own thread.
    pub fn run(&self) {
        if self.path.is_none() {
            return;
        }
        loop {
            let wait = if self.write(Utc::now().timestamp()).is_ok() { BEAT } else { RETRY };
            let s = lock(&self.state);
            let (s, _) = self.wake.wait_timeout_while(s, wait, |s| !s.changed && !s.closed).unwrap_or_else(|e| e.into_inner());
            if s.closed {
                return;
            }
        }
    }

    /// Deletes the file for good, trying for half a second if the dock is reading it.
    pub fn close(&self) {
        let Some(path) = &self.path else { return };
        lock(&self.state).closed = true;
        self.wake.notify_all();
        let _one = lock(&self.io);
        let _ = std::fs::remove_file(path.with_extension("json.tmp"));
        for _ in 0..10 {
            match std::fs::remove_file(path) {
                Err(e) if e.kind() != io::ErrorKind::NotFound => std::thread::sleep(Duration::from_millis(50)),
                _ => return,
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Value;
    use std::sync::Arc;

    fn a(id: &str) -> DockAlert {
        DockAlert { id: id.into(), title: format!("{id} up 5.2% today"), detail: "Now 105.20, was 100.00 at the last close.".into() }
    }

    /// A feed in an empty folder that doesn't exist yet.
    fn feed(name: &str) -> (Feed, PathBuf) {
        let dir = std::env::temp_dir().join(format!("mm-dock-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let path = dir.join("feeds").join("marketmonitor.json");
        (Feed::new(Some(path.clone()), "C:\\Some where\\marketmonitor.exe".into()), path)
    }

    fn read(p: &Path) -> Value {
        serde_json::from_slice(&std::fs::read(p).unwrap()).unwrap()
    }

    fn ids(v: &Value) -> Vec<String> {
        v["alerts"].as_array().unwrap().iter().map(|a| a["id"].as_str().unwrap().to_string()).collect()
    }

    #[test]
    fn the_file_holds_what_the_dock_reads() {
        let (f, path) = feed("shape");
        let now = Utc::now().timestamp();
        f.write(now).unwrap();
        assert_eq!(read(&path), serde_json::json!({ "app": "MarketMonitor", "pid": std::process::id(), "open": "C:\\Some where\\marketmonitor.exe", "alerts": [] }));
        f.add(vec![a("ZZZQ")]);
        f.write(now).unwrap();
        assert_eq!(read(&path)["alerts"][0], serde_json::json!({ "id": "ZZZQ", "title": "ZZZQ up 5.2% today", "detail": "Now 105.20, was 100.00 at the last close." }));
        f.close();
    }

    #[test]
    fn newest_first_ten_at_most_and_each_once() {
        let (f, path) = feed("most");
        let now = Utc::now().timestamp();
        f.add((1..=12).map(|i| a(&format!("n{i}"))).collect());
        f.add(vec![a("n12")]);
        f.write(now).unwrap();
        let got = ids(&read(&path));
        assert_eq!((got.len(), got[0].as_str(), got[9].as_str()), (10, "n12", "n3"));
        // Gone after a day, or once the window is opened.
        f.write(now + KEEP_SECS + 5).unwrap();
        assert!(ids(&read(&path)).is_empty());
        f.add(vec![a("later")]);
        f.seen();
        f.write(now).unwrap();
        assert!(ids(&read(&path)).is_empty());
        f.close();
    }

    #[test]
    fn a_blocked_write_is_tried_again_and_quitting_deletes_the_file() {
        let (f, path) = feed("run");
        // A folder in its place makes the swap fail, as a reader does on Windows.
        std::fs::create_dir_all(path.join("x")).unwrap();
        let f = Arc::new(f);
        let g = f.clone();
        let t = std::thread::spawn(move || g.run());
        f.add(vec![a("ZZZQ")]);
        std::thread::sleep(Duration::from_millis(300));
        assert!(path.is_dir());
        std::fs::remove_dir_all(&path).unwrap();
        let until = std::time::Instant::now() + Duration::from_secs(5);
        while !path.is_file() && std::time::Instant::now() < until {
            std::thread::sleep(Duration::from_millis(50));
        }
        assert_eq!(ids(&read(&path)), ["ZZZQ"]);
        f.close();
        t.join().unwrap();
        assert!(!path.exists() && !path.with_extension("json.tmp").exists());
        // A write that was already on its way doesn't bring it back.
        f.write(0).unwrap();
        assert!(!path.exists());
        let _ = std::fs::remove_dir_all(path.parent().unwrap().parent().unwrap());
    }

    #[test]
    fn nowhere_to_write_is_fine() {
        let f = Feed::new(None, String::new());
        f.add(vec![a("ZZZQ")]);
        f.run();
        f.close();
    }
}

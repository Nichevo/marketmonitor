//! What Window Dock shows of MarketMonitor: price alerts as a red dot, a few chosen prices, and views for its card.
//! One small JSON file, rewritten when they change and every [`BEAT`] so the dock can tell the app is alive, and deleted on quitting.
//!
//! The file is written on a thread of its own, so a slow disk or a reader holding the file never
//! holds up prices or the screens.

use crate::alerts::DockAlert;
use crate::dockprices::Number;
use crate::dockviews::View;
use chrono::Utc;
use serde::Serialize;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Condvar, Mutex, MutexGuard};
use std::time::{Duration, Instant};

/// Window Dock looks for a new file at least every 20 seconds.
const BEAT: Duration = Duration::from_secs(15);
/// The least time between writes for new prices and views. An alert doesn't wait.
const GAP: Duration = Duration::from_secs(5);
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
    numbers: Vec<Number>,
    alerts: Vec<DockAlert>,
    views: Vec<View>,
}

#[derive(Default)]
struct State {
    /// Newest first, with when each came.
    alerts: Vec<(i64, DockAlert)>,
    numbers: Vec<Number>,
    views: Vec<View>,
    /// Prices or views to write once [`GAP`] is over.
    moved: bool,
    changed: bool,
    closed: bool,
    /// When the file was last written.
    written: Option<i64>,
}

/// What the file holds, for MarketMonitor's own preview of it.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Preview {
    /// Whether Window Dock is on this PC. Nothing is written without it.
    pub installed: bool,
    pub now: i64,
    pub written: Option<i64>,
    pub numbers: Vec<Number>,
    pub alerts: Vec<DockAlert>,
    pub views: Vec<View>,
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

    /// Shows these prices from now on.
    pub fn show(&self, numbers: Vec<Number>) {
        let mut s = lock(&self.state);
        if s.numbers != numbers {
            s.numbers = numbers;
            s.moved = true;
            self.wake.notify_all();
        }
    }

    /// Offers these views from now on.
    pub fn show_views(&self, views: Vec<View>) {
        let mut s = lock(&self.state);
        if s.views != views {
            s.views = views;
            s.moved = true;
            self.wake.notify_all();
        }
    }

    /// The main window was opened: nothing is unseen any more.
    pub fn seen(&self) {
        if !lock(&self.state).alerts.is_empty() {
            self.change(|s| s.alerts.clear());
        }
    }

    /// Whether Window Dock is on this PC: its folder is there.
    fn installed(&self) -> bool {
        self.path.as_ref().and_then(|p| p.parent()?.parent()).is_some_and(Path::is_dir)
    }

    /// What the dock is told as things are now, whether or not it is on this PC.
    pub fn preview(&self, now: i64) -> Preview {
        let installed = self.installed();
        let s = lock(&self.state);
        let alerts = s.alerts.iter().filter(|(at, _)| now - at < KEEP_SECS).map(|(_, a)| a.clone()).collect();
        Preview { installed, now, written: s.written, numbers: s.numbers.clone(), alerts, views: s.views.clone() }
    }

    /// Writes the file beside its place, then swaps it in, so a reader never sees half of one.
    /// Does nothing on a PC without Window Dock.
    pub(crate) fn write(&self, now: i64) -> io::Result<()> {
        let Some(path) = self.path.as_ref().filter(|_| self.installed()) else { return Ok(()) };
        let Some(dir) = path.parent() else { return Ok(()) };
        let _one = lock(&self.io);
        let (alerts, numbers, views) = {
            let mut s = lock(&self.state);
            if s.closed {
                return Ok(());
            }
            s.changed = false;
            s.moved = false;
            s.alerts.retain(|(at, _)| now - at < KEEP_SECS);
            (s.alerts.iter().map(|(_, a)| a.clone()).collect(), s.numbers.clone(), s.views.clone())
        };
        let json = serde_json::to_vec(&File { app: "MarketMonitor", pid: std::process::id(), open: &self.open, numbers, alerts, views })?;
        std::fs::create_dir_all(dir)?;
        let tmp = path.with_extension("json.tmp");
        std::fs::write(&tmp, json)?;
        std::fs::rename(&tmp, path)?;
        lock(&self.state).written = Some(now);
        Ok(())
    }

    /// Keeps the file up to date until [`Self::close`]. Runs on its own thread.
    pub fn run(&self) {
        if self.path.is_none() {
            return;
        }
        loop {
            let written = self.write(Utc::now().timestamp()).is_ok();
            let at = Instant::now();
            let mut s = lock(&self.state);
            loop {
                if s.closed {
                    return;
                }
                let left = if !written { RETRY } else if s.moved { GAP } else { BEAT }.saturating_sub(at.elapsed());
                if s.changed || left.is_zero() {
                    break;
                }
                s = self.wake.wait_timeout(s, left).unwrap_or_else(|e| e.into_inner()).0;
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

    /// A feed in an empty folder, as Window Dock's is before anything was written.
    fn feed(name: &str) -> (Feed, PathBuf) {
        let dir = std::env::temp_dir().join(format!("mm-dock-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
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
        assert_eq!(read(&path), serde_json::json!({ "app": "MarketMonitor", "pid": std::process::id(), "open": "C:\\Some where\\marketmonitor.exe", "numbers": [], "alerts": [], "views": [] }));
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
    fn prices_wait_their_turn_and_alerts_do_not() {
        let (f, path) = feed("prices");
        let n = |v: &str| vec![Number { label: "ZZZQ".into(), name: "Example".into(), value: v.into(), level: None, detail: "105.20 USD".into(), graph: None }];
        let f = Arc::new(f);
        f.show(n("0.0%"));
        let g = f.clone();
        let t = std::thread::spawn(move || g.run());
        let value = || read(&path)["numbers"][0]["value"].as_str().unwrap().to_string();
        std::thread::sleep(Duration::from_millis(300));
        assert_eq!(read(&path)["numbers"][0], serde_json::json!({ "label": "ZZZQ", "name": "Example", "value": "0.0%", "detail": "105.20 USD" }));
        f.show(n("+1.0%"));
        std::thread::sleep(Duration::from_millis(300));
        assert_eq!(value(), "0.0%");
        std::thread::sleep(GAP);
        assert_eq!(value(), "+1.0%");
        f.add(vec![a("ZZZQ")]);
        std::thread::sleep(Duration::from_millis(300));
        assert_eq!((ids(&read(&path)).len(), value().as_str()), (1, "+1.0%"));
        f.close();
        t.join().unwrap();
        let _ = std::fs::remove_dir_all(path.parent().unwrap().parent().unwrap());
    }

    #[test]
    fn without_window_dock_nothing_is_made() {
        let (f, path) = feed("none");
        let dock = path.parent().unwrap().parent().unwrap();
        std::fs::remove_dir_all(dock).unwrap();
        f.write(0).unwrap();
        assert!(!dock.exists());
        // Installed later, it gets the file.
        std::fs::create_dir_all(dock).unwrap();
        f.write(0).unwrap();
        assert!(path.is_file());
        f.close();
        let _ = std::fs::remove_dir_all(dock);
    }

    #[test]
    fn the_preview_is_what_the_file_holds() {
        let (f, path) = feed("preview");
        let now = Utc::now().timestamp();
        f.add(vec![a("ZZZQ")]);
        f.show(vec![Number { label: "ZZZQ".into(), name: "Example".into(), value: "+5.2%".into(), level: Some("up"), detail: "105.20 USD".into(), graph: None }]);
        f.show_views(vec![View { id: "demo", name: "Demo", rows: vec![] }]);
        assert_eq!((f.preview(now).installed, f.preview(now).written), (true, None));
        f.write(now).unwrap();
        let (p, file) = (serde_json::to_value(f.preview(now)).unwrap(), read(&path));
        assert_eq!(p["written"], now);
        for part in ["numbers", "alerts", "views"] {
            assert_eq!((&p[part], p[part].as_array().unwrap().len()), (&file[part], 1), "{part}");
        }
        f.close();
        let _ = std::fs::remove_dir_all(path.parent().unwrap().parent().unwrap());
        // Without Window Dock there is still something to see.
        assert_eq!((f.preview(now).installed, f.preview(now).numbers.len()), (false, 1));
    }

    #[test]
    fn nowhere_to_write_is_fine() {
        let f = Feed::new(None, String::new());
        f.add(vec![a("ZZZQ")]);
        f.run();
        f.close();
    }
}

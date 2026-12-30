//! The app looking after itself: which sources work, what each background job is doing, and a log
//! that says what went wrong and when. Shown on the Sources page.
//!
//! The app's own lines never name a share, so that the log can be passed on.

use crate::backups::Saved;
use crate::paths;
use crate::sync::Service;
use anyhow::Result;
use chrono::{Local, NaiveDateTime, TimeZone, Utc};
use mm_core::upkeep::{Seen, State};
use mm_sources::seen;
use serde::Serialize;
use std::collections::{BTreeMap, VecDeque};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

/// The log starts a new file at this size; the one before is kept.
const LOG_SIZE: u64 = 1_000_000;
/// Lines kept to show.
const LINES: usize = 400;
const SEEN: &str = "sources:seen";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Info,
    Problem,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Line {
    /// In this PC's time: "2031-02-05T03:12:00".
    pub at: String,
    pub kind: Kind,
    pub text: String,
}

const TIME: &str = "%Y-%m-%d %H:%M:%S";

impl Line {
    fn write(&self) -> String {
        format!("{} {} {}\n", self.at.replace('T', " "), if self.kind == Kind::Problem { "PROBLEM" } else { "info   " }, self.text)
    }

    fn read(s: &str) -> Option<Self> {
        let at = NaiveDateTime::parse_from_str(s.get(..19)?, TIME).ok()?;
        let rest = s.get(20..)?;
        let kind = if rest.starts_with("PROBLEM ") { Kind::Problem } else { Kind::Info };
        Some(Self { at: at.format("%Y-%m-%dT%H:%M:%S").to_string(), kind, text: rest.get(8..)?.trim().to_string() })
    }
}

/// A text file in the data folder, and its latest lines.
pub struct Log {
    file: PathBuf,
    lines: Mutex<VecDeque<Line>>,
}

impl Log {
    pub fn open(folder: &Path) -> Self {
        let file = folder.join("marketmonitor.log");
        let mut lines: VecDeque<Line> = VecDeque::new();
        for f in [before(&file), file.clone()] {
            lines.extend(std::fs::read(f).map(|b| String::from_utf8_lossy(&b).lines().filter_map(Line::read).collect::<Vec<_>>()).unwrap_or_default());
        }
        lines.drain(..lines.len().saturating_sub(LINES));
        Self { file, lines: Mutex::new(lines) }
    }

    /// Adds a line. A log that can't be written is no reason to stop anything.
    pub fn add(&self, kind: Kind, text: &str) {
        let line = Line { at: Local::now().format("%Y-%m-%dT%H:%M:%S").to_string(), kind, text: text.split_whitespace().collect::<Vec<_>>().join(" ") };
        let mut lines = self.lines.lock().unwrap_or_else(|e| e.into_inner());
        if std::fs::metadata(&self.file).is_ok_and(|m| m.len() > LOG_SIZE) {
            let _ = std::fs::rename(&self.file, before(&self.file));
        }
        let _ = std::fs::create_dir_all(self.file.parent().unwrap_or(Path::new(".")));
        let _ = std::fs::OpenOptions::new().create(true).append(true).open(&self.file).and_then(|mut f| f.write_all(line.write().as_bytes()));
        lines.push_back(line);
        if lines.len() > LINES {
            lines.pop_front();
        }
    }

    /// Newest first.
    fn latest(&self) -> Vec<Line> {
        self.lines.lock().unwrap_or_else(|e| e.into_inner()).iter().rev().cloned().collect()
    }
}

fn before(file: &Path) -> PathBuf {
    file.with_file_name("marketmonitor.before.log")
}

static LOG: OnceLock<Log> = OnceLock::new();

/// Starts the log, with a line for every crash from now on.
pub fn start_log(home: &Path, version: &str) {
    if LOG.set(Log::open(&log_folder(home))).is_err() {
        return;
    }
    info(&format!("MarketMonitor {version} started"));
    let usual = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |p| {
        let what = p.payload().downcast_ref::<&str>().map(|s| s.to_string()).or_else(|| p.payload().downcast_ref::<String>().cloned()).unwrap_or_default();
        let at = p.location().map(|l| format!("{}:{}", l.file().rsplit(['/', '\\']).next().unwrap_or_default(), l.line())).unwrap_or_default();
        problem(&format!("Crash at {at}: {}", what.chars().take(300).collect::<String>()));
        usual(p);
    }));
}

pub fn log_folder(home: &Path) -> PathBuf {
    paths::data_dir(home).join("logs")
}

pub fn info(text: &str) {
    if let Some(l) = LOG.get() {
        l.add(Kind::Info, text);
    }
}

pub fn problem(text: &str) {
    if let Some(l) = LOG.get() {
        l.add(Kind::Problem, text);
    }
}

/// A background job, as it was last seen.
#[derive(Debug, Clone, Default, PartialEq)]
struct Job {
    working_since: Option<i64>,
    last_done: Option<i64>,
    next: Option<i64>,
    crashes: u32,
    last_crash: Option<i64>,
}

/// What the app keeps in memory for the page.
#[derive(Default)]
pub struct Upkeep {
    jobs: Mutex<BTreeMap<&'static str, Job>>,
    /// Sources failing at the last look, to log only changes.
    failing: Mutex<BTreeMap<&'static str, i64>>,
}

/// The background jobs, in the order shown.
pub const JOBS: [(&str, &str); 21] = [
    ("quotes", "Latest prices, and alerts on them"),
    ("history", "Price history of the shares you follow"),
    ("mentioned", "Price history of every other share a page names"),
    ("handouts", "Prices for other programs on this PC"),
    ("reader", "Market moves for the newsletter reader"),
    ("dock", "Views for Window Dock"),
    ("graphs", "5-minute prices for the graphs on Window Dock"),
    ("calendar", "Release dates, holidays and company dates"),
    ("releases", "Results of economic releases"),
    ("announced", "Announcements to NZX and the ASX"),
    ("shorts", "Short selling in Australia"),
    ("crowd", "Who holds the bets, US short selling, options and lending"),
    ("economy", "Economy figures, and company details for watchlist columns"),
    ("markets", "Members of markets and sectors, insiders and analysts"),
    ("congress", "Share trades of members of Congress"),
    ("after", "What happened next: announcements, news and measuring"),
    ("accounts", "Ten years of accounts, and new annual reports"),
    ("forecasts", "Weekly forecasts"),
    ("ticker", "The ticker at the top of the screen"),
    ("backup", "The daily backup"),
    ("updates", "Looking for new versions of MarketMonitor"),
];

#[derive(Debug, Clone, Serialize)]
pub struct SourceRow {
    pub name: &'static str,
    pub what: &'static str,
    pub local: bool,
    pub state: State,
    pub seen: Seen,
}

#[derive(Debug, Clone, Serialize)]
pub struct JobRow {
    pub name: &'static str,
    pub what: &'static str,
    pub working_since: Option<i64>,
    pub last_done: Option<i64>,
    pub next: Option<i64>,
    pub crashes: u32,
    pub last_crash: Option<i64>,
}

#[derive(Debug, Clone, Serialize)]
pub struct UpkeepView {
    pub now: i64,
    pub sources: Vec<SourceRow>,
    pub jobs: Vec<JobRow>,
    /// The database's size, and how many shares and other symbols have prices in it.
    pub bytes: u64,
    pub symbols: usize,
    pub last_backup: Option<Saved>,
    pub backup_problem: Option<String>,
    pub log: Vec<Line>,
    pub log_folder: String,
}

/// Sources and jobs in trouble, for the light in the status bar. Programs on this PC that are
/// switched off don't count, and neither do sources that never worked here.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Light {
    pub failing: Vec<&'static str>,
    pub crashed: Vec<&'static str>,
    pub backup: bool,
}

fn source_rows() -> Vec<SourceRow> {
    let mut seen = seen::seen();
    seen::ALL
        .iter()
        .map(|s| {
            let x = seen.remove(s.name).unwrap_or_default();
            SourceRow { name: s.name, what: s.what, local: s.local, state: x.state(), seen: x }
        })
        .collect()
}

impl Service {
    fn job(&self, name: &'static str, change: impl FnOnce(&mut Job)) {
        change(self.upkeep.jobs.lock().unwrap_or_else(|e| e.into_inner()).entry(name).or_default());
    }

    /// A job starts a pass.
    pub fn working(&self, job: &'static str) {
        self.job(job, |j| {
            j.working_since = Some(Utc::now().timestamp());
            j.next = None;
        });
    }

    /// A job finished a pass, and starts the next in `secs` seconds.
    pub fn resting(&self, job: &'static str, secs: u64) {
        let now = Utc::now().timestamp();
        self.job(job, |j| {
            j.last_done = j.working_since.take().map_or(j.last_done, |_| Some(now));
            j.next = Some(now + secs as i64);
        });
    }

    /// A job crashed; it starts again in `secs` seconds.
    pub fn crashed(&self, job: &'static str, secs: u64) {
        let now = Utc::now().timestamp();
        self.job(job, |j| *j = Job { crashes: j.crashes + 1, last_crash: Some(now), next: Some(now + secs as i64), last_done: j.last_done, ..Default::default() });
        let what = JOBS.iter().find(|j| j.0 == job).map_or(job, |j| j.1);
        problem(&format!("A background job crashed ({what}); it starts again in {secs} seconds"));
    }

    /// Puts back what was known of the sources when the app last closed.
    pub fn recall_sources(&self) {
        if let Some((_, j)) = self.store().blob(SEEN).ok().flatten() {
            seen::recall(serde_json::from_str(&j).unwrap_or_default());
        }
    }

    /// Logs sources that stopped working or work again, and saves how all are doing.
    pub fn look_after(&self) -> Result<()> {
        let now = Utc::now().timestamp();
        let rows = source_rows();
        let mut failing = self.upkeep.failing.lock().unwrap_or_else(|e| e.into_inner());
        for (kind, text) in changes(&mut failing, &rows, now) {
            match kind {
                Kind::Problem => problem(&text),
                Kind::Info => info(&text),
            }
        }
        drop(failing);
        let all: BTreeMap<_, _> = rows.into_iter().filter(|r| r.state != State::New).map(|r| (r.name, r.seen)).collect();
        self.store().put_blob(SEEN, now, &serde_json::to_string(&all)?)
    }

    pub fn light(&self) -> Light {
        let now = Utc::now().timestamp();
        let hour_ago = now - 3600;
        Light {
            failing: source_rows().iter().filter(|r| !r.local && r.state == State::Failing && !r.seen.never_worked(now)).map(|r| r.name).collect(),
            crashed: self.upkeep.jobs.lock().unwrap_or_else(|e| e.into_inner()).iter().filter(|(_, j)| j.last_crash.is_some_and(|t| t > hour_ago)).map(|(n, _)| *n).collect(),
            backup: self.backup_problem().is_some(),
        }
    }

    /// Sources whose figures are getting too old because they fail: name, what they give, and
    /// when they last worked.
    pub(crate) fn silent_sources(&self, now: i64) -> Vec<(&'static str, &'static str, i64)> {
        let seen = seen::seen();
        seen::ALL.iter().filter(|s| !s.local).filter_map(|s| Some((s.name, s.what, seen.get(s.name)?.missed_since(now, s.good_for * 86_400)?))).collect()
    }

    pub fn upkeep_view(&self) -> UpkeepView {
        let jobs = self.upkeep.jobs.lock().unwrap_or_else(|e| e.into_inner()).clone();
        let row = |(name, what): &(&'static str, &'static str)| {
            let j = jobs.get(name).cloned().unwrap_or_default();
            JobRow { name, what, working_since: j.working_since, last_done: j.last_done, next: j.next, crashes: j.crashes, last_crash: j.last_crash }
        };
        let (file, symbols) = {
            let s = self.store();
            (s.file(), s.symbols_with_history().unwrap_or(0))
        };
        UpkeepView {
            now: Utc::now().timestamp(),
            sources: source_rows(),
            jobs: JOBS.iter().map(row).collect(),
            bytes: file.and_then(|f| std::fs::metadata(f).ok()).map_or(0, |m| m.len()),
            symbols,
            last_backup: self.last_backup(),
            backup_problem: self.backup_problem(),
            log: LOG.get().map(Log::latest).unwrap_or_default(),
            log_folder: log_folder(&self.home).to_string_lossy().into_owned(),
        }
    }
}

/// What to log: sources that started failing, and ones that work again with how long that took.
fn changes(failing: &mut BTreeMap<&'static str, i64>, rows: &[SourceRow], now: i64) -> Vec<(Kind, String)> {
    let mut out = vec![];
    for r in rows {
        match (r.state, failing.contains_key(r.name)) {
            (State::Failing, false) => {
                failing.insert(r.name, r.seen.since.unwrap_or(now));
                let worked = r.seen.last_ok.and_then(|t| Local.timestamp_opt(t, 0).single()).map_or("it has not worked yet".into(), |t| format!("it last worked {}", t.format("%-d %b, %H:%M")));
                // A program on this PC that is switched off is no problem.
                out.push((if r.local { Kind::Info } else { Kind::Problem }, format!("{}: {} ({worked})", r.name, r.seen.why.as_deref().unwrap_or("not working"))));
            }
            (State::Ok, true) => {
                let since = failing.remove(r.name).unwrap_or(now);
                out.push((Kind::Info, format!("{} works again, after {}", r.name, span(now - since))));
            }
            _ => {}
        }
    }
    out
}

fn span(secs: i64) -> String {
    let (n, unit) = match secs {
        ..=5_400 => ((secs / 60).max(1), "minute"),
        5_401..=172_800 => ((secs + 1800) / 3600, "hour"),
        _ => ((secs + 43_200) / 86_400, "day"),
    };
    format!("{n} {unit}{}", if n == 1 { "" } else { "s" })
}

#[cfg(test)]
mod tests {
    use super::*;
    use mm_store::Store;

    #[test]
    fn the_log_is_read_back_and_starts_over_when_long() {
        let dir = std::env::temp_dir().join(format!("mm-log-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let l = Log::open(&dir);
        l.add(Kind::Info, "MarketMonitor started");
        l.add(Kind::Problem, "Two\nlines   become one");
        let again = Log::open(&dir).latest();
        assert_eq!((again.len(), again[0].kind, again[0].text.as_str()), (2, Kind::Problem, "Two lines become one"));
        assert_eq!(again, l.latest());
        std::fs::write(dir.join("marketmonitor.log"), "x".repeat(LOG_SIZE as usize + 1)).unwrap();
        l.add(Kind::Info, "New file");
        assert!(dir.join("marketmonitor.before.log").exists());
        assert_eq!(Log::open(&dir).latest().len(), 1, "a line that can't be read is passed over");
        for n in 0..LINES + 20 {
            l.add(Kind::Info, &n.to_string());
        }
        assert_eq!(l.latest().len(), LINES);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn only_changes_are_logged() {
        let row = |seen: Seen, local| SourceRow { name: "ForexFactory", what: "", local, state: seen.state(), seen };
        let mut bad = Seen::default();
        bad.failed(1000, "could not be reached".into());
        let mut failing = BTreeMap::new();
        let got = changes(&mut failing, &[row(bad.clone(), false)], 1000);
        assert_eq!(got, [(Kind::Problem, "ForexFactory: could not be reached (it has not worked yet)".to_string())]);
        assert!(changes(&mut failing, &[row(bad.clone(), false)], 2000).is_empty());
        let mut good = bad.clone();
        good.worked(8200);
        assert_eq!(changes(&mut failing, &[row(good, false)], 8200), [(Kind::Info, "ForexFactory works again, after 2 hours".to_string())]);
        assert_eq!(changes(&mut failing, &[row(bad, true)], 9000)[0].0, Kind::Info);
    }

    #[test]
    fn spans_in_words() {
        assert_eq!([span(20), span(3000), span(7000), span(3 * 86_400)], ["1 minute", "50 minutes", "2 hours", "3 days"]);
    }

    #[test]
    fn jobs_work_rest_and_crash() {
        let svc = Service::with_store(Store::open_in_memory().unwrap(), "/tmp".into());
        let at = |svc: &Service| svc.upkeep_view().jobs.into_iter().find(|j| j.name == "history").unwrap();
        assert_eq!(at(&svc).last_done, None);
        svc.working("history");
        assert!(at(&svc).working_since.is_some() && at(&svc).next.is_none());
        svc.resting("history", 60);
        let j = at(&svc);
        assert!(j.working_since.is_none() && j.last_done.is_some() && j.next.is_some());
        svc.working("history");
        svc.crashed("history", 30);
        let j = at(&svc);
        assert_eq!((j.crashes, j.working_since, j.last_done.is_some()), (1, None, true));
        assert_eq!(svc.light().crashed, ["history"]);
        // The first wait after the start is no finished pass.
        svc.resting("quotes", 5);
        assert!(svc.upkeep_view().jobs[0].last_done.is_none());
    }
}

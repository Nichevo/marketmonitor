//! Backups: a small copy of what can't be downloaded again. Watchlists, pinned charts, settings,
//! holdings and trades, alerts, the window's layout, saved forecasts, results of past releases, NZX
//! announcements, news kept for "what happened next", and what was read from company reports. Prices are left out: they are
//! nearly all of the 3 GB, and they download again.

use crate::Store;
use anyhow::{anyhow, bail, Context, Result};
use rusqlite::{params, Connection, OpenFlags};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// Typed in by hand or chosen: a restore puts these back as they were.
const YOURS: &str = "(key IN ('holdings', 'holdings:trades', 'ui') OR key LIKE 'alert:%')";
/// Read from reports, or day by day from what is shown for that day only: a restore keeps whichever
/// is newer.
const READ: &str = "(key = 'crowd:kept' OR key LIKE 'deep%' OR key LIKE 'newreports%' OR key LIKE 'olderyears:%')";

/// A release with its result. Its source lists only the latest, so older ones can't be had again.
const RESULT: &str = "(symbol = '' AND json_extract(json, '$.actual') IS NOT NULL)";

/// NZX's list goes back about two days, so what was read from it can't be had again. The
/// Australian exchange has a list of its own for every company and year.
const ANNOUNCED: &str = "id LIKE 'nzx:%'";

/// What a backup holds, for the list in Settings.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Contents {
    pub watchlists: i64,
    pub shares: i64,
    pub holdings: i64,
    pub alerts: i64,
    pub forecasts: i64,
    pub results: i64,
    pub reports: i64,
}

/// A small file from the data folder that goes into a backup, by its name there
/// ("history/ZZZQ.json").
pub type SmallFile = (String, Vec<u8>);

/// What a restore leaves for the caller to do.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Left {
    pub reports: Vec<LostReport>,
    pub files: Vec<SmallFile>,
}

/// A report in a backup that the store no longer has. Its text is not in the backup, only where
/// the file was saved.
#[derive(Debug, Clone, PartialEq)]
pub struct LostReport {
    pub id: i64,
    pub symbol: String,
    pub title: String,
    pub file: String,
    pub added_at: i64,
    pub summary: Option<String>,
    pub model: Option<String>,
    pub read_at: Option<i64>,
    pub year: Option<String>,
}

fn columns(con: &Connection, schema: &str, table: &str) -> Result<Vec<String>> {
    let mut st = con.prepare(&format!("SELECT name FROM pragma_table_info('{table}', '{schema}')"))?;
    let rows = st.query_map([], |r| r.get(0))?;
    Ok(rows.collect::<std::result::Result<_, _>>()?)
}

fn count(con: &Connection, sql: &str) -> i64 {
    con.query_row(sql, [], |r| r.get::<_, Option<i64>>(0)).ok().flatten().unwrap_or(0)
}

fn contents(con: &Connection) -> Contents {
    Contents {
        watchlists: count(con, "SELECT COUNT(*) FROM watchlists"),
        shares: count(con, "SELECT COUNT(*) FROM items"),
        holdings: count(con, "SELECT json_array_length(json) FROM blobs WHERE key = 'holdings'"),
        alerts: count(con, "SELECT json_array_length(json) FROM blobs WHERE key = 'alert:rules'"),
        forecasts: count(con, "SELECT COUNT(*) FROM weekly_forecasts"),
        results: count(con, &format!("SELECT COUNT(*) FROM events WHERE {RESULT}")),
        reports: count(con, "SELECT COUNT(*) FROM reports"),
    }
}

/// Copies what a backup holds to a new file. It only gets its name once it is whole and has been
/// read back.
fn copy(con: &Connection, files: &[SmallFile], to: &Path) -> Result<Contents> {
    let holds = contents(con);
    let part = to.with_extension("db.part");
    if part.exists() {
        std::fs::remove_file(&part)?;
    }
    con.execute("ATTACH DATABASE ?1 AS bk", [part.to_string_lossy()]).with_context(|| format!("can't write to {}", part.display()))?;
    let copied = con.execute_batch(&format!(
        "BEGIN;
         CREATE TABLE bk.watchlists AS SELECT * FROM main.watchlists;
         CREATE TABLE bk.items AS SELECT * FROM main.items;
         CREATE TABLE bk.pins AS SELECT * FROM main.pins;
         CREATE TABLE bk.settings AS SELECT * FROM main.settings;
         CREATE TABLE bk.blobs AS SELECT * FROM main.blobs WHERE {YOURS} OR {READ};
         CREATE TABLE bk.weekly_forecasts AS SELECT * FROM main.weekly_forecasts;
         CREATE TABLE bk.events AS SELECT * FROM main.events WHERE {RESULT};
         CREATE TABLE bk.stories AS SELECT * FROM main.stories;
         CREATE TABLE bk.announcements AS SELECT * FROM main.announcements WHERE {ANNOUNCED};
         CREATE TABLE bk.reports AS SELECT id, symbol, title, file, added_at, summary, model, read_at, year FROM main.reports;
         CREATE TABLE bk.files(name TEXT, body BLOB);
         CREATE TABLE bk.backup(version INTEGER, holds TEXT);"
    ));
    let copied = copied
        .and_then(|_| files.iter().try_for_each(|(name, body)| con.execute("INSERT INTO bk.files VALUES(?1, ?2)", params![name, body]).map(|_| ())))
        .and_then(|_| con.execute("INSERT INTO bk.backup VALUES(1, ?1)", [serde_json::to_string(&holds).unwrap_or_default()]))
        .and_then(|_| con.execute_batch("COMMIT;"));
    if !con.is_autocommit() {
        let _ = con.execute_batch("ROLLBACK;");
    }
    con.execute_batch("DETACH DATABASE bk;")?;
    let done = copied.map_err(anyhow::Error::from).and_then(|_| check(&part)).and_then(|_| Ok(std::fs::rename(&part, to)?));
    if let Err(e) = done {
        let _ = std::fs::remove_file(&part);
        return Err(e);
    }
    Ok(holds)
}

/// Backs up a database from a connection of its own, so that the app's is free meanwhile: going
/// through a few hundred saved reports can take a second or two.
pub fn back_up(database: &Path, files: &[SmallFile], to: &Path) -> Result<Contents> {
    if !database.exists() {
        bail!("{} is missing", database.display());
    }
    let con = Connection::open(database)?;
    con.busy_timeout(std::time::Duration::from_secs(20))?;
    copy(&con, files, to)
}

impl Store {
    /// What the app holds now.
    pub fn contents(&self) -> Contents {
        contents(&self.con)
    }

    /// The file this store is kept in; none for one in memory.
    pub fn file(&self) -> Option<PathBuf> {
        self.con.path().filter(|p| !p.is_empty()).map(PathBuf::from)
    }

    pub fn back_up(&self, files: &[SmallFile], to: &Path) -> Result<Contents> {
        copy(&self.con, files, to)
    }

    /// Puts a backup back: watchlists, pins, settings, holdings, alerts and layout as they were
    /// then; forecasts, results, announcements, stories and report readings are added to what is here. Prices stay.
    /// Returns the reports whose text has to be read again from their files, and the small files.
    pub fn restore(&mut self, from: &Path) -> Result<Left> {
        // Read it first: a damaged file must not get as far as emptying a table.
        check(from)?;
        self.con.execute("ATTACH DATABASE ?1 AS bk", [from.to_string_lossy()])?;
        let done = self.put_back();
        self.con.execute_batch("DETACH DATABASE bk;")?;
        done
    }

    fn put_back(&mut self) -> Result<Left> {
        let tx = self.con.transaction()?;
        // An older backup can lack a column added since: take the ones both have.
        let shared = |table: &str| -> Result<String> {
            let have = columns(&tx, "bk", table)?;
            Ok(columns(&tx, "main", table)?.into_iter().filter(|c| have.contains(c)).collect::<Vec<_>>().join(", "))
        };
        // Items before their watchlists.
        tx.execute_batch("DELETE FROM main.items; DELETE FROM main.watchlists; DELETE FROM main.pins; DELETE FROM main.settings;")?;
        for t in ["watchlists", "items", "pins", "settings"] {
            let c = shared(t)?;
            tx.execute(&format!("INSERT INTO main.{t}({c}) SELECT {c} FROM bk.{t}"), [])?;
        }
        tx.execute(&format!("DELETE FROM main.blobs WHERE {YOURS}"), [])?;
        tx.execute(
            "INSERT INTO main.blobs(key, at, json) SELECT key, at, json FROM bk.blobs WHERE true
             ON CONFLICT(key) DO UPDATE SET at = excluded.at, json = excluded.json WHERE excluded.at > blobs.at",
            [],
        )?;
        for t in ["weekly_forecasts", "events", "stories", "announcements"] {
            let c = shared(t)?;
            // A backup from before the table was added.
            if c.is_empty() {
                continue;
            }
            tx.execute(&format!("INSERT OR IGNORE INTO main.{t}({c}) SELECT {c} FROM bk.{t}"), [])?;
        }
        // A release still waiting for its result here has it in the backup.
        tx.execute("UPDATE main.events SET json = b.json FROM bk.events b WHERE b.key = main.events.key AND json_extract(main.events.json, '$.actual') IS NULL", [])?;
        tx.execute(
            "UPDATE main.reports SET summary = b.summary, model = b.model, read_at = b.read_at FROM bk.reports b
             WHERE b.file = main.reports.file AND main.reports.summary IS NULL AND b.summary IS NOT NULL",
            [],
        )?;
        let reports = {
            let mut st = tx.prepare("SELECT id, symbol, title, file, added_at, summary, model, read_at, year FROM bk.reports WHERE file NOT IN (SELECT file FROM main.reports) ORDER BY added_at")?;
            let rows = st.query_map([], |r| {
                Ok(LostReport { id: r.get(0)?, symbol: r.get(1)?, title: r.get(2)?, file: r.get(3)?, added_at: r.get(4)?, summary: r.get(5)?, model: r.get(6)?, read_at: r.get(7)?, year: r.get(8)? })
            })?;
            rows.collect::<std::result::Result<Vec<_>, _>>()?
        };
        let files = {
            let mut st = tx.prepare("SELECT name, body FROM bk.files ORDER BY name")?;
            let rows = st.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?;
            rows.collect::<std::result::Result<Vec<_>, _>>()?
        };
        tx.commit()?;
        Ok(Left { reports, files })
    }

    /// Adds a report from a backup again, with its text read from the file. It keeps its number
    /// if that is free. One already here is left alone.
    pub fn add_lost_report(&mut self, r: &LostReport, pages_json: &str) -> Result<bool> {
        let n = self.con.execute(
            "INSERT INTO reports(id, symbol, title, file, added_at, pages, summary, model, read_at, year)
             SELECT CASE WHEN EXISTS(SELECT 1 FROM reports WHERE id = ?1) THEN NULL ELSE ?1 END, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10
             WHERE NOT EXISTS(SELECT 1 FROM reports WHERE file = ?4)",
            params![r.id, r.symbol, r.title, r.file, r.added_at, pages_json, r.summary, r.model, r.read_at, r.year],
        )?;
        Ok(n > 0)
    }
}

/// What is in a backup, as noted when it was made. An error for any other file.
pub fn look_in(path: &Path) -> Result<Contents> {
    let con = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    let holds: String = con
        .query_row("SELECT holds FROM backup", [], |r| r.get(0))
        .map_err(|_| anyhow!("{} is not a MarketMonitor backup, or it is damaged", path.display()))?;
    Ok(serde_json::from_str(&holds)?)
}

/// Whether opening a store failed because its file is damaged, not because it is in use or can't
/// be reached.
pub fn damaged(e: &anyhow::Error) -> bool {
    use rusqlite::ErrorCode::{DatabaseCorrupt, NotADatabase};
    e.downcast_ref::<rusqlite::Error>().and_then(|e| e.sqlite_error_code()).is_some_and(|c| matches!(c, DatabaseCorrupt | NotADatabase))
}

/// Reads a whole backup to see that nothing in it is damaged.
fn check(path: &Path) -> Result<()> {
    look_in(path)?;
    let con = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    let state: String = con.query_row("PRAGMA integrity_check(1)", [], |r| r.get(0))?;
    if state != "ok" {
        bail!("{} is damaged: {state}", path.display());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Weekly;
    use mm_core::calendar::{Event, Kind};

    fn event(day: u32, actual: Option<&str>) -> Event {
        let mut e = Event::new(chrono::NaiveDate::from_ymd_opt(2031, 3, day).unwrap(), "US", "CPI m/m", Kind::Data, 3, "yahoo calendar");
        e.actual = actual.map(Into::into);
        e
    }

    fn folder(name: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("mm-backup-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn full() -> Store {
        let mut s = Store::open_in_memory().unwrap();
        let id = s.create_watchlist("Example").unwrap();
        s.add_items(id, &["ZZZQ".into(), "ZZZR".into()]).unwrap();
        s.set_setting("tape_size", "large").unwrap();
        s.put_blob("holdings", 5, r#"[{"a":1},{"a":2}]"#).unwrap();
        s.put_blob("holdings:trades", 5, "[1]").unwrap();
        s.put_blob("alert:rules", 5, "[1]").unwrap();
        s.put_blob("deep:ZZZQ", 5, r#"{"v":"old"}"#).unwrap();
        s.put_blob("mk:^GSPC", 5, "{}").unwrap();
        s.add_weekly("ZZZQ", &[Weekly { week: 4, made_at: 1, ahead: true, json: "a".into() }]).unwrap();
        s.put_events(&[event(3, Some("0.4%")), event(4, None)]).unwrap();
        let said = |id: &str| mm_core::announce::Announcement { id: id.into(), symbol: "ZZZQ.NZ".into(), at: 1, title: "Widgets".into(), sort: String::new(), sensitive: false };
        s.add_announcements(&[said("nzx:1"), said("asx:2")]).unwrap();
        s.put_bars("ZZZQ", "1d", &[mm_core::Bar::new(1, 1.0, 1.0, 1.0, 1.0, 1.0)]).unwrap();
        let r = s.add_report("ZZZQ", "FY2031", "r/1.pdf", 10, r#"["page"]"#).unwrap();
        s.set_report_summary(r, "{}", "m", 20).unwrap();
        s
    }

    #[test]
    fn a_backup_brings_it_all_back() {
        let dir = folder("back");
        let file = dir.join("one.db");
        let c = full().back_up(&[("related.json".into(), b"{}".to_vec())], &file).unwrap();
        assert_eq!(c, Contents { watchlists: 1, shares: 2, holdings: 2, alerts: 1, forecasts: 1, results: 1, reports: 1 });
        assert_eq!(look_in(&file).unwrap(), c);
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1, "nothing half-made is left");

        // A new, empty store gets everything but the prices and what downloads again.
        let mut new = Store::open_in_memory().unwrap();
        new.create_watchlist("Watchlist").unwrap();
        let Left { reports: lost, files } = new.restore(&file).unwrap();
        assert_eq!(files, [("related.json".to_string(), b"{}".to_vec())]);
        let w = new.watchlists().unwrap();
        assert_eq!((w.len(), w[0].name.as_str(), w[0].items.len()), (1, "Example", 2));
        assert_eq!(new.setting("tape_size").unwrap().as_deref(), Some("large"));
        assert!(new.blob("holdings").unwrap().is_some() && new.blob("holdings:trades").unwrap().is_some() && new.blob("deep:ZZZQ").unwrap().is_some());
        assert!(new.blob("mk:^GSPC").unwrap().is_none());
        assert_eq!(new.weekly("ZZZQ").unwrap().len(), 1);
        assert_eq!(new.announcements(None, "", 0).unwrap().iter().map(|a| a.id.as_str()).collect::<Vec<_>>(), ["nzx:1"]);
        assert!(new.bars("ZZZQ", "1d", None).unwrap().is_empty());
        // The report's text is read again from its file.
        assert_eq!((lost.len(), lost[0].file.as_str(), lost[0].summary.as_deref()), (1, "r/1.pdf", Some("{}")));
        assert!(new.add_lost_report(&lost[0], r#"["page"]"#).unwrap());
        assert!(!new.add_lost_report(&lost[0], r#"["page"]"#).unwrap(), "only once");
        let r = &new.reports("ZZZQ").unwrap()[0];
        assert_eq!((r.id, r.read_at, r.year.as_deref()), (lost[0].id, Some(20), None));
        assert!(new.restore(&file).unwrap().reports.is_empty());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn restoring_keeps_what_came_since() {
        let dir = folder("since");
        let file = dir.join("one.db");
        let mut s = full();
        s.back_up(&[], &file).unwrap();
        let id = s.watchlists().unwrap()[0].id;
        s.add_items(id, &["ZZZS".into()]).unwrap();
        s.put_blob("holdings", 9, "[]").unwrap();
        s.put_blob("alert:prefs", 9, "{}").unwrap();
        s.put_blob("deep:ZZZQ", 9, r#"{"v":"new"}"#).unwrap();
        s.add_weekly("ZZZQ", &[Weekly { week: 11, made_at: 1, ahead: true, json: "b".into() }]).unwrap();
        s.put_events(&[event(3, None), event(4, Some("0.1%"))]).unwrap();
        assert_eq!(s.restore(&file).unwrap(), Left::default());
        // Lists, holdings and alerts go back to then.
        assert_eq!(s.watchlists().unwrap()[0].items.len(), 2);
        assert_eq!(s.blob("holdings").unwrap().unwrap().0, 5);
        assert!(s.blob("alert:prefs").unwrap().is_none());
        // The rest is only added to.
        assert_eq!(s.blob("deep:ZZZQ").unwrap().unwrap().1, r#"{"v":"new"}"#);
        assert_eq!(s.weekly("ZZZQ").unwrap().len(), 2);
        assert_eq!(s.events_of("US").unwrap().iter().map(|e| e.actual.clone().unwrap()).collect::<Vec<_>>(), ["0.4%", "0.1%"]);
        assert_eq!(s.bars("ZZZQ", "1d", None).unwrap().len(), 1);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_backup_is_made_beside_the_running_app() {
        let dir = folder("beside");
        let db = dir.join("app.db");
        let mut s = Store::open(&db).unwrap();
        s.create_watchlist("Example").unwrap();
        assert_eq!(back_up(&db, &[], &dir.join("one.db")).unwrap().watchlists, 1);
        s.create_watchlist("Another").unwrap();
        assert_eq!(back_up(&db, &[], &dir.join("two.db")).unwrap().watchlists, 2);
        assert!(back_up(&dir.join("missing.db"), &[], &dir.join("three.db")).is_err());
        drop(s);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_damaged_backup_is_turned_away() {
        let dir = folder("damaged");
        let file = dir.join("one.db");
        let mut s = full();
        for n in 0..200 {
            s.add_weekly("ZZZR", &[Weekly { week: n, made_at: 1, ahead: true, json: "x".repeat(400) }]).unwrap();
        }
        s.back_up(&[], &file).unwrap();
        // The disk lost a piece in the middle.
        let mut bytes = std::fs::read(&file).unwrap();
        let half = bytes.len() / 2 / 4096 * 4096;
        bytes[half..half + 8192].fill(0);
        std::fs::write(&file, bytes).unwrap();
        assert!(s.restore(&file).is_err());
        assert_eq!((s.contents().shares, s.contents().holdings), (2, 2));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_wrong_file_changes_nothing() {
        let dir = folder("wrong");
        let mut s = full();
        let text = dir.join("notes.db");
        std::fs::write(&text, "not a database at all").unwrap();
        assert!(s.restore(&text).is_err());
        assert!(s.restore(&dir.join("missing.db")).is_err());
        // Another program's database.
        let other = dir.join("other.db");
        Connection::open(&other).unwrap().execute_batch("CREATE TABLE x(a);").unwrap();
        assert!(s.restore(&other).unwrap_err().to_string().contains("not a MarketMonitor backup"));
        assert_eq!(s.contents().shares, 2);
        // And the store still works afterwards.
        s.back_up(&[], &dir.join("two.db")).unwrap();
        assert!(s.back_up(&[], &dir.join("no such folder").join("x.db")).is_err());
        s.back_up(&[], &dir.join("three.db")).unwrap();
        std::fs::remove_dir_all(dir).unwrap();
    }
}

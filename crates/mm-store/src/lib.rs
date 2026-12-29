//! One SQLite file (WAL mode) in the data folder holds everything the app keeps: price history
//! downloaded once and then topped up, the latest quotes, watchlists, pinned charts and settings.

pub mod backup;

use anyhow::Result;
use mm_core::announce::Announcement;
use mm_core::stopped::Stopped;
use mm_core::calendar::Event;
use mm_core::Bar;
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use std::path::Path;

const SCHEMA_VERSION: i64 = 1;

pub struct Store {
    con: Connection,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Item {
    pub id: i64,
    /// Yahoo symbol, or empty for an unlisted company.
    pub symbol: String,
    /// What the person typed or a name for an unlisted company.
    pub label: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Watchlist {
    pub id: i64,
    pub name: String,
    pub items: Vec<Item>,
}

/// A saved forecast of one share for one week.
#[derive(Debug, Clone, PartialEq)]
pub struct Weekly {
    /// The week's Monday, days since 1970.
    pub week: i64,
    pub made_at: i64,
    /// Made before that week's trading began, not worked out later from the prices known then.
    pub ahead: bool,
    pub json: String,
}

/// A saved report (its text stays in the store; see [`Store::report_pages`]).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ReportRow {
    pub id: i64,
    pub symbol: String,
    pub title: String,
    /// The copy of the PDF in the data folder.
    pub file: String,
    pub added_at: i64,
    pub pages: i64,
    /// What the local model made of it (JSON), once read.
    pub summary: Option<String>,
    pub model: Option<String>,
    pub read_at: Option<i64>,
    /// The financial year an annual report covers ("FY2031"), when known.
    #[serde(default)]
    pub year: Option<String>,
}

impl ReportRow {
    fn from_row(r: &rusqlite::Row) -> rusqlite::Result<Self> {
        Ok(Self { id: r.get(0)?, symbol: r.get(1)?, title: r.get(2)?, file: r.get(3)?, added_at: r.get(4)?, pages: r.get(5)?, summary: r.get(6)?, model: r.get(7)?, read_at: r.get(8)?, year: r.get(9)? })
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Quote {
    pub symbol: String,
    pub name: Option<String>,
    pub currency: Option<String>,
    pub exchange: Option<String>,
    pub price: Option<f64>,
    pub prev_close: Option<f64>,
    pub day_high: Option<f64>,
    pub day_low: Option<f64>,
    pub volume: Option<f64>,
    pub market_time: Option<i64>,
    pub updated_at: i64,
    pub error: Option<String>,
    /// When Yahoo first said that it has no such share, with no other answer since.
    #[serde(default)]
    pub no_since: Option<i64>,
    #[serde(default)]
    pub stopped: Option<Stopped>,
}

impl Quote {
    /// The day's move; none for a share that no longer trades.
    pub fn change_pct(&self) -> Option<f64> {
        if self.stopped.is_some() {
            return None;
        }
        let (p, c) = (self.price?, self.prev_close?);
        (c != 0.0).then_some((p / c - 1.0) * 100.0)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Pin {
    pub id: i64,
    /// "chart" (one symbol) or a pane code such as "scanner".
    pub kind: String,
    pub symbol: String,
    /// "1d", "5d", "1m", "1y"...
    pub range: String,
}

impl Store {
    pub fn open(path: &Path) -> Result<Self> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let con = Connection::open(path)?;
        con.pragma_update(None, "journal_mode", "WAL")?;
        con.pragma_update(None, "synchronous", "NORMAL")?;
        Self::init(con)
    }

    pub fn open_in_memory() -> Result<Self> {
        Self::init(Connection::open_in_memory()?)
    }

    fn init(con: Connection) -> Result<Self> {
        con.execute_batch(
            "CREATE TABLE IF NOT EXISTS meta(key TEXT PRIMARY KEY, value TEXT NOT NULL);
             CREATE TABLE IF NOT EXISTS bars(symbol TEXT NOT NULL, interval TEXT NOT NULL, t INTEGER NOT NULL,
                o REAL NOT NULL, h REAL NOT NULL, l REAL NOT NULL, c REAL NOT NULL, v REAL NOT NULL,
                PRIMARY KEY(symbol, interval, t)) WITHOUT ROWID;
             CREATE TABLE IF NOT EXISTS history(symbol TEXT NOT NULL, interval TEXT NOT NULL, fetched_at INTEGER NOT NULL,
                complete INTEGER NOT NULL DEFAULT 0, PRIMARY KEY(symbol, interval));
             CREATE TABLE IF NOT EXISTS quotes(symbol TEXT PRIMARY KEY, json TEXT NOT NULL);
             CREATE TABLE IF NOT EXISTS watchlists(id INTEGER PRIMARY KEY, name TEXT NOT NULL UNIQUE, position INTEGER NOT NULL);
             CREATE TABLE IF NOT EXISTS items(id INTEGER PRIMARY KEY, watchlist_id INTEGER NOT NULL REFERENCES watchlists(id) ON DELETE CASCADE,
                symbol TEXT NOT NULL, label TEXT NOT NULL, position INTEGER NOT NULL);
             CREATE TABLE IF NOT EXISTS pins(id INTEGER PRIMARY KEY, kind TEXT NOT NULL, symbol TEXT NOT NULL, range TEXT NOT NULL, position INTEGER NOT NULL);
             CREATE TABLE IF NOT EXISTS settings(key TEXT PRIMARY KEY, value TEXT NOT NULL);
             CREATE TABLE IF NOT EXISTS events(key TEXT PRIMARY KEY, date TEXT NOT NULL, symbol TEXT NOT NULL, source TEXT NOT NULL, json TEXT NOT NULL);
             CREATE INDEX IF NOT EXISTS events_date ON events(date);
             CREATE INDEX IF NOT EXISTS events_symbol ON events(symbol, date);
             CREATE TABLE IF NOT EXISTS fetches(key TEXT PRIMARY KEY, at INTEGER NOT NULL);
             CREATE TABLE IF NOT EXISTS reports(id INTEGER PRIMARY KEY, symbol TEXT NOT NULL, title TEXT NOT NULL, file TEXT NOT NULL,
                added_at INTEGER NOT NULL, pages TEXT NOT NULL, summary TEXT, model TEXT, read_at INTEGER);
             CREATE TABLE IF NOT EXISTS blobs(key TEXT PRIMARY KEY, at INTEGER NOT NULL, json TEXT NOT NULL);
             CREATE TABLE IF NOT EXISTS econ(series TEXT NOT NULL, date TEXT NOT NULL, value REAL NOT NULL,
                PRIMARY KEY(series, date)) WITHOUT ROWID;
             CREATE TABLE IF NOT EXISTS congress(key TEXT PRIMARY KEY, symbol TEXT NOT NULL, member TEXT NOT NULL,
                traded TEXT NOT NULL, json TEXT NOT NULL);
             CREATE INDEX IF NOT EXISTS congress_symbol ON congress(symbol, traded);
             CREATE INDEX IF NOT EXISTS congress_traded ON congress(traded);
             CREATE TABLE IF NOT EXISTS stories(symbol TEXT NOT NULL, id TEXT NOT NULL, at INTEGER NOT NULL, json TEXT NOT NULL,
                PRIMARY KEY(symbol, id)) WITHOUT ROWID;
             CREATE TABLE IF NOT EXISTS announcements(id TEXT NOT NULL, symbol TEXT NOT NULL, at INTEGER NOT NULL, json TEXT NOT NULL,
                PRIMARY KEY(id, symbol)) WITHOUT ROWID;
             CREATE INDEX IF NOT EXISTS announcements_symbol ON announcements(symbol, at);
             CREATE INDEX IF NOT EXISTS announcements_at ON announcements(at);
             CREATE TABLE IF NOT EXISTS shorts(day INTEGER NOT NULL, symbol TEXT NOT NULL, sold REAL NOT NULL, issued REAL NOT NULL,
                PRIMARY KEY(day, symbol)) WITHOUT ROWID;
             CREATE INDEX IF NOT EXISTS shorts_symbol ON shorts(symbol, day);
             CREATE TABLE IF NOT EXISTS weekly_forecasts(symbol TEXT NOT NULL, week INTEGER NOT NULL, made_at INTEGER NOT NULL,
                ahead INTEGER NOT NULL, json TEXT NOT NULL, PRIMARY KEY(symbol, week)) WITHOUT ROWID;",
        )?;
        // Added later: databases from before it lack the column.
        if con.prepare("SELECT year FROM reports LIMIT 0").is_err() {
            con.execute("ALTER TABLE reports ADD COLUMN year TEXT", [])?;
        }
        con.pragma_update(None, "foreign_keys", "ON")?;
        con.execute("INSERT OR IGNORE INTO meta(key, value) VALUES('schema', ?1)", [SCHEMA_VERSION.to_string()])?;
        Ok(Self { con })
    }

    // ── Short selling ───────────────────────────────────────────────────────

    /// One day's report: what is sold short of every share, and how many shares there are.
    pub fn put_shorts(&mut self, day: i64, rows: &[mm_core::shorts::Short]) -> Result<()> {
        let tx = self.con.transaction()?;
        {
            let mut st = tx.prepare("INSERT OR REPLACE INTO shorts(day, symbol, sold, issued) VALUES(?1, ?2, ?3, ?4)")?;
            for r in rows {
                st.execute(params![day, r.symbol, r.sold, r.issued])?;
            }
        }
        tx.commit()?;
        Ok(())
    }

    /// The days there is a report for, oldest first.
    pub fn short_days(&self) -> Result<Vec<i64>> {
        let mut st = self.con.prepare("SELECT DISTINCT day FROM shorts ORDER BY day")?;
        let v = st.query_map([], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?;
        Ok(v)
    }

    /// (day, symbol, sold, issued) of one share or of all, by day.
    pub fn shorts(&self, symbol: Option<&str>) -> Result<Vec<(i64, String, f64, f64)>> {
        let mut st = self.con.prepare_cached(if symbol.is_some() { "SELECT day, symbol, sold, issued FROM shorts WHERE symbol = ?1 ORDER BY day" } else { "SELECT day, symbol, sold, issued FROM shorts WHERE ?1 = '' ORDER BY day" })?;
        let v = st.query_map([symbol.unwrap_or("")], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?.collect::<rusqlite::Result<_>>()?;
        Ok(v)
    }

    /// Every share's percentage sold short in one day's report.
    pub fn shorts_on(&self, day: i64) -> Result<Vec<f64>> {
        let mut st = self.con.prepare_cached("SELECT sold / issued * 100.0 FROM shorts WHERE day = ?1 AND sold > 0")?;
        let v = st.query_map([day], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?;
        Ok(v)
    }

    // ── Bars ────────────────────────────────────────────────────────────────

    /// Adds or replaces bars (the latest bar of a day changes until the market closes).
    pub fn put_bars(&mut self, symbol: &str, interval: &str, bars: &[Bar]) -> Result<usize> {
        let tx = self.con.transaction()?;
        {
            let mut st = tx.prepare_cached("INSERT OR REPLACE INTO bars(symbol, interval, t, o, h, l, c, v) VALUES(?1,?2,?3,?4,?5,?6,?7,?8)")?;
            for b in bars {
                st.execute(params![symbol, interval, b.t, b.o, b.h, b.l, b.c, b.v])?;
            }
        }
        tx.commit()?;
        Ok(bars.len())
    }

    /// Puts a whole history in place of the one saved (every price before a split is restated).
    pub fn replace_bars(&mut self, symbol: &str, interval: &str, bars: &[Bar]) -> Result<()> {
        if let Some(last) = bars.last() {
            // Bars older than Yahoo keeps go too: they are in the old prices.
            self.con.execute("DELETE FROM bars WHERE symbol = ?1 AND interval = ?2 AND t <= ?3", params![symbol, interval, last.t])?;
            self.put_bars(symbol, interval, bars)?;
        }
        Ok(())
    }

    /// Sets the close of a day whose other figures aren't known: the bar saved during that day keeps
    /// its open, high and low; with none saved, the close stands for all four.
    pub fn set_close(&mut self, symbol: &str, interval: &str, t: i64, close: f64) -> Result<()> {
        self.con.execute(
            "INSERT INTO bars(symbol, interval, t, o, h, l, c, v) VALUES(?1, ?2, ?3, ?4, ?4, ?4, ?4, 0)
             ON CONFLICT(symbol, interval, t) DO UPDATE SET c = excluded.c, h = MAX(h, excluded.c), l = MIN(l, excluded.c)",
            params![symbol, interval, t, close],
        )?;
        Ok(())
    }

    /// Removes the live bars older versions saved among the short bars, one for every check of the
    /// price. Real ones start on a whole 5 minutes.
    pub fn drop_live_bars(&mut self, symbol: &str) -> Result<usize> {
        Ok(self.con.execute("DELETE FROM bars WHERE symbol = ?1 AND interval IN ('5m', '60m') AND t % 300 <> 0", [symbol])?)
    }

    /// Bars in time order, optionally only from `since` (Unix seconds). Daily and monthly bars come
    /// back one a day or month: live bars saved along the way are left out (see
    /// [`mm_core::bars::one_a_day`]).
    pub fn bars(&self, symbol: &str, interval: &str, since: Option<i64>) -> Result<Vec<Bar>> {
        let mut st = self.con.prepare_cached("SELECT t, o, h, l, c, v FROM bars WHERE symbol = ?1 AND interval = ?2 AND t >= ?3 ORDER BY t")?;
        let rows = st.query_map(params![symbol, interval, since.unwrap_or(i64::MIN)], |r| Ok(Bar { t: r.get(0)?, o: r.get(1)?, h: r.get(2)?, l: r.get(3)?, c: r.get(4)?, v: r.get(5)? }))?;
        let bars: Vec<Bar> = rows.collect::<std::result::Result<_, _>>()?;
        Ok(match interval {
            "1d" => mm_core::bars::one_a_day(&bars),
            "1mo" => mm_core::bars::one_a_month(&bars),
            _ => bars.into_iter().filter(|b| b.t.rem_euclid(300) == 0).collect(),
        })
    }

    pub fn last_bar_time(&self, symbol: &str, interval: &str) -> Result<Option<i64>> {
        Ok(self.con.query_row("SELECT MAX(t) FROM bars WHERE symbol = ?1 AND interval = ?2", params![symbol, interval], |r| r.get(0))?)
    }

    /// Records that this history was fetched (and whether the whole of it is now here).
    pub fn mark_fetched(&mut self, symbol: &str, interval: &str, at: i64, complete: bool) -> Result<()> {
        self.con.execute(
            "INSERT INTO history(symbol, interval, fetched_at, complete) VALUES(?1,?2,?3,?4)
             ON CONFLICT(symbol, interval) DO UPDATE SET fetched_at = excluded.fetched_at, complete = MAX(complete, excluded.complete)",
            params![symbol, interval, at, complete as i64],
        )?;
        Ok(())
    }

    /// When this history was last fetched and whether the full history has been downloaded.
    pub fn fetched(&self, symbol: &str, interval: &str) -> Result<Option<(i64, bool)>> {
        Ok(self
            .con
            .query_row("SELECT fetched_at, complete FROM history WHERE symbol = ?1 AND interval = ?2", params![symbol, interval], |r| Ok((r.get(0)?, r.get::<_, i64>(1)? != 0)))
            .optional()?)
    }

    /// Forgets one symbol's history so it is downloaded again (after a split or bad data).
    pub fn forget_symbol(&mut self, symbol: &str) -> Result<()> {
        self.con.execute("DELETE FROM bars WHERE symbol = ?1", [symbol])?;
        self.con.execute("DELETE FROM history WHERE symbol = ?1", [symbol])?;
        Ok(())
    }

    /// Every symbol with bars. Hops from one symbol to the next through the key: reading every
    /// row would take many seconds with thousands of shares saved.
    pub fn bar_symbols(&self) -> Result<Vec<String>> {
        let mut st = self.con.prepare(
            "WITH RECURSIVE s(x) AS (SELECT MIN(symbol) FROM bars
                UNION ALL SELECT (SELECT MIN(symbol) FROM bars WHERE symbol > x) FROM s WHERE x IS NOT NULL)
             SELECT x FROM s WHERE x IS NOT NULL",
        )?;
        let rows = st.query_map([], |r| r.get(0))?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }

    /// Folds one symbol's 5-minute bars older than `before` into hourly bars, to keep the file
    /// small.
    pub fn fold_intraday(&mut self, symbol: &str, before: i64) -> Result<usize> {
        let old: Vec<Bar> = {
            let mut st = self.con.prepare_cached("SELECT t, o, h, l, c, v FROM bars WHERE symbol = ?1 AND interval = '5m' AND t < ?2 ORDER BY t")?;
            let rows = st.query_map(params![symbol, before], |r| Ok(Bar { t: r.get(0)?, o: r.get(1)?, h: r.get(2)?, l: r.get(3)?, c: r.get(4)?, v: r.get(5)? }))?;
            rows.collect::<std::result::Result<_, _>>()?
        };
        if old.is_empty() {
            return Ok(0);
        }
        // Only the hours Yahoo's own hourly bars don't cover: those start on the half hour in New
        // York, so both would be kept and count the hour twice.
        let have = self.bars(symbol, "60m", Some(old[0].t - 3600))?;
        let covered = |t: i64| {
            let i = have.partition_point(|h| h.t <= t - 3600);
            have.get(i).is_some_and(|h| h.t < t + 3600)
        };
        let folded: Vec<Bar> = mm_core::bars::fold(&old, 3600).into_iter().filter(|b| !covered(b.t)).collect();
        self.put_bars(symbol, "60m", &folded)?;
        Ok(self.con.execute("DELETE FROM bars WHERE symbol = ?1 AND interval = '5m' AND t < ?2", params![symbol, before])?)
    }

    /// Every download noted: (symbol, interval, when, whether the full history is here).
    pub fn all_fetched(&self) -> Result<Vec<(String, String, i64, bool)>> {
        let mut st = self.con.prepare("SELECT symbol, interval, fetched_at, complete FROM history")?;
        let rows = st.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get::<_, i64>(3)? != 0)))?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }

    /// Average daily volume over the last `days` daily bars (live bars, off the 5-minute marks, left
    /// out).
    pub fn average_volume(&self, symbol: &str, days: i64) -> Result<Option<f64>> {
        Ok(self.con.query_row(
            "SELECT AVG(v) FROM (SELECT v FROM bars WHERE symbol = ?1 AND interval = '1d' AND v > 0 AND t % 300 = 0 ORDER BY t DESC LIMIT ?2)",
            params![symbol, days],
            |r| r.get(0),
        )?)
    }

    // ── Quotes ──────────────────────────────────────────────────────────────

    pub fn put_quote(&mut self, q: &Quote) -> Result<()> {
        self.con.execute("INSERT OR REPLACE INTO quotes(symbol, json) VALUES(?1, ?2)", params![q.symbol, serde_json::to_string(q)?])?;
        Ok(())
    }

    pub fn quotes(&self) -> Result<Vec<Quote>> {
        let mut st = self.con.prepare("SELECT json FROM quotes ORDER BY symbol")?;
        let rows = st.query_map([], |r| r.get::<_, String>(0))?;
        Ok(rows.filter_map(|r| r.ok()).filter_map(|j| serde_json::from_str(&j).ok()).collect())
    }

    pub fn quote(&self, symbol: &str) -> Result<Option<Quote>> {
        let j: Option<String> = self.con.query_row("SELECT json FROM quotes WHERE symbol = ?1", [symbol], |r| r.get(0)).optional()?;
        Ok(j.and_then(|j| serde_json::from_str(&j).ok()))
    }

    // ── Watchlists ──────────────────────────────────────────────────────────

    pub fn watchlists(&self) -> Result<Vec<Watchlist>> {
        let mut st = self.con.prepare("SELECT id, name FROM watchlists ORDER BY position, id")?;
        let lists: Vec<(i64, String)> = st.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<std::result::Result<_, _>>()?;
        let mut items = self.con.prepare("SELECT id, symbol, label FROM items WHERE watchlist_id = ?1 ORDER BY position, id")?;
        lists
            .into_iter()
            .map(|(id, name)| {
                let it = items.query_map([id], |r| Ok(Item { id: r.get(0)?, symbol: r.get(1)?, label: r.get(2)? }))?.collect::<std::result::Result<_, _>>()?;
                Ok(Watchlist { id, name, items: it })
            })
            .collect()
    }

    pub fn create_watchlist(&mut self, name: &str) -> Result<i64> {
        let name = name.trim();
        anyhow::ensure!(!name.is_empty() && name.len() <= 60, "a watchlist needs a name of up to 60 characters");
        let pos: i64 = self.con.query_row("SELECT COALESCE(MAX(position), 0) + 1 FROM watchlists", [], |r| r.get(0))?;
        self.con.execute("INSERT INTO watchlists(name, position) VALUES(?1, ?2)", params![name, pos])?;
        Ok(self.con.last_insert_rowid())
    }

    pub fn rename_watchlist(&mut self, id: i64, name: &str) -> Result<()> {
        let name = name.trim();
        anyhow::ensure!(!name.is_empty() && name.len() <= 60, "a watchlist needs a name of up to 60 characters");
        self.con.execute("UPDATE watchlists SET name = ?1 WHERE id = ?2", params![name, id])?;
        Ok(())
    }

    pub fn delete_watchlist(&mut self, id: i64) -> Result<()> {
        self.con.execute("DELETE FROM watchlists WHERE id = ?1", [id])?;
        Ok(())
    }

    /// Adds tickers as written; each becomes a Yahoo symbol, or an unlisted entry with its label.
    /// Symbols already in the list are skipped. Returns how many were added.
    pub fn add_items(&mut self, watchlist: i64, tickers: &[String]) -> Result<usize> {
        let existing: Vec<String> = self.watchlists()?.into_iter().find(|w| w.id == watchlist).map(|w| w.items.into_iter().map(|i| if i.symbol.is_empty() { i.label } else { i.symbol }).collect()).ok_or_else(|| anyhow::anyhow!("no such watchlist"))?;
        let mut pos: i64 = self.con.query_row("SELECT COALESCE(MAX(position), 0) FROM items WHERE watchlist_id = ?1", [watchlist], |r| r.get(0))?;
        let mut added = 0;
        let mut seen = existing;
        for raw in tickers {
            let raw = raw.trim();
            if raw.is_empty() {
                continue;
            }
            // "Name (private)" or a bare unlisted marker keeps the label; anything else is a ticker.
            let (symbol, label) = match mm_core::symbols::yahoo_symbol(raw, None) {
                Some(s) if mm_core::symbols::is_valid_symbol(&s) => (s.clone(), s),
                _ => (String::new(), raw.to_string()),
            };
            let key = if symbol.is_empty() { label.clone() } else { symbol.clone() };
            if seen.contains(&key) {
                continue;
            }
            pos += 1;
            self.con.execute("INSERT INTO items(watchlist_id, symbol, label, position) VALUES(?1,?2,?3,?4)", params![watchlist, symbol, label, pos])?;
            seen.push(key);
            added += 1;
        }
        Ok(added)
    }

    /// Points every watchlist entry for `old` at `new` (a market name typed without its Yahoo
    /// form, like FTSE for ^FTSE). Returns how many entries changed.
    pub fn replace_symbol(&mut self, old: &str, new: &str) -> Result<usize> {
        Ok(self.con.execute("UPDATE items SET symbol = ?2, label = ?2 WHERE symbol = ?1", params![old, new])?)
    }

    pub fn remove_item(&mut self, item: i64) -> Result<()> {
        self.con.execute("DELETE FROM items WHERE id = ?1", [item])?;
        Ok(())
    }

    /// Every symbol in any watchlist, once.
    pub fn watched_symbols(&self) -> Result<Vec<String>> {
        let mut st = self.con.prepare("SELECT DISTINCT symbol FROM items WHERE symbol <> '' ORDER BY symbol")?;
        let rows = st.query_map([], |r| r.get(0))?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }

    // ── Pins ────────────────────────────────────────────────────────────────

    pub fn pins(&self) -> Result<Vec<Pin>> {
        let mut st = self.con.prepare("SELECT id, kind, symbol, range FROM pins ORDER BY position, id")?;
        let rows = st.query_map([], |r| Ok(Pin { id: r.get(0)?, kind: r.get(1)?, symbol: r.get(2)?, range: r.get(3)? }))?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }

    pub fn add_pin(&mut self, kind: &str, symbol: &str, range: &str) -> Result<i64> {
        if let Some(id) = self.con.query_row("SELECT id FROM pins WHERE kind = ?1 AND symbol = ?2", params![kind, symbol], |r| r.get(0)).optional()? {
            self.con.execute("UPDATE pins SET range = ?1 WHERE id = ?2", params![range, id])?;
            return Ok(id);
        }
        let pos: i64 = self.con.query_row("SELECT COALESCE(MAX(position), 0) + 1 FROM pins", [], |r| r.get(0))?;
        self.con.execute("INSERT INTO pins(kind, symbol, range, position) VALUES(?1,?2,?3,?4)", params![kind, symbol, range, pos])?;
        Ok(self.con.last_insert_rowid())
    }

    /// Changes a pin's symbol (a typed name fixed to the real symbol). If that symbol is already
    /// pinned, this pin goes.
    pub fn repoint_pin(&mut self, id: i64, symbol: &str) -> Result<()> {
        let taken: Option<i64> = self.con.query_row("SELECT id FROM pins WHERE symbol = ?1 AND id <> ?2 AND kind = (SELECT kind FROM pins WHERE id = ?2)", params![symbol, id], |r| r.get(0)).optional()?;
        if taken.is_some() {
            self.con.execute("DELETE FROM pins WHERE id = ?1", [id])?;
        } else {
            self.con.execute("UPDATE pins SET symbol = ?1 WHERE id = ?2", params![symbol, id])?;
        }
        Ok(())
    }

    pub fn remove_pin(&mut self, id: i64) -> Result<()> {
        self.con.execute("DELETE FROM pins WHERE id = ?1", [id])?;
        Ok(())
    }

    /// Puts pins in the given order.
    pub fn order_pins(&mut self, ids: &[i64]) -> Result<()> {
        let tx = self.con.transaction()?;
        for (i, id) in ids.iter().enumerate() {
            tx.execute("UPDATE pins SET position = ?1 WHERE id = ?2", params![i as i64, id])?;
        }
        tx.commit()?;
        Ok(())
    }

    // ── Calendar events ─────────────────────────────────────────────────────

    /// Adds events, replacing any saved before with the same key.
    pub fn put_events(&mut self, events: &[Event]) -> Result<usize> {
        let tx = self.con.transaction()?;
        Self::write_events(&tx, events)?;
        tx.commit()?;
        Ok(events.len())
    }

    fn write_events(con: &Connection, events: &[Event]) -> Result<()> {
        let mut st = con.prepare_cached("INSERT OR REPLACE INTO events(key, date, symbol, source, json) VALUES(?1,?2,?3,?4,?5)")?;
        for e in events {
            st.execute(params![e.key(), e.date.to_string(), e.symbol.as_deref().unwrap_or(""), e.source, serde_json::to_string(e)?])?;
        }
        Ok(())
    }

    /// Replaces one source's events for a symbol (or for no symbol, with "") from a date on:
    /// a moved results date or a week the feed re-published leaves nothing stale behind.
    pub fn replace_events(&mut self, source: &str, symbol: &str, from: &str, to: &str, events: &[Event]) -> Result<usize> {
        let tx = self.con.transaction()?;
        tx.execute("DELETE FROM events WHERE source = ?1 AND symbol = ?2 AND date >= ?3 AND date <= ?4", params![source, symbol, from, to])?;
        Self::write_events(&tx, events)?;
        tx.commit()?;
        Ok(events.len())
    }

    fn read_events(&self, sql: &str, p: impl rusqlite::Params) -> Result<Vec<Event>> {
        let mut st = self.con.prepare_cached(sql)?;
        let rows = st.query_map(p, |r| r.get::<_, String>(0))?;
        let mut out = Vec::new();
        for j in rows {
            if let Ok(e) = serde_json::from_str(&j?) {
                out.push(e);
            }
        }
        Ok(out)
    }

    /// Every saved event between two dates (YYYY-MM-DD, both included).
    pub fn events_between(&self, from: &str, to: &str) -> Result<Vec<Event>> {
        self.read_events("SELECT json FROM events WHERE date >= ?1 AND date <= ?2 ORDER BY date", params![from, to])
    }

    /// One company's saved events.
    pub fn events_for(&self, symbol: &str) -> Result<Vec<Event>> {
        self.read_events("SELECT json FROM events WHERE symbol = ?1 ORDER BY date", params![symbol])
    }

    /// Every saved event of one country's economy.
    pub fn events_of(&self, country: &str) -> Result<Vec<Event>> {
        self.read_events("SELECT json FROM events WHERE symbol = '' AND json_extract(json, '$.country') = ?1 ORDER BY date", params![country])
    }

    /// When a feed (or one company's dates) was last fetched.
    pub fn fetched_at(&self, key: &str) -> Result<Option<i64>> {
        Ok(self.con.query_row("SELECT at FROM fetches WHERE key = ?1", [key], |r| r.get(0)).optional()?)
    }

    pub fn mark_fetch(&mut self, key: &str, at: i64) -> Result<()> {
        self.con.execute("INSERT OR REPLACE INTO fetches(key, at) VALUES(?1, ?2)", params![key, at])?;
        Ok(())
    }

    // ── Congress trades ─────────────────────────────────────────────────────

    /// Saves trades (the same trade twice is kept once).
    pub fn put_congress(&mut self, trades: &[mm_core::congress::Trade]) -> Result<()> {
        let tx = self.con.transaction()?;
        for t in trades {
            tx.execute(
                "INSERT OR REPLACE INTO congress(key, symbol, member, traded, json) VALUES(?1, ?2, ?3, ?4, ?5)",
                params![t.key(), t.symbol, t.member, t.traded, serde_json::to_string(t)?],
            )?;
        }
        tx.commit()?;
        Ok(())
    }

    /// Trades on or after `since` (YYYY-MM-DD), newest first; for one share when `symbol` is given.
    pub fn congress(&self, since: &str, symbol: Option<&str>) -> Result<Vec<mm_core::congress::Trade>> {
        let mut out = Vec::new();
        let rows: Vec<String> = match symbol {
            Some(s) => {
                let mut st = self.con.prepare("SELECT json FROM congress WHERE symbol = ?1 AND traded >= ?2 ORDER BY traded DESC")?;
                let r = st.query_map(params![s, since], |r| r.get(0))?.collect::<std::result::Result<_, _>>()?;
                r
            }
            None => {
                let mut st = self.con.prepare("SELECT json FROM congress WHERE traded >= ?1 ORDER BY traded DESC")?;
                let r = st.query_map(params![since], |r| r.get(0))?.collect::<std::result::Result<_, _>>()?;
                r
            }
        };
        for j in rows {
            if let Ok(mut t) = serde_json::from_str::<mm_core::congress::Trade>(&j) {
                t.fix_date();
                if t.traded.as_str() >= since {
                    out.push(t);
                }
            }
        }
        out.sort_by(|a, b| b.traded.cmp(&a.traded));
        Ok(out)
    }

    /// Every company results event saved (any symbol).
    pub fn results_events(&self) -> Result<Vec<Event>> {
        self.read_events("SELECT json FROM events WHERE symbol != '' AND json LIKE '%\"kind\":\"results\"%' ORDER BY date", [])
    }

    /// Every share in a Congress report, the latest traded first.
    pub fn congress_symbols(&self) -> Result<Vec<String>> {
        self.symbols("SELECT symbol FROM congress GROUP BY symbol ORDER BY MAX(traded) DESC, symbol")
    }

    /// Every symbol with a saved news story, and every company with a date in the calendar.
    pub fn news_symbols(&self) -> Result<Vec<String>> {
        self.symbols("SELECT symbol FROM stories UNION SELECT symbol FROM events ORDER BY symbol")
    }

    fn symbols(&self, sql: &str) -> Result<Vec<String>> {
        let mut st = self.con.prepare(sql)?;
        let rows = st.query_map([], |r| r.get(0))?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }

    /// Saves news stories seen for a symbol (JSON), keyed by story id.
    pub fn put_stories(&mut self, symbol: &str, stories: &[(String, i64, String)]) -> Result<()> {
        let tx = self.con.transaction()?;
        for (id, at, json) in stories {
            tx.execute("INSERT OR REPLACE INTO stories(symbol, id, at, json) VALUES(?1, ?2, ?3, ?4)", params![symbol, id, at, json])?;
        }
        tx.commit()?;
        Ok(())
    }

    /// Every saved story: (symbol, json).
    pub fn all_stories(&self) -> Result<Vec<(String, String)>> {
        let mut st = self.con.prepare("SELECT symbol, json FROM stories ORDER BY at")?;
        let r = st.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<std::result::Result<_, _>>()?;
        Ok(r)
    }

    // ── Announcements to the exchanges ─────────────────────────────────────

    /// Saves announcements and returns those not here before.
    pub fn add_announcements(&mut self, all: &[Announcement]) -> Result<Vec<Announcement>> {
        let tx = self.con.transaction()?;
        let mut new = Vec::new();
        {
            let mut st = tx.prepare_cached("INSERT OR IGNORE INTO announcements(id, symbol, at, json) VALUES(?1, ?2, ?3, ?4)")?;
            for a in all {
                if st.execute(params![a.id, a.symbol, a.at, serde_json::to_string(a)?])? > 0 {
                    new.push(a.clone());
                }
            }
        }
        tx.commit()?;
        Ok(new)
    }

    /// Announcements since a time, newest first: one share's, or everyone's on an exchange ("NZX"
    /// or "ASX") or on both ("").
    pub fn announcements(&self, symbol: Option<&str>, exchange: &str, since: i64) -> Result<Vec<Announcement>> {
        let sql = |by: &str| format!("SELECT json FROM announcements WHERE {by} AND at >= ?2 ORDER BY at DESC, id DESC");
        let read = |sql: &str, one: &str| -> Result<Vec<Announcement>> {
            let mut st = self.con.prepare_cached(sql)?;
            let rows = st.query_map(params![one, since], |r| r.get::<_, String>(0))?.collect::<std::result::Result<Vec<_>, _>>()?;
            Ok(rows.iter().filter_map(|j| serde_json::from_str(j).ok()).collect())
        };
        match symbol {
            Some(s) => read(&sql("symbol = ?1"), s),
            None => read(&sql("id LIKE ?1"), &format!("{}%", exchange.to_lowercase())),
        }
    }

    /// The time of the first announcement kept from an exchange.
    pub fn first_announcement(&self, exchange: &str) -> Result<Option<i64>> {
        Ok(self.con.query_row("SELECT MIN(at) FROM announcements WHERE id LIKE ?1", [format!("{}%", exchange.to_lowercase())], |r| r.get(0))?)
    }

    /// Forgets announcements from before a time that `keep` doesn't want.
    pub fn tidy_announcements(&mut self, before: i64, keep: impl Fn(&Announcement) -> bool) -> Result<usize> {
        let old: Vec<Announcement> = {
            let mut st = self.con.prepare("SELECT json FROM announcements WHERE at < ?1")?;
            let rows = st.query_map([before], |r| r.get::<_, String>(0))?.collect::<std::result::Result<Vec<_>, _>>()?;
            rows.iter().filter_map(|j| serde_json::from_str(j).ok()).collect()
        };
        let tx = self.con.transaction()?;
        let mut n = 0;
        for a in old.iter().filter(|a| !keep(a)) {
            n += tx.execute("DELETE FROM announcements WHERE id = ?1 AND symbol = ?2", params![a.id, a.symbol])?;
        }
        tx.commit()?;
        Ok(n)
    }

    pub fn congress_count(&self) -> Result<usize> {
        Ok(self.con.query_row("SELECT COUNT(*) FROM congress", [], |r| r.get::<_, i64>(0))? as usize)
    }

    // ── Reports ─────────────────────────────────────────────────────────────

    /// Saves a report's text (pages as a JSON list). Returns its id.
    pub fn add_report(&mut self, symbol: &str, title: &str, file: &str, added_at: i64, pages_json: &str) -> Result<i64> {
        self.con.execute("INSERT INTO reports(symbol, title, file, added_at, pages) VALUES(?1, ?2, ?3, ?4, ?5)", params![symbol, title, file, added_at, pages_json])?;
        Ok(self.con.last_insert_rowid())
    }

    /// Notes which financial year a report covers.
    pub fn set_report_year(&mut self, id: i64, year: &str) -> Result<()> {
        self.con.execute("UPDATE reports SET year = ?2 WHERE id = ?1", params![id, year])?;
        Ok(())
    }

    /// A company's reports, newest first, without their text.
    pub fn reports(&self, symbol: &str) -> Result<Vec<ReportRow>> {
        let mut st = self.con.prepare("SELECT id, symbol, title, file, added_at, json_array_length(pages), summary, model, read_at, year FROM reports WHERE symbol = ?1 ORDER BY added_at DESC")?;
        let rows = st.query_map([symbol], ReportRow::from_row)?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }

    pub fn report(&self, id: i64) -> Result<Option<ReportRow>> {
        Ok(self
            .con
            .query_row("SELECT id, symbol, title, file, added_at, json_array_length(pages), summary, model, read_at, year FROM reports WHERE id = ?1", [id], ReportRow::from_row)
            .optional()?)
    }

    /// Reports read since a time, the latest first, without their text.
    pub fn reports_read_since(&self, at: i64) -> Result<Vec<ReportRow>> {
        let mut st = self.con.prepare("SELECT id, symbol, title, file, added_at, json_array_length(pages), summary, model, read_at, year FROM reports WHERE read_at >= ?1 ORDER BY read_at DESC")?;
        let rows = st.query_map([at], ReportRow::from_row)?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }

    /// A report's pages (JSON list of strings).
    pub fn report_pages(&self, id: i64) -> Result<Option<String>> {
        Ok(self.con.query_row("SELECT pages FROM reports WHERE id = ?1", [id], |r| r.get(0)).optional()?)
    }

    pub fn set_report_summary(&mut self, id: i64, summary: &str, model: &str, at: i64) -> Result<()> {
        self.con.execute("UPDATE reports SET summary = ?2, model = ?3, read_at = ?4 WHERE id = ?1", params![id, summary, model, at])?;
        Ok(())
    }

    pub fn delete_report(&mut self, id: i64) -> Result<()> {
        self.con.execute("DELETE FROM reports WHERE id = ?1", [id])?;
        Ok(())
    }

    // ── Saved answers (company details) ────────────────────────────────────

    /// Saves a downloaded answer under a key, with when it was fetched.
    pub fn put_blob(&mut self, key: &str, at: i64, json: &str) -> Result<()> {
        self.con.execute("INSERT OR REPLACE INTO blobs(key, at, json) VALUES(?1, ?2, ?3)", params![key, at, json])?;
        Ok(())
    }

    /// A saved answer and when it was fetched.
    pub fn blob(&self, key: &str) -> Result<Option<(i64, String)>> {
        Ok(self.con.query_row("SELECT at, json FROM blobs WHERE key = ?1", [key], |r| Ok((r.get(0)?, r.get(1)?))).optional()?)
    }

    /// Forgets a saved answer.
    pub fn delete_blob(&mut self, key: &str) -> Result<()> {
        self.con.execute("DELETE FROM blobs WHERE key = ?1", [key])?;
        Ok(())
    }

    // ── Weekly forecasts ───────────────────────────────────────────────────

    /// Saves forecasts for a share's weeks. One already saved is never changed.
    pub fn add_weekly(&mut self, symbol: &str, rows: &[Weekly]) -> Result<usize> {
        let tx = self.con.transaction()?;
        let mut n = 0;
        {
            let mut st = tx.prepare_cached("INSERT OR IGNORE INTO weekly_forecasts(symbol, week, made_at, ahead, json) VALUES(?1, ?2, ?3, ?4, ?5)")?;
            for r in rows {
                n += st.execute(params![symbol, r.week, r.made_at, r.ahead, r.json])?;
            }
        }
        tx.commit()?;
        Ok(n)
    }

    /// The weeks a share has a saved forecast for.
    pub fn weekly_weeks(&self, symbol: &str) -> Result<Vec<i64>> {
        let mut st = self.con.prepare_cached("SELECT week FROM weekly_forecasts WHERE symbol = ?1 ORDER BY week")?;
        let rows = st.query_map([symbol], |r| r.get(0))?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }

    /// A share's saved weekly forecasts, oldest first.
    pub fn weekly(&self, symbol: &str) -> Result<Vec<Weekly>> {
        let mut st = self.con.prepare_cached("SELECT week, made_at, ahead, json FROM weekly_forecasts WHERE symbol = ?1 ORDER BY week")?;
        let rows = st.query_map([symbol], |r| Ok(Weekly { week: r.get(0)?, made_at: r.get(1)?, ahead: r.get(2)?, json: r.get(3)? }))?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }

    /// Every share with a saved weekly forecast.
    pub fn weekly_symbols(&self) -> Result<Vec<String>> {
        self.symbols("SELECT DISTINCT symbol FROM weekly_forecasts ORDER BY symbol")
    }

    // ── Economic series ─────────────────────────────────────────────────────

    /// Replaces a saved economic series (figures get revised, so the whole series is kept fresh).
    pub fn save_series(&mut self, series: &str, points: &[(String, f64)]) -> Result<()> {
        let tx = self.con.transaction()?;
        tx.execute("DELETE FROM econ WHERE series = ?1", [series])?;
        {
            let mut st = tx.prepare("INSERT OR REPLACE INTO econ(series, date, value) VALUES(?1, ?2, ?3)")?;
            for (d, v) in points {
                st.execute(params![series, d, v])?;
            }
        }
        tx.commit()?;
        Ok(())
    }

    /// A saved economic series, oldest first (dates YYYY-MM-DD).
    pub fn series(&self, series: &str) -> Result<Vec<(String, f64)>> {
        let mut st = self.con.prepare("SELECT date, value FROM econ WHERE series = ?1 ORDER BY date")?;
        let rows = st.query_map([series], |r| Ok((r.get(0)?, r.get(1)?)))?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }

    // ── Settings ────────────────────────────────────────────────────────────

    pub fn setting(&self, key: &str) -> Result<Option<String>> {
        Ok(self.con.query_row("SELECT value FROM settings WHERE key = ?1", [key], |r| r.get(0)).optional()?)
    }

    pub fn set_setting(&mut self, key: &str, value: &str) -> Result<()> {
        self.con.execute("INSERT OR REPLACE INTO settings(key, value) VALUES(?1, ?2)", params![key, value])?;
        Ok(())
    }

    pub fn first_run(&self) -> Result<bool> {
        Ok(self.con.query_row("SELECT COUNT(*) FROM watchlists", [], |r| r.get::<_, i64>(0))? == 0)
    }

    /// How many symbols have daily prices here.
    pub fn symbols_with_history(&self) -> Result<usize> {
        Ok(self.con.query_row("SELECT COUNT(*) FROM history WHERE interval = '1d' AND complete = 1", [], |r| r.get::<_, i64>(0))? as usize)
    }

    /// Clears everything the app downloaded (history and quotes), keeping watchlists, pins and
    /// settings, and the results of past releases: their source lists only the latest.
    pub fn clear_downloads(&mut self) -> Result<()> {
        self.con.execute_batch(
            "DELETE FROM bars; DELETE FROM history; DELETE FROM quotes; DELETE FROM fetches; DELETE FROM shorts;
             DELETE FROM events WHERE symbol <> '' OR json_extract(json, '$.actual') IS NULL;",
        )?;
        self.con.execute_batch("VACUUM;")?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn short_selling_by_day() {
        let mut s = Store::open_in_memory().unwrap();
        let r = |symbol: &str, sold: f64| mm_core::shorts::Short { symbol: symbol.into(), sold, issued: 100.0, ..Default::default() };
        s.put_shorts(11, &[r("ZZQ.AX", 6.0)]).unwrap();
        s.put_shorts(10, &[r("ZZQ.AX", 5.0), r("ZZR.AX", 1.0)]).unwrap();
        // A corrected report replaces the first.
        s.put_shorts(11, &[r("ZZQ.AX", 7.0)]).unwrap();
        assert_eq!(s.short_days().unwrap(), [10, 11]);
        assert_eq!(s.shorts(Some("ZZQ.AX")).unwrap(), [(10, "ZZQ.AX".into(), 5.0, 100.0), (11, "ZZQ.AX".into(), 7.0, 100.0)]);
        assert_eq!(s.shorts(None).unwrap().len(), 3);
    }

    #[test]
    fn announcements_are_kept_once() {
        let mut s = Store::open_in_memory().unwrap();
        let a = |id: &str, symbol: &str, at: i64| Announcement { id: id.into(), symbol: symbol.into(), at, title: "Widgets".into(), sort: String::new(), sensitive: false };
        assert_eq!(s.add_announcements(&[a("nzx:1", "ZZQ.NZ", 100), a("asx:2", "ZZR.AX", 200), a("asx:2", "ZZS.AX", 200)]).unwrap().len(), 3);
        assert_eq!(s.add_announcements(&[a("nzx:1", "ZZQ.NZ", 100), a("nzx:3", "ZZQ.NZ", 300)]).unwrap(), [a("nzx:3", "ZZQ.NZ", 300)]);
        let ids = |v: Vec<Announcement>| v.into_iter().map(|x| x.id).collect::<Vec<_>>();
        assert_eq!(ids(s.announcements(Some("ZZQ.NZ"), "", 0).unwrap()), ["nzx:3", "nzx:1"]);
        assert_eq!(ids(s.announcements(None, "ASX", 0).unwrap()), ["asx:2", "asx:2"]);
        assert_eq!(ids(s.announcements(None, "", 150).unwrap()), ["nzx:3", "asx:2", "asx:2"]);
        assert_eq!((s.first_announcement("NZX").unwrap(), s.first_announcement("LSE").unwrap()), (Some(100), None));
        assert_eq!(s.tidy_announcements(250, |x| x.symbol == "ZZQ.NZ").unwrap(), 2);
        assert_eq!(s.announcements(None, "", 0).unwrap().len(), 2);
    }

    fn bar(t: i64, c: f64) -> Bar {
        Bar::new(t, c, c, c, c, 10.0)
    }

    #[test]
    fn weekly_forecasts_are_never_changed() {
        let mut s = Store::open_in_memory().unwrap();
        let w = |week, json: &str| Weekly { week, made_at: 5, ahead: true, json: json.into() };
        assert_eq!(s.add_weekly("ZZZQ", &[w(11, "b"), w(4, "a")]).unwrap(), 2);
        assert_eq!(s.add_weekly("ZZZQ", &[w(11, "changed")]).unwrap(), 0);
        s.clear_downloads().unwrap();
        assert_eq!(s.weekly("ZZZQ").unwrap(), vec![w(4, "a"), w(11, "b")]);
        assert_eq!(s.weekly_symbols().unwrap(), vec!["ZZZQ".to_string()]);
    }

    #[test]
    fn reports() {
        let mut s = Store::open_in_memory().unwrap();
        let id = s.add_report("ZZZQ", "Annual report 2031", "r/1.pdf", 10, r#"["page one","page two"]"#).unwrap();
        let r = s.reports("ZZZQ").unwrap();
        assert_eq!(r.len(), 1);
        assert_eq!(r[0].pages, 2);
        assert!(r[0].summary.is_none());
        assert!(s.reports_read_since(0).unwrap().is_empty());
        s.set_report_summary(id, "{}", "m", 20).unwrap();
        assert_eq!((s.reports_read_since(20).unwrap().len(), s.reports_read_since(21).unwrap().len()), (1, 0));
        s.set_report_year(id, "FY2031").unwrap();
        assert_eq!(s.report(id).unwrap().unwrap().year.as_deref(), Some("FY2031"));
        assert_eq!(s.report(id).unwrap().unwrap().read_at, Some(20));
        assert_eq!(s.report_pages(id).unwrap().unwrap(), r#"["page one","page two"]"#);
        s.delete_report(id).unwrap();
        assert!(s.reports("ZZZQ").unwrap().is_empty());
    }

    #[test]
    fn blobs() {
        let mut s = Store::open_in_memory().unwrap();
        s.put_blob("profile:ZZZQ", 5, "{}").unwrap();
        s.put_blob("profile:ZZZQ", 7, "[1]").unwrap();
        assert_eq!(s.blob("profile:ZZZQ").unwrap(), Some((7, "[1]".to_string())));
        assert_eq!(s.blob("nope").unwrap(), None);
    }

    #[test]
    fn economic_series() {
        let mut s = Store::open_in_memory().unwrap();
        s.save_series("ZZZQ", &[("2031-01-01".into(), 1.0), ("2031-02-01".into(), 2.0)]).unwrap();
        s.save_series("ZZZQ", &[("2031-01-01".into(), 1.5)]).unwrap();
        assert_eq!(s.series("ZZZQ").unwrap(), vec![("2031-01-01".to_string(), 1.5)]);
        assert!(s.series("OTHER").unwrap().is_empty());
    }

    #[test]
    fn bars_round_trip_and_replace() {
        let mut s = Store::open_in_memory().unwrap();
        let day = 86_400;
        s.put_bars("AAA", "1d", &[bar(day, 1.0), bar(2 * day, 2.0)]).unwrap();
        s.put_bars("AAA", "1d", &[bar(2 * day, 2.5), bar(3 * day, 3.0)]).unwrap();
        let b = s.bars("AAA", "1d", None).unwrap();
        assert_eq!(b.iter().map(|x| x.c).collect::<Vec<_>>(), vec![1.0, 2.5, 3.0]);
        assert_eq!(s.bars("AAA", "1d", Some(2 * day)).unwrap().len(), 2);
        assert_eq!(s.last_bar_time("AAA", "1d").unwrap(), Some(3 * day));
        assert_eq!(s.last_bar_time("BBB", "1d").unwrap(), None);
        // A live bar saved beside the real one doesn't come back as a second bar for the day.
        s.put_bars("AAA", "1d", &[bar(3 * day + 25_217, 9.0)]).unwrap();
        assert_eq!(s.bars("AAA", "1d", None).unwrap().last().unwrap().c, 3.0);
    }

    #[test]
    fn whole_history_replaces_and_closes_are_filled_in() {
        let mut s = Store::open_in_memory().unwrap();
        let b = |t: i64, c: f64| Bar::new(t, c, c + 1.0, c - 1.0, c, 5.0);
        s.put_bars("AAA", "1d", &[b(0, 100.0), b(86_400, 102.0), b(2 * 86_400, 104.0)]).unwrap();
        // Split two for one: the oldest day isn't in the new answer.
        s.replace_bars("AAA", "1d", &[b(86_400, 51.0), b(2 * 86_400, 52.0)]).unwrap();
        assert_eq!(s.bars("AAA", "1d", None).unwrap().iter().map(|b| b.c).collect::<Vec<_>>(), [51.0, 52.0]);
        // An empty answer changes nothing.
        s.replace_bars("AAA", "1d", &[]).unwrap();
        s.set_close("AAA", "1d", 2 * 86_400, 55.0).unwrap();
        s.set_close("AAA", "1d", 3 * 86_400, 56.0).unwrap();
        let got = s.bars("AAA", "1d", None).unwrap();
        assert_eq!((got[1].o, got[1].h, got[1].l, got[1].c, got[1].v), (52.0, 55.0, 51.0, 55.0, 5.0));
        assert_eq!((got[2].o, got[2].c), (56.0, 56.0));
    }

    #[test]
    fn live_bars_are_not_read_as_short_ones() {
        let mut s = Store::open_in_memory().unwrap();
        let b = |t: i64| Bar::new(t, 1.0, 1.0, 1.0, 1.0, 1.0);
        s.put_bars("AAA", "5m", &[b(0), b(31), b(62), b(300)]).unwrap();
        assert_eq!(s.bars("AAA", "5m", None).unwrap().len(), 2);
        assert_eq!(s.drop_live_bars("AAA").unwrap(), 2);
        // Yahoo's hourly bar from the half hour covers both whole hours it touches.
        s.put_bars("AAA", "60m", &[b(1800)]).unwrap();
        s.put_bars("AAA", "5m", &[b(3600), b(7200)]).unwrap();
        assert_eq!(s.fold_intraday("AAA", 86_400).unwrap(), 4);
        assert_eq!(s.bars("AAA", "60m", None).unwrap().iter().map(|b| b.t).collect::<Vec<_>>(), [1800, 7200]);
    }

    #[test]
    fn fetched_flags() {
        let mut s = Store::open_in_memory().unwrap();
        assert_eq!(s.fetched("AAA", "1d").unwrap(), None);
        s.mark_fetched("AAA", "1d", 100, true).unwrap();
        s.mark_fetched("AAA", "1d", 200, false).unwrap();
        assert_eq!(s.fetched("AAA", "1d").unwrap(), Some((200, true)));
        s.forget_symbol("AAA").unwrap();
        assert_eq!(s.fetched("AAA", "1d").unwrap(), None);
    }

    #[test]
    fn intraday_folds_into_hours() {
        let mut s = Store::open_in_memory().unwrap();
        let five: Vec<Bar> = (0..24).map(|i| bar(i * 300, i as f64)).collect();
        s.put_bars("AAA", "5m", &five).unwrap();
        s.put_bars("BBB", "1d", &five).unwrap();
        assert_eq!(s.bar_symbols().unwrap(), ["AAA", "BBB"]);
        assert_eq!(s.fold_intraday("BBB", 3600).unwrap(), 0);
        let removed = s.fold_intraday("AAA", 3600).unwrap();
        assert_eq!(removed, 12);
        assert_eq!(s.bars("AAA", "5m", None).unwrap().len(), 12);
        let h = s.bars("AAA", "60m", None).unwrap();
        assert_eq!(h.len(), 1);
        assert_eq!(h[0].c, 11.0);
        assert_eq!(h[0].v, 120.0);
    }

    #[test]
    fn watchlists_and_items() {
        let mut s = Store::open_in_memory().unwrap();
        assert!(s.first_run().unwrap());
        assert!(s.bar_symbols().unwrap().is_empty());
        let id = s.create_watchlist("Main").unwrap();
        let n = s.add_items(id, &["nvda".into(), "TPE:2330".into(), "private".into(), "NVDA".into(), "Sample Ltd".into()]).unwrap();
        // NVDA twice counts once; "Sample Ltd" is not a valid symbol, so it is kept as an unlisted label.
        assert_eq!(n, 4);
        let w = s.watchlists().unwrap();
        assert_eq!(w[0].items[0].symbol, "NVDA");
        assert_eq!(w[0].items[1].symbol, "2330.TW");
        assert_eq!(w[0].items[2].symbol, "");
        assert_eq!(s.watched_symbols().unwrap(), vec!["2330.TW".to_string(), "NVDA".to_string()]);
        s.remove_item(w[0].items[0].id).unwrap();
        assert_eq!(s.watchlists().unwrap()[0].items.len(), 3);
        assert!(s.create_watchlist("Main").is_err());
        s.delete_watchlist(id).unwrap();
        assert!(s.watchlists().unwrap().is_empty());
    }

    #[test]
    fn quotes_and_change() {
        let mut s = Store::open_in_memory().unwrap();
        let q = Quote { symbol: "AAA".into(), price: Some(110.0), prev_close: Some(100.0), updated_at: 5, ..Default::default() };
        s.put_quote(&q).unwrap();
        let back = s.quote("AAA").unwrap().unwrap();
        assert_eq!(back, q);
        assert!((back.change_pct().unwrap() - 10.0).abs() < 1e-9);
        assert_eq!(s.quotes().unwrap().len(), 1);
    }

    #[test]
    fn pins_unique_per_symbol_and_ordered() {
        let mut s = Store::open_in_memory().unwrap();
        let a = s.add_pin("chart", "AAA", "1d").unwrap();
        let b = s.add_pin("chart", "BBB", "1d").unwrap();
        assert_eq!(s.add_pin("chart", "AAA", "5d").unwrap(), a);
        s.order_pins(&[b, a]).unwrap();
        let p = s.pins().unwrap();
        assert_eq!(p[0].symbol, "BBB");
        assert_eq!(p[1].range, "5d");
        s.remove_pin(b).unwrap();
        assert_eq!(s.pins().unwrap().len(), 1);
    }

    #[test]
    fn settings_and_clear() {
        let mut s = Store::open_in_memory().unwrap();
        s.set_setting("poll_seconds", "30").unwrap();
        assert_eq!(s.setting("poll_seconds").unwrap().as_deref(), Some("30"));
        s.put_bars("AAA", "1d", &[bar(1, 1.0)]).unwrap();
        s.clear_downloads().unwrap();
        assert!(s.bars("AAA", "1d", None).unwrap().is_empty());
        assert_eq!(s.setting("poll_seconds").unwrap().as_deref(), Some("30"));
    }

    #[test]
    fn events_saved_and_replaced() {
        use mm_core::calendar::Kind;
        let d = |s: &str| chrono::NaiveDate::parse_from_str(s, "%Y-%m-%d").unwrap();
        let mut s = Store::open_in_memory().unwrap();
        let mut a = Event::new(d("2031-02-10"), "US", "Results (expected)", Kind::Results, 3, "yahoo");
        a.symbol = Some("ZZZQ".into());
        let b = Event::new(d("2031-02-11"), "NZ", "GDP", Kind::Data, 3, "forexfactory");
        s.put_events(&[a.clone(), b.clone()]).unwrap();
        s.put_events(std::slice::from_ref(&b)).unwrap();
        assert_eq!(s.events_between("2031-02-01", "2031-02-28").unwrap().len(), 2);
        assert_eq!(s.events_for("ZZZQ").unwrap(), vec![a.clone()]);
        // The results date moved: the old one goes.
        let mut moved = a.clone();
        moved.date = d("2031-02-17");
        s.replace_events("yahoo", "ZZZQ", "2031-01-01", "2099-12-31", &[moved.clone()]).unwrap();
        assert_eq!(s.events_for("ZZZQ").unwrap(), vec![moved]);
        assert_eq!(s.events_between("2031-02-11", "2031-02-11").unwrap(), vec![b]);
        assert_eq!(s.fetched_at("ff").unwrap(), None);
        s.mark_fetch("ff", 9).unwrap();
        assert_eq!(s.fetched_at("ff").unwrap(), Some(9));
    }

    #[test]
    fn average_volume() {
        let mut s = Store::open_in_memory().unwrap();
        let bars: Vec<Bar> = (0..30).map(|i| Bar::new(i * 86_400, 1.0, 1.0, 1.0, 1.0, if i < 10 { 0.0 } else { (i - 9) as f64 })).collect();
        s.put_bars("AAA", "1d", &bars).unwrap();
        // Last 5 bars have volumes 16..20.
        assert_eq!(s.average_volume("AAA", 5).unwrap(), Some(18.0));
    }
}

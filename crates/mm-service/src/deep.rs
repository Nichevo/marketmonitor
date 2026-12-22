//! The DEEP page: ten or more years of a company's accounts, what changed each year, sales by
//! division, product and region, and its annual reports read one by one by the local model.
//!
//! Where the figures come from, best first: a file for the company in the data folder
//! (`data/history/ZZQ.NZ.json`, for companies that report outside the US), the SEC's records,
//! then Yahoo for years neither has.

use crate::related::Related;
use crate::calendar::has_company_dates;
use crate::newreports::AddedInfo;
use crate::reports::{clear_stop, is_reading, stopped, Progress};
use crate::sync::Service;
use anyhow::{anyhow, bail, Result};
use chrono::Utc;
use mm_core::accounts::{self, Accounts, Finding, Note, PartFact, Row, Split, Stretch, Year};
use mm_core::report::Summary;
use mm_sources::sec_reports::AnnualReport;
use mm_sources::{profile, sec, sec_reports, SourceError};
use mm_store::ReportRow;
use serde::Serialize;
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};

/// Far more years than any source has: none is ever dropped to make room for a new one.
const YEARS: usize = 60;
/// Annual reports downloaded.
const REPORTS: usize = 10;
const KEEP: i64 = 7 * 86_400;
/// A report gives three years of sales by part, so every second one covers them all.
const PART_STEP: usize = 2;
/// Companies fetched on one background pass.
const PER_PASS: usize = 10;
/// The SEC allows ten requests a second; this stays far below.
const PAUSE: std::time::Duration = std::time::Duration::from_millis(300);

static QUEUE: AtomicBool = AtomicBool::new(false);

/// Is a list of reports being read, or one on its own?
pub(crate) fn busy_reading() -> bool {
    QUEUE.load(Ordering::SeqCst) || is_reading()
}

const NEEDS_CONTACT: &str = "Sales by division and the reports themselves come from sec.gov, which asks programs to name a contact: set SEC contact in Settings (F9).";

/// One annual report on the page.
#[derive(Debug, Clone, Serialize)]
pub struct ReportLine {
    pub id: i64,
    pub year: Option<String>,
    pub title: String,
    pub pages: i64,
    pub read_at: Option<i64>,
    pub summary: Option<Summary>,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct DeepView {
    pub symbol: String,
    pub name: String,
    pub currency: String,
    pub years: Vec<Year>,
    pub rows: Vec<Row>,
    pub findings: Vec<Finding>,
    pub splits: Vec<Split>,
    pub notes: Vec<Note>,
    pub reports: Vec<ReportLine>,
    pub ten: Option<Stretch>,
    pub five: Option<Stretch>,
    pub share_splits: Vec<String>,
    /// Can its annual reports be downloaded (it files with the SEC)?
    pub sec: bool,
    pub fetched_at: Option<i64>,
    pub note: Option<String>,
    /// Years the app added from new reports by itself, and a report it could not use.
    pub added: Vec<AddedInfo>,
    pub problem: Option<String>,
    /// This company first, then its rivals and the leaders of its industry.
    pub beside: Vec<DeepRow>,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct DeepRow {
    pub symbol: String,
    pub name: String,
    pub currency: String,
    pub years: usize,
    pub stretch: Option<Stretch>,
    /// Revenue by year, for the small chart.
    pub revenue: Vec<Option<f64>>,
    pub reports: usize,
    pub read: usize,
    /// On a watchlist, rather than here because it is related to one that is.
    pub followed: bool,
    /// The followed companies it is related to.
    pub related_to: Vec<String>,
    /// How it is related to the company it is shown beside.
    pub why: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct DeepList {
    pub rows: Vec<DeepRow>,
    /// Watched companies whose accounts are still to be downloaded.
    pub waiting: usize,
    /// Watched companies with nothing to show (private, or too new).
    pub without: Vec<String>,
    pub reading: bool,
}

/// What is saved for a company, or why there is nothing.
#[derive(Debug, Clone, Default, Serialize, serde::Deserialize)]
pub(crate) struct Saved {
    pub(crate) accounts: Accounts,
    #[serde(default)]
    sec: bool,
    #[serde(default)]
    note: Option<String>,
}

fn refused(e: &SourceError) -> bool {
    matches!(e, SourceError::Status { status: 403, .. })
}

/// A file name for a symbol. Only plain symbols get one, so it can't point outside the folder.
pub(crate) fn history_name(symbol: &str) -> Option<String> {
    (!symbol.is_empty() && symbol.len() <= 20 && !symbol.contains("..") && symbol.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-'))).then(|| format!("{symbol}.json"))
}

/// The names given with related companies.
fn names_in(related: &HashMap<String, Vec<Related>>) -> HashMap<&str, &str> {
    related.values().flatten().filter(|r| !r.name.is_empty()).map(|r| (r.symbol.as_str(), r.name.as_str())).collect()
}

impl Service {
    fn sec_agent(&self) -> String {
        sec::user_agent(&self.store().setting("sec_contact").ok().flatten().unwrap_or_default())
    }

    pub(crate) fn has_sec_contact(&self) -> bool {
        self.store().setting("sec_contact").ok().flatten().is_some_and(|v| !v.trim().is_empty())
    }

    fn sec_off(&self) -> bool {
        self.store().setting("sec").ok().flatten().is_some_and(|v| v == "off")
    }

    /// The company's number at the SEC: from the SEC's own list when it has been downloaded,
    /// otherwise from the built-in list of the larger companies.
    pub(crate) fn cik(&self, symbol: &str) -> Option<u64> {
        if self.sec_off() || symbol.contains(['.', '^', '=']) {
            return None;
        }
        let saved = self.store().blob("sec:tickers").ok().flatten();
        let list: HashMap<String, u64> = saved.and_then(|(_, j)| serde_json::from_str(&j).ok()).unwrap_or_default();
        list.get(symbol).copied().or_else(|| sec::known_cik(symbol))
    }

    /// The company's own file in the data folder, if there is a sound one.
    pub(crate) fn history_file(&self, symbol: &str) -> Result<Option<Accounts>> {
        let Some(name) = history_name(symbol) else { return Ok(None) };
        let path: PathBuf = self.home.join("data").join("history").join(&name);
        let Ok(text) = std::fs::read_to_string(&path) else { return Ok(None) };
        let a: Accounts = serde_json::from_str(&text).map_err(|e| anyhow!("{name} can't be read: {e}"))?;
        if !a.sound() {
            bail!("{name} is not laid out right: every line needs one value for each year, oldest first");
        }
        Ok(Some(a))
    }

    async fn download(&self, symbol: &str) -> Result<Saved> {
        let now = Utc::now().timestamp();
        let cik = self.cik(symbol);
        let mut out = Saved { sec: cik.is_some(), ..Default::default() };
        let mut failed: Option<SourceError> = None;
        if let Some(cik) = cik {
            match sec::fetch_facts(&self.client, &self.sec_agent(), cik).await {
                Ok((name, facts)) => {
                    out.accounts = tokio::task::spawn_blocking(move || accounts::build(&facts, YEARS)).await?;
                    out.accounts.name = name;
                }
                // Newly listed: nothing filed in this form yet.
                Err(e) if e.is_final() => {}
                Err(e) => failed = Some(e),
            }
        }
        match profile::fetch_accounts(&self.client, symbol, now).await {
            Ok(y) => out.accounts.fill_from(&y),
            Err(e) if e.is_final() => {}
            Err(e) => failed = failed.or(Some(e)),
        }
        if let Some(e) = failed {
            // Something is missing only for now: don't save it as all there is.
            bail!("{e}");
        }
        out.accounts.symbol = symbol.into();
        Ok(out)
    }

    /// Downloads a company's accounts when they are more than a week old.
    pub async fn sync_deep_one(&self, symbol: &str, force: bool) -> Result<bool> {
        let key = format!("deep:{symbol}");
        let now = Utc::now().timestamp();
        if !force && self.store().blob(&key)?.is_some_and(|(at, _)| now - at < KEEP) {
            return Ok(false);
        }
        let mut saved = self.download(symbol).await?;
        // A year or a line the source has stopped giving stays as it was.
        let (old, at) = self.deep_saved(symbol);
        if !old.accounts.years.is_empty() && !saved.accounts.years.is_empty() && old.accounts.currency != saved.accounts.currency {
            // It reports in another currency now: the two can't be mixed, so the old is set aside.
            self.store().put_blob(&format!("deep-before:{symbol}:{}", old.accounts.currency), at.unwrap_or(now), &serde_json::to_string(&old)?)?;
        }
        saved.accounts.keep_from(&old.accounts);
        self.store().put_blob(&key, now, &serde_json::to_string(&saved)?)?;
        Ok(true)
    }

    pub(crate) fn deep_followed(&self) -> Vec<String> {
        let mut v = self.store().watched_symbols().unwrap_or_default();
        v.retain(|s| has_company_dates(s) && !s.ends_with(".PVT"));
        v
    }

    /// A company's name: from its price, the list it came from, or its accounts.
    pub(crate) fn deep_name(&self, symbol: &str, a: &Accounts) -> String {
        let quote = self.store().quote(symbol).ok().flatten().and_then(|q| q.name).filter(|n| !n.is_empty());
        let listed = || self.related_to(&self.deep_followed()).into_values().flatten().find(|r| r.symbol == symbol && !r.name.is_empty()).map(|r| r.name);
        quote.or_else(listed).unwrap_or_else(|| a.name.clone())
    }

    /// Every company covered: those followed first, then the ones related to them.
    pub(crate) fn deep_symbols(&self) -> Vec<String> {
        let mut out = self.deep_followed();
        let related = self.related_to(&out);
        let mut seen: HashSet<String> = out.iter().cloned().collect();
        for s in out.clone() {
            out.extend(related[&s].iter().map(|r| r.symbol.clone()).filter(|r| seen.insert(r.clone())));
        }
        out
    }

    fn deep_due(&self) -> Vec<String> {
        let all = self.deep_symbols();
        let now = Utc::now().timestamp();
        let s = self.store();
        all.into_iter().filter(|x| !s.blob(&format!("deep:{x}")).ok().flatten().is_some_and(|(at, _)| now - at < KEEP)).collect()
    }

    pub fn deep_waiting(&self) -> usize {
        self.deep_due().len()
    }

    /// Accounts for watched companies, a few on each pass. Returns how many came.
    pub async fn sync_deep(&self) -> usize {
        let mut n = 0;
        for s in self.deep_due().into_iter().take(PER_PASS) {
            n += usize::from(self.sync_deep_one(&s, false).await.unwrap_or(false));
            tokio::time::sleep(PAUSE).await;
        }
        n
    }

    pub(crate) fn deep_saved(&self, symbol: &str) -> (Saved, Option<i64>) {
        match self.store().blob(&format!("deep:{symbol}")).ok().flatten() {
            Some((at, j)) => (serde_json::from_str(&j).unwrap_or_default(), Some(at)),
            None => (Saved::default(), None),
        }
    }

    /// The accounts to show: the company's own file first, then what was downloaded.
    fn deep_accounts(&self, symbol: &str) -> (Accounts, Saved, Option<i64>, Option<String>) {
        let (saved, at) = self.deep_saved(symbol);
        let mut problem = None;
        let mut a = match self.history_file(symbol) {
            Ok(Some(mut f)) => {
                match self.added(symbol) {
                    Ok(added) => added.put_into(&mut f, Some(&saved.accounts)),
                    Err(e) => problem = Some(e.to_string()),
                }
                f.fill_from(&saved.accounts);
                f
            }
            Ok(None) => {
                let mut a = saved.accounts.clone();
                match self.added(symbol) {
                    Ok(added) if !a.years.is_empty() => added.put_into(&mut a, Some(&saved.accounts)),
                    Ok(_) => {}
                    Err(e) => problem = Some(e.to_string()),
                }
                a
            }
            Err(e) => {
                problem = Some(e.to_string());
                saved.accounts.clone()
            }
        };
        accounts::complete(&mut a);
        (a, saved, at, problem)
    }

    fn report_lines(&self, symbol: &str) -> Vec<ReportLine> {
        let rows: Vec<ReportRow> = self.store().reports(symbol).unwrap_or_default();
        let mut v: Vec<ReportLine> = rows
            .into_iter()
            .map(|r| ReportLine { id: r.id, year: r.year, title: r.title, pages: r.pages, read_at: r.read_at, summary: r.summary.and_then(|s| serde_json::from_str(&s).ok()) })
            .collect();
        v.sort_by(|a, b| b.year.cmp(&a.year).then(b.id.cmp(&a.id)));
        v
    }

    /// The page for one company. Downloads its accounts the first time.
    pub async fn deep(&self, symbol: &str, refresh: bool) -> DeepView {
        let symbol = crate::defaults::resolve(symbol);
        if !has_company_dates(&symbol) {
            return DeepView { note: Some(format!("{symbol} is not a company.")), symbol, ..Default::default() };
        }
        let failed = self.sync_deep_one(&symbol, refresh).await.err().map(|e| e.to_string());
        let (mut a, saved, at, problem) = self.deep_accounts(&symbol);
        let name = self.deep_name(&symbol, &a);
        let parts = self.deep_parts_saved(&symbol);
        if a.splits.is_empty() {
            a.splits = accounts::splits(&a, &parts);
        }
        let (added, unused) = self.added_info(&symbol);
        let beside = self.deep_beside(&symbol);
        DeepView {
            added,
            problem: unused,
            beside,
            name,
            currency: a.currency.clone(),
            rows: accounts::rows(&a),
            findings: accounts::findings(&a),
            ten: accounts::stretch(&a, 10),
            five: accounts::stretch(&a, 5),
            reports: self.report_lines(&symbol),
            sec: saved.sec,
            fetched_at: at,
            note: problem.or(failed.map(|e| if a.years.is_empty() { format!("Could not download the accounts: {e}") } else { format!("Showing saved accounts: {e}") })).or_else(|| a.years.is_empty().then(|| "No yearly accounts found for this company.".into())),
            years: a.years,
            splits: a.splits,
            notes: a.notes,
            share_splits: a.share_splits,
            symbol,
        }
    }

    fn deep_parts_saved(&self, symbol: &str) -> Vec<Vec<PartFact>> {
        self.store().blob(&format!("deepparts:{symbol}")).ok().flatten().and_then(|(_, j)| serde_json::from_str(&j).ok()).unwrap_or_default()
    }

    pub(crate) async fn annual_list(&self, symbol: &str) -> Result<(u64, Vec<AnnualReport>)> {
        let cik = self.cik(symbol).ok_or_else(|| anyhow!("{symbol} does not file its reports with the SEC. Add its report PDFs on the Company page (DES)."))?;
        let list = sec_reports::fetch_annual(&self.client, &self.sec_agent(), cik, REPORTS).await?;
        if list.is_empty() {
            bail!("the SEC has no annual report from {symbol} yet");
        }
        Ok((cik, list))
    }

    /// Downloads sales by division, product and region from the annual reports' data files
    /// (monthly). Returns whether anything new came.
    pub async fn deep_parts(&self, symbol: &str) -> Result<bool> {
        let symbol = crate::defaults::resolve(symbol);
        let key = format!("deepparts:{symbol}");
        let now = Utc::now().timestamp();
        if self.cik(&symbol).is_none() || self.store().blob(&key)?.is_some_and(|(at, _)| now - at < 30 * 86_400) {
            return Ok(false);
        }
        let (cik, list) = self.annual_list(&symbol).await?;
        self.fetch_parts(&symbol, cik, &list).await
    }

    pub(crate) async fn fetch_parts(&self, symbol: &str, cik: u64, list: &[AnnualReport]) -> Result<bool> {
        let ua = self.sec_agent();
        let mut out: Vec<Vec<PartFact>> = Vec::new();
        for r in list.iter().step_by(PART_STEP) {
            match sec_reports::fetch_parts(&self.client, &ua, cik, r).await {
                Ok(p) => out.push(p),
                Err(e) if refused(&e) => bail!("{NEEDS_CONTACT}"),
                // Older reports have no data file.
                Err(SourceError::NoData(_) | SourceError::Parse(_)) => {}
                Err(e) if e.is_final() => {}
                Err(e) => return Err(e.into()),
            }
            tokio::time::sleep(PAUSE).await;
        }
        let any = out.iter().any(|p| !p.is_empty());
        // Reports read before stay, after the new ones: their years are only used where these
        // have none.
        let old = self.deep_parts_saved(symbol);
        out.extend(old.into_iter().filter(|p| !p.is_empty()));
        let mut kept: Vec<Vec<PartFact>> = Vec::new();
        for p in out {
            if !kept.contains(&p) {
                kept.push(p);
            }
        }
        self.store().put_blob(&format!("deepparts:{symbol}"), Utc::now().timestamp(), &serde_json::to_string(&kept)?)?;
        Ok(any)
    }

    /// Downloads the last ten annual reports as text, skipping ones already here. Returns how
    /// many came.
    pub async fn deep_reports(&self, symbol: &str, say: impl Fn(String)) -> Result<usize> {
        let symbol = crate::defaults::resolve(symbol);
        let (cik, list) = self.annual_list(&symbol).await?;
        let mut n = 0;
        for (i, r) in list.iter().enumerate() {
            say(format!("{symbol}: getting its annual reports ({} of {})", i + 1, list.len()));
            n += usize::from(self.save_sec_report(&symbol, cik, r).await?.is_some());
        }
        Ok(n)
    }

    /// Downloads one annual report as text, unless that year's is here already.
    pub(crate) async fn save_sec_report(&self, symbol: &str, cik: u64, r: &AnnualReport) -> Result<Option<i64>> {
        let Ok(end) = chrono::NaiveDate::parse_from_str(&r.year_end, "%Y-%m-%d") else { return Ok(None) };
        let year = accounts::year_label(end);
        if self.store().reports(symbol)?.iter().any(|x| x.file.ends_with(".txt") && x.year.as_deref() == Some(&year)) {
            return Ok(None);
        }
        let html = match sec_reports::fetch_report(&self.client, &self.sec_agent(), cik, r).await {
            Ok(h) => h,
            Err(e) if refused(&e) => bail!("{NEEDS_CONTACT}"),
            Err(e) if e.is_final() => return Ok(None),
            Err(e) => return Err(e.into()),
        };
        tokio::time::sleep(PAUSE).await;
        let pages = tokio::task::spawn_blocking(move || sec_reports::pages(&html)).await?;
        if pages.iter().map(|p| p.len()).sum::<usize>() < 20_000 {
            // Some annual reports only point at an attached document.
            return Ok(None);
        }
        let dir = self.home.join("data").join("reports").join(crate::reports::safe_name(symbol));
        std::fs::create_dir_all(&dir)?;
        let file = dir.join(format!("{year}-{}.txt", crate::reports::safe_name(&r.form)));
        std::fs::write(&file, pages.join("\n\u{c}\n"))?;
        let title = format!("{year} annual report ({}, filed {})", r.form, r.filed);
        let text = serde_json::to_string(&pages)?;
        let mut s = self.store();
        let id = s.add_report(symbol, &title, &file.to_string_lossy(), Utc::now().timestamp(), &text)?;
        s.set_report_year(id, &year)?;
        Ok(Some(id))
    }

    /// Has the local model read every annual report of these companies it has not read yet, the
    /// latest year of each company first. Runs until done or stopped.
    pub async fn deep_read(&self, symbols: &[String], progress: impl Fn(Progress) + Clone, say: impl Fn(String)) -> Result<usize> {
        if QUEUE.swap(true, Ordering::SeqCst) {
            bail!("reports are already being read");
        }
        struct Busy;
        impl Drop for Busy {
            fn drop(&mut self) {
                QUEUE.store(false, Ordering::SeqCst);
            }
        }
        let _busy = Busy;
        clear_stop();
        let mut todo: Vec<(usize, String, i64, String)> = Vec::new();
        for s in symbols {
            let s = crate::defaults::resolve(s);
            todo.extend(self.report_lines(&s).into_iter().filter(|r| r.year.is_some() && r.read_at.is_none()).enumerate().map(|(k, r)| (k, s.clone(), r.id, r.year.unwrap_or_default())));
        }
        // Every company's latest report before anyone's second latest.
        todo.sort_by_key(|t| t.0);
        let (of, mut n, mut bad) = (todo.len(), 0, 0);
        for (i, (_, symbol, id, year)) in todo.into_iter().enumerate() {
            if stopped() {
                break;
            }
            say(format!("Reading {symbol} {year}: report {} of {of}", i + 1));
            match self.read_report(id, progress.clone()).await {
                Ok(_) => n += 1,
                Err(_) if stopped() => break,
                Err(e) => {
                    bad += 1;
                    // Two in a row before anything worked: Ollama is off or has no model.
                    if n == 0 && bad >= 2 {
                        return Err(e);
                    }
                    say(format!("{symbol} {year} could not be read: {e}"));
                }
            }
        }
        Ok(n)
    }

    /// One company's line in a comparison, or `None` when it has no accounts here. `listed` has the
    /// names given with the related companies.
    fn deep_row(&self, symbol: &str, listed: &HashMap<&str, &str>) -> Option<DeepRow> {
        let (a, ..) = self.deep_accounts(symbol);
        if a.years.is_empty() {
            return None;
        }
        let reports = self.report_lines(symbol);
        let quote = self.store().quote(symbol).ok().flatten().and_then(|q| q.name).filter(|n| !n.is_empty());
        Some(DeepRow {
            name: quote.or_else(|| listed.get(symbol).map(|n| n.to_string())).unwrap_or_else(|| a.name.clone()),
            currency: a.currency.clone(),
            years: a.years.len(),
            stretch: accounts::stretch(&a, 10),
            revenue: (0..a.years.len()).map(|i| a.get("revenue", i)).collect(),
            reports: reports.iter().filter(|r| r.year.is_some()).count(),
            read: reports.iter().filter(|r| r.year.is_some() && r.read_at.is_some()).count(),
            symbol: symbol.into(),
            ..Default::default()
        })
    }

    /// A company and those related to it, or for one that is only here because it is related, the
    /// followed companies it belongs beside.
    fn deep_beside(&self, symbol: &str) -> Vec<DeepRow> {
        let followed = self.deep_followed();
        let mut ask = followed.clone();
        if !ask.iter().any(|s| s == symbol) {
            ask.push(symbol.into());
        }
        let related = self.related_to(&ask);
        let names = names_in(&related);
        let mut near: Vec<(String, String)> = related[symbol].iter().map(|r| (r.symbol.clone(), r.why.clone())).collect();
        for s in &followed {
            if s != symbol && !near.iter().any(|n| n.0 == *s) && related[s].iter().any(|r| r.symbol == symbol) {
                near.push((s.clone(), String::new()));
            }
        }
        let rows: Vec<DeepRow> = near
            .into_iter()
            .filter_map(|(s, why)| Some(DeepRow { followed: followed.contains(&s), why: Some(why).filter(|w| !w.is_empty()), ..self.deep_row(&s, &names)? }))
            .collect();
        match self.deep_row(symbol, &names) {
            Some(own) if !rows.is_empty() => std::iter::once(DeepRow { followed: followed.iter().any(|s| s == symbol), ..own }).chain(rows).collect(),
            _ => vec![],
        }
    }

    /// Every covered company's last ten years side by side.
    pub fn deep_list(&self) -> DeepList {
        let mut out = DeepList { waiting: self.deep_waiting(), reading: busy_reading(), ..Default::default() };
        let followed = self.deep_followed();
        let related = self.related_to(&followed);
        let names = names_in(&related);
        for symbol in self.deep_symbols() {
            match self.deep_row(&symbol, &names) {
                Some(row) => out.rows.push(DeepRow {
                    followed: followed.contains(&symbol),
                    related_to: followed.iter().filter(|f| **f != symbol && related[*f].iter().any(|r| r.symbol == symbol)).cloned().collect(),
                    ..row
                }),
                None if self.deep_saved(&symbol).1.is_some() => out.without.push(symbol),
                None => {}
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mm_core::accounts::Extra;

    #[test]
    fn only_plain_symbols_name_a_file() {
        assert_eq!(history_name("ZZQ.NZ").as_deref(), Some("ZZQ.NZ.json"));
        assert_eq!(history_name("BRK-B").as_deref(), Some("BRK-B.json"));
        for bad in ["", "../x", "a/b", "C:x", "a\\b"] {
            assert_eq!(history_name(bad), None, "{bad}");
        }
    }

    fn made(from: i32, n: usize, revenue: f64) -> Accounts {
        Accounts {
            currency: "NZD".into(),
            years: (0..n).map(|i| Year { label: format!("FY{}", from + i as i32), end: format!("{}-03-31", from + i as i32), ..Default::default() }).collect(),
            lines: [("revenue".to_string(), (0..n).map(|i| Some(revenue + i as f64)).collect())].into(),
            ..Default::default()
        }
    }

    #[test]
    fn a_file_comes_first_and_the_rest_fills_in() {
        let dir = std::env::temp_dir().join(format!("mm-deep-{}", std::process::id()));
        let svc = Service::open(&dir).unwrap();
        std::fs::create_dir_all(dir.join("data/history")).unwrap();
        let mut file = made(2028, 2, 10.0);
        file.extras.push(Extra { label: "Widgets made".into(), unit: accounts::Unit::Count, about: None, values: vec![Some(1.0), Some(2.0)] });
        std::fs::write(dir.join("data/history/ZZQ.NZ.json"), serde_json::to_string(&file).unwrap()).unwrap();
        let saved = Saved { accounts: made(2029, 3, 100.0), ..Default::default() };
        svc.store().put_blob("deep:ZZQ.NZ", 5, &serde_json::to_string(&saved).unwrap()).unwrap();
        let (a, _, at, problem) = svc.deep_accounts("ZZQ.NZ");
        assert_eq!((at, problem), (Some(5), None));
        assert_eq!(a.lines["revenue"], [Some(10.0), Some(11.0), Some(101.0), Some(102.0)]);
        assert_eq!(a.extras[0].values, [Some(1.0), Some(2.0), None, None]);
        // A file with a line too short says so, and the downloaded figures show.
        file.lines.insert("tax".into(), vec![None]);
        std::fs::write(dir.join("data/history/ZZQ.NZ.json"), serde_json::to_string(&file).unwrap()).unwrap();
        let (a, _, _, problem) = svc.deep_accounts("ZZQ.NZ");
        assert_eq!(a.years.len(), 3);
        assert!(problem.unwrap().contains("ZZQ.NZ.json is not laid out right"));
        let _ = std::fs::remove_dir_all(dir);
    }
}

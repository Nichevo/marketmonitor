//! New annual reports, taken in by themselves as they come out.
//!
//! For companies that file with the SEC the figures already arrive with the weekly refresh; here
//! the new report's text and its sales by division are fetched too. For the others the report is
//! looked for on the exchange's list (or where the company's file says), and the new year's
//! figures are read by lining it up with last year's.
//!
//! Nothing held is ever replaced. The company's own file (`data/history/ZZQ.NZ.json`) is only
//! read; what is found goes into `data/history/added/ZZQ.NZ.json`, which only gains figures, and a
//! dated copy of that is kept before each change.

use crate::deep::history_name;
use crate::reports::{pdf_pages, safe_name};
use crate::sync::Service;
use anyhow::{anyhow, bail, Result};
use chrono::{Datelike, Days, NaiveDate, Utc};
use mm_core::accounts::{self, Accounts};
use mm_core::newyear::{self, Added, ReadFrom};
use mm_sources::newreports::{self as web, Filing};
use mm_sources::sec_reports;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::PathBuf;

const DAY: i64 = 86_400;
/// Reports come out within about eight months of the year's end.
const WINDOW: u64 = 240;
/// Companies looked up on one pass.
const PER_PASS: usize = 6;
/// Tries at reading a report before giving up on it.
const TRIES: u32 = 3;
/// Years to go back to from older reports.
const GO_BACK: usize = 10;

/// What is known about a company's new reports.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct Seen {
    /// Announcements already dealt with.
    #[serde(default)]
    ids: Vec<String>,
    /// The best report taken for each year (2 the annual report, 1 the results).
    #[serde(default)]
    best: HashMap<String, u8>,
    /// A report that is out but could not be used.
    #[serde(default)]
    problem: Option<String>,
}

/// A year the app added, for the page.
#[derive(Debug, Clone, Default, Serialize)]
pub struct AddedInfo {
    pub year: String,
    pub figures: usize,
    pub reports: Vec<ReadFrom>,
}

/// A year on, keeping to the month's last day.
fn next_end(end: NaiveDate) -> NaiveDate {
    let last = (end + Days::new(1)).day() == 1;
    let y = end.year() + 1;
    if last {
        let (yy, mm) = if end.month() == 12 { (y + 1, 1) } else { (y, end.month() + 1) };
        NaiveDate::from_ymd_opt(yy, mm, 1).unwrap() - Days::new(1)
    } else {
        NaiveDate::from_ymd_opt(y, end.month(), end.day()).unwrap_or(end + Days::new(365))
    }
}

/// A year back, keeping to the month's last day.
fn end_before(end: NaiveDate) -> NaiveDate {
    let y = end.year() - 1;
    if (end + Days::new(1)).day() == 1 {
        let (yy, mm) = if end.month() == 12 { (y + 1, 1) } else { (y, end.month() + 1) };
        NaiveDate::from_ymd_opt(yy, mm, 1).unwrap() - Days::new(1)
    } else {
        NaiveDate::from_ymd_opt(y, end.month(), end.day()).unwrap_or(end - Days::new(365))
    }
}

/// Without the first years that have hardly any figures (Yahoo's oldest often has two or three):
/// there is too little in them to line an older report up with.
fn without_thin_start(a: Accounts) -> Accounts {
    let count = |i: usize| a.lines.values().filter(|v| v[i].is_some()).count();
    let thin = (0..a.years.len()).take_while(|i| count(*i) < 5 || a.get("revenue", *i).is_none()).count();
    a.after_first(thin)
}

/// The years whose reports might be out and are not held, oldest first. A year already held
/// counts while a fuller report of it could still come (`open`).
fn years_to_find(last: NaiveDate, open: bool, today: NaiveDate) -> Vec<NaiveDate> {
    let mut out = Vec::new();
    if open && today <= last + Days::new(WINDOW) {
        out.push(last);
    }
    let mut e = next_end(last);
    while e < today && out.len() < 3 {
        out.push(e);
        e = next_end(e);
    }
    out
}

impl Service {
    fn added_path(&self, symbol: &str) -> Option<PathBuf> {
        Some(self.home.join("data").join("history").join("added").join(history_name(symbol)?))
    }

    /// The years the app has added for a company. An unreadable file is an error, so that it is
    /// never written over.
    pub(crate) fn added(&self, symbol: &str) -> Result<Added> {
        let Some(path) = self.added_path(symbol) else { return Ok(Added::default()) };
        match std::fs::read_to_string(&path) {
            Ok(t) => serde_json::from_str(&t).map_err(|e| anyhow!("added/{symbol}.json can't be read: {e}")),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Added::default()),
            Err(e) => bail!("added/{symbol}.json can't be read: {e}"),
        }
    }

    fn save_added(&self, symbol: &str, added: &Added) -> Result<()> {
        let path = self.added_path(symbol).ok_or_else(|| anyhow!("{symbol} can't name a file"))?;
        let dir = path.parent().ok_or_else(|| anyhow!("no folder"))?;
        let copies = dir.join("backup");
        std::fs::create_dir_all(&copies)?;
        if path.exists() {
            std::fs::copy(&path, copies.join(format!("{symbol}-{}.json", Utc::now().format("%Y-%m-%d-%H%M%S"))))?;
        }
        // Written beside it and then moved, so a crash can't leave half a file.
        let part = path.with_extension("part");
        std::fs::write(&part, serde_json::to_string_pretty(added)?)?;
        std::fs::rename(&part, &path)?;
        Ok(())
    }

    fn seen(&self, symbol: &str) -> (Seen, i64) {
        match self.store().blob(&format!("newreports:{symbol}")).ok().flatten() {
            Some((at, j)) => (serde_json::from_str(&j).unwrap_or_default(), at),
            None => (Seen::default(), 0),
        }
    }

    fn save_seen(&self, symbol: &str, seen: &Seen) -> Result<()> {
        self.store().put_blob(&format!("newreports:{symbol}"), Utc::now().timestamp(), &serde_json::to_string(seen)?)?;
        Ok(())
    }

    pub(crate) fn added_info(&self, symbol: &str) -> (Vec<AddedInfo>, Option<String>) {
        let years = self.added(symbol).unwrap_or_default().years.into_iter().map(|y| AddedInfo { figures: y.count(), year: y.label, reports: y.reports }).collect();
        (years, self.seen(symbol).0.problem)
    }

    /// Looks for new annual reports of the watched companies that are due a look: daily for one
    /// whose report could be out, otherwise weekly. Returns the companies that got one.
    pub async fn sync_new_reports(&self, say: impl Fn(String)) -> Vec<String> {
        let today = Utc::now().date_naive();
        let now = Utc::now().timestamp();
        let mut due: Vec<(i64, String)> = Vec::new();
        for s in self.deep_symbols() {
            let (_, at) = self.seen(&s);
            let sec = self.cik(&s).is_some();
            if sec && !self.has_sec_contact() {
                continue;
            }
            let wait = if !sec && self.waiting_for_report(&s, today) { DAY } else { 7 * DAY };
            if now - at >= wait {
                due.push((at, s));
            }
        }
        due.sort();
        let mut out = Vec::new();
        for (_, s) in due.into_iter().take(PER_PASS) {
            let got = if self.cik(&s).is_some() { self.new_sec_report(&s, today).await } else { self.new_report(&s, today, &say).await };
            match got {
                Ok(true) => out.push(s),
                Ok(false) => {}
                Err(e) => say(format!("{s}: could not look for a new report ({e})")),
            }
            tokio::time::sleep(std::time::Duration::from_secs(2)).await;
        }
        out
    }

    /// The accounts a new year is added to, and whether they are the company's own file.
    fn base_accounts(&self, symbol: &str) -> Result<(Accounts, bool, Added)> {
        let added = self.added(symbol)?;
        let (saved, _) = self.deep_saved(symbol);
        Ok(match self.history_file(symbol)? {
            Some(mut a) => {
                added.put_into(&mut a, Some(&saved.accounts));
                (a, true, added)
            }
            None => {
                let mut a = saved.accounts.clone();
                if !a.years.is_empty() {
                    added.put_into(&mut a, Some(&saved.accounts));
                }
                (a, false, added)
            }
        })
    }

    fn waiting_for_report(&self, symbol: &str, today: NaiveDate) -> bool {
        let Ok((a, own, added)) = self.base_accounts(symbol) else { return false };
        let Some(last) = a.years.last().and_then(|y| y.end.parse().ok()) else { return false };
        let open = !own || added.years.iter().any(|y| y.label == a.years.last().unwrap().label);
        let (seen, _) = self.seen(symbol);
        years_to_find(last, open, today).iter().any(|e| today <= *e + Days::new(WINDOW) && seen.best.get(&accounts::year_label(*e)) != Some(&2))
    }

    async fn new_report(&self, symbol: &str, today: NaiveDate, say: &impl Fn(String)) -> Result<bool> {
        let (mut seen, _) = self.seen(symbol);
        let (a, own, _) = self.base_accounts(symbol)?;
        let place = a.reports.clone();
        let code = web::asx_code(symbol);
        let last = a.years.last().and_then(|y| y.end.parse::<NaiveDate>().ok());
        let (Some(last), true) = (last, place.is_some() || code.is_some()) else {
            self.save_seen(symbol, &seen)?;
            return Ok(false);
        };
        let name = self.deep_name(symbol, &a);
        let mut got = false;
        for end in years_to_find(last, true, today) {
            let label = accounts::year_label(end);
            // A year typed in by hand from its report needs nothing more.
            let by_hand = own && self.history_file(symbol)?.is_some_and(|f| f.years.iter().any(|y| y.label == label));
            let best = seen.best.get(&label).copied().unwrap_or(0);
            if by_hand || best >= 2 {
                continue;
            }
            let year = label.trim_start_matches("FY").parse::<i32>().unwrap_or(end.year());
            let found = match &place {
                Some(p) => web::fetch_place(&self.client, p, year).await?.map(|(url, file)| (Filing { id: url.clone(), date: None, title: format!("{label} annual report"), pages: 0, url }, file, 2)),
                None => {
                    let mut list = Vec::new();
                    for y in end.year()..=(end + Days::new(WINDOW)).year().min(today.year()) {
                        let (theirs, v) = web::fetch_asx(&self.client, code.as_deref().unwrap_or(""), y).await?;
                        if web::same_company(&name, &theirs) {
                            list.extend(v);
                        }
                    }
                    list.retain(|f| f.date.is_some_and(|d| d > end && d <= end + Days::new(WINDOW)) && web::rank(f) > best && !seen.ids.contains(&f.id));
                    list.sort_by_key(|f| std::cmp::Reverse((web::rank(f), f.pages)));
                    match list.into_iter().next() {
                        Some(mut f) => {
                            say(format!("{symbol}: downloading {}", f.title));
                            let rank = web::rank(&f);
                            let (file, url) = web::fetch_asx_pdf(&self.client, &f).await?;
                            f.url = url;
                            Some((f, file, rank))
                        }
                        None => None,
                    }
                }
            };
            let Some((filing, file, rank)) = found else { continue };
            if seen.ids.contains(&filing.id) {
                continue;
            }
            seen.ids.push(filing.id.clone());
            seen.problem = None;
            match self.take_report(symbol, end, &label, &filing, file).await {
                Ok(n) => {
                    seen.best.insert(label.clone(), rank);
                    got = true;
                    say(match n {
                        Some(n) => format!("{symbol}: {label} added from its report, {n} figures"),
                        None => format!("{symbol}: {label} report downloaded"),
                    });
                }
                Err(e) => {
                    let why = format!("{} is out, but {e}. It is at {}", filing.title, filing.url);
                    say(format!("{symbol}: {why}"));
                    seen.problem = Some(why);
                }
            }
            // Saved as it goes: a later failure must not make it all start again.
            self.save_seen(symbol, &seen)?;
        }
        self.save_seen(symbol, &seen)?;
        Ok(got)
    }

    /// Keeps a report, and adds the year's figures when the company has a file of its own.
    /// Returns how many figures there are, or `None` when there is no such file.
    async fn take_report(&self, symbol: &str, end: NaiveDate, label: &str, filing: &Filing, file: Vec<u8>) -> Result<Option<usize>> {
        let pdf = file.starts_with(b"%PDF");
        let (pages, file) = tokio::task::spawn_blocking(move || -> Result<_> {
            let pages = if pdf { pdf_pages(&file)? } else { sec_reports::pages(&String::from_utf8_lossy(&file)) };
            Ok((pages, file))
        })
        .await??;
        if pages.iter().map(|p| p.len()).sum::<usize>() < 1_000 {
            bail!("it has no text to read");
        }
        let (id, pages) = self.keep_report(symbol, label, filing, file, pages, pdf)?;
        // The graphics card is for the companies followed; the others can be read on request.
        if self.deep_followed().iter().any(|s| s == symbol) {
            self.queue_reading(id)?;
        }
        self.add_year(symbol, end, label, ReadFrom { title: filing.title.clone(), url: Some(filing.url.clone()), read_on: Utc::now().format("%Y-%m-%d").to_string() }, pages).await
    }

    /// Saves a report's file and text. Returns its number, and the pages.
    fn keep_report(&self, symbol: &str, label: &str, filing: &Filing, file: Vec<u8>, pages: Vec<String>, pdf: bool) -> Result<(i64, Vec<String>)> {
        let dir = self.home.join("data").join("reports").join(safe_name(symbol));
        std::fs::create_dir_all(&dir)?;
        let now = Utc::now().timestamp();
        let path = dir.join(format!("{label}-{now}.{}", if pdf { "pdf" } else { "html" }));
        std::fs::write(&path, &file)?;
        let title = if filing.title.starts_with(label) { filing.title.clone() } else { format!("{label}: {}", filing.title) };
        let text = serde_json::to_string(&pages)?;
        let mut s = self.store();
        let id = s.add_report(symbol, &title, &path.to_string_lossy(), now, &text)?;
        s.set_report_year(id, label)?;
        Ok((id, pages))
    }

    /// A New Zealand or Australian company with only a few years here: goes back through its older
    /// reports, each of which prints the year before beside its own. One company on each call, and
    /// each company once. Returns the company that gained years.
    pub async fn sync_older_years(&self, say: impl Fn(String)) -> Option<String> {
        let symbol = self.deep_symbols().into_iter().find(|s| {
            (s.ends_with(".NZ") || s.ends_with(".AX")) && self.deep_saved(s).1.is_some() && matches!(self.history_file(s), Ok(None)) && self.store().blob(&format!("olderyears:{s}")).ok().flatten().is_none_or(|(at, j)| j != "done" && Utc::now().timestamp() - at >= DAY)
        })?;
        let r = self.older_years(&symbol, &say).await;
        // No connection is worth another day's try; anything else was all there is.
        let state = if r.is_ok() { "done" } else { "again" };
        let _ = self.store().put_blob(&format!("olderyears:{symbol}"), Utc::now().timestamp(), state);
        match r {
            Ok(n) => (n > 0).then_some(symbol),
            Err(e) => {
                say(format!("{symbol}: older years could not be fetched ({e})"));
                None
            }
        }
    }

    async fn older_years(&self, symbol: &str, say: &impl Fn(String)) -> Result<usize> {
        let code = web::asx_code(symbol).unwrap_or_default();
        let mut n = 0;
        let mut tried: Vec<String> = Vec::new();
        loop {
            let (a, _, mut added) = self.base_accounts(symbol)?;
            let a = without_thin_start(a);
            let Some(first) = a.years.first().cloned() else { break };
            if a.years.len() >= GO_BACK || tried.contains(&first.label) {
                break;
            }
            tried.push(first.label.clone());
            let end: NaiveDate = first.end.parse()?;
            let name = self.deep_name(symbol, &a);
            let mut list = Vec::new();
            for y in end.year()..=(end + Days::new(WINDOW)).year() {
                let (theirs, v) = web::fetch_asx(&self.client, &code, y).await?;
                if web::same_company(&name, &theirs) {
                    list.extend(v);
                }
            }
            list.retain(|f| f.date.is_some_and(|d| d > end && d <= end + Days::new(WINDOW)) && web::rank(f) > 0);
            list.sort_by_key(|f| std::cmp::Reverse((web::rank(f), f.pages)));
            let before = end_before(end);
            let label = accounts::year_label(before);
            let year = first.label.trim_start_matches("FY").parse::<i32>()?;
            let mut found = false;
            for mut f in list.into_iter().take(3) {
                say(format!("{symbol}: reading {label} from {}", f.title));
                tokio::time::sleep(std::time::Duration::from_secs(4)).await;
                let (file, url) = web::fetch_asx_pdf(&self.client, &f).await?;
                f.url = url;
                let read = tokio::task::spawn_blocking(move || pdf_pages(&file).map(|p| (p, file))).await?;
                let Ok((pages, file)) = read else { continue };
                let from = ReadFrom { title: format!("{}: {}", first.label, f.title), url: Some(f.url.clone()), read_on: Utc::now().format("%Y-%m-%d").to_string() };
                let (base, name, last) = (a.clone(), label.clone(), before.to_string());
                let text = pages.clone();
                let new = tokio::task::spawn_blocking(move || newyear::read_back(&base, &text, year).named(&base, &name, &last, from)).await?;
                if !new.worth_keeping() {
                    continue;
                }
                self.keep_report(symbol, &first.label, &f, file, pages, true)?;
                added.symbol = symbol.into();
                added.take(new);
                self.save_added(symbol, &added)?;
                found = true;
                n += 1;
                break;
            }
            if !found {
                break;
            }
        }
        Ok(n)
    }

    /// Reads a year's figures from a report's pages into the company's added years.
    async fn add_year(&self, symbol: &str, end: NaiveDate, label: &str, from: ReadFrom, pages: Vec<String>) -> Result<Option<usize>> {
        let (a, own, mut added) = self.base_accounts(symbol)?;
        if !own {
            return Ok(None);
        }
        let end = end.to_string();
        let base = a.before(&end);
        let year = label.trim_start_matches("FY").parse::<i32>()?;
        let name = label.to_string();
        let new = tokio::task::spawn_blocking(move || newyear::read(&base, &pages, year).named(&base, &name, &end, from)).await?;
        let held = added.years.iter().any(|y| y.label == new.label);
        if !held && !new.worth_keeping() {
            bail!("too few of its figures could be matched to last year's to trust them");
        }
        added.symbol = symbol.into();
        added.take(new);
        self.save_added(symbol, &added)?;
        Ok(added.years.iter().find(|y| y.label == label).map(|y| y.count()))
    }

    /// The newest report of a company that files with the SEC, once it is filed.
    async fn new_sec_report(&self, symbol: &str, today: NaiveDate) -> Result<bool> {
        let (mut seen, _) = self.seen(symbol);
        let (cik, list) = match self.annual_list(symbol).await {
            Ok(x) => x,
            Err(e) => {
                self.save_seen(symbol, &seen)?;
                return Err(e);
            }
        };
        let Some(newest) = list.first() else { return Ok(false) };
        let mut got = false;
        if !seen.ids.contains(&newest.accession) {
            if let Some(id) = self.save_sec_report(symbol, cik, newest).await? {
                got = true;
                // Only a report that has just come out, of a company followed, is read unasked.
                if self.deep_followed().iter().any(|s| s == symbol) && newest.filed.parse::<NaiveDate>().is_ok_and(|d| today <= d + Days::new(120)) {
                    self.queue_reading(id)?;
                }
            }
            seen.ids.push(newest.accession.clone());
            // Its figures and its sales by division, without waiting for their turn.
            got |= self.sync_deep_one(symbol, true).await?;
            got |= self.fetch_parts(symbol, cik, &list).await?;
        }
        self.save_seen(symbol, &seen)?;
        Ok(got)
    }

    fn reading_queue(&self) -> Vec<(i64, u32)> {
        self.store().blob("newreports-to-read").ok().flatten().and_then(|(_, j)| serde_json::from_str(&j).ok()).unwrap_or_default()
    }

    fn save_queue(&self, q: &[(i64, u32)]) -> Result<()> {
        self.store().put_blob("newreports-to-read", Utc::now().timestamp(), &serde_json::to_string(q)?)?;
        Ok(())
    }

    fn queue_reading(&self, id: i64) -> Result<()> {
        let mut q = self.reading_queue();
        q.push((id, 0));
        self.save_queue(&q)
    }

    /// Has the local model read the reports that came in by themselves, unless that is switched
    /// off. With no model running they wait for the next time.
    pub async fn read_new_reports(&self, progress: impl Fn(crate::reports::Progress) + Clone) -> usize {
        if self.store().setting("deep_auto_read").ok().flatten().as_deref() == Some("0") || self.reading_queue().is_empty() || !self.model_ready().await {
            return 0;
        }
        let mut n = 0;
        for (id, tries) in self.reading_queue() {
            let wanted = self.store().report(id).ok().flatten().is_some_and(|r| r.read_at.is_none());
            if wanted && crate::deep::busy_reading() {
                break;
            }
            crate::reports::clear_stop();
            let done = !wanted || self.read_report(id, progress.clone()).await.is_ok();
            n += usize::from(wanted && done);
            let stop = crate::reports::stopped();
            // Read again: another report may have joined the queue meanwhile.
            let mut q = self.reading_queue();
            q.retain(|x| x.0 != id);
            if !done && !stop && tries + 1 < TRIES {
                q.push((id, tries + 1));
            }
            let _ = self.save_queue(&q);
            if stop {
                break;
            }
        }
        n
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mm_core::accounts::{Extra, Part, Split, Unit, Year};

    fn day(s: &str) -> NaiveDate {
        s.parse().unwrap()
    }

    #[test]
    fn years_end_on_the_months_last_day() {
        assert_eq!(next_end(day("2031-02-28")), day("2032-02-29"));
        assert_eq!(next_end(day("2032-02-29")), day("2033-02-28"));
        assert_eq!(next_end(day("2031-12-31")), day("2032-12-31"));
        assert_eq!(next_end(day("2031-06-28")), day("2032-06-28"));
    }

    #[test]
    fn a_year_back_ends_on_the_months_last_day() {
        for (end, before) in [("2032-02-29", "2031-02-28"), ("2033-02-28", "2032-02-29"), ("2032-12-31", "2031-12-31"), ("2032-06-28", "2031-06-28")] {
            assert_eq!(end_before(day(end)), day(before));
        }
    }

    #[test]
    fn years_with_hardly_a_figure_are_not_built_on() {
        let mut a = company();
        assert_eq!(without_thin_start(a.clone()).years.len(), 0);
        a.lines.insert("tax".into(), vec![None, Some(9.0e6)]);
        let b = without_thin_start(a);
        assert_eq!((b.years.len(), b.years[0].label.as_str(), b.get("tax", 0)), (1, "FY2031", Some(9.0e6)));
    }

    #[test]
    fn looks_for_years_that_have_ended() {
        let last = day("2031-03-31");
        assert!(years_to_find(last, false, day("2032-03-31")).is_empty());
        assert_eq!(years_to_find(last, false, day("2032-05-26")), [day("2032-03-31")]);
        // A held year stays open for its fuller report for a while.
        assert_eq!(years_to_find(last, true, day("2031-06-30")), [last]);
        assert_eq!(years_to_find(last, true, day("2033-05-01")), [day("2032-03-31"), day("2033-03-31")]);
    }

    fn company() -> Accounts {
        let two = |a: f64, b: f64| vec![Some(a), Some(b)];
        Accounts {
            symbol: "ZZQ.NZ".into(),
            name: "Widgets Limited".into(),
            currency: "NZD".into(),
            years: [2030, 2031].map(|y| Year { label: format!("FY{y}"), end: format!("{y}-03-31"), source: "Annual report".into(), url: None }).into(),
            lines: [("revenue".to_string(), two(201.4e6, 251.7e6)), ("net_profit".to_string(), two(20.3e6, 31.2e6)), ("total_assets".to_string(), two(401.1e6, 455.5e6)), ("equity".to_string(), two(300.2e6, 322.9e6))].into(),
            extras: vec![Extra { label: "Widgets made".into(), unit: Unit::Count, about: None, values: two(81_250.0, 90_410.0) }],
            splits: vec![Split { title: "Sales by product".into(), unit: None, parts: vec![Part { name: "Blue widgets".into(), values: two(120.0e6, 150.9e6) }, Part { name: "Other".into(), values: two(81.4e6, 100.8e6) }] }],
            ..Default::default()
        }
    }

    fn report() -> Vec<String> {
        vec![
            "Income statement\n2032 2031\nBlue widgets 171.3 150.9\nOther 110.9 100.8\nTotal revenue 282.2 251.7\nProfit after tax 40.6 31.2".into(),
            "Balance sheet\n2032 2031\nTotal assets 501.6 455.5\nTotal equity 350.4 322.9\nWidgets made 97,330 90,410".into(),
        ]
    }

    #[tokio::test]
    async fn a_new_year_is_added_and_nothing_old_changes() {
        let dir = std::env::temp_dir().join(format!("mm-newrep-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let svc = Service::open(&dir).unwrap();
        let own = dir.join("data/history/ZZQ.NZ.json");
        std::fs::create_dir_all(own.parent().unwrap()).unwrap();
        let before = serde_json::to_string(&company()).unwrap();
        std::fs::write(&own, &before).unwrap();
        let from = |t: &str| ReadFrom { title: t.into(), url: None, read_on: "2032-05-26".into() };
        let n = svc.add_year("ZZQ.NZ", day("2032-03-31"), "FY2032", from("Results"), report()).await.unwrap();
        assert_eq!(n, Some(7));
        let (a, own_file, _) = svc.base_accounts("ZZQ.NZ").unwrap();
        assert!(own_file);
        assert_eq!(a.before("2032-03-31"), company());
        assert_eq!((a.get("revenue", 2), a.get("net_profit", 2)), (Some(282.2e6), Some(40.6e6)));
        assert_eq!(a.extras[0].values[2], Some(97_330.0));
        assert_eq!(a.splits[0].parts.iter().map(|p| p.values[2]).collect::<Vec<_>>(), [Some(171.3e6), Some(110.9e6)]);
        assert_eq!(a.years[2].source, "Results");
        // A second report of the same year only fills gaps, and the file before it is kept.
        let mut second = report();
        second[0] = second[0].replace("282.2", "299.9");
        svc.add_year("ZZQ.NZ", day("2032-03-31"), "FY2032", from("Annual report"), second).await.unwrap();
        assert_eq!(svc.base_accounts("ZZQ.NZ").unwrap().0.get("revenue", 2), Some(282.2e6));
        assert_eq!(std::fs::read_dir(dir.join("data/history/added/backup")).unwrap().count(), 1);
        assert_eq!(std::fs::read_to_string(&own).unwrap(), before);
        // A year put into the company's own file by hand wins over the added one.
        let mut later = svc.base_accounts("ZZQ.NZ").unwrap().0;
        later.lines.get_mut("revenue").unwrap()[2] = Some(283.0e6);
        std::fs::write(&own, serde_json::to_string(&later).unwrap()).unwrap();
        assert_eq!(svc.base_accounts("ZZQ.NZ").unwrap().0.get("revenue", 2), Some(283.0e6));
        // A damaged file is reported, not written over.
        std::fs::write(dir.join("data/history/added/ZZQ.NZ.json"), "{half").unwrap();
        assert!(svc.add_year("ZZQ.NZ", day("2033-03-31"), "FY2033", from("Results"), report()).await.is_err());
        assert_eq!(std::fs::read_to_string(dir.join("data/history/added/ZZQ.NZ.json")).unwrap(), "{half");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn a_report_that_does_not_match_adds_nothing() {
        let dir = std::env::temp_dir().join(format!("mm-newrep2-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let svc = Service::open(&dir).unwrap();
        std::fs::create_dir_all(dir.join("data/history")).unwrap();
        std::fs::write(dir.join("data/history/ZZQ.NZ.json"), serde_json::to_string(&company()).unwrap()).unwrap();
        let from = ReadFrom { title: "Results".into(), url: None, read_on: "2032-05-26".into() };
        let pages = vec!["2032 2031\nAnother company's revenue 77.7 66.6".to_string()];
        assert!(svc.add_year("ZZQ.NZ", day("2032-03-31"), "FY2032", from, pages).await.is_err());
        assert!(!dir.join("data/history/added").exists());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn older_years_join_a_company_without_a_file() {
        let dir = std::env::temp_dir().join(format!("mm-newrep3-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let svc = Service::open(&dir).unwrap();
        let saved = serde_json::json!({ "accounts": company(), "sec": false, "note": null });
        svc.store().put_blob("deep:ZZQ.NZ", 5, &saved.to_string()).unwrap();
        let pages = ["2030 2029\nTotal revenue 201.4 188.8\nProfit after tax 20.3 17.9\nTotal assets 401.1 377.4\nTotal equity 300.2 281.6".to_string()];
        let from = ReadFrom { title: "FY2030: Annual report".into(), url: None, read_on: "2032-05-26".into() };
        let mut added = svc.added("ZZQ.NZ").unwrap();
        added.symbol = "ZZQ.NZ".into();
        added.take(newyear::read_back(&company(), &pages, 2030).named(&company(), "FY2029", "2029-03-31", from));
        svc.save_added("ZZQ.NZ", &added).unwrap();
        let (a, own, _) = svc.base_accounts("ZZQ.NZ").unwrap();
        assert!(!own);
        assert_eq!(a.years.iter().map(|y| y.label.as_str()).collect::<Vec<_>>(), ["FY2029", "FY2030", "FY2031"]);
        assert_eq!(a.lines["revenue"], [Some(188.8e6), Some(201.4e6), Some(251.7e6)]);
        let _ = std::fs::remove_dir_all(dir);
    }
}

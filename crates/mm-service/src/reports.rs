//! The report reader: a company's annual, half-year or quarterly report (a PDF) is read by the
//! local model on this PC (Ollama). Nothing leaves the PC. The model reads the report in pieces
//! and notes the facts with their pages, then writes a summary: results against the period
//! before, outlook, dividends, debt, risks, and what changed since the last report read. Every
//! figure is then checked against the page it cites. Questions are answered from the pages that
//! match best.
//!
//! While it reads, Newsdesk is asked to keep off the graphics card (its `gpu-pause.json`).

use crate::sync::Service;
use anyhow::{anyhow, bail, Result};
use chrono::Utc;
use mm_core::report::{self, Summary};
use mm_sources::ollama;
use mm_store::ReportRow;
use serde::Serialize;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

/// One report is read at a time.
static READING: AtomicBool = AtomicBool::new(false);
/// Set to stop the report being read, and any waiting, at the next step.
static STOP: AtomicBool = AtomicBool::new(false);

/// Asks the reader to stop after the part it is on.
pub fn stop_reading() {
    STOP.store(true, Ordering::SeqCst);
}

pub(crate) fn clear_stop() {
    STOP.store(false, Ordering::SeqCst);
}

pub(crate) fn stopped() -> bool {
    STOP.load(Ordering::SeqCst)
}

pub(crate) fn is_reading() -> bool {
    READING.load(Ordering::SeqCst)
}

const CHUNK_CHARS: usize = 14_000;
const MAX_BYTES: u64 = 120 * 1024 * 1024;

const SYSTEM: &str = "You read company reports for a private investor. Use only the report text you are given. \
Pages are marked [p.N]; every fact must give the page it is on. Copy figures exactly as printed, with their units. \
Write short, plain sentences. Answer with JSON only.";

#[derive(Debug, Clone, Serialize)]
pub struct ReportDetail {
    pub row: ReportRow,
    pub summary: Option<Summary>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Progress {
    pub id: i64,
    pub step: usize,
    pub of: usize,
    pub note: String,
    pub done: bool,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Answer {
    pub answer: String,
    pub pages: Vec<usize>,
    /// The pages the answer was drawn from.
    pub looked_at: Vec<usize>,
}

/// "FY2031_annual-report.pdf" -> "FY2031 annual report".
pub fn title_from_file(path: &Path) -> String {
    let stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or("Report");
    let t: String = stem.chars().map(|c| if c == '_' || c == '-' { ' ' } else { c }).collect();
    let t = t.split_whitespace().collect::<Vec<_>>().join(" ");
    if t.is_empty() { "Report".into() } else { t.chars().take(80).collect() }
}

pub(crate) fn safe_name(s: &str) -> String {
    s.chars().map(|c| if c.is_ascii_alphanumeric() || c == '.' || c == '-' { c } else { '_' }).take(60).collect()
}

/// Reads a PDF's text page by page. Fails for scanned reports with no text.
pub fn pdf_pages(bytes: &[u8]) -> Result<Vec<String>> {
    if !bytes.starts_with(b"%PDF") {
        bail!("that file is not a PDF");
    }
    let raw = std::panic::catch_unwind(|| pdf_extract::extract_text_from_mem_by_pages(bytes))
        .map_err(|_| anyhow!("could not read this PDF's text"))?
        .map_err(|e| anyhow!("could not read this PDF's text: {e}"))?;
    let pages: Vec<String> = raw.iter().map(|p| report::clean_page(p)).collect();
    let chars: usize = pages.iter().map(|p| p.len()).sum();
    if chars < 300 {
        bail!("this PDF has no text to read (probably scanned pages)");
    }
    Ok(pages)
}

fn facts_schema() -> Value {
    json!({"type":"object","properties":{"facts":{"type":"array","items":{"type":"object","properties":{
        "topic":{"type":"string","enum":["period","results","outlook","dividend","debt","risk","change","other"]},
        "text":{"type":"string"},"page":{"type":"integer"}},"required":["topic","text","page"]}}},"required":["facts"]})
}

fn point_list() -> Value {
    json!({"type":"array","items":{"type":"object","properties":{"text":{"type":"string"},"page":{"type":"integer"}},"required":["text","page"]}})
}

fn summary_schema() -> Value {
    json!({"type":"object","properties":{
        "period":{"type":"string"},"headline":{"type":"string"},
        "figures":{"type":"array","items":{"type":"object","properties":{"measure":{"type":"string"},"this":{"type":"string"},"last":{"type":"string"},"change":{"type":"string"},"page":{"type":"integer"}},"required":["measure","this","page"]}},
        "outlook":point_list(),"dividends":point_list(),"debt":point_list(),"risks":point_list(),"changes":point_list(),"tone":{"type":"string"}},
        "required":["period","headline","figures","outlook","dividends","debt","risks","changes","tone"]})
}

fn map_prompt(company: &str, chunk: &report::Chunk, of: usize, n: usize) -> String {
    format!(
        "Company: {company}. Part {n} of {of} of a company report (pages {}-{}).\n\n{}\n\n\
List the facts in this part that matter to a shareholder: the period the report covers; results for this period and the period before \
(revenue, profit, earnings per share, margins, cash flow, dividends, cash, debt); guidance and outlook; dividend decisions; debt and funding; \
risks; changes in strategy, management, segments or customers; one-off items. Skip boilerplate. At most 25 facts. \
Answer as {{\"facts\":[{{\"topic\":\"results\",\"text\":\"...\",\"page\":N}}]}}.",
        chunk.first, chunk.last, chunk.text
    )
}

fn reduce_prompt(company: &str, title: &str, facts: &[Value], previous: Option<&Summary>) -> String {
    let lines: Vec<String> = facts.iter().map(|f| format!("- [{}] {} (p.{})", f["topic"].as_str().unwrap_or(""), f["text"].as_str().unwrap_or(""), f["page"])).collect();
    let prev = match previous {
        Some(p) => format!(
            "\n\nThe previous report read for this company ({}) said: {}\nIts figures: {}\nUse it for \"changes\": what is new, better, worse or no longer mentioned.",
            p.period,
            p.headline,
            p.figures.iter().map(|f| format!("{} {}", f.measure, f.this)).collect::<Vec<_>>().join("; ")
        ),
        None => "\n\nNo earlier report has been read, so \"changes\" lists what the report itself says changed.".into(),
    };
    format!(
        "Company: {company}. Report: {title}.\nFacts noted from the report, with pages:\n{}{prev}\n\n\
Write the summary. \"period\": the period covered. \"headline\": two sentences on how the period went. \
\"figures\": the 6 to 10 key figures, \"this\" and \"last\" copied exactly as printed with units, \"change\" like \"+12%\". \
\"outlook\", \"dividends\", \"debt\", \"risks\", \"changes\": short points, each with its page. \"tone\": a few words on management's tone. \
Use only the facts above.",
        lines.join("\n")
    )
}

/// Newsdesk's GPU pause file, when Newsdesk is set up on this PC.
fn newsdesk_pause_file() -> Option<PathBuf> {
    let dir = std::env::var_os("NEWSDESK_GPU_DIR").map(PathBuf::from).or_else(|| std::env::var_os("LOCALAPPDATA").map(|d| PathBuf::from(d).join("Newsdesk")))?;
    dir.is_dir().then(|| dir.join("gpu-pause.json"))
}

/// Removes the pause file when reading ends, however it ends.
struct PauseGuard(Option<PathBuf>);

impl PauseGuard {
    fn start(on: bool) -> Self {
        if !on {
            return Self(None);
        }
        let Some(f) = newsdesk_pause_file() else { return Self(None) };
        // Only take the pause if nobody else holds one.
        if f.exists() {
            return Self(None);
        }
        let until = (Utc::now() + chrono::Duration::hours(1)).to_rfc3339();
        let body = json!({"by": "MarketMonitor", "reason": "Reading a company report", "until": until, "now": false, "unload": true});
        match std::fs::write(&f, body.to_string()) {
            Ok(()) => Self(Some(f)),
            Err(_) => Self(None),
        }
    }
}

impl Drop for PauseGuard {
    fn drop(&mut self) {
        if let Some(f) = &self.0 {
            let _ = std::fs::remove_file(f);
        }
    }
}

impl Service {
    fn ollama_base(&self) -> Result<String> {
        let base = self.store().setting("ollama_url").ok().flatten().filter(|s| !s.trim().is_empty()).unwrap_or_else(|| ollama::DEFAULT_URL.into());
        if !ollama::base_ok(&base) {
            bail!("the Ollama address must be on this PC or the home network");
        }
        Ok(base)
    }

    async fn report_model(&self, base: &str) -> Result<String> {
        let wanted = self.store().setting("report_model").ok().flatten().unwrap_or_default();
        let installed = ollama::models(&self.client, base).await.map_err(|e| match e {
            mm_sources::SourceError::Network(_) => anyhow!("Ollama is not running on this PC"),
            other => anyhow!("{other}"),
        })?;
        ollama::pick_model(&installed, &wanted).ok_or_else(|| {
            if wanted.trim().is_empty() { anyhow!("no chat model installed in Ollama") } else { anyhow!("model {wanted} is not installed in Ollama") }
        })
    }

    /// Saves a report PDF for a company: a copy goes in the data folder, its text in the store.
    pub async fn add_report(&self, symbol: &str, path: &str) -> Result<ReportRow> {
        let src = PathBuf::from(path);
        let meta = std::fs::metadata(&src).map_err(|e| anyhow!("cannot open {path}: {e}"))?;
        if meta.len() > MAX_BYTES {
            bail!("that file is too big (over 120 MB)");
        }
        let bytes = std::fs::read(&src)?;
        let pages = tokio::task::spawn_blocking(move || pdf_pages(&bytes).map(|p| (p, bytes))).await??;
        let (pages, bytes) = pages;
        let now = Utc::now().timestamp();
        let dir = self.home.join("data").join("reports").join(safe_name(symbol));
        std::fs::create_dir_all(&dir)?;
        let name = format!("{now}-{}", safe_name(src.file_name().and_then(|s| s.to_str()).unwrap_or("report.pdf")));
        let dest = dir.join(name);
        std::fs::write(&dest, &bytes)?;
        let title = title_from_file(&src);
        let id = self.store().add_report(symbol, &title, &dest.to_string_lossy(), now, &serde_json::to_string(&pages)?)?;
        self.store().report(id)?.ok_or_else(|| anyhow!("report not saved"))
    }

    pub fn reports(&self, symbol: &str) -> Vec<ReportRow> {
        self.store().reports(symbol).unwrap_or_default()
    }

    pub fn report_detail(&self, id: i64) -> Result<ReportDetail> {
        let row = self.store().report(id)?.ok_or_else(|| anyhow!("no such report"))?;
        let summary = row.summary.as_deref().and_then(|s| serde_json::from_str(s).ok());
        Ok(ReportDetail { row, summary })
    }

    fn pages(&self, id: i64) -> Result<Vec<String>> {
        let j = self.store().report_pages(id)?.ok_or_else(|| anyhow!("no such report"))?;
        Ok(serde_json::from_str(&j)?)
    }

    /// One page's text (counted from 1).
    pub fn report_page(&self, id: i64, page: usize) -> Result<String> {
        let p = self.pages(id)?;
        p.get(page.saturating_sub(1)).cloned().ok_or_else(|| anyhow!("no page {page}"))
    }

    pub fn delete_report(&self, id: i64) -> Result<()> {
        let found = self.store().report(id)?;
        if let Some(r) = found {
            let f = PathBuf::from(&r.file);
            if f.starts_with(self.home.join("data").join("reports")) {
                let _ = std::fs::remove_file(f);
            }
        }
        self.store().delete_report(id)?;
        Ok(())
    }

    /// Is a local model there to read with?
    pub(crate) async fn model_ready(&self) -> bool {
        let Ok(base) = self.ollama_base() else { return false };
        self.report_model(&base).await.is_ok()
    }

    /// Reads a report with the local model. `progress` hears about each step.
    pub async fn read_report(&self, id: i64, progress: impl Fn(Progress)) -> Result<Summary> {
        if READING.swap(true, Ordering::SeqCst) {
            bail!("another report is being read; try again when it finishes");
        }
        struct Busy;
        impl Drop for Busy {
            fn drop(&mut self) {
                READING.store(false, Ordering::SeqCst);
            }
        }
        let _busy = Busy;
        let row = self.store().report(id)?.ok_or_else(|| anyhow!("no such report"))?;
        // Annual reports from the SEC run to hundreds of pages: read the parts that explain the year.
        let pages = if row.file.ends_with(".txt") { report::main_part(&self.pages(id)?) } else { self.pages(id)? };
        let base = self.ollama_base()?;
        let model = self.report_model(&base).await?;
        let company = self.store().quote(&row.symbol).ok().flatten().and_then(|q| q.name).unwrap_or_else(|| row.symbol.clone());
        let pause_on = self.store().setting("report_pause_newsdesk").ok().flatten().as_deref() != Some("0");
        let _pause = PauseGuard::start(pause_on);
        let parts = report::chunks(&pages, CHUNK_CHARS);
        let of = parts.len() + 1;
        let say = |step: usize, note: String| progress(Progress { id, step, of, note, done: false, error: None });
        let mut facts: Vec<Value> = vec![];
        for (i, c) in parts.iter().enumerate() {
            if stopped() {
                bail!("stopped");
            }
            say(i, format!("Reading pages {}-{} with {model}", c.first, c.last));
            let body = ollama::chat_body(&model, SYSTEM, &map_prompt(&company, c, parts.len(), i + 1), &facts_schema(), 16_384);
            match ollama::chat_json(&self.client, &base, &body).await {
                Ok(v) => facts.extend(v["facts"].as_array().cloned().unwrap_or_default().into_iter().filter(|f| f["page"].as_u64().is_some_and(|p| p >= c.first as u64 && p <= c.last as u64))),
                Err(mm_sources::SourceError::Network(e)) => bail!("Ollama stopped answering: {e}"),
                // One piece the model could not answer: carry on with the rest.
                Err(_) => continue,
            }
        }
        if facts.is_empty() {
            bail!("the model found nothing to note in this report");
        }
        // Keep the summary's input a sensible size: results and changes first.
        let rank = |f: &Value| match f["topic"].as_str() { Some("period") => 0, Some("results") => 1, Some("outlook") => 2, Some("dividend") => 3, Some("change") => 4, Some("debt") => 5, Some("risk") => 6, _ => 7 };
        facts.sort_by_key(|f| (rank(f), f["page"].as_u64().unwrap_or(0)));
        facts.truncate(160);
        let previous: Option<Summary> = self
            .store()
            .reports(&row.symbol)?
            .into_iter()
            .filter(|r| r.id != id && r.summary.is_some())
            // With years known, the one before this; otherwise the last one read.
            .filter(|r| match (&row.year, &r.year) {
                (Some(y), Some(o)) => o < y,
                _ => true,
            })
            .max_by_key(|r| (r.year.clone(), r.read_at))
            .and_then(|r| serde_json::from_str(r.summary.as_deref().unwrap_or("")).ok());
        say(parts.len(), "Writing the summary".into());
        let body = ollama::chat_body(&model, SYSTEM, &reduce_prompt(&company, &row.title, &facts, previous.as_ref()), &summary_schema(), 24_576);
        let v = ollama::chat_json(&self.client, &base, &body).await.map_err(|e| anyhow!("the model could not write the summary: {e}"))?;
        let mut summary: Summary = serde_json::from_value(v).map_err(|e| anyhow!("the model's summary was not in the expected shape: {e}"))?;
        report::check(&mut summary, &pages);
        self.store().set_report_summary(id, &serde_json::to_string(&summary)?, &model, Utc::now().timestamp())?;
        if _pause.0.is_some() {
            // Give the card back to Newsdesk straight away.
            ollama::unload(&self.client, &base, &model).await;
        }
        progress(Progress { id, step: of, of, note: "Done".into(), done: true, error: None });
        Ok(summary)
    }

    /// Answers a question from the report's best-matching pages.
    pub async fn ask_report(&self, id: i64, question: &str) -> Result<Answer> {
        let q = question.trim();
        if q.is_empty() {
            bail!("type a question");
        }
        let pages = self.pages(id)?;
        let mut best = report::best_pages(&pages, q, 6);
        if best.is_empty() {
            bail!("no page in the report mentions that");
        }
        let mut text = String::new();
        let mut used = vec![];
        for &p in &best {
            let t = &pages[p - 1];
            if text.len() + t.len() > 24_000 && !used.is_empty() {
                break;
            }
            text.push_str(&format!("[p.{p}]\n{}\n", t.chars().take(8_000).collect::<String>()));
            used.push(p);
        }
        best.retain(|p| used.contains(p));
        let base = self.ollama_base()?;
        let model = self.report_model(&base).await?;
        let schema = json!({"type":"object","properties":{"answer":{"type":"string"},"pages":{"type":"array","items":{"type":"integer"}}},"required":["answer","pages"]});
        let user = format!("Pages from the report:\n{text}\n\nQuestion: {q}\n\nAnswer from these pages only, in a few sentences, and list the pages you used. If the pages don't answer it, say so.");
        let v = ollama::chat_json(&self.client, &base, &ollama::chat_body(&model, SYSTEM, &user, &schema, 16_384)).await.map_err(|e| anyhow!("{e}"))?;
        let pages_cited: Vec<usize> = v["pages"].as_array().into_iter().flatten().filter_map(|p| p.as_u64()).map(|p| p as usize).filter(|p| *p >= 1 && *p <= pages.len()).collect();
        Ok(Answer { answer: v["answer"].as_str().unwrap_or("").to_string(), pages: pages_cited, looked_at: best })
    }

    /// Installed Ollama models and the one reports would use.
    pub async fn report_models(&self) -> (Vec<String>, Option<String>, Option<String>) {
        let base = match self.ollama_base() {
            Ok(b) => b,
            Err(e) => return (vec![], None, Some(e.to_string())),
        };
        match ollama::models(&self.client, &base).await {
            Ok(m) => {
                let wanted = self.store().setting("report_model").ok().flatten().unwrap_or_default();
                let pick = ollama::pick_model(&m, &wanted);
                (m.into_iter().map(|x| x.0).collect(), pick, None)
            }
            Err(_) => (vec![], None, Some("Ollama is not running on this PC".into())),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn titles_and_names() {
        assert_eq!(title_from_file(Path::new("C:/x/FY2031_annual-report.pdf")), "FY2031 annual report");
        assert_eq!(safe_name("ZZ.NZ/../x"), "ZZ.NZ_.._x");
        assert!(pdf_pages(b"not a pdf").is_err());
    }

    #[test]
    fn prompts_carry_pages() {
        let c = report::Chunk { first: 3, last: 4, text: "[p.3]\nRevenue 10\n[p.4]\nProfit 2\n".into() };
        let p = map_prompt("Example Co", &c, 5, 2);
        assert!(p.contains("pages 3-4") && p.contains("[p.4]") && p.contains("Part 2 of 5"));
        let facts = vec![json!({"topic":"results","text":"Revenue 10","page":3})];
        let prev = Summary { period: "FY2030".into(), headline: "Steady.".into(), ..Default::default() };
        let r = reduce_prompt("Example Co", "Annual report", &facts, Some(&prev));
        assert!(r.contains("- [results] Revenue 10 (p.3)") && r.contains("FY2030"));
        assert!(summary_schema()["required"].as_array().unwrap().len() >= 8);
    }
}

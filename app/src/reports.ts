// Reports on the Company page: add a company's report PDF, have the local model on this PC read
// it, and see what it found with every figure linked to its page and checked against it. Ask
// questions about the report. Nothing leaves the PC.

import { api, inTauri, on } from "./api";
import { esc } from "./fmt";
import type { ReportPoint, ReportProgress, ReportRow, ReportSummary } from "./types";

const running = new Map<number, ReportProgress>();
let listening = false;
let redraw: (() => void) | null = null;

function listen() {
  if (listening) return;
  listening = true;
  on<ReportProgress>("report", (p) => {
    if (p.done) running.delete(p.id);
    else running.set(p.id, p);
    if (p.error) alert(`Could not read the report: ${p.error}`);
    redraw?.();
  });
}

const when = (t: number) => new Date(t * 1000).toLocaleDateString("en-NZ", { day: "numeric", month: "short", year: "numeric" });

function rowHtml(r: ReportRow): string {
  const p = running.get(r.id);
  const state = p
    ? `<div class="rp-prog"><i style="width:${p.of ? Math.round((p.step / p.of) * 100) : 5}%"></i></div><div class="muted">${esc(p.note)}</div>`
    : r.read_at
      ? `<span class="muted">read ${esc(when(r.read_at))} · ${esc(r.model ?? "")}</span>`
      : `<span class="muted">not read yet</span>`;
  return `<div class="rp-row" data-id="${r.id}">
    <div class="rp-t${r.read_at ? " link" : ""}" title="${r.read_at ? "Show what the model found" : ""}">${esc(r.title)} <span class="muted">${r.pages} pages</span></div>
    <div class="rp-s">${state}</div>
    <div class="rp-b">${p ? "" : `<button class="rp-read" title="Read it with the local model on this PC">${r.read_at ? "READ AGAIN" : "READ"}</button>`}<button class="rp-open" title="Open the PDF">PDF</button><button class="rp-del" title="Remove this report">✕</button></div></div>`;
}

/** The REPORTS box: saved reports, ADD and READ buttons. `show` opens a read report. */
export async function reportsBox(box: HTMLElement, symbol: string, show: (id: number) => void, status: (m: string) => void) {
  listen();
  const draw = async () => {
    if (!box.isConnected) { redraw = null; return; }
    const list = await api.reports(symbol);
    box.innerHTML = `<h4>REPORTS <span class="muted">read on this PC</span><span class="sp"></span><button class="rp-add" title="Add an annual, half-year or quarterly report (PDF)">+ ADD PDF</button></h4>
      ${list.length ? list.map(rowHtml).join("") : `<div class="muted">Add the company's annual or half-year report (PDF). The local model reads it and notes results against last year, outlook, dividends, debt, risks and what changed, each with its page.</div>`}`;
    box.querySelector<HTMLButtonElement>(".rp-add")!.onclick = async () => {
      if (!inTauri) { status("Adding reports works in the desktop app"); return; }
      const { open } = await import("@tauri-apps/plugin-dialog");
      const path = await open({ multiple: false, directory: false, filters: [{ name: "PDF report", extensions: ["pdf"] }] });
      if (!path || Array.isArray(path)) return;
      status("Reading the PDF's text…");
      try { const r = await api.addReport(symbol, path); status(`Added ${r.title} (${r.pages} pages). Press READ to have the local model read it.`); }
      catch (e) { status(String(e)); }
      draw();
    };
    box.querySelectorAll<HTMLElement>(".rp-row").forEach((row) => {
      const id = Number(row.dataset.id);
      row.querySelector<HTMLElement>(".rp-t.link")?.addEventListener("click", () => show(id));
      const read = row.querySelector<HTMLButtonElement>(".rp-read");
      if (read) read.onclick = async () => {
        running.set(id, { id, step: 0, of: 0, note: "Starting the local model…", done: false, error: null });
        draw();
        try { await api.readReport(id); } catch (e) { running.delete(id); status(String(e)); draw(); }
      };
      row.querySelector<HTMLButtonElement>(".rp-open")!.onclick = () => api.openReportFile(id).catch((e) => status(String(e)));
      row.querySelector<HTMLButtonElement>(".rp-del")!.onclick = async () => {
        if (!confirm("Remove this report and what was read from it?")) return;
        await api.deleteReport(id);
        draw();
      };
    });
  };
  redraw = () => { draw(); };
  await draw();
}

function pageLink(p: number | null, checked: boolean | null): string {
  if (p == null) return "";
  const mark = checked === true ? `<span class="rp-ok" title="Checked: the figures are printed on this page">✓</span>` : checked === false ? `<span class="rp-warn" title="Not found on this page: check it">?</span>` : "";
  return ` <span class="rp-pg" data-p="${p}">p.${p}</span>${mark}`;
}

function points(title: string, list: ReportPoint[]): string {
  if (!list.length) return "";
  return `<h5>${esc(title)}</h5><ul>${list.map((x) => `<li>${esc(x.text)}${pageLink(x.page, x.checked)}</li>`).join("")}</ul>`;
}

export function summaryHtml(s: ReportSummary): string {
  const figs = s.figures.length
    ? `<table class="t rp-fig"><thead><tr><th>FIGURE</th><th class="num">THIS PERIOD</th><th class="num">BEFORE</th><th class="num">CHANGE</th><th>PAGE</th></tr></thead><tbody>
      ${s.figures.map((f) => `<tr><td>${esc(f.measure)}</td><td class="num"><b>${esc(f.this)}</b></td><td class="num muted">${esc(f.last)}</td><td class="num">${esc(f.change)}</td><td>${pageLink(f.page, f.checked)}</td></tr>`).join("")}</tbody></table>`
    : "";
  return `<div class="rp-head"><b>${esc(s.period)}</b> ${s.tone ? `<span class="chip">tone: ${esc(s.tone)}</span>` : ""}</div>
    <div class="rp-headline">${esc(s.headline)}</div>${figs}
    <div class="rp-cols"><div>${points("What changed", s.changes)}${points("Outlook", s.outlook)}${points("Dividends", s.dividends)}</div><div>${points("Debt and funding", s.debt)}${points("Risks", s.risks)}</div></div>`;
}

/** The report view, in place of the company's figures. */
export async function renderReport(el: HTMLElement, id: number, back: () => void, status: (m: string) => void) {
  const d = await api.report(id);
  const r = d.row;
  el.innerHTML = `<div class="co-box rp-view"><h4><button class="rp-back">‹ FIGURES</button> REPORT <span class="muted">${esc(r.title)} · ${r.pages} pages${r.read_at ? ` · read ${esc(when(r.read_at))} by ${esc(r.model ?? "")}` : ""}</span><span class="sp"></span><button class="rp-pdf">OPEN PDF</button></h4>
    ${d.summary ? summaryHtml(d.summary) : `<div class="muted">Not read yet. Press READ in the reports list.</div>`}
    <div class="rp-note muted">Read by a local model: ✓ means the figure is printed on the page it cites; ? means it wasn't found there, so check the page.</div>
    <div class="rp-ask"><input type="text" placeholder="Ask about this report, e.g. What did they say about costs?"><button>ASK</button></div><div class="rp-answer"></div>
    <div class="rp-page"></div></div>`;
  el.querySelector<HTMLButtonElement>(".rp-back")!.onclick = back;
  el.querySelector<HTMLButtonElement>(".rp-pdf")!.onclick = () => api.openReportFile(id).catch((e) => status(String(e)));
  const pageBox = el.querySelector<HTMLElement>(".rp-page")!;
  const wirePages = (root: HTMLElement) => root.querySelectorAll<HTMLElement>(".rp-pg").forEach((x) => (x.onclick = async () => {
    const n = Number(x.dataset.p);
    const text = await api.reportPage(id, n).catch((e) => String(e));
    pageBox.innerHTML = `<h5>PAGE ${n} <span class="muted">text as read from the PDF</span> <button class="rp-x">✕</button></h5><pre>${esc(text)}</pre>`;
    pageBox.querySelector<HTMLButtonElement>(".rp-x")!.onclick = () => (pageBox.innerHTML = "");
    pageBox.scrollIntoView({ behavior: "smooth", block: "nearest" });
  }));
  wirePages(el);
  const input = el.querySelector<HTMLInputElement>(".rp-ask input")!;
  const out = el.querySelector<HTMLElement>(".rp-answer")!;
  const ask = async () => {
    const q = input.value.trim();
    if (!q) return;
    out.innerHTML = `<span class="muted">The local model is reading the pages that match…</span>`;
    try {
      const a = await api.askReport(id, q);
      out.innerHTML = `<div>${esc(a.answer)}</div><div class="muted">Pages: ${a.pages.map((p) => `<span class="rp-pg" data-p="${p}">p.${p}</span>`).join(" ") || "none cited"} · looked at ${a.looked_at.join(", ")}</div>`;
      wirePages(out);
    } catch (e) { out.innerHTML = `<span class="rp-warn">${esc(String(e))}</span>`; }
  };
  el.querySelector<HTMLButtonElement>(".rp-ask button")!.onclick = ask;
  input.onkeydown = (e) => { if (e.key === "Enter") ask(); e.stopPropagation(); };
}

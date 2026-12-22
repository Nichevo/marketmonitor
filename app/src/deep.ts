// DEEP: a company's accounts over ten years and more, what changed each year, its sales by division,
// product and region, and its annual reports, which can be downloaded and read by the local model.
// With no share given: every company covered side by side.
// Covered are the companies followed and the ones related to them, so each has its rivals beside it.

import { api, on } from "./api";
import { esc, resolveSymbol, tone } from "./fmt";
import { bare } from "./markets";
import { renderReport, summaryHtml } from "./reports";
import type { DeepAdded, DeepLine, DeepList, DeepRow, DeepSplit, DeepStretch, DeepUnit, DeepView, Fixed, ReportProgress } from "./types";

export type DeepHooks = { openSymbol: (s: string) => void; setStatus: (m: string) => void; openCompany: (s: string) => void; fixed: Fixed[] };

/** The company the page is on; "" is the list of all of them. */
export const DP = { symbol: localStorage.getItem("mm.deep.symbol") ?? "" };
export function deepSymbol(s: string) {
  DP.symbol = s;
  localStorage.setItem("mm.deep.symbol", s);
}

type Val = number | null;

const SIGN: Record<string, string> = { USD: "$", NZD: "$", AUD: "$", GBP: "£", EUR: "€", JPY: "¥", CNY: "¥", TWD: "$", DKK: "" };
const minus = (x: number, s: string) => (x < 0 ? `−${s}` : s);

/** A plain amount: 1.25T, 34.5B, 812M, 45K. */
function short(x: number): string {
  const a = Math.abs(x);
  const [n, u] = a >= 999.5e9 ? [a / 1e12, "T"] : a >= 999.5e6 ? [a / 1e9, "B"] : a >= 999.5e3 ? [a / 1e6, "M"] : a >= 1e4 ? [a / 1e3, "K"] : [a, ""];
  return `${n.toFixed(u === "T" ? 2 : u === "" || n >= 100 ? 0 : n >= 10 ? 1 : 2)}${u}`;
}

function show(x: Val | undefined, unit: DeepUnit, cur = ""): string {
  if (x == null || !isFinite(x)) return "—";
  const sign = SIGN[cur] ?? "";
  switch (unit) {
    case "money": return minus(x, sign + short(x));
    case "each": return minus(x, sign + Math.abs(x).toFixed(Math.abs(x) < 0.1 ? 3 : 2));
    case "percent": return minus(x, `${Math.abs(x * 100).toFixed(1)}%`);
    case "times": return minus(x, `${Math.abs(x).toFixed(Math.abs(x) >= 100 ? 0 : 1)}×`);
    case "days": return `${Math.round(x)}`;
    default: return minus(x, short(x));
  }
}
const signed = (x: Val | undefined, d = 1) => (x == null ? "—" : `${x > 0 ? "+" : ""}${minus(x, Math.abs(x * 100).toFixed(d))}%`);
const colour = (x: Val | undefined) => tone(x == null ? null : x * 100);
const yy = (label: string) => label.replace(/^FY(20|19)/, "FY");

// ── Charts ───────────────────────────────────────────────────────────────

/** Bars of one figure, a year each. Wide invisible bars behind them carry the tooltip. */
function bars(line: DeepLine, years: string[], cur: string): string {
  const v = line.values;
  const got = v.filter((x): x is number => x != null);
  if (got.length < 2) return "";
  const W = 260, H = 92, top = 12, foot = 12;
  const hi = Math.max(0, ...got), lo = Math.min(0, ...got), span = hi - lo || 1;
  const y = (x: number) => top + ((hi - x) / span) * (H - top - foot);
  const step = W / v.length, w = Math.min(24, step - 2);
  const last = v.length - 1 - [...v].reverse().findIndex((x) => x != null);
  const marks = v.map((x, i) => {
    const cx = step * (i + 0.5);
    const prev = i ? v[i - 1] : null;
    const change = x != null && prev != null ? (line.unit === "percent" ? ` (${((x - prev) * 100 >= 0 ? "+" : "−")}${Math.abs((x - prev) * 100).toFixed(1)} points)` : prev > 0 ? ` (${signed(x / prev - 1)})` : "") : "";
    const tip = `<title>${esc(`${years[i]}: ${show(x, line.unit, cur)}${change}`)}</title>`;
    const bar = x == null ? "" : `<rect class="${x < 0 ? "neg" : "pos"}${i === last ? " now" : ""}" x="${(cx - w / 2).toFixed(1)}" y="${Math.min(y(x), y(0)).toFixed(1)}" width="${w.toFixed(1)}" height="${Math.max(1, Math.abs(y(x) - y(0))).toFixed(1)}" rx="1.5"/>`;
    return `<g>${tip}<rect class="hit" x="${(step * i).toFixed(1)}" y="0" width="${step.toFixed(1)}" height="${H}"/>${bar}</g>`;
  }).join("");
  const first = v.findIndex((x) => x != null);
  return `<div class="dp-chart"><div class="dp-ct"><span title="${esc(line.about ?? "")}">${esc(line.label)}</span><b>${show(v[last], line.unit, cur)}</b></div>
    <svg viewBox="0 0 ${W} ${H}">${marks}<line x1="0" x2="${W}" y1="${y(0).toFixed(1)}" y2="${y(0).toFixed(1)}"/>
    <text x="1" y="${H - 2}">${esc(yy(years[0]))}</text><text x="${W - 1}" y="${H - 2}" text-anchor="end">${esc(yy(years[years.length - 1]))}</text></svg>
    <div class="muted dp-cn">${first < last && v[first] != null ? `${show(v[first], line.unit, cur)} in ${esc(years[first])}` : ""}</div></div>`;
}

const HUES = ["#257de0", "#f47230", "#00b894", "#f2a600", "#ee7fac", "#008a17", "#6a4ce2", "#ec4647"];
const REST = "#9aa3ad";

/** Sales by part as stacked shares of each year, with the figures in a table underneath. */
function splitHtml(s: DeepSplit, years: string[], cur: string): string {
  const unit = s.unit ?? "money";
  const use = years.map((_, i) => i).filter((i) => s.parts.some((p) => p.values[i] != null));
  if (!use.length) return "";
  const hue = (k: number) => (k < HUES.length ? HUES[k] : REST);
  // Shares only make sense when the parts add up: money, with nothing below zero.
  const stack = unit === "money" && s.parts.length > 1;
  const columns = !stack ? "" : `<div class="dp-stack">${use.map((i) => {
    const total = s.parts.reduce((t, p) => t + Math.max(0, p.values[i] ?? 0), 0);
    return `<div class="dp-col"><div class="dp-bar">${s.parts.map((p, k) => {
      const x = Math.max(0, p.values[i] ?? 0);
      return total && x ? `<i style="flex:${(x / total).toFixed(4)};background:${hue(k)}" title="${esc(`${p.name}, ${years[i]}: ${show(x, unit, cur)}, ${((x / total) * 100).toFixed(1)}% of the total`)}"></i>` : "";
    }).join("")}</div><span>${esc(yy(years[i]))}</span></div>`;
  }).join("")}</div>`;
  const now = use[use.length - 1];
  const total = s.parts.reduce((t, p) => t + Math.max(0, p.values[now] ?? 0), 0);
  const rows = s.parts.map((p, k) => {
    const a = p.values[now], b = now ? p.values[now - 1] : null;
    return `<tr><td class="dp-part">${stack ? `<i style="background:${hue(k)}"></i>` : ""}${esc(p.name)}</td>${use.map((i) => `<td class="num">${show(p.values[i], unit, cur)}</td>`).join("")}<td class="num ${unit === "money" ? colour(a != null && b ? a / b - 1 : null) : ""}">${a != null && b != null && b > 0 ? signed(a / b - 1) : "—"}</td>${stack ? `<td class="num">${a != null && total ? `${((a / total) * 100).toFixed(0)}%` : "—"}</td>` : ""}</tr>`;
  }).join("");
  return `<div class="co-box dp-split"><h4>${esc(s.title.toUpperCase())} ${stack ? `<span class="muted">each year's mix</span>` : ""}</h4>${columns}
    <div class="dp-wide"><table class="t"><thead><tr><th></th>${use.map((i) => `<th class="num">${esc(yy(years[i]))}</th>`).join("")}<th class="num" title="${esc(years[now])} against the year before">CHANGE</th>${stack ? `<th class="num" title="Of ${esc(years[now])}'s total">SHARE</th>` : ""}</tr></thead><tbody>${rows}</tbody></table></div></div>`;
}

// ── One company ──────────────────────────────────────────────────────────

const tile = (label: string, value: string, sub: string, cls = "", help = "") => `<div class="dp-tile" title="${esc(help)}"><span>${label}</span><b class="${cls}">${value}</b><small>${sub}</small></div>`;

function tiles(d: DeepView): string {
  const s = d.ten ?? d.five;
  if (!s) return "";
  const five = d.five && d.ten && d.five.from !== d.ten.from ? d.five : null;
  const n = Math.round(s.years);
  const also = (x: Val | undefined) => (five && x != null ? `${signed(x)} a year over the last ${Math.round(five.years)}` : `${esc(s.from)} to ${esc(s.to)}`);
  const bank = s.operating_margin_now == null;
  return `<div class="dp-tiles">
    ${tile(`REVENUE, ${n} YEARS`, `${signed(s.revenue_growth)} a year`, also(five?.revenue_growth), colour(s.revenue_growth), "Growth each year, compounded")}
    ${tile("EARNINGS PER SHARE", s.eps_growth == null ? "—" : `${signed(s.eps_growth)} a year`, s.eps_growth == null ? "a loss at the start or end" : also(five?.eps_growth), colour(s.eps_growth), "Growth each year, compounded")}
    ${bank ? "" : tile("OPERATING MARGIN", show(s.operating_margin_now, "percent"), s.operating_margin_then == null ? "" : `${show(s.operating_margin_then, "percent")} in ${esc(s.from)}`, "", "Operating profit out of each dollar of revenue")}
    ${bank ? "" : tile("FREE CASH MARGIN", show(s.free_cash_margin_now, "percent"), "of revenue left as cash", "", "Cash from the business less capital spending, against revenue")}
    ${tile("RETURN ON CAPITAL", show(s.return_on_capital, "percent"), `in ${esc(s.to)}`, "", "Operating profit after tax against equity plus debt")}
    ${tile("SHARE COUNT", signed(s.shares_change), (s.shares_change ?? 0) > 0.02 ? "each share owns less" : (s.shares_change ?? 0) < -0.02 ? "each share owns more" : `over ${n} years`, "", `Change over ${n} years`)}
    ${bank ? "" : tile((s.net_cash ?? 0) < 0 ? "NET DEBT" : "NET CASH", s.net_cash == null ? "—" : show(Math.abs(s.net_cash), "money", d.currency), `in ${esc(s.to)}`, "", "Cash and short investments less debt")}
    ${tile("HARD YEARS", `${s.down_years} of ${n}`, s.loss_years ? `revenue fell; ${s.loss_years} with a loss` : "revenue fell; no losses", "", "Years revenue was lower than the year before")}
  </div>`;
}

const CHARTS = ["revenue", "operating_profit", "net_interest_income", "net_profit", "free_cash", "eps", "gross_margin", "operating_margin", "return_on_capital", "dividend", "shares", "net_cash", "staff"];

function chartsHtml(d: DeepView): string {
  const labels = d.years.map((y) => y.label);
  const by = new Map(d.rows.map((r) => [r.key, r]));
  // The company's own measures (passengers, tests, tonnes) are drawn too.
  const own = d.rows.filter((r) => r.group === "The company's own measures").slice(0, 6);
  const all = [...CHARTS.map((k) => by.get(k)).filter((r): r is DeepLine => !!r), ...own].map((r) => bars(r, labels, d.currency)).join("");
  return all && `<div class="co-box"><h4>YEAR BY YEAR <span class="muted">hover a bar for its figure and change</span></h4><div class="dp-charts">${all}</div></div>`;
}

const KIND: Record<string, string> = { headline: "IN SHORT", change: "CHANGED", outlook: "OUTLOOK", risk: "RISK", people: "PEOPLE", project: "PROJECT", dividend: "DIVIDEND", debt: "DEBT" };

/** Each year, newest first: what moved in the figures, notes from its report, and what the model read in it. */
function changesHtml(d: DeepView, open: Set<string>): string {
  const years = [...new Set([...d.years.map((y) => y.label), ...d.notes.map((n) => n.year), ...d.reports.map((r) => r.year ?? "")])].filter(Boolean).sort().reverse();
  const body = years.map((y) => {
    const found = d.findings.filter((f) => f.year === y);
    const notes = d.notes.filter((n) => n.year === y);
    const report = d.reports.find((r) => r.year === y && r.summary) ?? d.reports.find((r) => r.year === y);
    if (!found.length && !notes.length && !report?.summary) return "";
    const more = report?.summary && open.has(y) ? `<div class="dp-sum">${summaryHtml(report.summary)}</div>` : "";
    return `<div class="dp-year"><div class="dp-y"><b>${esc(y)}</b>${report?.summary ? `<button class="tool dp-more" data-y="${esc(y)}">${open.has(y) ? "LESS" : "REPORT"}</button>` : ""}</div><div>
      ${report?.summary ? `<p class="dp-line">${esc(report.summary.headline)} <span class="muted">(from the report, read on this PC)</span></p>` : ""}
      ${notes.map((n) => `<p class="dp-line"><span class="dp-kind">${esc(KIND[n.kind] ?? n.kind.toUpperCase())}</span> ${esc(n.text)}${n.source ? ` <span class="muted">(${esc(n.source)}${n.page ? `, p.${n.page}` : ""})</span>` : ""}</p>`).join("")}
      ${found.map((f) => `<p class="dp-line dp-${f.tone}"><i>${f.tone === "good" ? "▲" : f.tone === "bad" ? "▼" : "•"}</i> ${esc(f.text)}</p>`).join("")}${more}</div></div>`;
  }).join("");
  return `<div class="co-box"><h4>WHAT CHANGED <span class="muted">newest first · ▲ better · ▼ worse · worked out from the accounts</span></h4><div class="dp-years">${body || `<div class="muted">Nothing stood out in the years held.</div>`}</div></div>`;
}

function reportsHtml(d: DeepView, progress: ReportProgress | null): string {
  const kept = d.reports.filter((r) => r.year);
  const unread = kept.filter((r) => !r.read_at).length;
  const row = (r: DeepView["reports"][number]) => `<div class="dp-rep"><b>${esc(r.year ?? "")}</b><span class="${r.read_at ? "link" : ""}" data-rep="${r.id}">${esc(r.title)} <span class="muted">${r.pages} pages</span></span><span class="muted">${progress?.id === r.id ? esc(progress.of ? `reading ${progress.step} of ${progress.of}` : progress.note) : r.read_at ? "read" : "not read"}</span></div>`;
  return `<div class="co-box"><h4>ANNUAL REPORTS <span class="sp"></span>${d.sec ? `<button class="tool dp-get" title="The last ten annual reports, from the SEC">${kept.length ? "GET MISSING" : "DOWNLOAD 10 YEARS"}</button>` : ""}${unread ? `<button class="tool dp-read" title="The model on this PC reads each one. A report takes some minutes">READ ${unread}</button>` : ""}${kept.length ? `<button class="tool dp-stop" title="Stop after the part being read">STOP</button>` : ""}</h4>
    ${kept.length ? kept.map(row).join("") : `<div class="muted">${d.sec ? "None downloaded yet. New ones come in by themselves once there is a contact email in Settings (F9): the SEC gives them only to programs that say who is asking." : "None yet. New ones are looked for by themselves on the Australian exchange's list, which has most larger New Zealand companies too. Older PDFs can be added on the Company page (DES)."}</div>`}</div>`;
}

/** Years added by themselves from new reports, and a report that came out but could not be used. */
function addedHtml(d: DeepView): string {
  const link = (r: DeepAdded["reports"][number]) => (r.url ? `<span class="link" data-web="${esc(r.url)}">${esc(r.title)}</span>` : esc(r.title));
  // A year read from the report after it, where it stands beside that report's own year.
  const older = d.added.filter((a) => a.reports.every((r) => /^FY\d+:/.test(r.title) && !r.title.startsWith(`${a.year}:`)));
  const lines = d.added.filter((a) => !older.includes(a)).map((a) => `<div><b>${esc(a.year)}</b> was added by itself from ${a.reports.map(link).join(" and ")}: ${a.figures} figures, found beside last year's. Any it was not sure of are left blank or come from Yahoo.</div>`);
  if (older.length) lines.push(`<div><b>${older.map((a) => esc(a.year)).join(", ")}</b> came from older annual reports by themselves: ${older.flatMap((a) => a.reports.map(link)).join("; ")}. Each year is the one printed beside the report's own, so some figures are blank.</div>`);
  if (d.problem) lines.push(`<div>${esc(d.problem)}</div>`);
  return lines.length ? `<div class="co-note dp-added${d.problem ? "" : " calm"}">${lines.join("")}</div>` : "";
}

function tableHtml(d: DeepView): string {
  const groups = [...new Set(d.rows.map((r) => r.group))];
  const n = d.years.length;
  const line = (r: DeepLine) => `<tr><td class="dp-name" title="${esc(r.about ?? "")}">${esc(r.label)}</td>${r.values.map((x) => `<td class="num ${/growth$/.test(r.key) && r.key !== "shares_growth" ? colour(x) : x != null && x < 0 ? "down" : ""}">${show(x, r.unit, "")}</td>`).join("")}</tr>`;
  return `<div class="co-box"><h4>EVERY FIGURE <span class="muted">${esc(d.currency)} · hover a name for what it means</span><span class="sp"></span><button class="tool dp-copy" title="Copy the whole table for a spreadsheet">COPY</button></h4>
    <div class="dp-wide"><table class="t dp-table"><thead><tr><th></th>${d.years.map((y) => `<th class="num" title="${esc(`Year to ${y.end}${y.source ? `, from ${y.source}` : ""}`)}">${y.url ? `<span class="link" data-web="${esc(y.url)}">${esc(y.label)}</span>` : esc(y.label)}</th>`).join("")}</tr></thead>
    <tbody>${groups.map((g) => `<tr class="grp"><td colspan="${n + 1}">${esc(g)}</td></tr>${d.rows.filter((r) => r.group === g).map(line).join("")}`).join("")}</tbody></table></div>
    ${d.share_splits.length ? `<div class="co-src muted">Per-share figures are on today's footing after: ${d.share_splits.map(esc).join(", ")}.</div>` : ""}</div>`;
}

/** The whole table as tab-separated text, with full numbers. */
function copyText(d: DeepView): string {
  const rows = [[`${d.name} (${d.currency})`, ...d.years.map((y) => y.label)], ["Year to", ...d.years.map((y) => y.end)], ...d.rows.map((r) => [r.label, ...r.values.map((x) => (x == null ? "" : String(x)))])];
  for (const s of d.splits) rows.push([], [s.title, ...d.years.map((y) => y.label)], ...s.parts.map((p) => [p.name, ...p.values.map((x) => (x == null ? "" : String(x)))]));
  return rows.map((r) => r.join("\t")).join("\n");
}

// ── The page ─────────────────────────────────────────────────────────────

let listening = false;
let progress: ReportProgress | null = null;
let changed: ((what: "status" | "progress" | "new", text?: string) => void) | null = null;

function listen() {
  if (listening) return;
  listening = true;
  on<string>("deep-status", (m) => changed?.("status", m));
  on<string>("deep-read", (m) => { progress = null; changed?.("status", m); changed?.("new"); });
  on<null>("deep", () => changed?.("new"));
  on<ReportProgress>("report", (p) => { progress = p.done ? null : p; changed?.(p.done ? "new" : "progress"); });
}

export async function renderDeep(el: HTMLElement, hooks: DeepHooks): Promise<void> {
  listen();
  const again = () => renderDeep(el, hooks).catch((e) => hooks.setStatus(String(e)));
  el.innerHTML = `<div class="cg-page mk-page dp-page"><div class="cg-bar"><input class="dg-sym dp-sym" spellcheck="false" placeholder="SHARE" title="Type a share and press Enter" value="${esc(DP.symbol)}"/>
    <button class="tool dp-all ${DP.symbol ? "" : "on"}" title="Every company you follow and those related to them, side by side">ALL COMPANIES</button>${DP.symbol ? `<span class="sep"></span><button class="tool dp-ch">CHART</button><button class="tool dp-co">COMPANY</button><button class="tool dp-again" title="Download the accounts again">RELOAD</button>` : ""}<span class="mk-sum dp-say muted"></span></div>
    <div class="dp-body"><div class="empty">${DP.symbol ? `Getting ${esc(DP.symbol)}'s accounts…` : "Loading…"}</div></div><div class="cg-foot muted">${DP.symbol ? "Figures as filed with the SEC where the company files there, or from a file of its annual reports, with Yahoo for anything newer. Not advice." : "Accounts come in by themselves, a few companies at a time."}</div></div>`;
  const page = el.querySelector<HTMLElement>(".dp-page")!;
  const alive = () => page.isConnected;
  const say = (m: string) => { page.querySelector(".dp-say")!.textContent = m; };
  const input = page.querySelector<HTMLInputElement>(".dp-sym")!;
  input.onkeydown = (e) => { if (e.key === "Enter") { deepSymbol(input.value.trim() ? resolveSymbol(input.value.trim(), hooks.fixed) : ""); again(); } };
  page.querySelector<HTMLButtonElement>(".dp-all")!.onclick = () => { deepSymbol(""); again(); };
  const body = page.querySelector<HTMLElement>(".dp-body")!;
  if (DP.symbol) await one(page, body, DP.symbol, hooks, alive, say, again);
  else await all(body, alive, say, again);
}

async function one(page: HTMLElement, body: HTMLElement, symbol: string, hooks: DeepHooks, alive: () => boolean, say: (m: string) => void, again: () => void) {
  let d: DeepView;
  let reading = 0;
  const open = new Set<string>();
  const click = (root: HTMLElement, sel: string, fn: (b: HTMLElement) => void) => root.querySelectorAll<HTMLElement>(sel).forEach((b) => (b.onclick = () => fn(b)));
  const load = async (refresh = false) => { d = await api.deep(symbol, refresh); if (alive()) draw(); };
  const drawReports = () => {
    const box = body.querySelector<HTMLElement>(".dp-reps");
    if (!box) return;
    box.innerHTML = reportsHtml(d, progress);
    click(box, ".dp-get", async (b) => {
      (b as HTMLButtonElement).disabled = true;
      say("Looking for its annual reports…");
      try { const n = await api.deepReports(symbol); if (alive()) say(n ? `${n} annual reports downloaded` : "No more annual reports to download"); await load(); }
      catch (e) { if (alive()) { say(String(e)); drawReports(); } }
    });
    click(box, ".dp-read", () => { say("Starting the local model…"); api.deepRead([symbol]).catch((e) => say(String(e))); });
    click(box, ".dp-stop", () => { api.deepStop().catch(() => undefined); say("Stopping after the part being read"); });
    click(box, "[data-rep].link", (b) => { reading = Number(b.dataset.rep); draw(); });
  };
  const draw = () => {
    if (reading) {
      renderReport(body, reading, () => { reading = 0; draw(); }, hooks.setStatus).catch((e) => hooks.setStatus(String(e)));
      return;
    }
    if (!d.years.length) {
      body.innerHTML = `<div class="empty">${esc(d.note ?? `No accounts found for ${symbol}.`)}</div>`;
      return;
    }
    const at = body.scrollTop;
    const labels = d.years.map((y) => y.label);
    const sources = [...new Set(d.years.map((y) => y.source).filter(Boolean))];
    const from = sources.length > 2 ? "its yearly reports" : sources.join(" and ");
    const splits = d.splits.map((s) => splitHtml(s, labels, d.currency)).join("");
    body.innerHTML = `<div class="dp-head"><h2>${esc(d.name || symbol)}</h2><span class="muted">${esc(symbol)} · ${labels.length} years, ${esc(labels[0])} to ${esc(labels[labels.length - 1])}${from ? ` · from ${esc(from)}` : ""} · in ${esc(d.currency)}</span></div>
      ${d.note ? `<div class="co-note">${esc(d.note)}</div>` : ""}${addedHtml(d)}${tiles(d)}${besideHtml(d)}${chartsHtml(d)}
      <div class="dp-two"><div class="dp-side">${changesHtml(d, open)}</div><div class="dp-side"><div class="dp-reps"></div>${splits || `<div class="co-box"><h4>SALES BY DIVISION, PRODUCT AND REGION</h4><div class="muted dp-nosplit">${d.sec ? "Looking for these in its annual reports…" : "Not held for this company."}</div></div>`}</div></div>
      ${tableHtml(d)}`;
    body.scrollTop = at;
    drawReports();
    click(body, ".dp-beside tr[data-s]", (b) => { deepSymbol(b.dataset.s!); again(); });
    click(body, ".dp-more", (b) => { const y = b.dataset.y!; if (!open.delete(y)) open.add(y); draw(); });
    click(body, "[data-web]", (b) => { api.openWeb(b.dataset.web!).catch(() => undefined); });
    // A page number in what the model wrote opens the report itself, where the page can be read.
    click(body, ".dp-sum .rp-pg", (b) => { const y = b.closest(".dp-year")?.querySelector<HTMLElement>(".dp-more")?.dataset.y; reading = d.reports.find((r) => r.year === y && r.summary)?.id ?? 0; if (reading) draw(); });
    click(body, ".dp-copy", () => { navigator.clipboard.writeText(copyText(d)).then(() => say("Copied"), () => say("Could not copy")); });
  };
  page.querySelector<HTMLButtonElement>(".dp-ch")!.onclick = () => hooks.openSymbol(symbol);
  page.querySelector<HTMLButtonElement>(".dp-co")!.onclick = () => hooks.openCompany(symbol);
  page.querySelector<HTMLButtonElement>(".dp-again")!.onclick = () => { say("Downloading the accounts again…"); load(true).then(() => say(""), (e) => say(String(e))); };
  changed = (what, text) => {
    if (!alive()) return;
    if (what === "status") say(text ?? "");
    else if (what === "progress") { if (!reading) drawReports(); }
    else if (!reading) load().catch(() => undefined);
  };
  await load();
  if (!alive() || !d!.sec) return;
  // The figures are on screen; the breakdowns are several files and can follow.
  try {
    if (await api.deepParts(symbol)) { if (alive() && !reading) await load(); }
    else if (alive() && !d!.splits.length) body.querySelector(".dp-nosplit")?.replaceChildren("Its annual reports give no breakdown that could be read.");
  } catch (e) {
    if (alive()) body.querySelector(".dp-nosplit")?.replaceChildren(String(e));
  }
}

// ── All companies ────────────────────────────────────────────────────────

const COLS: [string, string, (s: DeepStretch) => Val, (x: Val, r: DeepRow) => string, boolean][] = [
  ["REVENUE", "Growth in revenue each year over the years shown", (s) => s.revenue_growth, (x) => signed(x), true],
  ["EPS", "Growth in earnings per share each year; blank when it began or ended with a loss", (s) => s.eps_growth, (x) => signed(x), true],
  ["OP MARGIN", "Operating profit out of revenue, latest year", (s) => s.operating_margin_now, (x) => show(x, "percent"), false],
  ["WAS", "Operating margin at the start", (s) => s.operating_margin_then, (x) => show(x, "percent"), false],
  ["FREE CASH", "Free cash flow out of revenue, latest year", (s) => s.free_cash_margin_now, (x) => show(x, "percent"), false],
  ["ON CAPITAL", "Return on capital: operating profit after tax against equity plus debt", (s) => s.return_on_capital, (x) => show(x, "percent"), false],
  ["SHARES", "Change in the share count over the whole stretch: up means each share owns less", (s) => s.shares_change, (x) => signed(x), false],
  ["NET CASH", "Cash and short investments less debt, in the company's own currency", (s) => s.net_cash, (x, r) => show(x, "money", r.currency), false],
  ["DOWN YRS", "Years revenue fell", (s) => s.down_years, (x) => String(x ?? "—"), false],
  ["LOSSES", "Years with a loss", (s) => s.loss_years, (x) => String(x ?? "—"), false],
];
let sort = { col: 0, up: false };
/** Which companies the list shows. */
let which: "all" | "followed" | "related" = "all";

const cells = (r: DeepRow) => `<td class="num" title="${r.stretch ? esc(`${r.stretch.from} to ${r.stretch.to}`) : ""}">${r.stretch ? Math.round(r.stretch.years) : r.years}</td><td>${spark(r.revenue)}</td>${COLS.map(([, , f, w, c]) => { const x = r.stretch ? f(r.stretch) : null; return `<td class="num ${c ? colour(x) : x != null && x < 0 && w !== COLS[6][3] ? "down" : ""}">${w(x, r)}</td>`; }).join("")}`;

/** The company with its rivals and the leaders of its industry under it. */
function besideHtml(d: DeepView): string {
  if (d.beside.length < 2) return "";
  return `<div class="co-box dp-beside"><h4>BESIDE ITS RIVALS <span class="muted">growth is per year over the years shown · click one for its own page</span></h4><div class="dp-wide"><table class="t vs-table dp-list"><thead><tr><th>COMPANY</th><th class="num">YEARS</th><th>REVENUE BY YEAR</th>${COLS.map(([n, help]) => `<th class="num" title="${esc(help)}">${n}</th>`).join("")}<th>HOW RELATED</th></tr></thead><tbody>
    ${d.beside.map((r) => (r.symbol === d.symbol ? `<tr class="own">` : `<tr data-s="${esc(r.symbol)}">`) + `<td class="dp-cn2" title="${esc(r.name)}"><b>${esc(bare(r.symbol))}</b> <span class="muted">${esc(r.name)}</span></td>${cells(r)}<td class="muted dp-why" title="${esc(r.why ?? "")}">${r.symbol === d.symbol ? "" : esc(r.why ?? (r.followed ? "You follow it" : ""))}</td></tr>`).join("")}</tbody></table></div></div>`;
}

function spark(v: Val[]): string {
  const got = v.filter((x): x is number => x != null);
  if (got.length < 2) return "";
  const hi = Math.max(...got, 1e-9), w = 84 / v.length;
  return `<svg class="dp-spark" viewBox="0 0 84 18">${v.map((x, i) => (x == null || x <= 0 ? "" : `<rect x="${(i * w).toFixed(1)}" y="${(18 - (x / hi) * 18).toFixed(1)}" width="${Math.max(1, w - 1.5).toFixed(1)}" height="${((x / hi) * 18).toFixed(1)}"/>`)).join("")}</svg>`;
}

async function all(body: HTMLElement, alive: () => boolean, say: (m: string) => void, again: () => void) {
  let d: DeepList = await api.deepList();
  const draw = () => {
    const get = (r: DeepRow) => (r.stretch ? COLS[sort.col][2](r.stretch) : null);
    // Blanks stay at the bottom whichever way it is sorted.
    const shown = d.rows.filter((r) => which === "all" || r.followed === (which === "followed"));
    const rows = [...shown].sort((a, b) => { const x = get(a), y = get(b); return x == null ? (y == null ? 0 : 1) : y == null ? -1 : sort.up ? x - y : y - x; });
    const followed = d.rows.filter((r) => r.followed).length;
    const pick = (w: typeof which, label: string, n: number, help: string) => `<button class="tool dp-which ${which === w ? "on" : ""}" data-w="${w}" title="${help}">${label} ${n}</button>`;
    const got = shown.reduce((t, r) => t + r.reports, 0), read = shown.reduce((t, r) => t + r.read, 0);
    body.innerHTML = `<div class="dp-lead">${pick("all", "ALL", d.rows.length, "Every company covered")}${pick("followed", "FOLLOWED", followed, "The ones on your watchlists")}${pick("related", "RELATED", d.rows.length - followed, "Rivals of the ones you follow, and the leaders of their industries")}<span>${d.waiting ? `${d.waiting} still to come. ` : ""}Growth is per year over up to ten years. Click one for everything.</span><span class="sp"></span><span class="muted">${got ? `${read} of ${got} annual reports read` : ""}</span>
      <button class="tool dp-getall" title="Downloads up to ten annual reports for each company shown that files with the SEC">DOWNLOAD REPORTS</button>${got > read ? `<button class="tool dp-readall" title="Each company's latest first. This takes hours: leave the PC on. It can be stopped and carried on later">READ ALL ${got - read}</button>` : ""}${d.reading ? `<button class="tool dp-stop">STOP</button>` : ""}</div>
      ${rows.length ? `<table class="t vs-table dp-list"><thead><tr><th>COMPANY</th><th class="num">YEARS</th><th>REVENUE BY YEAR</th>${COLS.map(([n, help], i) => `<th class="num link" data-col="${i}" title="${esc(help)}">${n}${sort.col === i ? (sort.up ? " ▲" : " ▼") : ""}</th>`).join("")}<th class="num" title="Annual reports read by the local model, of those downloaded">READ</th><th title="The companies you follow that it is related to">RELATED TO</th></tr></thead><tbody>
      ${rows.map((r) => `<tr data-s="${esc(r.symbol)}"><td class="dp-cn2"><b>${esc(bare(r.symbol))}</b> <span class="muted">${esc(r.name)}</span></td>${cells(r)}<td class="num muted">${r.reports ? `${r.read}/${r.reports}` : "—"}</td><td class="muted dp-why" title="${esc(r.related_to.join(", "))}">${r.followed ? "" : esc(r.related_to.map(bare).join(", "))}</td></tr>`).join("")}</tbody></table>` : `<div class="empty">${d.waiting ? "The accounts are being downloaded. They show here as they arrive." : "Add companies to a watchlist (F8) and their accounts show here."}</div>`}
      ${d.without.length ? `<div class="co-src muted">No accounts for ${d.without.map(esc).join(", ")}: funds, private companies, or ones too new to have a full year.</div>` : ""}`;
    body.querySelectorAll<HTMLElement>("tr[data-s]").forEach((r) => (r.onclick = () => { deepSymbol(r.dataset.s!); again(); }));
    body.querySelectorAll<HTMLElement>("th[data-col]").forEach((h) => (h.onclick = () => { const col = Number(h.dataset.col); sort = { col, up: sort.col === col ? !sort.up : false }; draw(); }));
    body.querySelectorAll<HTMLElement>(".dp-which").forEach((b) => (b.onclick = () => { which = b.dataset.w as typeof which; draw(); }));
    const ra = body.querySelector<HTMLButtonElement>(".dp-readall");
    if (ra) ra.onclick = () => { ra.disabled = true; say("Starting the local model…"); api.deepRead(rows.map((r) => r.symbol)).then(load).catch((e) => say(String(e))); };
    const st = body.querySelector<HTMLButtonElement>(".dp-stop");
    if (st) st.onclick = () => { api.deepStop().catch(() => undefined); say("Stopping after the part being read"); };
    body.querySelector<HTMLButtonElement>(".dp-getall")!.onclick = async () => {
      let n = 0;
      for (const r of rows) {
        if (!alive()) return;
        say(`Downloading ${r.symbol}'s annual reports…`);
        try { n += await api.deepReports(r.symbol); }
        catch (e) {
          // The SEC turning everyone away won't change with the next company.
          if (/contact/i.test(String(e))) { if (alive()) say(String(e)); return; }
        }
      }
      if (alive()) { say(`${n} annual reports downloaded`); load(); }
    };
  };
  const load = async () => { d = await api.deepList(); if (alive()) draw(); };
  changed = (what, text) => {
    if (!alive()) return;
    if (what === "status") say(text ?? "");
    else if (what === "new") load().catch(() => undefined);
  };
  if (alive()) draw();
}

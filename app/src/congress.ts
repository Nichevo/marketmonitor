// US Congress members' share trades, from the reports they file under the STOCK Act: a full
// page (command CONG, or CONG NVDA / CONG <name>) and a box on the workspace. Amounts are only
// disclosed as ranges, so dollar totals use the middle of each range and are estimates.

import { api } from "./api";
import { amountRange, ago, esc, usdShort } from "./fmt";
import type { CongressQuery, CongressTrade, CongressView } from "./types";

type Hooks = { openSymbol: (s: string) => void; setStatus: (m: string) => void };

const PERIODS: [string, number][] = [["3M", 92], ["1Y", 365], ["3Y", 1096], ["ALL", 0]];

/** Filters for the page, kept between visits. */
const F = {
  days: Number(localStorage.getItem("mm.cg.days") ?? 365),
  chamber: localStorage.getItem("mm.cg.chamber") ?? "",
  side: localStorage.getItem("mm.cg.side") ?? "",
  watched: localStorage.getItem("mm.cg.watched") === "1",
  member: "",
  symbol: "",
};
function saveF() {
  localStorage.setItem("mm.cg.days", String(F.days));
  localStorage.setItem("mm.cg.chamber", F.chamber);
  localStorage.setItem("mm.cg.side", F.side);
  localStorage.setItem("mm.cg.watched", F.watched ? "1" : "0");
}

const sideCell = (t: CongressTrade) =>
  t.side === "buy" ? `<span class="up">▲ BUY</span>` : t.side === "sell" ? `<span class="down">▼ SELL${t.partial ? "*" : ""}</span>` : `<span class="muted">◆ EXCH</span>`;
const who = (t: CongressTrade) => `${esc(t.member)} <span class="muted">${t.party ? esc(t.party) + "-" : ""}${esc(t.state)}</span>`;
const shortDate = (d: string) => (d ? `${d.slice(8, 10)}/${d.slice(5, 7)}/${d.slice(2, 4)}` : "");

function statusLine(v: CongressView): string {
  const s = v.status;
  const parts = [`${s.trades.toLocaleString()} trades from ${s.reports_read.toLocaleString()} reports`];
  if (s.waiting) parts.push(`${s.waiting.toLocaleString()} reports still downloading`);
  if (s.paper) parts.push(`${s.paper} paper filings can't be read`);
  if (s.checked_at) parts.push(`checked ${ago(s.checked_at)}`);
  if (s.senate) parts.push(`<span class="err">New trades of senators are missing (${esc(s.senate)})</span>`);
  return parts.join(" · ") + (s.error ? ` · <span class="err" title="${esc(s.error)}">⚠ ${esc(s.error.slice(0, 80))}</span>` : "");
}

/** Bought (up) and sold (down) per month, estimated dollars. */
function monthsChart(v: CongressView): string {
  const ms = v.months.slice(-60);
  if (!ms.length) return `<div class="empty">No trades yet.</div>`;
  const W = 1000, H = 150, mid = H / 2, bw = W / ms.length;
  const top = Math.max(1, ...ms.map((m) => Math.max(m.bought, m.sold)));
  const bars = ms
    .map((m, i) => {
      const x = i * bw + 1, w = Math.max(1, bw - 2);
      const hb = (m.bought / top) * (mid - 12), hs = (m.sold / top) * (mid - 12);
      const tip = `${m.month}: bought ~${usdShort(m.bought)} (${m.buys}), sold ~${usdShort(m.sold)} (${m.sells})`;
      const label = i % Math.ceil(ms.length / 12) === 0 ? `<text x="${x + w / 2}" y="${H - 1}" text-anchor="middle" class="cg-ax">${m.month.slice(2).replace("-", "/")}</text>` : "";
      return `<g><title>${tip}</title><rect x="${x}" y="${mid - hb}" width="${w}" height="${hb}" fill="#0a7a3d" opacity="0.75"/><rect x="${x}" y="${mid}" width="${w}" height="${hs}" fill="#c2410c" opacity="0.75"/></g>${label}`;
    })
    .join("");
  return `<svg class="cg-months" viewBox="0 0 ${W} ${H}" preserveAspectRatio="none"><line x1="0" x2="${W}" y1="${mid}" y2="${mid}" stroke="#d0d4cc"/>${bars}
    <text x="4" y="11" class="cg-ax">▲ bought ~${usdShort(top)} top month</text><text x="4" y="${H - 14}" class="cg-ax">▼ sold</text></svg>`;
}

function tradesTable(trades: CongressTrade[], showMember = true): string {
  if (!trades.length) return `<div class="empty">No trades match.</div>`;
  return `<table class="t cg-trades"><thead><tr><th>TRADED</th><th>FILED</th>${showMember ? "<th>MEMBER</th>" : ""}<th></th><th>SYM</th><th>ASSET</th><th class="num">AMOUNT</th><th>OWNER</th></tr></thead><tbody>
    ${trades.map((t) => `<tr data-s="${esc(t.symbol)}" title="Reported ${t.filed} (${(Date.parse(t.filed) - Date.parse(t.traded)) / 86400000 || 0} days after the trade)"><td>${shortDate(t.traded)}</td><td class="muted">${shortDate(t.filed)}</td>${showMember ? `<td class="cg-m" data-m="${esc(t.member)}">${who(t)}</td>` : ""}<td>${sideCell(t)}</td><td><b>${esc(t.ticker)}</b></td><td class="muted cg-asset">${esc(t.asset)}</td><td class="num">${esc(amountRange(t.low, t.high))}</td><td class="muted">${esc(t.owner)}</td></tr>`).join("")}
  </tbody></table>`;
}

// ── Page ─────────────────────────────────────────────────────────────────

let pageSeq = 0;

/** The Congress page. `arg` may be a ticker (CONG NVDA) or part of a member's name. */
export async function renderCongress(el: HTMLElement, hooks: Hooks, arg = "") {
  if (arg) {
    if (/^[A-Z0-9.\-^=]{1,10}$/.test(arg) && arg === arg.toUpperCase()) { F.symbol = arg; F.member = ""; }
    else { F.member = arg; F.symbol = ""; }
  }
  el.innerHTML = `<div class="cg-page">
    <div class="cg-bar">
      <span class="code">CG</span><b>CONGRESS TRADES</b><span class="muted">US House and Senate members' share trades, from their STOCK Act reports</span>
      <span class="sp"></span>
      <input class="cg-q" placeholder="member or ticker…" value="${esc(F.symbol || F.member)}" />
      ${[["", "BOTH"], ["House", "HOUSE"], ["Senate", "SENATE"]].map(([v, l]) => `<button class="tool cg-ch ${F.chamber === v ? "on" : ""}" data-v="${v}">${l}</button>`).join("")}
      <span class="sep"></span>
      ${[["", "ALL"], ["buy", "BUYS"], ["sell", "SELLS"]].map(([v, l]) => `<button class="tool cg-sd ${F.side === v ? "on" : ""}" data-v="${v}">${l}</button>`).join("")}
      <span class="sep"></span>
      ${PERIODS.map(([l, d]) => `<button class="tool cg-p ${F.days === d ? "on" : ""}" data-d="${d}">${l}</button>`).join("")}
      <span class="sep"></span>
      <button class="tool cg-w ${F.watched ? "on" : ""}" title="Only shares in your watchlists">WATCHLIST</button>
    </div>
    <div class="cg-filter"></div>
    <div class="cg-body"><div class="empty">Loading…</div></div>
    <div class="cg-foot muted"></div>
  </div>`;
  const reload = () => renderCongress(el, hooks);
  el.querySelectorAll<HTMLButtonElement>(".cg-ch").forEach((b) => (b.onclick = () => { F.chamber = b.dataset.v!; saveF(); reload(); }));
  el.querySelectorAll<HTMLButtonElement>(".cg-sd").forEach((b) => (b.onclick = () => { F.side = b.dataset.v!; saveF(); reload(); }));
  el.querySelectorAll<HTMLButtonElement>(".cg-p").forEach((b) => (b.onclick = () => { F.days = Number(b.dataset.d); saveF(); reload(); }));
  el.querySelector<HTMLButtonElement>(".cg-w")!.onclick = () => { F.watched = !F.watched; saveF(); reload(); };
  const q = el.querySelector<HTMLInputElement>(".cg-q")!;
  q.onkeydown = (e) => {
    if (e.key !== "Enter") return;
    const v = q.value.trim();
    F.symbol = ""; F.member = "";
    if (v && /^[A-Za-z.\-]{1,6}$/.test(v) && !v.includes(" ") && v === v.toUpperCase()) F.symbol = v;
    else F.member = v;
    reload();
  };

  const seq = ++pageSeq;
  const query: CongressQuery = { days: F.days, chamber: F.chamber, side: F.side, watched: F.watched, member: F.member || undefined, symbol: F.symbol || undefined, limit: 800 };
  let v: CongressView;
  try { v = await api.congress(query); } catch (e) { hooks.setStatus(`Congress trades: ${e}`); return; }
  if (seq !== pageSeq || !el.isConnected) return;

  const chips: string[] = [];
  if (F.member) chips.push(`<button class="tool on cg-x" data-x="member">MEMBER: ${esc(F.member)} ✕</button>`);
  if (F.symbol) chips.push(`<button class="tool on cg-x" data-x="symbol">SHARE: ${esc(F.symbol)} ✕</button><button class="tool cg-open" data-s="${esc(F.symbol)}">CHART ${esc(F.symbol)}</button>`);
  const bought = v.months.reduce((a, m) => a + m.bought, 0), sold = v.months.reduce((a, m) => a + m.sold, 0);
  el.querySelector(".cg-filter")!.innerHTML = `${chips.join("")}<span class="muted">${v.matched.toLocaleString()} trades · bought ~<span class="up">${usdShort(bought)}</span> · sold ~<span class="down">${usdShort(sold)}</span> (middle of each disclosed range)</span>`;

  const tally = (rows: CongressView["members"], kind: "m" | "s") =>
    rows.length
      ? `<table class="t"><thead><tr><th>${kind === "m" ? "MEMBER" : "SHARE"}</th><th class="num">TRADES</th><th class="num">BOUGHT~</th><th class="num">SOLD~</th><th>LAST</th><th>${kind === "m" ? "MOST TRADED" : "WHO"}</th></tr></thead><tbody>
        ${rows.map((r) => `<tr class="cg-${kind}" data-k="${esc(r.name)}"><td><b>${esc(r.name)}</b> <span class="muted">${esc(kind === "m" ? r.detail : r.detail.slice(0, 28))}</span></td><td class="num">${r.trades}</td><td class="num up">${usdShort(r.bought)}</td><td class="num down">${usdShort(r.sold)}</td><td class="muted">${shortDate(r.last)}</td><td class="muted cg-top">${esc(r.top.slice(0, 3).join(", "))}</td></tr>`).join("")}
      </tbody></table>`
      : `<div class="empty">—</div>`;

  el.querySelector(".cg-body")!.innerHTML = `
    <section class="pane cg-chart"><header><span class="code">MO</span><span class="title">BOUGHT AND SOLD BY MONTH (ESTIMATED $)</span></header><div class="body">${monthsChart(v)}</div></section>
    <div class="cg-cols">
      <section class="pane"><header><span class="code">WHO</span><span class="title">MEMBERS</span></header><div class="body">${tally(v.members, "m")}</div></section>
      <section class="pane"><header><span class="code">SH</span><span class="title">SHARES</span></header><div class="body">${tally(v.symbols, "s")}</div></section>
      <section class="pane cg-list"><header><span class="code">TR</span><span class="title">TRADES</span><span class="sp"></span><span class="muted">${v.trades.length < v.matched ? `newest ${v.trades.length} of ${v.matched}` : ""}</span></header><div class="body">${tradesTable(v.trades)}</div></section>
    </div>`;
  el.querySelector(".cg-foot")!.innerHTML = `${statusLine(v)} · Sources: House Clerk and Senate eFD disclosure sites; party from the public congress-legislators list. Trades are reported up to 45 days late; * = part of a holding.`;

  el.querySelectorAll<HTMLButtonElement>(".cg-x").forEach((b) => (b.onclick = () => { if (b.dataset.x === "member") F.member = ""; else F.symbol = ""; reload(); }));
  el.querySelectorAll<HTMLElement>("tr.cg-m").forEach((r) => (r.onclick = () => { F.member = r.dataset.k!; reload(); }));
  el.querySelectorAll<HTMLElement>("tr.cg-s").forEach((r) => (r.onclick = () => { F.symbol = r.dataset.k!; reload(); }));
  el.querySelectorAll<HTMLElement>(".cg-open").forEach((b) => (b.onclick = () => hooks.openSymbol(b.dataset.s!)));
  el.querySelectorAll<HTMLElement>(".cg-trades tr[data-s]").forEach((r) => {
    r.onclick = (e) => {
      const m = (e.target as HTMLElement).closest<HTMLElement>("[data-m]");
      if (m) { F.member = m.dataset.m!; F.symbol = ""; reload(); return; }
      F.symbol = r.dataset.s!; reload();
    };
    r.ondblclick = () => hooks.openSymbol(r.dataset.s!);
  });
  hooks.setStatus(`Congress: ${v.matched} trades. Click a member or share to filter; double-click a trade to open its chart.`);
}

// ── Workspace box ────────────────────────────────────────────────────────

export type BoxTab = "watch" | "this" | "all";
let boxTab = (localStorage.getItem("mm.cg.box") as BoxTab) || "watch";

/** The workspace box: latest trades in your watchlist shares, the share on screen, or all. */
export async function renderCongressBox(pane: HTMLElement, symbol: string, hooks: Hooks & { full: () => void }) {
  const head = pane.querySelector<HTMLElement>(":scope > header .cg-tabs");
  if (head) {
    head.innerHTML = ([["watch", "LIST"], ["this", symbol.length > 8 ? "THIS" : symbol], ["all", "ALL"]] as [BoxTab, string][]).map(([k, l]) => `<button class="tool ${boxTab === k ? "on" : ""}" data-t="${k}"${k === "watch" ? ` title="Shares on your watchlists"` : ""}>${esc(l)}</button>`).join("");
    head.querySelectorAll<HTMLButtonElement>("button").forEach((b) => (b.onclick = (e) => { e.stopPropagation(); boxTab = b.dataset.t as BoxTab; localStorage.setItem("mm.cg.box", boxTab); renderCongressBox(pane, symbol, hooks); }));
  }
  const body = pane.querySelector<HTMLElement>(".body")!;
  const q: CongressQuery = boxTab === "watch" ? { days: 365, watched: true, limit: 60 } : boxTab === "this" ? { days: 0, symbol, limit: 60 } : { days: 92, limit: 60 };
  let v: CongressView;
  try { v = await api.congress(q); } catch { body.innerHTML = `<div class="empty">Congress trades not available.</div>`; return; }
  if (!body.isConnected) return;
  const empty = v.status.trades === 0
    ? `Downloading Congress trade reports${v.status.waiting ? ` (${v.status.waiting} to go)` : ""}…`
    : boxTab === "watch" ? "No Congress trades in your watchlist shares in the last year." : boxTab === "this" ? `No Congress trades in ${esc(symbol)}.` : "No trades.";
  body.innerHTML = v.trades.length
    ? `<table class="t cg-box"><tbody>${v.trades.map((t) => `<tr data-s="${esc(t.symbol)}" title="${esc(t.member)} (${esc(t.chamber)} ${esc(t.party)}-${esc(t.state)}) ${t.side === "buy" ? "bought" : t.side === "sell" ? "sold" : "exchanged"} ${esc(t.asset)} ${esc(amountRange(t.low, t.high))} on ${t.traded}, reported ${t.filed}"><td class="muted">${shortDate(t.traded)}</td><td>${sideCell(t).replace(" BUY", "").replace(" SELL", "").replace(" EXCH", "")}</td><td><b>${esc(t.ticker)}</b></td><td class="cg-who">${esc(t.member)}${t.party ? ` <span class="muted">${esc(t.party)}</span>` : ""}</td><td class="num muted">${esc(amountRange(t.low, t.high))}</td></tr>`).join("")}</tbody></table>`
    : `<div class="empty">${empty}</div>`;
  body.querySelectorAll<HTMLElement>("tr[data-s]").forEach((r) => (r.onclick = () => hooks.openSymbol(r.dataset.s!)));
}

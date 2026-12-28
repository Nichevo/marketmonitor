// How much of each share has been sold short (page SHORT): for Australia from the table ASIC puts out
// for every trading day about four working days later, for US companies from Yahoo, new every two
// weeks. Also the figure beside a share's price.

import { api } from "./api";
import { ago, big, esc, tone } from "./fmt";
import { bare } from "./markets";
import { drawLines } from "./minekit";
import type { ShareShort, ShortRow, ShortView } from "./types";

type Hooks = { openSymbol: (s: string) => void; setStatus: (m: string) => void };

const SCOPES: [string, string, string][] = [
  ["top", "MOST SOLD SHORT", "The largest part of the company sold short"],
  ["up", "RISING", "Up half a point or more, the biggest rise first"],
  ["down", "FALLING", "Down half a point or more, the biggest fall first"],
  ["mine", "MY SHARES", "On your watchlists or the My shares page"],
];

const F = { market: localStorage.getItem("mm.short.market") ?? "us", scope: localStorage.getItem("mm.short.scope") ?? "top", words: "", symbol: "" };
const us = () => F.market === "us";

/** Reads a share after SHORT; without one the page opens on its list. As everywhere, a US share
 *  has no ending. */
export function shortFor(arg: string, resolve: (s: string) => string) {
  const a = arg.trim().toUpperCase();
  F.words = "";
  F.symbol = a ? resolve(a) : "";
  if (F.symbol) F.market = F.symbol.endsWith(".AX") ? "au" : "us";
}

const part = (x: number) => `${x.toFixed(x < 0.1 ? 2 : 1)}%`;
/** A change in points: more sold short is no good news for a holder, so up is red. */
const points = (x: number | null) => (x == null ? "—" : `${Math.abs(x) < 0.05 ? "" : x > 0 ? "+" : "−"}${Math.abs(x).toFixed(1)}`);
const mood = (x: number | null) => (x == null || Math.abs(x) < 0.05 ? "" : tone(-x));
const dayName = (d: number) => new Date(d * 86_400_000).toLocaleDateString("en-NZ", { timeZone: "UTC", day: "numeric", month: "long", year: "numeric" });

const place = (symbol: string) => (symbol.endsWith(".AX") ? "on the ASX" : "in the US");

function spark(trail: [number, number][]): string {
  if (trail.length < 2) return "";
  const w = 90, h = 16, top = Math.max(...trail.map((p) => p[1]), 0.1), a = trail[0][0], b = trail[trail.length - 1][0];
  const d = trail.map(([t, v], i) => `${i ? "L" : "M"}${(1 + ((t - a) / (b - a || 1)) * (w - 2)).toFixed(1)} ${(h - 1 - (v / top) * (h - 3)).toFixed(1)}`).join("");
  return `<svg class="sh-spark" width="${w}" height="${h}"><path d="${d}"/></svg>`;
}

/** The figure beside a share's price; a click opens its page. */
export function shortChip(x: ShareShort | null): string {
  if (!x) return "";
  const m = x.month;
  return `<button class="sh-chip" title="${esc(`${part(x.pct)} of its shares were sold short on ${dayName(x.day)}: number ${x.rank} of ${x.of} ${place(x.symbol)}${m == null ? "" : `, ${points(m)} points in a month`}. Click for its history (SHORT)`)}">short ${part(x.pct)}${m == null || Math.abs(m) < 0.05 ? "" : ` <span class="${mood(m)}">${points(m)}</span>`}</button>`;
}

function table(rows: ShortRow[]): string {
  const head = us() ? `<th class="num" title="Points more or fewer than in the report before, about two weeks">LAST REPORT</th><th class="num" title="Points more or fewer than two reports before">TWO BEFORE</th><th class="num" title="What the company is worth, in US dollars">VALUE</th>`
    : `<th class="num" title="Points more or fewer than a week before">WEEK</th><th class="num" title="Points more or fewer than a month before">MONTH</th><th class="num" title="The highest in these figures">HIGHEST</th>`;
  return `<table class="t sh-table"><thead><tr><th></th><th>SYM</th><th>COMPANY</th><th class="num" title="How much of the company is sold short">SOLD SHORT</th>${head}
    <th class="num" title="Days of ordinary trading the short sellers would need to buy them all back. ${us() ? "" : "Only for shares whose trading the app has"}">DAYS TO COVER</th><th>${us() ? "REPORTS" : "PAST YEAR"}</th></tr></thead><tbody>
    ${rows.map((r, i) => `<tr class="click ${r.symbol === F.symbol ? "sel" : ""}" data-s="${esc(r.symbol)}"><td class="muted num">${i + 1}</td><td><b>${esc(bare(r.symbol))}</b>${r.followed ? ` <span class="an-mine sh-mine" title="You follow it">●</span>` : ""}</td><td class="name">${esc(r.name)}</td>
      <td class="num"><b>${part(r.pct)}</b></td><td class="num ${mood(r.week)}">${points(r.week)}</td><td class="num ${mood(r.month)}">${points(r.month)}</td><td class="num muted">${us() ? (r.value == null ? "—" : big(r.value)) : part(r.high)}</td><td class="num">${r.cover == null ? "—" : r.cover.toFixed(1)}</td><td>${spark(r.trail)}</td></tr>`).join("")}</tbody></table>`;
}

function words(x: ShareShort): string {
  const out = [`<b>${part(x.pct)}</b> of ${esc(x.name || x.symbol)} was sold short on ${dayName(x.day)}. That is ${x.level}: number ${x.rank.toLocaleString("en-NZ")} of ${x.of.toLocaleString("en-NZ")} ${place(x.symbol)}.`];
  const [then, when] = x.month != null ? [x.month, "a month before"] : [x.week, "in the report before"];
  if (then != null) out.push(Math.abs(then) < 0.05 ? `It was the same ${when}.` : `It is <b class="${mood(then)}">${Math.abs(then).toFixed(1)} points ${then > 0 ? "more" : "less"}</b> than ${when}.`);
  if (x.cover != null) out.push(`At its usual trading, short sellers would need <b>${x.cover.toFixed(1)} days</b> to buy them all back.${x.cover >= 5 ? " That is long enough for good news to send the price up fast, as they all hurry to buy." : ""}`);
  return out.join(" ");
}

let redraw: (() => void) | null = null;
/** New figures have come. */
export const refreshShorts = () => redraw?.();
let seq = 0;

export async function renderShorts(el: HTMLElement, hooks: Hooks) {
  el.innerHTML = `<div class="cg-page sh-page">
    <div class="cg-bar"><span class="code">SH</span><b>SHORT SELLING</b><button class="tool sh-market" data-m="us">US</button><button class="tool sh-market" data-m="au">AUSTRALIA</button><span class="sep"></span>
      ${SCOPES.map(([v, l, t]) => `<button class="tool sh-scope" data-v="${v}" title="${esc(t)}">${l}</button>`).join("")}
      <span class="sp"></span><input class="cg-q sh-q" spellcheck="false" placeholder="any code or name…" value="${esc(F.words)}"></div>
    <div class="sh-cols"><section class="pane sh-list"><div class="body"><div class="empty">Loading…</div></div></section>
      <section class="pane sh-one"><header><span class="code">SS</span><span class="title sh-title">PICK A SHARE</span><span class="sp"></span><button class="sh-chart" hidden>CHART</button></header><div class="sh-graph"></div><div class="hl-read sh-read"></div></section></div>
    <div class="cg-foot muted"></div></div>`;
  const body = el.querySelector<HTMLElement>(".sh-list .body")!, foot = el.querySelector<HTMLElement>(".cg-foot")!, box = el.querySelector<HTMLInputElement>(".sh-q")!;
  const graph = el.querySelector<HTMLElement>(".sh-graph")!, read = el.querySelector<HTMLElement>(".sh-read")!, title = el.querySelector<HTMLElement>(".sh-title")!, chart = el.querySelector<HTMLButtonElement>(".sh-chart")!;
  const about = `<p class="muted">Selling short means borrowing a share, selling it, and hoping to buy it back for less. A lot of it, or a sharp rise, says that some professionals expect the price to fall. They are often early and sometimes wrong; part of it only covers another bet, such as on a takeover.</p>`;

  let draw = () => {};
  new ResizeObserver(() => draw()).observe(graph);
  const one = async (symbol: string) => {
    F.symbol = symbol;
    body.querySelectorAll<HTMLElement>("tr[data-s]").forEach((r) => r.classList.toggle("sel", r.dataset.s === symbol));
    const x = await api.shareShort(symbol).catch(() => null);
    if (F.symbol !== symbol || !graph.isConnected) return;
    chart.hidden = false;
    chart.onclick = () => hooks.openSymbol(symbol);
    title.textContent = `${bare(symbol)}${x?.name ? ` · ${x.name}` : ""}`;
    // The words first: the graph takes the room they leave.
    read.innerHTML = `${x ? `<p>${words(x)}</p>` : ""}${about}`;
    draw = () => {
      if (x && x.trail.length > 1) drawLines(graph, [["Sold short", x.trail, "m"]], { show: part, zero: "0%" });
      else graph.innerHTML = `<div class="empty">${x ? `One ${us() ? "report" : "day"} so far: more will come.` : "Nothing sold short in these figures."}</div>`;
    };
    draw();
  };

  const fill = async () => {
    const mine = ++seq;
    el.querySelectorAll<HTMLButtonElement>(".sh-scope").forEach((b) => b.classList.toggle("on", !F.words && b.dataset.v === F.scope));
    el.querySelectorAll<HTMLButtonElement>(".sh-market").forEach((b) => b.classList.toggle("on", b.dataset.m === F.market));
    let v: ShortView;
    try {
      v = await api.shortSelling({ market: F.market, scope: F.scope, words: F.words });
    } catch (e) {
      if (mine === seq && body.isConnected) body.innerHTML = `<div class="empty">${esc(e)}</div>`;
      return;
    }
    if (mine !== seq || !body.isConnected) return;
    const none = v.day == null ? `${us() ? "The" : "ASIC's"} figures couldn't be read${v.note ? `: ${esc(v.note)}` : ""}. They will be tried again ${us() ? "within the hour" : "in ten minutes"}.`
      : F.words ? "Nothing fits those words." : F.scope === "mine" ? `None of your shares ${us() ? "in the US" : "on the ASX"} is in these figures. A share counts when it is on a watchlist or the My shares page.` : "None now.";
    body.innerHTML = v.rows.length ? table(v.rows) : `<div class="empty">${none}</div>`;
    body.querySelectorAll<HTMLElement>("tr[data-s]").forEach((r) => { r.onclick = () => one(r.dataset.s!); r.ondblclick = () => hooks.openSymbol(r.dataset.s!); });
    const from = us() ? `From the US exchanges by way of Yahoo, for ${dayName(v.day ?? 0)}: new every two weeks, about ten days late. Companies worth over US$300 million. Yahoo gives only the newest report, so the app keeps the past itself from the first one it reads.`
      : `From ASIC, for ${dayName(v.day ?? 0)}: the figures come out about four working days late.${v.since != null && (v.day ?? 0) - v.since < 300 ? " The rest of the past year is still coming in." : ""}`;
    foot.textContent = v.day == null ? "" : `${v.matched > v.rows.length ? `First ${v.rows.length} of ${v.matched.toLocaleString("en-NZ")}. ` : ""}${from}${v.read ? ` Looked for new ones ${ago(v.read)}.` : ""} Click a share for its history, twice for its chart. An alert when more is sold short: ALERT page.`;
    hooks.setStatus(v.day == null ? "" : `${v.of.toLocaleString("en-NZ")} ${us() ? "US companies" : "Australian shares"} have some sold short.`);
    const first = F.symbol || v.rows[0]?.symbol;
    if (first) one(first);
    else read.innerHTML = about;
  };
  redraw = () => { if (body.isConnected) fill(); };
  el.querySelectorAll<HTMLButtonElement>(".sh-scope").forEach((b) => (b.onclick = () => {
    F.scope = b.dataset.v!;
    F.words = box.value = "";
    F.symbol = "";
    localStorage.setItem("mm.short.scope", F.scope);
    fill();
  }));
  el.querySelectorAll<HTMLButtonElement>(".sh-market").forEach((b) => (b.onclick = () => {
    F.market = b.dataset.m!;
    F.symbol = "";
    localStorage.setItem("mm.short.market", F.market);
    body.innerHTML = `<div class="empty">Loading…${us() ? " The first time takes ten seconds or so." : ""}</div>`;
    fill();
  }));
  let typing = 0;
  box.oninput = () => { clearTimeout(typing); typing = window.setTimeout(() => { F.words = box.value.trim(); F.symbol = ""; fill(); }, 250); };
  await fill();
}

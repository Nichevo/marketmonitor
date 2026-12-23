// Markets taken apart. MKT: the companies in an index, how much each weighs, how far it moved
// over a period and how much of the index's move it explains. SECT: the same by sector, with the
// companies in a sector and the private companies beside them.

import { api } from "./api";
import { ago, dateStr, esc, pct, price, tone, usdShort } from "./fmt";
import { drawContrib } from "./contrib";
import { drawSwarm } from "./swarm";
import type { GridRow, MarketName, MarketView, MemberRow, PrivateRow, PrivateView, SectorSum } from "./types";

/** The pages that share a market and a period. */
export type MarketPage = "mkt" | "heat" | "value" | "sect" | "race" | "health" | "rot" | "find";
export type Hooks = { openSymbol: (s: string) => void; setStatus: (m: string) => void; show: (page: MarketPage) => void };

export const PERIODS = ["1D", "1W", "1M", "3M", "6M", "YTD", "1Y", "3Y", "5Y"];
export const PERIOD_WORDS: Record<string, string> = { "1D": "today", "1W": "over a week", "1M": "over a month", "3M": "over 3 months", "6M": "over 6 months", YTD: "this year", "1Y": "over a year", "3Y": "over 3 years", "5Y": "over 5 years" };

/** Kept between visits, and shared by the pages. */
export const M = {
  market: localStorage.getItem("mm.mk.market") ?? "^NZ50",
  period: localStorage.getItem("mm.mk.period") ?? "1D",
  sort: localStorage.getItem("mm.mk.sort") ?? "contribution",
  dir: Number(localStorage.getItem("mm.mk.dir") ?? -1),
  /** Sector the Markets page is narrowed to. */
  only: "",
  /** Sector open on the Sectors page. */
  sector: localStorage.getItem("mm.mk.sector") ?? "",
  find: "",
  /** Sectors drawn as a swarm of companies instead of tables. */
  swarm: localStorage.getItem("mm.mk.swarm") === "1",
  /** What moved the market: bars by company or by sector, or a list. */
  push: (localStorage.getItem("mm.mk.push") ?? "company") as "company" | "sector" | "list",
};
export function save() {
  localStorage.setItem("mm.mk.market", M.market);
  localStorage.setItem("mm.mk.period", M.period);
  localStorage.setItem("mm.mk.sort", M.sort);
  localStorage.setItem("mm.mk.dir", String(M.dir));
  localStorage.setItem("mm.mk.sector", M.sector);
  localStorage.setItem("mm.mk.swarm", M.swarm ? "1" : "0");
  localStorage.setItem("mm.mk.push", M.push);
}

/** Choose the market for the next visit. False when it isn't one that can be taken apart. */
export async function pickMarket(symbol: string): Promise<boolean> {
  const s = ({ "ES=F": "^GSPC", "NQ=F": "^NDX" } as Record<string, string>)[symbol] ?? symbol;
  if (!(await names()).some((n) => n.symbol === s)) return false;
  M.market = s;
  M.only = "";
  save();
  return true;
}

let nameList: MarketName[] | null = null;
export const names = async () => (nameList ??= await api.marketNames());

/** A ticker without its exchange ending. */
export const bare = (s: string) => s.replace(/\.(NZ|AX|L|T|HK|KS|TW|SS|SZ|NS|DE|PA|AS|MI|MC|BR|HE)$/, "");
export const p1 = (x: number | null | undefined, d = 1) => pct(x == null ? null : x * 100, d);
export const t1 = (x: number | null | undefined) => tone(x == null ? null : x * 100);
/** Percentage points: "+0.47". */
export const pts = (x: number | null) => (x == null ? "—" : pct(x * 100, 2).replace("%", ""));
/** A share of the whole, without a sign. */
export const share = (x: number) => (x * 100 >= 0.005 ? `${(x * 100).toFixed(x >= 0.1 ? 1 : 2)}%` : "—");
const SIGN: Record<string, string> = { USD: "$", NZD: "$", AUD: "$", GBP: "£", EUR: "€", JPY: "¥", CNY: "¥", HKD: "$", TWD: "$", INR: "₹", KRW: "₩" };
export function money(x: number | null | undefined, cur?: string | null): string {
  if (x == null || !isFinite(x) || x === 0) return "—";
  const a = Math.abs(x);
  const s = a >= 999.5e9 ? `${(a / 1e12).toFixed(2)}T` : a >= 999.5e6 ? `${(a / 1e9).toFixed(a >= 1e11 ? 0 : 1)}B` : `${(a / 1e6).toFixed(0)}M`;
  return `${x < 0 ? "−" : ""}${SIGN[cur ?? ""] ?? ""}${s}`;
}
const moneyChange = (x: number, cur?: string | null) => (x > 0 ? "+" : "") + money(x, cur);

/** A bar growing right (green) or left (orange) from the middle. */
export function bar(x: number | null, top: number): string {
  const w = x == null || !top ? 0 : Math.min(50, (Math.abs(x) / top) * 50);
  return `<span class="mk-bar"><i class="${(x ?? 0) >= 0 ? "u" : "d"}" style="width:${w.toFixed(1)}%"></i></span>`;
}
/** Where a price sits in its year: low on the left, high on the right. The mark turns green within
    a twentieth of the high and orange within a twentieth of the low. */
export const range52 = (place: number, wide = "") => `<span class="mk-52 ${wide}"><i class="${place >= 0.95 ? "u" : place <= 0.05 ? "d" : ""}" style="left:${(place * 100).toFixed(0)}%"></i></span>`;
/** Risers against fallers as one split bar. */
export function breadth(up: number, down: number): string {
  const n = up + down;
  return n ? `<span class="mk-br" title="${up} up, ${down} down"><i style="width:${((up / n) * 100).toFixed(0)}%"></i></span><span class="up">${up}</span>/<span class="down">${down}</span>` : "—";
}

const TABS: [MarketPage, string, string][] = [
  ["mkt", "COMPANIES", "The companies in this market and what moved it (MKT)"],
  ["heat", "HEAT MAP", "Every company as a box: size is weight, colour is its move (HEAT)"],
  ["value", "VALUE MAP", "Every company by its P/E and expected growth: cheap and growing in one corner (VALUE)"],
  ["sect", "SECTORS", "Sector totals, their companies, and private ones (SECT)"],
  ["race", "RACE", "How the sectors have changed places (RACE)"],
  ["health", "HEALTH", "How many companies are behind the move (HEALTH)"],
  ["rot", "ROTATION", "Which sectors are gaining or losing ground (ROT)"],
  ["find", "FIND", "Look through every company in every market (FIND)"],
];
export const tabs = (page: MarketPage) => `<span class="mk-tabs">${TABS.map(([k, n, help]) => `<button class="tool mk-tab ${k === page ? "on" : ""}" data-t="${k}" title="${help}">${n}</button>`).join("")}</span>`;
export function bindTabs(el: HTMLElement, hooks: Hooks) {
  el.querySelectorAll<HTMLButtonElement>(".mk-tab").forEach((b) => (b.onclick = () => hooks.show(b.dataset.t as MarketPage)));
}

/** Tabs, markets and (unless `periods` is off) periods. */
export function toolbar(page: MarketPage, list: MarketName[], periods = true): string {
  return `<div class="cg-bar">${tabs(page)}<span class="sep"></span>
      ${list.map((n) => `<button class="tool mk-m ${n.symbol === M.market ? "on" : ""}" data-m="${esc(n.symbol)}">${esc(n.label)}</button>`).join("")}</div>
    <div class="cg-bar">${periods ? `${PERIODS.map((p) => `<button class="tool mk-p ${p === M.period ? "on" : ""}" data-p="${p}">${p}</button>`).join("")}<span class="sep"></span>` : ""}
      <button class="tool mk-chart" title="Open this index in the chart studio">CHART</button>
      <span class="mk-sum"></span></div>`;
}

export function bindToolbar(el: HTMLElement, hooks: Hooks, redraw: () => void) {
  bindTabs(el, hooks);
  el.querySelectorAll<HTMLButtonElement>(".mk-m").forEach((b) => (b.onclick = () => { M.market = b.dataset.m!; M.only = ""; save(); redraw(); }));
  el.querySelectorAll<HTMLButtonElement>(".mk-p").forEach((b) => (b.onclick = () => { M.period = b.dataset.p!; save(); redraw(); }));
  el.querySelector<HTMLButtonElement>(".mk-chart")!.onclick = () => hooks.openSymbol(M.market);
}

/** The index's move, breadth and size in one line. */
export function summary(v: MarketView): string {
  const t = v.total;
  return `<b>${esc(v.label)}</b> ${price(v.index_price)} <b class="${t1(v.index_change)}">${p1(v.index_change, 2)}</b> <span class="muted">${PERIOD_WORDS[v.period]}</span>
    <span class="sep"></span><span class="muted" title="Every company counting the same, whatever its size">average company</span> <span class="${t1(v.average)}">${p1(v.average, 2)}</span>
    <span class="sep"></span><span>${breadth(t.up, t.down)}</span>
    <span class="sep"></span><span class="muted" title="How much of the index its ten biggest companies make up">top 10</span> ${share(v.top10)}
    <span class="sep"></span><span class="muted">worth</span> ${money(t.value, v.currency)} <span class="${tone(t.value_change)}">${t.change == null ? "" : moneyChange(t.value_change, v.currency)}</span>`;
}

export function foot(v: MarketView): string {
  return `${v.error ? `<span class="err">⚠ Latest download failed (${esc(v.error.slice(0, 90))}); showing prices from ${ago(v.quotes_at)}.</span> ` : `Prices ${ago(v.quotes_at)}. `}${v.notes.map(esc).join(" ")}`;
}

// ── Members table ────────────────────────────────────────────────────────

interface Col { key: string; head: string; help: string; get: (m: MemberRow) => number | string | null; show: (m: MemberRow, top: number) => string; cls?: string }
const COLS: Col[] = [
  { key: "symbol", head: "SYM", help: "Ticker", get: (m) => m.symbol, show: (m) => `<b>${esc(bare(m.symbol))}</b>` },
  { key: "name", head: "COMPANY", help: "Company", get: (m) => m.name, show: (m) => esc(m.name), cls: "name" },
  { key: "sector", head: "SECTOR", help: "Sector", get: (m) => m.sector, show: (m) => esc(m.sector), cls: "name" },
  { key: "price", head: "PRICE", help: "Latest price", get: (m) => m.price, show: (m) => price(m.price), cls: "num" },
  { key: "change", head: "CHANGE", help: "Price change over the period", get: (m) => m.change, show: (m) => (m.change == null ? `<span class="muted" title="Not listed at the start of the period">new</span>` : `<span class="${t1(m.change)}">${p1(m.change, 2)}</span>`), cls: "num" },
  { key: "weight", head: "WEIGHT", help: "How much of the index it makes up. • = a real weight from an index fund; the others are estimated from company size", get: (m) => m.weight, show: (m) => `${m.weight_known ? `<span class="muted">•</span>` : ""}${share(m.weight)}`, cls: "num" },
  { key: "contribution", head: "ADDED (PTS)", help: "How many percentage points it added to, or took off, the index's move: its weight at the start times its change", get: (m) => m.contribution, show: (m, top) => `${bar(m.contribution, top)}<span class="${t1(m.contribution)}">${pts(m.contribution)}</span>`, cls: "num" },
  { key: "value", head: "VALUE", help: "What the whole company is worth. ° = mainly listed in another country", get: (m) => m.value, show: (m) => `${m.elsewhere ? `<span class="muted">°</span>` : ""}${money(m.value, m.currency === "GBp" ? "GBP" : m.currency)}`, cls: "num" },
  { key: "pe", head: "P/E", help: "Price against profit over the last 12 months", get: (m) => m.pe, show: (m) => (m.pe == null ? "—" : m.pe.toFixed(1)), cls: "num" },
  { key: "forward_pe", head: "FWD P/E", help: "Price against the profit analysts expect in the next financial year", get: (m) => m.forward_pe, show: (m) => (m.forward_pe == null ? "—" : m.forward_pe.toFixed(1)), cls: "num" },
  { key: "dividend_yield", head: "YIELD", help: "Dividends over a year against the price", get: (m) => m.dividend_yield, show: (m) => (m.dividend_yield ? share(m.dividend_yield) : "—"), cls: "num" },
  { key: "place52", head: "52W", help: "Where the price sits between its lowest (left) and highest (right) of the last year", get: (m) => m.place52, show: (m) => (m.place52 == null ? "—" : range52(m.place52)) },
  { key: "vs200", head: "VS 200D", help: "Price against its average of the last 200 days", get: (m) => m.vs200, show: (m) => `<span class="${t1(m.vs200)}">${p1(m.vs200)}</span>`, cls: "num" },
  { key: "rating", head: "ANALYSTS", help: "Analysts' average view", get: (m) => m.rating, show: (m) => esc(m.rating ?? "—"), cls: "name" },
];

function sorted<T>(rows: T[], get: (r: T) => number | string | null, dir: number): T[] {
  return [...rows].sort((a, b) => {
    const x = get(a), y = get(b);
    // Blanks go last whichever way it is sorted.
    if (x == null || y == null) return x == null && y == null ? 0 : x == null ? 1 : -1;
    return (typeof x === "string" ? x.localeCompare(String(y)) : x - Number(y)) * dir;
  });
}

function membersTable(rows: MemberRow[], hide: string[] = []): string {
  if (!rows.length) return `<div class="empty">No companies match.</div>`;
  const cols = COLS.filter((c) => !hide.includes(c.key));
  const col = cols.find((c) => c.key === M.sort) ?? cols.find((c) => c.key === "contribution")!;
  const top = Math.max(...rows.map((m) => Math.abs(m.contribution ?? 0)));
  return `<table class="t mk-members"><thead><tr>${cols.map((c) => `<th class="mk-th ${c.cls === "num" ? "num" : ""}" data-k="${c.key}" title="${esc(c.help)}. Click to sort">${c.head}${c === col ? (M.dir > 0 ? " ▴" : " ▾") : ""}</th>`).join("")}</tr></thead><tbody>
    ${sorted(rows, col.get, M.dir).map((m) => `<tr class="click" data-s="${esc(m.symbol)}" title="${esc(m.name)}${m.industry ? ` · ${esc(m.industry)}` : ""}. Click for its chart; right-click for company details">${cols.map((c) => `<td class="${c.cls ?? ""}">${c.show(m, top)}</td>`).join("")}</tr>`).join("")}</tbody></table>`;
}

function bindMembers(root: HTMLElement, hooks: Hooks, redraw: () => void) {
  root.querySelectorAll<HTMLElement>(".mk-members .mk-th").forEach((h) => (h.onclick = () => {
    const k = h.dataset.k!;
    if (M.sort === k) M.dir = -M.dir;
    else { M.sort = k; M.dir = ["symbol", "name", "sector", "rating"].includes(k) ? 1 : -1; }
    save();
    redraw();
  }));
  root.querySelectorAll<HTMLElement>("tr[data-s]").forEach((r) => (r.onclick = () => hooks.openSymbol(r.dataset.s!)));
}

// ── Keeping a page fresh ─────────────────────────────────────────────────

let seq = 0;
let timer = 0;

/** Loads, draws, and does it again each minute while the page is on screen. */
export function keep(el: HTMLElement, page: string, load: () => Promise<() => void>, hooks: { setStatus: (m: string) => void }) {
  const my = ++seq;
  clearTimeout(timer);
  const alive = () => my === seq && !!el.querySelector(page);
  const go = async (first: boolean) => {
    try {
      const draw = await load();
      if (!alive()) return;
      const at = new Map([...el.querySelectorAll<HTMLElement>("[data-keep]")].map((b) => [b.dataset.keep, b.scrollTop]));
      draw();
      if (!first) el.querySelectorAll<HTMLElement>("[data-keep]").forEach((b) => (b.scrollTop = at.get(b.dataset.keep) ?? 0));
    } catch (e) {
      if (!alive()) return;
      if (first) el.querySelector(".mk-body")!.innerHTML = `<div class="empty">Could not load this: ${esc(e)}. It will be tried again in a minute.</div>`;
      hooks.setStatus(String(e));
    }
    if (alive()) timer = window.setTimeout(() => alive() && go(false), 60_000);
  };
  go(true);
}

// ── Markets page ─────────────────────────────────────────────────────────

export async function renderMarketPage(el: HTMLElement, hooks: Hooks) {
  const list = await names();
  const label = list.find((n) => n.symbol === M.market)?.label ?? M.market;
  M.find = "";
  el.innerHTML = `<div class="cg-page mk-page">${toolbar("mkt", list)}
    <div class="mk-body mk-two"><div class="empty">Loading the companies in the ${esc(label)}… The first time takes up to half a minute.</div></div><div class="cg-foot muted"></div></div>`;
  const again = () => renderMarketPage(el, hooks);
  bindToolbar(el, hooks, again);
  keep(el, ".mk-page", async () => {
    const v = await api.marketView(M.market, M.period);
    return () => {
      el.querySelector(".mk-sum")!.innerHTML = summary(v);
      el.querySelector(".cg-foot")!.innerHTML = foot(v);
      drawMarket(el, v, hooks);
      hooks.setStatus(`${v.label}: ${v.members.length} companies, ${v.total.up} up and ${v.total.down} down ${PERIOD_WORDS[v.period]}.`);
    };
  }, hooks);
}

function pushers(v: MarketView): string {
  const has = v.members.filter((m) => m.contribution != null);
  if (!has.length) return `<div class="empty">No price changes for this period.</div>`;
  const best = sorted(has, (m) => m.contribution, -1);
  const up = best.filter((m) => m.contribution! > 0).slice(0, 10), down = best.filter((m) => m.contribution! < 0).slice(-10).reverse();
  const top = Math.max(...has.map((m) => Math.abs(m.contribution!)));
  const sum = (r: MemberRow[]) => r.reduce((a, m) => a + m.contribution!, 0);
  const row = (m: MemberRow) => `<tr class="click" data-s="${esc(m.symbol)}" title="${esc(m.name)}: weight ${share(m.weight)}"><td class="sym">${esc(bare(m.symbol))}</td><td class="name">${esc(m.name)}</td><td class="num ${t1(m.change)}">${p1(m.change)}</td><td class="num">${bar(m.contribution, top)}<span class="${t1(m.contribution)}">${pts(m.contribution)}</span></td></tr>`;
  const part = (title: string, r: MemberRow[]) => `<tr class="grp"><td colspan="4">${title}${r.length ? ` · ${pts(sum(r))} points together` : ""}</td></tr>${r.map(row).join("") || `<tr><td colspan="4" class="muted">None</td></tr>`}`;
  return `<table class="t"><tbody>${part("PUSHED IT UP MOST", up)}${part("PULLED IT DOWN MOST", down)}</tbody></table>`;
}

const PUSH: ["company" | "sector" | "list", string, string][] = [
  ["company", "BARS", "How the biggest risers and fallers add up to the index's move (CONTRIB)"],
  ["sector", "BY SECTOR", "How the sectors add up to the index's move"],
  ["list", "LIST", "The ten biggest pushes up and down, as a table"],
];

function drawMarket(el: HTMLElement, v: MarketView, hooks: Hooks) {
  const top = Math.max(...v.sectors.map((s) => Math.abs(s.contribution ?? 0)));
  if (M.only && !v.sectors.some((s) => s.sector === M.only)) M.only = "";
  const body = el.querySelector<HTMLElement>(".mk-body")!;
  body.innerHTML = `<div class="mk-col">
      <section class="pane mk-grow"><header><span class="code">+−</span><span class="title">WHAT MOVED THE ${esc(v.label.toUpperCase())}</span><span class="sp"></span>${PUSH.map(([k, n, help]) => `<button class="tool mk-push ${M.push === k ? "on" : ""}" data-p="${k}" title="${help}">${n}</button>`).join("")}</header><div class="mk-pushed"></div></section>
      <section class="pane mk-grow"><header><span class="code">SE</span><span class="title">SECTORS</span><span class="sp"></span><span class="muted">click to narrow the list</span></header><div class="body" data-keep="sect">
        <table class="t"><thead><tr><th>SECTOR</th><th class="num">WEIGHT</th><th class="num">CHANGE</th><th class="num">ADDED (PTS)</th><th class="num">UP/DOWN</th></tr></thead><tbody>
        ${v.sectors.map((s) => `<tr class="click mk-only ${M.only === s.sector ? "sel" : ""}" data-k="${esc(s.sector)}"><td>${esc(s.sector)}</td><td class="num">${share(s.weight)}</td><td class="num ${t1(s.change)}">${p1(s.change, 2)}</td><td class="num">${bar(s.contribution, top)}<span class="${t1(s.contribution)}">${pts(s.contribution)}</span></td><td class="num">${breadth(s.up, s.down)}</td></tr>`).join("")}
        </tbody></table></div></section></div>
    <section class="pane"><header><span class="code">CO</span><span class="title">COMPANIES</span><span class="mk-n muted"></span><span class="sp"></span><input class="mk-find" placeholder="find a company…" value="${esc(M.find)}"/></header><div class="body mk-list" data-keep="list"></div></section>`;
  const list = body.querySelector<HTMLElement>(".mk-list")!;
  const drawList = () => {
    const f = M.find.toLowerCase();
    const rows = v.members.filter((m) => (!M.only || m.sector === M.only) && (!f || `${m.symbol} ${m.name} ${m.industry ?? ""}`.toLowerCase().includes(f)));
    list.innerHTML = membersTable(rows, M.only ? ["sector"] : []);
    const n = body.querySelector<HTMLElement>(".mk-n")!;
    n.innerHTML = M.only ? `${rows.length} in ${esc(M.only)} <button class="tool mk-all">ALL ✕</button>` : `${rows.length}`;
    const all = n.querySelector<HTMLButtonElement>(".mk-all");
    if (all) all.onclick = () => { M.only = ""; mark(); drawList(); };
    bindMembers(list, hooks, drawList);
  };
  const only = (k: string) => { M.only = M.only === k ? "" : k; mark(); drawList(); };
  const drawPush = () => {
    body.querySelectorAll<HTMLElement>(".mk-push").forEach((b) => b.classList.toggle("on", b.dataset.p === M.push));
    // Taken afresh each time, so a chart left behind stops redrawing.
    const old = body.querySelector<HTMLElement>(".mk-pushed")!, at = document.createElement("div");
    old.replaceWith(at);
    if (M.push === "list") {
      at.className = "body mk-pushed";
      at.dataset.keep = "push";
      at.innerHTML = pushers(v);
      at.querySelectorAll<HTMLElement>("tr[data-s]").forEach((r) => (r.onclick = () => hooks.openSymbol(r.dataset.s!)));
      return;
    }
    at.className = "hl-chart mk-pushed";
    const by = M.push, draw = () => at.isConnected && drawContrib(at, v, by, { open: hooks.openSymbol, pick: only });
    draw();
    new ResizeObserver(draw).observe(at);
  };
  body.querySelectorAll<HTMLButtonElement>(".mk-push").forEach((b) => (b.onclick = () => { M.push = b.dataset.p as typeof M.push; save(); drawPush(); }));
  const mark = () => body.querySelectorAll<HTMLElement>(".mk-only").forEach((r) => r.classList.toggle("sel", r.dataset.k === M.only));
  body.querySelectorAll<HTMLElement>(".mk-only").forEach((r) => (r.onclick = () => only(r.dataset.k!)));
  const find = body.querySelector<HTMLInputElement>(".mk-find")!;
  find.oninput = () => { M.find = find.value; drawList(); };
  drawPush();
  drawList();
}

// ── Sectors page ─────────────────────────────────────────────────────────

const NO_PRIVATE: PrivateView = { companies: [], sectors: [], total: { sector: "", count: 0, weight: 0, change: null, contribution: null, up: 0, down: 0, value: 0, value_change: 0, best: null, worst: null }, fetched_at: 0, error: null };

export async function renderSectorPage(el: HTMLElement, hooks: Hooks) {
  const list = await names();
  el.innerHTML = `<div class="cg-page mk-page">${toolbar("sect", list)}
    <div class="mk-body mk-half"><div class="empty">Loading sectors… The first time takes up to half a minute.</div></div><div class="cg-foot muted"></div></div>`;
  bindToolbar(el, hooks, () => renderSectorPage(el, hooks));
  keep(el, ".mk-page", async () => {
    const v = await api.marketView(M.market, M.period);
    const [priv, grid, lists] = await Promise.all([api.privateMarket(M.period).catch((e) => ({ ...NO_PRIVATE, error: String(e) })), api.sectorGrid(M.period).catch(() => [] as GridRow[]), api.watchlists().catch(() => [])]);
    const watched = new Set(lists.flatMap((l) => l.items.map((i) => i.symbol)));
    return () => {
      el.querySelector(".mk-sum")!.innerHTML = summary(v);
      el.querySelector(".cg-foot")!.innerHTML = `${foot(v)} ${priv.error ? `<span class="err">⚠ Private companies: ${esc(priv.error.slice(0, 90))}</span> ` : ""}Private companies: about a hundred, mostly in the US, that Yahoo gives an estimated share price from private share sales and funding rounds. Those prices change rarely and can be well out; values are in US dollars.`;
      drawSectors(el, v, priv, grid, watched, hooks);
      hooks.setStatus(`${v.label}: ${v.sectors.length} sectors ${PERIOD_WORDS[v.period]}. Click a sector for its companies.`);
    };
  }, hooks);
}

function sectorTable(v: MarketView, priv: PrivateView): string {
  const top = Math.max(...v.sectors.map((s) => Math.abs(s.change ?? 0)));
  const who = (i: number | null) => (i == null ? "—" : `${esc(bare(v.members[i].symbol))} <span class="${t1(v.members[i].change)}">${p1(v.members[i].change, 0)}</span>`);
  const pr = new Map(priv.sectors.map((s) => [s.sector, s]));
  const onlyPrivate = priv.sectors.filter((s) => !v.sectors.some((x) => x.sector === s.sector));
  const p = (s?: SectorSum) => `<td class="num mk-pv">${s?.count ?? "—"}</td><td class="num">${s ? money(s.value, "USD") : "—"}</td><td class="num ${t1(s?.change)}">${p1(s?.change)}</td>`;
  const row = (s: SectorSum) => `<tr class="click mk-sec ${s.sector === M.sector ? "sel" : ""}" data-k="${esc(s.sector)}"><td><b>${esc(s.sector)}</b> <span class="muted">${s.count}</span></td><td class="num">${bar(s.change, top)}<span class="${t1(s.change)}">${p1(s.change, 2)}</span></td><td class="num ${t1(s.contribution)}">${pts(s.contribution)}</td><td class="num">${share(s.weight)}</td><td class="num">${money(s.value, v.currency)}</td><td class="num ${tone(s.value_change)}">${s.change == null ? "—" : moneyChange(s.value_change, v.currency)}</td><td class="num">${breadth(s.up, s.down)}</td><td class="mk-w">${who(s.best)}</td><td class="mk-w">${s.count > 1 ? who(s.worst) : "—"}</td>${p(pr.get(s.sector))}</tr>`;
  return `<table class="t"><thead><tr class="mk-over"><th colspan="9">LISTED: ${esc(v.label.toUpperCase())}</th><th colspan="3" class="mk-pv">PRIVATE</th></tr>
    <tr><th>SECTOR</th><th class="num" title="Its companies' combined move, the bigger counting for more">CHANGE</th><th class="num" title="Percentage points it added to the index's move">ADDED</th><th class="num" title="Share of the index">WEIGHT</th><th class="num" title="What its companies are worth together">VALUE</th><th class="num" title="Value gained or lost over the period">GAINED</th><th class="num">UP/DOWN</th><th>BEST</th><th>WORST</th><th class="num mk-pv" title="Private companies in this line of business">COS</th><th class="num">VALUE</th><th class="num">CHANGE</th></tr></thead><tbody>
    ${sorted(v.sectors, (s) => s.change, -1).map(row).join("")}
    ${onlyPrivate.map((s) => `<tr class="click mk-sec ${s.sector === M.sector ? "sel" : ""}" data-k="${esc(s.sector)}"><td><b>${esc(s.sector)}</b></td><td colspan="8" class="muted">private only</td>${p(s)}</tr>`).join("")}
    <tr class="mk-total"><td><b>All</b> <span class="muted">${v.total.count}</span></td><td class="num ${t1(v.total.change)}">${p1(v.total.change, 2)}</td><td class="num ${t1(v.total.contribution)}">${pts(v.total.contribution)}</td><td></td><td class="num">${money(v.total.value, v.currency)}</td><td class="num ${tone(v.total.value_change)}">${moneyChange(v.total.value_change, v.currency)}</td><td class="num">${breadth(v.total.up, v.total.down)}</td><td class="mk-w">${who(v.total.best)}</td><td class="mk-w">${who(v.total.worst)}</td>${p(priv.total.count ? priv.total : undefined)}</tr>
    </tbody></table>`;
}

/** Sectors down the side, markets across the top, each square shaded by its move. */
function gridTable(grid: GridRow[], order: string[]): string {
  if (!grid.length) return `<div class="empty">Fills in as markets download.</div>`;
  const all = grid.flatMap((g) => g.sectors.map((s) => Math.abs(s[1] ?? 0))).sort((a, b) => a - b);
  // Shade against a high but not extreme move, so one wild sector doesn't wash out the rest.
  const top = all[Math.floor(all.length * 0.9)] || 0.01;
  const cell = (x: number | null | undefined, attrs = "") => {
    if (x == null) return `<td class="num muted"${attrs}>—</td>`;
    const a = (Math.min(1, Math.abs(x) / top) * 0.38).toFixed(2);
    return `<td class="num"${attrs} style="background:rgba(${x >= 0 ? "10,122,61" : "194,65,12"},${a})">${p1(x)}</td>`;
  };
  const sectors = [...new Set([...order, ...grid.flatMap((g) => g.sectors.map((s) => s[0]))])].filter((s) => s !== "Other");
  return `<table class="t mk-grid"><thead><tr><th>SECTOR</th>${grid.map((g) => `<th class="num mk-gm ${g.symbol === M.market ? "on" : ""}" data-m="${esc(g.symbol)}" title="Prices ${ago(g.quotes_at)}. Click to open">${esc(g.label.replace(/ \(.*\)/, ""))}</th>`).join("")}</tr></thead><tbody>
    <tr class="mk-total"><td><b>Whole market</b></td>${grid.map((g) => cell(g.change)).join("")}</tr>
    ${sectors.map((s) => `<tr><td>${esc(s)}</td>${grid.map((g) => cell(g.sectors.find((x) => x[0] === s)?.[1], ` data-m="${esc(g.symbol)}" data-k="${esc(s)}"`)).join("")}</tr>`).join("")}</tbody></table>`;
}

function privateTable(rows: PrivateRow[]): string {
  if (!rows.length) return `<div class="empty">No private companies with an estimated price in this sector.</div>`;
  return `<table class="t"><thead><tr><th>COMPANY</th><th>BUSINESS</th><th class="num" title="Estimated value of the whole company">VALUE</th><th class="num" title="Change in the estimated share price">CHANGE</th><th class="num" title="Estimated share price">PRICE</th><th class="num" title="Raised in its latest funding round">LAST ROUND</th><th>WHEN</th><th class="num" title="Raised in all rounds">RAISED</th></tr></thead><tbody>
    ${rows.map((c) => `<tr class="click" data-s="${esc(c.symbol)}" title="${esc(c.symbol)}. Click for the chart of its estimated price"><td><b>${esc(c.name)}</b></td><td class="name">${esc(c.business || "—")}</td><td class="num">${money(c.valuation, "USD")}</td><td class="num ${t1(c.change)}">${p1(c.change)}</td><td class="num">${price(c.price)}</td><td class="num">${c.round_amount ? usdShort(c.round_amount) : "—"} <span class="muted">${esc((c.round_class ?? "").replace("Series ", ""))}</span></td><td class="muted">${c.round_date ? dateStr(c.round_date) : "—"}</td><td class="num">${c.raised_total ? usdShort(c.raised_total) : "—"}</td></tr>`).join("")}</tbody></table>`;
}

function drawSectors(el: HTMLElement, v: MarketView, priv: PrivateView, grid: GridRow[], watched: Set<string>, hooks: Hooks) {
  const known = [...v.sectors, ...priv.sectors].map((s) => s.sector);
  if (!known.includes(M.sector)) M.sector = v.sectors[0]?.sector ?? "";
  const body = el.querySelector<HTMLElement>(".mk-body")!;
  const as = `<button class="tool mk-as ${M.swarm ? "" : "on"}" data-as="0" title="Sector totals, and sectors in every market">TABLE</button><button class="tool mk-as ${M.swarm ? "on" : ""}" data-as="1" title="A dot for every company (SWARM)">SWARM</button>`;
  body.className = `mk-body ${M.swarm ? "mk-swarm" : "mk-half"}`;
  const fresh = v.members.filter((m) => m.change == null).length;
  body.innerHTML = (M.swarm
    ? `<div class="mk-col"><section class="pane mk-grow"><header><span class="code">SW</span><span class="title">COMPANIES BY SECTOR</span>${as}<span class="sp"></span><span class="muted">${PERIOD_WORDS[v.period]} · bigger dot = more weight${watched.size ? " · black ring = on a watchlist" : ""} · <b>|</b> = the sector's move${fresh ? ` · ${fresh} too new to show` : ""}</span></header><div class="hl-chart mk-sw"></div></section></div>`
    : `<div class="mk-col">
      <section class="pane mk-fit"><header><span class="code">SE</span><span class="title">SECTORS</span>${as}<span class="sp"></span><span class="muted">${PERIOD_WORDS[v.period]} · click one for its companies</span></header><div class="body" data-keep="sectors">${sectorTable(v, priv)}</div></section>
      <section class="pane mk-grow"><header><span class="code">GR</span><span class="title">SECTORS IN EVERY MARKET</span><span class="sp"></span><span class="muted">fills in as markets download</span></header><div class="body" data-keep="grid">${gridTable(grid, v.sectors.map((s) => s.sector))}</div></section></div>`)
    + `<div class="mk-col mk-detail"></div>`;
  const detail = body.querySelector<HTMLElement>(".mk-detail")!;
  const drawDetail = () => {
    const at = [...detail.querySelectorAll<HTMLElement>("[data-keep]")].map((b) => b.scrollTop);
    const s = v.sectors.find((x) => x.sector === M.sector), ps = priv.sectors.find((x) => x.sector === M.sector);
    const rows = v.members.filter((m) => m.sector === M.sector);
    const prow = priv.companies.filter((c) => c.sector === M.sector);
    detail.innerHTML = `<section class="pane mk-grow2"><header><span class="code">CO</span><span class="title">${esc(M.sector.toUpperCase())}: LISTED</span><span class="muted">${rows.length} in the ${esc(v.label)}</span><span class="sp"></span><span class="${t1(s?.change)}">${p1(s?.change, 2)}</span></header><div class="body" data-keep="listed">${rows.length ? membersTable(rows, ["sector", "rating"]) : `<div class="empty">No ${esc(M.sector)} companies in the ${esc(v.label)}.</div>`}</div></section>
      <section class="pane mk-grow"><header><span class="code">PV</span><span class="title">${esc(M.sector.toUpperCase())}: PRIVATE</span><span class="muted">${prow.length} worldwide · estimated prices</span><span class="sp"></span><span class="${t1(ps?.change)}">${p1(ps?.change, 1)}</span></header><div class="body" data-keep="private">${privateTable(prow)}</div></section>`;
    detail.querySelectorAll<HTMLElement>("[data-keep]").forEach((b, i) => (b.scrollTop = at[i] ?? 0));
    bindMembers(detail, hooks, drawDetail);
  };
  const open = (k: string) => {
    M.sector = k;
    save();
    body.querySelectorAll<HTMLElement>(".mk-sec").forEach((r) => r.classList.toggle("sel", r.dataset.k === k));
    detail.innerHTML = "";
    drawDetail();
  };
  body.querySelectorAll<HTMLButtonElement>(".mk-as").forEach((b) => (b.onclick = () => { M.swarm = b.dataset.as === "1"; save(); drawSectors(el, v, priv, grid, watched, hooks); }));
  const chart = body.querySelector<HTMLElement>(".mk-sw");
  if (chart) {
    const draw = () => chart.isConnected && drawSwarm(chart, v, watched, { sector: () => M.sector, pick: open, open: hooks.openSymbol });
    draw();
    new ResizeObserver(draw).observe(chart);
  }
  body.querySelectorAll<HTMLElement>(".mk-sec").forEach((r) => (r.onclick = () => open(r.dataset.k!)));
  body.querySelectorAll<HTMLElement>(".mk-grid [data-m]").forEach((c) => (c.onclick = () => {
    if (c.dataset.k) M.sector = c.dataset.k;
    M.market = c.dataset.m!;
    M.only = "";
    save();
    renderSectorPage(el, hooks);
  }));
  drawDetail();
}

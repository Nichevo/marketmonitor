// The pinned side panel: a column of small live charts that stays on top at the screen edge.

import { api, on } from "./api";
import { change, esc, miniChart, pct, price, tone } from "./fmt";
import { getFeed } from "./news";
import { BOXES, loadSizes, moverRows, RULES, saveSizes, share } from "./pinsizes";
import type { BoxId, PinSizes, Rule, Want } from "./pinsizes";
import type { ChartData, Movers, Pin, Quote } from "./types";

const RANGES = ["1D", "5D", "1M", "3M", "6M", "1Y"];
let pins: Pin[] = [];
const quotes = new Map<string, Quote>();
let labels: Record<string, string> = {};

export async function startPinned(root: HTMLElement) {
  root.innerHTML = `<div class="pinned">
    <div class="pinned-head"><b style="color:var(--navy)">MM PINNED</b><span class="grow"></span>
      <button class="tool" id="pm-toggle" title="Show or hide the movers box">MOVERS</button>
      <button class="tool" id="ps-open" title="Choose how the boxes share the panel, and which shrinks first">SIZES</button>
      <label class="muted"><input type="checkbox" id="ontop"> on top</label>
      <button class="tool" id="closepanel" title="Close the panel (F7 in the main window opens it again)">✕</button></div>
    <div class="ps-menu" hidden></div>
    <div class="pbox pinned-charts" data-box="charts">
      <div class="pinned-head" hidden><b style="color:var(--navy)">CHARTS</b><span class="muted" id="pc-count"></span><span class="grow"></span><button class="tool" data-shut="charts">▴</button></div>
      <div class="pinned-list"></div>
    </div>
    <div class="pbox pinned-movers" data-box="movers">
      <div class="rz rz-h ps-edge" title="Drag to resize; double-click for the usual sizes"></div>
      <div class="pinned-head"><b style="color:var(--navy)">MOVERS</b><span class="muted grow" id="pm-sum"></span><button class="tool" data-shut="movers">▾</button></div>
      <div class="pm-list"></div>
    </div>
    <div class="pbox pinned-news" data-box="news">
      <div class="rz rz-h ps-edge" title="Drag to resize; double-click for the usual sizes"></div>
      <div class="pinned-head"><b style="color:var(--navy)">NEWS</b><span class="grow"></span>
        <button class="tool pn" data-n="watchlist">WATCHLIST</button><button class="tool pn" data-n="market">MARKETS</button><button class="tool" data-shut="news">▾</button></div>
      <div class="pn-list"></div>
    </div>
    <div class="pinned-head"><input id="addpin" placeholder="+ PIN SYMBOL" spellcheck="false" style="flex:1;border:1px solid var(--line);text-transform:uppercase"></div>
  </div>`;
  const info = await api.appInfo();
  labels = Object.fromEntries([...info.markets, ...info.macro_board].map((f) => [f.symbol, f.label]));
  const settings = await api.settings();
  const onTop = document.querySelector<HTMLInputElement>("#ontop")!;
  onTop.checked = settings.pinned_on_top !== "0";
  onTop.onchange = () => api.pinnedOnTop(onTop.checked);
  document.querySelector<HTMLButtonElement>("#closepanel")!.onclick = () => api.closePinned();
  const add = document.querySelector<HTMLInputElement>("#addpin")!;
  add.onkeydown = async (e) => {
    if (e.key === "Enter" && add.value.trim()) {
      await api.addPin("chart", add.value.trim().toUpperCase(), "1D");
      add.value = "";
      await reload();
    }
  };
  document.querySelectorAll<HTMLButtonElement>(".pn").forEach((b) => (b.onclick = () => { localStorage.setItem("mm.pinNews", b.dataset.n!); drawNews(); }));
  setupSizes();
  drawNews();
  setInterval(() => drawNews(true), 300_000);
  (await api.quotes()).forEach((q) => quotes.set(q.symbol, q));
  await reload();
  on<Quote[]>("quotes", (qs) => {
    qs.forEach((q) => quotes.set(q.symbol, q));
    draw();
    drawMovers();
  });
  on("pins-changed", reload);
  on("settings-changed", async () => {
    const st = await api.settings();
    onTop.checked = st.pinned_on_top !== "0";
    showMovers = st.pinned_movers === "1";
    drawMovers();
  });
  showMovers = settings.pinned_movers === "1";
  document.querySelector<HTMLButtonElement>("#pm-toggle")!.onclick = async () => {
    showMovers = !showMovers;
    await api.setSetting("pinned_movers", showMovers ? "1" : "0");
    drawMovers();
  };
  drawMovers();
  root.oncontextmenu = (e) => {
    const sym = (e.target as HTMLElement).closest<HTMLElement>("[data-s]")?.dataset.s;
    if (!sym) return;
    e.preventDefault();
    api.tickerMenu(sym).catch(() => undefined);
  };
  setInterval(draw, 60_000);
}

/** The news box at the bottom of the panel: watchlist or markets headlines from Newsdesk. */
async function drawNews(force = false) {
  const box = document.querySelector<HTMLElement>(".pinned-news");
  const list = document.querySelector<HTMLElement>(".pn-list");
  if (!box || !list) return;
  const hidden = isShut("news");
  const tab = localStorage.getItem("mm.pinNews") === "market" ? "market" : "watchlist";
  document.querySelectorAll<HTMLButtonElement>(".pn").forEach((b) => b.classList.toggle("on", b.dataset.n === tab));
  if (hidden) return;
  const f = await getFeed("", 3, force);
  if (!f || (f.note && !f[tab].length)) {
    list.innerHTML = `<div class="empty">${esc(f?.note ?? "Loading news…")}</div>`;
    fit();
    return;
  }
  const items = f[tab].slice(0, 30);
  const ago = (t: number) => { const s = Date.now() / 1000 - t; return s < 3600 ? `${Math.max(1, Math.round(s / 60))}m` : s < 86400 ? `${Math.round(s / 3600)}h` : `${Math.round(s / 86400)}d`; };
  list.innerHTML = items.length
    ? items.map((s) => `<div class="nw ${s.market_moving ? "mv" : ""}" data-link="${esc(s.link)}"><span class="ago">${ago(s.at)}</span><span class="hd">${s.market_moving ? `<span class="star">★</span>` : ""}${esc(s.title)}</span>${s.symbols.slice(0, 2).map((x) => `<span class="cc co">${esc(x.replace(/\.(NZ|AX)$/, ""))}</span>`).join("")}</div>`).join("")
    : `<div class="empty">No stories lately.</div>`;
  list.querySelectorAll<HTMLElement>(".nw").forEach((r) => (r.onclick = () => { if (r.dataset.link) api.openStory(r.dataset.link).catch(() => undefined); }));
  fit();
}

let showMovers = false;
let moverTimer = 0;
let movers: Movers | null = null;
/** Most rows each way; the box shows as many as it has room for. */
const MOVERS_MAX = 15;
/** Rows each way at the box's usual size. */
const MOVERS_USUAL = 5;
/** Movers box: today's biggest risers and fallers across every watchlist. */
function drawMovers() {
  clearTimeout(moverTimer);
  moverTimer = window.setTimeout(async () => {
    document.querySelector("#pm-toggle")?.classList.toggle("on", showMovers);
    if (showMovers) {
      const lists = await api.watchlists();
      const syms = [...new Set(lists.flatMap((w) => w.items.map((i) => i.symbol)).filter(Boolean))];
      movers = syms.length ? await api.movers(syms, MOVERS_MAX) : null;
    }
    moverKey = "";
    fit();
  }, 300);
}

let moverKey = "";
/** Fills the movers box with as many risers and fallers as fit in `height` pixels. */
function fillMovers(height: number) {
  const list = document.querySelector<HTMLElement>(".pm-list")!;
  const m = movers;
  document.querySelector("#pm-sum")!.textContent = m ? `all watchlists · ${m.rising} up · ${m.falling} down` : "";
  if (!m) { list.innerHTML = `<div class="empty">Movers appear once a watchlist has tickers.</div>`; return; }
  const [u, d] = moverRows(Math.max(1, Math.floor((height - GAP_ROW) / rowHeight())), m.up.length, m.down.length);
  if (moverKey === `${u},${d}`) return;
  moverKey = `${u},${d}`;
  const row = (q: Quote) => {
    const c = change(q);
    return `<tr data-s="${esc(q.symbol)}"><td class="sym">${esc(q.symbol.replace(/\.(NZ|AX)$/, ""))}</td><td class="name">${esc(q.name ?? "")}</td><td class="num">${price(q.price)}</td><td class="num ${tone(c)}">${pct(c)}</td></tr>`;
  };
  list.innerHTML = `<table class="t"><tbody>${m.up.slice(0, u).map(row).join("")}${u && d ? `<tr class="grp"><td colspan="4"></td></tr>` : ""}${m.down.slice(0, d).map(row).join("")}</tbody></table>`;
}

// ── Sharing the panel's height between the boxes ────────────────────────────

let sizes: PinSizes = loadSizes();
const NAMES: Record<BoxId, string> = { charts: "Charts", movers: "Movers", news: "News" };
/** The gap between risers and fallers. */
const GAP_ROW = 4;
/** A chart's usual height, and the least it is made when the charts are made shorter. */
const CHART_H = 92, CHART_MIN = 40;
/** What the charts and news ask for before they have been dragged. */
const CHARTS_USUAL = 420, NEWS_USUAL = 240;
let chartH = CHART_H;

const boxEl = (id: BoxId) => document.querySelector<HTMLElement>(`.pbox[data-box="${id}"]`)!;
const headOf = (id: BoxId) => boxEl(id).querySelector<HTMLElement>(":scope > .pinned-head")!;
const isShut = (id: BoxId) => (id === "news" ? localStorage.getItem("mm.pinNewsHidden") === "1" : !!sizes.shut?.includes(id));
const isOn = (id: BoxId) => id !== "movers" || showMovers;
const openBoxes = () => BOXES.filter((id) => isOn(id) && !isShut(id));
const rowHeight = () => document.querySelector<HTMLElement>(".pm-list tr:not(.grp)")?.offsetHeight || 21;

/** The height of what is inside a scrolling list, whatever the list's own height. */
function contentHeight(list: HTMLElement): number {
  const a = list.firstElementChild, b = list.lastElementChild;
  return a && b ? b.getBoundingClientRect().bottom - a.getBoundingClientRect().top : 0;
}

function wantOf(id: BoxId): Want {
  const rule = sizes.rule?.[id] ?? "even";
  let usual: number, full: number, min: number;
  if (id === "charts") {
    const list = document.querySelector<HTMLElement>(".pinned-list")!;
    // Measured as if every chart had its usual height.
    const n = list.querySelectorAll(".pin").length;
    full = contentHeight(list) + n * (CHART_H - chartH) + 8;
    usual = Math.min(full, CHARTS_USUAL);
    min = 90;
  } else if (id === "movers") {
    const head = headOf(id).offsetHeight, row = rowHeight(), m = movers;
    const rows = (n: number) => (m ? Math.min(n, m.up.length) + Math.min(n, m.down.length) : 3);
    const at = (n: number) => head + 1 + rows(n) * row + GAP_ROW;
    usual = full = at(MOVERS_USUAL);
    min = head + 1 + 2 * row + GAP_ROW;
  } else {
    const head = headOf(id).offsetHeight;
    full = head + 1 + contentHeight(document.querySelector<HTMLElement>(".pn-list")!);
    usual = Math.min(full, NEWS_USUAL);
    min = head + 44;
  }
  return { id, want: sizes.size?.[id] ?? usual, min, full, rule };
}

/** Gives every box its height. Runs when the panel is resized and when what is in a box changes. */
function fit() {
  const root = document.querySelector<HTMLElement>(".pinned");
  if (!root) return;
  const open = openBoxes();
  for (const id of BOXES) {
    const el = boxEl(id), shut = isShut(id);
    el.style.display = isOn(id) ? "" : "none";
    el.classList.toggle("shut", shut);
    const b = el.querySelector<HTMLButtonElement>("[data-shut]")!;
    b.textContent = shut ? "▴" : "▾";
    b.title = shut ? "Open this box again" : "Shrink to the title bar";
    if (shut) el.style.height = "";
    // An edge can be dragged when there is an open box on both sides of it.
    const edge = el.querySelector<HTMLElement>(".ps-edge");
    if (edge) edge.style.display = beside(id) ? "" : "none";
  }
  headOf("charts").hidden = !isShut("charts");
  document.querySelector("#pc-count")!.textContent = `${pins.length} pinned`;
  let total = root.clientHeight;
  for (const el of root.children) {
    const id = (el as HTMLElement).dataset.box as BoxId | undefined;
    if (!el.classList.contains("ps-menu") && !(id && open.includes(id))) total -= (el as HTMLElement).offsetHeight;
  }
  const h = share(total, open.map(wantOf));
  for (const [id, v] of h) boxEl(id).style.height = `${v}px`;
  if (h.has("charts")) fitCharts(h.get("charts")!);
  if (h.has("movers")) fillMovers(h.get("movers")! - headOf("movers").offsetHeight - 1);
}

/** Makes the charts shorter so they all fit in `height`, when that is chosen. */
function fitCharts(height: number) {
  const list = document.querySelector<HTMLElement>(".pinned-list")!;
  const n = list.querySelectorAll(".pin").length;
  if (!n) return;
  const rest = contentHeight(list) + 8 - n * chartH;
  const h = sizes.shorter ? Math.max(CHART_MIN, Math.min(CHART_H, Math.floor((height - rest) / n))) : CHART_H;
  if (h === chartH) return;
  chartH = h;
  renderCharts();
}

/** The open boxes each side of the edge at the top of `id`. */
function beside(id: BoxId): [BoxId, BoxId] | null {
  const open = openBoxes(), i = BOXES.indexOf(id);
  const above = open.filter((x) => BOXES.indexOf(x) < i).pop();
  return above && open.includes(id) ? [above, id] : null;
}

function setShut(id: BoxId, shut: boolean) {
  if (id === "news") {
    localStorage.setItem("mm.pinNewsHidden", shut ? "1" : "0");
    drawNews();
  } else {
    sizes.shut = BOXES.filter((x) => (x === id ? shut : sizes.shut?.includes(x)));
    saveSizes(sizes);
  }
  fit();
  drawMenu();
}

function setupSizes() {
  document.querySelectorAll<HTMLButtonElement>("[data-shut]").forEach((b) => {
    const id = b.dataset.shut as BoxId;
    b.onclick = () => setShut(id, !isShut(id));
  });
  document.querySelectorAll<HTMLElement>(".ps-edge").forEach((edge) => {
    const id = edge.parentElement!.dataset.box as BoxId;
    edge.onpointerdown = (e) => {
      const pair = beside(id);
      if (e.button !== 0 || !pair) return;
      e.preventDefault();
      edge.setPointerCapture(e.pointerId);
      const [a, b] = pair, y0 = e.clientY;
      const now = Object.fromEntries(openBoxes().map((x) => [x, boxEl(x).offsetHeight])) as Partial<Record<BoxId, number>>;
      const minA = Math.min(wantOf(a).min, now[a]!), minB = Math.min(wantOf(b).min, now[b]!);
      let moved = false;
      edge.onpointermove = (m) => {
        const d = Math.max(minA - now[a]!, Math.min(now[b]! - minB, m.clientY - y0));
        if (!moved && Math.abs(m.clientY - y0) < 3) return;
        moved = true;
        edge.classList.add("on");
        // Every open box keeps the height it has now, so only the two beside the edge change.
        sizes.size = { ...sizes.size, ...now, [a]: now[a]! + d, [b]: now[b]! - d };
        fit();
      };
      edge.onpointerup = edge.onpointercancel = () => {
        edge.onpointermove = edge.onpointerup = edge.onpointercancel = null;
        edge.classList.remove("on");
        if (moved) saveSizes(sizes);
      };
    };
    edge.ondblclick = () => { delete sizes.size; saveSizes(sizes); fit(); };
  });
  const menu = document.querySelector<HTMLElement>(".ps-menu")!, button = document.querySelector<HTMLButtonElement>("#ps-open")!;
  const show = (on: boolean) => { menu.hidden = !on; button.classList.toggle("on", on); drawMenu(); };
  button.onclick = () => show(menu.hidden);
  document.addEventListener("pointerdown", (e) => {
    if (!menu.hidden && !(e.target as HTMLElement).closest(".ps-menu, #ps-open")) show(false);
  });
  document.addEventListener("keydown", (e) => { if (e.key === "Escape" && !menu.hidden) show(false); });
  new ResizeObserver(() => fit()).observe(document.querySelector(".pinned")!);
  fit();
}

/** The SIZES menu: which box gives way first, which are open, and how the charts shrink. */
function drawMenu() {
  const menu = document.querySelector<HTMLElement>(".ps-menu")!;
  if (menu.hidden) return;
  const seg = (attr: string, on: boolean, label: string, title: string) => `<button class="tool ${on ? "on" : ""}" ${attr} title="${title}">${label}</button>`;
  menu.innerHTML = `<div class="ps-t">When space is short, this box shrinks</div>
    ${BOXES.filter(isOn).map((id) => `<div class="ps-row"><label title="Untick to shrink it to its title bar"><input type="checkbox" data-open="${id}" ${isShut(id) ? "" : "checked"}> ${NAMES[id]}</label>
      <span>${RULES.map(([r, label, title]) => seg(`data-rule="${id}:${r}"`, (sizes.rule?.[id] ?? "even") === r, label, title)).join("")}</span></div>`).join("")}
    <div class="ps-row"><span>Charts that don't fit</span><span>${seg("data-shorter=\"0\"", !sizes.shorter, "SCROLL", "Keep their height and scroll")}${seg("data-shorter=\"1\"", !!sizes.shorter, "GET SHORTER", "Make every chart shorter so more fit")}</span></div>
    <div class="ps-row"><span class="muted">Drag the line above a box to size it</span><button class="tool" data-reset>RESET</button></div>`;
  menu.querySelectorAll<HTMLInputElement>("[data-open]").forEach((c) => (c.onchange = () => setShut(c.dataset.open as BoxId, !c.checked)));
  const changed = () => { saveSizes(sizes); fit(); drawMenu(); };
  menu.querySelectorAll<HTMLButtonElement>("[data-rule]").forEach((b) => (b.onclick = () => {
    const [id, rule] = b.dataset.rule!.split(":") as [BoxId, Rule];
    sizes.rule = { ...sizes.rule, [id]: rule };
    changed();
  }));
  menu.querySelectorAll<HTMLButtonElement>("[data-shorter]").forEach((b) => (b.onclick = () => { sizes.shorter = b.dataset.shorter === "1"; changed(); }));
  menu.querySelector<HTMLButtonElement>("[data-reset]")!.onclick = () => {
    sizes = {};
    saveSizes(sizes);
    if (isShut("news")) setShut("news", false);
    changed();
  };
}

async function reload() {
  pins = await api.pins();
  await draw();
}

let drawing = false;
/** The pins on screen and their prices, in the same order. */
let drawn: Pin[] = [];
let charts: (ChartData | null)[] = [];
async function draw() {
  if (drawing) return;
  drawing = true;
  try {
    // Again if the pins changed while their prices were loading.
    let now: Pin[];
    do {
      now = pins;
      charts = await Promise.all(now.map((p) => api.chart(p.symbol, p.range).catch(() => null)));
    } while (now !== pins);
    drawn = now;
    renderCharts();
    fit();
  } finally {
    drawing = false;
  }
}

function renderCharts() {
  const list = document.querySelector<HTMLElement>(".pinned-list")!;
  if (!drawn.length) {
    list.innerHTML = `<div class="empty">Nothing pinned yet. In the main window press F6 on a chart, or type a symbol below.</div>`;
    return;
  }
  list.innerHTML = drawn.map((p, i) => {
    const q = quotes.get(p.symbol);
    const c = charts[i];
    const pts: [number, number][] = c ? c.bars.map((b) => [b.t, b.c]) : [];
    const base = p.range === "1D" ? q?.prev_close ?? null : c?.bars[0]?.o ?? null;
    const chg = p.range === "1D" ? change(q) : c?.change_pct ?? null;
    return `<div class="pin" data-id="${p.id}" data-s="${esc(p.symbol)}">
      <div class="row"><b>${esc(labels[p.symbol] ?? q?.name ?? p.symbol)}</b><span class="grow">${esc(p.symbol)}</span>
        <b>${price(q?.price)}</b><span class="${tone(chg)}">${pct(chg)}</span>
        <button class="x" data-up title="Move up">▲</button><button class="x" data-rm title="Unpin">✕</button></div>
      ${miniChart(pts, { w: 360, h: chartH, base, labels: true })}
      <div class="ranges">${RANGES.map((r) => `<button class="${r === p.range ? "on" : ""}" data-r="${r}">${r}</button>`).join("")}
        <span class="grow"></span><span class="muted" style="font-size:10px">${c?.high != null ? `H ${price(c.high)} L ${price(c.low)}` : ""}</span></div>
    </div>`;
  }).join("");
  list.querySelectorAll<HTMLElement>(".pin").forEach((el) => {
    const id = Number(el.dataset.id);
    const p = drawn.find((x) => x.id === id)!;
    el.querySelector<HTMLElement>("[data-rm]")!.onclick = async () => { await api.removePin(id); await reload(); };
    el.querySelector<HTMLElement>("[data-up]")!.onclick = async () => {
      const ids = pins.map((x) => x.id);
      const i = ids.indexOf(id);
      if (i > 0) { [ids[i - 1], ids[i]] = [ids[i], ids[i - 1]]; await api.orderPins(ids); await reload(); }
    };
    el.querySelectorAll<HTMLButtonElement>("[data-r]").forEach((b) => (b.onclick = async () => { await api.addPin("chart", p.symbol, b.dataset.r!); await reload(); }));
  });
}

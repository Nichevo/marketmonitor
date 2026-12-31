// The main window: a terminal workspace with a command line, ticker tape, function keys and
// panes (watchlists, chart studio, trend read, long view, world markets, macro board, movers,
// scanner), plus a graph wall, a full scanner, settings and help.

import { api, inTauri, on } from "./api";
import { DEFAULT_OVERLAYS, Studio, type Overlays, type Style } from "./chart";
import { renderCalendar } from "./calendar";
import { destroyEconomy, renderEconomy } from "./economy";
import { renderCompany } from "./company";
import { refreshShorts, renderShorts, shortChip, shortFor } from "./shorts";
import { renderRebalance } from "./rebalance";
import { refreshWho, renderWho, whoOn } from "./who";
import { crowdOn, refreshCrowd, renderCrowd } from "./crowd";
import { renderHighlights } from "./highlights";
import { announcedFor, refreshAnnounced, renderAnnounced } from "./announced";
import { renderCongress, renderCongressBox } from "./congress";
import { renderAfter } from "./after";
import { M, PERIODS, save as saveMarket, pickMarket, range52, renderMarketPage, renderSectorPage, type MarketPage } from "./markets";
import { renderHeatPage } from "./heat";
import { renderValuePage } from "./valuemap";
import { renderRacePage } from "./race";
import { renderMine } from "./mine";
import { P } from "./minekit";
import { renderDays } from "./days";
import { DP, deepSymbol, renderDeep } from "./deep";
import { askFinder, renderFindPage, renderHealthPage, renderRotationPage } from "./health";
import { MARKET, digSymbol, renderAlerts, renderMove, renderPeers, renderPeople, renderWhy, startAlert, D, type DigPage } from "./dig";
import { destroyG2, g2Open, g2Pane, g2State, g2Style, mountG2, setG2 } from "./chart2";
import { renderRegimeBox, renderRisk } from "./models";
import { closeScreens, toggleScreens } from "./menu";
import { justRestored, keepLayout, renderBackups } from "./backups";
import { renderUpdates, watchUpdates } from "./updates";
import { renderNewsPane, renderNewsView } from "./news";
import { $, CLOCKS, resolveSymbol, ago, big, change, clock, dateStr, dirArrow, dirTone, esc, miniChart, pct, price, stoppedMark, tone } from "./fmt";
import type { Abroad, Alert, Analysis, Announced, AppInfo, CalEvent, Fixed, Found, Light, Movers, Pin, Quote, ScanRow, ShareShort, Story, Watchlist } from "./types";
import { RANGES } from "./types";
import { renderDock } from "./dockpage";
import { drawLight, renderUpkeep } from "./upkeep";
import type { TapeItem, WatchInfo } from "./types";
import { drawNewsTape, drawPrices, styleTapes } from "./tape";
import { F, loadForecast, mountForecast, newShare, renderAccuracy, renderForecastBox, setScope, showWeek, toggleForecast } from "./ahead";
import { AREAS, blocks, isWide, nudgeBlock, placeBlock, resetLayout, setBottomWide, setupLayout, showBlock, standardPlaces, type Area } from "./layout";
import { COLS, GROUP_LABEL, GROUP_NEXT, PRESETS, getGroup, getSort, groupOf, listCols, nextSort, setGroup, setListCols, setYearBars, sortValue, sorted, yearBars, yearWords } from "./watchcols";

type View = "work" | "wall" | "scan" | "settings" | "help" | "cal" | "news" | "eco" | "co" | "cong" | "after" | "risk" | "mine" | "deep" | "acc" | "upkeep" | "dock" | "ann" | "short" | "rebal" | "who" | "crowd" | "today" | MarketPage | DigPage;

const S = {
  info: null as AppInfo | null,
  lists: [] as Watchlist[],
  /** Shares with their own alert step; 0 = muted. */
  ownAlerts: new Map<string, number>(),
  list: Number(localStorage.getItem("mm.list") ?? 0),
  quotes: new Map<string, Quote>(),
  sparks: {} as Record<string, [number, number][]>,
  winfo: new Map<string, WatchInfo>(),
  symbol: localStorage.getItem("mm.symbol") ?? "^NZ50",
  range: localStorage.getItem("mm.range") ?? "1Y",
  /** Charts in NZ dollars, where the share trades in something else. */
  nzd: localStorage.getItem("mm.nzd") === "1",
  /** How much of the share charted is sold short (ASX only). */
  short: null as ShareShort | null,
  /** What the exchange rate did to the chart shown. */
  abroad: null as (Abroad & { symbol: string }) | null,
  analysis: null as Analysis | null,
  view: "work" as View,
  wallRange: localStorage.getItem("mm.wallRange") ?? "1D",
  wallSet: localStorage.getItem("mm.wallSet") ?? "all",
  scan: [] as ScanRow[],
  scanSort: "agree",
  pins: [] as Pin[],
  settings: {} as Record<string, string>,
  history: [] as string[],
  histPos: -1,
  status: "",
};

let studio: Studio | null = null;
const label = (sym: string): string => {
  const f = [...(S.info?.markets ?? []), ...(S.info?.macro_board ?? [])].find((x) => x.symbol === sym);
  return f?.label ?? S.quotes.get(sym)?.name ?? sym;
};
const current = () => S.lists.find((w) => w.id === S.list) ?? S.lists[0];
const listSymbols = () => (current()?.items ?? []).map((i) => i.symbol).filter(Boolean);
const allWatched = () => [...new Set(S.lists.flatMap((w) => w.items.map((i) => i.symbol)).filter(Boolean))];

function setStatus(msg: string) {
  S.status = msg;
  const el = document.querySelector(".status .msg");
  if (el) el.textContent = msg;
}

async function loadOwnAlerts() {
  S.ownAlerts = new Map((await api.alertsView()).own.map(([s, , x]) => [s, x]));
}

/** Mutes a share (0), or puts it back with the rest (null). */
async function ownAlert(sym: string, step: number | null) {
  setStatus(await api.ownAlert(sym, step));
  if (S.view === "alerts") show("alerts");
}

/** Alerts stack up in the corner and stay long enough to read; click one for its chart. */
function alertToast(a: Alert) {
  let box = document.querySelector<HTMLElement>(".alerts-box");
  if (!box) document.body.appendChild((box = document.createElement("div"))).className = "alerts-box";
  const t = document.createElement("div");
  t.className = "alert-note";
  t.innerHTML = `<button title="Close">✕</button><b>${esc(a.title)}</b><div>${esc(a.body)}</div>`;
  t.onclick = (e) => { t.remove(); if (!(e.target as HTMLElement).closest("button")) a.symbol ? openSymbol(a.symbol) : show(a.kind === "release" ? "cal" : "alerts"); };
  box.append(t);
  while (box.children.length > 6) box.firstElementChild!.remove();
  setTimeout(() => t.remove(), 15_000);
}

function toast(msg: string) {
  const t = document.createElement("div");
  t.className = "toast";
  t.textContent = msg;
  document.body.appendChild(t);
  setTimeout(() => t.remove(), 4500);
}

// ── Shell ──────────────────────────────────────────────────────────────────

const FKEYS: [string, string, () => void][] = [
  ["F1", "Help", () => show("help")],
  ["F2", "Workspace", () => show("work")],
  ["F3", "Graph wall", () => show("wall")],
  ["F4", "Scanner", () => show("scan")],
  ["F5", "Refresh", () => refreshAll(true)],
  ["F6", "Pin chart", () => pinCurrent()],
  ["F7", "Pinned panel", () => api.togglePinned()],
  ["F8", "Add tickers", () => addDialog()],
  ["F9", "Settings", () => show("settings")],
  ["F10", "Calendar", () => show("cal")],
  ["F11", "News", () => show("news")],
  ["F12", "Economy", () => show("eco")],
  ["MKT", "Markets", () => show("mkt")],
  ["SECT", "Sectors", () => show("sect")],
  ["FIND", "Ideas", () => show("find")],
  ["WHY", "Why it moved", () => openDig("", "why")],
  ["ALERT", "Alerts", () => show("alerts")],
  ["MINE", "My shares", () => show("mine")],
  ["TODAY", "Highlights", () => show("today")],
];

export async function startTerminal(root: HTMLElement) {
  root.innerHTML = `
  <div class="shell">
    <div class="top">
      <div class="logo"><b>MM</b>MARKETMONITOR</div>
      <button class="all-screens" title="Every screen, grouped by what it's for (Ctrl+K, or type MENU)">☰ ALL SCREENS</button>
      <div class="cmd"><span>&gt;</span><input id="cmd" spellcheck="false" autocomplete="off" placeholder="TICKER  ·  NVDA 5Y  ·  ADD FPH.NZ  ·  WALL  ·  HELP"/><div class="hint" hidden></div></div>
      <div class="grow"></div>
      <div class="clocks"></div>
    </div>
    <div class="tape"><div class="tape-inner"></div></div>
    <div class="tape news" title="News from Newsdesk: click a headline to open it"><div class="tape-inner"></div></div>
    <div id="view" style="min-height:0;display:grid"></div>
    <div class="fkeys">${FKEYS.map(([k, n], i) => `<button data-f="${i}"${/^F\d/.test(k) ? "" : ` class="word" title="${esc(n)}"`}><b>${k}</b><span>${n}</span></button>`).join("")}</div>
    <div class="status">${inTauri ? "" : `<span class="demo">DEMO DATA, NOT REAL PRICES</span>`}<span class="msg"></span><span class="upd"></span><button class="newer" hidden></button><button class="light"></button><span class="home"></span></div>
  </div>`;

  root.querySelectorAll<HTMLButtonElement>(".fkeys button").forEach((b) => (b.onclick = () => FKEYS[Number(b.dataset.f)][2]()));
  root.querySelector<HTMLButtonElement>(".all-screens")!.onclick = () => openScreens();
  document.addEventListener("keydown", (e) => {
    const m = /^F(\d+)$/.exec(e.key);
    if (m) {
      const f = FKEYS.find(([k]) => k === e.key);
      if (f) { e.preventDefault(); closeScreens(); f[2](); }
    } else if ((e.ctrlKey || e.metaKey) && !e.shiftKey && !e.altKey && e.key.toLowerCase() === "k") {
      e.preventDefault();
      openScreens();
    } else if (e.key === "Escape") {
      closeMenu();
      document.querySelector(".modal")?.remove();
      studio?.startDrawing(null);
    } else if (e.key === "/" && document.activeElement?.tagName !== "INPUT" && document.activeElement?.tagName !== "TEXTAREA") {
      e.preventDefault();
      $<HTMLInputElement>("#cmd").focus();
    }
  });
  setupCommandLine();
  new ResizeObserver(() => applyTape()).observe(root);
  document.addEventListener("contextmenu", (e) => contextMenu(e));
  document.addEventListener("click", (e) => { if (!(e.target as HTMLElement).closest(".ctx")) closeMenu(); });
  window.addEventListener("blur", closeMenu);
  tickClocks();
  setInterval(tickClocks, 15_000);

  S.info = await api.appInfo();
  $(".status .home").textContent = `data: ${S.info.home}`;
  S.settings = await api.settings();
  await loadLists();
  await loadQuotes();
  S.pins = await api.pins();
  show("work");

  const light = $<HTMLButtonElement>(".status .light");
  light.onclick = () => show("upkeep");
  on<Light>("light", (l) => drawLight(light, l));
  api.light().then((l) => drawLight(light, l)).catch(() => undefined);
  watchUpdates($<HTMLButtonElement>(".status .newer"), showUpdates, setStatus).catch(() => undefined);
  keepLayout();
  if (justRestored()) showBackups();
  // A new or emptied database beside older backups: say so at once.
  api.backups().then((b) => { if (b.offer) { showBackups(); setStatus("Nothing of yours is here yet, but there is a backup: see Backups"); } }).catch(() => undefined);

  on<Quote[]>("quotes", (qs) => {
    qs.forEach((q) => S.quotes.set(q.symbol, q));
    onQuotes();
  });
  on<string>("history", (sym) => {
    // Newer prices, or newer exchange rates for a chart in NZ dollars.
    if (sym === S.symbol || (S.nzd && S.abroad && sym === `${S.abroad.currency}NZD=X`)) loadSymbol(S.symbol, false);
  });
  on<string>("status", (m) => setStatus(m));
  on<Alert>("alert", alertToast);
  // The ticker's right-click menu: show a change on the Settings page if it's open.
  on("ticker-menu", async () => { S.settings = await api.settings(); if (S.view === "settings") show("settings"); });
  on("open-settings", () => show("settings"));
  // A price clicked on the ticker strip while this window was minimised.
  on<string>("open-symbol", (s) => openSymbol(s));
  on("pins-changed", async () => (S.pins = await api.pins()));
  on("settings-changed", async () => { S.settings = await api.settings(); renderTape(); renderNewsTape(); drawDockList(); if (S.view === "alerts") show("alerts"); });
  // New calendar data: redraw the calendar page, or the chart's markers.
  on("economy", () => { if (S.view === "eco") show("eco"); });
  on("watch-info", async () => { await loadWatchInfo(); renderWatchlist(); });
  on("forecasts", () => { if (S.view === "acc") show("acc"); else if (S.view === "work") loadForecastBox(); });
  on("after", () => { if (S.view === "after") show("after"); });
  on("shorts", () => {
    if (S.view === "short") refreshShorts();
    else if (S.view === "work") loadShort(S.symbol);
  });
  // Futures positions, US short selling, options and lending.
  on("crowd", () => {
    if (S.view === "who") refreshWho();
    else if (S.view === "crowd") refreshCrowd();
    else if (S.view === "short") refreshShorts();
  });
  on("announced", () => {
    if (S.view === "ann") refreshAnnounced();
    else if (S.view === "work") { loadAnnounced(S.symbol); const np = document.querySelector<HTMLElement>("#p-news"); if (np) renderNewsPane(np, S.symbol, openSymbol, true); }
  });
  on("congress", () => {
    if (S.view === "cong") show("cong");
    else if (S.view === "work") { drawCongressBox(S.symbol); loadCongress(S.symbol); }
  });
  on("calendar", () => {
    if (S.view === "cal") show("cal");
    else if (S.view === "work") loadEvents(S.symbol);
  });
  // In the browser demo, nothing pushes quotes: redraw now and then.
  if (!inTauri) setInterval(() => onQuotes(), 30_000);
  renderNewsTape();
  // News: fresh every 5 minutes while the workspace is showing.
  setInterval(() => {
    renderNewsTape(true);
    const np = document.querySelector<HTMLElement>("#p-news");
    if (np && S.view === "work") renderNewsPane(np, S.symbol, openSymbol, true);
  }, 300_000);
}

function tickClocks() {
  const el = document.querySelector(".clocks");
  if (!el) return;
  el.innerHTML = CLOCKS.map((c) => {
    const k = clock(c.tz, c.open);
    // An hour without a new price during trading hours is a public holiday.
    const last = S.quotes.get(c.index)?.market_time;
    const open = k.open && !(last && Date.now() / 1000 - last > 3600);
    return `<div title="${c.tz}${open ? " · open" : k.open ? " · no trading today, or not started yet" : " · closed"}"><span class="dot ${open ? "open" : ""}"></span>${c.code} ${k.time}</div>`;
  }).join("");
}

async function loadLists() {
  S.lists = await api.watchlists();
  if (!S.lists.find((w) => w.id === S.list)) S.list = S.lists[0]?.id ?? 0;
}

async function loadQuotes() {
  (await api.quotes()).forEach((q) => S.quotes.set(q.symbol, q));
  await loadSparks();
}

async function loadSparks() {
  const syms = [...new Set([...listSymbols(), ...(S.info?.markets ?? []).map((m) => m.symbol), ...(S.info?.macro_board ?? []).map((m) => m.symbol)])];
  S.sparks = await api.sparklines(syms);
  await loadWatchInfo();
}

async function loadWatchInfo() {
  const got = await api.watchInfo(listSymbols()).catch(() => [] as WatchInfo[]);
  got.forEach((i) => S.winfo.set(i.symbol, i));
}

let sparkTimer = 0;
function onQuotes() {
  renderTape();
  renderNewsTape();
  const all = [...S.quotes.values()];
  const newest = Math.max(0, ...all.map((q) => q.updated_at));
  // Only what is followed: a delisted share opened from the Congress list isn't a problem to fix.
  const followed = new Set([...(S.info?.markets ?? []), ...(S.info?.macro_board ?? [])].map((m) => m.symbol).concat(allWatched()));
  const live = all.filter((q) => followed.has(q.symbol));
  const failing = live.filter((q) => q.error && !q.stopped);
  const upd = $(".status .upd");
  upd.textContent = failing.length ? `⚠ ${failing.length}/${live.length} prices failing (${failing[0].error}) · checked ${ago(newest)}` : `prices ${ago(newest)}`;
  upd.className = failing.length ? "upd err" : "upd";
  upd.title = failing.map((q) => `${q.symbol}: ${q.error}`).join("\n");
  clearTimeout(sparkTimer);
  sparkTimer = window.setTimeout(async () => {
    await loadSparks();
    if (S.view === "work") {
      renderWatchlist();
      renderMarkets();
      renderMacro();
      renderMovers();
      renderQuoteHead();
    } else if (S.view === "wall") renderWall();
  }, 300);
}

let tapeItems: TapeItem[] = [];
async function renderTape() {
  tapeItems = await api.tape().catch(() => tapeItems);
  drawPrices($(".tape:not(.news) .tape-inner"), tapeItems, S.quotes, label, openSymbol);
  applyTape();
}

function applyTape() {
  const shell = document.querySelector<HTMLElement>(".shell");
  if (!shell) return;
  shell.classList.toggle("no-news", S.settings.news_tape === "0");
  styleTapes(shell, S.settings, { empty: true });
}

async function renderNewsTape(force = false) {
  const el = document.querySelector<HTMLElement>(".tape.news .tape-inner");
  if (!el || S.settings.news_tape === "0") return;
  await drawNewsTape(el, S.symbol, S.settings, S.quotes, openSymbol, force);
  applyTape();
}

/** The company shown on the Company page. */
let coSymbol = "";

function openCompany(sym: string) {
  if (!sym) return;
  coSymbol = resolveSymbol(sym, [...(S.info?.markets ?? []), ...(S.info?.macro_board ?? [])]);
  show("co");
}

/** The Markets page for an index, or for the market a share belongs to. */
async function openMarket(typed: string, page: MarketPage = "mkt") {
  const fixed = [...(S.info?.markets ?? []), ...(S.info?.macro_board ?? [])];
  const sym = resolveSymbol(typed, fixed);
  if (!(await pickMarket(sym))) {
    // A share: the index it is compared with, which the analysis gives by name.
    const a = S.analysis?.symbol === sym ? S.analysis : await api.analysis(sym).catch(() => null);
    if (/[\^=]/.test(sym) || !a || !(await pickMarket(resolveSymbol(a.benchmark, fixed)))) return setStatus(`There is no list of companies for ${typed}.`);
  }
  show(page);
}

const fixedSymbols = () => [...(S.info?.markets ?? []), ...(S.info?.macro_board ?? [])];

/** One share's WHY, PEERS, INS or MOVE page; with nothing typed, for the share on the chart. */
function openDig(typed: string, page: DigPage) {
  const sym = typed.trim() ? resolveSymbol(typed.trim(), fixedSymbols()) : S.symbol;
  if (page !== "days" && MARKET.test(sym)) {
    if (typed.trim() || page !== "why") return setStatus(`${label(sym)} is not a company. Type a share, such as ${page.toUpperCase()} NVDA.`);
    return openMarket(sym);
  }
  digSymbol(sym);
  show(page);
}

/** Years of one company's accounts and reports; with nothing typed, for the share on the chart. */
function openDeep(typed: string) {
  const sym = typed.trim() ? resolveSymbol(typed.trim(), fixedSymbols()) : S.symbol;
  if (typed.trim() && MARKET.test(sym)) return setStatus(`${label(sym)} is not a company. Type a share, such as DEEP NVDA, or DEEP ALL.`);
  deepSymbol(MARKET.test(sym) ? "" : sym);
  show("deep");
}

/** What CONG was typed with (a ticker or a member's name), for the next Congress page. */
let congArg = "";

/** The RISK page tab asked for (CORR, MIX or VS). */
let riskTab: "corr" | "mix" | "vs" | undefined;

/** The country asked for with ECON US, for the next Economy page. */
let ecoCountry = "";
/** The view asked for with MAP, or ECON COMPARE and so on. */
type EcoView = "brief" | "figures" | "compare" | "banks" | "map";
const ECO_VIEWS: EcoView[] = ["brief", "figures", "compare", "banks", "map"];
let ecoView: EcoView | undefined;

/** The parts of Settings that are filled in after it opens. */
let settingsDrawn: Promise<void>[] = [];

/** Opens Settings at one of its boxes and marks it for a moment. It goes there at once, and again when
 *  everything is filled in, as that moves the boxes; not if the page was scrolled by hand meanwhile. */
async function showSetting(id: string) {
  show("settings");
  const box = $(id), body = box.closest<HTMLElement>(".body")!;
  let moved = false;
  for (const how of ["wheel", "pointerdown", "keydown"]) body.addEventListener(how, () => (moved = true), { once: true, passive: true });
  const go = () => box.scrollIntoView({ block: "start" });
  box.classList.add("asked");
  go();
  await Promise.all(settingsDrawn);
  if (!moved && box.isConnected) go();
}

const showBackups = () => void showSetting("#backups");
const showUpdates = () => void showSetting("#updates");

/** The ALL SCREENS menu. The "One share" pages start on the share on the chart or, when that is an
 *  index, the share last looked into. */
function openScreens() {
  closeMenu();
  const here: Partial<Record<View, string>> = { work: "WORK", wall: "WALL", scan: "SCAN", settings: "SET", dock: "DOCK", help: "HELP", cal: "CAL", news: "NEWS", co: "DES", cong: "CONG", after: "AFTER", mkt: "MKT", sect: M.swarm ? "SWARM" : "SECT", heat: "HEAT", value: "VALUE", race: "RACE", health: "HEALTH", rot: "ROT", find: "FIND", why: "WHY", peers: "PEERS", people: "INS", move: "MOVE", days: "DAYS", alerts: "ALERTS", mine: P.view === "bought" ? "RETURNS" : "MINE", acc: "ACCURACY", deep: DP.symbol ? "DEEP" : "DEEP ALL", upkeep: "SOURCES", ann: "ANN", short: "SHORT", rebal: "REBAL", who: "WHO", crowd: "CROWD", today: "TODAY" };
  const company = (s: string) => !MARKET.test(resolveSymbol(s, fixedSymbols()));
  const onPage = S.view === "co" ? coSymbol || S.symbol : ["why", "peers", "people", "move", "days"].includes(S.view) ? D.symbol : S.view === "deep" && DP.symbol ? DP.symbol : S.symbol;
  // The Economy and list pages keep which view they are on in localStorage.
  const eco = () => { try { return JSON.parse(localStorage.getItem("mm.eco") ?? "{}").view ?? "brief"; } catch { return "brief"; } };
  const now = S.view === "eco" ? (eco() === "map" ? "MAP" : `ECON ${eco().toUpperCase()}`) : S.view === "risk" ? (localStorage.getItem("mm.risk.tab") ?? "corr").toUpperCase() : here[S.view] ?? "";
  toggleScreens({
    here: now,
    share: company(onPage) ? onPage : company(D.symbol) && D.symbol ? D.symbol : onPage,
    isCompany: company,
    chart: openSymbol,
    // Sectors and Swarm are one page drawn two ways: here each name opens its own.
    run: (cmd) => { if (cmd === "SECT") { M.swarm = false; saveMarket(); } run(cmd); },
  });
}

/** An empty page to draw on. Each gets its own, so that an answer that comes after a page was left
 *  finds the page it was for, out of sight, and not the one that is open by then. */
function blankPage(): HTMLElement {
  const el = document.createElement("div");
  el.className = "view-in";
  $("#view").replaceChildren(el);
  return el;
}

function show(v: View) {
  // The line at the bottom is about the page being left.
  if (v !== S.view) setStatus("");
  S.view = v;
  document.querySelectorAll<HTMLButtonElement>(".fkeys button").forEach((b, i) => b.classList.toggle("on", ["help", "work", "wall", "scan", "", "", "", "", "settings", "cal", "news", "eco", "mkt", "sect", "find", "why", "alerts", "mine", "today"][i] === v));
  const el = blankPage();
  studio?.destroy();
  studio = null;
  destroyG2();
  destroyEconomy();
  if (v === "work") renderWork(el);
  else if (v === "wall") { el.innerHTML = `<div class="wall"></div>`; renderWall(); }
  else if (v === "scan") renderScanView(el);
  else if (v === "settings") renderSettings(el);
  else if (v === "cal") renderCalendar(el, { openSymbol, setStatus, openFunds: () => show("rebal") });
  else if (v === "news") renderNewsView(el, S.symbol, openSymbol, () => show("ann"));
  else if (v === "co") renderCompany(el, coSymbol || S.symbol, { openSymbol, setStatus, openDeep }).catch((e) => setStatus(String(e)));
  else if (v === "cong") { renderCongress(el, { openSymbol, setStatus }, congArg).catch((e) => setStatus(String(e))); congArg = ""; }
  else if (v === "ann") renderAnnounced(el, { openSymbol, setStatus, quote: (s) => S.quotes.get(s) }).catch((e) => setStatus(String(e)));
  else if (v === "short") renderShorts(el, { openSymbol, setStatus }).catch((e) => setStatus(String(e)));
  else if (v === "rebal") renderRebalance(el, { setStatus }).catch((e) => setStatus(String(e)));
  else if (v === "who") renderWho(el, { openSymbol, setStatus }).catch((e) => setStatus(String(e)));
  else if (v === "today") renderHighlights(el, { setStatus, open: run }).catch((e) => setStatus(String(e)));
  else if (v === "crowd") renderCrowd(el, { setStatus, open: run }).catch((e) => setStatus(String(e)));
  else if (v === "mine") renderMine(el, { openSymbol, setStatus, openWhy: (s, p) => { D.period = p; localStorage.setItem("mm.dig.period", p); openDig(s, "why"); } }).catch((e) => setStatus(String(e)));
  else if (v === "acc") renderAccuracy(el, { openSymbol, setStatus, showWeek: showSavedWeek }).catch((e) => setStatus(String(e)));
  else if (v === "deep") renderDeep(el, { openSymbol, setStatus, openCompany, fixed: fixedSymbols() }).catch((e) => setStatus(String(e)));
  else if (v === "after") renderAfter(el, { openSymbol, setStatus }).catch((e) => setStatus(String(e)));
  else if (v === "risk") { renderRisk(el, { openSymbol, setStatus }, riskLists(), S.list, riskTab).catch((e) => setStatus(String(e))); riskTab = undefined; }
  else if (v === "mkt") renderMarketPage(el, { openSymbol, setStatus, show }).catch((e) => setStatus(String(e)));
  else if (v === "heat") renderHeatPage(el, { openSymbol, setStatus, show }).catch((e) => setStatus(String(e)));
  else if (v === "value") renderValuePage(el, { openSymbol, setStatus, show }).catch((e) => setStatus(String(e)));
  else if (v === "race") renderRacePage(el, { openSymbol, setStatus, show }).catch((e) => setStatus(String(e)));
  else if (v === "sect") renderSectorPage(el, { openSymbol, setStatus, show }).catch((e) => setStatus(String(e)));
  else if (v === "health") renderHealthPage(el, { openSymbol, setStatus, show }).catch((e) => setStatus(String(e)));
  else if (v === "rot") renderRotationPage(el, { openSymbol, setStatus, show }).catch((e) => setStatus(String(e)));
  else if (v === "find") renderFindPage(el, { openSymbol, setStatus, show }).catch((e) => setStatus(String(e)));
  else if (v === "why" || v === "peers" || v === "people" || v === "move" || v === "days" || v === "alerts") {
    const draw = { why: renderWhy, peers: renderPeers, people: renderPeople, move: renderMove, days: renderDays, alerts: renderAlerts }[v];
    draw(el, { openSymbol, setStatus, show, openCompany, openCalendar: () => show("cal"), fixed: fixedSymbols() }).catch((e) => setStatus(String(e)));
  }
  else if (v === "eco") { renderEconomy(el, openSymbol, ecoCountry || undefined, ecoView).catch((e) => setStatus(String(e))); ecoCountry = ""; ecoView = undefined; }
  else if (v === "dock") renderDock(el, { setStatus, openSettings: () => show("settings") }).catch((e) => setStatus(String(e)));
  else if (v === "upkeep") renderUpkeep(el, { setStatus, version: S.info?.version ?? "", openBackups: showBackups }).catch((e) => setStatus(String(e)));
  else renderHelp(el);
  renderTape();
}

// ── Workspace ──────────────────────────────────────────────────────────────

function pane(code: string, title: string, id: string, tools = "", cls = "") {
  return `<section class="pane ${cls}" id="${id}"><header><span class="code">${code}</span><span class="title">${title}</span><span class="sp"></span>${tools}</header><div class="body"></div></section>`;
}

/** Says so in boxes that have nothing yet. What they show later goes over it. */
function waitingBoxes(words: string, ids: string[]) {
  for (const id of ids) {
    const body = document.querySelector<HTMLElement>(`#${id} > .body`);
    if (body && (!body.childElementCount || body.querySelector(":scope > .waits"))) body.innerHTML = `<div class="empty waits">${words}</div>`;
  }
}

function renderWork(el: HTMLElement) {
  el.innerHTML = `<div class="work">
    <div class="col" style="grid-area:w">
      ${pane("W1", "WATCHLIST", "p-watch", `<button id="wl-group" title="Group the list by market or sector">${GROUP_LABEL[getGroup()]}</button><button id="wl-cols" title="Choose extra columns for this list">COLS</button><button id="wl-add" title="Add tickers (F8)">ADD</button><button id="wl-new" title="New watchlist">NEW</button>`, "grow")}
      ${pane("MV", "MOVERS", "p-movers", `<button id="mv-pin" class="tool" title="Show movers on the pinned side panel">PIN</button><button id="mv-set" class="tool">LIST</button>`)}
      ${pane("CG", "CONGRESS", "p-cong", `<span class="cg-tabs"></span><button id="cg-full" title="All US Congress trades (CONG)">FULL</button>`)}
    </div>
    <div class="col mid" style="grid-area:g">
    <section class="pane grow" id="p-studio">
      <header><span class="code">G1</span><span class="title">CHART STUDIO</span><span class="sp"></span>
        <button id="st-blocks" title="Turn workspace blocks on and off, and move them (BLOCKS)">BLOCKS</button><button id="st-g2" class="${g2State().on ? "on" : ""}" title="A second chart under this one (G2)">G2</button><button id="st-mk" title="The companies in this market, or in the market this share belongs to (MKT)">MKT</button><button id="st-why" title="Why did it move? The market's part, its sector's and its own (WHY)">WHY</button><button id="st-co" title="Company details: what it does, value, figures by year, dates (DES)">CO</button><button id="st-pin" title="Pin this chart to the side panel (F6)">PIN</button><button id="st-reload" title="Download this history again">RELOAD</button></header>
      <div class="studio-head"></div>
      <div class="ev-strip"></div>
      <div class="toolbar">
        ${RANGES.map((r) => `<button class="tool rg" data-r="${r}">${r}</button>`).join("")}
        <button class="tool" id="st-tools" title="Show or hide the chart's other buttons, which make room for the chart when it is short">TOOLS</button>
        <span class="sep"></span>
        <button class="tool nzd" id="st-nzd">NZ$</button>
        <span class="sep"></span>
        <button class="tool sty" data-s="candles">CANDLE</button><button class="tool sty" data-s="line">LINE</button><button class="tool sty" data-s="area">AREA</button>
        <span class="sep"></span>
        ${(["sma20", "sma50", "sma200", "kal", "mkt", "bb", "vol", "rsi", "macd", "sr", "trend", "sig", "log", "ev", "news", "cong"] as (keyof Overlays)[]).map((k) => `<button class="tool ov" data-o="${k}" ${k === "ev" ? `title="Results, dividends, splits, annual reports, and the big releases and rate decisions for this market"` : k === "news" ? `title="News stories from Newsdesk"` : k === "cong" ? `title="US Congress members' trades in this share (▲C bought, ▼C sold; daily and longer charts)"` : k === "mkt" ? `title="The S&amp;P 500 (or the home market: Settings) drawn from the share's price at the left edge: share above the line = ahead of the market since then. Daily and longer charts"` : k === "kal" ? `title="Kalman trend: a smooth trend line that follows the price with less lag than a moving average"` : ""}>${{ sma20: "MA20", sma50: "MA50", sma200: "MA200", kal: "KALMAN", mkt: "VS MKT", bb: "BOLL", vol: "VOL", rsi: "RSI", macd: "MACD", sr: "S/R", trend: "TREND", sig: "SIGNALS", log: "LOG", ev: "EVENTS", news: "NEWS DOTS", cong: "CONGRESS" }[k]}</button>`).join("")}
        <span class="sep"></span>
        <button class="tool" id="dr-line" title="Draw a trend line: click start then end">╱ LINE</button><button class="tool" id="dr-h" title="Draw a level">― LEVEL</button><button class="tool" id="dr-clear">CLEAR</button>
        <span class="sep"></span>
        <button class="tool ${F.on ? "on" : ""}" id="st-fc" title="Forecast lines, by several methods, with how good each has been (FORECAST)">FORECAST</button>
      </div>
      <div class="toolbar fc-strip" style="display:none"></div>
      <div class="chart-wrap"><div class="chart-el"></div><div class="legend"></div><div class="drawing-hint" style="display:none"></div></div>
    </section>
    ${g2State().on ? g2Pane() : ""}
    </div>
    <div class="bottom" style="grid-area:b">
    <section class="pane" id="p-read">
      <header><span class="code">TR</span><span class="title">TREND READ</span><span class="nzd-tag"></span><span class="sp"></span><span class="code">LV</span><span class="title">LONG VIEW</span></header>
      <div class="body"></div>
    </section>
    <section class="pane" id="p-news">
      <header><span class="code">NW</span><span class="title">NEWS</span><span class="ntabs"></span><span class="sp"></span><button id="nw-full" title="All news (F11)">FULL</button></header>
      <div class="body"></div>
    </section>
      ${pane("FA", "FORECASTS", "p-fcast", `<button id="fa-full" title="The whole forecast record (ACCURACY)">FULL</button>`)}
    </div>
    <div class="col" style="grid-area:r">
      ${pane("M1", "WORLD MARKETS", "p-markets", "", "grow")}
      ${pane("X1", "MACRO BOARD", "p-macro", "", "grow")}
      ${pane("RG", "REGIME", "p-regime", `<span class="muted" title="Calm, normal or stressed, from a hidden Markov model fitted on each market's daily moves">MARKET MOOD</span>`)}
    </div>
  </div>`;

  setupLayout(el.querySelector<HTMLElement>(".work")!);
  // These wait for an answer, which can take some seconds while prices are being downloaded.
  waitingBoxes("Loading…", ["p-movers", "p-cong", "p-read", "p-news", "p-fcast"]);
  $("#wl-add").onclick = () => addDialog();
  $("#wl-group").onclick = () => {
    const g = GROUP_NEXT[getGroup()];
    setGroup(g);
    $("#wl-group").textContent = GROUP_LABEL[g];
    renderWatchlist();
  };
  $("#wl-cols").onclick = (ev) => colsMenu(ev as MouseEvent);
  $("#wl-new").onclick = async () => {
    const name = prompt("Name for the new watchlist");
    if (name?.trim()) { S.list = await api.createWatchlist(name.trim()); await loadLists(); renderWatchlist(); }
  };
  $("#mv-set").onclick = () => { moversAll = !moversAll; renderMovers(); };
  $("#mv-pin").onclick = async () => {
    const on = S.settings.pinned_movers !== "1";
    await api.setSetting("pinned_movers", on ? "1" : "0");
    S.settings.pinned_movers = on ? "1" : "0";
    toast(on ? "Movers added to the pinned panel (F7 opens it)" : "Movers taken off the pinned panel");
  };
  $("#st-pin").onclick = () => pinCurrent();
  $("#st-g2").onclick = () => toggleG2();
  $("#st-blocks").onclick = (ev) => blocksMenu(ev as MouseEvent);
  $("#st-mk").onclick = () => openMarket(S.symbol);
  $("#st-co").onclick = () => openCompany(S.symbol);
  $("#st-why").onclick = () => openDig("", "why");
  $("#st-reload").onclick = async () => { setStatus(`Downloading ${S.symbol} again…`); await api.redownload(S.symbol); loadSymbol(S.symbol, true); };

  const ov: Overlays = { ...DEFAULT_OVERLAYS, ...JSON.parse(localStorage.getItem("mm.ov") ?? "{}") };
  studio = new Studio($(".chart-el"), $(".legend"), $(".drawing-hint"));
  studio.ov = ov;
  studio.onNeedMore = loadMore;
  studio.style = (S.settings.chart_style as Style) || "candles";
  const syncTools = () => {
    document.querySelectorAll<HTMLButtonElement>(".rg").forEach((b) => b.classList.toggle("on", b.dataset.r === S.range));
    document.querySelectorAll<HTMLButtonElement>(".sty").forEach((b) => b.classList.toggle("on", b.dataset.s === studio!.style));
    document.querySelectorAll<HTMLButtonElement>(".ov").forEach((b) => b.classList.toggle("on", studio!.ov[b.dataset.o as keyof Overlays]));
  };
  document.querySelectorAll<HTMLButtonElement>(".rg").forEach((b) => (b.onclick = () => { setRange(b.dataset.r!); syncTools(); }));
  document.querySelectorAll<HTMLButtonElement>(".sty").forEach((b) => (b.onclick = () => {
    studio!.style = b.dataset.s as Style;
    api.setSetting("chart_style", studio!.style);
    S.settings.chart_style = studio!.style;
    studio!.render(true);
    g2Style(studio!.style);
    syncTools();
  }));
  document.querySelectorAll<HTMLButtonElement>(".ov").forEach((b) => (b.onclick = () => {
    const k = b.dataset.o as keyof Overlays;
    studio!.ov[k] = !studio!.ov[k];
    localStorage.setItem("mm.ov", JSON.stringify(studio!.ov));
    studio!.render(true);
    syncTools();
  }));
  // In a short pane the buttons and lines above the chart would leave it no room.
  const box = $("#p-studio");
  $("#st-tools").onclick = () => $("#st-tools").classList.toggle("on", box.classList.toggle("tools"));
  new ResizeObserver(([e]) => {
    const h = e.contentRect.height;
    box.classList.toggle("short", h < 480);
    box.classList.toggle("tiny", h < 300);
  }).observe(box);
  $("#st-nzd").onclick = () => toggleNzd();
  drawNzd();
  $("#dr-line").onclick = () => studio!.startDrawing("line");
  $("#dr-h").onclick = () => studio!.startDrawing("hline");
  $("#dr-clear").onclick = () => studio!.clearDrawings();
  syncTools();

  $("#nw-full").onclick = () => show("news");
  $("#st-fc").onclick = () => toggleForecast();
  $("#fa-full").onclick = () => show("acc");
  mountForecast({ symbol: () => S.symbol, range: () => S.range, draw: (f) => studio?.setForecast(f), drawn: () => studio?.drawn() ?? null, setStatus, full: () => { setScope(S.symbol); show("acc"); } });
  $("#cg-full").onclick = () => show("cong");
  renderWatchlist();
  renderMarkets();
  renderMacro();
  renderMovers();
  loadSymbol(S.symbol, true);
  mountG2({ g1Symbol: () => S.symbol, setStatus, close: () => toggleG2(false), style: () => (S.settings.chart_style as Style) || "candles" });
  loadRegimes();
}

/** The FORECASTS box, for the share on screen. */
function loadForecastBox() {
  const box = document.querySelector<HTMLElement>("#p-fcast");
  if (box) renderForecastBox(box, S.symbol, { openSymbol, showWeek: showSavedWeek, full: () => show("acc") });
}

/** A share's chart with the forecast saved for a week, on a range that shows it. */
function showSavedWeek(sym: string, monday: number) {
  newShare();
  showWeek(monday);
  const back = Date.now() / 86400000 - monday;
  const fits = S.range === "5D" ? back < 5 : S.range === "1M" ? back < 28 : ["3M", "6M", "YTD", "1Y", "5Y"].includes(S.range) && back <= 80;
  if (!fits) { S.range = back > 170 ? "1Y" : back > 80 ? "6M" : "3M"; localStorage.setItem("mm.range", S.range); }
  if (S.view !== "work" || sym !== S.symbol) { S.symbol = sym; localStorage.setItem("mm.symbol", sym); show("work"); return; }
  document.querySelectorAll<HTMLButtonElement>(".rg").forEach((b) => b.classList.toggle("on", b.dataset.r === S.range));
  loadSymbol(sym, true);
}

function loadRegimes() {
  const box = document.querySelector<HTMLElement>("#p-regime");
  if (box) renderRegimeBox(box, { openSymbol, setStatus });
}

/** The watchlists for the RISK pages. */
const riskLists = () => S.lists.map((l) => ({ id: l.id, name: l.name, symbols: l.items.map((i) => i.symbol).filter(Boolean) }));

function quoteRow(sym: string, name: string, opts: { spark?: boolean; itemId?: number; year?: WatchInfo } = {}) {
  const q = S.quotes.get(sym);
  const c = change(q);
  const sel = sym === S.symbol ? "sel" : "";
  const sp = opts.spark ? `<td class="spark">${miniChart(S.sparks[sym] ?? [], { w: 70, h: opts.year ? 14 : 18, base: q?.prev_close })}${opts.year ? `<span class="wl-yr" title="${yearWords(opts.year)}">${opts.year.place52 == null ? "" : range52(opts.year.place52, "wide")}</span>` : ""}</td>` : "";
  const err = q?.error && q.price == null ? ` title="${esc(q.error)}"` : "";
  return `<tr class="click ${sel}" data-s="${esc(sym)}"${opts.itemId ? ` data-i="${opts.itemId}"` : ""}${err}>
    <td class="sym">${esc(sym.replace(/^\^/, ""))}</td><td class="name">${esc(name)}</td>${sp}
    <td class="num">${price(q?.price)}</td><td class="num ${tone(c)}">${stoppedMark(q) || pct(c)}</td></tr>`;
}

function bindRows(root: HTMLElement) {
  root.querySelectorAll<HTMLElement>("tr[data-s]").forEach((r) => (r.onclick = () => openSymbol(r.dataset.s!)));
}

async function search(words: string) {
  try {
    const f = await api.search(words);
    setStatus(f.length ? `Found: ${f.map((x) => `${x.symbol} (${x.name})`).join(" · ")}` : `Nothing found for ${words}`);
  } catch (e) { setStatus(String(e)); }
}

// ── Right-click menu ──────────────────────────────────────────────────────
// On any symbol (watchlist, markets, macro board, movers, scanner, ticker tape, graph wall,
// calendar and news tickers): open, pin, add to a watchlist, remove from this one.

function closeMenu() {
  document.querySelector(".ctx")?.remove();
}

async function contextMenu(e: MouseEvent) {
  const t = e.target as HTMLElement;
  if (t.closest("input, textarea, .toolbar")) return;
  // Above a chart, the share on it.
  const head = t.closest<HTMLElement>(".studio-head, #p-g2 > header");
  if (head) head.dataset.s = head.matches(".studio-head") ? S.symbol : g2State().symbol;
  const host = t.closest<HTMLElement>("[data-s], tr[data-i]");
  const onTape = t.closest(".tape");
  if (!host && onTape) {
    e.preventDefault();
    closeMenu();
    await api.tickerMenu();
    return;
  }
  if (!host) return;
  e.preventDefault();
  closeMenu();
  await loadOwnAlerts();
  const sym = host.dataset.s ?? "";
  // A row of the watchlist pane can be removed (unlisted companies have no symbol).
  const itemId = host.closest("#p-watch") && host.dataset.i ? Number(host.dataset.i) : null;
  const name = sym ? `${sym.replace(/^\^/, "")}  ${label(sym) !== sym ? label(sym) : ""}`.trim() : host.dataset.l ?? "";
  const items: ([string, () => void] | null)[] = [];
  if (sym) {
    items.push([`Chart in G1`, () => openSymbol(sym)], [`Chart in G2${g2State().on ? "" : " (turns it on)"}`, () => openSecond(sym)]);
    if (!/[\^=]|-USD$|\.NYB$/.test(sym)) items.push([`Company details`, () => openCompany(sym)], [`Ten years in detail`, () => openDeep(sym)], [`Why did it move?`, () => openDig(sym, "why")], [`Closest rivals`, () => openDig(sym, "peers")], [`Insiders and analysts`, () => openDig(sym, "people")], [`Expected move`, () => openDig(sym, "move")]);
    if (/^\^|^(ES|NQ)=F$|^000300\.SS$/.test(sym) && sym !== "^VIX") items.push([`Companies in this market`, () => openMarket(sym)]);
    items.push([`Year by day`, () => openDig(sym, "days")]);
    const q = S.quotes.get(sym);
    if (q?.stopped && q.name) items.push([`Look for its new ticker`, () => search(q.name!)]);
    const pinned = S.pins.find((p) => p.symbol === sym);
    items.push(pinned
      ? [`Unpin from side panel`, async () => { await api.removePin(pinned.id); S.pins = await api.pins(); setStatus(`Unpinned ${sym}`); }]
      : [`Pin to side panel`, async () => { await api.addPin("chart", sym, "1D"); S.pins = await api.pins(); setStatus(`Pinned ${sym}. F7 opens the panel.`); }]);
    const docked = dockList().includes(sym);
    items.push([`${docked ? "✓ " : ""}Show on Window Dock`, () => api.dockShow(sym, !docked).then(setStatus, (e) => setStatus(String(e)))]);
    items.push([`Alert when above a price…`, () => { startAlert(`${sym} > `); show("alerts"); }], [`Alert when below a price…`, () => { startAlert(`${sym} < `); show("alerts"); }]);
    if (S.ownAlerts.has(sym)) items.push([S.ownAlerts.get(sym) ? `Alerts: drop its own ${S.ownAlerts.get(sym)}% step` : `Unmute alerts`, () => ownAlert(sym, null)]);
    if (S.ownAlerts.get(sym) !== 0) items.push([`Mute alerts for this share`, () => ownAlert(sym, 0)]);
    items.push(null);
    for (const w of S.lists) {
      const has = w.items.some((i) => i.symbol === sym);
      items.push([has ? `✓ In ${w.name}` : `Add to ${w.name}`, has ? () => undefined : async () => {
        await api.addItems(w.id, sym);
        await loadLists();
        await loadSparks();
        if (S.view === "work") { renderWatchlist(); renderMovers(); }
        setStatus(`Added ${sym} to ${w.name}`);
      }]);
    }
    items.push([`Add to a new watchlist…`, async () => {
      const n = prompt("Name for the new watchlist");
      if (!n?.trim()) return;
      const id = await api.createWatchlist(n.trim());
      await api.addItems(id, sym);
      await loadLists();
      if (S.view === "work") renderWatchlist();
      setStatus(`Added ${sym} to ${n.trim()}`);
    }]);
  }
  if (itemId != null) {
    items.push(null);
    items.push([`Remove from ${current()?.name ?? "this list"}`, async () => {
      await api.removeItem(itemId);
      await loadLists();
      renderWatchlist();
      renderMovers();
      setStatus(`Removed ${name}`);
    }]);
  }
  if (onTape) items.push(null, [`Ticker settings…`, () => api.tickerMenu()]);
  if (!items.length) return;
  const m = document.createElement("div");
  m.className = "ctx";
  m.innerHTML = `<div class="ctx-h">${esc(name)}</div>` + items.map((it, i) => (it ? `<button data-i="${i}" ${it[0].startsWith("✓ In ") ? "disabled" : ""}>${esc(it[0])}</button>` : `<hr>`)).join("");
  document.body.appendChild(m);
  const r = m.getBoundingClientRect();
  m.style.left = `${Math.min(e.clientX, window.innerWidth - r.width - 4)}px`;
  m.style.top = `${Math.min(e.clientY, window.innerHeight - r.height - 4)}px`;
  m.querySelectorAll<HTMLButtonElement>("button[data-i]").forEach((b) => (b.onclick = () => { closeMenu(); items[Number(b.dataset.i)]![1](); }));
}

function renderWatchlist() {
  const p = document.querySelector<HTMLElement>("#p-watch .body");
  if (!p) return;
  const w = current();
  const tabs = `<div class="tabs">${S.lists.map((l) => `<button data-l="${l.id}" class="${l.id === w?.id ? "on" : ""}" title="Double-click to rename">${esc(l.name)} <span class="muted">${l.items.length}</span></button>`).join("")}</div>`;
  let rows = "";
  if (!w || !w.items.length) {
    rows = `<div class="empty">This list is empty. Press <code>F8</code> or type <code>ADD NVDA, FPH.NZ, 2330.TW</code> in the command line. Paste a whole list at once (one per line or comma separated). Use Yahoo symbols: NZ shares end in <code>.NZ</code>, Australian in <code>.AX</code>. Unlisted companies can be added as <code>Name (private)</code>.</div>`;
  } else {
    const cols = listCols(w.id).map((k) => COLS.find((c) => c.key === k)!).filter(Boolean);
    const sort = getSort();
    const group = getGroup();
    const base = (i: (typeof w.items)[number]) => ({ sym: i.symbol || i.label, name: S.quotes.get(i.symbol)?.name ?? "", q: S.quotes.get(i.symbol), chg: change(S.quotes.get(i.symbol)) });
    let items = [...w.items];
    if (sort) items = sorted(items, (i) => (i.symbol ? sortValue(sort.key, base(i), S.winfo.get(i.symbol)) : null), sort.dir);
    const arrow = (k: string) => (sort?.key === k ? (sort.dir === 1 ? " ▲" : " ▼") : "");
    const th = (k: string, text: string, cls = "", help = "") => `<th class="srt ${cls}" data-k="${k}"${help ? ` title="${esc(help)}"` : ""}>${text}${arrow(k)}</th>`;
    const ncol = 5 + cols.length;
    const row = (i: (typeof w.items)[number]) => {
      if (!i.symbol) return `<tr data-i="${i.id}" data-l="${esc(i.label)}" title="Right-click for options"><td class="sym muted" colspan="${ncol}">${esc(i.label)} <span class="chip flat">unlisted</span></td></tr>`;
      const inf = S.winfo.get(i.symbol);
      const extra = cols.map((c) => { const t = inf && c.tone ? c.tone(inf) : null; return `<td class="${c.key === "sector" || c.key === "industry" || c.key === "country" || c.key === "market" ? "txt" : "num"} ${t == null ? "" : tone(t)}">${inf ? c.show(inf) : "—"}</td>`; }).join("");
      return quoteRow(i.symbol, base(i).name, { spark: true, itemId: i.id, year: yearBars() ? inf : undefined }).replace(/<\/tr>\s*$/, `${extra}</tr>`);
    };
    let body = "";
    if (group === "none") body = items.map(row).join("");
    else {
      const groups = new Map<string, typeof items>();
      for (const i of items) {
        const g = groupOf(group, S.winfo.get(i.symbol), !i.symbol);
        groups.set(g, [...(groups.get(g) ?? []), i]);
      }
      const names = [...groups.keys()].sort((a, b) => (a === "Unlisted" || a === "Not downloaded yet" ? 1 : b === "Unlisted" || b === "Not downloaded yet" ? -1 : a.localeCompare(b)));
      body = names.map((g) => `<tr class="grp"><td colspan="${ncol}">${esc(g)} <span class="muted">${groups.get(g)!.length}</span></td></tr>${groups.get(g)!.map(row).join("")}`).join("");
    }
    rows = `<table class="t wl"><thead><tr>${th("sym", "SYM", "", "Click a heading to sort; again to reverse; a third time for list order")}${th("name", "NAME")}<th${yearBars() ? ` title="Today's chart. The bar under it shows where the price sits between its lowest (left) and highest (right) of the last year; green near the high, orange near the low"` : ""}>TODAY</th>${th("last", "LAST", "num")}${th("chg", "CHG", "num")}${cols.map((c) => th(c.key, c.head, "num", c.help)).join("")}</tr></thead><tbody>${body}</tbody></table>`;
  }
  p.innerHTML = tabs + `<div class="wl-scroll">${rows}</div>`;
  p.querySelectorAll<HTMLElement>("th.srt").forEach((h) => (h.onclick = () => {
    const k = h.dataset.k!;
    nextSort(getSort(), k, ["sym", "name", "sector", "industry", "country", "market", "rec"].includes(k));
    renderWatchlist();
  }));
  p.querySelectorAll<HTMLButtonElement>(".tabs button").forEach((b) => {
    b.onclick = async () => {
      S.list = Number(b.dataset.l);
      localStorage.setItem("mm.list", String(S.list));
      await loadSparks();
      renderWatchlist();
      renderMovers();
    };
    b.ondblclick = async () => {
      const l = S.lists.find((x) => x.id === Number(b.dataset.l))!;
      const name = prompt("Rename watchlist (leave empty to delete it)", l.name);
      if (name === null) return;
      if (name.trim()) await api.renameWatchlist(l.id, name.trim());
      else if (S.lists.length > 1 && confirm(`Delete the watchlist ${l.name}?`)) await api.deleteWatchlist(l.id);
      await loadLists();
      renderWatchlist();
    };
  });
  bindRows(p);
}

/** The BLOCKS menu: turn workspace blocks on and off, and choose where each one sits. */
function blocksMenu(ev: MouseEvent) {
  ev.stopPropagation();
  document.querySelector(".blocks-menu")?.remove();
  const m = document.createElement("div");
  m.className = "ctx cols-menu blocks-menu";
  const draw = () => {
    const row = (b: { id: string; code: string; title: string; on: boolean }, area: Area, i: number, n: number) => {
      const fixed = b.id === "p-studio", g2 = b.id === "p-g2";
      return `<div class="bl-row"><label><input type="checkbox" ${g2 ? "data-g2" : `data-b="${b.id}"`}${b.on ? " checked" : ""}${fixed ? " disabled" : ""}> <b>${esc(b.code)}</b> ${esc(b.title)}</label>
        <button data-mv="${b.id}" data-by="-1" title="${area === "b" ? "Move left" : "Move up"}"${i === 0 ? " disabled" : ""}>${area === "b" ? "◂" : "▴"}</button><button data-mv="${b.id}" data-by="1" title="${area === "b" ? "Move right" : "Move down"}"${i === n - 1 ? " disabled" : ""}>${area === "b" ? "▸" : "▾"}</button>
        <select data-at="${b.id}" title="Where this block sits"${fixed ? " disabled" : ""}>${AREAS.map(([a, name]) => `<option value="${a}"${a === area ? " selected" : ""}>${name}</option>`).join("")}</select></div>`;
    };
    m.innerHTML = `<div class="muted">Tick to show. Move with the arrows and the list, or drag a block's title bar.</div>
      ${blocks().map((g) => `<div class="bl-h">${esc(g.name.toUpperCase())}</div>${g.blocks.map((b, i) => row(b, g.area, i, g.blocks.length)).join("") || `<div class="muted">empty</div>`}`).join("")}
      ${g2State().on ? "" : `<label><input type="checkbox" data-g2> <b>G2</b> CHART 2</label>`}
      <hr><label><input type="checkbox" data-wide${isWide() ? " checked" : ""}> Bottom row runs the full width</label>
      <div class="bl-foot"><button data-all>ALL ON</button><button data-std title="Every block back where it started; sizes and which are on stay">STANDARD PLACES</button></div>`;
    m.querySelectorAll<HTMLInputElement>("input[data-b]").forEach((i) => (i.onchange = () => showBlock(i.dataset.b!, i.checked)));
    m.querySelectorAll<HTMLButtonElement>("button[data-mv]").forEach((b) => (b.onclick = () => { nudgeBlock(b.dataset.mv!, b.dataset.by === "1" ? 1 : -1); draw(); }));
    m.querySelectorAll<HTMLSelectElement>("select[data-at]").forEach((i) => (i.onchange = () => { placeBlock(i.dataset.at!, i.value as Area); draw(); }));
    m.querySelector<HTMLInputElement>("input[data-g2]")!.onchange = () => { m.remove(); toggleG2(); };
    m.querySelector<HTMLInputElement>("input[data-wide]")!.onchange = (e) => setBottomWide((e.target as HTMLInputElement).checked);
    m.querySelector<HTMLButtonElement>("button[data-all]")!.onclick = () => { blocks().flatMap((g) => g.blocks).forEach((b) => showBlock(b.id, true)); draw(); };
    m.querySelector<HTMLButtonElement>("button[data-std]")!.onclick = () => { standardPlaces(); draw(); };
  };
  draw();
  const r = (ev.target as HTMLElement).getBoundingClientRect();
  m.style.left = `${Math.max(4, r.right - 380)}px`;
  m.style.top = `${r.bottom + 2}px`;
  document.body.appendChild(m);
  m.onclick = (e) => e.stopPropagation();
  setTimeout(() => document.addEventListener("click", () => m.remove(), { once: true }), 0);
}

/** The COLS menu: tick columns for the current list, or pick a ready-made set. */
function colsMenu(ev: MouseEvent) {
  ev.stopPropagation();
  const w = current();
  if (!w) return;
  document.querySelector(".cols-menu")?.remove();
  const on = new Set(listCols(w.id));
  const m = document.createElement("div");
  m.className = "ctx cols-menu";
  m.innerHTML = `<div class="muted">Sets: ${PRESETS.map(([n]) => `<button data-p="${esc(n)}">${esc(n)}</button>`).join("")}</div>
    ${COLS.map((c) => `<label title="${esc(c.help)}"><input type="checkbox" data-c="${c.key}"${on.has(c.key) ? " checked" : ""}> ${esc(c.head)}</label>`).join("")}
    <hr><label title="A small bar under each row's chart: where the price sits between its lowest and highest of the last year"><input type="checkbox" data-year${yearBars() ? " checked" : ""}> Year range under TODAY</label>
    <div class="muted">Company details download in the background, about 40 every 10 minutes, and refresh weekly.</div>`;
  const r = (ev.target as HTMLElement).getBoundingClientRect();
  m.style.left = `${r.left}px`;
  m.style.top = `${r.bottom + 2}px`;
  document.body.appendChild(m);
  const save = (cols: string[]) => { setListCols(w.id, cols); renderWatchlist(); };
  m.querySelectorAll<HTMLInputElement>("input[data-c]").forEach((i) => (i.onchange = () => {
    const keys = COLS.map((c) => c.key).filter((k) => m.querySelector<HTMLInputElement>(`input[data-c="${k}"]`)!.checked);
    save(keys);
  }));
  m.querySelector<HTMLInputElement>("input[data-year]")!.onchange = (e) => { setYearBars((e.target as HTMLInputElement).checked); renderWatchlist(); };
  m.querySelectorAll<HTMLButtonElement>("button[data-p]").forEach((b) => (b.onclick = () => {
    const cols = PRESETS.find((p) => p[0] === b.dataset.p)![1];
    m.querySelectorAll<HTMLInputElement>("input[data-c]").forEach((i) => (i.checked = cols.includes(i.dataset.c!)));
    save(cols);
  }));
  m.onclick = (e) => e.stopPropagation();
  setTimeout(() => document.addEventListener("click", () => m.remove(), { once: true }), 0);
}

function fixedTable(list: Fixed[]) {
  let g = "";
  const rows = list.map((f) => {
    const head = f.group !== g ? `<tr class="grp"><td colspan="5">${esc(f.group)}</td></tr>` : "";
    g = f.group;
    return head + quoteRow(f.symbol, f.label, { spark: true });
  });
  return `<table class="t"><tbody>${rows.join("")}</tbody></table>`;
}

/** Narrow panes: the market's name (S&P 500, NZD/USD) in place of its Yahoo code, which shows on hover. */
function labelRows(p: HTMLElement) {
  p.querySelectorAll<HTMLTableRowElement>("tr[data-s]").forEach((r) => {
    const name = r.querySelector(".name"), sym = r.querySelector<HTMLElement>(".sym");
    if (name && sym && name.textContent) {
      sym.textContent = name.textContent;
      sym.title = r.dataset.s ?? "";
    }
    name?.remove();
  });
}

function renderMarkets() {
  const p = document.querySelector<HTMLElement>("#p-markets .body");
  if (!p || !S.info) return;
  p.innerHTML = fixedTable(S.info.markets);
  labelRows(p);
  bindRows(p);
}

function renderMacro() {
  const p = document.querySelector<HTMLElement>("#p-macro .body");
  if (!p || !S.info) return;
  p.innerHTML = fixedTable(S.info.macro_board);
  labelRows(p);
  bindRows(p);
}

let moversAll = false;
async function renderMovers() {
  const p = document.querySelector<HTMLElement>("#p-movers .body");
  if (!p) return;
  const syms = moversAll ? allWatched() : listSymbols();
  document.querySelector("#mv-set")!.textContent = moversAll ? "ALL LISTS" : "THIS LIST";
  if (!syms.length) { p.innerHTML = `<div class="empty">Movers appear once the watchlist has tickers.</div>`; return; }
  let m: Movers;
  try { m = await api.movers(syms, 5); } catch { p.innerHTML = `<div class="empty">Movers not available.</div>`; return; }
  const row = (q: Quote) => quoteRow(q.symbol, q.name ?? "");
  p.innerHTML = `<table class="t"><tbody>
    <tr class="grp"><td colspan="5">RISING ${m.rising} · FALLING ${m.falling}</td></tr>
    ${m.up.map(row).join("")}${m.down.length && m.up.length ? `<tr class="grp"><td colspan="5"></td></tr>` : ""}${m.down.map(row).join("")}</tbody></table>`;
  p.querySelectorAll(".name").forEach((n) => n.remove());
  bindRows(p);
}

// ── Symbol, chart and read ─────────────────────────────────────────────────

function openSymbol(sym: string) {
  sym = resolveSymbol(sym, [...(S.info?.markets ?? []), ...(S.info?.macro_board ?? [])]);
  if (!sym) return;
  if (S.view !== "work") show("work");
  loadSymbol(sym, true);
}

/** Opens a share in the second chart, G2, and shows that if it is off or shrunk. */
function openSecond(sym: string) {
  sym = resolveSymbol(sym, [...(S.info?.markets ?? []), ...(S.info?.macro_board ?? [])]);
  if (!sym) return;
  if (S.view !== "work") show("work");
  if (g2State().on) g2Open(sym); else toggleG2(true, sym);
  showBlock("p-g2", true);
}

/** Shows or hides G2 under the chart studio. A new G2 starts on G1's share over a longer range. */
function toggleG2(on = !g2State().on, symbol?: string) {
  const was = g2State();
  setG2({ on, ...(symbol ? { symbol } : on && !was.on ? { symbol: S.symbol, range: S.range === "5Y" || S.range === "10Y" ? "MAX" : "5Y" } : {}) });
  if (S.view === "work") show("work");
}

/** Charts in NZ dollars, or in the money each share trades in. */
function toggleNzd() {
  S.nzd = !S.nzd;
  localStorage.setItem("mm.nzd", S.nzd ? "1" : "0");
  drawNzd();
  if (S.view === "work") loadSymbol(S.symbol, false);
  else if (S.view === "wall") renderWall();
  else setStatus(S.nzd ? "Charts are in NZ dollars" : "Charts are in the money each share trades in");
}

/** The NZ$ button: faded when this one can't be, or already is. */
function drawNzd(asIs?: string | null) {
  const b = document.querySelector<HTMLButtonElement>("#st-nzd");
  if (!b) return;
  b.classList.toggle("on", S.nzd);
  b.classList.toggle("idle", S.nzd && !!asIs);
  b.title = S.nzd && asIs ? `${asIs}, so this chart stays as it is` : "The chart and the trend read in NZ dollars, each bar at the exchange rate of its own time: what the share did for you (NZD)";
}

function setRange(r: string) {
  S.range = r;
  localStorage.setItem("mm.range", r);
  loadSymbol(S.symbol, true);
}

/** The chart was dragged past its first bar: load the next longer range (1M → 3M → … → MAX)
 *  and keep the view where it was, so the empty space fills with older history. */
async function loadMore() {
  const order = ["1D", "5D", "1M", "3M", "6M", "1Y", "5Y", "10Y", "20Y", "MAX"];
  const i = order.indexOf(S.range === "YTD" ? "6M" : S.range);
  if (i < 0 || i === order.length - 1 || !studio) return;
  const seq = ++loadSeq, sym = S.symbol, r = order[i + 1];
  setStatus(`Loading older ${sym} history (${r})…`);
  try {
    const [chart, an] = await Promise.all([api.chart(sym, r, S.nzd), api.analysis(sym, S.nzd).catch(() => null)]);
    if (seq !== loadSeq || !studio || sym !== S.symbol) return;
    S.range = r;
    S.abroad = chart.abroad ? { ...chart.abroad, symbol: sym } : null;
    localStorage.setItem("mm.range", r);
    document.querySelectorAll<HTMLButtonElement>(".rg").forEach((b) => b.classList.toggle("on", b.dataset.r === r));
    S.analysis = an;
    studio.extend(chart, an);
    loadForecast();
    renderQuoteHead(chart.change_pct);
    loadEvents(sym);
    setStatus(`${sym} · ${chart.bars.length} bars of ${chart.bar_label} (${r}; ${chart.abroad?.from ? firstRate(chart.abroad) : "drag further left for more"})`);
  } catch (e) {
    setStatus(`Could not load more of ${sym}: ${e}`);
  }
}

let loadSeq = 0;
async function loadSymbol(sym: string, fit: boolean) {
  const seq = ++loadSeq;
  if (sym !== S.symbol) newShare();
  S.symbol = sym;
  localStorage.setItem("mm.symbol", sym);
  document.querySelectorAll<HTMLElement>("tr[data-s]").forEach((r) => r.classList.toggle("sel", r.dataset.s === sym));
  renderQuoteHead();
  setStatus(`Loading ${sym} ${S.range}…`);
  drawCongressBox(sym);
  try {
    const [chart, an] = await Promise.all([api.chart(sym, S.range, S.nzd), api.analysis(sym, S.nzd).catch(() => null)]);
    if (seq !== loadSeq || !studio) return;
    S.abroad = chart.abroad ? { ...chart.abroad, symbol: sym } : null;
    drawNzd(chart.as_is);
    S.analysis = an;
    if (fit) studio.setData(chart, an);
    else { studio.setData(chart, an); }
    loadForecast(true);
    loadForecastBox();
    renderQuoteHead(chart.change_pct);
    renderRead();
    loadEvents(sym);
    const np = document.querySelector<HTMLElement>("#p-news");
    if (np) renderNewsPane(np, sym, openSymbol);
    setStatus(chart.bars.length ? `${sym} · ${chart.bars.length} bars of ${chart.bar_label}${chart.abroad ? ` in NZ dollars${chart.abroad.from ? ` (${firstRate(chart.abroad)})` : ""}` : chart.as_is ? ` · NZ$: ${chart.as_is}` : ""}` : `No prices found for ${sym}. Check the symbol (try SEARCH ${sym}).`);
  } catch (e) {
    setStatus(`Could not load ${sym}: ${e}`);
    if (seq === loadSeq) waitingBoxes("Nothing to show: the chart could not be loaded.", ["p-read", "p-news", "p-fcast"]);
  }
}

/** Yahoo's exchange rates don't go back as far as many shares do. */
const firstRate = (a: Abroad) => `the exchange rates start in ${new Date(a.from! * 1000).toLocaleDateString("en-NZ", { month: "long", year: "numeric" })}`;

/** Years of events and days of news to ask for, by chart range. */
function eventSpan(range: string): [number, number] {
  const years: Record<string, number> = { "5Y": 5, "10Y": 10, "20Y": 20, MAX: 60 };
  const y = years[range] ?? 2;
  const days: Record<string, number> = { "1D": 3, "5D": 8, "1M": 35, "3M": 95, "6M": 190, YTD: 370, "1Y": 370 };
  return [y, days[range] ?? 365 * Math.min(y, 5)];
}

let eventsSeq = 0;
async function loadEvents(sym: string) {
  const seq = ++eventsSeq;
  loadAnnounced(sym);
  loadShort(sym);
  loadCongress(sym);
  const [years, days] = eventSpan(S.range);
  const [events, news] = await Promise.all([
    api.chartEvents(sym, years).catch(() => [] as CalEvent[]),
    api.news(sym, days).catch((e) => ({ stories: [] as Story[], note: String(e) })),
  ]);
  if (seq !== eventsSeq || sym !== S.symbol || !studio) return;
  studio.setEvents(events, news.stories);
  renderEventStrip(events, news.stories, news.note);
}

/** How much of an Australian or US share is sold short, beside its price. */
async function loadShort(sym: string) {
  const x = /\.AX$/.test(sym) || !/[.^=]/.test(sym) ? await api.shareShort(sym).catch(() => null) : null;
  if (sym !== S.symbol) return;
  S.short = x;
  renderQuoteHead();
}

/** What the company told NZX or the ASX: marks on the chart. */
async function loadAnnounced(sym: string) {
  if (!/\.(NZ|AX)$/.test(sym)) { studio?.setAnnounced([]); return; }
  const told = await api.shareAnnouncements(sym, eventSpan(S.range)[1]).catch(() => [] as Announced[]);
  if (sym === S.symbol) studio?.setAnnounced(told);
}

/** Congress members' trades in the workspace box. It doesn't wait for the chart. */
function drawCongressBox(sym: string) {
  const box = document.querySelector<HTMLElement>("#p-cong");
  if (box) renderCongressBox(box, sym, { openSymbol, setStatus, full: () => show("cong") });
}

/** Congress members' trades in this share, marked on the chart. */
async function loadCongress(sym: string) {
  // Only US-listed shares are in the reports.
  if (/[.^=]/.test(sym) || sym.includes("-USD")) { studio?.setCongress([]); return; }
  const v = await api.congress({ symbol: sym, days: 0, limit: 3000 }).catch(() => null);
  if (sym !== S.symbol || !studio) return;
  studio.setCongress(v?.trades ?? []);
}

/** Under the quote line: what is coming up for this symbol, and a news count. */
function renderEventStrip(events: CalEvent[], news: Story[], note: string | null) {
  const el = document.querySelector<HTMLElement>(".ev-strip");
  if (!el) return;
  const now = new Date();
  const today = `${now.getFullYear()}-${String(now.getMonth() + 1).padStart(2, "0")}-${String(now.getDate()).padStart(2, "0")}`;
  const coming = events.filter((e) => e.date >= today);
  const pick = [
    coming.find((e) => e.kind === "results"),
    coming.find((e) => e.kind === "dividend"),
    ...coming.filter((e) => e.kind === "rates").slice(0, 1),
    ...coming.filter((e) => e.kind === "data").slice(0, 2),
  ].filter(Boolean) as CalEvent[];
  const day = (d: string) => new Date(d + "T00:00:00Z").toLocaleDateString("en-NZ", { timeZone: "UTC", day: "numeric", month: "short" });
  const parts = pick.sort((a, b) => a.date.localeCompare(b.date)).map((e) => `<span><b>${esc(day(e.date))}</b> ${esc(e.symbol ? "" : e.country + " ")}${esc(e.title)}${e.confirmed ? "" : " (est.)"}</span>`);
  const n = news.length;
  parts.push(note ? `<span class="muted" title="${esc(note)}">news: ${esc(note)}</span>` : `<span class="muted">${n} news stor${n === 1 ? "y" : "ies"} on the chart</span>`);
  el.innerHTML = `<span class="muted">COMING</span>${parts.join("")}`;
}

function renderQuoteHead(rangeChange?: number | null) {
  const el = document.querySelector<HTMLElement>(".studio-head");
  if (!el) return;
  const q = S.quotes.get(S.symbol) ?? S.analysis?.quote ?? null;
  const c = change(q);
  const rc = rangeChange !== undefined ? rangeChange : (el.dataset.rc ? Number(el.dataset.rc) : null);
  if (rangeChange !== undefined) el.dataset.rc = rangeChange == null ? "" : String(rangeChange);
  const a = S.analysis?.symbol === S.symbol ? S.analysis : null;
  const ab = S.nzd && S.abroad?.symbol === S.symbol ? S.abroad : null;
  // What the share did, what its currency did, and the two together.
  const both = ab ? ` in NZ$ <span class="nzd-split" title="The share's change in its own currency, and that currency's change against the NZ dollar. Together they make the change in NZ dollars">share <span class="${tone(ab.own_pct)}">${pct(ab.own_pct)}</span>, ${esc(ab.currency)} <span class="${tone(ab.rate_pct)}">${pct(ab.rate_pct)}</span></span>` : "";
  el.innerHTML = `<span class="s">${esc(S.symbol)}</span><span class="n">${esc(label(S.symbol))}</span>
    <span class="p">${price(q?.price)}</span>${stoppedMark(q) || `<span class="${tone(c)}">${q?.prev_close && q?.price != null ? (c! >= 0 ? "▲ " : "▼ ") + price(Math.abs(q.price - q.prev_close)) : ""} ${pct(c)}</span>`}
    <span class="muted">${esc(q?.currency ?? "")}${ab && q?.price != null ? ` = <b class="nzd-now">NZ$${price(q.price * ab.each)}</b>` : ""}</span>
    <span class="muted">${S.range} <span class="${tone(rc)}">${pct(rc)}</span>${both}</span>
    <span class="muted">day ${price(q?.day_low)}–${price(q?.day_high)}</span>
    <span class="muted">vol ${big(q?.volume)}${a?.avg_volume ? ` (avg ${big(a.avg_volume)})` : ""}</span>
    ${a ? `<span><span class="dot ${a.open ? "open" : ""}"></span> ${esc(a.exchange)} ${a.open ? "open" : "closed"}</span>` : ""}
    ${S.short?.symbol === S.symbol ? shortChip(S.short) : ""}
    ${q?.error && !q.stopped ? `<span class="err" title="${esc(q.error)}">⚠ last fetch failed</span>` : ""}`;
  el.querySelector<HTMLButtonElement>(".sh-chip")?.addEventListener("click", () => { shortFor(S.symbol, (s) => s); show("short"); });
}

function renderRead() {
  const p = document.querySelector<HTMLElement>("#p-read .body");
  if (!p) return;
  const a = S.analysis;
  document.querySelector("#p-read .nzd-tag")!.textContent = a?.in_home ? "in NZ$" : "";
  if (!a) { p.innerHTML = `<div class="empty">No analysis yet.</div>`; return; }
  const t = a.trend;
  const returns = `<div class="returns">${a.returns.map(([k, v]) => `<div><small>${k}</small><span class="${tone(v)}">${pct(v, 1)}</span></div>`).join("")}</div>`;
  const left = t
    ? `<div class="trio">${([["SHORT", t.short], ["MEDIUM", t.medium], ["LONG", t.long]] as [string, string | null][]).map(([k, d]) => `<div><small>${k}</small><b class="${dirTone(d)}">${dirArrow(d)} ${d ?? "—"}</b></div>`).join("")}</div>
      <table class="t"><tbody>${t.rows.map((r) => `<tr><td class="muted">${esc(r.label)}</td><td class="${r.tone > 0 ? "up" : r.tone < 0 ? "down" : ""}">${esc(r.value)}</td><td class="muted">${esc(r.why)}</td></tr>`).join("")}
      <tr><td class="muted">Levels</td><td>S1 <span class="up">${price(t.support)}</span> · R1 <span class="down">${price(t.resistance)}</span></td><td class="muted">52w ${price(t.low_52w)}–${price(t.high_52w)}</td></tr></tbody></table>`
    : `<div class="empty">Not enough daily history for a trend read yet.</div>`;
  const L = a.long;
  const right = `${returns}
    ${L ? `<div class="kv">
      <span class="k">History</span><span>${L.years.toFixed(0)} years${a.first_bar ? ` (since ${dateStr(a.first_bar)})` : ""}</span>
      <span class="k">Growth a year</span><span class="${tone(L.growth_a_year)}">${pct(L.growth_a_year * 100, 1)}</span>
      <span class="k">Worst fall</span><span class="down">${pct(L.worst_fall * 100, 0)} (${L.worst_fall_year})</span>
      <span class="k">Years up</span><span>${L.years_up} of ${L.full_years}</span>
      <span class="k">vs 4-yr average</span><span class="${tone(L.vs_4y_average)}">${pct((L.vs_4y_average ?? NaN) * 100, 0)}</span>
      </div>` : `<div class="empty">Long view needs a year of monthly history.</div>`}
    <div>${(t?.signals ?? []).slice(0, 5).map((s) => `<div class="sig"><small>${dateStr(s.t)}</small><span class="${s.tone > 0 ? "up" : s.tone < 0 ? "down" : ""}">${esc(s.text)}</span></div>`).join("")}</div>`;
  p.innerHTML = `<div class="read"><div>${left}</div><div>${right}</div></div>`;
}

async function pinCurrent() {
  const r = ["1D", "5D", "1M", "3M", "6M", "1Y"].includes(S.range) ? S.range : "1D";
  await api.addPin("chart", S.symbol, r);
  S.pins = await api.pins();
  toast(`Pinned ${S.symbol} (${r}). F7 opens the pinned panel.`);
}

// ── Graph wall ─────────────────────────────────────────────────────────────

/** Graph wall card sizes: minimum card width and chart height, in pixels. */
const WALL_SIZES: Record<string, [number, number]> = { S: [180, 54], M: [230, 74], L: [340, 130], XL: [480, 200], XXL: [680, 300] };
const wallSize = () => (WALL_SIZES[localStorage.getItem("mm.wallSize") ?? ""] ? localStorage.getItem("mm.wallSize")! : "M");

async function renderWall() {
  const el = document.querySelector<HTMLElement>(".wall");
  if (!el || !S.info) return;
  const size = WALL_SIZES[wallSize()];
  el.style.setProperty("--card-w", `${size[0]}px`);
  el.classList.toggle("big", size[0] >= 340 && size[0] < 600);
  el.classList.toggle("huge", size[0] >= 600);
  const sets: [string, string, string[]][] = [
    ["markets", "World markets", S.info.markets.map((m) => m.symbol)],
    ["macro", "Currencies, rates, commodities", S.info.macro_board.map((m) => m.symbol)],
    ...S.lists.map((w) => [`wl${w.id}`, w.name, w.items.map((i) => i.symbol).filter(Boolean)] as [string, string, string[]]),
  ];
  const chosen = S.wallSet === "all" ? sets : sets.filter((s) => s[0] === S.wallSet);
  const bar = `<div class="wall-bar">
    ${["1D", "5D", "1M", "3M", "6M", "1Y", "5Y"].map((r) => `<button class="tool wr ${r === S.wallRange ? "on" : ""}" data-r="${r}">${r}</button>`).join("")}
    <span class="sep" style="width:1px;height:16px;background:var(--line)"></span>
    <span class="muted">SIZE</span>${Object.keys(WALL_SIZES).map((z) => `<button class="tool wz ${z === wallSize() ? "on" : ""}" data-z="${z}">${z}</button>`).join("")}
    <span class="sep" style="width:1px;height:16px;background:var(--line)"></span>
    <button class="tool ws ${S.wallSet === "all" ? "on" : ""}" data-w="all">ALL</button>
    ${sets.map((s) => `<button class="tool ws ${S.wallSet === s[0] ? "on" : ""}" data-w="${s[0]}">${esc(s[1].toUpperCase())}</button>`).join("")}
    <span class="sep" style="width:1px;height:16px;background:var(--line)"></span>
    <button class="tool wn ${S.nzd ? "on" : ""}" title="The charts and their changes in NZ dollars (NZD)">NZ$</button>
    <span class="muted" style="margin-left:8px">Click a chart to open it in the studio.</span></div>`;
  const syms = [...new Set(chosen.flatMap((s) => s[2]))];
  let series: Record<string, [number, number][]> = {};
  let base: Record<string, number | null> = {};
  const home = new Map<string, Abroad>();
  if (S.wallRange === "1D" && !S.nzd) {
    series = S.sparks;
    syms.forEach((s) => (base[s] = S.quotes.get(s)?.prev_close ?? null));
    const missing = syms.filter((s) => !series[s]);
    if (missing.length) Object.assign(series, await api.sparklines(missing));
  } else {
    const charts = await Promise.all(syms.map((s) => api.chart(s, S.wallRange, S.nzd).catch(() => null)));
    charts.forEach((c, i) => {
      if (!c) return;
      series[syms[i]] = c.bars.map((b) => [b.t, b.c]);
      base[syms[i]] = c.bars[0]?.o ?? null;
      if (c.abroad) home.set(syms[i], c.abroad);
      // A day counts from the close before it.
      const last = c.bars[c.bars.length - 1];
      if (S.wallRange === "1D" && last && c.change_pct != null) base[syms[i]] = last.c / (1 + c.change_pct / 100);
    });
  }
  const card = (s: string) => {
    const q = S.quotes.get(s);
    const pts = series[s] ?? [];
    const b = base[s];
    const c = S.wallRange === "1D" && !S.nzd ? change(q) : pts.length && b ? (pts[pts.length - 1][1] / b - 1) * 100 : null;
    return `<div class="card" data-s="${esc(s)}"><div class="row"><b>${esc(label(s))}</b><span class="${tone(c)}">${pct(c)}</span></div>
      <div class="row muted"><span>${esc(s)}</span><span>${home.has(s) && q?.price != null ? `NZ$${price(q.price * home.get(s)!.each)}` : price(q?.price)}</span></div>${miniChart(pts, { w: size[0], h: size[1], base: b, labels: true })}</div>`;
  };
  el.innerHTML = bar + chosen.map(([, name, list]) => (list.length ? `<h3>${esc(name)}</h3><div class="wall-grid">${list.map(card).join("")}</div>` : "")).join("");
  el.querySelectorAll<HTMLButtonElement>(".wz").forEach((b) => (b.onclick = () => { localStorage.setItem("mm.wallSize", b.dataset.z!); renderWall(); }));
  el.querySelector<HTMLButtonElement>(".wn")!.onclick = toggleNzd;
  el.querySelectorAll<HTMLButtonElement>(".wr").forEach((b) => (b.onclick = () => { S.wallRange = b.dataset.r!; localStorage.setItem("mm.wallRange", S.wallRange); renderWall(); }));
  el.querySelectorAll<HTMLButtonElement>(".ws").forEach((b) => (b.onclick = () => { S.wallSet = b.dataset.w!; localStorage.setItem("mm.wallSet", S.wallSet); renderWall(); }));
  el.querySelectorAll<HTMLElement>(".card").forEach((c) => (c.onclick = () => openSymbol(c.dataset.s!)));
}

// ── Scanner ────────────────────────────────────────────────────────────────

async function renderScanView(el: HTMLElement) {
  el.innerHTML = `<div class="full">${pane("SC", "TREND SCANNER", "p-scan", `<span class="muted">all watchlists + world markets · click a header to sort · click a row to chart it</span>`, "grow")}</div>`;
  const syms = [...new Set([...allWatched(), ...(S.info?.markets ?? []).map((m) => m.symbol)])];
  setStatus(`Scanning ${syms.length} symbols…`);
  S.scan = await api.scanner(syms);
  setStatus(`Scanned ${S.scan.length} of ${syms.length} (the rest have no daily history yet).`);
  drawScan();
}

function drawScan() {
  const p = document.querySelector<HTMLElement>("#p-scan .body");
  if (!p) return;
  const rank = (d: string | null) => (d === "Up" ? 1 : d === "Down" ? -1 : 0);
  const key: Record<string, (r: ScanRow) => number | string> = {
    symbol: (r) => r.symbol, agree: (r) => -(r.agree * 10 + rank(r.medium) * 3 + rank(r.short)), short: (r) => -rank(r.short), medium: (r) => -rank(r.medium),
    long: (r) => -rank(r.long), rsi: (r) => -(r.rsi ?? 0), high: (r) => -r.from_high_pct, low: (r) => r.from_low_pct, chg: (r) => -(change(S.quotes.get(r.symbol)) ?? -999),
  };
  const k = key[S.scanSort] ?? key.agree;
  const rows = [...S.scan].sort((a, b) => { const x = k(a), y = k(b); return x < y ? -1 : x > y ? 1 : 0; });
  const d = (x: string | null) => `<span class="${dirTone(x)}">${dirArrow(x)} ${x ?? "—"}</span>`;
  const th = (id: string, t: string, num = false) => `<th class="${num ? "num" : ""}" data-k="${id}" style="cursor:pointer">${t}${S.scanSort === id ? " ▾" : ""}</th>`;
  p.innerHTML = `<table class="t"><thead><tr>${th("symbol", "SYMBOL")}<th>NAME</th>${th("chg", "TODAY", true)}${th("agree", "ALIGNED")}${th("short", "SHORT")}${th("medium", "MEDIUM")}${th("long", "LONG")}${th("rsi", "RSI", true)}${th("high", "VS 52W HIGH", true)}${th("low", "VS 52W LOW", true)}<th>LATEST SIGNAL</th></tr></thead><tbody>
  ${rows.map((r) => {
    const q = S.quotes.get(r.symbol), c = change(q);
    const rs = r.rsi == null ? "—" : r.rsi.toFixed(0);
    const rsTone = r.rsi == null ? "" : r.rsi > 70 ? "down" : r.rsi < 30 ? "up" : "";
    return `<tr class="click" data-s="${esc(r.symbol)}"><td class="sym">${esc(r.symbol)}</td><td class="name">${esc(label(r.symbol))}</td><td class="num ${tone(c)}">${stoppedMark(q) || pct(c)}</td>
      <td>${r.agree > 0 ? `<span class="chip up">ALL UP</span>` : r.agree < 0 ? `<span class="chip down">ALL DOWN</span>` : `<span class="chip flat">MIXED</span>`}</td>
      <td>${d(r.short)}</td><td>${d(r.medium)}</td><td>${d(r.long)}</td><td class="num ${rsTone}">${rs}</td>
      <td class="num ${tone(r.from_high_pct)}">${pct(r.from_high_pct, 1)}</td><td class="num">${pct(r.from_low_pct, 1)}</td>
      <td>${r.latest ? `<span class="muted">${dateStr(r.latest.t)}</span> <span class="${r.latest.tone > 0 ? "up" : r.latest.tone < 0 ? "down" : ""}">${esc(r.latest.text)}</span>` : ""}</td></tr>`;
  }).join("")}</tbody></table>`;
  p.querySelectorAll<HTMLElement>("th[data-k]").forEach((h) => (h.onclick = () => { S.scanSort = h.dataset.k!; drawScan(); }));
  p.querySelectorAll<HTMLElement>("tr[data-s]").forEach((r) => (r.onclick = () => openSymbol(r.dataset.s!)));
}

// ── Settings and help ──────────────────────────────────────────────────────

const pick = (now: string, list: [string, string][]) => list.map(([v, words]) => `<option value="${v}" ${now === v ? "selected" : ""}>${words}</option>`).join("");

/** The symbols shown on Window Dock, in order. */
const dockList = () => (S.settings.dock_prices ?? "").split(",").filter(Boolean);

/** The ones on Window Dock on the Settings page, to reorder or remove. */
function drawDockList() {
  const box = document.querySelector<HTMLElement>("#docklist");
  if (!box) return;
  const list = dockList();
  box.innerHTML = list.length
    ? `<table class="t"><tbody>${list.map((s, i) => `<tr data-s="${esc(s)}"><td><b>${esc(s)}</b></td><td class="name">${esc(label(s))}</td><td class="num"><button class="tool" data-up="${i}" title="Move up" ${i ? "" : "disabled"}>▲</button><button class="tool" data-down="${i}" title="Move down" ${i < list.length - 1 ? "" : "disabled"}>▼</button><button class="tool" data-off="${i}" title="Take off Window Dock">✕</button></td></tr>`).join("")}</tbody></table>`
    : `<div class="muted">None chosen.</div>`;
  const save = async (next: string[]) => {
    S.settings.dock_prices = next.join(",");
    drawDockList();
    await api.setSetting("dock_prices", S.settings.dock_prices).catch((e) => setStatus(String(e)));
  };
  const swap = (i: number) => { const n = [...list]; [n[i], n[i + 1]] = [n[i + 1], n[i]]; save(n); };
  box.querySelectorAll<HTMLButtonElement>("button").forEach((b) => (b.onclick = () => {
    const { up, down, off } = b.dataset;
    if (off != null) save(list.filter((_, i) => i !== Number(off)));
    else swap(up != null ? Number(up) - 1 : Number(down));
  }));
}

/** A switch for each view offered to Window Dock. */
async function drawDockViews() {
  const list = await api.dockSwitches().catch(() => []);
  const box = document.querySelector<HTMLElement>("#dockviews");
  if (!box) return;
  box.innerHTML = list.map((v) => `<label><input type="checkbox" value="${esc(v.key)}" ${v.on ? "checked" : ""}> ${esc(v.name)} <span class="muted">${esc(v.what)}</span></label>`).join("");
  box.querySelectorAll<HTMLInputElement>("input").forEach((i) => (i.onchange = () =>
    api.setSetting(i.value, i.checked ? "1" : "0").then(() => setStatus("Saved"), (e) => { i.checked = !i.checked; setStatus(String(e)); })));
}

function renderSettings(el: HTMLElement) {
  const s = S.settings, docked = s.float_dock === "1" ? "disabled" : "";
  el.innerHTML = `<div class="full"><section class="pane grow"><header><span class="code">F9</span><span class="title">SETTINGS</span></header><div class="body settings">
    <div class="set-cols"><div>
      <div class="box" id="updates"><h4>This version</h4><div class="muted">Loading…</div></div>
      <div class="box"><h4>Prices</h4>
        <label>Refresh open markets every <input type="number" min="10" step="5" data-k="quote_secs" value="${esc(s.quote_secs)}"> seconds</label>
        <label>Refresh closed markets every <input type="number" min="60" step="60" data-k="closed_secs" value="${esc(s.closed_secs)}"> seconds</label>
      </div>
      <div class="box"><h4>Alerts</h4>
        <label>Tell me when a watchlist share moves <input type="number" min="0" max="100" step="0.5" id="alertpct" disabled> % or more in a day <span class="muted">0 turns it off</span></label>
        <label><button class="tool" id="alertpage">Choose alerts</button><span class="muted">what to be told about, for which shares, pop-ups or not, quiet hours, pausing (ALERTS)</span></label>
      </div>
      <div class="box"><h4>Window Dock</h4>
        <div class="muted">The separate bar at the side of the screen.</div>
        <label><input type="checkbox" data-k="dock_prices_on" ${s.dock_prices_on !== "0" ? "checked" : ""}> Show today's change for these on the bar</label>
        <div id="docklist"></div>
        <div class="muted">Up to 6. To add one, right-click it anywhere and choose Show on Window Dock.</div>
        <div>In the card beside MarketMonitor's button (with more than one, scroll through them on the dock):</div>
        <div id="dockviews"></div>
        <label><button class="tool" id="dockpage">Preview</button><span class="muted">what Window Dock is sent, about as it shows it (DOCK)</span></label>
      </div>
      <div class="box"><h4>Newsletter reader</h4>
        <label><input type="checkbox" data-k="reader_file" ${s.reader_file === "1" ? "checked" : ""}> Write a page of market moves for the newsletter reader on this PC</label>
        <div class="muted">After Wall Street closes and after the ASX closes, and up to twice a day more when a main market moves far. Never your holdings, watchlists or alerts. Switching it off deletes the file.</div>
      </div>
      <div class="box"><h4>Ticker</h4>
        <label>Size <select data-k="tape_size">${["small", "medium", "large", "huge"].map((v) => `<option ${(s.tape_size || "medium") === v ? "selected" : ""}>${v}</option>`).join("")}</select>
          speed <select data-k="tape_speed">${["very slow", "slow", "medium", "fast"].map((v) => `<option ${(s.tape_speed || "slow") === v ? "selected" : ""}>${v}</option>`).join("")}</select> <span class="muted">hover the ticker to pause it; right-click it for these settings</span></label>
        <label>Share market indexes among the companies <select data-k="tape_indexes">${pick(s.tape_indexes || "mostly", [["mostly", "mostly ones whose market is open"], ["open", "only while their market is open"], ["all", "all of them, open or not"], ["none", "none"]])}</select></label>
        <div class="muted">Open ones (green dot) come round every few companies. "Mostly" also shows the last close of the NZX 50, ASX 200, S&amp;P 500 and Nasdaq once each while they are shut.</div>
        <label><input type="checkbox" data-k="tape_other" ${s.tape_other !== "0" ? "checked" : ""}> Currencies, rates, commodities and crypto too</label>
        <label><input type="checkbox" data-k="news_tape" ${s.news_tape !== "0" ? "checked" : ""}> News ticker under it</label>
        <label><input type="checkbox" data-k="news_prices" ${s.news_prices !== "0" ? "checked" : ""}> Show the company's price and move beside its news</label>
        <label>Keep the ticker along the top of the screen <select data-k="float_tape" ${docked}>${pick(s.float_tape || "minimised", [["minimised", "when the window is minimised"], ["tray", "when it is minimised or closed to the tray"], ["always", "always, even with the window open"], ["off", "never"]])}</select></label>
        <label><input type="checkbox" data-k="float_reserve" ${docked} ${s.float_reserve !== "0" ? "checked" : ""}> Other windows start below it <span class="muted">off: it lies over the top of them, title bars and browser tabs included</span></label>
        <label><input type="checkbox" data-k="float_news" ${s.float_news === "1" ? "checked" : ""}> With the news ticker as a second line there</label>
        <label><input type="checkbox" data-k="float_dock" ${s.float_dock === "1" ? "checked" : ""}> Let Window Dock place it</label>
        <div class="muted">For the separate Window Dock app: the ticker is an ordinary window that stays open, never moves itself and does not go on top.</div>
      </div>
    </div><div>
      <div class="box" id="backups"><h4>Backups</h4><div class="muted">Loading…</div></div>
      <div class="box"><h4>Data</h4>
        <div>Prices and history are saved in <code>${esc(S.info?.home ?? "")}\\data</code>. History downloads once, then only new bars are fetched.</div>
        <label><button class="tool" id="cleardl">Delete downloaded prices</button><span class="muted">keeps watchlists, pins and settings; everything downloads again</span></label>
      </div>
      <div class="box"><h4>Window</h4>
        <label>Workspace blocks: drag a title bar to move one, or pick its place in the BLOCKS menu; drag the edges between them to resize; ▁ shrinks one to its title; double-click a title to fill the workspace (Esc to put it back). <button class="tool" id="reset-layout">Reset layout</button></label>
        <label><input type="checkbox" id="startup" disabled> Open in the tray when Windows starts <span class="muted">weekly forecasts are made ahead only if it runs between Saturday and Monday morning</span></label>
        <label><input type="checkbox" data-k="close_to_tray" ${s.close_to_tray !== "0" ? "checked" : ""}> Closing the window keeps MarketMonitor running in the tray</label>
        <label><input type="checkbox" data-k="pinned_on_top" ${s.pinned_on_top !== "0" ? "checked" : ""}> Pinned panel stays on top of other windows</label>
        <label><button class="tool" id="openpin">Open pinned panel</button><button class="tool" id="closepin">Close pinned panel</button></label>
        <label><button class="tool" id="quitapp">Quit MarketMonitor</button><span class="muted">or type QUIT, or use Quit in the tray menu</span></label>
      </div>
      <div class="box"><h4>News and calendar</h4>
        <label>Newsdesk address <input type="text" style="width:220px" data-k="newsdesk_url" value="${esc(s.newsdesk_url ?? "http://127.0.0.1:8020")}"> <span class="muted">news stories on charts (NEWS); this PC or home network only</span></label>
        <div class="muted">The calendar (F10) and chart EVENTS use Yahoo, ForexFactory, interest.co.nz and Nager.Date, saved in the data folder and checked every 30 minutes, and every few minutes while a big result is due.</div>
        <label>Worldmodel address <input type="text" style="width:220px" data-k="worldmodel_url" value="${esc(s.worldmodel_url ?? "http://127.0.0.1:8000")}"> <span class="muted">economy figures for the Economy page (F12); this PC or home network only</span></label>
        <label>FRED API key <input type="password" style="width:320px" data-k="fred_api_key" value="${esc(s.fred_api_key ?? "")}" placeholder="32 letters and digits"> <span class="muted">free from <a href="#" data-web="https://fredaccount.stlouisfed.org/apikeys">fredaccount.stlouisfed.org</a>; FRED turns away direct downloads, so tiles Worldmodel doesn't cover need it. Kept only on this PC.</span></label>
        <label>Economy series <input type="text" style="width:320px" data-k="econ_series" value="${esc(s.econ_series ?? "")}" placeholder="nz_cpi=CPALTT01NZQ659N; us_10y=GS10"> <span class="muted">swap the FRED series behind an Economy (F12) tile; the tile's tooltip shows its key and series</span></label>
      </div>
      <div class="box"><h4>Research</h4>
        <label><input type="checkbox" data-k="sec" data-on="on" data-off="off" ${s.sec !== "off" ? "checked" : ""}> Read US company announcements (SEC 8-K lists) for What happened next (AFTER)</label>
        <label>SEC contact <input type="text" style="width:260px" data-k="sec_contact" value="${esc(s.sec_contact ?? "")}" placeholder="an email address"> <span class="muted">the SEC asks programs to name a contact and may refuse without one; sent only to sec.gov</span></label>
        <label><input type="checkbox" data-k="deep_auto_read" ${s.deep_auto_read !== "0" ? "checked" : ""}> Have the model on this PC read each new annual report as it comes out (DEEP) <span class="muted">it uses the graphics card for some minutes; the figures are added either way</span></label>
        <label>NZX 50 companies <input type="text" style="width:260px" data-k="members:^NZ50" value="${esc(s["members:^NZ50"] ?? "")}" placeholder="built-in list"> <span class="muted">to replace the built-in list on the Markets page: tickers separated by commas.</span></label>
        <label>Regime markets <input type="text" style="width:260px" data-k="regime_symbols" value="${esc(s.regime_symbols ?? "^GSPC,^IXIC,^NZ50,^AXJO,^FTSE,^GDAXI,^N225,^HSI,^KS11,GC=F,BZ=F,NZDUSD=X,BTC-USD")}"> <span class="muted">markets read as calm, normal or stressed in the REGIME box</span></label>
      </div>
    </div></div>
    <div class="muted">Prices from Yahoo Finance (unofficial, can be delayed), Simplicity for its own funds.</div>
  </div></section></div>`;
  el.querySelectorAll<HTMLElement>("[data-web]").forEach((a) => (a.onclick = (ev) => { ev.preventDefault(); api.openWeb(a.dataset.web!).catch(() => undefined); }));
  el.querySelectorAll<HTMLInputElement>("input[data-k], select[data-k]").forEach((i) => (i.onchange = async () => {
    const v = i.type === "checkbox" ? (i.checked ? i.dataset.on ?? "1" : i.dataset.off ?? "0") : i.value;
    await api.setSetting(i.dataset.k!, v);
    S.settings[i.dataset.k!] = v;
    renderTape();
    renderNewsTape();
    if (i.dataset.k === "float_dock") el.querySelectorAll<HTMLInputElement>("[data-k=float_tape], [data-k=float_reserve]").forEach((x) => (x.disabled = v === "1"));
    setStatus(`Saved ${i.dataset.k}`);
  }));
  const start = $<HTMLInputElement>("#startup");
  api.startup().then((v) => { start.checked = v.on; start.disabled = !v.can; }).catch(() => undefined);
  start.onchange = async () => {
    try {
      start.checked = (await api.setStartup(start.checked)).on;
      setStatus(start.checked ? "MarketMonitor opens in the tray when Windows starts" : "MarketMonitor no longer opens with Windows");
    } catch (e) { start.checked = !start.checked; setStatus(String(e)); }
  };
  drawDockList();
  $("#dockpage").onclick = () => show("dock");
  $("#alertpage").onclick = () => show("alerts");
  // Kept with the choices on the ALERT page, not with the settings here.
  const pct = $<HTMLInputElement>("#alertpct");
  api.alertsView().then(({ prefs }) => { pct.value = String(prefs.how.move === "off" ? 0 : prefs.step_pct); pct.disabled = false; }).catch((e) => setStatus(String(e)));
  pct.onchange = async () => {
    const x = Number(pct.value);
    if (pct.value === "" || !(x >= 0 && x <= 100)) return setStatus("Type a number from 0 to 100");
    const p = (await api.alertsView()).prefs;
    if (x > 0) { p.step_pct = x; if (p.how.move === "off") p.how.move = "popup"; } else p.how.move = "off";
    await api.saveAlertPrefs(p);
    setStatus(x > 0 ? `You'll be told when a watchlist share moves ${x}% in a day` : "Alerts for moves in a day are off");
  };
  settingsDrawn = [drawDockViews(), renderBackups($("#backups"), setStatus), renderUpdates($("#updates"), setStatus)];
  $("#reset-layout").onclick = () => { resetLayout(); setStatus("Workspace layout reset"); };
  $("#openpin").onclick = () => api.openPinned();
  $("#closepin").onclick = () => api.closePinned();
  $("#quitapp").onclick = () => api.quit();
  $("#cleardl").onclick = async () => { if (confirm("Delete all downloaded prices? They will download again.")) { await api.clearDownloads(); setStatus("Downloaded prices deleted"); } };
}

function renderHelp(el: HTMLElement) {
  const rows: [string, string][] = [
    ["NVDA", "Open a symbol in the chart studio (Yahoo symbols: FPH.NZ, BHP.AX, 2330.TW, ^NZ50, NZDUSD=X, GC=F)"],
    ["NVDA 5Y", "Open with a range: 1D 5D 1M 3M 6M YTD 1Y 5Y 10Y 20Y MAX"],
    ["5Y", "Change the range of the current chart"],
    ["ADD NVDA, AMD", "Add to the current watchlist (or F8 to paste a list)"],
    ["RM NVDA", "Remove from the current watchlist (or right-click the row)"],
    ["WL Chips", "Switch to a watchlist, making it if new"],
    ["SEARCH fisher paykel", "Find a symbol by name (also ? fisher)"],
    ["PIN / PIN NVDA 1D", "Pin a chart to the side panel; UNPIN NVDA removes it"],
    ["PANEL", "Open the pinned side panel"],
    ["TICKER", "Choose what the ticker shows, and whether it stays on screen when minimised (Settings)"],
    ["DOCK", "What Window Dock is sent, drawn about as it shows it: the prices with their graphs, the alerts, and the views"],
    ["SOURCES", "Which outside sources work and what went wrong with the others, the background jobs, and the log (also the light in the bottom bar)"],
    ["UPDATE", "The newest version of MarketMonitor: what is new in it, and installing it from here"],
    ["BACKUP", "The daily copy of your lists, holdings, alerts, settings and layout: make one now, choose its folder, or put one back"],
    ["MENU", "Every screen, grouped by what it's for (also ☰ ALL SCREENS at the top, or Ctrl+K)"],
    ["WALL / SCAN / SET / HELP", "Graph wall, trend scanner, settings, this page"],
    ["REFRESH", "Fetch prices now"],
    ["QUIT", "Close MarketMonitor completely (closing the window keeps it in the tray)"],
    ["CAL / CAL MAR / CAL 2027-03", "Economic calendar for a month (F10)"],
    ["ECON / ECON US / ECON UK", "Economy page for a country (F12): NZ US AU EU UK JP CN CA"],
    ["ECON BRIEF / FIGURES / COMPARE / BANKS", "Economy page in one of its views"],
    ["ANN / ANN FPH.NZ / ANN ASX", "What companies told NZX and the ASX: yours, one share's, or a whole exchange's"],
    ["CONG / CONG NVDA / CONG smith", "US Congress members' share trades: all, one share, or one member"],
    ["MKT / MKT S&P 500", "The companies in a market: weight, change over a period, and how much each added to the index's move"],
    ["SECT / SECT NZX 50", "Sectors: totals up or down over a period, the companies in each, and private companies beside them"],
    ["HEAT / HEAT S&P 500", "A box for every company, grouped by sector: bigger means more weight, green is up, orange is down"],
    ["CONTRIB / CONTRIB NZX 50", "How the biggest risers and fallers add up to the index's move, as bars"],
    ["VALUE / VALUE NZX 50", "Every company by its P/E (last 12 months) and how much higher analysts expect profit to be next financial year: cheap and growing is the bottom right corner"],
    ["RACE / RACE S&P 500", "How the sectors changed places over 3 months to 2 years"],
    ["DAYS NVDA / DAYS NZX 50", "Every day of the last years as a coloured square, with each month's move and how it usually goes"],
    ["MAP", "The world coloured by share markets, inflation, growth, unemployment, debt or interest rates"],
    ["SWARM / SWARM S&P 500", "Every company as a dot, by sector and by how far it moved; bigger dots weigh more in the index"],
    ["HEALTH / HEALTH NZX 50", "Whether most companies or only a few are behind a market's rise or fall, over two years, for every market"],
    ["ROT / ROT S&P 500", "Sector rotation: which sectors are gaining or losing ground on their market"],
    ["FIND NZX, yield > 5, above 200d", "Idea finder: every company in the 16 markets that fits. FIND alone opens it with ready-made ideas"],
    ["WHY NVDA / WHY NVDA 1M", "Why did it move? How much was the market, its sector and itself, with results, ratings and news from then"],
    ["DEEP NVDA / DEEP ALL", "Ten years and more of a company's accounts, what changed each year, sales by division and region, and its annual reports; ALL puts every company you follow, and their rivals, side by side"],
    ["PEERS NVDA", "A company beside its closest rivals, private ones included"],
    ["INS NVDA", "Insiders' buying and selling, and analysts' rating changes"],
    ["MOVE NVDA", "How far option prices say a US share could move, and on its next results"],
    ["ALERT NVDA > 200 / ALERTS", "Be told when a price is reached; ALERTS sets everything else to be told about, how and when"],
    ["ALERT NVDA 8% / MUTE NVDA / UNMUTE NVDA", "Give a share its own daily move to be told about, or silence it"],
    ["MINE", "Your own shares: worth, gains, what drove them, against the market, and how much sits in one place"],
    ["RETURNS", "What your shares earned since you bought them, dividends and sales counted, against the same money in the S&P 500 and NZX 50"],
    ["AFTER", "What happened next: what shares did after each kind of event, against their market"],
    ["VS", "Every share in the list against the S&P 500 (or its home market) over 1W to 5Y: bars, lines and a table"],
    ["CORR", "How the shares in a list move together, and how that has changed (DCC-GARCH correlations)"],
    ["MIX", "Suggested mixes of the shares in a list: equal, by market value, least risk, Black-Litterman with your views"],
    ["BLOCKS", "Turn workspace blocks on and off and choose where each sits: left, middle, bottom or right (also the BLOCKS button on the chart studio). Or drag a block by its title bar"],
    ["G2", "A second chart under the chart studio; G2 NVDA opens NVDA in it, and so does Chart in G2 when you right-click a share"],
    ["TODAY", "Highlights: the things most worth a look now, in plain words, each with a button to the page behind it. Also HIGHLIGHTS or REVIEW"],
    ["CROWD", "What everyone else is doing and fearing: who is buying, borrowing, paying to be safe and betting on falls, each beside its own past"],
    ["WHO / WHO GOLD", "Who's buying: what pension funds, hedge funds, banks and small traders hold in the big markets' futures, and when that is unusual for them"],
    ["REBAL", "The days when index funds and balanced funds have to trade, which way they lean this month, and what markets did on such days before"],
    ["SHORT / SHORT NVDA / SHORT BHP.AX", "How much of each US or Australian share is sold short, and how that is changing"],
    ["NZD", "Charts in NZ dollars, or back to the money each share trades in (also the NZ$ button)"],
    ["KALMAN, VSM", "Chart lines: Kalman trend; the S&P 500 drawn from the share's price at the left edge"],
    ["FORECAST", "Forecast lines on the chart, on or off; FORECAST WEEKLY shows the one saved for this week"],
    ["ACCURACY / ACCURACY NVDA", "Every saved weekly forecast and how it did, for all shares or one"],
    ["DES / DES FPH.NZ", "Company details for the chart on screen or a symbol (also CO on the chart, or right-click)"],
    ["NEWS", "News page (F11): your watchlist companies, markets and finance, the share on screen"],
    ["EVENTS / MARKS", "Show or hide company dates and big releases (EVENTS) or news dots (MARKS) on the chart"],
    ["MA20 MA50 MA200 BOLL RSI MACD VOL LOG", "Toggle a chart overlay"],
  ];
  el.innerHTML = `<div class="full"><section class="pane grow"><header><span class="code">F1</span><span class="title">HELP</span></header><div class="body help">
    <p>Type in the command line at the top (press <code>/</code> to jump there), then Enter. Or press ☰ ALL SCREENS (Ctrl+K) and pick a page by what it is for. Arrow keys recall earlier commands.</p>
    <table>${rows.map(([c, d]) => `<tr><td><code>${esc(c)}</code></td><td>${esc(d)}</td></tr>`).join("")}</table>
    <p><b>Chart studio.</b> Ranges go back to the first trading day Yahoo has. Candles, line or area; 20/50/200-day averages, Bollinger bands, volume, RSI and MACD panes, log scale. S/R draws the support (S1) and resistance (R1) found from recent swing lows and highs, TREND the line through the latest swing points, SIGNALS marks crosses and RSI turns. Draw your own trend lines and levels with ╱ LINE and ― LEVEL; they are kept per symbol. The trend read under the chart explains each call.</p>
    <p><b>In NZ dollars.</b> NZ$ on the chart studio, on G2 and on the graph wall turns a share or index from abroad into NZ dollars, each bar at the exchange rate of its own time, so the chart shows what it really did for you. The line above the chart splits the change in two: what the share did, and what its currency did against the NZ dollar. The averages, the S&amp;P 500 line, the forecast and the trend read are then in NZ dollars too; lines and levels you draw are kept apart from those on the other chart. Yahoo's exchange rates start in December 2003, so MAX starts there. Shares that trade in NZ dollars stay as they are, and so do exchange rates, yields and the VIX.</p>
    <p><b>Forecasts.</b> FORECAST on the chart studio draws where a share might go, on any chart; switch each method on or off. AHEAD sets how far: up to a week on 1D and a month on 5D and 1M. 1D on AUTO shows only the likely range for the rest of the day, as the methods say nothing useful about one day. LIKELY RANGE says how far, not which way: the price should end inside the lighter band four times in five. TREND carries on the recent pace, GROWTH the long-run one, PULL BACK goes back to the last year's average, LOOK-ALIKES shows what followed the past stretches most like this one, AVERAGE is the average of those four, ANALYSTS heads for their price target and OPTIONS shows the move option prices expect (US shares). HOW GOOD? tries each on the share's own past, against simply saying the price won't move. NEW is worked out from the latest price; WEEKLY is the forecast of the week, saved before it began and never changed, with what happened over it. The FORECASTS box and the ACCURACY page keep the score for one share, the watchlist, a market's members or everything, measured after the week's first day, third day or at its end: ● was saved ahead, ○ was worked out afterwards from the prices known then. Past patterns, not advice.</p>
    <p><b>Calendar (F10).</b> A month at a glance: central bank decisions (highlighted), data releases with forecast, previous and actual figures, public holidays (hatched), and results and dividend dates for the companies in your watchlists. Times and dates are New Zealand time, so US releases show on the NZ morning they land. Results come within a few minutes of each release, with the forecast beside them; "was" marks a figure that has been changed since it was first published. Filter by economy and impact: MORE has another twenty economies, from Germany to Brazil, showing their high-impact releases only unless you untick that. Click a day for the details, a release for its past results and forecasts (with the long history where the Economy page has it), or double-click a company to chart it.</p>
    <p><b>Company (DES).</b> Press CO on the chart, right-click a share, or type <code>DES NVDA</code>. What the company does, its staff and leaders; size and value (market value, P/E, yield, price to book, beta, 52-week range); analysts' view and target; who owns it; figures by year or quarter (revenue, margins, profit, free cash flow, cash, debt, equity, shares) with growth; next results and ex-dividend dates, recent results against forecast, dividends, reports filed, and its Newsdesk stories. Details come from Yahoo Finance, saved for a day (REFRESH downloads again).</p>
    <p><b>Announcements (ANN).</b> What companies told NZX and the ASX: your own companies', or everyone's on one exchange, with the share's change that day. ★ is what the exchange marked price sensitive, and trading halts. The lists are read every ten minutes while companies report; the ASX's only when you follow a share there. Price-sensitive ones from your companies are also among the news and on the news ticker, and marked A on the chart (EVENTS); the ALERT page can tell you about them. NZX keeps only about two days on its list, so earlier ones from companies listed in both countries come from the ASX.</p>
    <p><b>Congress trades (CONG).</b> Share trades by US House and Senate members, from the Periodic Transaction Reports they must file within 45 days under the STOCK Act. Bought and sold by month, the members and shares with the most trading, and every trade; click a member or share to filter, double-click a trade for its chart. The CG box on the workspace shows the latest trades in your watchlist shares, the share on screen, or everyone; CONGRESS on the chart marks them (▲C bought, ▼C sold). Amounts are only disclosed as ranges, so totals use the middle of each range. Reports come from the House Clerk and Senate eFD sites (paper filings are scans and can't be read); the first download takes a few hours, then new reports are checked every few hours. Set <code>congress</code> to <code>off</code> in Settings to stop it.</p>
    <p><b>Market models.</b> All worked out on this PC from saved daily prices. The REGIME box reads each market as calm, normal or stressed with a hidden Markov model fitted on about ten years of daily moves (markets set in Settings), with the last year as a coloured strip. Watchlist columns VOL (how jumpy a share is now, EWMA) and STRETCH (how far the price sits from its own six-month mean in usual spreads, Ornstein-Uhlenbeck; * when it has been trending rather than pulled back), and VS MKT 1M / 1Y (lead over the market in percentage points); COLS has Risk and Vs market presets. The chart's KALMAN line is a smooth trend with less lag than a moving average; VS MKT draws the S&amp;P 500 (or the home market) starting at the share's price at the left edge, so above the line means ahead of the market since then. VS lists every share against the market; CORR shows correlations now, a year ago and usually; MIX suggests mixes. Suggestions from past prices, not advice; prices only, no dividends.</p>
    <p><b>Markets (MKT) and sectors (SECT).</b> Pick a market and a period from a day to five years. MKT lists every company in the index with its weight, change and the percentage points it added to or took off the index, and what pushed the market up or pulled it down most, as bars that build up to the index's move (by company or by sector) or as a list; click a sector to narrow the list. SECT adds up each sector: its move, what its companies are worth and gained or lost, risers and fallers, best and worst; click a sector for its companies, with private companies in the same line of business underneath. The bottom grid compares sectors across markets. Also: MKT on the chart studio, or right-click an index. Index makers don't publish full weights for free, so the biggest companies' weights come from index funds and the rest are estimated from company size. Private companies' prices are Yahoo's estimates from private share sales and funding rounds: about a hundred companies, mostly in the US, none in New Zealand.</p>
    <p><b>My shares (MINE).</b> Copy your holdings table from a spreadsheet, headings included, and paste it in. Shares with a ticker and units are priced live in NZ dollars; funds and cash keep the value pasted. Each gain is split into the market's part (the index's move times how closely the share follows it), the sector's, the company's own, and the exchange rate. Click a share for its own split, double-click for its chart. MIX marks a company, sector, currency or platform over your limit. HIDE AMOUNTS leaves only percentages. Past periods assume you held today's units throughout, and leave out dividends. Holdings are kept only in this PC's database; EDIT can delete them.</p>
    <p><b>Ten years in detail (DEEP).</b> The accounts of every company you follow come in by themselves: 15 years or so from the SEC for companies that file there, or from a file in data\\history made from a company's annual reports, with Yahoo's four years filling any gap. DOWNLOAD 10 YEARS fetches the annual reports themselves (put a contact email in F9 first: the SEC asks for one), and READ has the model on this PC go through each and compare it with the year before. That is slow, some minutes a report, and can be stopped and carried on later. New annual reports are looked for by themselves, daily once a year has ended: the new year is added beside the old ones, which are never changed or dropped. What the app adds to a company with a file of its own is kept apart, in data\\history\\added, with a copy from before each change. Each company you follow also brings in its rivals and the leaders of its industry, shown beside it on its page and in DEEP ALL. The file data\\related.json says which; a company it leaves out gets the two largest and the three nearest in size in its industry, once that market has been downloaded (MKT). New Zealand and Australian ones with only a few years also have years added from their older annual reports.</p>
    <p><b>One share looked into (WHY, PEERS, INS, MOVE).</b> WHY splits a move into the market's part (the index's move times how strongly the share followed it over a year), its sector's part and its own, and lists what happened around then; things near a move are not proof they caused it. PEERS puts a company beside the ones in its industry nearest in size. INS shows insiders' trades and analysts' changes; Yahoo has these mainly for US shares. MOVE reads US option prices: how far the market thinks a share could go, never which way.</p>
    <p><b>Health (HEALTH), rotation (ROT) and ideas (FIND).</b> HEALTH calls a move broad when at least 6 in 10 companies went the same way and the average company made most of it, and narrow when fewer than half did. ROT places each sector by how it did against its market over a longer stretch (left to right) and lately (down to up). FIND reads conditions separated by commas: a market, a sector, <code>yield &gt; 5</code>, <code>fpe &lt; 15</code>, <code>1Y &gt; 20</code>, <code>above 200d</code>, <code>buy</code>, <code>sort yield</code>; press WORDS for all of them.</p>
    <p><b>Short selling (SHORT).</b> How much of each US or Australian share has been borrowed and sold by people betting on a lower price: the most, what is rising and falling, and your own shares, each with its past. Australia's figures come from ASIC, the companies regulator, for every trading day about four working days later. The US exchanges count every two weeks, and the app reads their figures from Yahoo, which gives only the newest: the past builds up here. DAYS TO COVER is how long the short sellers would need to buy everything back at the share's usual trading. The figure also stands beside the share's price on the chart studio, and the ALERT page can tell you when short sellers pile in. New Zealand publishes nothing like it.</p>
    <p><b>Highlights (TODAY).</b> Everything the app knows, cut down to the few things most worth a look: ten at first, the most important on top, with a button for any more, and fewer when little is going on. Price levels you set, your own shares, and moves at least three times a share's usual day come first; then a company's unusually big month (up or down), highs and lows of the year, falls to 20% below the high, rate decisions, results, the Fed's meeting notes and closed markets in the next days, annual reports the app has just read, holdings over your limits, days when funds have to trade, and what is far out of the ordinary in the economy, the futures or the crowd's mood. Many of one kind become one point. The button opens the page with the detail. A tick puts a point away from the next day on, until there is something new about it or a month has passed.</p>
    <p><b>The crowd (CROWD).</b> A dozen measures of what other people are buying, borrowing, paying for protection and betting against, each placed in its own past from worried to eager. Pick one for its history, what it means, and what US shares did after it had been that far out. They are not added up to one score, because they often disagree, and a crowd can stay at one end for months. Borrowed money and the extra interest companies pay come from FRED and need its free key (Settings). Puts for each call and US short selling have no free history, so the app keeps its own: they need some months before they can be compared.</p>
    <p><b>Who's buying (WHO).</b> The US futures regulator (CFTC) publishes what each kind of trader holds: pension and other big funds, hedge funds, banks, and those too small to report. The figure is bets on a rise less bets on a fall, as a share of the contracts usually open (the middle of the last 13 weeks, as twice as many can be open while old contracts are swapped for new ones). The dot shows where that is in the group's own past three years. Pick a cell for its history beside the price, and for what the price did after such times before. It covers 17 big markets, not single shares, and nothing on the New Zealand exchange. Since December 2026 it comes out twice a week, two days after the count.</p>
    <p><b>Rebalancing (REBAL).</b> Index funds have to trade on the day their index changes, and funds with a fixed mix of shares and bonds have to sell what has run ahead by the end of a month. The page has the next twelve months' dates, which way balanced funds lean this month, and what happened at every month end since 2002. The calendar shows the same dates (REBALANCING switches them off).</p>
    <p><b>What happened next (AFTER).</b> Pick a kind of event and see what the share typically did over the next week, month, 3 months, 6 months and year, against its market (S&amp;P 500 for US shares, NZX 50 for NZ, ASX 200 for Australia). Events: US Congress members' buys and sells (from the day they were reported, and from the member's own trade date, broken down by member, party, chamber, size); company results that beat or missed; US company announcements by type (SEC 8-K: results, bosses changing, takeovers, major agreements, restatements...); chart signals (RSI, moving-average crosses, 52-week highs and lows); and news stories by kind. Every figure shows how many cases it rests on; under 30, or when the result could easily be chance, it is faded and says so. Prices for every share involved download in the background (daily only). US announcements come from the SEC; set <code>sec_contact</code> in Settings to an email the SEC can reach if it refuses (it asks programs to name a contact), or <code>sec</code> to <code>off</code>. Past patterns, not predictions.</p>
    <p><b>Economy (F12).</b> New Zealand, the US, Australia, the euro area, the UK, Japan, China and Canada, in four views. <b>BRIEF</b> starts with the picture in a few lines, then what you might have missed: rate moves, inflation crossing or leaving its target, jobs turning, figures at a multi-year high or low, markets that moved far more than usual in a month, and releases that missed their forecast. These are written by fixed rules from the published figures, not by an AI model; NEW marks what appeared in the last day. Below are the key figures. <b>FIGURES</b> has every figure as a tile, with a five-year graph, where it sits in its ten-year range, and the IMF outlook. <b>COMPARE</b> puts the eight economies side by side; striped figures are out of date. <b>BANKS</b> shows the central banks: each rate, whether it is being raised, cut or held, what is left after inflation, the next decision (New Zealand dates), how many banks raised and cut each month, and the rates of every other bank Worldmodel follows. Rates are monthly; a decision made since is added when the calendar has its result, and marked as not in yet when it does not. Click any figure for its whole history (2Y to MAX); right-click another, or use SECOND LINE, to draw two together. Dashed lines mark the central bank's inflation target. Below the chart: recent releases against forecast with how the currency and share index moved that day, and what's coming up, with what Worldmodel expects and how far off it usually is. Figures come from Worldmodel when it is running (Settings, <code>Worldmodel address</code>), and from FRED where that is newer or Worldmodel has none, which needs a free API key (Settings, <code>FRED API key</code>). All are saved in the data folder. To use a different FRED series for a tile, set <code>econ_series</code> in Settings, e.g. <code>nz_cpi=CPALTT01NZQ659N</code>.</p>
    <p><b>Events and news on charts.</b> EVENTS marks results (R, square), dividends (D), splits (S), annual and quarterly reports (AR, Q) above the bars, and the big releases and rate decisions for the share's own market (OCR, FED, CPI, GDP, JOBS) below them. NEWS marks Newsdesk stories (N; bigger for market-moving news). Point at a bar to read what happened. The strip under the price lists what is coming up.</p>
    <p><b>News.</b> From Newsdesk on this PC. The NEWS pane under the chart lists stories about your watchlist companies, Newsdesk's markets and finance stories, and the share on screen; F11 shows all three side by side. Click a headline to open the story in Newsdesk, a ticker to chart it. ★ marks market-moving stories; the number is how many outlets covered it.</p>
    <p><b>Ticker.</b> Your watchlist companies with share market indexes mixed in. An index with a green dot is trading now and comes round every few companies; one with a grey dot is shut and shows its last close. US index futures stand in while New York is shut. In the news ticker each company's story carries its latest price and the day's move; click the company for its chart, or the headline for the story. When you minimise MarketMonitor the ticker stays along the top of the screen: click a price to come back to its chart, MM to come back where you were, or ✕ to hide it until the next time you minimise. It can also stay up all the time, with MarketMonitor open. It steps aside for full-screen video. Right-click the ticker to change any of this, here or at the top of the screen (on a price in this window, pick Ticker settings), or use Settings (TICKER). If you use the separate Window Dock app, turn on Let Window Dock place it: the ticker is then an ordinary window that stays open and that Window Dock moves, sizes and hides.</p>
    <p><b>Tray and pinned panel.</b> Closing the window keeps MarketMonitor in the tray (change in Settings). Pin charts with F6, open the panel with F7. The panel docks to the right of the screen and stays on top. Drag the line between its boxes to size them; SIZES on the panel picks which box shrinks first when space is short.</p>
    <p><b>Window Dock.</b> The separate bar at the side of the screen can show today's change for up to 6 shares or markets, each with a graph of its last 5 trading days (the same as its 5D chart). Right-click any of them here and choose Show on Window Dock; Settings (F9) has the list, its order and a switch for all of it. The card beside MarketMonitor's button has all in one: your list's biggest moves, the nearest price levels, what's next, and markets that aren't on the bar. Settings has switches for four longer views as well. DOCK shows a preview of all of it.</p>
    <p><b>Alerts.</b> A notification when a watchlist share moves 3% in a day, once a day for each share (or again at 6%, 9%… if you choose), and when a price level you set is reached: right-click a share. These two also put a red dot on MarketMonitor's button in Window Dock until you next open this window. One that stops trading is told once: it is marked STOPPED when Yahoo no longer has it, NO TRADES after two weeks without one, and right-clicking it looks for its new ticker. The ALERT page (ALERTS) sets how each kind tells you: a Windows pop-up, a note in the app without a pop-up, just a line on the list, or not at all. It also picks the watchlists that count, quiet hours, and what each kind needs to go off. Economic results count as a surprise when they miss the forecast by at least the usual amount for that figure. A market is stressed when the regime box gives that a 60% chance or more, and stays so until it falls below 30%. A price outside its forecast range has moved further this week than the forecast saved before Monday allowed for by now. <code>ALERT NVDA 8%</code> gives a share its own step and <code>MUTE NVDA</code> silences it (price levels set for it still go off); both are on the right-click menu or the ALERT page. Alerts that come while paused or in quiet hours are summed up in one afterwards. Pause from the ALERT page or the tray.</p>
  </div></section></div>`;
}

// ── Command line ───────────────────────────────────────────────────────────

function setupCommandLine() {
  const input = $<HTMLInputElement>("#cmd");
  const hint = $<HTMLElement>(".cmd .hint");
  let found: Found[] = [];
  let sel = -1;
  let timer = 0;
  const closeHint = () => { hint.hidden = true; found = []; sel = -1; };
  const drawHint = () => {
    hint.hidden = !found.length;
    hint.innerHTML = found.map((f, i) => `<div class="${i === sel ? "on" : ""}" data-i="${i}"><b>${esc(f.symbol)}</b><span>${esc(f.name)}</span><span class="muted">${esc(f.exchange)} · ${esc(f.kind)}</span></div>`).join("");
    hint.querySelectorAll<HTMLElement>("div").forEach((d) => (d.onmousedown = (e) => { e.preventDefault(); pick(found[Number(d.dataset.i)]); }));
  };
  const pick = (f: Found) => {
    const v = input.value.trim().toUpperCase();
    closeHint();
    if (/^ADD\b/.test(v)) run(`ADD ${f.symbol}`);
    else openSymbol(f.symbol);
    input.value = "";
  };
  input.addEventListener("input", () => {
    clearTimeout(timer);
    const v = input.value.trim();
    const q = /^(\?|SEARCH)\s+(.+)/i.exec(v)?.[2];
    if (!q || q.length < 2) { closeHint(); return; }
    timer = window.setTimeout(async () => {
      try { found = await api.search(q); sel = -1; drawHint(); } catch { closeHint(); }
    }, 300);
  });
  input.addEventListener("blur", () => setTimeout(closeHint, 150));
  input.addEventListener("keydown", (e) => {
    if (e.key === "ArrowDown" && found.length) { sel = Math.min(found.length - 1, sel + 1); drawHint(); e.preventDefault(); }
    else if (e.key === "ArrowUp" && found.length) { sel = Math.max(0, sel - 1); drawHint(); e.preventDefault(); }
    else if (e.key === "ArrowUp" && S.history.length) { S.histPos = Math.max(0, (S.histPos < 0 ? S.history.length : S.histPos) - 1); input.value = S.history[S.histPos]; e.preventDefault(); }
    else if (e.key === "ArrowDown" && S.histPos >= 0) { S.histPos = Math.min(S.history.length, S.histPos + 1); input.value = S.history[S.histPos] ?? ""; e.preventDefault(); }
    else if (e.key === "Enter") {
      e.preventDefault();
      if (sel >= 0 && found[sel]) { pick(found[sel]); return; }
      const v = input.value.trim();
      if (!v) return;
      S.history.push(v);
      S.histPos = -1;
      input.value = "";
      closeHint();
      run(v);
    } else if (e.key === "Escape") { input.value = ""; closeHint(); input.blur(); }
  });
}

const OVERLAY_WORDS: Record<string, keyof Overlays> = { MA20: "sma20", MA50: "sma50", MA200: "sma200", KALMAN: "kal", KAL: "kal", VSM: "mkt", BOLL: "bb", BB: "bb", RSI: "rsi", MACD: "macd", VOL: "vol", LOG: "log", SR: "sr", "S/R": "sr", TREND: "trend", SIGNALS: "sig", EVENTS: "ev", EV: "ev", MARKS: "news" };

async function run(raw: string) {
  const [w0, ...rest] = raw.trim().split(/\s+/);
  const word = w0.toUpperCase();
  const arg = rest.join(" ");
  const U = arg.toUpperCase();
  try {
    switch (word) {
      case "HELP": case "H": return show("help");
      case "WALL": case "GRAPHS": return show("wall");
      case "SCAN": case "SCANNER": return show("scan");
      case "SET": case "SETTINGS": case "TICKER": return show("settings");
      case "DOCK": case "WINDOWDOCK": return show("dock");
      case "SOURCES": case "SOURCE": case "STATUS": case "LOG": case "LOGS": return show("upkeep");
      case "UPDATE": case "UPDATES": case "VERSION": return showUpdates();
      case "BACKUP": case "BACKUPS": case "RESTORE": return showBackups();
      case "MENU": case "SCREENS": return openScreens();
      case "WORK": case "HOME": return show("work");
      case "NEWS": case "N": return show("news");
      case "SHORT": case "SHORTS": case "ASIC": shortFor(arg, (s) => resolveSymbol(s, fixedSymbols())); return show("short");
      case "REBAL": case "REBALANCE": case "REBALANCING": return show("rebal");
      case "WHO": case "COT": case "CFTC": case "POSITIONS": whoOn(arg); return show("who");
      case "CROWD": case "MOOD": case "SENTIMENT": crowdOn(arg); return show("crowd");
      case "TODAY": case "HIGHLIGHTS": case "HIGHLIGHT": case "REVIEW": return show("today");
      case "ANN": case "ANNOUNCEMENTS": case "ANNOUNCED": announcedFor(arg, (s) => resolveSymbol(s, fixedSymbols())); return show("ann");
      case "CONG": case "CONGRESS": case "POL": congArg = arg.trim(); return show("cong");
      case "MKT": case "MARKET": case "MARKETS": case "MEMBERS": return U.trim() ? openMarket(arg.trim()) : show("mkt");
      case "SECT": case "SECTOR": case "SECTORS": case "PRIVATE": return U.trim() ? openMarket(arg.trim(), "sect") : show("sect");
      case "FORECAST": case "FCAST":
        if (S.view !== "work") show("work");
        if (U.trim() === "WEEKLY" || U.trim() === "NEW") { F.mode = U.trim() === "NEW" ? "new" : "weekly"; return toggleForecast(true); }
        return toggleForecast();
      case "ACCURACY": case "RECORD": setScope(U.trim() ? resolveSymbol(arg.trim(), fixedSymbols()) : "watch"); return show("acc");
      case "HEAT": case "HEATMAP": case "TREEMAP": return U.trim() ? openMarket(arg.trim(), "heat") : show("heat");
      case "CONTRIB": case "WATERFALL": M.push = "company"; saveMarket(); return U.trim() ? openMarket(arg.trim()) : show("mkt");
      case "VALUE": case "VALUEMAP": return U.trim() ? openMarket(arg.trim(), "value") : show("value");
      case "RACE": case "RANKING": return U.trim() ? openMarket(arg.trim(), "race") : show("race");
      case "DAYS": case "YEARS": case "SEASONS": return openDig(arg, "days");
      case "MAP": case "WORLD": ecoView = "map"; return show("eco");
      case "SWARM": case "BEESWARM": M.swarm = true; saveMarket(); return U.trim() ? openMarket(arg.trim(), "sect") : show("sect");
      case "HEALTH": case "BREADTH": return U.trim() ? openMarket(arg.trim(), "health") : show("health");
      case "ROT": case "ROTATION": return U.trim() ? openMarket(arg.trim(), "rot") : show("rot");
      case "FIND": case "IDEAS": case "SCREEN": askFinder(arg); return show("find");
      case "WHY": {
        // "WHY NVDA 1M" also picks the period.
        const [sym, per] = [rest[0] ?? "", (rest[1] ?? "").toUpperCase()];
        if (PERIODS.includes(per)) { D.period = per; localStorage.setItem("mm.dig.period", per); }
        return openDig(PERIODS.includes(per) ? sym : arg, "why");
      }
      case "DEEP": case "ACCOUNTS": case "HISTORY":
        if (U.trim() === "ALL") { deepSymbol(""); return show("deep"); }
        return openDeep(arg);
      case "PEERS": case "PEER": case "RIVALS": return openDig(arg, "peers");
      case "INS": case "INSIDERS": case "INSIDER": case "ANALYSTS": return openDig(arg, "people");
      case "MOVE": case "OPT": case "OPTIONS": return openDig(arg, "move");
      case "MINE": case "HOLDINGS": case "PORTFOLIO": P.view = "period"; return show("mine");
      case "RETURNS": case "TRADES": P.view = "bought"; return show("mine");
      case "ALERT": case "ALERTS": {
        if (!arg) return show("alerts");
        if (/\d/.test(rest.slice(1).join(""))) { const said = await api.addAlert(arg); show("alerts"); return setStatus(said); }
        startAlert(`${U} > `);
        return show("alerts");
      }
      case "MUTE": case "UNMUTE":
        if (!arg) return show("alerts");
        return ownAlert(arg, word === "MUTE" ? 0 : null);
      case "AFTER": case "NEXT": case "STATS": return show("after");
      case "CORR": case "RISK": riskTab = "corr"; return show("risk");
      case "MIX": case "MIXES": case "BL": riskTab = "mix"; return show("risk");
      case "VS": case "VSMKT": case "RELATIVE": riskTab = "vs"; return show("risk");
      case "G2": {
        return arg.trim() ? openSecond(arg.trim()) : toggleG2();
      }
      case "BLOCKS": case "LAYOUT": {
        if (S.view !== "work") show("work");
        const b = document.querySelector<HTMLElement>("#st-blocks");
        if (b) b.click();
        return;
      }
      case "REGIME": case "REGIMES": if (S.view !== "work") show("work"); return loadRegimes();
      case "DES": case "CO": case "COMPANY": return openCompany(U.trim() || S.symbol);
      case "ECON": case "ECONOMY": case "ECO": {
        // "ECON US", "ECON BANKS" or "ECON US FIGURES".
        const words = U.split(/\s+/).filter(Boolean);
        ecoView = ECO_VIEWS.find((v) => words.includes(v.toUpperCase()));
        const c = words.find((w) => w !== ecoView?.toUpperCase()) ?? "";
        ecoCountry = ({ USA: "US", AUS: "AU", NZL: "NZ", UK: "GB", GBR: "GB", EZ: "EU", EUR: "EU", EUROPE: "EU", JPN: "JP", CHN: "CN", CAN: "CA" } as Record<string, string>)[c] ?? c;
        return show("eco");
      }
      case "CAL": case "CALENDAR": {
        if (S.view === "cal" && !arg) return;
        // CAL, CAL 2027-03, CAL MAR
        const m = /^(\d{4})-(\d{1,2})$/.exec(arg) ?? null;
        const names = ["JAN", "FEB", "MAR", "APR", "MAY", "JUN", "JUL", "AUG", "SEP", "OCT", "NOV", "DEC"];
        const mi = names.indexOf(U.slice(0, 3));
        S.view = "cal";
        document.querySelectorAll<HTMLButtonElement>(".fkeys button").forEach((b, i) => b.classList.toggle("on", i === 9));
        studio?.destroy();
        studio = null;
        const now = new Date();
        const ym: [number, number] | undefined = m ? [Number(m[1]), Number(m[2])] : mi >= 0 ? [mi + 1 < now.getMonth() + 1 ? now.getFullYear() + 1 : now.getFullYear(), mi + 1] : undefined;
        return renderCalendar(blankPage(), { openSymbol, setStatus, openFunds: () => show("rebal") }, ym);
      }
      case "REFRESH": case "R": return refreshAll(true);
      case "PANEL": return api.togglePinned();
      case "QUIT": case "EXIT": return api.quit();
      case "ADD": {
        if (!arg) return addDialog();
        const n = await api.addItems(S.list, arg);
        await loadLists();
        await loadSparks();
        if (S.view === "work") renderWatchlist();
        return setStatus(`Added ${n} to ${current()?.name}. Prices and history download in the background.`);
      }
      case "RM": case "DEL": case "REMOVE": {
        const w = current();
        const it = w?.items.find((i) => i.symbol === U || i.label.toUpperCase() === U);
        if (!it) return setStatus(`${U} is not in ${w?.name}`);
        await api.removeItem(it.id);
        await loadLists();
        if (S.view === "work") renderWatchlist();
        return setStatus(`Removed ${U}`);
      }
      case "WL": {
        if (!arg) return setStatus(`Watchlists: ${S.lists.map((l) => l.name).join(", ")}`);
        let l = S.lists.find((x) => x.name.toUpperCase() === U);
        if (!l) { const id = await api.createWatchlist(arg); await loadLists(); l = S.lists.find((x) => x.id === id); }
        S.list = l!.id;
        localStorage.setItem("mm.list", String(S.list));
        await loadSparks();
        if (S.view !== "work") show("work"); else { renderWatchlist(); renderMovers(); }
        return;
      }
      case "PIN": {
        if (!arg) return pinCurrent();
        const [sym, r] = U.split(/\s+/);
        await api.addPin("chart", sym, r && RANGES.includes(r as never) ? r : "1D");
        return toast(`Pinned ${sym}`);
      }
      case "UNPIN": {
        const p = S.pins.find((x) => x.symbol === (U || S.symbol));
        if (p) { await api.removePin(p.id); S.pins = await api.pins(); }
        return setStatus(p ? `Unpinned ${p.symbol}` : "Not pinned");
      }
      case "SEARCH": case "?": return await search(arg);
      case "NZD": case "NZ$": return toggleNzd();
    }
    if (OVERLAY_WORDS[word] && studio) {
      const k = OVERLAY_WORDS[word];
      studio.ov[k] = !studio.ov[k];
      localStorage.setItem("mm.ov", JSON.stringify(studio.ov));
      studio.render(true);
      document.querySelectorAll<HTMLButtonElement>(".ov").forEach((b) => b.classList.toggle("on", studio!.ov[b.dataset.o as keyof Overlays]));
      return;
    }
    if (RANGES.includes(word as never)) { if (S.view !== "work") show("work"); return setRange(word); }
    // Otherwise a symbol, maybe with a range: "NVDA 5Y".
    if (rest.length && RANGES.includes(U as never)) { S.range = U; localStorage.setItem("mm.range", U); }
    openSymbol(word);
  } catch (e) {
    setStatus(`${word}: ${e}`);
  }
}

async function refreshAll(now: boolean) {
  if (now) await api.refreshNow();
  setStatus("Fetching prices…");
  await loadQuotes();
  onQuotes();
}

function addDialog() {
  const w = current();
  if (!w) return;
  const m = document.createElement("div");
  m.className = "modal";
  m.innerHTML = `<div><header style="display:flex;padding:4px 8px;background:var(--head);border-bottom:1px solid var(--line)"><b>Add to ${esc(w.name)}</b></header>
    <div style="padding:8px"><div class="muted" style="margin-bottom:6px">Paste tickers, one per line or separated by commas. Yahoo symbols work best (FPH.NZ, BHP.AX, 2330.TW, NVDA). Formats like NZE:FPH or TPE:2330 are converted. Use <code>Name (private)</code> for unlisted companies.</div>
    <textarea spellcheck="false" placeholder="NVDA&#10;FPH.NZ&#10;2330.TW"></textarea></div>
    <div class="foot"><button class="tool" data-x>Cancel</button><button class="tool on" data-ok>Add</button></div></div>`;
  document.body.appendChild(m);
  const ta = m.querySelector("textarea")!;
  ta.focus();
  m.querySelector<HTMLElement>("[data-x]")!.onclick = () => m.remove();
  m.onclick = (e) => { if (e.target === m) m.remove(); };
  m.querySelector<HTMLElement>("[data-ok]")!.onclick = async () => {
    // People sometimes type the command here too: "ADD NVDA" means NVDA.
    const text = ta.value.split(/\r?\n/).map((l) => l.replace(/^\s*ADD\s+/i, "")).join("\n");
    const n = await api.addItems(w.id, text);
    m.remove();
    await loadLists();
    await loadSparks();
    if (S.view === "work") { renderWatchlist(); renderMovers(); }
    setStatus(`Added ${n} to ${w.name}. Prices and history download in the background.`);
  };
}

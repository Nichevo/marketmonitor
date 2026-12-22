// The MAP view of the Economy page: the world coloured by share markets, inflation, growth, jobs,
// government debt or central bank rates, with every country's figure in a list beside it.

import { api } from "./api";
import { ago, esc } from "./fmt";
import { css, legend, niceTop, shade } from "./heat";
import { PERIODS, PERIOD_WORDS, p1 } from "./markets";
import type { WorldMeasure, WorldPlace, WorldView } from "./types";
import { COUNTRIES_SHAPES, MAP_DOTS, MAP_SIZE } from "./worldmap";

interface Look { label: string; title: string; /** Where one colour ends and the next begins. */ steps: number[]; colors: string[]; show: (v: number) => string; source: string }

/** Light to dark blue: more of something. */
const MORE = ["#e4e9f5", "#c3cee9", "#9baed9", "#7088c5", "#4663ab", "#2a4695", "#162d6e"];
const pick = (n: number) => MORE.slice(0, n);
const mix = (...k: number[]) => k.map((x) => css(shade(x, 1)));
const plain = (v: number) => `${v.toFixed(1)}%`;
const LOOKS: Record<string, Look> = {
  market: { label: "SHARE MARKETS", title: "Share markets", steps: [], colors: [], show: (v) => p1(v), source: "Yahoo" },
  inflation: { label: "INFLATION", title: "Inflation", steps: [1, 2, 3, 5, 10, 20], colors: pick(7), show: plain, source: "IMF" },
  growth: { label: "GROWTH", title: "Economic growth", steps: [-1, 0, 1, 2, 3, 5], colors: mix(-1, -0.45, 0, 0.25, 0.45, 0.7, 1), show: (v) => `${v > 0 ? "+" : ""}${v.toFixed(1)}%`, source: "IMF" },
  jobless: { label: "UNEMPLOYMENT", title: "Unemployment", steps: [3, 4, 5, 7, 10, 15], colors: pick(7), show: plain, source: "IMF" },
  debt: { label: "GOVERNMENT DEBT", title: "Government debt, as a share of the economy", steps: [20, 40, 60, 80, 100, 150], colors: pick(7), show: (v) => `${v.toFixed(0)}%`, source: "IMF" },
  rate: { label: "INTEREST RATE", title: "Central bank rate", steps: [1, 2, 3, 5, 8, 15], colors: pick(7), show: (v) => `${v.toFixed(2)}%`, source: "Worldmodel" },
  // Blue for cuts and orange for rises, as on the BANKS view.
  moved: { label: "RATE CHANGE", title: "Central bank rate against a year ago", steps: [-1, -0.3, -0.01, 0.01, 0.3, 1], colors: ["#1e3a8a", "#7088c5", "#c3cee9", css(shade(0, 1)), ...mix(-0.3, -0.6, -1)], show: (v) => `${v > 0 ? "+" : ""}${v.toFixed(2)}`, source: "Worldmodel" },
};
/** The Economy page's countries by map code. */
const PAGES: Record<string, string> = { NZL: "NZ", USA: "US", AUS: "AU", GBR: "GB", JPN: "JP", CHN: "CN", CAN: "CA", ...Object.fromEntries(["AUT", "BEL", "BGR", "HRV", "CYP", "EST", "FIN", "FRA", "DEU", "GRC", "IRL", "ITA", "LVA", "LTU", "LUX", "NLD", "PRT", "SVK", "SVN", "ESP"].map((c) => [c, "EU"])) };
const NAMES = new Map([...COUNTRIES_SHAPES.map(([c, n]) => [c, n] as [string, string]), ...MAP_DOTS.map(([c, n]) => [c, n] as [string, string])].filter((x) => x[0]));

const W = { key: localStorage.getItem("mm.map.key") ?? "market", period: localStorage.getItem("mm.map.period") ?? "1D" };

/** Prices are fetched again while the map is up. */
let timer = 0;

export interface MapHooks { openSymbol: (symbol: string) => void; openCountry: (code: string) => void }

function key(look: Look): string {
  const edge = (v: number) => String(v).replace("-", "−");
  return `<span class="ht-key wm-key">${look.colors.map((c, i) => { const a = look.steps[i - 1], b = look.steps[i]; return `<span><i style="background:${c}"></i>${a == null ? `under ${edge(b)}` : b == null ? `${edge(a)} or more` : a === -0.01 ? "no change" : `${edge(a === 0.01 ? 0 : a)} to ${edge(b === -0.01 ? 0 : b)}`}</span>`; }).join("")}</span>`;
}

const where = (m: WorldMeasure, period: string) => (m.key === "market" ? PERIOD_WORDS[period] : m.when);

export async function renderWorld(el: HTMLElement, hooks: MapHooks, alive: () => boolean, quiet = false) {
  if (!LOOKS[W.key]) W.key = "market";
  // `wm` marks the box as the map's, so it is not asked for twice.
  if (!quiet) el.innerHTML = `<div class="empty wm">Reading the world's figures… The first time takes a few seconds.</div>`;
  let v: WorldView;
  try { v = await api.worldMap(W.period); } catch (e) { if (alive() && !quiet) el.innerHTML = `<div class="empty">Could not load the map: ${esc(e)}.</div>`; return; }
  if (!alive()) return;
  const at = quiet ? el.querySelector(".wm-list")?.scrollTop ?? 0 : 0;
  draw(el, v, hooks, alive);
  el.querySelector(".wm-list")!.scrollTop = at;
  clearTimeout(timer);
  timer = window.setTimeout(() => { if (alive()) renderWorld(el, hooks, alive, true); }, 5 * 60_000);
}

function draw(el: HTMLElement, v: WorldView, hooks: MapHooks, alive: () => boolean) {
  const m = v.measures.find((x) => x.key === W.key) ?? v.measures[0], look = LOOKS[m.key];
  const top = m.key === "market" ? niceTop(m.places.map((p) => p.value)) : 0;
  const color = (x: number) => (m.key === "market" ? css(shade(x, top)) : look.colors[look.steps.filter((s) => x >= s).length]);
  const by = new Map(m.places.map((p) => [p.code, p]));
  const goes = (p: WorldPlace | undefined, code: string) => (m.key === "market" ? !!p?.symbol : !!PAGES[code]);
  const shape = (code: string, body: (attrs: string) => string) => { const p = by.get(code); return body(`data-c="${esc(code)}" class="${p ? "" : "none"} ${goes(p, code) ? "go" : ""}"${p ? ` style="fill:${color(p.value)}"` : ""}`); };
  const rows = m.places.filter((p) => NAMES.has(p.code)).sort((a, b) => b.value - a.value);
  const problem = m.key === "market" && v.error ? `<span class="err">⚠ ${esc(v.error.slice(0, 90))}${v.quotes_at ? `; prices from ${ago(v.quotes_at)}` : ""}</span>` : "";
  const missing = look.source === "IMF" ? "Not downloaded yet: these come from the IMF (imf.org), checked weekly." : look.source === "Worldmodel" ? "No rates saved yet. They come from Worldmodel when it is running." : "No prices yet.";
  el.innerHTML = `<div class="wm">
    <div class="wm-bar">${v.measures.map((x) => `<button class="tool wm-k ${x === m ? "on" : ""}" data-k="${x.key}">${LOOKS[x.key].label}</button>`).join("")}${m.key === "market" ? `<span class="sep"></span>${PERIODS.map((p) => `<button class="tool wm-p ${p === v.period ? "on" : ""}" data-p="${p}">${p}</button>`).join("")}` : ""}</div>
    <div class="wm-main"><div class="wm-map"><div class="wm-head"><b>${esc(look.title)}</b> <span class="muted">${esc(where(m, v.period))}</span> ${problem}</div>
      <svg viewBox="0 0 ${MAP_SIZE[0]} ${MAP_SIZE[1]}" role="img" aria-label="World map: ${esc(look.title)}">
        ${COUNTRIES_SHAPES.map(([c, , d]) => shape(c, (a) => `<path ${a} d="${d}"/>`)).join("")}${MAP_DOTS.map(([c, , x, y]) => shape(c, (a) => `<circle ${a} cx="${x}" cy="${y}" r="3.5"/>`)).join("")}</svg><div class="hl-tip"></div>
      <div class="wm-foot">${m.places.length ? (m.key === "market" ? legend(top, "Countries") : key(look)) : `<span class="muted">${missing}</span>`}<span class="ht-key"><i class="wm-none"></i>&nbsp;no figure</span><span class="sp"></span><span class="muted">${m.key === "market" ? "Each country's main share index, in its own currency. Click one for its chart." : "Click New Zealand, Australia, the US, the UK, Japan, China, Canada or the euro area for its page."} Borders: Natural Earth, simplified.</span></div></div>
    <div class="wm-list"><table class="t"><thead><tr><th></th><th>COUNTRY</th><th class="num">${m.key === "moved" ? "POINTS" : m.key === "market" ? "CHANGE" : "LATEST"}</th><th></th></tr></thead><tbody>
      ${rows.map((p, i) => `<tr data-c="${esc(p.code)}" class="${goes(p, p.code) ? "click" : ""}"><td class="num muted">${i + 1}</td><td>${esc(NAMES.get(p.code)!)}</td><td class="num"><i class="wm-chip" style="background:${color(p.value)}"></i>${look.show(p.value)}</td><td class="name">${esc(p.note ?? "")}</td></tr>`).join("")}</tbody></table></div></div></div>`;
  const map = el.querySelector<HTMLElement>(".wm-map")!, tip = el.querySelector<HTMLElement>(".hl-tip")!;
  const code = (e: Event) => (e.target as Element).closest<HTMLElement>("[data-c]")?.dataset.c;
  const light = (c: string | undefined) => el.querySelectorAll<HTMLElement>("[data-c]").forEach((x) => x.classList.toggle("lit", !!c && x.dataset.c === c));
  const go = (e: Event) => {
    const c = code(e), p = by.get(c ?? "");
    if (!c || !goes(p, c)) return;
    if (m.key === "market") hooks.openSymbol(p!.symbol!); else hooks.openCountry(PAGES[c]);
  };
  map.onmousemove = (e) => {
    const c = code(e);
    light(c);
    tip.style.display = c == null ? "none" : "block";
    if (c == null) return;
    const p = by.get(c), i = rows.findIndex((r) => r.code === c);
    const name = NAMES.get(c) ?? COUNTRIES_SHAPES.find((s) => s[2] === (e.target as Element).getAttribute("d"))?.[1] ?? "";
    tip.innerHTML = `<b>${esc(name)}</b> ${p ? look.show(p.value) : `<span class="muted">no figure</span>`}${p ? `<div class="muted">${p.note ? `${esc(p.note)} · ` : ""}${i + 1} of ${rows.length}</div>` : ""}`;
    const b = map.getBoundingClientRect(), x = e.clientX - b.left, y = e.clientY - b.top;
    tip.style.left = `${x + 14 + tip.offsetWidth > b.width ? x - 10 - tip.offsetWidth : x + 14}px`;
    tip.style.top = `${y + 50 > b.height ? y - 40 : y + 16}px`;
  };
  map.onmouseleave = () => { tip.style.display = "none"; light(undefined); };
  map.onclick = go;
  const list = el.querySelector<HTMLElement>(".wm-list")!;
  list.onmousemove = (e) => light(code(e));
  list.onmouseleave = () => light(undefined);
  list.onclick = go;
  el.querySelectorAll<HTMLButtonElement>(".wm-k").forEach((b) => (b.onclick = () => { W.key = b.dataset.k!; localStorage.setItem("mm.map.key", W.key); draw(el, v, hooks, alive); }));
  el.querySelectorAll<HTMLButtonElement>(".wm-p").forEach((b) => (b.onclick = () => { W.period = b.dataset.p!; localStorage.setItem("mm.map.period", W.period); renderWorld(el, hooks, alive); }));
}

// G2: a second chart under the chart studio (G1), with its own symbol, range and lines. Turned
// on with the G2 button on G1, the command G2, or "Chart in G2" on the right-click menu.

import { api } from "./api";
import { DEFAULT_OVERLAYS, Studio, type Overlays, type Style } from "./chart";
import { esc, pct } from "./fmt";

const KEY = "mm.g2";
type G2 = { on: boolean; symbol: string; range: string; nzd?: boolean };
const RANGES = ["1M", "3M", "6M", "YTD", "1Y", "5Y", "10Y", "MAX"];
const OVS: [keyof Overlays, string][] = [["sma50", "MA50"], ["sma200", "MA200"], ["kal", "KAL"], ["mkt", "VS MKT"], ["vol", "VOL"], ["rsi", "RSI"], ["log", "LOG"]];

export function g2State(): G2 {
  try { return { on: false, symbol: "^GSPC", range: "1Y", ...JSON.parse(localStorage.getItem(KEY) ?? "{}") }; } catch { return { on: false, symbol: "^GSPC", range: "1Y" }; }
}
export function setG2(p: Partial<G2>) {
  localStorage.setItem(KEY, JSON.stringify({ ...g2State(), ...p }));
}

export function g2Pane(): string {
  const g = g2State();
  return `<section class="pane grow" id="p-g2">
    <header><span class="code">G2</span><span class="title">CHART 2</span>
      <input class="g2-sym" value="${esc(g.symbol)}" spellcheck="false" title="Type a symbol and press Enter">
      <button class="g2-g1" title="Show G1's symbol here">◂ G1</button>
      <span class="g2-head muted"></span><span class="sp"></span>
      ${RANGES.map((r) => `<button class="g2-rg ${r === g.range ? "on" : ""}" data-r="${r}">${r}</button>`).join("")}
      <span class="sep"></span>
      <button class="g2-nzd" title="In NZ dollars, each bar at the exchange rate of its own time">NZ$</button>
      ${OVS.map(([k, l]) => `<button class="g2-ov" data-o="${k}">${l}</button>`).join("")}
      <button class="g2-x" title="Close G2 (G1 takes the space back)">✕</button></header>
    <div class="chart-wrap"><div class="g2-el chart-el"></div><div class="g2-legend legend"></div><div class="g2-hint drawing-hint" style="display:none"></div></div>
  </section>`;
}

let studio: Studio | null = null;
let seq = 0;

/** Starts G2 in its pane (after the workspace is drawn). */
export function mountG2(hooks: { g1Symbol: () => string; setStatus: (m: string) => void; close: () => void; style: () => Style }) {
  const pane = document.querySelector<HTMLElement>("#p-g2");
  studio?.destroy();
  studio = null;
  if (!pane) return;
  studio = new Studio(pane.querySelector(".g2-el")!, pane.querySelector(".g2-legend")!, pane.querySelector(".g2-hint")!);
  studio.ov = { ...DEFAULT_OVERLAYS, ev: false, news: false, cong: false, sig: false, sr: false, trend: false, rsi: false, sma20: false, ...JSON.parse(localStorage.getItem("mm.ov2") ?? "{}") };
  studio.style = hooks.style();
  const sync = () => {
    const g = g2State();
    pane.querySelectorAll<HTMLButtonElement>(".g2-rg").forEach((b) => b.classList.toggle("on", b.dataset.r === g.range));
    pane.querySelector(".g2-nzd")!.classList.toggle("on", !!g.nzd);
    pane.querySelectorAll<HTMLButtonElement>(".g2-ov").forEach((b) => b.classList.toggle("on", !!studio?.ov[b.dataset.o as keyof Overlays]));
  };
  const load = async () => {
    const g = g2State();
    const my = ++seq;
    const head = pane.querySelector<HTMLElement>(".g2-head")!;
    head.textContent = "loading…";
    try {
      const c = await api.chart(g.symbol, g.range, g.nzd);
      if (my !== seq || !studio) return;
      studio.setData(c, null);
      head.innerHTML = c.bars.length ? `<span class="${(c.change_pct ?? 0) >= 0 ? "up" : "down"}">${pct(c.change_pct)}</span> ${esc(g.range)}${c.abroad ? ` <span title="The share ${pct(c.abroad.own_pct)}, ${esc(c.abroad.currency)} against the NZ dollar ${pct(c.abroad.rate_pct)}">in NZ$</span>` : ""}` : "no prices yet";
    } catch (e) {
      head.textContent = String(e);
    }
  };
  // Dragging past the first bar loads a longer range, as on G1.
  studio.onNeedMore = async () => {
    const order = ["1M", "3M", "6M", "1Y", "5Y", "10Y", "20Y", "MAX"];
    const g = g2State();
    const i = order.indexOf(g.range === "YTD" ? "6M" : g.range);
    if (i < 0 || i === order.length - 1 || !studio) return;
    const r = order[i + 1];
    const c = await api.chart(g.symbol, r, g.nzd).catch(() => null);
    if (!c || !studio) return;
    setG2({ range: r });
    studio.extend(c, null);
    sync();
  };
  const input = pane.querySelector<HTMLInputElement>(".g2-sym")!;
  input.onkeydown = (e) => {
    e.stopPropagation();
    if (e.key === "Enter" && input.value.trim()) { setG2({ symbol: input.value.trim().toUpperCase() }); input.value = g2State().symbol; load(); }
  };
  pane.querySelector<HTMLButtonElement>(".g2-g1")!.onclick = () => { setG2({ symbol: hooks.g1Symbol() }); input.value = g2State().symbol; load(); };
  pane.querySelector<HTMLButtonElement>(".g2-x")!.onclick = () => hooks.close();
  pane.querySelector<HTMLButtonElement>(".g2-nzd")!.onclick = () => { setG2({ nzd: !g2State().nzd }); sync(); load(); };
  pane.querySelectorAll<HTMLButtonElement>(".g2-rg").forEach((b) => (b.onclick = () => { setG2({ range: b.dataset.r! }); sync(); load(); }));
  pane.querySelectorAll<HTMLButtonElement>(".g2-ov").forEach((b) => (b.onclick = () => {
    if (!studio) return;
    const k = b.dataset.o as keyof Overlays;
    studio.ov[k] = !studio.ov[k];
    localStorage.setItem("mm.ov2", JSON.stringify(studio.ov));
    studio.render(true);
    sync();
  }));
  sync();
  load();
}

/** Opens a symbol in G2 (when it is showing). */
export function g2Open(symbol: string) {
  setG2({ symbol, on: true });
  const input = document.querySelector<HTMLInputElement>("#p-g2 .g2-sym");
  if (input) {
    input.value = symbol;
    input.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter" }));
  }
}

export function destroyG2() {
  studio?.destroy();
  studio = null;
}

export function g2Style(s: Style) {
  if (studio) { studio.style = s; studio.render(true); }
}

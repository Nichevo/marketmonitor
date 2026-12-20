// The pinned side panel: a column of small live charts that stays on top at the screen edge.

import { api, on } from "./api";
import { change, esc, miniChart, pct, price, tone } from "./fmt";
import type { Pin, Quote } from "./types";

const RANGES = ["1D", "5D", "1M", "3M", "6M", "1Y"];
let pins: Pin[] = [];
const quotes = new Map<string, Quote>();
let labels: Record<string, string> = {};

export async function startPinned(root: HTMLElement) {
  root.innerHTML = `<div class="pinned">
    <div class="pinned-head"><b style="color:var(--navy)">MM PINNED</b><span class="grow"></span>
      <label class="muted"><input type="checkbox" id="ontop"> on top</label>
      <button class="tool" id="closepanel" title="Close the panel (F7 in the main window opens it again)">✕</button></div>
    <div class="pinned-list"></div>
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
  (await api.quotes()).forEach((q) => quotes.set(q.symbol, q));
  await reload();
  on<Quote[]>("quotes", (qs) => {
    qs.forEach((q) => quotes.set(q.symbol, q));
    draw();
  });
  on("pins-changed", reload);
  on("settings-changed", async () => (onTop.checked = (await api.settings()).pinned_on_top !== "0"));
  setInterval(draw, 60_000);
}

async function reload() {
  pins = await api.pins();
  await draw();
}

let drawing = false;
async function draw() {
  if (drawing) return;
  drawing = true;
  try {
    const list = document.querySelector<HTMLElement>(".pinned-list")!;
    if (!pins.length) {
      list.innerHTML = `<div class="empty">Nothing pinned yet. In the main window press F6 on a chart, or type a symbol below.</div>`;
      return;
    }
    const charts = await Promise.all(pins.map((p) => api.chart(p.symbol, p.range).catch(() => null)));
    list.innerHTML = pins.map((p, i) => {
      const q = quotes.get(p.symbol);
      const c = charts[i];
      const pts: [number, number][] = c ? c.bars.map((b) => [b.t, b.c]) : [];
      const base = p.range === "1D" ? q?.prev_close ?? null : c?.bars[0]?.o ?? null;
      const chg = p.range === "1D" ? change(q) : c?.change_pct ?? null;
      return `<div class="pin" data-id="${p.id}">
        <div class="row"><b>${esc(labels[p.symbol] ?? q?.name ?? p.symbol)}</b><span class="grow">${esc(p.symbol)}</span>
          <b>${price(q?.price)}</b><span class="${tone(chg)}">${pct(chg)}</span>
          <button class="x" data-up title="Move up">▲</button><button class="x" data-rm title="Unpin">✕</button></div>
        ${miniChart(pts, { w: 360, h: 92, base, labels: true })}
        <div class="ranges">${RANGES.map((r) => `<button class="${r === p.range ? "on" : ""}" data-r="${r}">${r}</button>`).join("")}
          <span class="grow"></span><span class="muted" style="font-size:10px">${c?.high != null ? `H ${price(c.high)} L ${price(c.low)}` : ""}</span></div>
      </div>`;
    }).join("");
    list.querySelectorAll<HTMLElement>(".pin").forEach((el) => {
      const id = Number(el.dataset.id);
      const p = pins.find((x) => x.id === id)!;
      el.querySelector<HTMLElement>("[data-rm]")!.onclick = async () => { await api.removePin(id); await reload(); };
      el.querySelector<HTMLElement>("[data-up]")!.onclick = async () => {
        const ids = pins.map((x) => x.id);
        const i = ids.indexOf(id);
        if (i > 0) { [ids[i - 1], ids[i]] = [ids[i], ids[i - 1]]; await api.orderPins(ids); await reload(); }
      };
      el.querySelectorAll<HTMLButtonElement>("[data-r]").forEach((b) => (b.onclick = async () => { await api.addPin("chart", p.symbol, b.dataset.r!); await reload(); }));
    });
  } finally {
    drawing = false;
  }
}

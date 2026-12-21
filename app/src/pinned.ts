// The pinned side panel: a column of small live charts that stays on top at the screen edge.

import { api, on } from "./api";
import { change, esc, miniChart, pct, price, tone } from "./fmt";
import { getFeed } from "./news";
import type { Pin, Quote } from "./types";

const RANGES = ["1D", "5D", "1M", "3M", "6M", "1Y"];
let pins: Pin[] = [];
const quotes = new Map<string, Quote>();
let labels: Record<string, string> = {};

export async function startPinned(root: HTMLElement) {
  root.innerHTML = `<div class="pinned">
    <div class="pinned-head"><b style="color:var(--navy)">MM PINNED</b><span class="grow"></span>
      <button class="tool" id="pm-toggle" title="Show or hide the movers box">MOVERS</button>
      <label class="muted"><input type="checkbox" id="ontop"> on top</label>
      <button class="tool" id="closepanel" title="Close the panel (F7 in the main window opens it again)">✕</button></div>
    <div class="pinned-list"></div>
    <div class="pinned-movers"></div>
    <div class="pinned-news">
      <div class="pinned-head"><b style="color:var(--navy)">NEWS</b><span class="grow"></span>
        <button class="tool pn" data-n="watchlist">WATCHLIST</button><button class="tool pn" data-n="market">MARKETS</button><button class="tool" id="pn-hide" title="Hide or show news">▾</button></div>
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
  document.querySelector<HTMLButtonElement>("#pn-hide")!.onclick = () => {
    localStorage.setItem("mm.pinNewsHidden", localStorage.getItem("mm.pinNewsHidden") === "1" ? "0" : "1");
    drawNews();
  };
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
  setInterval(draw, 60_000);
}

/** The news box at the bottom of the panel: watchlist or markets headlines from Newsdesk. */
async function drawNews(force = false) {
  const box = document.querySelector<HTMLElement>(".pinned-news");
  const list = document.querySelector<HTMLElement>(".pn-list");
  if (!box || !list) return;
  const hidden = localStorage.getItem("mm.pinNewsHidden") === "1";
  const tab = localStorage.getItem("mm.pinNews") === "market" ? "market" : "watchlist";
  box.classList.toggle("hidden", hidden);
  document.querySelector("#pn-hide")!.textContent = hidden ? "▴" : "▾";
  document.querySelectorAll<HTMLButtonElement>(".pn").forEach((b) => b.classList.toggle("on", b.dataset.n === tab));
  if (hidden) return;
  const f = await getFeed("", 3, force);
  if (!f || f.note) {
    list.innerHTML = `<div class="empty">${esc(f?.note ?? "Loading news…")}</div>`;
    return;
  }
  const items = f[tab].slice(0, 30);
  const ago = (t: number) => { const s = Date.now() / 1000 - t; return s < 3600 ? `${Math.max(1, Math.round(s / 60))}m` : s < 86400 ? `${Math.round(s / 3600)}h` : `${Math.round(s / 86400)}d`; };
  list.innerHTML = items.length
    ? items.map((s) => `<div class="nw ${s.market_moving ? "mv" : ""}" data-link="${esc(s.link)}"><span class="ago">${ago(s.at)}</span><span class="hd">${s.market_moving ? `<span class="star">★</span>` : ""}${esc(s.title)}</span>${s.symbols.slice(0, 2).map((x) => `<span class="cc co">${esc(x.replace(/\.(NZ|AX)$/, ""))}</span>`).join("")}</div>`).join("")
    : `<div class="empty">No stories lately.</div>`;
  list.querySelectorAll<HTMLElement>(".nw").forEach((r) => (r.onclick = () => { if (r.dataset.link) api.openStory(r.dataset.link).catch(() => undefined); }));
}

let showMovers = false;
let moverTimer = 0;
/** Movers box: today's biggest risers and fallers across every watchlist. */
function drawMovers() {
  clearTimeout(moverTimer);
  moverTimer = window.setTimeout(async () => {
    const box = document.querySelector<HTMLElement>(".pinned-movers");
    document.querySelector("#pm-toggle")?.classList.toggle("on", showMovers);
    if (!box) return;
    if (!showMovers) { box.innerHTML = ""; return; }
    const lists = await api.watchlists();
    const syms = [...new Set(lists.flatMap((w) => w.items.map((i) => i.symbol)).filter(Boolean))];
    if (!syms.length) { box.innerHTML = `<div class="empty">Movers appear once a watchlist has tickers.</div>`; return; }
    const m = await api.movers(syms, 5);
    const row = (q: Quote) => {
      const c = change(q);
      return `<tr><td class="sym">${esc(q.symbol.replace(/\.(NZ|AX)$/, ""))}</td><td class="name">${esc(q.name ?? "")}</td><td class="num">${price(q.price)}</td><td class="num ${tone(c)}">${pct(c)}</td></tr>`;
    };
    box.innerHTML = `<div class="pinned-head"><b style="color:var(--navy)">MOVERS</b><span class="muted">all watchlists · ${m.rising} up · ${m.falling} down</span></div>
      <table class="t"><tbody>${m.up.map(row).join("")}${m.up.length && m.down.length ? `<tr class="grp"><td colspan="4"></td></tr>` : ""}${m.down.map(row).join("")}</tbody></table>`;
  }, 300);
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

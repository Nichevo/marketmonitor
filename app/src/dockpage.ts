// Preview of Window Dock (DOCK): what MarketMonitor sends to the separate bar at the side of the
// screen, drawn about as the dock draws it. Everything shown comes from the file's own contents, so
// what is missing or wrong here is missing or wrong there.

import { api } from "./api";
import { esc } from "./fmt";
import type { DockGraph, DockNumber, DockPreview, DockRow } from "./types";

const W = 232, H = 64;

const level = (l?: string) => (l ? ` dk-${esc(l)}` : "");
const plain = (x: number) => x.toLocaleString("en-NZ", { maximumFractionDigits: Math.abs(x) >= 1 ? 2 : 5 });

/** The line, broken at each empty value, with the lowest and highest price under it. */
function graph(g: DockGraph, l?: string): string {
  const known = g.values.filter((v): v is number => v != null), lo = Math.min(...known), hi = Math.max(...known);
  const x = (i: number) => (i / Math.max(1, g.values.length - 1)) * W, y = (v: number) => 3 + (hi > lo ? (hi - v) / (hi - lo) : 0.5) * (H - 6);
  let d = "", pen = "M";
  g.values.forEach((v, i) => {
    if (v == null) pen = "M";
    else { d += `${pen}${x(i).toFixed(1)} ${y(v).toFixed(1)}`; pen = "L"; }
  });
  return `<svg class="dk-graph${level(l)}" viewBox="0 0 ${W} ${H}" preserveAspectRatio="none"><path d="${d}"/></svg>
    <div class="dk-ends"><span>${esc(g.from)}</span><span>${plain(lo)} – ${plain(hi)}</span><span>${esc(g.to)}</span></div>`;
}

/** The card of a price: what pointing at it on the bar shows. */
const priceCard = (n: DockNumber) => `<div class="dk-card"><div class="dk-row"><b>${esc(n.name)}</b><b class="dk-val${level(n.level)}">${esc(n.value)}</b></div>
  ${esc(n.detail).split("\n").map((x) => `<div class="dk-dim">${x}</div>`).join("")}
  ${n.graph ? graph(n.graph, n.level) : `<div class="dk-dim">No graph yet: its prices are still being downloaded, or there are none.</div>`}</div>`;

/** A line's small graph, in front of its value. */
function small(v: number[], l?: string): string {
  const lo = Math.min(...v), hi = Math.max(...v);
  return `<svg class="dk-small${level(l)}" viewBox="0 0 60 16" preserveAspectRatio="none"><path d="${v.map((x, i) => `${i ? "L" : "M"}${((i / (v.length - 1)) * 60).toFixed(1)} ${(1 + (hi > lo ? (hi - x) / (hi - lo) : 0.5) * 14).toFixed(1)}`).join("")}"/></svg>`;
}

const rowLine = (r: DockRow) => `<div class="dk-line${r.share == null ? "" : " dk-share"}"${r.share == null ? "" : ` style="--share:${(r.share * 100).toFixed(1)}%"`}><div class="dk-row"><span class="dk-label">${esc(r.label)}</span>${r.values ? small(r.values, r.level) : ""}${r.value ? `<span class="dk-val${level(r.level)}">${esc(r.value)}</span>` : ""}</div></div>`;

/** MarketMonitor's own card: the alerts that wait, then one view, with a dot for each of the others. */
function appCard(p: DockPreview, at: number): string {
  const v = p.views[at];
  return `${p.alerts.map((a) => `<div class="dk-line"><span class="dk-bad">● ${esc(a.title)}</span><div class="dk-dim">${esc(a.detail)}</div></div>`).join("")}
    ${v ? `<div class="dk-row"><b>${esc(v.name)}</b>${p.views.length > 1 ? `<span class="dk-steps">${p.views.map((x, i) => `<button data-view="${i}" class="${i === at ? "on" : ""}" title="${esc(x.name)}"></button>`).join("")}</span>` : ""}</div>${v.rows.map(rowLine).join("")}` : `<div class="dk-dim">No view is turned on, so the dock shows a picture of the whole window here.</div>`}`;
}

/** The bar itself: the app's button, with a red dot while an alert waits, and the chosen prices. */
const bar = (p: DockPreview) => `<div class="dk-app" title="MarketMonitor's button">MM${p.alerts.length ? `<i class="dk-dot"></i>` : ""}</div>
  ${p.numbers.map((n) => `<div class="dk-tile" title="${esc(n.name)}"><span>${esc(n.label)}</span><b class="dk-val${level(n.level)}">${esc(n.value)}</b></div>`).join("")}`;

/** What Window Dock would cut off or leave out. */
function tooLong(p: DockPreview): string[] {
  const out: string[] = [], check = (what: string, s: string | undefined, most: number) => { if (s && [...s].length > most) out.push(`${what} "${s}" is longer than ${most} characters`); };
  for (const n of p.numbers) {
    check("the label", n.label, 4);
    check("the value", n.value, 9);
    if ((n.graph?.values.length ?? 0) > 200) out.push(`the graph of ${n.label} has more than 200 values`);
  }
  if (new Set(p.numbers.map((n) => n.label)).size < p.numbers.length) out.push("two prices have the same label");
  for (const v of p.views) {
    check("the name", v.name, 24);
    if (v.rows.length > 14) out.push(`${v.name} has more than 14 lines`);
    for (const r of v.rows) { check("the line", r.label, 40); check("the value", r.value, 20); }
  }
  return out;
}

function said(p: DockPreview): string {
  if (!p.installed) return "Window Dock isn't on this PC, so nothing is sent. This is what it would get.";
  if (p.written == null) return "Nothing has been written for Window Dock yet.";
  const s = Math.max(0, Math.round(p.now - p.written));
  return `Last sent ${s < 2 ? "just now" : s < 120 ? `${s} seconds ago` : `${Math.round(s / 60)} minutes ago`}.${s > 30 ? " It should be every 15 seconds: the file may be in use or the disk full. Window Dock turns the prices grey after 30 seconds." : ""}`;
}

export async function renderDock(el: HTMLElement, h: { setStatus: (m: string) => void; openSettings: () => void }) {
  el.innerHTML = `<div class="full dk"><section class="pane dk-head"><header><span class="code">DOCK</span><span class="title">PREVIEW OF WINDOW DOCK</span><span class="grow"></span><button data-a="test" title="Sends an example alert, here and to Window Dock">TEST ALERT</button><button data-a="settings" title="Which prices and views it gets">SETTINGS</button></header>
      <div class="body dk-said"><span data-p="said">Loading…</span> <span class="muted">Window Dock draws it itself, so its colours and spacing can differ.</span></div></section>
    <section class="pane dk-stage"><div class="body dk-dark"><div class="dk-bar" data-p="bar"></div>
      <div class="dk-part"><div class="dk-dim">Pointing at MarketMonitor's button</div><div class="dk-card dk-main" data-p="card">Loading…</div></div>
      <div class="dk-part dk-prices"><div class="dk-dim">Pointing at a price</div><div class="dk-cards" data-p="prices"></div></div></div></section></div>`;
  const page = el.firstElementChild as HTMLElement, part = (n: string) => page.querySelector<HTMLElement>(`[data-p="${n}"]`)!;
  const drawn: Record<string, string> = {};
  // Only what changed, so that a button isn't replaced while it is being clicked.
  const put = (n: string, html: string) => { if (drawn[n] !== html) part(n).innerHTML = drawn[n] = html; };
  let p: DockPreview | null = null, view = 0;
  const draw = () => {
    if (!p) return;
    const long = tooLong(p);
    view = Math.min(view, Math.max(0, p.views.length - 1));
    put("said", `${esc(said(p))}${long.length ? ` <span class="down">Too much for Window Dock: ${esc(long.join("; "))}.</span>` : ""}`);
    put("bar", bar(p));
    put("card", appCard(p, view));
    put("prices", p.numbers.length ? p.numbers.map(priceCard).join("") : `<div class="dk-card"><div class="dk-dim">No prices: none is chosen, or they are turned off in Settings. To add one, right-click it anywhere and choose Show on Window Dock.</div></div>`);
  };
  const load = async () => { p = await api.dockPreview(); if (page.isConnected) draw(); };
  part("card").onclick = (ev) => {
    const b = (ev.target as HTMLElement).closest<HTMLElement>("[data-view]");
    if (b) { view = Number(b.dataset.view); draw(); }
  };
  page.querySelector<HTMLButtonElement>('[data-a="settings"]')!.onclick = h.openSettings;
  page.querySelector<HTMLButtonElement>('[data-a="test"]')!.onclick = () => api.testAlert().then(load).catch((e) => h.setStatus(String(e)));
  await load();
  const timer = window.setInterval(() => (page.isConnected ? load().catch(() => undefined) : clearInterval(timer)), 3000);
}

// The heat map (HEAT): a whole market in one look. A box for each company, sized by its weight in
// the index, coloured by its move over the period, and grouped by sector.

import { api } from "./api";
import { esc } from "./fmt";
import { M, PERIOD_WORDS, bare, bindToolbar, foot, keep, names, p1, pts, share, summary, t1, toolbar } from "./markets";
import type { Hooks } from "./markets";
import type { MarketView, MemberRow, SectorSum } from "./types";

interface Rect { x: number; y: number; w: number; h: number }

/** Splits a rectangle into boxes with areas in proportion to `sizes` (largest first, all above
    zero), keeping them as near square as it can. */
export function squarify(sizes: number[], r: Rect): Rect[] {
  const out: Rect[] = [];
  let { x, y, w, h } = r, i = 0, left = sizes.reduce((a, b) => a + b, 0);
  while (i < sizes.length && w > 0 && h > 0) {
    const side = Math.min(w, h), scale = (w * h) / left;
    // The longest-to-shortest ratio of the worst box when `sum` is laid along the short side.
    const worst = (big: number, small: number, sum: number) => Math.max((side * side * big) / (sum * sum), (sum * sum) / (side * side * small));
    let n = 1, sum = sizes[i] * scale;
    while (i + n < sizes.length) {
      const next = sizes[i + n] * scale;
      if (worst(sizes[i] * scale, next, sum + next) > worst(sizes[i] * scale, sizes[i + n - 1] * scale, sum)) break;
      sum += next;
      n++;
    }
    const deep = sum / side;
    let at = 0;
    for (const s of sizes.slice(i, i + n)) {
      const long = (s * scale) / deep;
      out.push(w >= h ? { x, y: y + at, w: deep, h: long } : { x: x + at, y, w: long, h: deep });
      at += long;
      left -= s;
    }
    if (w >= h) { x += deep; w -= deep; } else { y += deep; h -= deep; }
    i += n;
  }
  return out;
}

// ── Colour ───────────────────────────────────────────────────────────────

const NONE = [230, 232, 227], UP = [10, 122, 61], DOWN = [194, 65, 12];

/** Grey for no change, through to full green or orange at `top`. */
export function shade(change: number, top: number): number[] {
  const k = Math.min(1, Math.abs(change) / top), to = change >= 0 ? UP : DOWN;
  return NONE.map((c, i) => Math.round(c + (to[i] - c) * k));
}
/** Black or white, whichever reads better on a colour. */
export function ink(rgb: number[]): string {
  const [r, g, b] = rgb.map((c) => { const s = c / 255; return s <= 0.03928 ? s / 12.92 : ((s + 0.055) / 1.055) ** 2.4; });
  return 0.2126 * r + 0.7152 * g + 0.0722 * b < 0.179 ? "#fff" : "#14171a";
}
export const css = (rgb: number[]) => `rgb(${rgb.join(",")})`;

/** A round move that gets the full colour: about one in ten is past it. */
export function niceTop(moves: number[]): number {
  const a = moves.map(Math.abs).sort((x, y) => x - y);
  const high = a[Math.floor(a.length * 0.9)] ?? 0;
  return [0.01, 0.02, 0.03, 0.05, 0.1, 0.15, 0.2, 0.3, 0.5, 1, 2].find((s) => s >= high) ?? 5;
}
const fullColour = (v: MarketView) => niceTop(v.members.flatMap((m) => (m.change == null ? [] : [m.change])));

export function legend(top: number, what = "Boxes"): string {
  const step = [-1, -2 / 3, -1 / 3, 0, 1 / 3, 2 / 3, 1];
  return `<span class="ht-key" title="${what} past ${p1(top, 0)} either way have the full colour">${p1(-top, 0)} ${step.map((k) => `<i style="background:${css(shade(k * top, top))}"></i>`).join("")} ${p1(top, 0)}</span>`;
}

// ── Drawing ──────────────────────────────────────────────────────────────

const HEAD = 15;

function tile(m: MemberRow, r: Rect, top: number, mine: boolean): string {
  const w = Math.max(0.5, r.w - 1), h = Math.max(0.5, r.h - 1), cx = r.x + w / 2, cy = r.y + h / 2;
  const fill = m.change == null ? null : shade(m.change, top), col = fill ? ink(fill) : "#5b6470";
  const name = bare(m.symbol), size = Math.min(26, (w - 6) / (name.length * 0.62), h * 0.42);
  let text = "";
  if (size >= 8) {
    const move = m.change == null ? "new" : p1(m.change, Math.abs(m.change) >= 0.0995 ? 0 : 1), small = Math.min(size * 0.72, (w - 6) / (move.length * 0.62));
    const two = small >= 7.5 && size + small + 6 < h, full = two && h > 74 && w > 100;
    const y = cy + size * 0.35 - (two ? small * 0.6 : 0) - (full ? 6 : 0);
    text = `<text x="${cx}" y="${y.toFixed(1)}" font-size="${size.toFixed(1)}" font-weight="700" fill="${col}">${esc(name)}</text>`;
    if (two) text += `<text x="${cx}" y="${(y + small * 1.25).toFixed(1)}" font-size="${small.toFixed(1)}" fill="${col}">${move}</text>`;
    if (full) {
      const room = Math.floor((w - 10) / 6.1), long = m.name.length > room ? `${m.name.slice(0, room - 1)}…` : m.name;
      text += `<text x="${cx}" y="${(y + small * 1.25 + 14).toFixed(1)}" font-size="10" fill="${col}">${esc(long)}</text>`;
    }
  }
  return `<g class="ht-co" data-s="${esc(m.symbol)}"><rect x="${r.x.toFixed(1)}" y="${r.y.toFixed(1)}" width="${w.toFixed(1)}" height="${h.toFixed(1)}" fill="${fill ? css(fill) : "url(#ht-new)"}"/>${mine && w > 5 && h > 5 ? `<rect class="ht-mine" x="${(r.x + 1).toFixed(1)}" y="${(r.y + 1).toFixed(1)}" width="${(w - 2).toFixed(1)}" height="${(h - 2).toFixed(1)}"/>` : ""}${text}</g>`;
}

function drawHeat(box: HTMLElement, v: MarketView, watched: Set<string>, hooks: Hooks, redraw: () => void) {
  const w = Math.max(320, box.clientWidth), h = Math.max(240, box.clientHeight), top = fullColour(v);
  const weigh = (s: SectorSum) => ({ s, rows: v.members.filter((m) => m.sector === s.sector && m.weight > 0).sort((a, b) => b.weight - a.weight) });
  const groups = v.sectors.filter((s) => !M.only || s.sector === M.only).map(weigh).filter((g) => g.rows.length);
  if (!groups.length) { box.innerHTML = `<div class="empty">No company sizes yet.</div>`; return; }
  const total = (rows: MemberRow[]) => rows.reduce((a, m) => a + m.weight, 0);
  groups.sort((a, b) => total(b.rows) - total(a.rows));
  const areas = squarify(groups.map((g) => total(g.rows)), { x: 0, y: 0, w, h });
  box.innerHTML = `<svg width="${w}" height="${h}" class="hl-svg ht">
    <defs><pattern id="ht-new" width="6" height="6" patternUnits="userSpaceOnUse" patternTransform="rotate(45)"><rect width="6" height="6" fill="#f3f4f1"/><rect width="2" height="6" fill="#d0d4cc"/></pattern></defs>
    ${groups.map(({ s, rows }, i) => {
      const a = { x: areas[i].x, y: areas[i].y, w: areas[i].w - 3, h: areas[i].h - 3 };
      if (a.w < 1 || a.h < 1) return "";
      // A sector too small for a title keeps its colours; pointing at a box names it.
      const head = a.w > 44 && a.h > 34 ? HEAD : 0, room = Math.floor((a.w - 6) / 6.7), move = p1(s.change);
      const cut = (n: number) => (s.sector.length > n ? `${s.sector.slice(0, Math.max(1, n - 1))}…` : s.sector);
      const title = room > move.length + 6 ? `${esc(cut(room - move.length - 1))} <tspan class="${t1(s.change)}">${move}</tspan>` : esc(cut(room));
      const inside = squarify(rows.map((m) => m.weight), { x: a.x, y: a.y + head, w: a.w, h: a.h - head });
      return `${head ? `<g class="ht-sec" data-k="${esc(s.sector)}"><title>${esc(s.sector)} ${move}: ${s.up} up, ${s.down} down. Click to ${M.only ? "show every sector" : "see it alone"}</title><rect x="${a.x}" y="${a.y}" width="${a.w}" height="${HEAD}"/><text x="${a.x + 3}" y="${a.y + 11}">${title}</text></g>` : ""}${rows.map((m, k) => (inside[k] ? tile(m, inside[k], top, watched.has(m.symbol)) : "")).join("")}`;
    }).join("")}</svg><div class="hl-tip"></div>`;

  const svg = box.querySelector<SVGSVGElement>("svg")!, tip = box.querySelector<HTMLElement>(".hl-tip")!;
  const by = new Map(v.members.map((m) => [m.symbol, m]));
  svg.onmousemove = (e) => {
    const m = by.get((e.target as Element).closest<SVGGElement>(".ht-co")?.dataset.s ?? "");
    if (!m) { tip.style.display = "none"; return; }
    tip.style.display = "block";
    tip.innerHTML = `<b>${esc(m.symbol)}</b> ${esc(m.name)}<div>${m.change == null ? "Not listed at the start of the period" : `<span class="${t1(m.change)}">${p1(m.change, 2)}</span>`} · ${share(m.weight)} of the index${m.contribution == null ? "" : ` · added ${pts(m.contribution)} points`}</div><div class="muted">${esc(m.sector)}${m.industry ? ` · ${esc(m.industry)}` : ""}</div>`;
    const b = svg.getBoundingClientRect(), x = e.clientX - b.left, y = e.clientY - b.top;
    tip.style.left = `${x + 14 + tip.offsetWidth > w ? Math.max(4, x - 10 - tip.offsetWidth) : x + 14}px`;
    tip.style.top = `${y + 16 + tip.offsetHeight > h ? Math.max(4, y - 8 - tip.offsetHeight) : y + 16}px`;
  };
  svg.onmouseleave = () => (tip.style.display = "none");
  svg.onclick = (e) => {
    const t = e.target as Element, co = t.closest<SVGGElement>(".ht-co"), sec = t.closest<SVGGElement>(".ht-sec");
    if (co) hooks.openSymbol(co.dataset.s!);
    else if (sec) { M.only = M.only ? "" : sec.dataset.k!; redraw(); }
  };
}

export async function renderHeatPage(el: HTMLElement, hooks: Hooks) {
  const list = await names();
  el.innerHTML = `<div class="cg-page mk-page">${toolbar("heat", list)}
    <div class="mk-body"><div class="empty">Loading the companies in the ${esc(list.find((n) => n.symbol === M.market)?.label ?? M.market)}… The first time takes up to half a minute.</div></div><div class="cg-foot muted"></div></div>`;
  bindToolbar(el, hooks, () => renderHeatPage(el, hooks));
  keep(el, ".mk-page", async () => {
    const [v, lists] = await Promise.all([api.marketView(M.market, M.period), api.watchlists().catch(() => [])]);
    const watched = new Set(lists.flatMap((l) => l.items.map((i) => i.symbol)));
    return () => {
      if (M.only && !v.sectors.some((s) => s.sector === M.only)) M.only = "";
      el.querySelector(".mk-sum")!.innerHTML = summary(v);
      el.querySelector(".cg-foot")!.innerHTML = foot(v);
      const body = el.querySelector<HTMLElement>(".mk-body")!;
      body.innerHTML = `<section class="pane"><header><span class="code">HM</span><span class="title">${esc(v.label.toUpperCase())} HEAT MAP</span><span class="ht-only"></span><span class="sp"></span><span class="muted">bigger box = more weight in the index${watched.size ? " · black edge = on a watchlist" : ""} · click a sector's name to see it alone</span>${legend(fullColour(v))}</header><div class="hl-chart"></div></section>`;
      const chart = body.querySelector<HTMLElement>(".hl-chart")!, only = body.querySelector<HTMLElement>(".ht-only")!;
      const draw = () => {
        if (!chart.isConnected) return;
        only.innerHTML = M.only ? `${esc(M.only)} <button class="tool">ALL ✕</button>` : "";
        const all = only.querySelector("button");
        if (all) all.onclick = () => { M.only = ""; draw(); };
        drawHeat(chart, v, watched, hooks, draw);
      };
      draw();
      new ResizeObserver(draw).observe(chart);
      hooks.setStatus(`${v.label}: ${v.members.length} companies, ${v.total.up} up and ${v.total.down} down ${PERIOD_WORDS[v.period]}.`);
    };
  }, hooks);
}

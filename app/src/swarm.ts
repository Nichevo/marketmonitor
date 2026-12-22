// The swarm on the Sectors page: a row for each sector and a dot for each company, placed by its
// move over the period and sized by its weight in the index. Dots that would overlap are pushed
// up or down, so a row is thickest where most of its companies are.

import { esc } from "./fmt";
import { bare, p1, pts, share, t1 } from "./markets";
import type { MarketView, MemberRow, SectorSum } from "./types";

interface Dot { m: MemberRow; x: number; y: number; r: number; change: number; /** Off the scale to the left (-1) or right (1). */ off: number }
interface Row { s: SectorSum; dots: Dot[]; half: number; mid: number }

const LEFT = 190, RIGHT = 16, HEAD = 26, FOOT = 20, GAP = 2;
/** A row is at least this high, to hold its two lines of text. */
const LOW = 27;

const at = (sorted: number[], q: number) => sorted[Math.min(sorted.length - 1, Math.max(0, Math.round(q * (sorted.length - 1))))];

/** The changes to draw between: everything but the wildest one in a hundred each way. */
function limits(changes: number[]): [number, number] {
  const a = [...changes].sort((x, y) => x - y);
  let lo = Math.min(0, at(a, 0.01)), hi = Math.max(0, at(a, 0.99));
  if (hi - lo < 0.001) { lo -= 0.005; hi += 0.005; }
  const pad = (hi - lo) * 0.04;
  return [lo - pad, hi + pad];
}

/** Round steps for the scale, five to ten of them. */
function steps(lo: number, hi: number): number[] {
  const raw = (hi - lo) / 7, ten = Math.pow(10, Math.floor(Math.log10(raw)));
  const by = [1, 2, 5, 10].map((k) => k * ten).find((k) => k >= raw)!;
  const out: number[] = [];
  for (let i = Math.ceil(lo / by); i * by <= hi; i++) out.push(i * by);
  return out;
}

/** Moves dots off the middle line just far enough not to touch. The biggest go first, so they
    sit nearest the middle. Returns how far the row reaches from its middle. */
function settle(dots: Dot[]): number {
  const placed: Dot[] = [];
  for (const d of [...dots].sort((a, b) => b.r - a.r)) {
    const near = placed.filter((o) => Math.abs(o.x - d.x) < o.r + d.r + 1);
    const tries = [0];
    for (const o of near) {
      const gap = Math.sqrt((o.r + d.r + 1) ** 2 - (o.x - d.x) ** 2) + 0.01;
      tries.push(o.y + gap, o.y - gap);
    }
    d.y = tries.sort((a, b) => Math.abs(a) - Math.abs(b)).find((y) => near.every((o) => (o.x - d.x) ** 2 + (o.y - y) ** 2 >= (o.r + d.r + 1) ** 2)) ?? 0;
    placed.push(d);
  }
  return Math.max(6, ...dots.map((d) => Math.abs(d.y) + d.r));
}

/** Rows that fit the height: the dots shrink until they do. */
function layout(v: MarketView, x: (c: number) => number, lo: number, hi: number, height: number): Row[] {
  const sectors = v.sectors.filter((s) => s.change != null).sort((a, b) => b.change! - a.change!);
  const top = Math.max(...v.members.map((m) => m.weight), 1e-9);
  const room = height - HEAD - FOOT;
  let rows: Row[] = [];
  for (let big = 22; ; big *= 0.88) {
    rows = sectors.map((s) => {
      const dots = v.members.filter((m) => m.sector === s.sector && m.change != null).map((m) => {
        const change = m.change!, off = change < lo ? -1 : change > hi ? 1 : 0;
        return { m, change, off, y: 0, x: x(Math.min(hi, Math.max(lo, change))), r: Math.max(Math.min(2.2, big / 3), Math.sqrt(m.weight / top) * big) };
      });
      return { s, dots, half: settle(dots) + GAP, mid: 0 };
    });
    if (rows.reduce((a, r) => a + Math.max(LOW, r.half * 2), 0) <= room || big < 3) break;
  }
  // Space left over is shared out; too little squeezes every row alike.
  const need = rows.reduce((a, r) => a + Math.max(LOW, r.half * 2), 0), spare = Math.max(0, room - need) / Math.max(1, rows.length), squeeze = Math.min(1, room / need);
  let y = HEAD;
  for (const r of rows) {
    const h = Math.max(LOW, r.half * 2) * squeeze + spare;
    r.mid = y + h / 2;
    r.half = h / 2;
    r.dots.forEach((d) => (d.y = r.mid + d.y * squeeze));
    y += h;
  }
  return rows;
}

/** Names for the dots worth naming, where there is room: watched shares, those off the scale,
    each row's best and worst, then the biggest. */
function names(rows: Row[], watched: Set<string>, right: number): string {
  const out: string[] = [];
  for (const r of rows) {
    const taken: [number, number, number, number][] = [];
    const inDots = (a: number, b: number, y: number, self: Dot) => r.dots.some((d) => d !== self && d.x + d.r > a && d.x - d.r < b && Math.abs(d.y - y) < d.r + 5);
    const by = [...r.dots].sort((a, b) => b.change - a.change);
    const rank = (d: Dot) => (watched.has(d.m.symbol) ? 0 : d.off ? 1 : d === by[0] || d === by[by.length - 1] ? 2 : 3);
    for (const d of [...r.dots].sort((a, b) => rank(a) - rank(b) || b.r - a.r).slice(0, 14)) {
      const text = `${bare(d.m.symbol)}${d.off ? ` ${p1(d.change, 0)}` : ""}`, w = text.length * 6.1;
      if (d.r * 2 > w + 3) { out.push(`<text x="${d.x}" y="${d.y + 3.5}" text-anchor="middle" fill="#fff" class="sw-in">${esc(text)}</text>`); continue; }
      const sides = d.x > right - w - d.r - 6 || d === by[by.length - 1] ? [-1, 1] : [1, -1];
      for (const side of sides) {
        const a = side > 0 ? d.x + d.r + 3 : d.x - d.r - 3 - w, b = a + w;
        if (a < LEFT || b > right + RIGHT || inDots(a, b, d.y, d) || taken.some(([p, q, y]) => a < q && b > p && Math.abs(y - d.y) < 11)) continue;
        taken.push([a, b, d.y, 0]);
        out.push(`<text x="${side > 0 ? a : b}" y="${d.y + 3.5}" text-anchor="${side > 0 ? "start" : "end"}" class="sw-lab ${watched.has(d.m.symbol) ? "sw-mine" : ""}">${esc(text)}</text>`);
        break;
      }
    }
  }
  return out.join("");
}

const mark = (d: Dot, mine: boolean) => {
  const cls = `class="sw-dot ${d.change >= 0 ? "u" : "d"} ${mine ? "mine" : ""}" data-s="${esc(d.m.symbol)}"`;
  if (!d.off) return `<circle ${cls} cx="${d.x.toFixed(1)}" cy="${d.y.toFixed(1)}" r="${d.r.toFixed(1)}"/>`;
  // Off the scale: an arrowhead pointing the way it went.
  const r = Math.max(4, d.r), k = d.off;
  return `<path ${cls} d="M${d.x + k * r} ${d.y}L${d.x - k * r} ${d.y - r}V${d.y + r}Z"/>`;
};

export interface SwarmHooks { sector: () => string; pick: (sector: string) => void; open: (symbol: string) => void }

export function drawSwarm(box: HTMLElement, v: MarketView, watched: Set<string>, hooks: SwarmHooks) {
  const w = Math.max(460, box.clientWidth), h = Math.max(260, box.clientHeight), right = w - RIGHT;
  const changes = v.members.map((m) => m.change).filter((c): c is number => c != null);
  if (!changes.length) { box.innerHTML = `<div class="empty">No price changes for this period.</div>`; return; }
  const [lo, hi] = limits(changes);
  const x = (c: number) => LEFT + 24 + ((c - lo) / (hi - lo)) * (right - LEFT - 34);
  const rows = layout(v, x, lo, hi, h);
  const foot = h - FOOT, tick = steps(lo, hi), d1 = tick.length > 1 && tick[1] - tick[0] < 0.0099 ? 1 : 0;
  const inside = (c: number | null) => c != null && c >= lo && c <= hi;
  box.innerHTML = `<svg width="${w}" height="${h}" class="hl-svg sw">
    ${rows.map((r) => `<g class="sw-row ${r.s.sector === hooks.sector() ? "sel" : ""}" data-k="${esc(r.s.sector)}"><rect x="0" y="${r.mid - r.half}" width="${w}" height="${r.half * 2}"/><text x="8" y="${r.mid - 1}" class="sw-name">${esc(r.s.sector)}</text><text x="8" y="${r.mid + 11}" class="ax"><tspan class="${t1(r.s.change)}">${p1(r.s.change)}</tspan> · ${r.s.up} up ${r.s.down} down</text></g>`).join("")}
    ${tick.map((t) => `<line x1="${x(t)}" x2="${x(t)}" y1="${HEAD}" y2="${foot}" class="${Math.abs(t) < 1e-9 ? "sw-zero" : "sw-grid"}"/><text x="${x(t)}" y="${h - 6}" text-anchor="middle" class="ax">${Math.abs(t) < 1e-9 ? "0" : p1(t, d1)}</text>`).join("")}
    ${inside(v.index_change) ? `<line x1="${x(v.index_change!)}" x2="${x(v.index_change!)}" y1="${HEAD - 6}" y2="${foot}" class="sw-index"/><text x="${x(v.index_change!)}" y="13" text-anchor="${x(v.index_change!) > w - 110 ? "end" : x(v.index_change!) < LEFT + 80 ? "start" : "middle"}" class="sw-ilab">${esc(v.label)} ${p1(v.index_change)}</text>` : ""}
    ${rows.map((r) => (inside(r.s.change) ? `<line x1="${x(r.s.change!)}" x2="${x(r.s.change!)}" y1="${r.mid - r.half + 2}" y2="${r.mid + r.half - 2}" class="sw-avg"/>` : "") + r.dots.map((d) => mark(d, watched.has(d.m.symbol))).join("")).join("")}
    ${names(rows, watched, right)}<circle class="sw-at" r="0"/></svg><div class="hl-tip"></div>`;

  const svg = box.querySelector<SVGSVGElement>("svg")!, tip = box.querySelector<HTMLElement>(".hl-tip")!, ring = box.querySelector<SVGCircleElement>(".sw-at")!;
  const dots = rows.flatMap((r) => r.dots);
  /** The dot under the pointer, or the nearest within a few pixels: small ones are hard to hit. */
  const find = (e: MouseEvent) => {
    const b = svg.getBoundingClientRect(), px = e.clientX - b.left, py = e.clientY - b.top;
    let best: Dot | null = null, gap = 6;
    for (const d of dots) { const g = Math.hypot(d.x - px, d.y - py) - d.r; if (g < gap) { gap = g; best = d; } }
    return best;
  };
  const clear = () => { tip.style.display = "none"; ring.setAttribute("r", "0"); };
  svg.onmousemove = (e) => {
    const d = find(e);
    svg.style.cursor = d || (e.target as Element).closest(".sw-row") ? "pointer" : "";
    if (!d) return clear();
    ring.setAttribute("cx", String(d.x)); ring.setAttribute("cy", String(d.y)); ring.setAttribute("r", String(d.r + 2.5));
    tip.style.display = "block";
    tip.innerHTML = `<b>${esc(d.m.symbol)}</b> ${esc(d.m.name)}<div><span class="${t1(d.change)}">${p1(d.change, 2)}</span> · ${share(d.m.weight)} of the index · added ${pts(d.m.contribution)} points</div>${d.m.industry ? `<div class="muted">${esc(d.m.industry)}</div>` : ""}`;
    tip.style.left = `${Math.max(4, Math.min(d.x + d.r + 8, w - tip.offsetWidth - 6))}px`;
    tip.style.top = `${d.y + d.r + 8 + tip.offsetHeight > h ? d.y - d.r - 8 - tip.offsetHeight : d.y + d.r + 8}px`;
  };
  svg.onmouseleave = clear;
  svg.onclick = (e) => {
    const d = find(e);
    if (d) return hooks.open(d.m.symbol);
    const y = e.clientY - svg.getBoundingClientRect().top, r = rows.find((q) => Math.abs(y - q.mid) <= q.half);
    if (!r) return;
    hooks.pick(r.s.sector);
    svg.querySelectorAll<SVGGElement>(".sw-row").forEach((g) => g.classList.toggle("sel", g.dataset.k === r.s.sector));
  };
}

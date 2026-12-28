// What the pages about other people's money share (WHO, CROWD): a line beside the middle of its
// own past, the little track that shows where a figure sits in that past, and what followed.

import { esc } from "./fmt";
import type { AfterThat, Points, Tested } from "./types";

/** The outer tenth at either end is unusual (crates/mm-core/src/positions.rs). */
export const HIGH = 0.9, LOW = 0.1;

export const dayName = (d: number, year = true) => new Date(d * 86_400_000).toLocaleDateString("en-NZ", { timeZone: "UTC", day: "numeric", month: "long", ...(year ? { year: "numeric" } : {}) });
const short = (d: number) => new Date(d * 86_400_000).toLocaleDateString("en-NZ", { timeZone: "UTC", day: "numeric", month: "short", year: "numeric" });

/** Between which two values the middle eight tenths of a figure's past lie, without the last one. */
export function middle(points: Points): [number, number] | null {
  const v = points.slice(0, -1).map((p) => p[1]).sort((a, b) => a - b);
  return v.length < 10 ? null : [v[Math.floor((v.length - 1) * LOW)], v[Math.ceil((v.length - 1) * HIGH)]];
}

/** Round values between two others, about three of them. */
function steps(lo: number, hi: number): number[] {
  const raw = (hi - lo) / 3 || 1, ten = 10 ** Math.floor(Math.log10(raw)), step = [1, 2, 5, 10].map((k) => k * ten).find((k) => k >= raw * 0.8)!;
  const out = [];
  for (let v = Math.ceil(lo / step) * step; v <= hi + step * 1e-6; v += step) out.push(Math.abs(v) < step * 1e-6 ? 0 : v);
  return out;
}

/** One line against dates, with the band its past mostly kept to. `zero`: always show nought. */
export function drawBand(box: HTMLElement, points: Points, look: { show: (n: number) => string; tick?: (n: number) => string; band?: [number, number] | null; zero?: boolean; name: string }) {
  if (points.length < 2) { box.innerHTML = `<div class="empty">One figure so far. The line grows as more come in.</div>`; return; }
  const w = Math.max(240, box.clientWidth), h = Math.max(80, box.clientHeight), L = 6, R = 62, T = 8, B = 18;
  const vals = [...points.map((p) => p[1]), ...(look.band ?? []), ...(look.zero ? [0] : [])];
  let lo = Math.min(...vals), hi = Math.max(...vals);
  const room = (hi - lo) * 0.05 || 1;
  lo -= room; hi += room;
  const a = points[0][0], b = points[points.length - 1][0];
  const x = (d: number) => L + ((d - a) / (b - a || 1)) * (w - L - R), y = (v: number) => T + ((hi - v) / (hi - lo)) * (h - T - B);
  const end = points[points.length - 1], ey = y(end[1]);
  const ticks = steps(lo, hi).filter((t) => Math.abs(y(t) - ey) > 12);
  // A label every year, or every few.
  const first = new Date(a * 86_400_000).getUTCFullYear() + 1, last = new Date(b * 86_400_000).getUTCFullYear(), every = Math.max(1, Math.ceil((last - first + 1) / Math.max(2, Math.floor((w - R) / 60))));
  const years = Array.from({ length: Math.max(0, last - first + 1) }, (_, i) => first + i).filter((q) => (last - q) % every === 0).map((q) => [q, Date.UTC(q, 0, 1) / 86_400_000] as const);
  box.innerHTML = `<svg class="hl-svg pb-svg" width="${w}" height="${h}" role="img" aria-label="${esc(look.name)}">
    ${look.band ? `<rect class="pb-band" x="${L}" width="${w - L - R}" y="${y(look.band[1])}" height="${Math.max(1, y(look.band[0]) - y(look.band[1]))}"/>` : ""}
    ${ticks.map((t) => `<line class="pb-grid" x1="${L}" x2="${w - R}" y1="${y(t)}" y2="${y(t)}"/><text class="ax" x="${w - R + 6}" y="${y(t) + 4}">${esc((look.tick ?? look.show)(t))}</text>`).join("")}
    ${lo < 0 && hi > 0 ? `<line class="pb-zero" x1="${L}" x2="${w - R}" y1="${y(0)}" y2="${y(0)}"/>` : ""}
    ${years.map(([q, d]) => `<line class="pb-tick" x1="${x(d)}" x2="${x(d)}" y1="${h - B}" y2="${h - B + 4}"/><text class="ax" x="${x(d) + 3}" y="${h - 5}">${q}</text>`).join("")}
    <path class="pb-line" d="${points.map((p, i) => `${i ? "L" : "M"}${x(p[0]).toFixed(1)} ${y(p[1]).toFixed(1)}`).join("")}"/>
    <circle class="pb-end" cx="${x(end[0])}" cy="${ey}" r="4"/><text class="pb-now" x="${w - R + 8}" y="${ey + 4}">${esc(look.show(end[1]))}</text>
    <line class="pb-cur" y1="${T}" y2="${h - B}" visibility="hidden"/></svg><div class="hl-tip"></div>`;
  const cur = box.querySelector<SVGLineElement>(".pb-cur")!, tip = box.querySelector<HTMLElement>(".hl-tip")!;
  box.onpointermove = (e) => {
    const d = a + ((e.clientX - box.getBoundingClientRect().left - L) / (w - L - R)) * (b - a);
    const near = points.reduce((m, p) => (Math.abs(p[0] - d) < Math.abs(m[0] - d) ? p : m));
    const at = x(near[0]);
    cur.setAttribute("x1", String(at)); cur.setAttribute("x2", String(at)); cur.setAttribute("visibility", "visible");
    tip.innerHTML = `<b>${esc(look.show(near[1]))}</b> ${short(near[0])}`;
    tip.style.display = "block";
    tip.style.left = `${at > w / 2 ? at - tip.offsetWidth - 8 : at + 8}px`;
  };
  box.onpointerleave = () => { cur.setAttribute("visibility", "hidden"); tip.style.display = "none"; };
}

/** Where a figure sits in its own past, from lowest to highest. The outer tenths are shaded. */
export function track(at: number | null, words: string): string {
  if (at == null) return `<span class="pb-track none" title="Not enough past yet"></span>`;
  const end = at >= HIGH ? "hi" : at <= LOW ? "lo" : "";
  return `<span class="pb-track" title="${esc(words)}"><i class="${end}" style="left:${(at * 100).toFixed(1)}%"></i></span>`;
}

/** "Higher than in 94% of the past three years' weeks", for the words beside a figure. */
export function placeWords(at: number, past: string, high = "higher", low = "lower"): string {
  const p = Math.round(at * 100);
  if (p >= 100) return `the ${high === "higher" ? "highest" : "most"} of ${past}`;
  if (p <= 0) return `the ${low === "lower" ? "lowest" : "least"} of ${past}`;
  return p >= 50 ? `${high} than ${p}% of ${past}` : `${low} than ${100 - p}% of ${past}`;
}

const change = (x: number) => { const n = Math.abs(x * 100).toFixed(1); return `${n === "0.0" ? "" : x > 0 ? "+" : "−"}${n}%`; };

/** What a price did after a figure had been unusual, beside any other week. */
export function followedTable(t: Tested, names: { high: string; low: string }, what: string): string {
  const row = (n: string, a: AfterThat | null, cls = "") => `<tr class="${cls}"><td>${esc(n)}</td>${a ? `<td class="num">${a.times.toLocaleString("en-NZ")}</td><td class="num">${change(a.month)}</td><td class="num">${change(a.quarter)}</td><td class="num">${Math.round(a.rose * 100)}%</td>` : `<td class="muted" colspan="4">too few times to say</td>`}</tr>`;
  if (!t.usual) return "";
  return `<table class="t pb-after"><thead><tr><th>WHAT CAME NEXT: ${esc(what.toUpperCase())}</th><th class="num" title="Times at least three months apart">TIMES</th><th class="num" title="The average change over the next four weeks">4 WEEKS</th><th class="num" title="The average change over the next three months">3 MONTHS</th><th class="num" title="How often it was higher three months later">ROSE</th></tr></thead><tbody>
    ${row(names.high, t.high)}${row(names.low, t.low)}${row("Any week", t.usual, "muted")}</tbody></table>`;
}

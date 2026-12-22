// What moved a market, as bars that build on each other (a waterfall): each one starts where the
// last ended, so the risers climb, the fallers come back down, and the end is the market's move.

import { esc } from "./fmt";
import { bare, p1, pts, share, t1 } from "./markets";
import type { MarketView } from "./types";

interface Step { label: string; note: string; tip: string; add: number; from: number; symbol?: string; sector?: string; rest?: boolean }

const ROW = 16, LEFT = 160, RIGHT = 50, HEAD = 4, FOOT = 34;

/** The biggest risers and fallers by name, `each` a side, with the others added together. */
function companies(v: MarketView, each: number): Step[] {
  const has = v.members.filter((m) => m.contribution != null && m.contribution !== 0).sort((a, b) => b.contribution! - a.contribution!);
  const side = (rows: typeof has, word: string): Step[] => {
    // Naming one more beats a row that says "1 other".
    const cut = rows.length <= each + 1 ? rows.length : each, rest = rows.slice(cut);
    const out: Step[] = rows.slice(0, cut).map((m) => ({ label: bare(m.symbol), note: p1(m.change), tip: `${m.name}: ${p1(m.change, 2)}, ${share(m.weight)} of the index`, add: m.contribution!, from: 0, symbol: m.symbol }));
    if (rest.length) out.push({ label: `${rest.length} other ${word}`, note: "", tip: `${rest.length} smaller pushes added together`, add: rest.reduce((a, m) => a + m.contribution!, 0), from: 0, rest: true });
    return out;
  };
  return [...side(has.filter((m) => m.contribution! > 0), "risers"), ...side(has.filter((m) => m.contribution! < 0).reverse(), "fallers")];
}

const sectors = (v: MarketView): Step[] => {
  const s = v.sectors.filter((x) => x.contribution != null).map((x): Step => ({ label: x.sector, note: "", tip: `${x.sector}: ${p1(x.change, 2)}, ${share(x.weight)} of the index, ${x.up} up and ${x.down} down`, add: x.contribution!, from: 0, sector: x.sector }));
  return [...s.filter((x) => x.add >= 0).sort((a, b) => b.add - a.add), ...s.filter((x) => x.add < 0).sort((a, b) => a.add - b.add)];
};

export interface ContribHooks { open: (symbol: string) => void; pick: (sector: string) => void }

export function drawContrib(box: HTMLElement, v: MarketView, by: "company" | "sector", hooks: ContribHooks) {
  const w = Math.max(300, box.clientWidth), h = Math.max(160, box.clientHeight), room = h - HEAD - FOOT;
  // A row each for the other risers, the other fallers and the total.
  const steps = by === "sector" ? sectors(v) : companies(v, Math.max(2, Math.min(15, Math.floor((room / ROW - 3) / 2))));
  if (!steps.length || v.total.change == null) { box.innerHTML = `<div class="empty">No price changes for this period.</div>`; return; }
  let run = 0;
  for (const s of steps) { s.from = run; run += s.add; }
  const ends = [0, run, ...steps.map((s) => s.from + s.add)], lo = Math.min(...ends), hi = Math.max(...ends);
  const x = (c: number) => LEFT + 4 + ((c - lo) / (hi - lo || 1)) * (w - LEFT - RIGHT - 8);
  const row = Math.min(24, room / (steps.length + 1)), y = (i: number) => HEAD + i * row, thick = Math.max(3, row - 5);
  const end = steps.length, cut = (s: string, n: number) => (s.length > n ? `${s.slice(0, n - 1)}…` : s);
  const text = (i: number) => y(i) + row / 2 + 4;
  box.innerHTML = `<svg width="${w}" height="${h}" class="hl-svg cb">
    ${steps.map((s, i) => `<g class="${s.symbol || s.sector ? "cb-go" : ""}" ${s.symbol ? `data-s="${esc(s.symbol)}"` : ""} ${s.sector ? `data-k="${esc(s.sector)}"` : ""}><title>${esc(s.tip)}; ${s.add >= 0 ? "added" : "took off"} ${pts(Math.abs(s.add)).replace("+", "")} points</title><rect class="cb-row" x="0" y="${y(i)}" width="${w}" height="${row}"/>
      <text x="6" y="${text(i)}" class="${s.rest ? "cb-rest" : "cb-name"}">${esc(cut(s.label, s.sector || s.rest ? 22 : 10))}</text>${s.note ? `<text x="${LEFT - 6}" y="${text(i)}" text-anchor="end" class="cb-rest">${s.note}</text>` : ""}
      <rect class="cb-bar ${s.add >= 0 ? "u" : "d"} ${s.rest ? "rest" : ""}" x="${Math.min(x(s.from), x(s.from + s.add)).toFixed(1)}" y="${y(i) + (row - thick) / 2}" width="${Math.max(1, Math.abs(x(s.from + s.add) - x(s.from))).toFixed(1)}" height="${thick}"/>
      <text x="${w - 6}" y="${text(i)}" text-anchor="end" class="${t1(s.add)}">${pts(s.add)}</text></g>`).join("")}
    ${steps.map((s, i) => `<line class="cb-link" x1="${x(s.from + s.add)}" x2="${x(s.from + s.add)}" y1="${y(i) + (row + thick) / 2}" y2="${y(i + 1) + (row - thick) / 2}"/>`).join("")}
    <line class="cb-zero" x1="${x(0)}" x2="${x(0)}" y1="${HEAD}" y2="${y(end + 1)}"/>
    <line class="cb-link" x1="0" x2="${w}" y1="${y(end)}" y2="${y(end)}"/>
    <text x="6" y="${text(end)}" class="cb-name">All together</text>
    <rect class="cb-all" x="${Math.min(x(0), x(run)).toFixed(1)}" y="${y(end) + (row - thick) / 2}" width="${Math.max(1, Math.abs(x(run) - x(0))).toFixed(1)}" height="${thick}"/>
    <text x="${w - 6}" y="${text(end)}" text-anchor="end" class="cb-name">${pts(run)}</text>
    <text x="6" y="${h - 19}" class="ax">In points; each bar starts where the last ended.</text>
    <text x="6" y="${h - 6}" class="ax">The index itself: ${p1(v.index_change, 2)}</text></svg>`;
  box.querySelectorAll<SVGGElement>(".cb-go").forEach((g) => (g.onclick = () => (g.dataset.s ? hooks.open(g.dataset.s) : hooks.pick(g.dataset.k!))));
}

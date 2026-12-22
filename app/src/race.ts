// The ranking race (RACE): sectors in order of their change since a starting day, taken again and
// again up to now, so a line that crosses others upward is a sector on the climb.

import { api } from "./api";
import { ago, dateStr, esc } from "./fmt";
import { M, bindToolbar, keep, names, p1, save, toolbar } from "./markets";
import type { Hooks } from "./markets";
import type { Race } from "./types";

/** Weeks back, weeks between each count, and what to call it. */
const STRETCHES: [number, number, string][] = [[13, 1, "3 MONTHS"], [26, 2, "6 MONTHS"], [52, 4, "1 YEAR"], [99, 8, "2 YEARS"]];
let stretch = Math.min(3, Math.max(0, Number(localStorage.getItem("mm.race.stretch") ?? 2)));

const L = 196, R = 290, T = 26, B = 24;

function drawRace(box: HTMLElement, r: Race, pick: (s: string) => void) {
  const w = Math.max(620, box.clientWidth), h = Math.max(260, box.clientHeight), n = r.runners.length, k = r.times.length;
  const x = (i: number) => (k > 1 ? L + (i / (k - 1)) * (w - L - R) : w - R), gap = Math.min(64, (h - T - B) / n), y = (p: number) => T + (p - 0.5) * gap;
  const line = (p: number[]) => p.map((v, i) => { if (!i) return `M${x(0)} ${y(v)}`; const m = (x(i - 1) + x(i)) / 2; return `C${m} ${y(p[i - 1])} ${m} ${y(v)} ${x(i)} ${y(v)}`; }).join("");
  const short = (t: number) => new Date(t * 1000).toLocaleDateString("en-NZ", { day: "numeric", month: "short" });
  const every = Math.max(1, Math.ceil(64 / ((w - L - R) / Math.max(1, k - 1))));
  box.innerHTML = `<svg width="${w}" height="${h}" class="hl-svg rc">
    ${r.times.map((t, i) => `<line x1="${x(i)}" x2="${x(i)}" y1="${T - 4}" y2="${T + n * gap}" class="sw-grid"/>${(k - 1 - i) % every ? "" : `<text x="${x(i)}" y="${T - 10}" text-anchor="middle" class="ax">${i === k - 1 ? "now" : short(t)}</text>`}`).join("")}
    ${r.runners.map((s) => {
      const first = s.place[0], last = s.place[k - 1], up = first - last, cls = up > 0 ? "u" : up < 0 ? "d" : "s", strong = Math.abs(up) >= Math.max(3, n * 0.45) ? "strong" : "";
      return `<g class="rc-s ${cls} ${strong}" data-k="${esc(s.sector)}"><path class="rc-hit" d="${line(s.place)}"/><path class="rc-line" d="${line(s.place)}"/>
        ${s.place.map((p, i) => `<circle cx="${x(i)}" cy="${y(p)}" r="${i === k - 1 ? 6 : 3.5}"><title>${esc(s.sector)}, ${dateStr(r.times[i])}: place ${p}, ${p1(s.change[i])} since the start</title></circle>`).join("")}
        <text x="${L - 14}" y="${y(first) + 4}" text-anchor="end">${esc(s.sector)} <tspan class="rc-no">${first}</tspan></text>
        <text x="${w - R + 14}" y="${y(last) + 4}"><tspan class="rc-no">${last}</tspan> ${esc(s.sector)}</text><text x="${w - 46}" y="${y(last) + 4}" text-anchor="end" class="${s.change[k - 1] >= 0 ? "up" : "down"}">${p1(s.change[k - 1])}</text><text x="${w - 8}" y="${y(last) + 4}" text-anchor="end" class="rc-mv">${up ? `${up > 0 ? "▲" : "▼"}${Math.abs(up)}` : "="}</text></g>`;
    }).join("")}
    <text x="${L}" y="${Math.min(h - 6, T + n * gap + 16)}" class="ax">Each count is by change since ${dateStr(r.start)}. ▲▼ places gained or lost since the first count.</text></svg>`;
  const all = box.querySelectorAll<SVGGElement>(".rc-s");
  all.forEach((g) => {
    g.onmouseenter = () => all.forEach((o) => { o.classList.toggle("dim", o !== g); o.classList.toggle("on", o === g); });
    g.onmouseleave = () => all.forEach((o) => o.classList.remove("dim", "on"));
    g.onclick = () => pick(g.dataset.k!);
  });
}

export async function renderRacePage(el: HTMLElement, hooks: Hooks) {
  const list = (await names()).filter((n) => n.symbol !== "^SOX");
  if (!list.some((n) => n.symbol === M.market)) M.market = "^GSPC";
  const [weeks, step] = STRETCHES[stretch];
  el.innerHTML = `<div class="cg-page mk-page rc-page">${toolbar("race", list, false)}
    <div class="cg-bar"><span class="muted">OVER</span>${STRETCHES.map(([, , n], i) => `<button class="tool rc-st ${i === stretch ? "on" : ""}" data-i="${i}">${n}</button>`).join("")}</div>
    <div class="mk-body"><div class="empty">Working out sector paths… The first time takes up to half a minute.</div></div>
    <div class="cg-foot muted">Green lines climbed, orange ones slipped, and the bold ones moved the most places. Point at a line to follow it; click it for its companies. Uses today's companies and weights all the way back, so past figures look a little better than they were.</div></div>`;
  const again = () => renderRacePage(el, hooks);
  bindToolbar(el, hooks, again);
  el.querySelectorAll<HTMLButtonElement>(".rc-st").forEach((b) => (b.onclick = () => { stretch = Number(b.dataset.i); localStorage.setItem("mm.race.stretch", String(stretch)); again(); }));
  keep(el, ".rc-page", async () => {
    const v = await api.sectorRace(M.market, weeks, step);
    return () => {
      el.querySelector(".mk-sum")!.innerHTML = v.error ? `<span class="err">⚠ ${esc(v.error.slice(0, 90))}; showing prices from ${ago(v.quotes_at)}</span>` : `<b>${esc(v.label)}</b> <span class="muted">prices ${ago(v.quotes_at)}</span>`;
      const body = el.querySelector<HTMLElement>(".mk-body")!, r = v.race;
      if (!r) { body.innerHTML = `<div class="empty">Not enough history yet.</div>`; return; }
      const k = r.times.length - 1, by = [...r.runners].sort((a, b) => b.place[0] - b.place[k] - (a.place[0] - a.place[k])), best = by[0], worst = by[by.length - 1];
      body.innerHTML = `<section class="pane"><header><span class="code">RC</span><span class="title">${esc(v.label.toUpperCase())}: SECTORS CHANGING PLACES</span><span class="sp"></span><span class="muted">the companies together ${p1(r.market[k])} over the stretch</span></header><div class="hl-chart"></div></section>`;
      const chart = body.querySelector<HTMLElement>(".hl-chart")!, open = (s: string) => { M.sector = s; save(); hooks.show("sect"); };
      const draw = () => { if (chart.isConnected) drawRace(chart, r, open); };
      draw();
      new ResizeObserver(draw).observe(chart);
      const moved = (s: typeof best) => s.place[0] - s.place[k];
      hooks.setStatus(moved(best) > 0 ? `${best.sector} climbed ${moved(best)} place${moved(best) > 1 ? "s" : ""}, ${worst.sector} lost ${-moved(worst)}.` : "No sector changed places.");
    };
  }, hooks);
}

// Three pages beside Markets and Sectors. HEALTH: is a rise or fall shared by most companies or
// made by a few. ROT: which sectors are gaining or losing ground on their market. FIND: every
// company in every market, tried against a typed question.

import { api } from "./api";
import { ago, esc, pct, price } from "./fmt";
import { M, PERIOD_WORDS, bar, bare, bindTabs, bindToolbar, breadth, keep, money, names, p1, save, share, t1, tabs, toolbar, type Hooks } from "./markets";
import type { BreadthHistory, Corner, Facts, FindView, HealthRow, HealthView, RotationSector, RotationView } from "./types";

const whole = (x: number | null | undefined) => (x == null ? "—" : `${Math.round(x * 100)}%`);

// ── Lines over time ──────────────────────────────────────────────────────

interface Line { name: string; color: string; values: (number | null)[] }

/** Lines against dates, with their names at the right-hand end. Drawn at the box's own size. */
function lines(box: HTMLElement, weeks: number[], list: Line[], fmt: (x: number) => string, fixed?: [number, number], mid?: number) {
  const w = Math.max(260, box.clientWidth), h = Math.max(90, box.clientHeight);
  const L = 40, R = 118, T = 8, B = 18;
  const all = list.flatMap((l) => l.values).filter((x): x is number => x != null);
  if (!all.length || weeks.length < 2) { box.innerHTML = `<div class="empty">Not enough history yet.</div>`; return; }
  let [lo, hi] = fixed ?? [Math.min(...all), Math.max(...all)];
  if (hi - lo < 1e-9) { hi += 1; lo -= 1; }
  const x = (i: number) => L + (i / (weeks.length - 1)) * (w - L - R);
  const y = (v: number) => T + (1 - (v - lo) / (hi - lo)) * (h - T - B);
  const path = (v: (number | null)[]) => v.map((p, i) => (p == null ? "" : `${i && v[i - 1] != null ? "L" : "M"}${x(i).toFixed(1)} ${y(p).toFixed(1)}`)).join("");
  const step = Math.ceil(weeks.length / 6);
  const day = (t: number) => new Date(t * 1000).toLocaleDateString("en-NZ", { month: "short", year: "2-digit" });
  // Names at the end of each line, pushed apart when they would overlap.
  const ends = list.map((l) => ({ l, v: [...l.values].reverse().find((p) => p != null) ?? 0 })).sort((a, b) => b.v - a.v);
  let last = -99;
  const labels = ends.map(({ l, v }) => { const at = Math.max(y(v) + 4, last + 13); last = at; return `<text x="${w - R + 6}" y="${at}" fill="${l.color}" font-weight="600">${esc(l.name)} ${fmt(v)}</text>`; });
  box.innerHTML = `<svg width="${w}" height="${h}" class="hl-svg">
    ${[lo, (lo + hi) / 2, hi].map((v) => `<line x1="${L}" x2="${w - R}" y1="${y(v)}" y2="${y(v)}" stroke="var(--line)"/><text x="${L - 5}" y="${y(v) + 4}" text-anchor="end" class="ax">${fmt(v)}</text>`).join("")}
    ${mid != null ? `<line x1="${L}" x2="${w - R}" y1="${y(mid)}" y2="${y(mid)}" stroke="#9aa1aa" stroke-dasharray="3 3"/>` : ""}
    ${weeks.map((t, i) => (i % step === 0 && i < weeks.length - step / 2 ? `<text x="${x(i)}" y="${h - 4}" class="ax">${day(t)}</text>` : "")).join("")}
    ${list.map((l) => `<path d="${path(l.values)}" fill="none" stroke="${l.color}" stroke-width="1.6"/>`).join("")}${labels.join("")}
    <line class="hl-at" y1="${T}" y2="${h - B}" stroke="#14171a" stroke-opacity="0.35" visibility="hidden"/></svg><div class="hl-tip"></div>`;
  const at = box.querySelector<SVGLineElement>(".hl-at")!, tip = box.querySelector<HTMLElement>(".hl-tip")!;
  box.onmousemove = (e) => {
    const px = e.clientX - box.getBoundingClientRect().left;
    const i = Math.max(0, Math.min(weeks.length - 1, Math.round(((px - L) / (w - L - R)) * (weeks.length - 1))));
    at.setAttribute("x1", String(x(i))); at.setAttribute("x2", String(x(i))); at.setAttribute("visibility", "visible");
    tip.style.display = "block";
    tip.style.left = `${Math.min(x(i) + 8, w - 210)}px`;
    tip.innerHTML = `<b>${new Date(weeks[i] * 1000).toLocaleDateString("en-NZ", { day: "numeric", month: "short", year: "numeric" })}</b>${list.map((l) => `<div style="color:${l.color}">${esc(l.name)} ${l.values[i] == null ? "—" : fmt(l.values[i]!)}</div>`).join("")}`;
  };
  box.onmouseleave = () => { at.setAttribute("visibility", "hidden"); tip.style.display = "none"; };
}

// ── Health ───────────────────────────────────────────────────────────────

/** What the numbers add up to, in a sentence or two. */
function reading(v: HealthView): string {
  const r = v.row, when = PERIOD_WORDS[v.period];
  if (r.change == null || r.average == null) return "There are no price changes for this period.";
  const dir = r.change >= 0 ? "up" : "down";
  const out = [`The ${esc(r.label)} is ${dir} ${pct(Math.abs(r.change) * 100, 1).replace("+", "")} ${when}, and the average company is ${r.average >= 0 ? "up" : "down"} ${pct(Math.abs(r.average) * 100, 1).replace("+", "")}.`];
  if (v.leaders_points != null) out.push(`The ten companies that moved it most ${v.leaders_points >= 0 ? "added" : "took off"} ${Math.abs(v.leaders_points * 100).toFixed(1)} points: ${v.leaders.slice(0, 5).map(([s]) => esc(bare(s))).join(", ")} and five more.`);
  if (r.above200 != null) {
    const then = r.above200_then;
    const turn = then == null || Math.abs(r.above200 - then) < 0.05 ? "" : `, ${r.above200 > then ? "up" : "down"} from ${whole(then)} a quarter ago`;
    out.push(`${whole(r.above200)} of companies are above their 200-day average${turn}.`);
  }
  return out.join(" ");
}

const verdictTone = (v: string | null) => (!v ? "" : v.startsWith("Broad rise") ? "hl-good" : v.startsWith("Broad fall") ? "hl-bad" : v.startsWith("Narrow") ? "hl-warn" : "hl-mid");
const verdictTag = (v: string | null) => (v ? `<span class="hl-tag ${verdictTone(v)}">${esc(v)}</span>` : "—");

/** A 0-100% bar with its number. */
const gauge = (x: number | null) => (x == null ? "—" : `<span class="hl-g"><i style="width:${(x * 100).toFixed(0)}%"></i></span>${whole(x)}`);

function boardTable(rows: HealthRow[]): string {
  if (!rows.length) return `<div class="empty">Fills in as markets download.</div>`;
  return `<table class="t"><thead><tr><th>MARKET</th><th>READ</th><th class="num" title="The index's move">INDEX</th><th class="num" title="The plain average company">AVERAGE</th><th class="num">UP/DOWN</th><th class="num" title="Companies above their own 200-day average">ABOVE 200D</th><th class="num" title="Change in that share since a quarter ago, in percentage points">3M CHANGE</th><th class="num" title="Above their own 50-day average">ABOVE 50D</th><th class="num" title="Within 2% of the year's high">HIGHS</th><th class="num" title="Within 2% of the year's low">LOWS</th></tr></thead><tbody>
    ${rows.map((r) => `<tr class="click ${r.symbol === M.market ? "sel" : ""}" data-m="${esc(r.symbol)}" title="Prices ${ago(r.quotes_at)}"><td><b>${esc(r.label)}</b> <span class="muted">${r.count}</span></td><td>${verdictTag(r.verdict)}</td><td class="num ${t1(r.change)}">${p1(r.change)}</td><td class="num ${t1(r.average)}">${p1(r.average)}</td><td class="num">${breadth(r.up, r.down)}</td><td class="num">${gauge(r.above200)}</td><td class="num ${r.above200 != null && r.above200_then != null ? t1(r.above200 - r.above200_then) : ""}">${r.above200 != null && r.above200_then != null ? `${r.above200 >= r.above200_then ? "+" : "−"}${Math.abs(Math.round((r.above200 - r.above200_then) * 100))}` : "—"}</td><td class="num">${gauge(r.above50)}</td><td class="num">${r.highs || "—"}</td><td class="num">${r.lows || "—"}</td></tr>`).join("")}</tbody></table>`;
}

const drop = (h: BreadthHistory) => Math.max(0, h.above50.findIndex((x) => x != null));

export async function renderHealthPage(el: HTMLElement, hooks: Hooks) {
  const list = await names();
  el.innerHTML = `<div class="cg-page mk-page hl-page">${toolbar("health", list)}
    <div class="mk-body mk-half"><div class="empty">Counting companies… The first time takes up to half a minute.</div></div>
    <div class="cg-foot muted">Broad: at least 6 in 10 companies went the same way and the average company made most of the index's move. Narrow: fewer than half did, or the average company hardly moved. The lines use today's members and weights all the way back, so past years look a little better than they were.</div></div>`;
  const again = () => renderHealthPage(el, hooks);
  bindToolbar(el, hooks, again);
  keep(el, ".hl-page", async () => {
    const v = await api.marketHealth(M.market, M.period);
    const board = await api.healthBoard(M.period).catch(() => [] as HealthRow[]);
    return () => {
      const r = v.row, h = v.history, from = drop(h), cut = <T,>(x: T[]) => x.slice(from);
      el.querySelector(".mk-sum")!.innerHTML = `<b>${esc(r.label)}</b> ${verdictTag(r.verdict)} <span class="muted">${PERIOD_WORDS[v.period]}</span>${v.error ? ` <span class="err">⚠ ${esc(v.error.slice(0, 90))}; showing prices from ${ago(r.quotes_at)}</span>` : ""}`;
      const body = el.querySelector<HTMLElement>(".mk-body")!;
      body.innerHTML = `<div class="mk-col">
          <section class="pane mk-fit"><header><span class="code">HL</span><span class="title">${esc(r.label.toUpperCase())}: WHO IS TAKING PART</span></header><div class="hl-read">${reading(v)}</div></section>
          <section class="pane mk-grow"><header><span class="code">AB</span><span class="title">COMPANIES ABOVE THEIR AVERAGES</span><span class="sp"></span><span class="muted">share of all companies, by week</span></header><div class="hl-chart hl-a"></div></section>
          <section class="pane mk-grow"><header><span class="code">EQ</span><span class="title">THE INDEX AGAINST THE AVERAGE COMPANY</span><span class="sp"></span><span class="muted">both start at 100; a widening gap means a few big ones lead</span></header><div class="hl-chart hl-b"></div></section></div>
        <div class="mk-col">
          <section class="pane mk-grow"><header><span class="code">WM</span><span class="title">EVERY MARKET</span><span class="sp"></span><span class="muted">${PERIOD_WORDS[v.period]} · click one</span></header><div class="body" data-keep="board">${boardTable(board)}</div></section>
          <section class="pane mk-fit"><header><span class="code">SE</span><span class="title">${esc(r.label.toUpperCase())} BY SECTOR</span></header><div class="body" data-keep="sectors"><table class="t"><thead><tr><th>SECTOR</th><th class="num">CHANGE</th><th class="num">ABOVE 200D</th><th class="num">ABOVE 50D</th><th class="num">HIGHS</th><th class="num">LOWS</th></tr></thead><tbody>
            ${[...v.sectors].sort((a, b) => (b.above200 ?? -1) - (a.above200 ?? -1)).map((s) => `<tr class="click" data-k="${esc(s.sector)}" title="Open this sector"><td>${esc(s.sector)} <span class="muted">${s.count}</span></td><td class="num ${t1(s.change)}">${p1(s.change)}</td><td class="num">${gauge(s.above200)}</td><td class="num">${gauge(s.above50)}</td><td class="num">${s.highs || "—"}</td><td class="num">${s.lows || "—"}</td></tr>`).join("")}</tbody></table></div></section></div>`;
      const weeks = cut(h.weeks);
      const draw = () => {
        const a = body.querySelector<HTMLElement>(".hl-a"), b = body.querySelector<HTMLElement>(".hl-b");
        if (!a || !b) return;
        lines(a, weeks, [{ name: "200-day", color: "#1e3a8a", values: cut(h.above200) }, { name: "50-day", color: "#b45309", values: cut(h.above50) }], (x) => `${Math.round(x * 100)}%`, [0, 1], 0.5);
        const base = (v: number[]) => cut(v).map((x) => (x / (v[from] || 1)) * 100);
        lines(b, weeks, [{ name: "Index", color: "#1e3a8a", values: base(h.market) }, { name: "Average", color: "#b45309", values: base(h.equal) }], (x) => x.toFixed(0));
      };
      draw();
      new ResizeObserver(draw).observe(body.querySelector(".hl-a")!);
      body.querySelectorAll<HTMLElement>("tr[data-m]").forEach((r) => (r.onclick = () => { M.market = r.dataset.m!; save(); again(); }));
      body.querySelectorAll<HTMLElement>("tr[data-k]").forEach((r) => (r.onclick = () => { M.sector = r.dataset.k!; save(); hooks.show("sect"); }));
      hooks.setStatus(`${r.label}: ${r.verdict ?? "no reading"} ${PERIOD_WORDS[v.period]}.`);
    };
  }, hooks);
}

// ── Rotation ─────────────────────────────────────────────────────────────

const CORNER: Record<Corner, { color: string; what: string }> = {
  leading: { color: "#0a7a3d", what: "ahead of the market, and still gaining" },
  "catching up": { color: "#1d4ed8", what: "behind over the longer stretch, but gaining lately" },
  slipping: { color: "#b45309", what: "ahead over the longer stretch, but losing ground lately" },
  lagging: { color: "#c2410c", what: "behind, and still losing ground" },
};
const STRETCHES: [number, number, string][] = [[2, 6, "2 WEEKS / 6 WEEKS"], [4, 13, "1 MONTH / 3 MONTHS"], [13, 26, "3 MONTHS / 6 MONTHS"], [13, 50, "3 MONTHS / 1 YEAR"]];
let stretch = Math.min(3, Number(localStorage.getItem("mm.rot.stretch") ?? 1));
const weeksWord = (n: number) => (n === 4 ? "month" : n === 13 ? "3 months" : n === 26 ? "6 months" : n === 50 ? "year" : `${n} weeks`);

function rotationMap(box: HTMLElement, v: RotationView, pick: (s: string) => void) {
  const w = Math.max(320, box.clientWidth), h = Math.max(260, box.clientHeight), P = 34;
  // The last three weeks' tail shows for all; the whole of it when pointed at.
  const all = v.sectors.flatMap((s) => s.trail.slice(-4));
  if (!all.length) { box.innerHTML = `<div class="empty">Not enough history yet.</div>`; return; }
  const mx = Math.max(0.01, ...all.map((p) => Math.abs(p.long))) * 1.18, my = Math.max(0.01, ...all.map((p) => Math.abs(p.short))) * 1.12;
  const x = (a: number) => P + ((a + mx) / (2 * mx)) * (w - P - 10), y = (a: number) => 10 + (1 - (a + my) / (2 * my)) * (h - P - 10);
  const X0 = x(0), Y0 = y(0), right = w - 10, foot = h - P;
  const zone = (c: Corner, x1: number, y1: number, x2: number, y2: number, tx: number, ty: number, end: string) => `<rect x="${x1}" y="${y1}" width="${x2 - x1}" height="${y2 - y1}" fill="${CORNER[c].color}" fill-opacity="0.05"/><text x="${tx}" y="${ty}" text-anchor="${end}" fill="${CORNER[c].color}" font-weight="700">${c.toUpperCase()}</text>`;
  // Names beside each dot, moved down when two would sit on each other.
  const used: [number, number][] = [];
  const spots = [...v.sectors].sort((a, b) => b.trail[b.trail.length - 1].short - a.trail[a.trail.length - 1].short).map((s) => {
    const last = s.trail[s.trail.length - 1], px = x(last.long), py = y(last.short), color = CORNER[s.corner].color;
    const left = px > w - 150;
    let ty = py + 4;
    while (used.some(([ux, uy]) => Math.abs(ux - px) < 130 && Math.abs(uy - ty) < 12)) ty += 12;
    used.push([px, ty]);
    return `<g class="rot-s" data-k="${esc(s.sector)}"><polyline class="rot-full" points="${s.trail.map((p) => `${x(p.long).toFixed(1)},${y(p.short).toFixed(1)}`).join(" ")}" fill="none" stroke="${color}" stroke-width="1.5" stroke-opacity="0.6"/>
      <polyline points="${s.trail.slice(-4).map((p) => `${x(p.long).toFixed(1)},${y(p.short).toFixed(1)}`).join(" ")}" fill="none" stroke="${color}" stroke-width="1.5" stroke-opacity="0.45"/>
      ${s.trail.slice(0, -1).map((p, i) => `<circle class="${i < s.trail.length - 4 ? "rot-full" : ""}" cx="${x(p.long)}" cy="${y(p.short)}" r="${1.2 + i * 0.15}" fill="${color}" fill-opacity="0.45"/>`).join("")}
      <circle cx="${px}" cy="${py}" r="${4 + Math.sqrt(s.weight) * 9}" fill="${color}" fill-opacity="0.8" stroke="#fff"/><text x="${px + (left ? -9 : 9) + (left ? -1 : 1) * Math.sqrt(s.weight) * 9}" y="${ty}" text-anchor="${left ? "end" : "start"}">${esc(s.sector)}</text></g>`;
  });
  const tick = (v: number) => `${v > 0 ? "+" : v < 0 ? "−" : ""}${Math.abs(v * 100).toFixed(0)}%`;
  box.innerHTML = `<svg width="${w}" height="${h}" class="hl-svg rot-svg">
    ${zone("catching up", P, 10, X0, Y0, P + 6, 24, "start")}${zone("leading", X0, 10, right, Y0, right - 6, 24, "end")}${zone("lagging", P, Y0, X0, foot, P + 6, foot - 7, "start")}${zone("slipping", X0, Y0, right, foot, right - 6, foot - 7, "end")}
    <line x1="${X0}" x2="${X0}" y1="10" y2="${foot}" stroke="#9aa1aa"/><line x1="${P}" x2="${right}" y1="${Y0}" y2="${Y0}" stroke="#9aa1aa"/>
    ${[-0.75, -0.375, 0, 0.375, 0.75].map((f) => `<text x="${x(f * mx)}" y="${foot + 13}" text-anchor="middle" class="ax">${tick(f * mx)}</text><text x="${P - 4}" y="${y(f * my) + 4}" text-anchor="end" class="ax">${tick(f * my)}</text>`).join("")}
    <text x="${(P + right) / 2}" y="${h - 5}" text-anchor="middle" class="ax">behind ← against the market over ${weeksWord(v.long)} → ahead</text>${spots.join("")}</svg>`;
  box.querySelectorAll<SVGGElement>(".rot-s").forEach((g) => {
    g.onmouseenter = () => box.querySelectorAll(".rot-s").forEach((o) => o.classList.toggle("dim", o !== g));
    g.onmouseleave = () => box.querySelectorAll(".rot-s").forEach((o) => o.classList.remove("dim"));
    g.onclick = () => pick(g.dataset.k!);
  });
}

export async function renderRotationPage(el: HTMLElement, hooks: Hooks) {
  const list = (await names()).filter((n) => n.symbol !== "^SOX");
  if (!list.some((n) => n.symbol === M.market)) M.market = "^GSPC";
  const [short, long] = STRETCHES[stretch];
  el.innerHTML = `<div class="cg-page mk-page rot-page">${toolbar("rot", list, false)}
    <div class="cg-bar"><span class="muted">RECENT / LONGER</span>${STRETCHES.map(([, , n], i) => `<button class="tool rot-st ${i === stretch ? "on" : ""}" data-i="${i}">${n}</button>`).join("")}</div>
    <div class="mk-body rot-body"><div class="empty">Working out sector paths… The first time takes up to half a minute.</div></div>
    <div class="cg-foot muted">Each dot is a sector, bigger for more weight, with a tail showing its last three weeks (point at one for eight). Right of the middle: ahead of the market over the longer stretch. Above the middle: gaining on it lately. Sectors often go round clockwise, but nothing says the next step has to follow.</div></div>`;
  const again = () => renderRotationPage(el, hooks);
  bindToolbar(el, hooks, again);
  el.querySelectorAll<HTMLButtonElement>(".rot-st").forEach((b) => (b.onclick = () => { stretch = Number(b.dataset.i); localStorage.setItem("mm.rot.stretch", String(stretch)); again(); }));
  keep(el, ".rot-page", async () => {
    const v = await api.sectorRotation(M.market, short, long);
    return () => {
      const moved = v.sectors.filter((s) => s.was);
      const now = (s: RotationSector) => s.trail[s.trail.length - 1];
      const top = Math.max(...v.sectors.map((s) => Math.abs(now(s).long)), 0.001);
      const open = (k: string) => { M.sector = k; save(); hooks.show("sect"); };
      el.querySelector(".mk-sum")!.innerHTML = v.error ? `<span class="err">⚠ ${esc(v.error.slice(0, 90))}; showing prices from ${ago(v.quotes_at)}</span>` : `<b>${esc(v.label)}</b> <span class="muted">prices ${ago(v.quotes_at)}</span>`;
      const body = el.querySelector<HTMLElement>(".mk-body")!;
      body.innerHTML = `<section class="pane"><header><span class="code">RO</span><span class="title">${esc(v.label.toUpperCase())}: SECTOR ROTATION</span><span class="sp"></span><span class="muted">up = gaining over the last ${weeksWord(v.short)}</span></header><div class="hl-chart rot-map"></div></section>
        <div class="mk-col"><section class="pane mk-fit"><header><span class="code">CH</span><span class="title">CHANGED CORNER IN THE LAST MONTH</span></header><div class="hl-read">${moved.length ? moved.map((s) => `<div><b>${esc(s.sector)}</b> went from <span style="color:${CORNER[s.was!].color}">${s.was}</span> to <span style="color:${CORNER[s.corner].color}"><b>${s.corner}</b></span></div>`).join("") : "None did."}</div></section>
        <section class="pane mk-grow"><header><span class="code">SE</span><span class="title">SECTORS AGAINST THE MARKET</span><span class="sp"></span><span class="muted">click for its companies</span></header><div class="body" data-keep="rot"><table class="t"><thead><tr><th>SECTOR</th><th>CORNER</th><th class="num" title="Ahead of or behind the market">${weeksWord(v.long).toUpperCase()}</th><th class="num">LAST ${weeksWord(v.short).toUpperCase()}</th><th class="num">WEIGHT</th></tr></thead><tbody>
          ${v.sectors.map((s) => `<tr class="click" data-k="${esc(s.sector)}"><td><b>${esc(s.sector)}</b> <span class="muted">${s.count}</span></td><td title="${CORNER[s.corner].what}"><span style="color:${CORNER[s.corner].color};font-weight:700">${s.corner}</span></td><td class="num">${bar(now(s).long, top)}<span class="${t1(now(s).long)}">${p1(now(s).long)}</span></td><td class="num ${t1(now(s).short)}">${p1(now(s).short)}</td><td class="num">${share(s.weight)}</td></tr>`).join("")}</tbody></table></div></section></div>`;
      const map = body.querySelector<HTMLElement>(".rot-map")!;
      const draw = () => map.isConnected && rotationMap(map, v, open);
      draw();
      new ResizeObserver(draw).observe(map);
      body.querySelectorAll<HTMLElement>("tr[data-k]").forEach((r) => (r.onclick = () => open(r.dataset.k!)));
      hooks.setStatus(`${v.label}: ${v.sectors.filter((s) => s.corner === "leading").map((s) => s.sector).join(", ") || "no sector"} leading.`);
    };
  }, hooks);
}

// ── Finder ───────────────────────────────────────────────────────────────

const IDEAS: [string, string, string][] = [
  ["Steady income", "yield > 5, pe < 25, above 200d, sort yield", "Pays over 5% and the price is holding up"],
  ["Cheap and growing", "fpe < 15, growth > 15, buy, sort growth", "Low price for next financial year's expected profit, which is well above the last 12 months"],
  ["Strong and liked", "1Y > 30, above 200d, near high, buy, sort 1Y", "At a high after a strong year, and analysts still like it"],
  ["Out of favour", "near low, buy, value > 5b, sort 1Y", "Large companies near their year's low that analysts rate a buy"],
  ["Bouncing back", "1Y < 0, 1M > 10, above 50d, sort 1M", "Down over the year, up sharply this month"],
  ["Busy today", "volume > 3, sort volume", "Trading at over three times the usual volume"],
  ["Results this week", "results < 7, value > 5b, sort -results", "Large companies about to report"],
];
const WORDS: [string, string][] = [
  ["yield > 5", "dividends over a year, %"], ["pe < 20", "price against the last 12 months' profit"], ["fpe < 15", "price against next financial year's expected profit"], ["growth > 10", "that expected profit against the last 12 months, %"], ["pb < 2", "price against book value"], ["value > 10b", "company size in US dollars"],
  ["1M > 5", "change over 1D 1W 1M 3M 6M YTD 1Y 3Y 5Y, %"], ["above 200d", "above its 200-day average (or 50d)"], ["200d > 10", "more than 10% above it"], ["near high", "in the top 5% of its year's range (or near low)"], ["52w < 30", "place in the year's range, 0 to 100"],
  ["buy", "analysts' average is buy or better (or strong buy)"], ["volume > 2", "times its usual volume"], ["results < 14", "days to the next results"], ["sort yield", "largest first (sort -yield: smallest first)"],
];
const FCOLS: { key: string; head: string; help: string; cell: (f: Facts) => string; num?: boolean; sort?: string }[] = [
  { key: "symbol", head: "SYM", help: "Ticker", cell: (f) => `<b>${esc(f.symbol)}</b>` },
  { key: "name", head: "COMPANY", help: "Company", cell: (f) => esc(f.name) },
  { key: "market", head: "MARKET", help: "Markets it is in", cell: (f) => esc(f.markets.map((m) => m.replace(/ \(.*\)/, "")).join(", ")) },
  { key: "sector", head: "SECTOR", help: "Sector", cell: (f) => esc(f.sector) },
  { key: "price", head: "PRICE", help: "Latest price, in its own currency", num: true, cell: (f) => price(f.price), sort: "price" },
  ...[["1D", 0], ["1M", 2], ["3M", 3], ["1Y", 6]].map(([n, i]) => ({ key: String(n), head: String(n), help: `Change over ${n}`, num: true, cell: (f: Facts) => `<span class="${t1(f.changes[Number(i)])}">${p1(f.changes[Number(i)])}</span>`, sort: String(n) })),
  { key: "value", head: "VALUE US$", help: "What the company is worth, in US dollars", num: true, cell: (f) => money(f.value_usd, "USD"), sort: "value" },
  { key: "pe", head: "P/E", help: "Price against profit over the last 12 months", num: true, cell: (f) => f.pe?.toFixed(1) ?? "—", sort: "pe" },
  { key: "fpe", head: "FWD P/E", help: "Price against the profit analysts expect in the next financial year", num: true, cell: (f) => f.forward_pe?.toFixed(1) ?? "—", sort: "fpe" },
  { key: "growth", head: "GROWTH", help: "Profit per share expected in the next financial year against the last 12 months: one to two years ahead, not a yearly rate", num: true, cell: (f) => `<span class="${t1(f.growth)}">${p1(f.growth, 0)}</span>`, sort: "growth" },
  { key: "yield", head: "YIELD", help: "Dividends over a year against the price", num: true, cell: (f) => (f.dividend_yield ? share(f.dividend_yield) : "—"), sort: "yield" },
  { key: "52w", head: "52W", help: "Place between the year's low and high", cell: (f) => (f.place52 == null ? "—" : `<span class="mk-52"><i style="left:${(f.place52 * 100).toFixed(0)}%"></i></span>`), sort: "52w" },
  { key: "200d", head: "VS 200D", help: "Price against its 200-day average", num: true, cell: (f) => `<span class="${t1(f.vs200)}">${p1(f.vs200)}</span>`, sort: "200d" },
  { key: "volume", head: "VOL ×", help: "Today's volume against the usual", num: true, cell: (f) => f.volume_x?.toFixed(1) ?? "—", sort: "volume" },
  { key: "rating", head: "ANALYSTS", help: "Analysts' average view", cell: (f) => esc(f.rating_text ?? "—"), sort: "rating" },
  { key: "results", head: "RESULTS", help: "Days until the next results", num: true, cell: (f) => (f.results_days == null ? "—" : f.results_days < 1 ? "today" : `${Math.round(f.results_days)}d`), sort: "results" },
];

const saved = (): string[] => JSON.parse(localStorage.getItem("mm.find.saved") ?? "[]");
let asked = localStorage.getItem("mm.find.last") ?? IDEAS[0][1];

/** Ask the next FIND page something (FIND NZX, yield > 5). */
export function askFinder(q: string) {
  if (q.trim()) asked = q.trim();
}

export async function renderFindPage(el: HTMLElement, hooks: Hooks) {
  const list = await names();
  el.innerHTML = `<div class="cg-page mk-page fd-page"><div class="cg-bar">${tabs("find")}<span class="sep"></span><span class="fd-ideas"></span></div>
    <div class="cg-bar fd-ask"><b>FIND</b><input class="fd-q" spellcheck="false" placeholder="NZX 50, yield > 5, above 200d" value="${esc(asked)}"/><button class="tool on fd-go">SEARCH</button><button class="tool fd-save">SAVE</button><button class="tool fd-help">WORDS</button></div>
    <div class="fd-words" hidden></div><div class="fd-read muted"></div>
    <section class="pane fd-out"><div class="body"><div class="empty">Looking…</div></div></section>
    <div class="cg-foot muted"></div></div>`;
  bindTabs(el, hooks);
  const input = el.querySelector<HTMLInputElement>(".fd-q")!, out = el.querySelector<HTMLElement>(".fd-out .body")!;
  const add = (t: string) => { input.value = [input.value.trim().replace(/,$/, ""), t].filter(Boolean).join(", "); run(); };
  const drawIdeas = () => {
    const box = el.querySelector<HTMLElement>(".fd-ideas")!;
    box.innerHTML = `${IDEAS.map(([n, q, help]) => `<button class="tool" data-q="${esc(q)}" title="${esc(help)}: ${esc(q)}">${esc(n)}</button>`).join("")}${saved().map((q, i) => `<button class="tool fd-mine" data-q="${esc(q)}" title="Yours: ${esc(q)}">${esc(q.length > 34 ? q.slice(0, 32) + "…" : q)} <i data-x="${i}" title="Forget this search">✕</i></button>`).join("")}`;
    box.querySelectorAll<HTMLButtonElement>("button").forEach((b) => (b.onclick = (e) => {
      const x = (e.target as HTMLElement).dataset.x;
      if (x != null) { localStorage.setItem("mm.find.saved", JSON.stringify(saved().filter((_, i) => i !== Number(x)))); return drawIdeas(); }
      // An idea keeps the markets already picked.
      const chosen = input.value.split(",").map((s) => s.trim()).filter((s) => list.some((n) => n.label.toLowerCase() === s.toLowerCase()));
      input.value = b.classList.contains("fd-mine") ? b.dataset.q! : [...chosen, b.dataset.q!].join(", ");
      run();
    }));
  };
  const words = el.querySelector<HTMLElement>(".fd-words")!;
  words.innerHTML = `<div><span class="muted">Click to add. Separate with commas.</span></div><div>${list.map((n) => `<button class="tool" data-w="${esc(n.label)}">${esc(n.label)}</button>`).join("")}</div><div class="fd-grid">${WORDS.map(([w, h]) => `<span><button class="tool" data-w="${esc(w)}">${esc(w)}</button> <span class="muted">${esc(h)}</span></span>`).join("")}<span><button class="tool" data-w="tech">tech</button> <span class="muted">a sector, or any word in the name or industry</span></span></div>`;
  words.querySelectorAll<HTMLButtonElement>("button").forEach((b) => (b.onclick = () => add(b.dataset.w!)));
  el.querySelector<HTMLButtonElement>(".fd-help")!.onclick = () => { words.hidden = !words.hidden; };
  el.querySelector<HTMLButtonElement>(".fd-save")!.onclick = () => {
    const q = input.value.trim();
    if (q && !saved().includes(q)) { localStorage.setItem("mm.find.saved", JSON.stringify([...saved(), q].slice(-12))); drawIdeas(); }
  };
  let turn = 0;
  const run = async () => {
    const my = ++turn;
    asked = input.value.trim();
    localStorage.setItem("mm.find.last", asked);
    let v: FindView;
    try { v = await api.findIdeas(asked); } catch (e) { if (my === turn && out.isConnected) out.innerHTML = `<div class="empty">${esc(e)}</div>`; return; }
    if (my !== turn || !out.isConnected) return;
    el.querySelector(".fd-read")!.innerHTML = `<b>${v.found.toLocaleString()}</b> of ${v.of.toLocaleString()} companies: ${v.read.map(esc).join(" · ")}${v.found > v.rows.length ? ` · showing the first ${v.rows.length}` : ""}${v.problems.length ? ` <span class="err">Didn't understand: ${v.problems.map(esc).join(", ")}</span>` : ""}`;
    el.querySelector(".cg-foot")!.innerHTML = `${v.waiting.length ? `Still downloading: ${v.waiting.map(esc).join(", ")}. ` : ""}Prices are from each market's last download${v.oldest ? ` (oldest ${ago(v.oldest)})` : ""}, refreshed twice a day or when you open that market. A company with no figure for something you ask about is left out. A list to look into, not advice.`;
    const sort = /(?:^|,)\s*sort\s+(-?)([\w ]+?)\s*(?:,|$)/i.exec(asked);
    out.innerHTML = v.rows.length ? `<table class="t mk-members"><thead><tr>${FCOLS.map((c) => `<th class="${c.num ? "num" : ""} ${c.sort ? "mk-th" : ""}" data-k="${c.sort ?? ""}" title="${esc(c.help)}">${c.head}${c.sort && sort && sort[2].toLowerCase() === c.sort.toLowerCase() ? (sort[1] ? " ▴" : " ▾") : ""}</th>`).join("")}</tr></thead><tbody>
      ${v.rows.map((f) => `<tr class="click" data-s="${esc(f.symbol)}" title="${esc(f.name)}${f.industry ? ` · ${esc(f.industry)}` : ""}. Click for its chart; right-click for more">${FCOLS.map((c) => `<td class="${c.num ? "num" : ["name", "market", "sector"].includes(c.key) ? "name" : ""}">${c.cell(f)}</td>`).join("")}</tr>`).join("")}</tbody></table>` : `<div class="empty">${v.of ? "No company fits all of that. Take a condition out, or loosen one." : "The first markets are still downloading. Try again in a minute."}</div>`;
    out.querySelectorAll<HTMLElement>("tr[data-s]").forEach((r) => (r.onclick = () => hooks.openSymbol(r.dataset.s!)));
    out.querySelectorAll<HTMLElement>("th[data-k]").forEach((h) => (h.onclick = () => {
      if (!h.dataset.k) return;
      const flip = sort && sort[2].toLowerCase() === h.dataset.k.toLowerCase() && !sort[1];
      input.value = [...input.value.split(",").map((s) => s.trim()).filter((s) => s && !/^sort\s/i.test(s)), `sort ${flip ? "-" : ""}${h.dataset.k}`].join(", ");
      run();
    }));
    hooks.setStatus(`${v.found} companies found.`);
  };
  input.onkeydown = (e) => { if (e.key === "Enter") run(); };
  el.querySelector<HTMLButtonElement>(".fd-go")!.onclick = run;
  drawIdeas();
  run();
}


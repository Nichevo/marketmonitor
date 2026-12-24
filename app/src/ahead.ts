// Forecasts: the strip of switches under the chart studio's toolbar, the shaded range drawn on
// the chart, the FORECASTS box on the workspace and its full page. NEW is worked out from the
// latest price; WEEKLY is the one saved before each week began, with what happened over it.

import type { IPrimitivePaneRenderer, ISeriesPrimitive, Time, SeriesAttachedParameter } from "lightweight-charts";
import { api } from "./api";
import { esc, pct, price } from "./fmt";
import type { ChartForecast, ForecastPath, ForecastScores, ForecastTest, WeekGroup, WeekRow } from "./types";

export type Key = "range" | "blend" | "trend" | "growth" | "pull" | "similar" | "analysts" | "options";
export const METHODS: { key: Key; name: string; color: string; what: string; weekly: boolean }[] = [
  { key: "range", name: "LIKELY RANGE", color: "#64748b", what: "How far it usually gets, from how jumpy it is. Not which way", weekly: true },
  { key: "blend", name: "AVERAGE", color: "#14171a", what: "The average of trend, growth, pull back and look-alikes", weekly: true },
  { key: "trend", name: "TREND", color: "#1d4ed8", what: "The recent pace carries on", weekly: true },
  { key: "growth", name: "GROWTH", color: "#0f766e", what: "Its long-run average growth carries on", weekly: true },
  { key: "pull", name: "PULL BACK", color: "#a16207", what: "Drawn back to its own average of the last year", weekly: true },
  { key: "similar", name: "LOOK-ALIKES", color: "#7c3aed", what: "What followed the past stretches most like the last three months", weekly: true },
  { key: "analysts", name: "ANALYSTS", color: "#db2777", what: "On the way to analysts' price target a year from now", weekly: false },
  { key: "options", name: "OPTIONS", color: "#475569", what: "The move option buyers are paying for (US shares)", weekly: false },
];
const LINES = METHODS.filter((m) => m.weekly && m.key !== "range");
const meta = (k: string) => METHODS.find((m) => m.key === k)!;
const DAY = 86400;

/** The person's choices, kept on this PC. */
export const F: { on: boolean; mode: "new" | "weekly"; ahead: string; show: Key[] } = {
  on: false, mode: "new", ahead: "AUTO", show: ["range", "blend"],
  ...JSON.parse(localStorage.getItem("mm.fcast") ?? "{}"),
};
const save = () => localStorage.setItem("mm.fcast", JSON.stringify(F));

const p1 = (x: number | null | undefined) => pct(x == null ? null : x * 100, 1);
const whole = (x: number | null | undefined) => (x == null ? "—" : `${Math.round(x * 100)}%`);
const size = (x: number | null | undefined) => (x == null ? "—" : `${(x * 100).toFixed(1)}%`);
const tone = (x: number | null | undefined) => (x == null ? "" : x >= 0 ? "up" : "down");
export const dayStr = (d: number, year = false) => new Date(d * DAY * 1000).toLocaleDateString("en-NZ", { timeZone: "UTC", day: "numeric", month: "short", ...(year ? { year: "numeric" } : {}) });
const VERDICT: Record<string, [string, string]> = {
  better: ["closer than no change", "fa-good"], same: ["no better than no change", ""], worse: ["further off than no change", "fa-bad"], few: ["too few tries to say", "muted"],
};
const verdict = (v: string | null | undefined) => (v && VERDICT[v] ? `<span class="${VERDICT[v][1]}">${VERDICT[v][0]}</span>` : "");

/** Fills the space between two lines on the chart. */
export class Shade implements ISeriesPrimitive<Time> {
  private at: SeriesAttachedParameter<Time> | null = null;
  constructor(private pts: { time: Time; low: number; high: number }[], private color: string) {}
  attached(p: SeriesAttachedParameter<Time>) { this.at = p; }
  detached() { this.at = null; }
  updateAllViews() { /* places are read when drawing */ }
  paneViews() {
    return [{
      zOrder: () => "bottom" as const,
      renderer: () => ({
        draw: (target: Parameters<IPrimitivePaneRenderer["draw"]>[0]) => target.useBitmapCoordinateSpace(({ context: c, horizontalPixelRatio: h, verticalPixelRatio: v }) => {
          if (!this.at) return;
          const { chart, series } = this.at;
          const pts = this.pts.flatMap((p) => {
            const x = chart.timeScale().timeToCoordinate(p.time), a = series.priceToCoordinate(p.high), b = series.priceToCoordinate(p.low);
            return x == null || a == null || b == null ? [] : [[x * h, a * v, b * v]];
          });
          if (pts.length < 2) return;
          c.beginPath();
          pts.forEach(([x, a], i) => (i ? c.lineTo(x, a) : c.moveTo(x, a)));
          [...pts].reverse().forEach(([x, , b]) => c.lineTo(x, b));
          c.closePath();
          c.fillStyle = this.color;
          c.fill();
        }),
      }),
    }];
  }
}

// ── The strip under the toolbar ──────────────────────────────────────────

type StripHooks = { symbol: () => string; range: () => string; draw: (f: ChartForecast | null) => void; drawn: () => ChartForecast | null; setStatus: (m: string) => void; full: () => void };
let hooks: StripHooks | null = null;
let shown: ChartForecast | null = null;
let week: number | null = null;
let seq = 0;

const strip = () => document.querySelector<HTMLElement>(".fc-strip");

export function mountForecast(h: StripHooks) {
  hooks = h;
  shown = null;
  drawStrip();
}

export function toggleForecast(on = !F.on) {
  F.on = on;
  save();
  document.querySelector("#st-fc")?.classList.toggle("on", on);
  loadForecast();
}

/** Shows one saved week on the chart, or the newest. */
export function showWeek(monday: number | null) {
  F.on = true;
  F.mode = "weekly";
  week = monday;
  save();
  document.querySelector("#st-fc")?.classList.add("on");
}

/** How far ahead each chart can look. */
const aheads = (range: string) => (range === "1D" ? ["AUTO", "1W"] : ["5D", "1M"].includes(range) ? ["AUTO", "1W", "1M"] : ["3M", "6M", "YTD"].includes(range) ? ["AUTO", "1W", "1M", "3M", "6M", "1Y"] : ["AUTO", "1M", "3M", "6M", "1Y"]);
/** The choice made, or AUTO where this chart doesn't have it. */
const aheadFor = (range: string) => (aheads(range).includes(F.ahead) ? F.ahead : "AUTO");

/** Asks for the forecast the choices call for and draws it. `fresh` when the share changed. */
export async function loadForecast(fresh = false) {
  if (!hooks) return;
  const n = ++seq, h = hooks;
  if (fresh) shown = null;
  if (!F.on) { shown = null; h.draw(null); drawStrip(); return; }
  drawStrip();
  try {
    const ahead = aheadFor(h.range());
    const f = F.mode === "weekly"
      ? await api.weeklyForecast(h.symbol(), h.range(), week)
      : await api.chartForecast(h.symbol(), h.range(), ahead, F.show.includes("analysts"), F.show.includes("options"));
    if (n !== seq || h !== hooks) return;
    shown = f;
    h.draw(f);
  } catch (e) {
    if (n !== seq) return;
    shown = null;
    h.draw(null);
    h.setStatus(`No forecast for ${h.symbol()}: ${e}`);
  }
  drawStrip();
}

/** Forgets the week picked, when another share is opened. */
export const newShare = () => { week = null; };

function chip(m: (typeof METHODS)[number]): string {
  // The prices as they are on the chart, which may be in NZ dollars.
  const f = shown && (hooks?.drawn() ?? shown);
  const p = f?.paths.find((x) => x.key === m.key), why = f?.missing.find((x) => x[0] === m.key)?.[1];
  const on = F.show.includes(m.key), start = f?.start ?? 0;
  const mid = p?.mid.length ? p.mid[p.mid.length - 1] : null;
  const val = !on ? "" : mid != null ? ` <b class="${tone(mid / start - 1)}">${p1(mid / start - 1)}</b>`
    : p?.low.length ? ` <b>${price(p.low[p.low.length - 1])} to ${price(p.high[p.high.length - 1])}</b>` : why ? " <i>none</i>" : "";
  return `<button class="tool fc-chip ${on ? "sel" : ""}" data-m="${m.key}" style="--c:${m.color}" title="${esc(`${m.what}.${why ? ` ${why}` : ""}${p?.test ? ` ${testWords(p.test, shown!.ahead)}` : ""}`)}"><i class="fc-sw"></i>${m.name}${val}</button>`;
}

function testWords(t: ForecastTest, ahead: number): string {
  if (t.inside != null) return `Tried ${t.tries} times on its own past, ${ahead} trading days ahead: it ended inside ${whole(t.inside)} of the time.`;
  return `Tried ${t.tries} times on its own past, ${ahead} trading days ahead: ${size(t.miss)} out on average, against ${size(t.miss_still)} for saying it won't move.`;
}

function drawStrip() {
  const el = strip();
  if (!el) return;
  el.style.display = F.on ? "" : "none";
  if (!F.on) { el.innerHTML = ""; return; }
  const weekly = F.mode === "weekly", w = shown?.week;
  const range = hooks?.range() ?? "";
  // One day ahead there is only the range.
  const day = !weekly && range === "1D" && aheadFor(range) === "AUTO";
  const list = METHODS.filter((m) => (day ? m.key === "range" : m.weekly || !weekly));
  el.innerHTML = `<button class="tool ${weekly ? "" : "on"}" data-mode="new" title="Worked out now, from the latest price">NEW</button><button class="tool ${weekly ? "on" : ""}" data-mode="weekly" title="The forecast saved before the week began, with what happened drawn over it">WEEKLY</button>
    <span class="sep"></span>
    ${weekly
      ? `<button class="tool" data-step="-1" title="The week before"${w?.older ? "" : " disabled"}>◂</button><span class="fc-week">${w ? `Week of ${dayStr(w.monday, true)}` : "…"}</span><button class="tool" data-step="1" title="The week after"${w?.newer ? "" : " disabled"}>▸</button>${w ? `<span class="muted" title="${w.made_ahead ? `Saved ${new Date(w.made_at * 1000).toLocaleString("en-NZ")}` : "Worked out afterwards, using only the prices known before that week"}">${w.made_ahead ? "made ahead" : "worked out later"}</span>${w.real != null ? `<span>${w.finished ? "it did" : "so far"} <b class="${tone(w.real)}">${p1(w.real)}</b></span>` : ""}` : ""}`
      : `<span class="muted">AHEAD</span>${aheads(range).map((a) => `<button class="tool ${aheadFor(range) === a ? "on" : ""}" data-a="${a}" ${a === "AUTO" ? `title="${day ? "The rest of the day" : ["5D", "1M"].includes(range) ? "A week" : "To suit the chart: 1M on 3M, 3M up to 1Y, then 1Y"}"` : ""}>${a}</button>`).join("")}`}
    <span class="sep"></span>${list.map(chip).join("")}
    <span class="sep"></span><button class="tool" data-how title="How each one works, and how it did on this share's own past">HOW GOOD?</button><button class="tool" data-full title="Every saved weekly forecast and how it did (ACCURACY)">RECORD</button>
    ${shown?.note ? `<span class="fc-note">${esc(shown.note)}</span>` : ""}`;
  el.querySelectorAll<HTMLButtonElement>("[data-mode]").forEach((b) => (b.onclick = () => { F.mode = b.dataset.mode as "new" | "weekly"; save(); shown = null; loadForecast(); }));
  el.querySelectorAll<HTMLButtonElement>("[data-a]").forEach((b) => (b.onclick = () => { F.ahead = b.dataset.a!; save(); loadForecast(); }));
  el.querySelectorAll<HTMLButtonElement>("[data-step]").forEach((b) => (b.onclick = () => { if (shown?.week) { week = shown.week.monday + 7 * Number(b.dataset.step); loadForecast(); } }));
  el.querySelectorAll<HTMLButtonElement>("[data-m]").forEach((b) => (b.onclick = () => {
    const k = b.dataset.m as Key, on = !F.show.includes(k);
    F.show = on ? [...F.show, k] : F.show.filter((x) => x !== k);
    save();
    // Only these two may need a download; the rest are already here.
    if (on && (k === "analysts" || k === "options") && !shown?.paths.some((p) => p.key === k)) loadForecast();
    else { hooks?.draw(shown); drawStrip(); }
  }));
  el.querySelector<HTMLButtonElement>("[data-how]")!.onclick = (e) => howMenu(e);
  el.querySelector<HTMLButtonElement>("[data-full]")!.onclick = () => hooks?.full();
}

/** Every method in words, with its record on this share. */
function howMenu(ev: MouseEvent) {
  ev.stopPropagation();
  document.querySelector(".fc-how")?.remove();
  const f = shown;
  if (!f || !f.paths.length) return;
  const m = document.createElement("div");
  m.className = "ctx fc-how";
  const row = (p: ForecastPath) => {
    const x = meta(p.key), t = p.test;
    return `<tr><td><i class="fc-sw" style="--c:${x.color}"></i><b>${x.name}</b></td><td class="fc-words">${esc(p.how)}</td><td class="num">${t ? (t.inside != null ? `inside ${whole(t.inside)}` : size(t.miss)) : "—"}</td><td class="num">${t?.miss_still != null ? size(t.miss_still) : "—"}</td><td>${t ? (t.inside != null ? `<span class="muted">should be about 80%</span>` : verdict(t.verdict)) : `<span class="muted">${f.week ? "see RECORD" : "no past ones to check"}</span>`}</td></tr>`;
  };
  const tries = f.paths.find((p) => p.test)?.test;
  m.innerHTML = `<div class="ctx-h">${esc(f.symbol)}: ${f.week ? `the week of ${dayStr(f.week.monday)}` : f.ahead === 1 ? "one trading day" : `${f.ahead} trading days ahead`}</div>
    <table class="t"><thead><tr><th>METHOD</th><th>HOW</th><th class="num" title="How far out it was on average, when tried on this share's own past">USUAL MISS</th><th class="num" title="How far out you would have been by saying the price won't move">NO CHANGE</th><th>READ</th></tr></thead><tbody>${f.paths.map(row).join("")}
    ${f.missing.map(([k, why]) => `<tr class="muted"><td>${meta(k).name}</td><td class="fc-words" colspan="4">${esc(why)}</td></tr>`).join("")}</tbody></table>
    <div class="fc-foot muted">${tries ? `Each was tried ${tries.tries} times on up to 15 years of this share's own prices, using only what was known at the time. ` : ""}Prices are mostly unpredictable: a line that has not beaten "no change" is a picture of an idea, not a guide.</div>`;
  document.body.appendChild(m);
  const r = (ev.target as HTMLElement).getBoundingClientRect(), b = m.getBoundingClientRect();
  m.style.left = `${Math.max(4, Math.min(r.left, innerWidth - b.width - 6))}px`;
  m.style.top = `${Math.max(4, Math.min(r.bottom + 2, innerHeight - b.height - 6))}px`;
  m.onclick = (e) => e.stopPropagation();
  setTimeout(() => document.addEventListener("click", () => m.remove(), { once: true }), 0);
}

// ── The saved weeks and how they did ─────────────────────────────────────

const nameOf = (k: string) => `<i class="fc-sw" style="--c:${meta(k).color}"></i>${meta(k).name}`;

/** The box's first line: how far out the average of the methods has been, and the range. */
function boxLine(s: ForecastScores): string {
  const t = s.methods.find((x) => x[0] === "blend")?.[1];
  return t ? `<div class="fa-n" title="${esc(counts(s))}">Usually <b>${size(t.miss)}</b> out, no change <b>${size(t.miss_still)}</b> · in range <b>${whole(s.inside)}</b> <span class="muted">of ${s.tries}</span></div>` : "";
}

/** The same in the box's space: the no-change miss as a line of its own to compare with. */
function methodTableSmall(s: ForecastScores): string {
  if (!s.tries) return "";
  const read: Record<string, string> = { better: "better", same: "no better", worse: "worse", few: "too few" };
  const rows = LINES.flatMap((m) => { const x = s.methods.find((y) => y[0] === m.key); return x ? [{ m, t: x[1] }] : []; });
  return `<table class="t fa-m"><thead><tr><th>METHOD</th><th class="num" title="How far out it was, on average">MISS</th><th class="num" title="How often it had the direction right. A coin gets half">WAY</th><th title="Against saying the price won't move">READ</th></tr></thead><tbody>${rows.map(({ m, t }) => `<tr title="${esc(m.what)}. ${t.tries} forecasts over ${t.weeks} weeks: ${VERDICT[t.verdict]?.[0] ?? ""}"><td>${nameOf(m.key)}</td><td class="num"><b>${size(t.miss)}</b></td><td class="num">${whole(t.right_way)}</td><td class="${VERDICT[t.verdict]?.[1] ?? ""}">${read[t.verdict] ?? ""}</td></tr>`).join("")}
    ${rows.length ? `<tr class="muted" title="How far out you would have been by saying the price won't move"><td>No change</td><td class="num">${size(rows[0].t.miss_still)}</td><td></td><td></td></tr>` : ""}
    <tr title="Ended inside the likely range; it should be about 80%"><td>${nameOf("range")}</td><td class="num"><b>${whole(s.inside)}</b></td><td colspan="2" class="muted">inside, aim 80%</td></tr></tbody></table>`;
}

function methodTable(s: ForecastScores): string {
  if (!s.tries) return "";
  const head = `<tr><th>METHOD</th><th class="num" title="How far out it was, on average">USUAL MISS</th><th class="num" title="How far out you would have been by saying the price won't move">NO CHANGE</th><th class="num" title="How often it had the direction right. A coin gets half">RIGHT WAY</th><th>READ</th></tr>`;
  const order = LINES.map((m) => s.methods.find((x) => x[0] === m.key)).filter((x) => x != null);
  return `<table class="t fa-m"><thead>${head}</thead><tbody>${order.map(([k, t]) => `<tr title="${esc(meta(k).what)}. ${t.tries} forecasts over ${t.weeks} weeks"><td>${nameOf(k)}</td><td class="num"><b>${size(t.miss)}</b></td><td class="num">${size(t.miss_still)}</td><td class="num">${whole(t.right_way)}</td><td>${verdict(t.verdict)}</td></tr>`).join("")}
    <tr title="${esc(meta("range").what)}"><td>${nameOf("range")}</td><td class="num" colspan="3">ended inside <b>${whole(s.inside)}</b></td><td class="muted">should be about 80%</td></tr></tbody></table>`;
}

const madeMark = (ahead: boolean) => (ahead ? `<span class="fa-a" title="Saved before the week began">●</span>` : `<span class="muted" title="Worked out afterwards, using only the prices known before that week">○</span>`);

/** Where the week ended within (or outside) the range that was forecast. */
function rangeBar(r: WeekRow): string {
  const top = Math.max(Math.abs(r.low), Math.abs(r.high), Math.abs(r.real ?? 0)) * 1.1 || 1, x = (v: number) => ((v + top) / (2 * top)) * 100;
  const said = r.said.blend;
  return `<span class="fa-r" title="Shaded: the likely range, ${p1(r.low)} to ${p1(r.high)}. Line: the average of the methods. Dot: what happened"><i class="b" style="left:${x(r.low)}%;width:${x(r.high) - x(r.low)}%"></i>${said != null ? `<i class="s" style="left:${x(said)}%"></i>` : ""}${r.real != null ? `<i class="d ${r.inside === false ? "out" : ""}" style="left:${x(r.real)}%"></i>` : ""}</span>`;
}

function weekRows(rows: WeekRow[], full: boolean): string {
  const cols = full ? LINES : LINES.filter((m) => m.key === "blend");
  return `<table class="t fa-w"><thead><tr><th>WEEK OF</th><th></th>${cols.map((m) => `<th class="num" title="${esc(m.what)}">${full ? m.name : "SAID"}</th>`).join("")}<th class="num">IT DID</th><th>RANGE</th></tr></thead><tbody>${rows.map((r) => {
    // The method nearest to what happened that week.
    const best = full && r.finished && r.real != null ? cols.map((m) => m.key).filter((k) => r.said[k] != null).sort((a, b) => Math.abs(r.said[a] - r.real!) - Math.abs(r.said[b] - r.real!))[0] : "";
    return `<tr class="click" data-w="${r.week}" title="Show this week on the chart"><td>${dayStr(r.week, full)}</td><td>${madeMark(r.ahead)}</td>${cols.map((m) => `<td class="num ${tone(r.said[m.key])} ${best === m.key ? "fa-best" : ""}">${r.said[m.key] == null ? "—" : p1(r.said[m.key])}</td>`).join("")}<td class="num ${tone(r.real)}">${r.real == null ? `<span class="muted">to come</span>` : r.finished ? `<b>${p1(r.real)}</b>` : `${p1(r.real)} <span class="muted">so far</span>`}</td><td>${rangeBar(r)}</td></tr>`;
  }).join("")}</tbody></table>`;
}

function groupTable(list: WeekGroup[], first: string, share: boolean): string {
  if (!list.length) return "";
  return `<table class="t fa-g"><thead><tr><th>${first}</th><th class="num">${share ? "WEEKS" : "SHARES"}</th>${LINES.map((m) => `<th class="num" title="Usual miss. ${esc(m.what)}">${m.name}</th>`).join("")}<th class="num" title="Usual miss of saying the price won't move">NO CHANGE</th><th class="num" title="Ended inside the likely range">IN RANGE</th></tr></thead><tbody>${list.map((g) => {
    const best = Math.min(g.still, ...LINES.map((m) => g.miss[m.key] ?? Infinity));
    return `<tr ${share ? `class="click" data-s="${esc(g.symbol)}" title="Open its record"` : `title="${g.ahead} of ${g.tries} made ahead"`}><td>${share ? `<b>${esc(g.symbol)}</b> <span class="muted">${esc(g.name === g.symbol ? "" : g.name)}</span>` : dayStr(g.week, true)}</td><td class="num muted">${g.tries}</td>${LINES.map((m) => `<td class="num ${g.miss[m.key] === best ? "fa-best" : ""}">${size(g.miss[m.key])}</td>`).join("")}<td class="num ${g.still === best ? "fa-best" : ""}">${size(g.still)}</td><td class="num">${whole(g.inside)}</td></tr>`;
  }).join("")}</tbody></table>`;
}

/** Each week across many shares, for the box: the average line's miss beside no change. */
const weekSmall = (list: WeekGroup[]) => `<table class="t"><thead><tr><th>WEEK OF</th><th class="num">SHARES</th><th class="num" title="Usual miss of the average of the methods">AVERAGE</th><th class="num" title="Usual miss of saying the price won't move">NO CHANGE</th><th class="num" title="Ended inside the likely range">IN RANGE</th></tr></thead><tbody>${list.map((g) => `<tr title="${g.ahead} of ${g.tries} made ahead"><td>${dayStr(g.week)}</td><td class="num muted">${g.tries}</td><td class="num">${size(g.miss.blend)}</td><td class="num">${size(g.still)}</td><td class="num">${whole(g.inside)}</td></tr>`).join("")}</tbody></table>`;

const counts = (s: ForecastScores) => `${s.tries} finished weekly forecast${s.tries === 1 ? "" : "s"}: ${s.ahead} made ahead ●, ${s.tries - s.ahead} worked out later ○`;
const none = (aheadOnly: boolean) => `<div class="empty">${aheadOnly ? "No finished week was forecast ahead yet. The first is scored the weekend after it was made." : "No weekly forecasts yet. They fill in by themselves a few minutes after starting, for anything with about two years of daily prices."}</div>`;

type BoxHooks = { openSymbol: (s: string) => void; showWeek: (symbol: string, w: number) => void; full: () => void };
let boxTab = localStorage.getItem("mm.fa.box") ?? "this";
/** Trading days into the week it is measured, null for all of it. Shared with the full page. */
let after: number | null = JSON.parse(localStorage.getItem("mm.fa.after") ?? "null");
const AFTER: [number | null, string, string][] = [[1, "1 DAY", "Measured after the week's first trading day"], [3, "3 DAYS", "Measured after three trading days"], [null, "WEEK", "Measured at the end of the week"]];
const afterButtons = () => AFTER.map(([d, l, t]) => `<button class="tool ${after === d ? "on" : ""}" data-after="${d ?? ""}" title="${t}">${l}</button>`).join("");
const onAfter = (el: HTMLElement, again: () => void) => el.querySelectorAll<HTMLButtonElement>("[data-after]").forEach((b) => (b.onclick = (e) => {
  e.stopPropagation();
  after = b.dataset.after ? Number(b.dataset.after) : null;
  localStorage.setItem("mm.fa.after", JSON.stringify(after));
  again();
}));

/** What to keep score of: groups of shares, a market's members, or one share of the watchlists. */
function chooser(s: ForecastScores | null, now: string, first: [string, string][]): string {
  const opt = (v: string, l: string) => `<option value="${esc(v)}" ${v === now ? "selected" : ""}>${esc(l)}</option>`;
  const top: [string, string][] = [...first, ["watch", "Watchlist"], ["all", s ? `Everything (${s.everything})` : "Everything"]];
  const markets = (s?.choices ?? []).map((c): [string, string] => [c.scope, `${c.name} (${c.shares})`]), shares = (s?.watched ?? []).map(([k, n]): [string, string] => [k, n === k ? k : `${k} ${n}`]);
  // The one chosen, until the lists are here.
  const known = [...top, ...markets, ...shares].some((x) => x[0] === now);
  return `<select class="fa-pick" title="Which shares to keep score of">${top.map((x) => opt(...x)).join("")}${known ? "" : opt(now, now.replace(/^mk:/, ""))}
    ${markets.length ? `<optgroup label="Shares in">${markets.map((x) => opt(...x)).join("")}</optgroup>` : ""}${shares.length ? `<optgroup label="One share">${shares.map((x) => opt(...x)).join("")}</optgroup>` : ""}</select>`;
}

/** The FORECASTS box: this share's weeks, or how the methods did across the watchlists. */
export async function renderForecastBox(pane: HTMLElement, symbol: string, h: BoxHooks) {
  const body = pane.querySelector<HTMLElement>(":scope > .body")!;
  if (!body.querySelector(".fa-bar")) body.innerHTML = `<div class="fa-bar"></div><div class="fa-in"></div>`;
  const head = body.querySelector<HTMLElement>(".fa-bar")!, list = body.querySelector<HTMLElement>(".fa-in")!, again = () => renderForecastBox(pane, symbol, h);
  const drawHead = (s: ForecastScores | null) => {
    head.innerHTML = `${chooser(s, boxTab, [["this", `On the chart: ${symbol}`]])}<span class="muted">AFTER</span>${afterButtons()}`;
    head.querySelector<HTMLSelectElement>("select")!.onchange = (e) => { boxTab = (e.target as HTMLSelectElement).value; localStorage.setItem("mm.fa.box", boxTab); again(); };
    onAfter(head, again);
  };
  // The lists stay as they were until the new answer, so the box doesn't flicker.
  if (!head.querySelector("select") || pane.dataset.for !== symbol) drawHead(null);
  const was = `${boxTab} ${after}`, share = boxTab === "this" ? symbol : boxTab;
  pane.dataset.for = symbol;
  let s: ForecastScores;
  try { s = await api.forecastScores(share, false, after); } catch (e) { if (list.isConnected) list.innerHTML = `<div class="empty">${esc(e)}</div>`; return; }
  // Another share or choice was picked meanwhile.
  if (!list.isConnected || was !== `${boxTab} ${after}` || pane.dataset.for !== symbol) return;
  drawHead(s);
  list.innerHTML = s.tries || s.rows.length
    ? `${boxLine(s)}<div class="fa-box"><div>${s.symbol ? weekRows(s.rows, false) : weekSmall(s.weeks)}</div><div>${methodTableSmall(s)}</div></div>`
    : none(false);
  list.querySelectorAll<HTMLElement>("tr[data-w]").forEach((r) => (r.onclick = () => h.showWeek(s.symbol, Number(r.dataset.w))));
}

/** Shares listed at once on the page. */
const MOST = 400;
let scope = "watch", aheadOnly = false;
/** Opens the page on one share (ACCURACY NVDA), or as it was last left. */
export const setScope = (s: string) => { scope = s; };

export async function renderAccuracy(el: HTMLElement, h: { openSymbol: (s: string) => void; showWeek: (symbol: string, w: number) => void; setStatus: (m: string) => void }) {
  const again = () => renderAccuracy(el, h).catch((e) => h.setStatus(String(e)));
  const one = scope !== "watch" && scope !== "all" && !scope.startsWith("mk:");
  el.innerHTML = `<div class="full fa-page"><section class="pane grow"><header><span class="code">FA</span><span class="title">FORECAST RECORD</span><span class="sp"></span>
      <span class="fa-choose">${chooser(null, scope, [])}</span>${one ? `<button data-chart>CHART</button>` : ""}<span class="muted">AFTER</span>${afterButtons()}
      <button class="tool ${aheadOnly ? "on" : ""}" data-only title="Leave out the weeks worked out afterwards">MADE AHEAD ONLY</button></header>
    <div class="body"><div class="empty">Adding up…</div></div></section></div>`;
  const choose = () => { el.querySelector<HTMLSelectElement>(".fa-choose select")!.onchange = (e) => { scope = (e.target as HTMLSelectElement).value; again(); }; };
  choose();
  onAfter(el, again);
  el.querySelector<HTMLButtonElement>("[data-only]")!.onclick = () => { aheadOnly = !aheadOnly; again(); };
  const ch = el.querySelector<HTMLButtonElement>("[data-chart]");
  if (ch) ch.onclick = () => h.openSymbol(scope);
  const was = `${scope} ${aheadOnly} ${after}`, body = el.querySelector<HTMLElement>(".body")!;
  const s = await api.forecastScores(scope, aheadOnly, after);
  if (!body.isConnected || was !== `${scope} ${aheadOnly} ${after}`) return;
  el.querySelector<HTMLElement>(".fa-choose")!.innerHTML = chooser(s, scope, []);
  choose();
  if (!s.tries && !s.rows.length) { body.innerHTML = none(aheadOnly); return; }
  body.innerHTML = `<div class="fa-top"><div>${s.tries ? methodTable(s) : none(aheadOnly)}</div><div class="fa-say">
      <p><b>${one ? `${esc(s.name)}` : scope === "watch" ? "Your watchlist shares" : scope === "all" ? "Everything with prices kept" : `Shares in ${esc(s.choices.find((c) => c.scope === scope)?.name ?? scope.slice(3))}`}</b>. ${counts(s)}.</p>
      <p>Each weekend a forecast of the coming week is saved for every share whose prices are kept, before its market opens, and never changed. ${after == null ? "When the week is over it is measured against the last close." : `Here it is measured after ${after === 1 ? "the first trading day" : `${after} trading days`}.`} So there is something to look at from the start, the past year was worked out afterwards, using only the prices known before each week.</p>
      <p>A method is only called closer or further off than "no change" when the gap is bigger than luck would explain over that many weeks. In a single week most of what a share does is noise, so expect most to read "no better".</p></div></div>
    ${one ? `<h4>WEEK BY WEEK <span class="muted">move each method gave, and what it did; nearest in bold box</span></h4>${weekRows(s.rows, true)}`
      : `<div class="fa-two"><div><h4>BY WEEK <span class="muted">usual miss, smallest boxed</span></h4>${groupTable(s.weeks, "WEEK OF", false)}</div><div><h4>BY SHARE <span class="muted">click for its weeks${s.shares.length > MOST ? ` · the first ${MOST} of ${s.shares.length}` : ""}</span></h4>${groupTable(s.shares.slice(0, MOST), "SHARE", true)}</div></div>`}`;
  body.querySelectorAll<HTMLElement>("tr[data-s]").forEach((r) => (r.onclick = () => { scope = r.dataset.s!; again(); }));
  body.querySelectorAll<HTMLElement>("tr[data-w]").forEach((r) => (r.onclick = () => h.showWeek(scope, Number(r.dataset.w))));
  h.setStatus(counts(s));
}

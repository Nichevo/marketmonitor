// The Economy page (F12), in five views of the same figures. BRIEF: where things stand in a few
// lines, what you might have missed, and the key figures. FIGURES: every indicator as a tile.
// COMPARE: eight economies side by side. BANKS: the central banks. MAP: the world (world.ts). Clicking any figure charts its whole history; a second
// one can be drawn with it. BRIEF and FIGURES also show the country's recent releases against
// forecast, with how its currency and share market moved that day, and what is coming up.

import {
  ColorType, CrosshairMode, HistogramSeries, LineSeries, LineStyle, LineType, createChart,
  type IChartApi, type ISeriesApi, type SeriesType, type Time,
} from "lightweight-charts";
import { api } from "./api";
import { esc, miniChart, pct } from "./fmt";
import { dayLabel, nzTime } from "./calendar";
import { openRelease } from "./release";
import { renderWorld } from "./world";
import type { BanksPage, CentralBank, CompareRow, EconBrief, EconHistory, EconItem, EconRelease, EconSummary, EconTile, EconomyPage } from "./types";

const COUNTRIES: [string, string][] = [["NZ", "New Zealand"], ["US", "United States"], ["AU", "Australia"], ["EU", "Euro area"], ["GB", "United Kingdom"], ["JP", "Japan"], ["CN", "China"], ["CA", "Canada"]];
const RANGES: [string, number][] = [["2Y", 2], ["5Y", 5], ["10Y", 10], ["20Y", 20], ["MAX", 0]];
const GROUPS = ["Rates", "Prices", "Jobs and growth", "Mood and spending", "Housing, trade and debt"];
const VIEWS: [View, string][] = [["brief", "BRIEF"], ["figures", "FIGURES"], ["compare", "COMPARE"], ["banks", "BANKS"], ["map", "MAP"]];
const short = (country: string) => (country === "GB" ? "UK" : country);
const C = { navy: "#1e3a8a", amber: "#b45309", muted: "#5b6470", grid: "#eceee9", line: "#d0d4cc", up: "#0a7a3d", down: "#c2410c" };

type View = "brief" | "figures" | "compare" | "banks" | "map";
interface State { view: View; country: string; key: string; compare: string; range: string }

function load(): State {
  const d: State = { view: "brief", country: "NZ", key: "", compare: "", range: "10Y" };
  try { return { ...d, ...JSON.parse(localStorage.getItem("mm.eco") ?? "{}") }; } catch { return d; }
}
const save = (s: State) => localStorage.setItem("mm.eco", JSON.stringify(s));

/** 2.63 -> "2.63%", 142 -> "142k", 71.2 -> "71.2". */
export function fmtValue(v: number | null | undefined, unit: string): string {
  if (v == null || !Number.isFinite(v)) return "–";
  if (unit === "k") return `${Math.round(v).toLocaleString("en-NZ")}k`;
  const digits = Math.abs(v) >= 100 ? 0 : Math.abs(v) >= 10 ? 1 : 2;
  return `${v.toFixed(digits)}${unit}`;
}

/** The change since the last figure: "▲ 0.25" (points, not percent). */
function fmtChange(c: number | null, unit: string): string {
  if (c == null) return "";
  if (Math.abs(c) < 1e-9) return `<span class="muted">unchanged</span>`;
  const v = unit === "k" ? `${Math.round(Math.abs(c))}k` : Math.abs(c).toFixed(Math.abs(c) >= 10 ? 1 : 2);
  return `<span class="${c > 0 ? "eco-up" : "eco-dn"}">${c > 0 ? "▲" : "▼"} ${v}</span>`;
}

/** The period a figure is for: "2025", "Q3 2026", "Nov 2026" or "18 Dec". */
function asOf(s: { date: string; gap: number }): string {
  const [y, m, d] = s.date.split("-").map(Number);
  if (s.gap > 300) return String(y);
  if (s.gap > 80) return `Q${Math.ceil(m / 3)} ${y}`;
  const day: Intl.DateTimeFormatOptions = s.gap < 20 ? { day: "numeric", month: "short" } : { month: "short", year: "numeric" };
  return new Date(Date.UTC(y, m - 1, d)).toLocaleDateString("en-NZ", { timeZone: "UTC", ...day });
}

/** The indicator that holds a row for a country (the same rule as `row_key` in econ_figures.rs). */
function rowKey(country: string, row: string): string {
  if (country === "US" && row === "policy") return "us_fed";
  if (country === "EU" && row === "policy") return "eu_ecb";
  if (country === "US" && row === "gdp") return "us_gdpq";
  return `${country.toLowerCase()}_${row}`;
}
const rowOf = (key: string) => ({ us_fed: "policy", eu_ecb: "policy", us_gdpq: "gdp" })[key] ?? key.slice(key.indexOf("_") + 1);
const countryOf = (key: string) => key.slice(0, key.indexOf("_")).toUpperCase();

function rangeBar(s: EconSummary, unit: string): string {
  const x = Math.max(0, Math.min(1, s.rank10)) * 100;
  return `<div class="eco-range" title="Where it sits in its ten-year range"><span>${esc(fmtValue(s.low10, unit))}</span><i><b style="left:${x.toFixed(0)}%"></b></i><span>${esc(fmtValue(s.high10, unit))}</span></div>`;
}

function tileHtml(t: EconTile, on: boolean, cmp: boolean): string {
  const s = t.summary;
  const pts = t.spark.map(([d, v]) => [Date.parse(d), v] as [number, number]);
  const body = s
    ? `<div class="eco-v">${esc(fmtValue(s.value, t.unit))} ${fmtChange(s.change, t.unit)}</div>
       <div class="eco-sub">${esc(asOf(s))}${s.year_ago != null ? ` · a year ago ${esc(fmtValue(s.year_ago, t.unit))}` : ""}</div>
       <div class="eco-spark">${miniChart(pts, { w: 200, h: 34, base: pts[0]?.[1] })}</div>
       ${rangeBar(s, t.unit)}
       ${s.notes.length ? `<div class="eco-notes">${s.notes.map((n) => `<span class="chip ${n.startsWith("No new") ? "warn" : ""}">${esc(n)}</span>`).join("")}</div>` : ""}`
    : `<div class="eco-sub muted">${esc(t.problem ?? "No figures yet")}</div>`;
  return `<div class="eco-tile${on ? " on" : ""}${cmp ? " cmp" : ""}" data-k="${esc(t.key)}" title="${esc(t.why)}\n\nKey ${esc(t.key)}, ${esc(srcName(t.series))}. Click to chart; right-click to compare.">
    <div class="eco-l">${esc(t.label)}</div>${body}</div>`;
}

function move(v: number | null): string {
  if (v == null) return `<span class="muted">–</span>`;
  const cls = Math.abs(v) < 0.05 ? "muted" : v > 0 ? "up" : "down";
  return `<span class="${cls}">${esc(pct(v))}</span>`;
}

function releasesHtml(p: EconomyPage): string {
  if (!p.releases.length) return `<div class="empty">No recent releases saved yet. The calendar (F10) collects them as they come out.</div>`;
  return `<table class="t eco-rel"><thead><tr><th>DATE</th><th>RELEASE</th><th class="num">ACTUAL</th><th class="num">FCST</th><th class="num">PREV</th><th class="num" title="Actual minus forecast">SURPRISE</th><th class="num" title="${esc(p.fx_label)} against the US dollar that day">${esc(p.fx_label)}</th><th class="num">${esc(p.index_label)}</th></tr></thead><tbody>
    ${p.releases.map((r) => `<tr class="click ${r.kind === "rates" ? "eco-cb" : ""}" data-rt="${esc(r.title)}" title="Click for past results"><td>${esc(dayLabel(r.date))}</td><td>${r.impact >= 3 ? "<b>" : ""}${esc(r.title)}${r.impact >= 3 ? "</b>" : ""}</td>
      <td class="num">${esc(r.actual ?? "")}</td><td class="num muted">${esc(r.forecast ?? "")}</td><td class="num muted">${esc(r.previous ?? "")}</td>
      <td class="num">${r.surprise == null ? "" : `<span class="${Math.abs(r.surprise) < 1e-9 ? "muted" : "eco-surp"}">${r.surprise > 0 ? "+" : ""}${esc(String(r.surprise))}</span>`}</td>
      <td class="num">${move(r.fx_move)}</td><td class="num">${move(r.index_move)}</td></tr>`).join("")}
  </tbody></table>`;
}

function upcomingHtml(list: EconRelease[]): string {
  if (!list.length) return `<div class="empty">Nothing big coming up.</div>`;
  return list.map((r) => `<div class="eco-up-row${r.kind === "rates" ? " eco-cb" : ""}"><span class="muted"${r.about ? ` title="A guess from the usual timing"` : ""}>${r.about ? "about " : ""}${esc(dayLabel(r.date))} ${esc(nzTime(r.at))}</span> ${r.impact >= 3 ? "<b>" : ""}${esc(r.title)}${r.impact >= 3 ? "</b>" : ""}${r.forecast ? ` <span class="muted">fcst ${esc(r.forecast)}</span>` : ""}${r.previous && r.expects ? ` <span class="muted">was ${esc(r.previous)}</span>` : ""}${r.expects ? `<div class="eco-exp">Worldmodel expects ${esc(r.expects)}${r.usual_miss ? ` <span class="muted">(usually off by ${esc(r.usual_miss)})</span>` : ""}</div>` : ""}</div>`).join("");
}

/** Ids of the missed list by country, with when each first showed, so new ones can be marked. */
const SEEN = "mm.eco.seen";
function markSeen(country: string, items: EconItem[]): Set<string> {
  let all: Record<string, Record<string, number>> = {};
  try { all = JSON.parse(localStorage.getItem(SEEN) ?? "{}"); } catch { /* start again */ }
  const now = Date.now(), known = all[country];
  // Nothing to compare with the first time: don't call everything new.
  const seen = { ...known };
  for (const x of items) seen[x.id] ??= known ? now : 0;
  // Forget the oldest once there are many, never the ones on show.
  const showing = new Set(items.map((x) => x.id));
  all[country] = Object.fromEntries(Object.entries(seen).sort((a, b) => Number(showing.has(b[0])) - Number(showing.has(a[0])) || b[1] - a[1]).slice(0, 200));
  localStorage.setItem(SEEN, JSON.stringify(all));
  return new Set(items.filter((x) => now - seen[x.id] < 86_400_000).map((x) => x.id));
}

function briefHtml(b: EconBrief | null, fresh: Set<string>, page: EconomyPage, st: State): string {
  if (!b) return `<div class="empty">Reading the figures…</div>`;
  const picture = b.picture.map((l) => `<div class="eco-pic"><b>${esc(l.title)}</b><span>${esc(l.text)}</span></div>`).join("")
    || `<div class="muted">Nothing to say yet: no figures are saved for ${esc(page.name)}.</div>`;
  const missed = b.missed.map((x, i) => `<div class="eco-miss${x.chart ? " link" : ""}" data-i="${i}"${x.chart ? ` title="Click to chart it"` : ""}>
      <span class="eco-tag">${esc(x.code ? short(x.code) : "MKT")}</span><span class="eco-kind">${esc(x.tag)}</span>
      <div><b>${esc(x.head)}</b>${fresh.has(x.id) ? ` <span class="chip eco-new">NEW</span>` : ""}<div class="muted">${esc(x.detail)}</div></div></div>`).join("")
    || `<div class="muted">Nothing unusual in the figures at the moment.</div>`;
  const rows = page.tiles.filter((t) => t.order != null && t.summary).sort((a, b) => a.order! - b.order!);
  return `<div class="eco-group"><h4>THE PICTURE</h4>${picture}</div>
    <div class="eco-group"><h4>WHAT YOU MIGHT HAVE MISSED <span class="muted">written by fixed rules from the published figures</span></h4>${missed}</div>
    <div class="eco-group"><h4>KEY FIGURES</h4>${rows.length ? `<table class="t eco-keys"><thead><tr><th></th><th class="num">LATEST</th><th class="num">CHANGE</th><th class="num">YEAR AGO</th><th>5 YEARS</th><th>FOR</th></tr></thead><tbody>${rows.map((t) => {
      const s = t.summary!;
      const pts = t.spark.map(([d, v]) => [Date.parse(d), v] as [number, number]);
      return `<tr data-k="${esc(t.key)}" class="${t.key === st.key ? "on" : t.key === st.compare ? "cmp" : ""}" title="${esc(t.why)} Click to chart; right-click to compare."><td>${esc(t.label)}</td><td class="num"><b>${esc(fmtValue(s.value, t.unit))}</b></td><td class="num">${fmtChange(s.change, t.unit)}</td><td class="num muted">${esc(fmtValue(s.year_ago, t.unit))}</td><td>${miniChart(pts, { w: 90, h: 18, base: pts[0]?.[1] })}</td><td class="${s.stale ? "eco-old" : "muted"}"${s.stale ? ` title="No newer figure has been published where this app looks"` : ""}>${esc(asOf(s))}</td></tr>`;
    }).join("")}</tbody></table>` : `<div class="muted">No figures yet. They come from Worldmodel when it is running, and from FRED.</div>`}</div>`;
}

function compareHtml(rows: CompareRow[], st: State): string {
  const cell = (c: CompareRow["cells"][number], unit: string) => {
    const s = c.summary;
    const cls = [s ? "link" : "", s?.stale ? "eco-stale" : c.tone && `eco-${c.tone}`, c.key === st.key ? "on" : c.key === st.compare ? "cmp" : ""].filter(Boolean).join(" ");
    if (!s) return `<td class="num muted">–</td>`;
    return `<td class="num ${cls}" data-k="${esc(c.key)}" title="${esc(asOf(s))}${s.prev != null ? `, before that ${esc(fmtValue(s.prev, unit))}` : ""}${s.year_ago != null ? `, a year earlier ${esc(fmtValue(s.year_ago, unit))}` : ""}${s.stale ? ". Out of date: no newer figure" : ""}">${esc(fmtValue(s.value, unit))}<small>${s.stale ? esc(asOf(s)) : s.change == null || Math.abs(s.change) < 0.005 ? "=" : s.change > 0 ? "▲" : "▼"}</small></td>`;
  };
  return `<table class="t eco-cmp"><thead><tr><th></th>${COUNTRIES.map(([c, n]) => `<th class="num${c === st.country ? " on" : ""}" title="${n}">${short(c)}</th>`).join("")}</tr></thead>
    <tbody>${rows.map((r) => `<tr><td>${esc(r.label)}</td>${r.cells.map((c) => cell(c, r.unit)).join("")}</tr>`).join("")}</tbody></table>
    <div class="eco-key"><span class="eco-hot2">well above</span><span class="eco-hot">above target, or weak</span><span class="eco-cool">below target, or strong</span><span class="eco-stale">out of date</span> <span class="muted">▲▼ against the figure before. Inflation is judged against each central bank's own target. Click a figure to chart it against ${esc(short(st.country))}.</span></div>`;
}

/** "0.25" with its direction, for a change in points. */
const points = (v: number | null) => (v == null ? "" : Math.abs(v) < 0.005 ? `<span class="muted">0.00</span>` : fmtChange(v, "%"));
const monthName = (m: string) => new Date(`${m}-01T00:00:00Z`).toLocaleDateString("en-NZ", { timeZone: "UTC", month: "short", year: "numeric" });
const STANCE = { raising: ["▲ RAISING", "eco-hot"], cutting: ["▼ CUTTING", "eco-cool"], hold: ["ON HOLD", ""] } as const;

/** Banks raising (up) and cutting (down) in each of the last 24 months. */
function movesHtml(p: BanksPage): string {
  const by = new Map(p.moves.map((m) => [m[0], m]));
  const now = new Date();
  // Months with no move at all are not listed, so count back from this one.
  const months = Array.from({ length: 24 }, (_, i) => {
    const key = new Date(Date.UTC(now.getFullYear(), now.getMonth() - 23 + i, 1)).toISOString().slice(0, 7);
    return by.get(key) ?? ([key, 0, 0] as [string, number, number]);
  });
  while (months.length > 1 && !months[months.length - 1][1] && !months[months.length - 1][2]) months.pop();
  const top = Math.max(1, ...months.map((m) => m[2])), low = Math.max(1, ...months.map((m) => m[1]));
  const W = 420, H = 150, mid = 16 + (H - 46) * (top / (top + low)), k = (H - 46) / (top + low), w = W / months.length;
  const bar = (x: number, y: number, h: number, cls: string) => (h ? `<rect class="${cls}" x="${x.toFixed(1)}" y="${y.toFixed(1)}" width="${(w - 3).toFixed(1)}" height="${h.toFixed(1)}"/>` : "");
  return `<div class="eco-group"><h4>BANKS RAISING AND CUTTING <span class="muted">${p.counted} banks, by month</span></h4>
    <svg class="eco-moves" viewBox="0 0 ${W} ${H}" role="img" aria-label="Number of central banks raising and cutting in each month">
      ${months.map(([m, cut, up], i) => { const x = i * w + 1.5, c = (x + w / 2 - 1.5).toFixed(1); return `<g><title>${esc(monthName(m))}: ${up} raised, ${cut} cut</title><rect x="${x.toFixed(1)}" y="0" width="${(w - 3).toFixed(1)}" height="${H}" fill="transparent"/>
        ${bar(x, mid - up * k, up * k, "up")}${bar(x, mid, cut * k, "cut")}
        ${up ? `<text x="${c}" y="${(mid - up * k - 3).toFixed(1)}">${up}</text>` : ""}${cut ? `<text x="${c}" y="${(mid + cut * k + 10).toFixed(1)}">${cut}</text>` : ""}
        ${i % 6 === 0 || m.endsWith("-01") && i % 6 > 1 && i % 6 < 5 ? `<text class="ax" x="${x.toFixed(1)}" y="${H - 2}">${esc(monthName(m))}</text>` : ""}</g>`; }).join("")}
      <line x1="0" x2="${W}" y1="${mid.toFixed(1)}" y2="${mid.toFixed(1)}"/></svg>
    <div class="eco-key"><span class="eco-hot">raised</span><span class="eco-cool">cut</span></div></div>`;
}

function banksHtml(p: BanksPage, st: State): string {
  const row = (b: CentralBank) => {
    const key = rowKey(b.code, "policy"), name = COUNTRIES.find((c) => c[0] === b.code)?.[1] ?? b.code;
    const [word, cls] = STANCE[b.stance];
    const infl = b.inflation == null ? "–" : b.real == null
      ? `<span class="eco-old" title="No newer figure has been published where this app looks">${esc(fmtValue(b.inflation, "%"))} <small>${esc(asOf({ date: b.inflation_date!, gap: b.inflation_gap ?? 30 }))}</small></span>`
      : `<span title="${esc(asOf({ date: b.inflation_date!, gap: b.inflation_gap ?? 30 }))}">${esc(fmtValue(b.inflation, "%"))}</span>`;
    return `<tr class="link${key === st.key ? " on" : ""}" data-k="${esc(key)}" title="Click to chart it against inflation"><td>${esc(name)}</td>
      <td class="num"><b>${esc(b.rate.toFixed(2))}%</b></td><td><span class="eco-stance ${cls}">${word}</span></td>
      <td class="num">${points(b.moved_by)}</td><td class="muted">${b.moved ? esc(monthName(b.moved.slice(0, 7))) : ""}</td><td class="num">${points(b.year_change)}</td>
      <td class="num">${infl}</td><td class="num${b.real != null && b.real < -0.05 ? " eco-hot" : ""}">${b.real == null ? `<span class="muted">unsure</span>` : `${b.real > 0 ? "+" : ""}${b.real.toFixed(1)}`}</td>
      <td>${b.waiting ? `<span class="eco-old" title="The rate shown is from before this meeting">met ${esc(dayLabel(b.waiting))}, result not in yet</span><br>` : ""}${b.next ? esc(dayLabel(b.next)) : `<span class="muted">not listed</span>`}</td>
      <td class="eco-path">${esc(b.path)}</td></tr>`;
  };
  const other = (b: BanksPage["others"][number]) => `<div title="${esc(monthName(b.month))}${b.year_change != null ? `. Over a year: ${b.year_change > 0 ? "+" : ""}${b.year_change.toFixed(2)} points` : ""}"><span>${esc(b.name)}</span><b>${b.rate.toFixed(2)}%</b><span>${b.moved_by != null && b.moved ? `${points(b.moved_by)} <span class="muted">${esc(monthName(b.moved))}</span>` : ""}</span></div>`;
  return `<div class="eco-group"><h4>CENTRAL BANKS</h4>${p.lines.map((l) => `<div class="eco-pic"><b>${esc(l.title)}</b><span>${esc(l.text)}</span></div>`).join("")}</div>
    <div class="eco-banks"><div class="eco-group">${p.banks.length ? `<table class="t eco-cb-t"><thead><tr><th></th><th class="num">RATE</th><th>DIRECTION</th><th class="num">LAST MOVE</th><th></th><th class="num">IN A YEAR</th><th class="num">INFLATION</th><th class="num" title="The rate less inflation, in points">AFTER INFLATION</th><th title="New Zealand dates">NEXT DECISION</th><th>PATH</th></tr></thead><tbody>${p.banks.map(row).join("")}</tbody></table>` : `<div class="muted">No rates saved yet. They come from Worldmodel when it is running.</div>`}</div>
    ${movesHtml(p)}</div>
    ${p.others.length ? `<div class="eco-group"><h4>OTHER BANKS <span class="muted">rate and last move, monthly</span></h4><div class="eco-others">${p.others.map(other).join("")}</div></div>` : ""}`;
}

let chart: IChartApi | null = null;
let ro: ResizeObserver | null = null;

export function destroyEconomy() {
  ro?.disconnect();
  ro = null;
  chart?.remove();
  chart = null;
}

async function drawChart(box: HTMLElement, info: HTMLElement, st: State) {
  destroyEconomy();
  if (!st.key) { box.innerHTML = `<div class="empty">Click an indicator to see its history.</div>`; info.innerHTML = ""; return; }
  const [main, other] = await Promise.all([api.econHistory(st.key), st.compare && st.compare !== st.key ? api.econHistory(st.compare) : Promise.resolve(null)]);
  box.innerHTML = "";
  info.innerHTML = historyInfo(main, other);
  if (!main.points.length) { box.innerHTML = `<div class="empty">No figures for ${esc(main.label)} yet.</div>`; return; }
  chart = createChart(box, {
    autoSize: true,
    layout: { background: { type: ColorType.Solid, color: "#ffffff" }, textColor: C.muted, fontFamily: "JetBrains Mono, Consolas, monospace", fontSize: 11 },
    grid: { vertLines: { color: C.grid }, horzLines: { color: C.grid } },
    crosshair: { mode: CrosshairMode.Normal },
    rightPriceScale: { borderColor: C.line },
    leftPriceScale: { borderColor: C.line, visible: !!other },
    timeScale: { borderColor: C.line, rightOffset: 2 },
    localization: { priceFormatter: (v: number) => fmtValue(v, main.unit) },
  });
  const add = (h: EconHistory, color: string, side: "left" | "right"): ISeriesApi<SeriesType> => {
    const data = h.points.map(([d, v]) => ({ time: d as Time, value: v }));
    const fmt = { type: "custom" as const, formatter: (v: number) => fmtValue(v, h.unit) };
    if (h.unit === "k") {
      const s = chart!.addSeries(HistogramSeries, { priceScaleId: side, priceFormat: fmt, title: h.label });
      s.setData(data.map((x) => ({ ...x, color: x.value >= 0 ? C.up : C.down })));
      return s;
    }
    const s = chart!.addSeries(LineSeries, { color, lineWidth: 2, priceScaleId: side, priceFormat: fmt, lineType: rowOf(h.key) === "policy" ? LineType.WithSteps : LineType.Simple, title: other ? (other.label === main.label ? short(h.country) : h.label) : "", priceLineVisible: false });
    s.setData(data);
    return s;
  };
  const first = add(main, C.navy, "right");
  if (main.target) {
    const [lo, hi] = main.target;
    for (const v of new Set([lo, hi])) first.createPriceLine({ price: v, color: C.up, lineWidth: 1, lineStyle: LineStyle.Dashed, axisLabelVisible: true, title: lo === hi ? "target" : v === lo ? "target from" : "target to" });
  }
  // Same unit: share the scale so the two lines can be read against each other.
  if (other?.points.length) add(other, C.amber, other.unit === main.unit ? "right" : "left");
  const yrs = RANGES.find((r) => r[0] === st.range)?.[1] ?? 0;
  const last = main.points[main.points.length - 1][0];
  if (yrs) {
    const from = new Date(Date.parse(last) - yrs * 365.25 * 86_400_000).toISOString().slice(0, 10);
    chart.timeScale().setVisibleRange({ from: (from < main.points[0][0] ? main.points[0][0] : from) as Time, to: last as Time });
  } else chart.timeScale().fitContent();
}

function historyInfo(h: EconHistory, other: EconHistory | null): string {
  const s = h.summary;
  const first = h.points[0]?.[0];
  const line = (x: EconHistory, color: string) => `<span style="color:${color}">━</span> ${esc(x.label)} <span class="muted">(${esc(short(x.country))})</span>`;
  return `<div class="eco-hinfo"><div>${line(h, C.navy)}${other ? ` &nbsp; ${line(other, C.amber)}` : ""}</div>
    ${s ? `<div><b>${esc(fmtValue(s.value, h.unit))}</b> ${esc(asOf(s))} · 10-yr range ${esc(fmtValue(s.low10, h.unit))} to ${esc(fmtValue(s.high10, h.unit))}${first ? ` · history from ${esc(first.slice(0, 4))}` : ""}</div>` : ""}
    <div class="muted">${esc(h.why)} <span title="Change it in Settings (econ_series)">${esc(srcName(h.series))}</span></div></div>`;
}

const srcName = (series: string) => (series.startsWith("Worldmodel") ? series : `FRED ${series}`);

function outlookHtml(p: EconomyPage): string {
  const years = p.outlook_years ?? [], rows = p.outlook ?? [], from = p.outlook_from ?? 9999;
  if (!rows.length) return `<div class="eco-group"><h4>IMF OUTLOOK</h4><div class="muted">Not downloaded yet: comes from the IMF's World Economic Outlook (imf.org), checked weekly.</div></div>`;
  const cell = (v: number | null, y: number) => `<td class="${y >= from ? "eco-fc" : ""}">${v == null ? "" : v.toFixed(1)}</td>`;
  return `<div class="eco-group"><h4>IMF OUTLOOK <span class="muted">yearly; shaded years are the IMF's forecasts (updated April and October)</span></h4>
    <table class="eco-out"><thead><tr><th></th>${years.map((y) => `<th class="${y >= from ? "eco-fc" : ""}">${y}</th>`).join("")}</tr></thead>
    <tbody>${rows.map((r) => `<tr><td>${esc(r.label)} <span class="muted">${esc(r.unit)}</span></td>${r.values.map((v, i) => cell(v, years[i])).join("")}</tr>`).join("")}</tbody></table></div>`;
}

export async function renderEconomy(el: HTMLElement, openSymbol: (symbol: string) => void, country?: string, view?: View) {
  const st = load();
  if (view) st.view = view;
  // A country was asked for: the map isn't about one.
  else if (country && st.view === "map") st.view = "brief";
  if (country && COUNTRIES.some((c) => c[0] === country)) st.country = country;
  if (!VIEWS.some((v) => v[0] === st.view)) st.view = "brief";
  el.innerHTML = `<div class="full"><section class="pane grow eco" id="p-eco">
    <header><span class="code">F12</span><span class="title">ECONOMY</span>
      ${VIEWS.map(([k, n]) => `<button class="ev" data-v="${k}">${n}</button>`).join("")}
      <span class="sep"></span>
      ${COUNTRIES.map(([k, n]) => `<button class="ec" data-c="${k}" title="${n}">${k === "GB" ? "UK" : k}</button>`).join("")}
      <span class="sep"></span>
      ${RANGES.map(([r]) => `<button class="er" data-r="${r}">${r}</button>`).join("")}
      <span class="sep"></span>
      <label class="muted">SECOND LINE <select id="eco-cmp"></select></label>
      <span class="sp"></span><span class="muted" id="eco-note"></span></header>
    <div class="eco-body">
      <div class="eco-tiles"></div>
      <div class="eco-right">
        <div class="eco-info"></div>
        <div class="eco-chart"></div>
        <div class="eco-bottom"><div class="eco-rels"><h4>RECENT RELEASES</h4><div class="eco-relbody"></div></div><div class="eco-next"><h4>COMING UP</h4><div class="eco-nextbody"></div></div></div>
      </div>
    </div></section></div>`;
  const tilesEl = el.querySelector<HTMLElement>(".eco-tiles")!;
  const chartEl = el.querySelector<HTMLElement>(".eco-chart")!;
  const infoEl = el.querySelector<HTMLElement>(".eco-info")!;
  const cmp = el.querySelector<HTMLSelectElement>("#eco-cmp")!;
  const bodyEl = el.querySelector<HTMLElement>(".eco-body")!;
  let page: EconomyPage | null = null;
  let words: EconBrief | null = null;
  let fresh = new Set<string>();
  let grid: CompareRow[] | null = null;
  let banks: BanksPage | null = null;
  const wide = () => st.view === "compare" || st.view === "banks" || st.view === "map";
  const all = new Map<string, EconTile>();

  const header = () => {
    el.querySelectorAll<HTMLButtonElement>(".ec").forEach((b) => b.classList.toggle("on", b.dataset.c === st.country && st.view !== "map"));
    el.querySelectorAll<HTMLButtonElement>(".er").forEach((b) => b.classList.toggle("on", b.dataset.r === st.range));
    el.querySelectorAll<HTMLButtonElement>(".ev").forEach((b) => b.classList.toggle("on", b.dataset.v === st.view));
    bodyEl.classList.toggle("cmpview", wide());
    // The map has its own buttons, so the header's don't apply.
    el.querySelector("#p-eco")!.classList.toggle("mapping", st.view === "map");
  };
  const refresh = () => { save(st); drawLeft(); if (st.view === "map") return; fillCompare(); drawChart(chartEl, infoEl, st).catch((e) => { infoEl.textContent = String(e); }); };
  const pick = (key: string, second?: string) => {
    st.key = key;
    if (second !== undefined) st.compare = second;
    if (st.compare === key) st.compare = "";
    refresh();
  };
  const drawLeft = () => {
    if (st.view === "map") {
      // Drawn once, and left alone by the rest of the page.
      if (!tilesEl.querySelector(".wm")) renderWorld(tilesEl, { openSymbol, openCountry: (c) => { st.country = c; st.view = "brief"; loadCountry().catch(oops); } }, () => tilesEl.isConnected && st.view === "map").catch(oops);
      return;
    }
    if (st.view === "compare") {
      tilesEl.innerHTML = grid ? compareHtml(grid, st) : `<div class="empty">Reading the figures…</div>`;
      tilesEl.querySelectorAll<HTMLElement>("td[data-k]").forEach((x) => (x.onclick = () => {
        const home = rowKey(st.country, rowOf(x.dataset.k!));
        pick(x.dataset.k!, grid!.some((r) => r.cells.some((c) => c.key === home && c.summary)) ? home : "");
      }));
      return;
    }
    if (st.view === "banks") {
      tilesEl.innerHTML = banks ? banksHtml(banks, st) : `<div class="empty">Reading the figures…</div>`;
      tilesEl.querySelectorAll<HTMLElement>("tr[data-k]").forEach((x) => (x.onclick = () => pick(x.dataset.k!, rowKey(countryOf(x.dataset.k!), "cpi"))));
      return;
    }
    if (!page) return;
    if (st.view === "brief") {
      tilesEl.innerHTML = briefHtml(words, fresh, page, st);
      tilesEl.querySelectorAll<HTMLElement>(".eco-miss.link").forEach((x) => (x.onclick = () => {
        const it = words!.missed[Number(x.dataset.i)];
        if (!it.code) return openSymbol(it.chart);
        // Most name a row ("cpi"); records name the indicator itself ("nz_twi").
        pick(it.chart.includes("_") ? it.chart : rowKey(it.code, it.chart), "");
      }));
    } else {
      tilesEl.innerHTML = GROUPS.map((g) => {
        const ts = page!.tiles.filter((t) => t.group === g);
        return ts.length ? `<div class="eco-group"><h4>${esc(g.toUpperCase())}</h4><div class="eco-grid">${ts.map((t) => tileHtml(t, t.key === st.key, t.key === st.compare)).join("")}</div></div>` : "";
      }).join("") + outlookHtml(page);
    }
    tilesEl.querySelectorAll<HTMLElement>("[data-k]").forEach((x) => {
      x.onclick = () => pick(x.dataset.k!);
      x.oncontextmenu = (e) => { e.preventDefault(); e.stopPropagation(); pick(st.key, st.compare === x.dataset.k ? "" : x.dataset.k!); };
    });
  };
  const fillCompare = () => {
    const opts = [`<option value="">none</option>`];
    for (const [c] of COUNTRIES) {
      const ts = [...all.values()].filter((t) => t.country === c && t.key !== st.key);
      if (ts.length) opts.push(`<optgroup label="${short(c)}">${ts.map((t) => `<option value="${esc(t.key)}"${t.key === st.compare ? " selected" : ""}>${esc(short(c))} ${esc(t.label)}</option>`).join("")}</optgroup>`);
    }
    cmp.innerHTML = opts.join("");
  };
  /** Keeps the chart on this country: the same figure as before, or inflation with the bank's rate. */
  const settle = () => {
    const has = (k: string) => page!.tiles.some((t) => t.key === k && t.summary);
    if (has(st.key)) return;
    const same = rowKey(st.country, rowOf(st.key));
    const pair = st.compare ? rowKey(st.country, rowOf(st.compare)) : "";
    if (st.key && countryOf(st.key) !== st.country && has(same)) {
      // A second line from the old country follows; one from elsewhere stays.
      if (st.compare && countryOf(st.compare) === countryOf(st.key)) st.compare = has(pair) ? pair : "";
      st.key = same;
    } else {
      const [cpi, policy] = [rowKey(st.country, "cpi"), rowKey(st.country, "policy")];
      st.key = has(cpi) ? cpi : page!.tiles.find((t) => t.summary)?.key ?? page!.tiles[0]?.key ?? "";
      st.compare = has(policy) && st.key === cpi ? policy : "";
    }
    if (st.compare === st.key) st.compare = "";
  };
  const loadCountry = async () => {
    const want = st.country;
    header();
    const got = await api.economy(want);
    // Another country was clicked while this one loaded.
    if (want !== st.country) return;
    page = got;
    words = null;
    page.tiles.forEach((t) => all.set(t.key, t));
    settle();
    if (st.view === "banks") chartBank();
    el.querySelector("#eco-note")!.textContent = page.note ?? `${page.name} · figures from Worldmodel, or FRED where it is newer`;
    el.querySelector(".eco-relbody")!.innerHTML = releasesHtml(page);
    el.querySelectorAll<HTMLElement>(".eco-relbody tr[data-rt]").forEach((r) => (r.onclick = () => openRelease(want, r.dataset.rt!)));
    el.querySelector(".eco-nextbody")!.innerHTML = upcomingHtml(page.upcoming);
    refresh();
    const [b] = await Promise.all([api.economyBrief(want), loadBanks()]);
    if (want !== st.country) return;
    words = b;
    fresh = markSeen(want, b.missed);
    if (st.view === "brief") drawLeft();
  };
  /** In BANKS the chart is a bank's rate with inflation. */
  const chartBank = () => {
    if (rowOf(st.key) === "policy" && countryOf(st.key) === st.country) return;
    st.key = rowKey(st.country, "policy");
    st.compare = rowKey(st.country, "cpi");
  };
  const loadBanks = async () => {
    if (st.view !== "banks") return;
    const want = st.country;
    const got = await api.economyBanks(want);
    if (want !== st.country) return;
    banks = got;
    if (st.view === "banks") drawLeft();
  };
  const loadGrid = async () => {
    if (st.view !== "compare" || grid) return;
    grid = await api.economyCompare();
    if (st.view === "compare") drawLeft();
  };
  const oops = (e: unknown) => { el.querySelector("#eco-note")!.textContent = String(e); };
  // Every country's tiles, for the second line's list.
  Promise.all(COUNTRIES.filter((c) => c[0] !== st.country).map((c) => api.economy(c[0]))).then((ps) => { ps.forEach((p) => p.tiles.forEach((t) => all.set(t.key, t))); fillCompare(); }).catch(() => undefined);
  el.querySelectorAll<HTMLButtonElement>(".ec").forEach((b) => (b.onclick = () => { st.country = b.dataset.c!; if (st.view === "map") st.view = "brief"; loadCountry().catch(oops); }));
  el.querySelectorAll<HTMLButtonElement>(".er").forEach((b) => (b.onclick = () => { st.range = b.dataset.r!; header(); refresh(); }));
  el.querySelectorAll<HTMLButtonElement>(".ev").forEach((b) => (b.onclick = () => {
    st.view = b.dataset.v as View;
    header();
    if (page && !wide()) settle();
    if (page && st.view === "banks") { settle(); chartBank(); }
    refresh();
    loadBanks().catch(oops);
    loadGrid().catch(oops);
  }));
  cmp.onchange = () => { st.compare = cmp.value; refresh(); };
  loadGrid().catch(oops);
  await loadCountry();
}

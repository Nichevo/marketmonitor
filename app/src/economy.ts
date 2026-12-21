// The Economy page (F12): headline indicators for New Zealand, the US and Australia, each with
// its whole history. Click a tile to chart it; add a second indicator to compare (rates against
// inflation, NZ against US). Below the chart: the country's recent releases against forecast,
// with how its currency and share market moved that day, and what is coming up.

import {
  ColorType, CrosshairMode, HistogramSeries, LineSeries, createChart,
  type IChartApi, type ISeriesApi, type SeriesType, type Time,
} from "lightweight-charts";
import { api } from "./api";
import { esc, miniChart, pct } from "./fmt";
import { dayLabel, nzTime } from "./calendar";
import type { EconHistory, EconRelease, EconSummary, EconTile, EconomyPage } from "./types";

const COUNTRIES: [string, string][] = [["NZ", "New Zealand"], ["US", "United States"], ["AU", "Australia"], ["EU", "Euro area"], ["GB", "United Kingdom"], ["JP", "Japan"], ["CN", "China"], ["CA", "Canada"]];
const RANGES: [string, number][] = [["2Y", 2], ["5Y", 5], ["10Y", 10], ["20Y", 20], ["MAX", 0]];
const GROUPS = ["Rates", "Prices", "Jobs and growth"];
const C = { navy: "#1e3a8a", amber: "#b45309", muted: "#5b6470", grid: "#eceee9", line: "#d0d4cc", up: "#0a7a3d", down: "#c2410c" };

interface State { country: string; key: string; compare: string; range: string }

function load(): State {
  const d: State = { country: "NZ", key: "", compare: "", range: "10Y" };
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

const asOf = (d: string) => { const [y, m] = d.split("-").map(Number); return new Date(Date.UTC(y, m - 1, 1)).toLocaleDateString("en-NZ", { timeZone: "UTC", month: "short", year: "numeric" }); };

function rangeBar(s: EconSummary, unit: string): string {
  const x = Math.max(0, Math.min(1, s.rank10)) * 100;
  return `<div class="eco-range" title="Where it sits in its ten-year range"><span>${esc(fmtValue(s.low10, unit))}</span><i><b style="left:${x.toFixed(0)}%"></b></i><span>${esc(fmtValue(s.high10, unit))}</span></div>`;
}

function tileHtml(t: EconTile, on: boolean, cmp: boolean): string {
  const s = t.summary;
  const pts = t.spark.map(([d, v]) => [Date.parse(d), v] as [number, number]);
  const body = s
    ? `<div class="eco-v">${esc(fmtValue(s.value, t.unit))} ${fmtChange(s.change, t.unit)}</div>
       <div class="eco-sub">${esc(asOf(s.date))}${s.year_ago != null ? ` · a year ago ${esc(fmtValue(s.year_ago, t.unit))}` : ""}</div>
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
    ${p.releases.map((r) => `<tr class="${r.kind === "rates" ? "eco-cb" : ""}"><td>${esc(dayLabel(r.date))}</td><td>${r.impact >= 3 ? "<b>" : ""}${esc(r.title)}${r.impact >= 3 ? "</b>" : ""}</td>
      <td class="num">${esc(r.actual ?? "")}</td><td class="num muted">${esc(r.forecast ?? "")}</td><td class="num muted">${esc(r.previous ?? "")}</td>
      <td class="num">${r.surprise == null ? "" : `<span class="${Math.abs(r.surprise) < 1e-9 ? "muted" : "eco-surp"}">${r.surprise > 0 ? "+" : ""}${esc(String(r.surprise))}</span>`}</td>
      <td class="num">${move(r.fx_move)}</td><td class="num">${move(r.index_move)}</td></tr>`).join("")}
  </tbody></table>`;
}

function upcomingHtml(list: EconRelease[]): string {
  if (!list.length) return `<div class="empty">Nothing big in the next five weeks.</div>`;
  return list.map((r) => `<div class="eco-up-row${r.kind === "rates" ? " eco-cb" : ""}"><span class="muted">${esc(dayLabel(r.date))} ${esc(nzTime(r.at))}</span> ${r.impact >= 3 ? "<b>" : ""}${esc(r.title)}${r.impact >= 3 ? "</b>" : ""}${r.forecast ? ` <span class="muted">fcst ${esc(r.forecast)}</span>` : ""}</div>`).join("");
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
    const s = chart!.addSeries(LineSeries, { color, lineWidth: 2, priceScaleId: side, priceFormat: fmt, title: other ? h.label : "", priceLineVisible: false });
    s.setData(data);
    return s;
  };
  add(main, C.navy, "right");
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
  const line = (x: EconHistory, color: string) => `<span style="color:${color}">━</span> ${esc(x.label)} <span class="muted">(${esc(x.country)})</span>`;
  return `<div class="eco-hinfo"><div>${line(h, C.navy)}${other ? ` &nbsp; ${line(other, C.amber)}` : ""}</div>
    ${s ? `<div><b>${esc(fmtValue(s.value, h.unit))}</b> ${esc(asOf(s.date))} · 10-yr range ${esc(fmtValue(s.low10, h.unit))} to ${esc(fmtValue(s.high10, h.unit))}${first ? ` · history from ${esc(first.slice(0, 4))}` : ""}</div>` : ""}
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

export async function renderEconomy(el: HTMLElement, country?: string) {
  const st = load();
  if (country && COUNTRIES.some((c) => c[0] === country)) st.country = country;
  el.innerHTML = `<div class="full"><section class="pane grow eco" id="p-eco">
    <header><span class="code">F12</span><span class="title">ECONOMY</span>
      ${COUNTRIES.map(([k, n]) => `<button class="ec" data-c="${k}" title="${n}">${k === "GB" ? "UK" : k}</button>`).join("")}
      <span class="sep"></span>
      ${RANGES.map(([r]) => `<button class="er" data-r="${r}">${r}</button>`).join("")}
      <span class="sep"></span>
      <label class="muted">COMPARE <select id="eco-cmp"></select></label>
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
  let page: EconomyPage;
  const all = new Map<string, EconTile>();

  const header = () => {
    el.querySelectorAll<HTMLButtonElement>(".ec").forEach((b) => b.classList.toggle("on", b.dataset.c === st.country));
    el.querySelectorAll<HTMLButtonElement>(".er").forEach((b) => b.classList.toggle("on", b.dataset.r === st.range));
  };
  const drawTiles = () => {
    tilesEl.innerHTML = GROUPS.map((g) => {
      const ts = page.tiles.filter((t) => t.group === g);
      return ts.length ? `<div class="eco-group"><h4>${esc(g.toUpperCase())}</h4><div class="eco-grid">${ts.map((t) => tileHtml(t, t.key === st.key, t.key === st.compare)).join("")}</div></div>` : "";
    }).join("") + outlookHtml(page);
    tilesEl.querySelectorAll<HTMLElement>(".eco-tile").forEach((x) => {
      x.onclick = () => { st.key = x.dataset.k!; if (st.compare === st.key) st.compare = ""; save(st); drawTiles(); fillCompare(); drawChart(chartEl, infoEl, st); };
      x.oncontextmenu = (e) => { e.preventDefault(); e.stopPropagation(); st.compare = st.compare === x.dataset.k || x.dataset.k === st.key ? "" : x.dataset.k!; save(st); drawTiles(); fillCompare(); drawChart(chartEl, infoEl, st); };
    });
  };
  const fillCompare = () => {
    const opts = [`<option value="">none</option>`];
    for (const [c] of COUNTRIES) {
      const ts = [...all.values()].filter((t) => t.country === c && t.key !== st.key);
      if (ts.length) opts.push(`<optgroup label="${c}">${ts.map((t) => `<option value="${esc(t.key)}"${t.key === st.compare ? " selected" : ""}>${esc(c)} ${esc(t.label)}</option>`).join("")}</optgroup>`);
    }
    cmp.innerHTML = opts.join("");
  };
  const loadCountry = async () => {
    header();
    page = await api.economy(st.country);
    page.tiles.forEach((t) => all.set(t.key, t));
    if (!st.key || !all.has(st.key) || all.get(st.key)!.country !== st.country) st.key = page.tiles.find((t) => t.summary)?.key ?? page.tiles[0]?.key ?? "";
    save(st);
    el.querySelector("#eco-note")!.textContent = page.note ?? `${page.name} · figures from Worldmodel, or FRED where Worldmodel has none`;
    el.querySelector(".eco-relbody")!.innerHTML = releasesHtml(page);
    el.querySelector(".eco-nextbody")!.innerHTML = upcomingHtml(page.upcoming);
    drawTiles();
    fillCompare();
    await drawChart(chartEl, infoEl, st);
  };
  // Every country's tiles, for the compare list.
  Promise.all(COUNTRIES.filter((c) => c[0] !== st.country).map((c) => api.economy(c[0]))).then((ps) => { ps.forEach((p) => p.tiles.forEach((t) => all.set(t.key, t))); fillCompare(); }).catch(() => undefined);
  el.querySelectorAll<HTMLButtonElement>(".ec").forEach((b) => (b.onclick = () => { st.country = b.dataset.c!; loadCountry(); }));
  el.querySelectorAll<HTMLButtonElement>(".er").forEach((b) => (b.onclick = () => { st.range = b.dataset.r!; save(st); header(); drawChart(chartEl, infoEl, st); }));
  cmp.onchange = () => { st.compare = cmp.value; save(st); drawTiles(); drawChart(chartEl, infoEl, st); };
  await loadCountry();
}

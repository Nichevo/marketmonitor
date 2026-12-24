// The past of one economic release (click it on the calendar or the Economy page): its results
// against the forecasts, what was changed later, and the long series where the Economy page has
// the same figure.

import { ColorType, CrosshairMode, HistogramSeries, LineSeries, LineStyle, createChart, type IChartApi, type Time } from "lightweight-charts";
import { api } from "./api";
import { COUNTRY_NAMES, dayLabel, surprise } from "./calendar";
import { fmtValue } from "./economy";
import { esc } from "./fmt";
import type { ReleaseHistory } from "./types";

const C = { navy: "#1e3a8a", soft: "#93a6d6", amber: "#b45309", muted: "#5b6470", grid: "#eceee9", line: "#d0d4cc", up: "#0a7a3d" };
/** Fewer results than this make no picture. */
const FEW = 4;
const BY: Record<string, number> = { "": 1, "%": 1, K: 1e3, M: 1e6, B: 1e9, T: 1e12 };

/** "-$1,341 mln" -> -1341 and "M"; "0.4%" -> 0.4 and "%". */
export function figure(s: string | null | undefined): { v: number; u: string } | null {
  const m = /(-?)\s*\$?\s*([\d,]*\.?\d+)\s*(mln|bln|[%KMBT](?![a-z0-9]))?/i.exec(s ?? "");
  if (!m) return null;
  const v = Number(m[2].replace(/,/g, "")) * (m[1] ? -1 : 1);
  return Number.isFinite(v) ? { v, u: (m[3] ?? "").toUpperCase().replace("MLN", "M").replace("BLN", "B") } : null;
}

export async function openRelease(country: string, title: string) {
  document.querySelector(".modal")?.remove();
  const m = document.createElement("div");
  m.className = "modal rel-dialog";
  const [flag, name] = COUNTRY_NAMES[country] ?? ["", country];
  m.innerHTML = `<div role="dialog" aria-label="${esc(title)}"><header><span class="cflag">${flag}</span> <b>${esc(name)}: ${esc(title)}</b><span class="sp"></span><button class="tool" data-x>CLOSE</button></header><div class="rel-in"><div class="empty">Loading…</div></div></div>`;
  document.body.appendChild(m);
  let chart: IChartApi | null = null;
  // Esc takes the window away without telling: let the chart go with it.
  const gone = new MutationObserver(() => { if (!m.isConnected) { chart?.remove(); chart = null; gone.disconnect(); } });
  gone.observe(document.body, { childList: true });
  m.onclick = (e) => { if (e.target === m) m.remove(); };
  m.querySelector<HTMLElement>("[data-x]")!.onclick = () => m.remove();
  m.querySelector<HTMLElement>("[data-x]")!.focus();
  const box = m.querySelector<HTMLElement>(".rel-in")!;
  let h: ReleaseHistory;
  try { h = await api.releaseHistory(country, title); } catch (e) { box.innerHTML = `<div class="empty">${esc(String(e))}</div>`; return; }
  if (!m.isConnected) return;
  const enough = points(h).length >= FEW;
  const views = [h.long && ["long", "LONG HISTORY"], enough && ["results", "RESULTS AND FORECASTS"]].filter(Boolean) as [string, string][];
  box.innerHTML = `${views.length ? `<div class="rel-bar">${views.map(([k, n]) => `<button data-v="${k}">${n}</button>`).join("")}<span class="muted rel-note"></span></div><div class="rel-chart"></div>` : ""}${table(h)}`;
  const draw = (v: string) => {
    box.querySelectorAll<HTMLElement>(".rel-bar button").forEach((b) => b.classList.toggle("on", b.dataset.v === v));
    chart?.remove();
    const el = box.querySelector<HTMLElement>(".rel-chart")!;
    el.innerHTML = "";
    chart = v === "long" ? longChart(el, h) : resultChart(el, h);
    box.querySelector(".rel-note")!.innerHTML = v === "long"
      ? `${esc(h.long!.label)}, by the month or quarter it is for`
      : `<i class="k-bar"></i>result, as it stands now <i class="k-dot"></i>forecast`;
  };
  box.querySelectorAll<HTMLElement>(".rel-bar button").forEach((b) => (b.onclick = () => draw(b.dataset.v!)));
  if (views.length) draw(views[0][0]);
}

const base = (el: HTMLElement, unit: string) => createChart(el, {
  autoSize: true,
  layout: { background: { type: ColorType.Solid, color: "#ffffff" }, textColor: C.muted, fontFamily: "JetBrains Mono, Consolas, monospace", fontSize: 11 },
  grid: { vertLines: { color: C.grid }, horzLines: { color: C.grid } },
  crosshair: { mode: CrosshairMode.Normal },
  rightPriceScale: { borderColor: C.line },
  timeScale: { borderColor: C.line, rightOffset: 1 },
  localization: { priceFormatter: (v: number) => fmtValue(v, unit) },
});

function longChart(el: HTMLElement, h: ReleaseHistory): IChartApi {
  const l = h.long!;
  const c = base(el, l.unit);
  const fmt = { type: "custom" as const, formatter: (v: number) => fmtValue(v, l.unit) };
  const s = c.addSeries(LineSeries, { color: C.navy, lineWidth: 2, priceFormat: fmt, priceLineVisible: false });
  s.setData(l.points.map(([d, v]) => ({ time: d as Time, value: v })));
  if (l.target) for (const v of new Set(l.target)) s.createPriceLine({ price: v, color: C.up, lineWidth: 1, lineStyle: LineStyle.Dashed, axisLabelVisible: true, title: l.target[0] === l.target[1] ? "target" : v === l.target[0] ? "target from" : "target to" });
  const last = l.points[l.points.length - 1][0], ten = `${Number(last.slice(0, 4)) - 10}${last.slice(4)}`;
  c.timeScale().setVisibleRange({ from: (ten < l.points[0][0] ? l.points[0][0] : ten) as Time, to: last as Time });
  return c;
}

/** One point a release, in the latest one's unit; the figure before the first is known too. */
function points(h: ReleaseHistory): { date: string; actual: number | null; forecast: number | null }[] {
  const unit = [...h.past].reverse().map((p) => figure(p.actual ?? p.previous)).find(Boolean)?.u ?? "";
  const val = (s: string | null) => { const f = figure(s); return f && (f.u === "%") === (unit === "%") ? (f.v * (BY[f.u] ?? 1)) / (BY[unit] ?? 1) : null; };
  const out = h.past.map((p) => ({ date: p.date, actual: val(p.later ?? p.actual), forecast: val(p.forecast) }));
  const first = h.past[0];
  const gap = h.past.length > 1 ? Date.parse(h.past[1].date) - Date.parse(first.date) : 30 * 86_400_000;
  if (first && val(first.previous) != null) out.unshift({ date: new Date(Date.parse(first.date) - gap).toISOString().slice(0, 10), actual: val(first.previous), forecast: null });
  return out.filter((p, i) => (p.actual != null || p.forecast != null) && p.date !== out[i - 1]?.date);
}

function resultChart(el: HTMLElement, h: ReleaseHistory): IChartApi {
  const unit = [...h.past].reverse().map((p) => figure(p.actual ?? p.previous)).find(Boolean)?.u ?? "";
  const c = base(el, unit);
  const fmt = { type: "custom" as const, formatter: (v: number) => fmtValue(v, unit) };
  const pts = points(h);
  // An index that never comes near zero (a confidence survey) reads better as a line.
  const vals = pts.flatMap((p) => (p.actual == null ? [] : [p.actual]));
  const far = Math.min(...vals) > 0 && Math.max(...vals) - Math.min(...vals) < Math.min(...vals) / 2;
  if (far) {
    c.addSeries(LineSeries, { color: C.navy, lineWidth: 2, pointMarkersVisible: true, pointMarkersRadius: 4, priceFormat: fmt, priceLineVisible: false, lastValueVisible: false })
      .setData(pts.flatMap((p) => (p.actual == null ? [] : [{ time: p.date as Time, value: p.actual }])));
  } else {
    c.addSeries(HistogramSeries, { color: C.soft, priceFormat: fmt, priceLineVisible: false, lastValueVisible: false })
      .setData(pts.map((p) => (p.actual == null ? { time: p.date as Time } : { time: p.date as Time, value: p.actual })));
  }
  const f = pts.filter((p) => p.forecast != null);
  if (f.length) {
    c.addSeries(LineSeries, { color: C.amber, lineVisible: false, pointMarkersVisible: true, pointMarkersRadius: 5, priceFormat: fmt, priceLineVisible: false, lastValueVisible: false })
      .setData(f.map((p) => ({ time: p.date as Time, value: p.forecast! })));
  }
  c.timeScale().applyOptions({ barSpacing: Math.min(60, (el.clientWidth - 80) / Math.max(pts.length, 8)) });
  return c;
}

function table(h: ReleaseHistory): string {
  if (!h.past.length) return `<div class="empty">No results saved for this one yet.</div>`;
  const rows = [...h.past].reverse().map((p) => {
    const s = surprise(p.actual, p.forecast);
    return `<tr class="${p.actual ? "" : "fut"}"><td>${esc(dayLabel(p.date, true))}</td><td class="muted">${esc(p.period ?? "")}</td><td class="num"><b>${esc(p.actual ?? "")}</b></td><td class="num">${esc(p.forecast ?? "")}</td>
      <td class="num">${s == null ? "" : `<span class="${s > 0 ? "sur-up" : s < 0 ? "sur-dn" : "muted"}">${s > 0 ? "+" : ""}${s}</span>`}</td><td class="num muted">${esc(p.previous ?? "")}</td><td class="num">${esc(p.later ?? "")}</td></tr>`;
  }).join("");
  return `<table class="t"><thead><tr><th>OUT ON (NZ)</th><th>FOR</th><th class="num">RESULT</th><th class="num">FORECAST</th><th class="num" title="Result minus forecast">SURPRISE</th><th class="num">BEFORE</th><th class="num" title="What the figure was changed to by the next release">LATER CHANGED TO</th></tr></thead><tbody>${rows}</tbody></table>
    <div class="muted small rel-foot">Results are kept from the day this PC first saw them, so this list grows by one with each release.${points(h).length < FEW ? " A chart comes with the fourth." : ""}</div>`;
}

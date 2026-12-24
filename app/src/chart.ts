// The chart studio: candles or a line, moving averages, Bollinger bands, volume, RSI and MACD
// panes, support/resistance and the computed trend line, signal markers, and lines you draw.

import {
  AreaSeries, CandlestickSeries, ColorType, CrosshairMode, HistogramSeries, LineSeries, LineStyle, PriceScaleMode,
  createChart, createSeriesMarkers,
  type IChartApi, type IPriceLine, type ISeriesApi, type ISeriesMarkersPluginApi, type MouseEventParams, type SeriesType, type Time, type UTCTimestamp,
} from "lightweight-charts";
import { F, METHODS, Shade } from "./ahead";
import type { Analysis, Announced, CalEvent, ChartData, ChartForecast, CongressTrade, Story } from "./types";
import { amountRange, esc, pct, price, rate } from "./fmt";

const C = {
  up: "#0a7a3d", down: "#c2410c", text: "#14171a", muted: "#5b6470", grid: "#eceee9", line: "#d0d4cc",
  navy: "#1e3a8a", blue: "#1d4ed8", amber: "#a16207", teal: "#0f766e", mkt: "#db2777", purple: "#7c3aed", band: "rgba(29,78,216,0.35)",
};

export type Style = "candles" | "line" | "area";
export interface Overlays { sma20: boolean; sma50: boolean; sma200: boolean; bb: boolean; vol: boolean; sr: boolean; trend: boolean; sig: boolean; rsi: boolean; macd: boolean; log: boolean; ev: boolean; news: boolean; cong: boolean; kal: boolean; mkt: boolean }
export const DEFAULT_OVERLAYS: Overlays = { sma20: true, sma50: true, sma200: false, bb: false, vol: true, sr: true, trend: true, sig: true, rsi: true, macd: false, log: false, ev: true, news: true, cong: true, kal: false, mkt: false };

/** Short marker text for an event. */
function evCode(e: CalEvent): string {
  const t = e.title.toLowerCase();
  if (e.kind === "results") return "R";
  if (e.kind === "dividend") return "D";
  if (e.kind === "split") return "S";
  if (e.kind === "company") return t.includes("annual") || t.includes("10-k") ? "AR" : t.includes("10-q") ? "Q" : "C";
  if (e.kind === "rates") return e.country === "NZ" ? "OCR" : e.country === "US" ? "FED" : e.country === "AU" ? "RBA" : e.country === "EU" ? "ECB" : e.country === "GB" ? "BOE" : e.country === "JP" ? "BOJ" : "RATE";
  if (t.includes("cpi") || t.includes("inflation") || t.includes("pce")) return "CPI";
  if (t.includes("gdp")) return "GDP";
  if (t.includes("employ") || t.includes("payroll") || t.includes("labour") || t.includes("jobs")) return "JOBS";
  return "•";
}

/** The Unix time (UTC midnight) of a YYYY-MM-DD date. */
const dateTime = (d: string) => Date.UTC(Number(d.slice(0, 4)), Number(d.slice(5, 7)) - 1, Number(d.slice(8, 10))) / 1000;

interface Drawn { kind: "line" | "hline"; t1: number; p1: number; t2?: number; p2?: number }

const localOffset = () => -new Date().getTimezoneOffset() * 60;

const isIntraday = (range: string) => ["1D", "5D", "1M"].includes(range);

/** Chart time for a bar: intraday bars in local time, daily and longer bars on their trading date.
 *  Bars are stamped at the open, from 9 pm UTC the day before (NZ) to 2.30 pm (New York), so nine
 *  hours on puts each on its own date (mm-core's trading_day does the same). */
function toTime(t: number, intraday: boolean): UTCTimestamp {
  return (intraday ? t + localOffset() : Math.floor((t + 9 * 3600) / 86400) * 86400) as UTCTimestamp;
}

/** The data with only the last of any bars that fall on the same date. The chart library draws
 *  nothing at all when two bars share a time. */
export function onePerTime(d: ChartData): ChartData {
  const intra = isIntraday(d.range);
  // Monthly bars start at the exchange's midnight, up to 13 hours before UTC's: four more hours
  // put them on the first of the month.
  if (d.range === "MAX") d = { ...d, bars: d.bars.map((b) => ({ ...b, t: b.t + 4 * 3600 })) };
  const at = d.bars.map((b) => toTime(b.t, intra));
  const keep = at.map((t, i) => i === at.length - 1 || t < at[i + 1]);
  if (keep.every(Boolean)) return d;
  const cut = <T>(a: T[]) => a.filter((_, i) => keep[i]);
  return {
    ...d, bars: cut(d.bars), sma20: cut(d.sma20), sma50: cut(d.sma50), sma200: cut(d.sma200), kalman: cut(d.kalman),
    bands: cut(d.bands), rsi: cut(d.rsi), macd: cut(d.macd), market: d.market && cut(d.market),
    abroad: d.abroad && { ...d.abroad, rates: cut(d.abroad.rates) },
  };
}

export class Studio {
  private chart: IChartApi;
  private main!: ISeriesApi<SeriesType>;
  private extra: ISeriesApi<SeriesType>[] = [];
  private lines: IPriceLine[] = [];
  private markers: ISeriesMarkersPluginApi<Time> | null = null;
  private data: ChartData | null = null;
  private analysis: Analysis | null = null;
  private events: CalEvent[] = [];
  private news: Story[] = [];
  private told: Announced[] = [];
  /** Bar index → what happened on that bar, for the legend. */
  /** Height of each indicator pane (RSI, MACD) as a share of the price pane's. */
  private indRatio = Number(localStorage.getItem("mm.indRatio")) || 0.2;
  private onBar = new Map<number, { ev: CalEvent[]; news: Story[]; cg: CongressTrade[]; an: Announced[] }>();
  private cong: CongressTrade[] = [];
  private fc: ChartForecast | null = null;
  /** Bars the forecast adds after the last one, for the view. */
  private fcRoom = 0;
  /** New data was fitted to the view and no forecast has been drawn on it yet. */
  private fresh = false;
  /** Not 0 while new bars are being fitted to the view. */
  private fitting = 0;
  private fits = 0;
  /** The saved week the view was moved to. */
  private fcWeek: number | null = null;
  private drawMode: "line" | "hline" | null = null;
  private pending: { t: number; p: number } | null = null;
  style: Style = "candles";
  ov: Overlays = { ...DEFAULT_OVERLAYS };

  constructor(el: HTMLElement, private legend: HTMLElement, private hint: HTMLElement) {
    this.chart = createChart(el, {
      autoSize: true,
      layout: { background: { type: ColorType.Solid, color: "#ffffff" }, textColor: C.muted, fontFamily: "JetBrains Mono, Consolas, monospace", fontSize: 11, panes: { separatorColor: C.line, separatorHoverColor: C.grid } },
      grid: { vertLines: { color: C.grid }, horzLines: { color: C.grid } },
      rightPriceScale: { borderColor: C.line },
      timeScale: { borderColor: C.line, timeVisible: true, secondsVisible: false, rightOffset: 4 },
      crosshair: { mode: CrosshairMode.Normal },
    });
    this.chart.subscribeCrosshairMove((p) => this.showLegend(p));
    this.chart.timeScale().subscribeVisibleLogicalRangeChange(() => {
      if (!this.mktSeries) return;
      clearTimeout(this.rebaseTimer);
      this.rebaseTimer = window.setTimeout(() => this.rebaseMarket(), 120);
    });
    this.chart.subscribeClick((p) => this.click(p));
    // Dragging the chart past its first bar asks for a longer range to fill the empty space.
    this.chart.timeScale().subscribeVisibleLogicalRangeChange((r) => {
      if (!r || !this.data?.bars.length || this.askedMore || !this.onNeedMore) return;
      clearTimeout(this.moreTimer);
      if (r.from >= -3) return;
      // Wait until the drag settles, so one drag loads one step longer.
      this.moreTimer = window.setTimeout(() => {
        const now = this.chart.timeScale().getVisibleLogicalRange();
        if (!now || now.from >= -3 || this.askedMore) return;
        this.askedMore = true;
        this.onNeedMore?.();
      }, 350);
    });
  }

  private mktSeries: ISeriesApi<SeriesType> | null = null;
  private mktBase = 0;
  private rebaseTimer = 0;

  /** Restarts the market line at the share's close on the first visible bar. */
  private rebaseMarket() {
    const d = this.data, s = this.mktSeries;
    if (!d || !s || !d.market) return;
    const r = this.chart.timeScale().getVisibleLogicalRange();
    let i0 = Math.max(0, Math.min(d.bars.length - 1, Math.ceil(r?.from ?? 0)));
    while (i0 < d.bars.length - 1 && d.market[i0] == null) i0++;
    const m0 = d.market[i0];
    if (m0 == null || !d.bars[i0]) return;
    this.mktBase = i0;
    const k = d.bars[i0].c / m0;
    const intra = this.intraday();
    s.setData(d.bars.flatMap((b, i) => (d.market![i] == null ? [] : [{ time: toTime(b.t, intra), value: d.market![i]! * k }])));
  }

  /** Called once per data load when the chart is dragged past its first bar. */
  onNeedMore: (() => void) | null = null;
  private askedMore = false;
  private moreTimer = 0;

  /** Swaps in a longer range, keeping the right edge where it was and showing some of the
   *  newly loaded history on the left. */
  extend(d: ChartData, a: Analysis | null) {
    d = onePerTime(d);
    const old = this.data;
    const ts = this.chart.timeScale();
    const r = ts.getVisibleLogicalRange();
    this.data = d;
    this.analysis = a;
    this.fc = null;
    this.askedMore = false;
    this.render();
    if (!old?.bars.length || !r || !d.bars.length) { ts.fitContent(); return; }
    const first = old.bars[0].t;
    const last = old.bars[Math.min(old.bars.length - 1, Math.max(0, Math.floor(r.to)))].t;
    const from = Math.max(d.bars[0].t, first - Math.max(last - first, 86400));
    const i0 = d.bars.findIndex((b) => b.t >= from);
    let i1 = d.bars.length - 1;
    while (i1 > 0 && d.bars[i1].t > last) i1--;
    this.fcRoom = 0;
    const right = r.to > old.bars.length - 1 ? r.to - (old.bars.length - 1) : 0;
    if (i0 < 0 || i1 <= i0) { ts.fitContent(); return; }
    // Set after the new data has been laid out, or the chart keeps the old bar count.
    requestAnimationFrame(() => ts.setVisibleLogicalRange({ from: i0, to: i1 + right }));
  }

  private intraday() {
    return this.data ? isIntraday(this.data.range) : false;
  }

  setData(d: ChartData, a: Analysis | null) {
    this.data = onePerTime(d);
    this.analysis = a;
    this.fc = null;
    this.fcRoom = 0;
    this.fcWeek = null;
    this.fresh = true;
    this.askedMore = false;
    // Until the new bars are laid out, the view read back is still the old one.
    const fit = (this.fitting = ++this.fits);
    requestAnimationFrame(() => requestAnimationFrame(() => { if (this.fitting === fit) this.fitting = 0; }));
    this.render();
    this.chart.timeScale().fitContent();
  }

  /** Forecast lines to draw after the last bar, or a saved week's over its own days. When the
   *  latest bars are in view, the view makes room for them (and takes it back). */
  setForecast(f: ChartForecast | null) {
    this.fc = f?.paths.length ? this.atHome(f) : null;
    this.render(true);
    const d = this.data;
    if (!d?.bars.length) return;
    const last = toTime(d.bars[d.bars.length - 1].t, this.intraday()) as number;
    const room = this.fcTimes().filter((t) => t > last).length;
    const ts = this.chart.timeScale(), n = d.bars.length, had = this.fcRoom, fresh = this.fresh;
    this.fcRoom = room;
    this.fresh = false;
    // A saved week is only five bars: move in on it, with room on the right for the names. Back
    // out again when it goes.
    const week = this.fc?.week?.monday ?? null, was = this.fcWeek;
    this.fcWeek = week;
    if (week != null && !this.intraday()) {
      if (week === was) return;
      const i = d.bars.findIndex((b) => (toTime(b.t, false) as number) >= week * 86400), at = i < 0 ? n : i;
      requestAnimationFrame(() => ts.setVisibleLogicalRange({ from: at - 30, to: at + 16 }));
      return;
    }
    if (was != null || (fresh && room)) { ts.fitContent(); return; }
    if (room === had) return;
    // Once laid out, or the view read is still the one from before.
    requestAnimationFrame(() => {
      const r = ts.getVisibleLogicalRange();
      if (this.data === d && r && r.to >= n - 2) ts.setVisibleLogicalRange({ from: r.from, to: n - 1 + room + (room ? 1 : 4) });
    });
  }

  /** The forecast as it is drawn. */
  drawn(): ChartForecast | null {
    return this.fc;
  }

  /** A forecast in the chart's money. On a chart in NZ dollars each point counts at the exchange
   *  rate of its day, and those still to come at the latest one. */
  private atHome(f: ChartForecast): ChartForecast {
    const d = this.data, a = d?.abroad, now = a?.rates[a.rates.length - 1];
    if (!d || !a || !now) return f;
    const intra = this.intraday(), bars = d.bars.map((b) => toTime(b.t, intra) as number);
    const on = (t: number) => {
      const next = bars.findIndex((x) => x > t);
      return ((next < 0 ? now : a.rates[Math.max(0, next - 1)]) ?? now) * (a.each / now);
    };
    const times = intra ? f.times.map((t) => toTime(t, true) as number) : f.days.map((x) => x * 86400);
    const at = times.map(on);
    const turn = (v: number[]) => v.map((x, i) => x * at[i]);
    // Within the day it starts from the bar before its first one.
    const start = f.start * (intra ? on((times[0] ?? Infinity) - 1) : on(f.start_day * 86400));
    return { ...f, start, paths: f.paths.map((p) => ({ ...p, mid: turn(p.mid), low: turn(p.low), high: turn(p.high), low50: turn(p.low50), high50: turn(p.high50) })) };
  }

  /** The chart times of the forecast's points: dates, or bars on charts within the day. */
  private fcTimes(): number[] {
    const f = this.fc;
    return !f ? [] : this.intraday() ? f.times.map((t) => toTime(t, true) as number) : f.days.map((d) => d * 86400);
  }

  /** The forecast's own dates on the chart: those still to come, and past ones that have a bar. */
  private fcDays(): { time: Time; i: number }[] {
    const f = this.fc, bars = this.data?.bars ?? [];
    if (!f || !bars.length) return [];
    const intra = this.intraday(), have = new Set(bars.map((b) => toTime(b.t, intra) as number)), last = toTime(bars[bars.length - 1].t, intra) as number;
    return this.fcTimes().flatMap((t, i) => (t > last || have.has(t) ? [{ time: t as Time, i }] : []));
  }

  private renderForecast() {
    const f = this.fc, at = this.fcDays();
    if (!f || !at.length) return;
    // A saved week starts from the close before it; if that is off the chart, from its first day.
    const intra = this.intraday(), bars = this.data!.bars;
    const before = intra ? bars.filter((b) => (toTime(b.t, true) as number) < (at[0].time as number)).pop() : bars.find((b) => (toTime(b.t, false) as number) === f.start_day * 86400);
    const start = before ? toTime(before.t, intra) : (0 as Time), have = !!before;
    const pts = (v: number[]) => [...(have ? [{ time: start, value: f.start }] : []), ...at.flatMap((x) => (v[x.i] == null ? [] : [{ time: x.time, value: v[x.i] }]))];
    const line = (v: number[], color: string, width: number, style: LineStyle, title = "") => {
      if (!v.length) return;
      const s = this.chart.addSeries(LineSeries, { color, lineWidth: width as 1, lineStyle: style, priceLineVisible: false, lastValueVisible: !!title, crosshairMarkerVisible: false, title });
      s.setData(pts(v));
      this.extra.push(s);
    };
    // A hidden line on every date, so the dates stay the same whichever methods are on.
    const base = this.chart.addSeries(LineSeries, { visible: false, priceLineVisible: false, lastValueVisible: false });
    base.setData(at.map((x) => ({ time: x.time })));
    this.extra.push(base);
    for (const m of METHODS) {
      const p = f.paths.find((x) => x.key === m.key);
      if (!p || !F.show.includes(m.key)) continue;
      if (m.key === "range") {
        const shade = (lo: number[], hi: number[], color: string) => { const a = pts(lo), b = pts(hi); this.main.attachPrimitive(new Shade(a.map((x, i) => ({ time: x.time, low: x.value, high: b[i].value })), color)); };
        shade(p.low, p.high, "rgba(100,116,139,0.14)");
        shade(p.low50, p.high50, "rgba(100,116,139,0.18)");
        line(p.high, "rgba(100,116,139,0.55)", 1, LineStyle.Solid);
        line(p.low, "rgba(100,116,139,0.55)", 1, LineStyle.Solid);
        continue;
      }
      line(p.low, m.color, 1, LineStyle.Dotted);
      line(p.high, m.color, 1, LineStyle.Dotted);
      line(p.mid, m.color, m.key === "blend" ? 3 : 2, LineStyle.Dashed, m.name);
    }
  }

  /** What each method shown says for a date, for the legend. */
  private fcWords(time: Time | undefined): string {
    const f = this.fc, x = time == null ? undefined : this.fcDays().find((d) => d.time === time);
    if (!f || !x) return "";
    return METHODS.filter((m) => F.show.includes(m.key)).flatMap((m) => {
      const p = f.paths.find((y) => y.key === m.key), v = p?.mid[x.i], lo = p?.low[x.i], hi = p?.high[x.i];
      if (v == null && lo == null) return [];
      return [`<span style="color:${m.color}">${m.name} ${v != null ? `${price(v)} ${pct((v / f.start - 1) * 100, 1)}` : ""}${v == null && lo != null && hi != null ? `${price(lo)} to ${price(hi)}` : ""}</span>`];
    }).join("");
  }

  /** Company dates, economic releases and news stories to mark on the chart. */
  setEvents(events: CalEvent[], news: Story[]) {
    this.events = events;
    this.news = news;
    this.render(true);
  }

  /** Announcements to NZX or the ASX. The price-sensitive ones are marked A; the rest only show
   *  while pointing at their bar. */
  setAnnounced(told: Announced[]) {
    this.told = told;
    this.render(true);
  }

  /** US Congress members' trades in this share, marked ▲C (bought) and ▼C (sold). */
  setCongress(trades: CongressTrade[]) {
    this.cong = trades;
    this.render(true);
  }

  /** The bar an event or story belongs to: the bar of that day, or the next trading bar
   *  (results after the close move the price the day after). Null when outside the chart. */
  private barFor(t: number, isDate: boolean): number | null {
    const bars = this.data?.bars ?? [];
    if (!bars.length) return null;
    const intra = this.intraday();
    const key = (bt: number) => (intra && !isDate ? bt : toTime(bt, false));
    const want = isDate ? t : intra ? t : toTime(t, false);
    if (want < key(bars[0].t) - (intra ? 0 : 86400)) return null;
    // First bar at or after the moment.
    let lo = 0, hi = bars.length;
    while (lo < hi) { const m = (lo + hi) >> 1; if (key(bars[m].t) < want) lo = m + 1; else hi = m; }
    if (lo >= bars.length) {
      // After the last bar: only if it falls within the last bar's own period.
      const last = bars.length - 1;
      const span = bars.length > 1 ? key(bars[last].t) - key(bars[last - 1].t) : 86400;
      return want - key(bars[last].t) < Math.max(span, 86400) ? last : null;
    }
    // Weekly and monthly bars: an event belongs to the bar whose period holds it.
    if (lo > 0 && key(bars[lo].t) > want) {
      const span = key(bars[lo].t) - key(bars[lo - 1].t);
      if (span > 4 * 86400) return lo - 1;
    }
    return lo;
  }

  private eventMarkers(T: (t: number) => Time) {
    this.onBar.clear();
    const bars = this.data?.bars ?? [];
    const out: { time: Time; position: "aboveBar" | "belowBar"; color: string; shape: "circle" | "square" | "arrowUp" | "arrowDown"; text: string; size?: number }[] = [];
    const long = this.data ? ["5Y", "10Y", "20Y", "MAX"].includes(this.data.range) : false;
    const slot = (i: number) => {
      let s = this.onBar.get(i);
      if (!s) { s = { ev: [], news: [], cg: [], an: [] }; this.onBar.set(i, s); }
      return s;
    };
    if (this.ov.ev) {
      for (const e of this.events) {
        const i = e.at != null && this.intraday() ? this.barFor(e.at, false) : this.barFor(dateTime(e.date), true);
        if (i == null) continue;
        slot(i).ev.push(e);
      }
      for (const a of this.told) {
        const i = this.barFor(a.at, false);
        if (i != null) slot(i).an.push(a);
      }
    }
    if (this.ov.news) {
      for (const n of this.news) {
        const i = this.barFor(n.at, false);
        if (i == null) continue;
        slot(i).news.push(n);
      }
    }
    if (this.ov.cong && !this.intraday()) {
      for (const c of this.cong) {
        const i = this.barFor(dateTime(c.traded), true);
        if (i == null) continue;
        slot(i).cg.push(c);
      }
    }
    for (const [i, s] of this.onBar) {
      const time = T(bars[i].t);
      const buys = s.cg.filter((c) => c.side === "buy"), sells = s.cg.filter((c) => c.side === "sell");
      if (buys.length) out.push({ time, position: "belowBar", color: C.up, shape: "arrowUp", text: long ? "" : `C${buys.length > 1 ? buys.length : ""}`, size: 0.8 });
      if (sells.length) out.push({ time, position: "aboveBar", color: C.down, shape: "arrowDown", text: long ? "" : `C${sells.length > 1 ? sells.length : ""}`, size: 0.8 });
      // Economy first, then company; one marker per kind of thing per bar keeps it readable.
      const codes = [...new Set(s.ev.map(evCode))];
      const company = s.ev.filter((e) => e.symbol);
      const econ = s.ev.filter((e) => !e.symbol);
      if (company.length) {
        const res = company.some((e) => e.kind === "results");
        out.push({ time, position: "aboveBar", color: res ? C.navy : C.blue, shape: res ? "square" : "circle", text: long && !res ? "" : codes.filter((c) => company.some((e) => evCode(e) === c)).join(" "), size: res ? 1 : 0.6 });
      }
      if (econ.length) {
        out.push({ time, position: "belowBar", color: econ.some((e) => e.kind === "rates") ? C.amber : C.muted, shape: "circle", text: long ? "" : codes.filter((c) => econ.some((e) => evCode(e) === c)).join(" "), size: 0.6 });
      }
      if (s.an.some((a) => a.weight === "sensitive")) {
        out.push({ time, position: "aboveBar", color: C.teal, shape: "square", text: long ? "" : "A", size: long ? 0.4 : 0.6 });
      }
      if (s.news.length) {
        const big = s.news.some((n) => n.market_moving) || s.news.length >= 3;
        out.push({ time, position: "aboveBar", color: C.purple, shape: "circle", text: long ? "" : `N${s.news.length > 1 ? s.news.length : ""}`, size: big ? 0.9 : 0.5 });
      }
    }
    return out;
  }

  setAnalysis(a: Analysis | null) {
    this.analysis = a;
    this.render(true);
  }

  /** Redraws everything from the current data and settings. */
  render(keepView = false) {
    const range = keepView && !this.fitting ? this.chart.timeScale().getVisibleLogicalRange() : null;
    // Keep the size the person dragged the indicator panes to (as a share of the price pane).
    const ps = this.chart.panes();
    if (ps.length > 1 && ps[0].getStretchFactor() > 0) {
      this.indRatio = Math.min(0.6, Math.max(0.08, ps[1].getStretchFactor() / ps[0].getStretchFactor()));
      localStorage.setItem("mm.indRatio", this.indRatio.toFixed(3));
    }
    this.markers?.detach();
    for (const s of [this.main, ...this.extra]) if (s) this.chart.removeSeries(s);
    this.extra = [];
    this.lines = [];
    this.markers = null;
    // Remove empty lower panes left from earlier settings.
    while (this.chart.panes().length > 1) this.chart.removePane(this.chart.panes().length - 1);
    const d = this.data;
    if (!d || !d.bars.length) {
      this.main = this.chart.addSeries(LineSeries, { color: C.navy });
      this.legend.innerHTML = d ? `<span class="muted">No prices found for ${esc(d.symbol)}. Yahoo may not have it (delisted or renamed), or didn't answer just now.</span>` : "";
      return;
    }
    const intra = this.intraday();
    const T = (t: number) => toTime(t, intra);
    const bars = d.bars;
    const up = (d.change_pct ?? 0) >= 0;

    if (this.style === "candles") {
      this.main = this.chart.addSeries(CandlestickSeries, { upColor: C.up, downColor: C.down, wickUpColor: C.up, wickDownColor: C.down, borderVisible: false });
      this.main.setData(bars.map((b) => ({ time: T(b.t), open: b.o, high: b.h, low: b.l, close: b.c })));
    } else if (this.style === "area") {
      const col = up ? C.up : C.down;
      this.main = this.chart.addSeries(AreaSeries, { lineColor: col, topColor: up ? "rgba(10,122,61,0.22)" : "rgba(194,65,12,0.22)", bottomColor: "rgba(255,255,255,0)", lineWidth: 2 });
      this.main.setData(bars.map((b) => ({ time: T(b.t), value: b.c })));
    } else {
      this.main = this.chart.addSeries(LineSeries, { color: C.navy, lineWidth: 2 });
      this.main.setData(bars.map((b) => ({ time: T(b.t), value: b.c })));
    }
    this.chart.priceScale("right").applyOptions({ mode: this.ov.log ? PriceScaleMode.Logarithmic : PriceScaleMode.Normal });

    const line = (vals: (number | null)[], color: string, width = 1, style = LineStyle.Solid, pane = 0, title = "") => {
      const s = this.chart.addSeries(LineSeries, { color, lineWidth: width as 1, lineStyle: style, priceLineVisible: false, lastValueVisible: !!title, crosshairMarkerVisible: false, title }, pane);
      s.setData(bars.flatMap((b, i) => (vals[i] == null ? [] : [{ time: T(b.t), value: vals[i]! }])));
      this.extra.push(s);
      return s;
    };
    if (this.ov.bb) {
      line(d.bands.map((x) => x?.upper ?? null), C.band, 1, LineStyle.Dotted);
      line(d.bands.map((x) => x?.lower ?? null), C.band, 1, LineStyle.Dotted);
    }
    if (this.ov.sma20) line(d.sma20, C.blue, 1);
    if (this.ov.sma50) line(d.sma50, C.amber, 1);
    if (this.ov.sma200) line(d.sma200, C.purple, 2);
    // The market line starts at the share's price at the left edge of what is shown.
    this.mktSeries = null;
    if (this.ov.mkt && d.market?.length && d.market_symbol && d.market_symbol !== d.symbol) {
      this.mktSeries = this.chart.addSeries(LineSeries, { color: C.mkt, lineWidth: 1, priceLineVisible: false, lastValueVisible: true, crosshairMarkerVisible: false, title: d.market_name ?? "Market", autoscaleInfoProvider: () => null });
      this.extra.push(this.mktSeries);
      this.rebaseMarket();
    }
    if (this.ov.kal && d.kalman) line(d.kalman.map((k) => k?.[0] ?? null), C.teal, 2, LineStyle.Solid, 0, "KAL");

    if (this.ov.vol) {
      const v = this.chart.addSeries(HistogramSeries, { priceScaleId: "vol", priceFormat: { type: "volume" }, priceLineVisible: false, lastValueVisible: false });
      v.priceScale().applyOptions({ scaleMargins: { top: 0.82, bottom: 0 } });
      v.setData(bars.map((b) => ({ time: T(b.t), value: b.v, color: b.c >= b.o ? "rgba(10,122,61,0.28)" : "rgba(194,65,12,0.28)" })));
      this.extra.push(v);
    }

    let pane = 1;
    if (this.ov.rsi) {
      const r = line(d.rsi, C.navy, 1, LineStyle.Solid, pane, "RSI");
      r.createPriceLine({ price: 70, color: C.down, lineStyle: LineStyle.Dashed, lineWidth: 1, axisLabelVisible: false, title: "" });
      r.createPriceLine({ price: 30, color: C.up, lineStyle: LineStyle.Dashed, lineWidth: 1, axisLabelVisible: false, title: "" });
      pane++;
    }
    if (this.ov.macd) {
      const h = this.chart.addSeries(HistogramSeries, { priceLineVisible: false, lastValueVisible: false }, pane);
      h.setData(bars.flatMap((b, i) => (d.macd[i] ? [{ time: T(b.t), value: d.macd[i]!.hist, color: d.macd[i]!.hist >= 0 ? "rgba(10,122,61,0.5)" : "rgba(194,65,12,0.5)" }] : [])));
      this.extra.push(h);
      line(d.macd.map((m) => m?.macd ?? null), C.navy, 1, LineStyle.Solid, pane, "MACD");
      line(d.macd.map((m) => m?.signal ?? null), C.amber, 1, LineStyle.Solid, pane);

    }

    // The price pane stays big: each indicator pane gets a small share of the height.
    const panes = this.chart.panes();
    panes.forEach((p, i) => p.setStretchFactor(i === 0 ? 1 : this.indRatio));

    // Trend read overlays work on daily history, so show them on daily-or-longer charts.
    const t = this.analysis?.trend;
    const sigMarkers: { time: Time; position: "aboveBar" | "belowBar"; color: string; shape: "circle" | "square" | "arrowUp" | "arrowDown"; text: string; size?: number }[] = [];
    if (t && !intra) {
      if (this.ov.sr) {
        if (t.resistance != null) this.lines.push(this.main.createPriceLine({ price: t.resistance, color: C.down, lineStyle: LineStyle.Dashed, lineWidth: 1, axisLabelVisible: true, title: "R1" }));
        if (t.support != null) this.lines.push(this.main.createPriceLine({ price: t.support, color: C.up, lineStyle: LineStyle.Dashed, lineWidth: 1, axisLabelVisible: true, title: "S1" }));
      }
      const first = bars[0].t;
      if (this.ov.trend && t.trend_line && t.trend_line.t1 >= first) {
        const tl = t.trend_line;
        const s = this.chart.addSeries(LineSeries, { color: tl.kind === "support" ? C.up : C.down, lineWidth: 2, priceLineVisible: false, lastValueVisible: false, crosshairMarkerVisible: false });
        const lastT = bars[bars.length - 1].t;
        const pts = [{ time: T(tl.t1), value: tl.p1 }, { time: T(tl.t2), value: tl.p2 }];
        if (lastT > tl.t2) pts.push({ time: T(lastT), value: tl.now });
        s.setData(pts);
        this.extra.push(s);
      }
      if (this.ov.sig) {
        sigMarkers.push(...t.signals
          .filter((s) => s.t >= first)
          .map((s) => ({ time: T(s.t), position: s.tone >= 0 ? ("belowBar" as const) : ("aboveBar" as const), color: s.tone > 0 ? C.up : s.tone < 0 ? C.down : C.muted, shape: s.tone > 0 ? ("arrowUp" as const) : s.tone < 0 ? ("arrowDown" as const) : ("circle" as const), text: s.text.length > 26 ? s.text.slice(0, 25) + "…" : s.text })));
      }
    }
    const all = [...sigMarkers, ...this.eventMarkers(T)].sort((a, b) => (a.time as number) - (b.time as number));
    if (all.length) this.markers = createSeriesMarkers(this.main, all);

    this.renderForecast();
    this.renderDrawings();
    this.showLegend(null);
    if (range) this.chart.timeScale().setVisibleLogicalRange(range);
    else if (keepView) this.chart.timeScale().fitContent();
  }

  // ── Drawings, kept per symbol on this computer ──────────────────────────
  /** A level in US dollars isn't one in NZ dollars, so a chart in each has its own drawings. */
  private key() {
    return `mm.draw.${this.data?.symbol ?? ""}${this.data?.abroad ? ".NZD" : ""}`;
  }
  private drawings(): Drawn[] {
    try { return JSON.parse(localStorage.getItem(this.key()) ?? "[]"); } catch { return []; }
  }
  private saveDrawings(d: Drawn[]) {
    localStorage.setItem(this.key(), JSON.stringify(d));
  }
  private renderDrawings() {
    if (!this.data?.bars.length) return;
    const intra = this.intraday();
    const bars = this.data.bars;
    const first = bars[0].t, last = bars[bars.length - 1].t;
    for (const d of this.drawings()) {
      if (d.kind === "hline") {
        this.lines.push(this.main.createPriceLine({ price: d.p1, color: C.navy, lineWidth: 1, lineStyle: LineStyle.Solid, axisLabelVisible: true, title: "" }));
      } else if (d.t2 != null && d.p2 != null) {
        const a = Math.max(d.t1, first), b = Math.min(Math.max(d.t2, d.t1), last);
        if (a >= b && d.t1 < first) continue;
        const slope = (d.p2 - d.p1) / Math.max(1, d.t2 - d.t1);
        const at = (t: number) => d.p1 + slope * (t - d.t1);
        const s = this.chart.addSeries(LineSeries, { color: C.navy, lineWidth: 2, priceLineVisible: false, lastValueVisible: false, crosshairMarkerVisible: false });
        // Drawn lines extend to the latest bar.
        const pts = [d.t1 >= first ? { t: d.t1, v: d.p1 } : { t: first, v: at(first) }, { t: last, v: at(last) }];
        const times = pts.map((p) => toTime(p.t, intra));
        if ((times[1] as number) > (times[0] as number)) s.setData(pts.map((p, i) => ({ time: times[i], value: p.v })));
        this.extra.push(s);
      }
    }
  }
  startDrawing(kind: "line" | "hline" | null) {
    this.drawMode = kind;
    this.pending = null;
    this.hint.style.display = kind ? "block" : "none";
    this.hint.textContent = kind === "line" ? "Click the start of the line" : kind === "hline" ? "Click a price for the level" : "";
  }
  clearDrawings() {
    this.saveDrawings([]);
    this.render(true);
  }
  private click(p: MouseEventParams) {
    if (!this.drawMode || !p.point || !this.data?.bars.length) return;
    const pr = this.main.coordinateToPrice(p.point.y);
    if (pr == null) return;
    // Map the clicked bar back to its stored time.
    const idx = p.logical != null ? Math.max(0, Math.min(this.data.bars.length - 1, Math.round(p.logical))) : this.data.bars.length - 1;
    const t = this.data.bars[idx].t;
    const all = this.drawings();
    if (this.drawMode === "hline") {
      all.push({ kind: "hline", t1: t, p1: pr });
      this.saveDrawings(all);
      this.startDrawing(null);
      this.render(true);
    } else if (!this.pending) {
      this.pending = { t, p: pr };
      this.hint.textContent = "Click the end of the line";
    } else {
      const a = this.pending.t <= t ? this.pending : { t, p: pr };
      const b = this.pending.t <= t ? { t, p: pr } : this.pending;
      all.push({ kind: "line", t1: a.t, p1: a.p, t2: b.t, p2: b.p });
      this.saveDrawings(all);
      this.startDrawing(null);
      this.render(true);
    }
  }

  private showLegend(p: MouseEventParams | null) {
    const d = this.data;
    if (!d?.bars.length) return;
    let i = d.bars.length - 1;
    const said = this.fcWords(p?.time);
    // Past the last bar there is only the forecast.
    if (said && p?.logical != null && Math.round(p.logical) > i) {
      this.legend.innerHTML = `<div><span class="muted">${new Date((p.time as number) * 1000).toLocaleDateString("en-NZ", { timeZone: "UTC", weekday: "short", day: "numeric", month: "short", year: "numeric" })} forecast</span>${said}</div>`;
      return;
    }
    if (p?.logical != null && p.time != null) i = Math.max(0, Math.min(d.bars.length - 1, Math.round(p.logical)));
    const b = d.bars[i];
    const prev = i > 0 ? d.bars[i - 1].c : b.o;
    const chg = (b.c / prev - 1) * 100;
    const when = this.intraday()
      ? new Date(b.t * 1000).toLocaleString("en-NZ", { day: "numeric", month: "short", hour: "2-digit", minute: "2-digit" })
      : new Date(toTime(b.t, false) * 1000).toLocaleDateString("en-NZ", { timeZone: "UTC", day: "numeric", month: "short", year: "numeric" });
    const v = (arr: (number | null)[]) => (arr[i] == null ? "—" : price(arr[i]));
    const parts = [
      `<span class="muted">${esc(when)}</span>`,
      `<span>O ${price(b.o)}</span><span>H ${price(b.h)}</span><span>L ${price(b.l)}</span><span>C <b>${price(b.c)}</b></span>`,
      `<span class="${chg >= 0 ? "up" : "down"}">${pct(chg)}</span>`,
    ];
    if (d.abroad) parts.push(`<span class="muted" title="Prices are in NZ dollars, each bar at the exchange rate of its own time">1 ${esc(d.abroad.currency)} = NZ$${rate(d.abroad.rates[i])}</span>`);
    if (this.ov.sma20) parts.push(`<span style="color:${C.blue}">MA20 ${v(d.sma20)}</span>`);
    if (this.ov.sma50) parts.push(`<span style="color:${C.amber}">MA50 ${v(d.sma50)}</span>`);
    if (this.ov.sma200) parts.push(`<span style="color:${C.purple}">MA200 ${v(d.sma200)}</span>`);
    if (this.mktSeries && d.market) {
      const b0 = d.bars[this.mktBase], m0 = d.market[this.mktBase], mi = d.market[i];
      if (b0 && m0 != null && mi != null && i >= this.mktBase) {
        const sh = (b.c / b0.c - 1) * 100, mk = (mi / m0 - 1) * 100;
        parts.push(`<span style="color:${C.mkt}" title="Since the left edge of the chart">share ${pct(sh)} · ${esc(d.market_name ?? "market")} ${pct(mk)} · <b>${sh >= mk ? "ahead" : "behind"} ${Math.abs(sh - mk).toFixed(1)} pts</b></span>`);
      }
    }
    const k = this.ov.kal ? d.kalman?.[i] : null;
    if (k) parts.push(`<span style="color:${C.teal}" title="Kalman trend: the smoothed price, and how fast the trend is rising or falling">KAL ${price(k[0])} <span class="${k[1] >= 0 ? "up" : "down"}">${k[1] >= 0 ? "+" : ""}${k[1].toFixed(2)}%/day</span></span>`);
    if (this.ov.rsi) parts.push(`<span style="color:${C.navy}">RSI ${d.rsi[i] == null ? "—" : d.rsi[i]!.toFixed(0)}</span>`);
    // What happened on this bar: company dates, releases, news (only while pointing at a bar).
    const what = p?.time != null ? this.onBar.get(i) : undefined;
    const extra = what
      ? [
          ...what.ev.map((e) => `<div class="evl">${esc(e.symbol ? "" : e.country + " ")}${esc(e.title)}${e.actual ? ` <b>${esc(e.actual)}</b>` : ""}${e.forecast ? ` <span class="muted">f ${esc(e.forecast)}</span>` : ""}</div>`),
          ...[...what.an].sort((a, b) => Number(b.weight === "sensitive") - Number(a.weight === "sensitive")).slice(0, 5).map((a) => `<div class="evl">${a.weight === "sensitive" ? "★ " : ""}${esc(a.title)} <span class="muted">${esc(a.exchange)}</span></div>`),
          what.an.length > 5 ? `<div class="evl muted">+${what.an.length - 5} more announcements</div>` : "",
          ...what.news.slice(0, 4).map((n) => `<div class="nwl">▪ ${esc(n.title)} <span class="muted">${n.outlets} outlet${n.outlets === 1 ? "" : "s"}</span></div>`),
          what.news.length > 4 ? `<div class="nwl muted">+${what.news.length - 4} more stories</div>` : "",
          ...what.cg.slice(0, 5).map((c) => `<div class="cgl"><span class="${c.side === "buy" ? "up" : c.side === "sell" ? "down" : ""}">${c.side === "buy" ? "▲ bought" : c.side === "sell" ? "▼ sold" : "◆ exchanged"}</span> ${esc(c.member)}${c.party ? ` (${esc(c.party)})` : ""} ${esc(amountRange(c.low, c.high))}${c.owner && c.owner !== "Self" ? ` <span class="muted">${esc(c.owner.toLowerCase())}</span>` : ""}</div>`),
          what.cg.length > 5 ? `<div class="cgl muted">+${what.cg.length - 5} more Congress trades</div>` : "",
        ].join("")
      : "";
    this.legend.innerHTML = `<div>${parts.join("")}</div>${said ? `<div><span class="muted">forecast</span>${said}</div>` : ""}${extra}`;
  }

  destroy() {
    this.chart.remove();
  }
}

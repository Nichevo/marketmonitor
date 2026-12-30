// Made-up demo data for working on the screens in a browser. Nothing here is real: prices are
// random walks from a fixed seed. The desktop app never uses this file.

import { COUNTRIES_SHAPES } from "./worldmap";
import { demoCrowd, demoMarketPositions, demoPositions, demoRebalance, fundDays } from "./mockcrowd";
import { demoHighlights, demoTick } from "./mockhighlights";
import type { DockPreview, Backup, UpkeepView, UpdateView, DeepList, DeepUnit, DeepView, Analysis, Bar, CalEvent, ChartData, Pin, Quote, ScanRow, Story, Watchlist } from "./types";

const MARKETS = [
  ["^NZ50", "NZX 50", "Asia-Pacific"], ["^AXJO", "ASX 200", "Asia-Pacific"], ["^N225", "Nikkei 225", "Asia-Pacific"],
  ["^HSI", "Hang Seng", "Asia-Pacific"], ["^TWII", "Taiwan", "Asia-Pacific"], ["^FTSE", "FTSE 100", "Europe"],
  ["^GDAXI", "DAX", "Europe"], ["^STOXX50E", "Euro Stoxx 50", "Europe"], ["^GSPC", "S&P 500", "Americas"],
  ["^IXIC", "Nasdaq", "Americas"], ["^DJI", "Dow Jones", "Americas"], ["^SOX", "Chips (SOX)", "Americas"],
  ["^RUT", "Russell 2000", "Americas"], ["ES=F", "S&P futures", "Americas"], ["^VIX", "VIX (fear)", "Americas"],
].map(([symbol, label, group]) => ({ symbol, label, group }));
const MACRO = [
  ["NZDUSD=X", "NZD/USD", "Currencies"], ["NZDAUD=X", "NZD/AUD", "Currencies"], ["AUDUSD=X", "AUD/USD", "Currencies"],
  ["JPY=X", "USD/JPY", "Currencies"], ["DX-Y.NYB", "US dollar index", "Currencies"], ["^TNX", "US 10-yr yield", "Rates"],
  ["^IRX", "US 3-month yield", "Rates"], ["GC=F", "Gold", "Commodities"], ["BZ=F", "Brent oil", "Commodities"],
  ["HG=F", "Copper", "Commodities"], ["BTC-USD", "Bitcoin", "Crypto"],
].map(([symbol, label, group]) => ({ symbol, label, group }));

const START: Record<string, number> = {
  "^NZ50": 12900, "^AXJO": 8400, "^N225": 39000, "^HSI": 20100, "^TWII": 23000, "^FTSE": 8300, "^GDAXI": 20000,
  "^STOXX50E": 4950, "^GSPC": 6050, "^IXIC": 19800, "^DJI": 43500, "^SOX": 5100, "^RUT": 2300, "ES=F": 6080, "^VIX": 15,
  "NZDUSD=X": 0.57, "NZDAUD=X": 0.905, "AUDUSD=X": 0.63, "JPY=X": 153, "DX-Y.NYB": 106, "^TNX": 4.4, "^IRX": 4.3,
  "GC=F": 2650, "BZ=F": 73, "HG=F": 4.1, "BTC-USD": 97000,
};

let watch: Watchlist[] = [
  { id: 1, name: "Watchlist", items: ["DEMO1", "DEMO2", "DEMO3", "DEMO4.NZ", "DEMO5.NZ", "DEMO6.AX", "DEMO7"].map((s, i) => ({ id: i + 1, symbol: s, label: s })) },
  { id: 2, name: "Chips", items: ["DEMO2", "DEMO8", "DEMO9"].map((s, i) => ({ id: 100 + i, symbol: s, label: s })) },
];
let pins: Pin[] = [
  { id: 1, kind: "chart", symbol: "^NZ50", range: "1D" },
  { id: 2, kind: "chart", symbol: "^GSPC", range: "1D" },
  { id: 3, kind: "chart", symbol: "NZDUSD=X", range: "5D" },
  { id: 4, kind: "chart", symbol: "DEMO1", range: "1M" },
];
const settings: Record<string, string> = { quote_secs: "30", closed_secs: "900", close_to_tray: "1", pinned_on_top: "1", chart_style: "candles", layout: "", tape_size: "medium", tape_speed: "slow", news_tape: "1", pinned_movers: "1", dock_prices: "^NZ50,^AXJO,^GSPC,^IXIC", dock_prices_on: "1", reader_file: "0" };

function rng(seed: number) {
  let s = seed >>> 0;
  return () => ((s = (s * 1664525 + 1013904223) >>> 0) / 4294967296);
}
function hash(s: string) {
  let h = 2166136261;
  for (const c of s) h = Math.imul(h ^ c.charCodeAt(0), 16777619);
  return h >>> 0;
}

const NOW = Math.floor(Date.now() / 1000);
const cache = new Map<string, Bar[]>();

/** Daily bars for 25 years, ending today. */
function daily(sym: string): Bar[] {
  const key = sym + "|d";
  if (cache.has(key)) return cache.get(key)!;
  const r = rng(hash(sym));
  const n = 25 * 252;
  const end = START[sym] ?? 20 + (hash(sym) % 400);
  const drift = 0.0003 + (r() - 0.4) * 0.0006;
  const vol = sym.startsWith("^") || sym.includes("=") ? 0.009 : 0.019;
  const rets: number[] = [];
  for (let i = 0; i < n; i++) rets.push(drift + vol * (r() + r() + r() - 1.5) * 1.6);
  let p = end;
  const closes: number[] = new Array(n);
  for (let i = n - 1; i >= 0; i--) { closes[i] = p; p = p / Math.exp(rets[i]); }
  const out: Bar[] = [];
  let t = NOW - Math.round(n * 7 / 5) * 86400;
  for (let i = 0; i < n; i++) {
    t += 86400;
    const d = new Date(t * 1000).getUTCDay();
    if (d === 0) t += 86400; else if (d === 6) t += 2 * 86400;
    const c = closes[i];
    const o = i > 0 ? closes[i - 1] * (1 + (r() - 0.5) * vol * 0.4) : c;
    out.push({ t, o, h: Math.max(o, c) * (1 + r() * vol * 0.6), l: Math.min(o, c) * (1 - r() * vol * 0.6), c, v: Math.round(1e6 * (0.5 + r())) });
  }
  cache.set(key, out);
  return out;
}

function intraday(sym: string, days: number, step: number): Bar[] {
  const d = daily(sym).slice(-days);
  const r = rng(hash(sym) + step);
  const out: Bar[] = [];
  for (const b of d) {
    const n = Math.round((6.5 * 3600) / step);
    let p = b.o;
    const start = b.t - (b.t % 86400) - 11 * 3600 + 86400;
    for (let i = 0; i < n; i++) {
      const target = b.o + ((b.c - b.o) * (i + 1)) / n;
      const c = target + (r() - 0.5) * b.c * 0.003;
      out.push({ t: start + i * step, o: p, h: Math.max(p, c) * 1.0008, l: Math.min(p, c) * 0.9992, c, v: Math.round(5000 * (0.5 + r())) });
      p = c;
    }
  }
  return out.filter((b) => b.t <= NOW + 3600);
}

function sma(x: number[], n: number) {
  return x.map((_, i) => (i + 1 < n ? null : x.slice(i + 1 - n, i + 1).reduce((a, b) => a + b, 0) / n));
}
function ema(x: number[], n: number) {
  const out: (number | null)[] = x.map(() => null);
  if (x.length < n) return out;
  const k = 2 / (n + 1);
  let e = x.slice(0, n).reduce((a, b) => a + b, 0) / n;
  out[n - 1] = e;
  for (let i = n; i < x.length; i++) { e = x[i] * k + e * (1 - k); out[i] = e; }
  return out;
}
function rsi(x: number[], n = 14) {
  const out: (number | null)[] = x.map(() => null);
  let g = 0, l = 0;
  for (let i = 1; i < x.length; i++) {
    const d = x[i] - x[i - 1];
    if (i <= n) { g += Math.max(d, 0) / n; l += Math.max(-d, 0) / n; }
    else { g = (g * (n - 1) + Math.max(d, 0)) / n; l = (l * (n - 1) + Math.max(-d, 0)) / n; }
    if (i >= n) out[i] = l === 0 ? 100 : 100 - 100 / (1 + g / l);
  }
  return out;
}

/** Made-up short selling: thirty codes and a demo share on the ASX, and as many US ones. */
const codes = (end: string) => Array.from({ length: 30 }, (_, i) => `ZZ${String.fromCharCode(65 + (i % 26))}${i > 25 ? 2 : ""}${end}`);
const SHORTED = { au: ["DEMO6.AX", ...codes(".AX")], us: ["DEMO1", "DEMO2", "DEMO3", ...codes("")] };
const shortedIn = (symbol: string) => (symbol.endsWith(".AX") ? "au" as const : "us" as const);
function demoTrail(symbol: string): [number, number][] {
  const r = rng(hash(`${symbol}|short`)), out: [number, number][] = [];
  let v = 0.4 + r() * r() * 12;
  // Six reports so far for a US share.
  if (shortedIn(symbol) === "us") { const last = Math.floor(NOW / 86400) - 12; for (let k = 5; k >= 0; k--) { v = Math.max(0.1, v * (1.03 + (r() - 0.5) * 0.35)); out.push([last - k * 15, v]); } return out; }
  const last = Math.floor(NOW / 86400) - 6;
  for (let d = last - 364; d <= last; d += d < last - 35 ? 7 : 1) { v = Math.max(0.02, v + (r() - 0.49) * (d < last - 35 ? 0.9 : 0.35)); if (d > last - 35 || (last - d) % 7 === 0) out.push([d, v]); }
  return out;
}
function demoShortRow(symbol: string): import("./types").ShortRow {
  const us = shortedIn(symbol) === "us", demo = symbol.startsWith("DEMO"), trail = demoTrail(symbol), pct = trail[trail.length - 1][1], back = (n: number) => pct - trail.filter((p) => p[0] <= trail[trail.length - 1][0] - n).pop()![1];
  return { symbol, name: demo ? `Demo company ${symbol[4]}` : `Example ${symbol.replace(".AX", "")} ${us ? "Inc" : "Ltd"}`, pct, week: back(us ? 15 : 7), month: back(30), high: Math.max(...trail.map((p) => p[1])), cover: demo || us ? pct * 0.7 : null, value: us ? 3e8 * (1 + (hash(symbol) % 900)) : null, followed: demo, trail };
}
function demoShorts(q: { market: string; scope: string; words: string }): import("./types").ShortView {
  const us = q.market === "us", all = SHORTED[us ? "us" : "au"].map(demoShortRow), w = q.words.toLowerCase(), change = (r: { month: number | null; week: number | null }) => (us ? r.week : r.month) ?? 0;
  const rows = all.filter((r) => (w ? r.symbol.toLowerCase().startsWith(w) || r.name.toLowerCase().includes(w) : q.scope === "mine" ? r.followed : q.scope === "up" ? change(r) >= 0.5 : q.scope === "down" ? change(r) <= -0.5 : true))
    .sort((x, y) => (!w && q.scope === "up" ? change(y) - change(x) : !w && q.scope === "down" ? change(x) - change(y) : y.pct - x.pct));
  const t = all[0].trail;
  return { day: t[t.length - 1][0], since: t[0][0], of: all.length, matched: rows.length, rows, read: NOW - 8000, note: null };
}
function demoShort(symbol: string): import("./types").ShareShort | null {
  const those = SHORTED[shortedIn(symbol)];
  if (!those.includes(symbol)) return null;
  const row = demoShortRow(symbol), all = those.map(demoShortRow), rank = all.filter((r) => r.pct > row.pct).length + 1;
  return { ...row, day: row.trail[row.trail.length - 1][0], rank, of: all.length, level: rank < 3 ? "one of the highest" : rank < 9 ? "a lot" : rank < 25 ? "not unusual" : "less than most" };
}

/** Made-up NZ dollars for one US or Australian dollar. */
const demoRate = (currency: string, t: number) => { const y = (t - NOW) / (365 * 86400); return currency === "AUD" ? 1.12 + 0.03 * Math.sin(y * 2.1) : 1.68 + 0.01 * y + 0.06 * Math.sin(y * 3.3); };
const demoCurrency = (symbol: string) => (symbol.endsWith(".NZ") || symbol === "^NZ50" ? "NZD" : symbol.endsWith(".AX") || symbol === "^AXJO" ? "AUD" : "USD");
const demoStays = (symbol: string) => (/=X$|^\^(VIX|TNX|FVX|TYX|IRX)$|^DX-Y/.test(symbol) ? "This isn't an amount of money" : demoCurrency(symbol) === "NZD" ? "It trades in NZ dollars" : null);
const atHome = (symbol: string, bars: Bar[]): Bar[] => bars.map((b) => { const r = demoRate(demoCurrency(symbol), b.t); return { ...b, o: b.o * r, h: b.h * r, l: b.l * r, c: b.c * r }; });

function chart(symbol: string, range: string, home = false): ChartData {
  if (!home) return chartOf(symbol, range, (b) => b);
  const stays = demoStays(symbol);
  if (stays) return { ...chartOf(symbol, range, (b) => b), as_is: stays };
  const own = chartOf(symbol, range, (b) => b), c = chartOf(symbol, range, (b) => atHome(symbol, b));
  const rates = c.bars.map((b, i) => b.c / own.bars[i].c), own_pct = own.change_pct!;
  const m = c.market && chart("^GSPC", range, true).bars.map((b) => b.c);
  return {
    ...c, market: m, market_name: m ? "S&P 500 in NZ$" : c.market_name,
    abroad: { currency: demoCurrency(symbol), rates, each: rates[rates.length - 1], own_pct, rate_pct: ((1 + c.change_pct! / 100) / (1 + own_pct / 100) - 1) * 100, from: range === "MAX" ? c.bars[0].t : null },
  };
}

function chartOf(symbol: string, range: string, money: (b: Bar[]) => Bar[]): ChartData {
  let bars: Bar[];
  let warm: Bar[];
  const d = money(daily(symbol));
  const days: Record<string, number> = { "3M": 63, "6M": 126, YTD: 240, "1Y": 252, "5Y": 1260 };
  let start = 0;
  if (range === "1D") { warm = money(intraday(symbol, 3, 300)); start = warm.length - Math.round(6.5 * 12); }
  else if (range === "5D") { warm = money(intraday(symbol, 8, 900)); start = warm.length - 5 * 26; }
  else if (range === "1M") { warm = money(intraday(symbol, 60, 3600)); start = warm.length - 22 * 7; }
  else if (range === "10Y" || range === "20Y") {
    const w: Bar[] = [];
    for (let i = 0; i < d.length; i += 5) {
      const s = d.slice(i, i + 5);
      w.push({ t: s[0].t, o: s[0].o, h: Math.max(...s.map((b) => b.h)), l: Math.min(...s.map((b) => b.l)), c: s[s.length - 1].c, v: s.reduce((a, b) => a + b.v, 0) });
    }
    warm = w; start = Math.max(0, w.length - (range === "10Y" ? 520 : 1040));
  } else if (range === "MAX") {
    const m: Bar[] = [];
    for (let i = 0; i < d.length; i += 21) {
      const s = d.slice(i, i + 21);
      m.push({ t: s[0].t, o: s[0].o, h: Math.max(...s.map((b) => b.h)), l: Math.min(...s.map((b) => b.l)), c: s[s.length - 1].c, v: 0 });
    }
    warm = m;
  } else { warm = d; start = d.length - (days[range] ?? 252); }
  bars = warm.slice(start);
  const c = warm.map((b) => b.c);
  const s20 = sma(c, 20);
  const bands = s20.map((m, i) => {
    if (m == null) return null;
    const w = c.slice(i - 19, i + 1);
    const sd = Math.sqrt(w.reduce((a, b) => a + (b - m) ** 2, 0) / 20);
    return { mid: m, upper: m + 2 * sd, lower: m - 2 * sd };
  });
  const e12 = ema(c, 12), e26 = ema(c, 26);
  const line = c.map((_, i) => (e12[i] != null && e26[i] != null ? e12[i]! - e26[i]! : null));
  const firstLine = line.findIndex((x) => x != null);
  const sig = ema(line.slice(firstLine).map((x) => x!), 9);
  const macd = line.map((m, i) => {
    const s = i >= firstLine ? sig[i - firstLine] : null;
    return m != null && s != null ? { macd: m, signal: s, hist: m - s } : null;
  });
  const base = start > 0 ? warm[start - 1].c : bars[0].o;
  return {
    symbol, range, bar_label: { "1D": "5 min", "5D": "15 min", "1M": "1 hour", "10Y": "1 week", "20Y": "1 week", MAX: "1 month" }[range] ?? "1 day",
    bars, sma20: s20.slice(start), sma50: sma(c, 50).slice(start), sma200: sma(c, 200).slice(start), bands: bands.slice(start),
    kalman: ema(c, 8).map((k, i) => (k == null ? null : ([k, i > 0 && c[i - 1] ? ((k / (ema(c, 8)[i - 1] ?? k)) - 1) * 100 : 0] as [number, number]))).slice(start),
    ...(symbol !== "^GSPC" && !["1D", "5D", "1M"].includes(range) ? (() => { const m = chart("^GSPC", range).bars.map((b) => b.c); return { market_symbol: "^GSPC", market_name: "S&P 500", market: bars.map((_, i) => m[i] ?? m[m.length - 1] ?? null) }; })() : {}),
    rsi: rsi(c).slice(start), macd: macd.slice(start), change_pct: (bars[bars.length - 1].c / base - 1) * 100,
    high: Math.max(...bars.map((b) => b.h)), low: Math.min(...bars.map((b) => b.l)),
  };
}

function quote(symbol: string): Quote {
  const d = daily(symbol);
  const last = d[d.length - 1], prev = d[d.length - 2];
  const names: Record<string, string> = Object.fromEntries([...MARKETS, ...MACRO].map((x) => [x.symbol, x.label]));
  return {
    symbol, name: names[symbol] ?? `Demo company ${symbol.replace(/\D/g, "")}`, currency: symbol.endsWith(".NZ") ? "NZD" : symbol.endsWith(".AX") ? "AUD" : "USD",
    exchange: symbol.endsWith(".NZ") ? "NZX" : "Demo", price: last.c, prev_close: prev.c, day_high: last.h, day_low: last.l, volume: last.v,
    market_time: symbol === "DEMO7" ? NOW - 21 * 86400 : NOW, updated_at: NOW, stopped: symbol === "DEMO7" ? "gone" : null,
  };
}

function dirOf(c: number[], n: number): "Up" | "Down" | "Sideways" {
  const a = sma(c, n);
  const x = a[a.length - 1]!, y = a[a.length - 6]!;
  const s = (x / y - 1) * 100;
  return s > 0.3 ? "Up" : s < -0.3 ? "Down" : "Sideways";
}

function analysis(symbol: string, home = false): Analysis {
  const in_home = home && !demoStays(symbol);
  const d = in_home ? atHome(symbol, daily(symbol)) : daily(symbol);
  const c = d.map((b) => b.c);
  const last = c[c.length - 1];
  const y = d.slice(-252);
  const hi = Math.max(...y.map((b) => b.h)), lo = Math.min(...y.map((b) => b.l));
  const r = rsi(c);
  const rv = r[r.length - 1]!;
  const ret = (n: number) => (last / c[c.length - 1 - n] - 1) * 100;
  const tl = d.length - 120;
  return {
    symbol, label: null, in_home, quote: quote(symbol), exchange: symbol.endsWith(".NZ") ? "NZX" : "New York", open: true, benchmark: symbol.endsWith(".NZ") ? "NZX 50" : "S&P 500",
    trend: {
      short: dirOf(c, 20), medium: dirOf(c, 50), long: dirOf(c, 200),
      rows: [
        { label: "Short (20 days)", value: dirOf(c, 20), why: "price vs 20-day average", tone: dirOf(c, 20) === "Up" ? 1 : -1 },
        { label: "Medium (50 days)", value: dirOf(c, 50), why: "50-day average slope", tone: dirOf(c, 50) === "Up" ? 1 : -1 },
        { label: "Long (200 days)", value: dirOf(c, 200), why: "200-day average slope", tone: dirOf(c, 200) === "Up" ? 1 : -1 },
        { label: "Momentum", value: rv > 70 ? "Stretched" : rv < 30 ? "Washed out" : "Normal", why: `RSI 14 is ${rv.toFixed(0)}`, tone: 0 },
        { label: "Volatility", value: "Normal", why: "ATR about its 1-year average", tone: 0 },
      ],
      support: lo + (last - lo) * 0.45, resistance: hi * 0.995,
      trend_line: { kind: "support", t1: d[tl].t, p1: d[tl].l, t2: d[d.length - 10].t, p2: d[d.length - 10].l, now: d[d.length - 10].l * 1.01 },
      signals: [
        { t: d[d.length - 8].t, text: "RSI back under 70", tone: -1 },
        { t: d[d.length - 30].t, text: "Crossed above 50-day average", tone: 1 },
      ],
      high_52w: hi, low_52w: lo,
    },
    long: { years: 25, growth_a_year: Math.pow(last / c[0], 1 / 25) - 1, worst_fall: -0.52, worst_fall_year: 2008, years_up: 17, full_years: 24, vs_4y_average: 0.12 },
    avg_volume: 1.0e6, first_bar: d[0].t,
    returns: [["1D", ret(1)], ["5D", ret(5)], ["1M", ret(21)], ["3M", ret(63)], ["6M", ret(126)], ["YTD", ret(240)], ["1Y", ret(252)], ["5Y", ret(1260)], ["10Y", ret(2520)]],
  };
}

function scan(symbols: string[]): ScanRow[] {
  return symbols.map((s) => {
    const a = analysis(s);
    const t = a.trend!;
    const last = a.quote!.price!;
    const dirs = [t.short, t.medium, t.long];
    return {
      symbol: s, short: t.short, medium: t.medium, long: t.long, rsi: Number(t.rows[3].why.split(" is ")[1]),
      from_high_pct: (last / t.high_52w - 1) * 100, from_low_pct: (last / t.low_52w - 1) * 100, latest: t.signals[0],
      agree: dirs.every((d) => d === "Up") ? 1 : dirs.every((d) => d === "Down") ? -1 : 0,
    };
  });
}

// Made-up backups: daily for a week, then older ones.
const backups: Backup[] = [0, 1, 2, 3, 4, 5, 6, 11, 18, 25, 56, 87].map((days, i) => {
  const d = new Date(Date.now() - days * 86_400_000);
  const p = (n: number) => String(n).padStart(2, "0");
  const at = `${d.getFullYear()}-${p(d.getMonth() + 1)}-${p(d.getDate())}T00:${p(4 + ((i * 7) % 25))}:00`;
  return { file: `demo-${days}`, at, bytes: 6_400_000 - days * 41_000, holds: { watchlists: days > 50 ? 2 : 3, shares: 41 - Math.min(20, Math.floor(days / 3)), holdings: days > 20 ? 11 : 12, alerts: days > 4 ? 2 : 3, forecasts: 4380 - days * 40, results: 1510 - days * 9, reports: 96 - Math.floor(days / 4) } };
});

let demoStartup = false;

function demoUpdates(): UpdateView {
  const v = (n: number, what: string, days: number) => ({ version: `0.2.${n}`, what, at: Math.floor(Date.now() / 1000 - days * 86_400), page: "https://example.com", url: "", bytes: 9_400_000, sha256: "" });
  return { ran: { now: "0.2.12", before: "0.2.9", since: Math.floor(Date.now() / 1000) - 6 * 86_400 }, ready: [v(15, "A made-up page about widgets", 0.3), v(14, "Widgets sort by size", 2)], got: [], checked: Math.floor(Date.now() / 1000) - 4000, auto: settings.update_check !== "0", can_install: true };
}

function demoUpkeep(): UpkeepView {
  const now = Math.floor(Date.now() / 1000), local = ["Newsdesk", "Worldmodel", "Ollama"];
  const at = (min: number) => { const d = new Date(Date.now() - min * 60_000); return new Date(d.getTime() - d.getTimezoneOffset() * 60_000).toISOString().slice(0, 19); };
  const src: [string, string, number, string?, number?][] = [
    ["Yahoo prices", "Prices and history of shares, indexes, currencies and commodities", 0.1], ["Yahoo companies", "Details, accounts, results dates, analysts, insiders, options", 4], ["Yahoo markets", "Members of indexes, sectors, and private companies", 130],
    ["Yahoo calendar", "Results of economic releases", 12], ["ForexFactory", "Forecasts for economic releases", 1510, "it says it was asked too often (429)", 95], ["interest.co.nz", "New Zealand releases with their results", 21], ["Nager.Date", "Public holidays", 9200], ["FRED", "Economy figures, where Worldmodel has none", 340],
    ["IMF", "The outlook for the next years", 0, "no answer in time", 2900], ["SEC", "US companies' accounts, reports and announcements", 38], ["US House", "Share trades of members of the House", 52], ["US Senate", "Share trades of senators", 51], ["NZX", "Announcements by New Zealand companies", 4], ["ASX", "Announcements and annual reports of Australian companies", 7], ["ASIC", "How much of each Australian share is sold short", 131], ["CFTC", "Who holds the bets in US futures: funds, hedge funds, banks, small traders", 66], ["Company websites", "Annual reports of New Zealand companies", 1290],
    ["GitHub lists", "Members of the S&P 500 and of Congress", 4100], ["GitHub versions", "New versions of MarketMonitor", 66], ["Simplicity", "Unit prices of its funds", 95], ["Newsdesk", "News stories", 3], ["Worldmodel", "Economy figures and central banks", 9], ["Ollama", "The model that reads company reports", 800, "could not be reached", 70],
  ];
  const job = (name: string, what: string, working: number | null, done: number | null, next: number | null, crashes = 0) => ({ name, what, working_since: working == null ? null : now - working * 60, last_done: done == null ? null : now - done * 60, next: next == null ? null : now + next * 60, crashes, last_crash: crashes ? now - 41 * 60 : null });
  return {
    now, bytes: 2_994_671_616, symbols: 4211, last_backup: backups[0], backup_problem: null, log_folder: "D:\\Marketmonitor\\data\\logs",
    sources: src.map(([name, what, ok, why, since]) => ({ name, what, local: local.includes(name), state: why ? "failing" as const : ok ? "ok" as const : "new" as const, seen: { last_ok: ok ? Math.round(now - ok * 60) : null, last_fail: why ? now - 240 : null, fails: why ? 4 : 0, since: since ? now - since * 60 : null, why: why ?? null } })),
    jobs: [
      job("quotes", "Latest prices, and alerts on them", null, 0.05, 0.1), job("history", "Price history of the shares you follow", null, 11, 19), job("mentioned", "Price history of every other share a page names", 6, 34, null), job("dock", "Views for Window Dock", null, 0.02, 0.05), job("graphs", "5-minute prices for the graphs on Window Dock", null, 0.03, 0.05), job("handouts", "Prices for other programs on this PC", null, 0.1, 0.2), job("reader", "Market moves for the newsletter reader", null, 0.3, 0.2), job("calendar", "Release dates, holidays and company dates", null, 22, 8), job("releases", "Results of economic releases", null, 12, 4),
      job("announced", "Announcements to NZX and the ASX", null, 4, 6), job("shorts", "Short selling in Australia", null, 6, 4), job("crowd", "Who holds the bets, US short selling, options and lending", null, 9, 6), job("economy", "Economy figures, and company details for watchlist columns", null, 9, 1), job("markets", "Members of markets and sectors, insiders and analysts", null, 15, 15), job("congress", "Share trades of members of Congress", null, 51, 9), job("after", "What happened next: announcements, news and measuring", null, 38, 22, 1),
      job("accounts", "Ten years of accounts, and new annual reports", null, 27, 33), job("forecasts", "Weekly forecasts", null, 7, 13), job("ticker", "The ticker at the top of the screen", 320, null, null), job("backup", "The daily backup", null, 16, 14),
    ],
    log: ([[41, 1, "A background job crashed (What happened next: announcements, news and measuring); it starts again in 30 seconds"], [41, 1, "Crash at after.rs:0: a made-up crash for the demo"], [70, 0, "Ollama: could not be reached (it last worked today, 09:12)"], [95, 1, "ForexFactory: it says it was asked too often (429) (it last worked yesterday, 14:50)"], [300, 0, "US House works again, after 2 hours"], [318, 0, "Backed up"], [320, 0, "MarketMonitor demo started"], [735, 0, "Closed"], [1440, 0, "Backed up"], [2900, 1, "IMF: no answer in time (it has not worked yet)"]] as [number, number, string][]).map(([m, bad, text]) => ({ at: at(m), kind: bad ? "problem" as const : "info" as const, text })),
  };
}

const listeners = new Map<string, ((p: unknown) => void)[]>();
export function on(event: string, fn: (p: unknown) => void) {
  listeners.set(event, [...(listeners.get(event) ?? []), fn]);
}

function allSymbols() {
  const s = new Set<string>([...MARKETS, ...MACRO].map((x) => x.symbol));
  watch.forEach((w) => w.items.forEach((i) => i.symbol && s.add(i.symbol)));
  pins.forEach((p) => s.add(p.symbol));
  return [...s];
}

/** With ?slow=700 in the address every answer takes that many milliseconds, for trying what a page
 *  does when it is left before its answer comes. */
const slow = Number(new URLSearchParams(location.search).get("slow")) || 0;
export async function answer(cmd: string, a: Record<string, any>): Promise<unknown> {
  if (slow) await new Promise((ok) => setTimeout(ok, slow));
  return call(cmd, a);
}

async function call(cmd: string, a: Record<string, any>): Promise<unknown> {
  switch (cmd) {
    case "app_info": return { version: "demo", home: "(demo data, not real prices)", markets: MARKETS, macro_board: MACRO };
    case "watchlists": return structuredClone(watch);
    case "create_watchlist": { const id = Date.now(); watch.push({ id, name: a.name, items: [] }); return id; }
    case "rename_watchlist": watch.find((w) => w.id === a.id)!.name = a.name; return;
    case "delete_watchlist": watch = watch.filter((w) => w.id !== a.id); return;
    case "add_items": {
      const w = watch.find((x) => x.id === a.id)!;
      const ts = String(a.text).split(/[,;\n\t]/).map((x) => x.trim().toUpperCase()).filter(Boolean);
      ts.forEach((t, i) => w.items.push({ id: Date.now() + i, symbol: t, label: t }));
      return ts.length;
    }
    case "remove_item": watch.forEach((w) => (w.items = w.items.filter((i) => i.id !== a.id))); return;
    case "quotes": return allSymbols().map(quote);
    case "tape": return demoTape();
    case "open_main": case "ticker_menu": case "hide_strip": return;
    // Nothing to do in the demo.
    case "add_report": case "delete_report": case "open_report_file": case "read_report": case "close_pinned": case "pinned_on_top": case "quit_app": case "refresh_now": case "redownload": case "clear_downloads": return null;
    case "chart": return chart(a.symbol, a.range, a.home);
    case "analysis": return analysis(a.symbol, a.home);
    case "scanner": return scan(a.symbols);
    case "movers": {
      const q = (a.symbols as string[]).map(quote).filter((x) => !x.stopped).map((x) => ({ x, c: (x.price! / x.prev_close! - 1) * 100 })).sort((p, q) => q.c - p.c);
      return { up: q.filter((p) => p.c > 0).slice(0, a.n).map((p) => p.x), down: q.filter((p) => p.c < 0).reverse().slice(0, a.n).map((p) => p.x), rising: q.filter((p) => p.c > 0).length, falling: q.filter((p) => p.c < 0).length };
    }
    case "sparklines": return Object.fromEntries((a.symbols as string[]).map((s) => [s, chart(s, "1D").bars.map((b) => [b.t, b.c])]));
    case "search": return [{ symbol: String(a.query).toUpperCase(), name: "Demo search result", exchange: "Demo", kind: "EQUITY" }];
    case "pins": return structuredClone(pins);
    case "add_pin": { const id = Date.now(); pins.push({ id, kind: a.kind, symbol: a.symbol, range: a.range }); fire("pins-changed", null); return id; }
    case "remove_pin": pins = pins.filter((p) => p.id !== a.id); fire("pins-changed", null); return;
    case "order_pins": pins = (a.ids as number[]).map((id) => pins.find((p) => p.id === id)!).filter(Boolean); fire("pins-changed", null); return;
    case "settings": return { ...settings };
    case "dock_show": {
      const list = settings.dock_prices.split(",").filter((s) => s && s !== a.symbol);
      if (a.on && list.length >= 6) throw "Window Dock has room for 6. Take one off first: right-click it, or in Settings (F9)";
      settings.dock_prices = [...list, ...(a.on ? [a.symbol] : [])].join(",");
      fire("settings-changed", null);
      return `${a.symbol} ${a.on ? "shows on" : "is off"} Window Dock`;
    }
    case "dock_preview": return demoDock();
    case "dock_switches": return [
      ["glance", "At a glance", "all in one: your list's biggest moves, the nearest price levels, what's next, and markets that aren't on the bar"],
      ["today", "My list today", "how many shares on your watchlists are up and down, then the biggest moves"],
      ["levels", "Near my alerts", "how far each price is from the level you set, nearest first"],
      ["next", "What's next", "results, rate decisions and big data releases, and how long until each"],
      ["markets", "Markets now", "the main indexes today, open ones first"],
    ].map(([id, name, what]) => ({ key: `dock_view_${id}`, name, what, on: dockViewOn(id) }));
    case "set_setting": settings[a.key] = a.value; return;
    case "upkeep": return demoUpkeep();
    case "light": return { failing: ["ForexFactory", "IMF"], crashed: ["after"], backup: false };
    case "open_logs": return;
    case "startup": return { can: true, on: demoStartup };
    case "set_startup": demoStartup = a.on as boolean; return { can: true, on: demoStartup };
    case "updates": case "look_for_updates": return demoUpdates();
    case "install_update": throw new Error("Installing works in the desktop app");
    case "backups": return { folder: settings.backup_dir || "D:\\Marketmonitor\\data\\backups", usual_folder: !settings.backup_dir, list: structuredClone(backups), now: backups[0].holds, offer: false, problem: null };
    case "keep_ui": return;
    case "back_up_now": { const d = new Date(), p = (n: number) => String(n).padStart(2, "0"); backups.unshift({ ...backups[0], file: `demo-${Date.now()}`, at: `${d.getFullYear()}-${p(d.getMonth() + 1)}-${p(d.getDate())}T${p(d.getHours())}:${p(d.getMinutes())}:00` }); return; }
    case "restore_backup": return { ui: null, reports: 0, gone: 0 };
    case "reload_windows": fire("reload", null); return;
    case "calendar_month": return calendarMonth(a.year, a.month);
    case "economy": return demoEconomy(a.country);
    case "company": return demoCompany(a.symbol);
    case "forecast": return demoForecast(a.inputs);
    case "watch_info": return (a.symbols as string[]).map(demoInfo);
    case "short_selling": return demoShorts(a.query);
    case "rebalancing": return demoRebalance();
    case "positions": return demoPositions();
    case "market_positions": return demoMarketPositions(a.code);
    case "crowd": return demoCrowd();
    case "highlights": return demoHighlights();
    case "tick_highlights": return demoTick(a.ids, a.done);
    case "share_short": return demoShort(a.symbol);
    case "announcements": {
      const { scope, symbol, least, days, words } = a.query, order = ["routine", "news", "sensitive"], mine = [...new Set(watch.flatMap((w) => w.items.map((i) => i.symbol)))];
      const one = symbol ? (/\./.test(symbol) ? symbol : `${symbol}.NZ`) : null, all = one ? [one] : scope === "mine" ? mine : [...mine, ...Array.from({ length: 12 }, (_, i) => `EX${String.fromCharCode(65 + i)}.${i % 2 ? "AX" : "NZ"}`)];
      const rows = [...new Set(all)].flatMap((s) => demoAnnounced(s, days)).filter((x) => (one || scope === "mine" || x.exchange === scope) && order.indexOf(x.weight) >= order.indexOf(least ?? "routine") && (words ?? "").toLowerCase().split(/\s+/).every((w: string) => `${x.symbol} ${x.title} ${x.about}`.toLowerCase().includes(w))).sort((x, y) => y.at - x.at);
      return { symbol: one, rows: rows.slice(0, 500), matched: rows.length, nzx_read: NOW - 240, asx_read: NOW - 400, nzx_since: NOW - 20 * 86400, note: null };
    }
    case "share_announcements": return demoAnnounced(a.symbol, a.days).filter((x) => x.weight !== "routine");
    case "congress": return demoCongress(a.query ?? {});
    case "chart_forecast": return demoAhead(a.symbol, a.range, a.ahead, a.analysts, a.options);
    case "weekly_forecast": return demoWeekly(a.symbol, a.range, a.week);
    case "forecast_scores": return demoScores(a.scope, a.aheadOnly, a.days);
    case "after": return demoAfter(a.query ?? {});
    case "regimes": return demoRegimes();
    case "market_names": return MK_NAMES;
    case "market_view": return demoMarket(a.symbol, a.period);
    case "private_market": return demoPrivate(a.period);
    case "market_health": return demoHealth(a.symbol, a.period);
    case "health_board": return MK_NAMES.map((m) => demoHealth(m.symbol, a.period).row);
    case "sector_rotation": return demoRotation(a.symbol, a.short, a.long);
    case "sector_race": return demoRace(a.symbol, a.weeks, a.step);
    case "year_days": return demoDays(a.symbol);
    case "world_map": return demoWorld(a.period);
    case "why": return demoWhy(a.symbol, a.period);
    case "peers": return demoPeers(a.symbol);
    case "people": return demoPeople(a.symbol);
    case "expected_moves": return demoMove(a.symbol);
    case "read_holdings": return { rows: structuredClone(DEMO_HELD), skipped: 1 };
    case "save_holdings": demoHeld = a.rows; return;
    case "my_shares": return demoShares(a.period);
    case "my_shares_events": return demoSharesEvents(a.period);
    case "read_trades": return { trades: structuredClone(DEMO_TRADES), others: [["DIVIDEND", 6], ["DEPOSIT", 4]], unread: 0 };
    case "save_trades": {
      const key = (t: import("./types").Trade) => `${t.date} ${t.ticker} ${t.units}`, had = a.add ? demoTrades : [], there = new Set(had.map(key)), fresh = (a.trades as import("./types").Trade[]).filter((t) => !there.has(key(t)));
      demoTrades = [...had, ...fresh].sort((x, y) => x.date.localeCompare(y.date));
      return fresh.length;
    }
    case "my_returns": return demoReturns(a.symbol);
    case "alerts_view": return demoAlertsView();
    case "add_alert": return demoAddAlert(a.text);
    case "change_alert": if (a.again) demoAlerts.rules.find((x) => x.id === a.id)!.fired = null; else demoAlerts.rules = demoAlerts.rules.filter((x) => x.id !== a.id); return;
    case "clear_alert_log": demoAlerts.log = []; return;
    case "save_alert_prefs": demoPrefs = structuredClone(a.prefs); return;
    case "own_alert": {
      const s = a.symbol.toUpperCase();
      if (a.step == null) delete demoPrefs.own[s]; else demoPrefs.own[s] = a.step;
      return a.step == null ? `${s} is back with the other shares` : a.step ? `You'll be told when ${s} moves ${a.step}% in a day` : `${s} is muted. Price levels set for it still go off`;
    }
    case "test_alert": dockAlerts.unshift({ id: String(Date.now()), title: "Test alert", detail: "This is what an alert looks like" }); listeners.get("alert")?.forEach((f) => f({ kind: "test", symbol: "", title: "Test alert", body: "This is what an alert looks like" })); return;
    case "pause_alerts": demoPaused = a.how === "off" ? 0 : a.how === "on" ? 1e12 : Math.floor(Date.now() / 1000) + 60 * (Number(a.how) || 600); return;
    case "find_ideas": return demoFind(a.question);
    case "sector_grid": return MK_NAMES.map((m) => { const v = demoMarket(m.symbol, a.period); return { symbol: m.symbol, label: m.label, change: v.index_change, sectors: v.sectors.map((s) => [s.sector, s.change]), quotes_at: v.quotes_at }; });
    case "correlations": return demoCorr(a.query);
    case "mix": return demoMix(a.query);
    case "vs_market": return demoVs(a.query);
    case "deep": return { ...demoDeep(a.symbol), beside: demoBeside(a.symbol) };
    case "deep_parts": return false;
    case "deep_reports": fire("deep-status", "Made-up reports for the browser demo"); return 0;
    case "deep_read": fire("deep-read", "Reading reports works in the desktop app"); return;
    case "deep_stop": return;
    case "deep_list": return demoDeepList();
    case "reports": return [DEMO_REPORT];
    case "report": return { row: DEMO_REPORT, summary: DEMO_SUMMARY };
    case "report_page": return `Page ${a.page} of the demo report.\nRevenue was 35.5 billion, up from 30.2 billion.\nMade-up text for the browser demo.`;
    case "ask_report": return { answer: "Made-up answer for the browser demo: costs rose with the new factory, but margins held.", pages: [14, 22], looked_at: [14, 22, 31] };
    case "report_models": return { models: ["demo-model:8b"], pick: "demo-model:8b", note: null };
    case "open_web": return;
    case "economy_brief": return demoBrief(a.country);
    case "economy_banks": return demoBanks(a.country);
    case "economy_compare": return demoCompare();
    case "econ_history": return demoHistory(a.key);
    case "release_history": return demoReleases(a.country, a.title);
    case "chart_events": return chartEvents(a.symbol);
    case "news": return { stories: demoNews(a.symbol, a.days), note: null };
    case "news_feed": return demoFeed(a.symbol, a.days);
    case "open_story": return;
    case "toggle_pinned":
    case "open_pinned": window.open("#pinned", "pinned", "width=380,height=900"); return;
    default: throw new Error(`the demo has no ${cmd}`);
  }
}

/** The ticker, roughly as mm-core's tape.rs orders it, with fixed made-up opening hours. */
function demoTape() {
  const show = settings.tape_indexes ?? "mostly";
  const trading = ["^NZ50", "^AXJO", "^N225", "ES=F"], main = ["^GSPC", "^IXIC"];
  const share = MARKETS.map((m) => m.symbol).filter((s) => s !== "^VIX");
  const open = show === "none" ? [] : trading;
  const once = [...share.filter((s) => !trading.includes(s) && (show === "all" || (show === "mostly" && main.includes(s)))).map((symbol) => ({ symbol, open: false as boolean | null })),
    ...(settings.tape_other === "0" ? [] : MACRO.map((m) => ({ symbol: m.symbol, open: null })))];
  const companies = [...new Set(watch.flatMap((w) => w.items.map((i) => i.symbol)))].filter((s) => s && !/[\^=]/.test(s));
  return companies.flatMap((symbol, i) => [{ symbol, open: null as boolean | null }, ...(open.length && i % 3 === 1 ? [{ symbol: open[((i - 1) / 3) % open.length], open: true }] : []), ...once.splice(0, Math.ceil(once.length / (companies.length - i)))]);
}

function fire(event: string, payload: unknown) {
  (listeners.get(event) ?? []).forEach((f) => f(payload));
}

// ── Demo calendar: made-up releases on a fixed pattern, nothing real ─────────

const iso = (d: Date) => d.toISOString().slice(0, 10);
const RELEASES: [string, string, number][] = [
  ["NZ", "Demo business survey", 2], ["AU", "Demo retail sales m/m", 2], ["US", "Demo jobs report", 3], ["EU", "Demo inflation flash y/y", 3],
  ["JP", "Demo industrial output", 1], ["DE", "Demo business climate", 3], ["KR", "Demo exports y/y", 3], ["CA", "Demo building permits m/m", 1], ["GB", "Demo GDP q/q", 3], ["CN", "Demo factory index", 2], ["NZ", "Demo card spending", 1], ["US", "Demo CPI m/m", 3],
];

function demoEvent(date: string, country: string, title: string, kind: CalEvent["kind"], impact: number, extra: Partial<CalEvent> = {}): CalEvent {
  return { date, at: null, country, title, kind, impact, actual: null, forecast: null, previous: null, symbol: null, source: "demo", confirmed: true, ...extra };
}

function demoEvents(from: Date, to: Date): CalEvent[] {
  const out: CalEvent[] = [], first = Math.floor(from.getTime() / 86400000);
  const today = iso(new Date());
  for (let d = new Date(from); d <= to; d.setUTCDate(d.getUTCDate() + 1)) {
    const day = iso(d);
    const n = Math.floor(d.getTime() / 86400000);
    const r = rng(n);
    const wd = d.getUTCDay();
    if (wd === 0 || wd === 6) continue;
    for (let k = 0; k < 3; k++) {
      const [c, t, imp] = RELEASES[(n * 3 + k) % RELEASES.length];
      const past = day < today;
      const f = (r() * 2 - 0.5).toFixed(1) + "%";
      out.push(demoEvent(day, c, t, "data", imp, { at: Math.floor(d.getTime() / 1000) - 3 * 3600 + k * 5400, forecast: f, period: ["Oct", "Nov", "Dec"][n % 3], revised: k === 1 ? (r() * 2 - 0.5).toFixed(1) + "%" : null, previous: (r() * 2 - 0.5).toFixed(1) + "%", actual: past ? (r() * 2 - 0.5).toFixed(1) + "%" : null }));
    }
    if (d.getUTCDate() === 10) out.push(demoEvent(day, "NZ", "Demo central bank rate decision", "rates", 3, { forecast: "3.00%", previous: "3.25%" }));
    if (d.getUTCDate() === 17) out.push(demoEvent(day, "US", "Demo central bank rate decision", "rates", 3));
    if (d.getUTCDate() === 24) out.push(demoEvent(day, "NZ", "NZ holiday: Demo Day", "holiday", 1));
    if (d.getUTCDate() === 20) out.push(demoEvent(day, "US", "Results (expected)", "results", 3, { symbol: "DEMO1", source: "demo", confirmed: false, forecast: "EPS 1.2" }));
    if (d.getUTCDate() === 13) out.push(demoEvent(day, "NZ", "Ex-dividend", "dividend", 2, { symbol: "DEMO4.NZ", actual: "0.12 NZD" }));
  }
  return [...out, ...fundDays(first, Math.floor(to.getTime() / 86400000)).map((d) => d.event)];
}

/** Two years of one made-up release, a result a month. */
function demoReleases(country: string, title: string) {
  const r = rng(hash(country + title));
  const now = new Date();
  const text = (v: number) => v.toFixed(1) + "%";
  let was = 1.2;
  const list = [];
  for (let k = 23; k >= -1; k--) {
    const d = new Date(Date.UTC(now.getUTCFullYear(), now.getUTCMonth() - k, k < 0 ? 12 : 3 + Math.floor(r() * 5)));
    if (k >= 0 && d > now) continue;
    const v = Math.round((was * 0.6 + 0.5 + (r() - 0.5) * 1.2) * 10) / 10;
    const later = k > 0 && r() < 0.3 ? Math.round((v + (r() - 0.5)) * 10) / 10 : v;
    list.push({ date: iso(d), at: Math.floor(d.getTime() / 1000), period: new Date(Date.UTC(d.getUTCFullYear(), d.getUTCMonth() - 1, 1)).toLocaleDateString("en-NZ", { timeZone: "UTC", month: "short" }), actual: k < 0 ? null : text(v), forecast: text(Math.round((v + (r() - 0.5) * 0.6) * 10) / 10), previous: text(was), later: later === v ? null : text(later) });
    was = later;
  }
  return { country, title, past: list, long: /gdp|inflation|cpi/i.test(title) && ECO.some((x) => x[0] === `${country.toLowerCase()}_cpi`) ? demoHistory(`${country.toLowerCase()}_cpi`) : null };
}

function calendarMonth(year: number, month: number) {
  const first = new Date(Date.UTC(year, month - 1, 1));
  const start = new Date(first);
  start.setUTCDate(1 - ((first.getUTCDay() + 6) % 7));
  const events = demoEvents(new Date(start.getTime() - 86400000), new Date(Date.UTC(year, month, 7)));
  const weeks = [];
  const d = new Date(start);
  do {
    const week = [];
    for (let i = 0; i < 7; i++) {
      const day = iso(d);
      week.push({ date: day, in_month: d.getUTCMonth() === month - 1, events: events.filter((e) => e.date === day) });
      d.setUTCDate(d.getUTCDate() + 1);
    }
    weeks.push(week);
  } while (d.getUTCMonth() === month - 1);
  return { year, month, weeks, names: { DEMO1: "Demo One Corp", "DEMO4.NZ": "Demo Four Ltd" }, problems: [] };
}

function chartEvents(sym: string): CalEvent[] {
  const out: CalEvent[] = [];
  const r = rng(hash(sym + "ev"));
  const today = new Date();
  for (let q = -20; q <= 1; q++) {
    const d = new Date(today.getTime() + (q * 91 + 12) * 86400000);
    const day = iso(d);
    const est = 0.5 + r();
    out.push(demoEvent(day, "US", q > 0 ? "Results (expected)" : "Results", "results", 3, { symbol: sym, forecast: `EPS ${est.toFixed(2)}`, actual: q > 0 ? null : `EPS ${(est * (0.9 + r() * 0.25)).toFixed(2)}`, confirmed: q <= 0 }));
    const dv = new Date(d.getTime() + 20 * 86400000);
    if (q % 2 === 0) out.push(demoEvent(iso(dv), "US", "Ex-dividend", "dividend", 2, { symbol: sym, actual: "0.10 USD" }));
  }
  for (let m = -24; m <= 3; m++) {
    const d = new Date(Date.UTC(today.getUTCFullYear(), today.getUTCMonth() + m, 15));
    if (m % 2 === 0) out.push(demoEvent(iso(d), "US", "Demo central bank rate decision", "rates", 3));
    d.setUTCDate(11);
    out.push(demoEvent(iso(d), "US", "Demo CPI m/m", "data", 3, { forecast: "0.2%", actual: m < 0 ? "0.3%" : null }));
  }
  return out.sort((a, b) => a.date.localeCompare(b.date));
}

function demoNews(sym: string, days: number): Story[] {
  const r = rng(hash(sym + "news"));
  const n = Math.min(40, Math.round(days / 6));
  return Array.from({ length: n }, (_, i) => {
    const at = NOW - Math.floor(r() * days * 86400);
    return { symbols: [sym], id: String(i), title: `Demo headline ${i + 1} about ${sym}`, at, articles: 1 + Math.floor(r() * 9), outlets: 1 + Math.floor(r() * 5), score: null, market_moving: r() > 0.85, outlet_names: ["Demo Paper"], link: "" };
  }).sort((a, b) => a.at - b.at);
}

const DEMO_TOLD: [string, string, boolean][] = [
  ["Half year results", "results", true], ["Widget contract won", "news", true], ["Trading halt", "halt", false], ["New chief financial officer appointed", "people", false], ["Notice of annual meeting", "meeting", false],
  ["Dividend/Distribution", "dividend", false], ["Sale of the example warehouse", "deal", true], ["Site visit presentation", "news", false], ["Ongoing Disclosure Notice", "holders", false], ["Change in substantial holding", "holders", false],
  ["Application for quotation of securities", "shares", false], ["Net asset value", "fund", false],
];
function demoAnnounced(sym: string, days: number): import("./types").Announced[] {
  if (!/\.(NZ|AX)$/.test(sym)) return [];
  const exchange = sym.endsWith(".NZ") ? "NZX" : "ASX", r = rng(hash(sym + "told")), followed = watch.some((w) => w.items.some((i) => i.symbol === sym));
  return Array.from({ length: 40 }, (_, i) => {
    const [title, about, sensitive] = DEMO_TOLD[Math.floor(r() * DEMO_TOLD.length)], at = NOW - Math.floor(((i + r()) / 40) ** 2 * 370 * 86400), weight = sensitive || about === "halt" ? "sensitive" : ["holders", "shares", "fund"].includes(about) ? "routine" : "news";
    return { id: `${exchange.toLowerCase()}:${hash(sym) % 90000}${i}`, symbol: sym, at, title: `Demo: ${title}`, sort: "", sensitive, exchange, about, weight: weight as import("./types").Weight, name: quote(sym).name ?? null, followed, change: r() > 0.1 ? (r() - 0.5) * (weight === "sensitive" ? 0.12 : 0.03) : null };
  }).filter((x) => x.at >= NOW - days * 86400);
}
const demoTold = (sym: string, days: number, all: boolean): Story[] => demoAnnounced(sym, days).filter((x) => x.weight === "sensitive" || (all && x.weight === "news")).map((x) => ({ symbols: [sym], id: x.id, title: x.title, at: x.at, articles: 0, outlets: 0, score: null, market_moving: x.weight === "sensitive", outlet_names: [], link: x.id, exchange: x.exchange }));

function demoFeed(sym: string, days: number) {
  const watched = watch.flatMap((w) => w.items.map((i) => i.symbol)).filter(Boolean);
  const all = [...new Set(watched)].flatMap((s) => [...demoNews(s, days).slice(-4), ...demoTold(s, days, false)]).sort((a, b) => b.at - a.at);
  const r = rng(hash("market" + days));
  const market = Array.from({ length: 25 }, (_, i) => ({ symbols: [], id: "m" + i, title: `Demo markets story ${i + 1}: shares, rates and currencies`, at: NOW - Math.floor(r() * days * 86400), articles: 3 + Math.floor(r() * 30), outlets: 2 + Math.floor(r() * 20), score: 90 - i * 3, market_moving: i < 4, outlet_names: ["Demo Paper"], link: "" }));
  return { symbol: sym, this: [...demoNews(sym, days), ...demoTold(sym, days, true)].sort((x, y) => y.at - x.at), watchlist: all, market, note: null, base: "" };
}

// ── Economy (made-up figures) ──────────────────────────────────────────────

const ECO: [string, string, string, string, string, number, number][] = [
  // key, country, group, label, unit, level, wiggle
  ["nz_3m", "NZ", "Rates", "3-month rate", "%", 3.1, 1.6], ["nz_10y", "NZ", "Rates", "10-year government bond", "%", 4.4, 1.1],
  ["nz_cpi", "NZ", "Prices", "Inflation (year)", "%", 2.4, 1.8], ["nz_house", "NZ", "Prices", "House prices (year)", "%", 1.5, 7],
  ["nz_unemp", "NZ", "Jobs and growth", "Unemployment", "%", 5.1, 1.0], ["nz_gdp", "NZ", "Jobs and growth", "GDP growth (quarter)", "%", 0.4, 0.8],
  ["us_fed", "US", "Rates", "Fed rate (top of range)", "%", 3.75, 2], ["us_2y", "US", "Rates", "2-year Treasury", "%", 3.6, 1.5], ["us_10y", "US", "Rates", "10-year Treasury", "%", 4.2, 1.1],
  ["us_cpi", "US", "Prices", "Inflation (year)", "%", 2.8, 1.6], ["us_core", "US", "Prices", "Core inflation (year)", "%", 3.0, 1.2], ["us_house", "US", "Prices", "House prices (year)", "%", 2.1, 5],
  ["us_unemp", "US", "Jobs and growth", "Unemployment", "%", 4.2, 0.9], ["us_jobs", "US", "Jobs and growth", "Jobs added (month)", "k", 120, 140], ["us_gdp", "US", "Jobs and growth", "GDP growth (annualised)", "%", 2.0, 2.2], ["us_mood", "US", "Jobs and growth", "Consumer sentiment", "", 64, 12],
  ["au_3m", "AU", "Rates", "3-month rate", "%", 3.7, 1.3], ["au_10y", "AU", "Rates", "10-year government bond", "%", 4.3, 1], ["au_cpi", "AU", "Prices", "Inflation (year)", "%", 3.1, 1.5], ["au_house", "AU", "Prices", "House prices (year)", "%", 4, 6], ["au_unemp", "AU", "Jobs and growth", "Unemployment", "%", 4.3, 0.8], ["au_gdp", "AU", "Jobs and growth", "GDP growth (quarter)", "%", 0.5, 0.6],
];
const ECO_NAMES: Record<string, string> = { NZ: "New Zealand", US: "United States", AU: "Australia", EU: "Euro area", GB: "United Kingdom", JP: "Japan", CN: "China", CA: "Canada" };
const ECO_KEY_ROWS = ["policy", "swap", "mort2", "10y", "cpi", "core", "unemp", "jobs", "wage", "gdp", "bci", "cci", "median", "dairy", "twi", "trade"];
const ECO_ROWS: [string, string, string, string, number, number][] = [
  // row, group, label, unit, level, wiggle: filled in for each country that has none above
  ["policy", "Rates", "Policy rate", "%", 3, 1.5], ["10y", "Rates", "10-year government bond", "%", 3.6, 1], ["cpi", "Prices", "Inflation (year)", "%", 2.4, 1.8], ["core", "Prices", "Core inflation (year)", "%", 2.5, 1],
  ["unemp", "Jobs and growth", "Unemployment", "%", 5, 1], ["wage", "Jobs and growth", "Pay per worker (year)", "%", 3, 1], ["gdp", "Jobs and growth", "GDP growth (quarter)", "%", 0.4, 0.7],
  ["bci", "Mood and spending", "Business confidence", "", 100, 2.5], ["cci", "Mood and spending", "Consumer confidence", "", 99.5, 3], ["retail", "Mood and spending", "Retail volumes (year)", "%", 1.2, 2.5],
  ["twi", "Housing, trade and debt", "Real exchange rate", "", 98, 6], ["shares", "Housing, trade and debt", "Share prices (year)", "%", 7, 9], ["debt", "Housing, trade and debt", "Government debt (% of GDP)", "", 80, 40], ["ca", "Housing, trade and debt", "Current account (% of GDP)", "", -1, 4],
];
const ecoKey = (c: string, row: string) => (c === "US" && row === "policy" ? "us_fed" : c === "EU" && row === "policy" ? "eu_ecb" : c === "US" && row === "gdp" ? "us_gdpq" : `${c.toLowerCase()}_${row}`);
for (const c of Object.keys(ECO_NAMES)) for (const [row, group, label, unit, level, wiggle] of ECO_ROWS) {
  if (!ECO.some((r) => r[0] === ecoKey(c, row))) ECO.push([ecoKey(c, row), c, group, c === "NZ" && row === "policy" ? "OCR" : label, unit, level, wiggle]);
}
ECO.push(["nz_mort2", "NZ", "Rates", "2-year mortgage", "%", 5.1, 1], ["nz_median", "NZ", "Housing, trade and debt", "Median house price ($000)", "", 780, 60], ["nz_dairy", "NZ", "Housing, trade and debt", "Dairy prices (ANZ index)", "", 210, 40]);

function ecoPoints(key: string): [string, number][] {
  const row = ECO.find((r) => r[0] === key)!;
  const yearly = /_debt|_ca$/.test(key);
  const quarterly = /gdp|cpi|house|nz_unemp/.test(key) && !key.startsWith("us_");
  const n = yearly ? 40 : quarterly ? 100 : 300;
  let seed = [...key].reduce((a, c) => a + c.charCodeAt(0), 0);
  const phase = seed % 7;
  const rnd = () => ((seed = (seed * 9301 + 49297) % 233280) / 233280);
  const out: [string, number][] = [];
  for (let i = 0; i < n; i++) {
    const months = yearly ? (n - 1 - i) * 12 + 10 : quarterly ? (n - 1 - i) * 3 + 1 : n - 1 - i;
    const d = new Date(Date.UTC(2026, 10 - months, 1)).toISOString().slice(0, 10);
    const v = row[5] + row[6] * Math.sin(i / (quarterly ? 9 : 27) + phase) * 0.8 + row[6] * 0.3 * Math.sin(i / 70) + (rnd() - 0.5) * row[6] * 0.06;
    out.push([d, Math.round(v * 100) / 100]);
  }
  return out;
}

function ecoSummary(pts: [string, number][], stale = false) {
  const gap = Math.round((Date.parse(pts[1][0]) - Date.parse(pts[0][0])) / 86400000);
  const vals = pts.map((p) => p[1]);
  const last = vals[vals.length - 1], prev = vals[vals.length - 2];
  const ten = vals.slice(-Math.min(vals.length, pts[1] && Date.parse(pts[1][0]) - Date.parse(pts[0][0]) > 40 * 86400000 ? 40 : 120));
  const lo = Math.min(...ten), hi = Math.max(...ten);
  const notes = last >= hi ? ["Highest since Mar 2019"] : last <= lo ? ["Lowest since Aug 2020"] : [];
  return { value: last, date: pts[pts.length - 1][0], prev, change: last - prev, year_ago: vals[vals.length - 1 - Math.round(365 / gap)] ?? null, low10: lo, high10: hi, rank10: hi > lo ? (last - lo) / (hi - lo) : 0.5, streak: 0, stale, notes, gap };
}

function demoHistory(key: string) {
  const r = ECO.find((x) => x[0] === key)!;
  const points = ecoPoints(key);
  return { key, label: r[3], unit: r[4], why: "Made-up figures for the browser demo.", series: "DEMO", country: r[1], points, summary: ecoSummary(points), target: /_cpi$|_core$/.test(key) ? (["NZ", "CA"].includes(r[1]) ? [1, 3] : [2, 2]) : null };
}

function demoEconomy(country: string) {
  const tiles = ECO.filter((r) => r[1] === country).map((r) => {
    const pts = ecoPoints(r[0]);
    return { key: r[0], country: r[1], group: r[2], label: r[3], unit: r[4], why: "Made-up figures for the browser demo.", series: "DEMO", summary: ecoSummary(pts), spark: pts.slice(-60), problem: null, order: ((i) => (i < 0 ? null : i))(ECO_KEY_ROWS.findIndex((k) => ecoKey(country, k) === r[0])) };
  });
  const rel = (date: string, title: string, impact: number, kind: string, actual: string | null, forecast: string | null, previous: string | null, surprise: number | null, fx: number | null, ix: number | null, expects: string | null = null) =>
    ({ date, at: null, title, impact, kind, actual, forecast, previous, surprise, fx_move: fx, index_move: ix, expects, usual_miss: expects && "0.3", about: !!expects });
  const fx = { NZ: ["NZD", "NZX 50"], US: ["USD", "S&P 500"], AU: ["AUD", "ASX 200"] }[country] ?? ["USD", "S&P 500"];
  return {
    country, name: ECO_NAMES[country] ?? country, tiles, fx_label: fx[0], index_label: fx[1], note: null,
    outlook_years: [2022, 2023, 2024, 2025, 2026, 2027, 2028, 2029, 2030, 2031], outlook_from: 2026,
    outlook: [
      { label: "GDP growth", unit: "%", values: [2.4, 0.7, 0.3, 1.1, 1.6, 2.2, 2.4, 2.3, 2.2, 2.1] },
      { label: "Inflation (year average)", unit: "%", values: [7.2, 5.7, 2.9, 2.6, 2.4, 2.1, 2.0, 2.0, 2.0, 2.0] },
      { label: "Unemployment", unit: "%", values: [3.3, 3.8, 4.8, 5.2, 5.0, 4.7, 4.5, 4.4, 4.3, 4.3] },
      { label: "Government debt", unit: "% of GDP", values: [49.8, 45.9, 48.2, 51.0, 52.4, 52.9, 52.6, 51.8, 50.7, 49.5] },
      { label: "Current account", unit: "% of GDP", values: [-8.8, -6.9, -6.2, -5.1, -4.6, -4.2, -4.0, -3.8, -3.7, -3.6] },
    ],
    releases: [
      rel("2026-12-18", "GDP q/q", 3, "data", "0.4%", "0.3%", "0.2%", 0.1, 0.42, -0.18),
      rel("2026-12-10", "Card spending m/m", 1 + 1, "data", "-0.3%", "0.2%", "0.5%", -0.5, -0.21, 0.05),
      rel("2026-11-26", "Rate decision", 3, "rates", "2.25%", "2.25%", "2.50%", 0, -0.35, 0.61),
      rel("2026-11-05", "Unemployment rate", 3, "data", "5.2%", "5.3%", "5.3%", -0.1, 0.11, 0.02),
    ],
    upcoming: [
      rel("2026-12-23", "Trade balance", 2, "data", null, "-450M", "-1.2B", null, null, null),
      rel("2027-01-21", "CPI q/q", 3, "data", null, "0.5%", "0.6%", null, null, null),
      rel("2027-01-21", "Inflation (year)", 3, "data", null, null, "2.6%", null, null, null, "2.4%"),
      rel("2027-02-18", "Rate decision", 3, "rates", null, null, null, null, null, null),
    ],
  };
}

function demoBrief(country: string) {
  const place = ECO_NAMES[country] ?? country;
  const item = (id: string, code: string, tag: string, head: string, detail: string, chart: string) => ({ id, code, tag, head, detail, chart });
  return {
    picture: [
      { title: place, text: "Made-up demo text. Inflation is 2.6%, inside the 1% to 3% target and falling. The policy rate is 2.25%, and unemployment is 5.2%." },
      { title: "Other economies", text: "Inflation is above target in 2 of the other 7. Rates went up last in Australia and down last in Canada." },
      { title: "Growth", text: "Fastest over the last quarter: China, 1.1%. Shrinking: Japan." },
      { title: "Markets, a month", text: "Demo index up 2.1%, S&P 500 up 1.4%, oil down 6.0%." },
    ],
    missed: [
      item("d1", country, "RATES", `${place}: rate cut to 2.25% in November`, "The third cut in a row, from 3.00% in June.", "policy"),
      item("d2", "AU", "PRICES", "Australia: inflation back above target", "3.4% in the year to October, from 2.9%. The target is 2% to 3%.", "cpi"),
      item("d3", "JP", "GROWTH", "Japan: the economy shrank", "Down 0.2% over the quarter, after growing 0.4%.", "gdp"),
      item("d4", "", "MARKETS", "Demo oil down 12% in a month", "Its biggest one-month fall since March 2025.", "BZ=F"),
      item("d5", "GB", "UNUSUAL", "UK: consumer confidence at its lowest since 2023", "Now 97.1.", "gb_cci"),
      item("d6", "US", "SURPRISE", "US retail sales missed", "0.1% against 0.4% expected on 16 December.", ""),
    ],
  };
}

function demoBanks(home: string) {
  const mk = (code: string, rate: number, stance: string, path: string, moved: string, by: number, year: number, infl: number, next: string | null, extra = {}) =>
    ({ code, rate, date: "2026-11-01", stance, path, moved, moved_by: by, year_change: year, inflation: infl, inflation_date: "2026-10-01", inflation_gap: 30, real: rate - infl, next, waiting: null, ...extra });
  const moves = Array.from({ length: 24 }, (_, i) => [new Date(Date.UTC(2026, 11 - 23 + i, 1)).toISOString().slice(0, 7), Math.max(0, Math.round(9 - i * 0.5 + 2 * Math.sin(i))), Math.max(0, Math.round((i - 11) * 0.6 + 2 * Math.cos(i)))]);
  return {
    lines: [
      { title: "Interest rates", text: `Made-up demo text. Rates are rising: 4 of 8 central banks have raised in six months and none has cut. In ${ECO_NAMES[home] ?? home} the policy rate is 1.0 points below inflation.` },
      { title: "After inflation", text: "Rates are below inflation in New Zealand and Australia. China has the highest after inflation, at 2.1%." },
      { title: "Next decisions", text: "Japan on 22 January; the US and Canada on 28 January; the UK and the euro area on 5 February (New Zealand dates)." },
    ],
    banks: [
      mk("NZ", 2.5, "raising", "First rise after cuts to 2.25%.", "2026-09-01", 0.25, 0, 3.5, "2027-02-10", { waiting: "2026-12-09" }),
      mk("US", 3.5, "hold", "Unchanged since March.", "2026-03-01", -0.25, -0.5, 2.9, "2027-01-28"),
      mk("AU", 4.1, "raising", "Raised twice since August, from 3.60%.", "2026-11-01", 0.25, 0.5, 4.4, "2027-02-09"),
      mk("EU", 2.25, "hold", "Unchanged since January.", "2026-01-01", 0.25, 0.25, 2, "2027-02-05", { real: null, inflation_date: "2025-12-01" }),
      mk("GB", 3.75, "raising", "First rise after cuts to 3.50%.", "2026-10-01", 0.25, -0.25, 3.1, "2027-02-05"),
      mk("JP", 1, "raising", "Raised 3 times since January, from 0.25%.", "2026-10-01", 0.25, 0.75, 1.8, "2027-01-22"),
      mk("CN", 2.9, "hold", "Unchanged since May 2025.", "2025-05-01", -0.1, 0, 0.8, null),
      mk("CA", 2.25, "cutting", "Cut once, from 2.50%.", "2026-10-01", -0.25, -0.25, 2.1, "2027-01-28"),
    ],
    others: ["Demoland", "Exampleton", "Placeholdia", "Samplestan", "Mockovia", "Testania", "Fictavia", "Notrealia", "Inventia"].map((name, i) => ({ place: `X${i}`, name, rate: 1.5 + i * 1.35, month: "2026-11", moved: i === 3 ? null : `2026-0${(i % 9) + 1}`, moved_by: i === 3 ? null : i % 2 ? 0.25 : -0.5, year_change: i % 2 ? 0.5 : -1 })),
    moves, counted: 17,
  };
}

function demoCompare() {
  const rows: [string, string, string][] = [["policy", "Central bank rate", "%"], ["cpi", "Inflation (year)", "%"], ["core", "Core inflation (year)", "%"], ["10y", "10-year government bond", "%"], ["gdp", "GDP growth (quarter)", "%"], ["unemp", "Unemployment", "%"], ["wage", "Pay per worker (year)", "%"], ["retail", "Retail volumes (year)", "%"], ["bci", "Business confidence", ""], ["cci", "Consumer confidence", ""], ["shares", "Share prices (year)", "%"], ["debt", "Government debt (% of GDP)", ""], ["ca", "Current account (% of GDP)", ""]];
  return rows.map(([row, label, unit]) => ({
    row, label, unit,
    cells: Object.keys(ECO_NAMES).map((country) => {
      const key = ecoKey(country, row), old = country === "EU" && row === "core", none = country === "CN" && (row === "core" || row === "wage");
      const summary = none ? null : ecoSummary(old ? ecoPoints(key).slice(0, -14) : ecoPoints(key), old);
      const v = summary?.value ?? 0;
      const tone = !summary || old ? "" : /cpi|core/.test(row) ? (v >= 4 ? "hot2" : v > 3 ? "hot" : v < 1.5 ? "cool" : "") : row === "gdp" && v < 0 ? "hot" : row === "debt" && v >= 100 ? "hot" : "";
      return { country, key, summary, tone };
    }),
  }));
}

// ── Company (made-up figures) ──────────────────────────────────────────────

function demoCompany(symbol: string) {
  const yr = (y: number, rev: number, ni: number) => ({
    end: `${y}-06-30`, currency: "USD", revenue: rev * 1e9, revenue_growth: null as number | null, gross_margin: 0.61, operating_margin: 0.27 + (y - 2023) * 0.01,
    net_margin: ni / rev, net_income: ni * 1e9, income_growth: null as number | null, free_cash_flow: ni * 0.9e9, research: rev * 0.12e9, dividends_paid: ni * 0.3e9,
    cash: 8e9 + (y - 2023) * 1.5e9, debt: 6e9, net_cash: 2e9 + (y - 2023) * 1.5e9, equity: 30e9 + (y - 2023) * 4e9, return_on_equity: ni / (30 + (y - 2023) * 4), shares: 2.1e9,
  });
  const years = [yr(2023, 24.1, 4.2), yr(2024, 26.8, 5.0), yr(2025, 30.2, 6.1), yr(2026, 35.5, 7.9)];
  years.forEach((r, i) => { if (i) { r.revenue_growth = r.revenue! / years[i - 1].revenue! - 1; r.income_growth = r.net_income! / years[i - 1].net_income! - 1; } });
  const ev = (date: string, title: string, kind: string, forecast: string | null, actual: string | null, confirmed = true) =>
    ({ date, at: null, country: "US", title, kind, impact: 3, actual, forecast, previous: null, symbol, source: "demo", confirmed });
  return {
    symbol,
    profile: {
      symbol, name: "Example Widgets Inc", exchange: "NasdaqGS", currency: "USD", financial_currency: "USD", sector: "Technology", industry: "Semiconductor Equipment",
      country: "United States", city: "Springfield", website: "https://example.com", employees: 18400,
      summary: "Example Widgets makes the machines that other chipmakers use to print circuits, and sells service contracts for them. Made-up company for the browser demo: none of these figures are real.",
      officers: [["A. Example", "Chief Executive Officer"], ["B. Sample", "Chief Financial Officer"], ["C. Demo", "Chief Operating Officer"]],
      market_cap: 182e9, enterprise_value: 180e9, pe: 23.1, forward_pe: 19.4, peg: 1.3, price_to_book: 4.2, ev_to_ebitda: 15.8, dividend_yield: 0.011, payout_ratio: 0.26,
      beta: 1.35, low52: 61.2, high52: 98.4, revenue: 36.1e9, revenue_growth: 0.17, earnings_growth: 0.22, gross_margin: 0.61, operating_margin: 0.30, profit_margin: 0.22,
      return_on_equity: 0.18, cash: 12.5e9, debt: 6e9, free_cash_flow: 7.1e9, shares: 2.1e9, insiders: 0.004, institutions: 0.81, short_ratio: 1.9,
      target_low: 70, target_mean: 96, target_high: 125, recommendation: "buy", analysts: 31,
      estimates: [
        { period: "0q", end: "2026-12-31", eps: 1.02, eps_low: 0.95, eps_high: 1.09, eps_year_ago: 0.86, eps_analysts: 28, revenue: 9.6e9, revenue_low: 9.3e9, revenue_high: 9.9e9, revenue_year_ago: 8.4e9, revenue_analysts: 26, revenue_growth: 0.14, eps_growth: 0.19, eps_30d_ago: 1.01, eps_90d_ago: 0.97, up_30d: 4, down_30d: 1, currency: "USD" },
        { period: "+1q", end: "2027-03-31", eps: 1.05, eps_low: 0.96, eps_high: 1.15, eps_year_ago: 0.79, eps_analysts: 27, revenue: 9.9e9, revenue_low: 9.4e9, revenue_high: 10.3e9, revenue_year_ago: 8.6e9, revenue_analysts: 25, revenue_growth: 0.15, eps_growth: 0.33, eps_30d_ago: 1.05, eps_90d_ago: 1.03, up_30d: 2, down_30d: 2, currency: "USD" },
        { period: "0y", end: "2027-06-30", eps: 4.21, eps_low: 3.98, eps_high: 4.5, eps_year_ago: 3.76, eps_analysts: 31, revenue: 39.8e9, revenue_low: 38.5e9, revenue_high: 41.0e9, revenue_year_ago: 35.5e9, revenue_analysts: 30, revenue_growth: 0.12, eps_growth: 0.12, eps_30d_ago: 4.19, eps_90d_ago: 4.08, up_30d: 5, down_30d: 1, currency: "USD" },
        { period: "+1y", end: "2028-06-30", eps: 4.74, eps_low: 4.2, eps_high: 5.3, eps_year_ago: 4.21, eps_analysts: 29, revenue: 43.9e9, revenue_low: 41.2e9, revenue_high: 46.8e9, revenue_year_ago: 39.8e9, revenue_analysts: 28, revenue_growth: 0.10, eps_growth: 0.13, eps_30d_ago: 4.75, eps_90d_ago: 4.79, up_30d: 1, down_30d: 3, currency: "USD" },
      ],
    },
    quote: { symbol, name: "Example Widgets", currency: "USD", exchange: "NMS", price: 86.75, prev_close: 85.1, day_high: 87.2, day_low: 84.9, volume: 5.2e6, market_time: null, updated_at: 0, error: null },
    place52: (86.75 - 61.2) / (98.4 - 61.2), to_target: 96 / 86.75 - 1,
    years, quarters: [], revenue_cagr: Math.pow(35.5 / 24.1, 1 / 3) - 1, income_cagr: Math.pow(7.9 / 4.2, 1 / 3) - 1,
    upcoming: [ev("2027-01-28", "Results (expected)", "results", "EPS 1.02", null, false), ev("2027-02-11", "Ex-dividend", "dividend", null, null)],
    results: [ev("2026-10-29", "Results Q3 2026", "results", "EPS 0.94", "EPS 1.01 (+7.4%)"), ev("2026-07-30", "Results Q2 2026", "results", "EPS 0.88", "EPS 0.90 (+2.3%)"), ev("2026-04-29", "Results Q1 2026", "results", "EPS 0.81", "EPS 0.79 (-2.5%)")],
    dividends: [ev("2026-11-12", "Ex-dividend", "dividend", null, "0.24 USD"), ev("2026-08-13", "Ex-dividend", "dividend", null, "0.24 USD")],
    filings: [ev("2026-10-30", "Quarterly report filed (10-Q)", "company", null, null), ev("2026-08-20", "Annual report filed (10-K)", "company", null, null)],
    forecast: { inputs: { price: 86.75, revenue: 35.5e9, value_now: 7.9e9 * 23.1, margin_now: 7.9 / 35.5, pe_now: 23.1, growth: 0.10, margin: 7.9 / 35.5, pe: 19.4, years: 5, dilution: 0 },
      basis: ["Growth: analysts' revenue estimate for next year", "Margin: profit margin in the year to 2026-06-30", "P/E: forward P/E today"] },
    fetched_at: Math.floor(Date.now() / 1000), note: null,
  };
}

// The same sums as mm-core's forecast.rs, for the browser demo only.
function demoForecast(i: { price: number; revenue: number; value_now: number; margin_now: number | null; pe_now: number | null; growth: number; margin: number; pe: number; years: number; dilution: number }) {
  const run = (name: string, g: number, m: number, pe: number) => {
    const n = Math.max(1, Math.min(15, i.years)), path: number[] = [];
    let revenue = i.revenue, profit = 0;
    for (let y = 1; y <= n; y++) {
      const t = y / n, mm = i.margin_now == null ? m : i.margin_now + (m - i.margin_now) * t, pp = i.pe_now && i.pe_now > 0 ? i.pe_now + (pe - i.pe_now) * t : pe;
      revenue = i.revenue * (1 + g) ** y; profit = revenue * mm;
      path.push((i.price * Math.max(0, profit * pp)) / i.value_now / (1 + i.dilution) ** y);
    }
    const price = path[path.length - 1];
    return { name, growth: g, margin: m, pe, path, revenue, profit, price, yearly: price > 0 ? (price / i.price) ** (1 / n) - 1 : -1 };
  };
  const solve = (target: number) => {
    let lo = -0.5, hi = 1;
    const f = (g: number) => run("mid", g, i.margin, i.pe).yearly - target;
    if (f(lo) > 0 || f(hi) < 0) return null;
    for (let k = 0; k < 60; k++) { const mid = (lo + hi) / 2; if (f(mid) < 0) lo = mid; else hi = mid; }
    return (lo + hi) / 2;
  };
  return { cases: [run("low", i.growth - 0.05, i.margin * 0.85, i.pe * 0.75), run("mid", i.growth, i.margin, i.pe), run("high", i.growth + 0.05, i.margin * 1.15, i.pe * 1.25)], growth_for_10: solve(0.1), growth_for_0: solve(0) };
}

const DEMO_REPORT = { id: 1, symbol: "EXW", title: "FY2026 annual report", file: "demo.pdf", added_at: 1797800000, pages: 96, summary: "{}", model: "demo-model:8b", read_at: 1797801000 };
const DEMO_SUMMARY = {
  period: "Year to 30 June 2026", headline: "A record year: sales rose 18% on demand for the newest machines, and profit grew faster than sales. The company expects slower growth next year as two big customers pause orders.",
  figures: [
    { measure: "Revenue", this: "$35.5b", last: "$30.2b", change: "+18%", page: 14, checked: true },
    { measure: "Net profit", this: "$7.9b", last: "$6.1b", change: "+30%", page: 14, checked: true },
    { measure: "Earnings per share", this: "$3.76", last: "$2.90", change: "+30%", page: 15, checked: true },
    { measure: "Dividend per share", this: "96c", last: "88c", change: "+9%", page: 9, checked: true },
    { measure: "Gross margin", this: "61.2%", last: "60.8%", change: "+0.4 pts", page: 22, checked: false },
    { measure: "Net cash", this: "$6.5b", last: "$5.0b", change: "+30%", page: 41, checked: true },
  ],
  changes: [{ text: "New factory opened in the second half", page: 6, checked: true }, { text: "Service revenue now reported as its own segment", page: 23, checked: true }],
  outlook: [{ text: "Growth of 5-8% expected next year", page: 8, checked: true }, { text: "Two large customers pausing orders until mid-2027", page: 8, checked: true }],
  dividends: [{ text: "Final dividend of 48c, up 4c", page: 9, checked: true }],
  debt: [{ text: "No new borrowing; $1b of bonds repaid", page: 41, checked: true }],
  risks: [{ text: "Export rules could limit sales to one region", page: 47, checked: true }, { text: "Customer concentration: top five are 61% of sales", page: 52, checked: false }],
  tone: "confident, a little cautious",
};

/** Fourteen made-up years for a made-up company. `n` changes its size and shape. */
function demoDeep(symbol: string, n = 0): DeepView {
  const grow = [0.06, 0.09, -0.04, 0.12, 0.15, 0.08, 0.02, -0.07, 0.21, 0.18, 0.11, 0.05, 0.18];
  const years = Array.from({ length: 14 }, (_, i) => ({ label: `FY${2013 + i}`, end: `${2013 + i}-06-30`, source: i === 13 ? "Yahoo" : "SEC", url: null }));
  const revenue = [9.8e9 / (1 + n)];
  grow.forEach((g, i) => revenue.push(revenue[i] * (1 + g - n * 0.012)));
  const each = (f: (r: number, i: number) => number) => revenue.map(f);
  const margin = (i: number) => 0.14 + i * 0.009 - (i === 7 ? 0.05 : 0) - n * 0.02;
  const op = each((r, i) => r * margin(i)), net = op.map((x) => x * 0.77), free = each((r, i) => r * (margin(i) * 0.8 - (i === 8 ? 0.06 : 0)));
  const shares = each((_, i) => 2.2e9 * (1 - i * 0.008));
  const line = (key: string, label: string, group: string, unit: DeepUnit, values: (number | null)[], about: string | null = null) => ({ key, label, group, unit, about, values });
  const change = (v: number[]) => v.map((x, i) => (i && v[i - 1] > 0 ? x / v[i - 1] - 1 : null));
  const rows = [
    line("revenue", "Revenue", "Sales and profit", "money", revenue), line("revenue_growth", "Revenue growth", "Sales and profit", "percent", change(revenue), "On the year before"),
    line("operating_profit", "Operating profit", "Sales and profit", "money", op, "Before interest and tax"), line("net_profit", "Net profit", "Sales and profit", "money", net),
    line("operating_margin", "Operating margin", "Margins", "percent", each((_, i) => margin(i))),
    line("research", "Research and development", "Where the money goes", "money", each((r, i) => r * (0.08 + i * 0.002))),
    line("free_cash", "Free cash flow", "Cash", "money", free, "Cash from the business less capital spending"),
    line("net_cash", "Net cash", "What it owns and owes", "money", each((r, i) => r * (-0.2 + i * 0.029)), "Cash and short investments less debt"),
    line("eps", "Earnings per share", "For each share", "each", net.map((x, i) => x / shares[i]), "On today's share count after splits"),
    line("dividend", "Dividend per share", "For each share", "each", each((_, i) => 0.3 + i * 0.051)), line("shares", "Shares", "For each share", "shares", shares),
    line("return_on_capital", "Return on capital", "How well it uses money", "percent", each((_, i) => margin(i) * 0.9), "Operating profit after tax against equity plus debt"),
    line("staff", "Staff", "People", "count", each((_, i) => 21000 + i * 1450 - (i === 7 ? 2600 : 0))),
  ];
  const parts = (names: string[], from: number[], drift: number[]) => {
    const mix = revenue.map((_, i) => { const w = from.map((x, k) => Math.max(0.01, x + drift[k] * i)); const t = w.reduce((p, q) => p + q, 0); return w.map((x) => x / t); });
    return names.map((name, k) => ({ name, values: revenue.map((r, i) => (i < 4 ? null : r * mix[i][k])) }));
  };
  const span = (a: number, b: number) => ({
    from: years[a].label, to: years[b].label, years: b - a, revenue_growth: (revenue[b] / revenue[a]) ** (1 / (b - a)) - 1, eps_growth: ((net[b] / shares[b]) / (net[a] / shares[a])) ** (1 / (b - a)) - 1,
    operating_margin_then: margin(a), operating_margin_now: margin(b), free_cash_margin_now: free[b] / revenue[b], return_on_capital: margin(b) * 0.9, shares_change: shares[b] / shares[a] - 1, net_cash: revenue[b] * 0.177, loss_years: 0, down_years: n > 2 ? 3 : 1,
  });
  const s = symbol.toUpperCase();
  return {
    symbol: s, name: `${s} (made-up figures)`, currency: "USD", years, rows,
    findings: [
      { year: "FY2026", tone: "good", weight: 3, text: "Revenue rose 18% to $28.2B, the fastest since FY2023." }, { year: "FY2026", tone: "good", weight: 2, text: "Operating margin reached 25.7%, the highest of the 14 years." },
      { year: "FY2023", tone: "good", weight: 3, text: "Revenue rose 18% after a jump of 21% the year before." }, { year: "FY2021", tone: "bad", weight: 2, text: "Revenue fell 7% and free cash flow fell 17%: capital spending almost doubled." },
      { year: "FY2020", tone: "bad", weight: 4, text: "Operating margin dropped 4.1 points to 15.3%." }, { year: "FY2020", tone: "note", weight: 1, text: "Staff fell by 1,150." },
      { year: "FY2016", tone: "note", weight: 1, text: "Net debt became net cash the year after." },
    ],
    splits: [
      { title: "Sales by division", unit: null, parts: parts(["Machines", "Service and parts", "Software"], [0.72, 0.22, 0.06], [-0.012, 0.004, 0.014]) },
      { title: "Sales by region", unit: null, parts: parts(["North America", "Europe", "Asia Pacific", "Other"], [0.48, 0.27, 0.2, 0.05], [-0.006, -0.004, 0.013, 0]) },
    ],
    notes: [{ year: "FY2020", kind: "change", text: "Closed two older factories and moved the work to a new site.", source: "FY2020 annual report", page: 12 }],
    added: [{ year: "FY2026", figures: 27, reports: [{ title: "FY2026 annual report", url: null, read_on: "2026-08-20" }] }], problem: null, beside: [],
    reports: years.slice(-6).map((y, i) => ({ id: 1, year: y.label, title: `${y.label} annual report`, pages: 96 + i * 4, read_at: i > 3 ? 1797801000 : null, summary: i > 3 ? DEMO_SUMMARY : null })),
    ten: span(3, 13), five: span(8, 13), share_splits: ["2 for 1 in FY2019"], sec: true, fetched_at: 1797800000, note: null,
  };
}

function demoBeside(symbol: string): DeepList["rows"] {
  const [own, ...rest] = demoDeepList().rows.filter((r) => r.symbol !== "EXB");
  const why = ["Makes the same machines in Australia and New Zealand", "Largest maker of machines", "Also sells service and parts", "Up and coming"];
  return [{ ...own, symbol: symbol.toUpperCase() }, ...rest.map((r, i) => ({ ...r, why: why[i] }))];
}

function demoDeepList(): DeepList {
  const rows = ["EXA", "EXB", "EXC.NZ", "EXD", "EXE", "EXF.AX"].map((s, i) => {
    const d = demoDeep(s, i);
    return { symbol: s, name: `Example company ${i + 1}`, currency: "USD", years: 14, stretch: d.ten, revenue: d.rows[0].values, reports: i % 3 ? 10 : 6, read: i % 3 ? 0 : 2, followed: i < 3, related_to: i < 3 ? [] : i === 4 ? ["EXA", "EXC.NZ"] : ["EXA"], why: null };
  });
  return { rows, waiting: 2, without: ["EXFUND"], reading: false };
}

// Made-up company details for the watchlist columns in the browser demo.
// ── Made-up model readings for the browser demo ───────────────────────────
function demoRegimes() {
  const mk: [string, string, number][] = [["^GSPC", "S&P 500", 0], ["^IXIC", "Nasdaq", 1], ["^NZ50", "NZX 50", 1], ["^AXJO", "ASX 200", 2], ["^FTSE", "FTSE 100", 0], ["^GDAXI", "DAX", 1], ["^N225", "Nikkei 225", 1], ["^HSI", "Hang Seng", 2], ["^KS11", "KOSPI (Korea)", 0], ["GC=F", "Gold", 1], ["BZ=F", "Brent oil", 2], ["NZDUSD=X", "NZD/USD", 0], ["BTC-USD", "Bitcoin", 2]];
  return mk.map(([symbol, name, st], k) => {
    const strip: number[] = [];
    let cur = 1;
    for (let i = 0; i < 250; i++) { if ((i * 7 + k * 13) % 41 === 0) cur = (cur + 1 + (i % 2)) % 3; strip.push(i > 230 ? st : cur); }
    const probs = [0.1, 0.15, 0.1]; probs[st] = 0.85 - (k % 5) * 0.07;
    return { symbol, name, state: st, probs, days_in: 19 - (k % 5) * 4, ret: [0.16, 0.07, -0.21], vol: [0.09, 0.15, 0.34], stay: [0.985, 0.97, 0.93], strip, last_day: Math.floor(Date.now() / 86400000) - 1, years: 10.9 };
  });
}
const rnd = (seed: number) => () => ((seed = (seed * 16807) % 2147483647) / 2147483647);
function demoCorr(q: import("./types").CorrQuery) {
  const syms = (q.symbols ?? []).slice(0, 25);
  if (syms.length < 2) return { symbols: syms, missing: [], returns: 0, weekly: false, a: 0, b: 0, now: [], year_ago: [], usual: [], days: [], average: [], pair: null, status: "Pick at least two shares." };
  const n = syms.length, r = rnd(11);
  const grp = (s: string) => (s.endsWith(".NZ") ? 0 : s.endsWith(".AX") ? 1 : 2);
  const usual = syms.map((a, i) => syms.map((b, j) => (i === j ? 1 : grp(a) === grp(b) ? 0.45 + ((i * j) % 5) * 0.05 : 0.15 + ((i + j) % 4) * 0.04)));
  for (let i = 0; i < n; i++) for (let j = 0; j < i; j++) usual[i][j] = usual[j][i];
  const shift = (k: number) => usual.map((row, i) => row.map((c, j) => (i === j ? 1 : Math.max(-0.3, Math.min(0.95, c + k * (((i * 3 + j * 5) % 7) / 7 - 0.3))))));
  const now = shift(0.35), year_ago = shift(-0.2);
  for (let i = 0; i < n; i++) for (let j = 0; j < i; j++) { now[i][j] = now[j][i]; year_ago[i][j] = year_ago[j][i]; }
  const T = q.weekly ? 156 : 750, today = Math.floor(Date.now() / 86400000);
  const days = Array.from({ length: T }, (_, i) => today - Math.round((T - i) * (q.weekly ? 7 : 1.45)));
  const average = days.map((_, i) => 0.3 + 0.12 * Math.sin(i / (T / 5)) + (i > T * 0.8 ? 0.15 : 0) + (r() - 0.5) * 0.04);
  const pair = q.pair ? days.map((_, i) => usual[q.pair![0]][q.pair![1]] + 0.2 * Math.sin(i / (T / 7)) + (r() - 0.5) * 0.06) : null;
  return { symbols: syms, missing: [], returns: T, weekly: !!q.weekly, a: 0.02, b: 0.95, now, year_ago, usual, days, average, pair, status: "" };
}
function demoMix(q: import("./types").MixQuery) {
  const syms = (q.symbols ?? []).filter((s) => !s.startsWith("^") && !s.includes("=")).slice(0, 25);
  const cap = q.cap ?? 0.25;
  if (syms.length < 2) return { symbols: syms, missing: [], skipped: [], rows: [], mixes: [], avg_corr: 0, years: 0, cap, status: "Mixes need at least two shares in the list." };
  const capW = syms.map((s, i) => demoInfo(s, i).market_cap_usd);
  const tot = capW.reduce((a, b) => a + b, 0);
  const w = capW.map((x) => x / tot);
  const rows = syms.map((symbol, i) => {
    const vol = 0.18 + (i % 5) * 0.06, implied = 0.04 + vol * 0.25;
    const view = q.views?.find((v) => v.symbol === symbol);
    return { symbol, past: -0.05 + ((i * 7) % 9) * 0.05, vol, implied, blended: view ? implied + (view.ret - implied) * view.confidence * 0.8 : implied, market_w: w[i], view: view?.ret ?? null };
  });
  const capped = (v: number[]) => { const s = v.reduce((a, b) => a + b, 0); let x = v.map((y) => y / s); for (let k = 0; k < 20; k++) { const over = x.map((y) => Math.max(0, y - cap)).reduce((a, b) => a + b, 0); if (over < 1e-9) break; const free = x.filter((y) => y < cap).length || 1; x = x.map((y) => (y > cap ? cap : y + over / free)); } return x; };
  const mk = (key: string, name: string, note: string, raw: number[]) => { const weights = capped(raw); const ret = weights.reduce((a, y, i) => a + y * rows[i].blended, 0); const vol = Math.sqrt(weights.reduce((a, y, i) => a + (y * rows[i].vol) ** 2, 0) + 0.3 * weights.reduce((a, y, i) => a + y * rows[i].vol, 0) ** 2); return { key, name, note, weights, ret, vol, past: weights.reduce((a, y, i) => a + y * rows[i].past, 0) }; };
  return {
    symbols: syms, missing: [], skipped: (q.symbols ?? []).filter((s) => !syms.includes(s)), rows, avg_corr: 0.34, years: 2.9, cap, status: "",
    mixes: [
      mk("equal", "Equal", "The same in each share", syms.map(() => 1)),
      mk("market", "By market value", "Like an index of these shares: bigger companies get more", w),
      mk("least", "Least risk", "The mix that has swung the least, from how the shares moved together (Markowitz)", rows.map((r) => 1 / r.vol ** 2)),
      mk("bl", "Black-Litterman", "Starts from the market-value mix and leans towards your views by how sure you are", rows.map((r, i) => w[i] * (1 + 6 * (r.blended - r.implied)))),
      mk("sharpe", "Best return for risk", "Most expected return per unit of risk, using the blended returns", rows.map((r) => Math.max(0, r.blended / r.vol ** 2))),
      mk("past", "Best on past returns", "Most return per unit of risk over the period measured: past winners, a poor guide alone", rows.map((r) => Math.max(0.0001, r.past / r.vol ** 2))),
    ],
  };
}
function demoVs(q: { symbols: string[]; period?: number; own_market?: boolean }) {
  const P = q.period ?? 4;
  const syms = (q.symbols ?? []).filter((s) => !s.startsWith("^") && !s.includes("="));
  const len = [5, 21, 63, 245, 252, 1260][P];
  const pts = Math.min(len, 320);
  const mret = [0.004, 0.012, 0.031, 0.072, 0.078, 0.74];
  const market_path = Array.from({ length: pts }, (_, i) => mret[P] * (i / (pts - 1)) + 0.02 * Math.sin(i / 9) * (i / pts));
  const rows = syms.map((symbol, k) => {
    const r = rnd(k + 5);
    const tilt = ((k * 37) % 23) / 23 - 0.45;
    const excess = mret.map((_m, i) => (k === 1 && i === 5 ? null : tilt * [0.04, 0.09, 0.18, 0.4, 0.45, 1.3][i] + (r() - 0.5) * 0.02));
    const path: number[] = [];
    let x = 0;
    for (let i = 0; i < pts; i++) { x += (mret[P] + (excess[P] ?? 0)) / pts + (r() - 0.5) * 0.02; path.push(x); }
    const ex = excess[P];
    const lead = path.map((p, i) => p - market_path[i]);
    return { symbol, market: q.own_market ? (symbol.endsWith(".NZ") ? "^NZ50" : symbol.endsWith(".AX") ? "^AXJO" : "^GSPC") : "^GSPC", excess, ret: excess.map((e, i) => (e == null ? null : e + mret[i])), beta: 0.6 + (k % 6) * 0.15, corr: 0.3 + (k % 5) * 0.1, path: ex == null ? [] : path, lead: ex == null ? [] : lead };
  });
  const today = Math.floor(Date.now() / 86400000);
  return { periods: ["1W", "1M", "3M", "YTD", "1Y", "5Y"], period: P, market: q.own_market ? "home market" : "S&P 500", own_market: !!q.own_market, market_ret: mret, days: market_path.map((_, i) => today - Math.round(((pts - i) * len * 1.45) / pts)), market_path, rows, skipped: (q.symbols ?? []).filter((s) => !syms.includes(s)), status: "" };
}

function demoInfo(symbol: string, i: number) {
  const sectors = ["Technology", "Healthcare", "Utilities", "Industrials", "Financial Services", "Consumer Cyclical"];
  const nz = symbol.endsWith(".NZ"), au = symbol.endsWith(".AX");
  const cap = (i + 2) * (nz ? 2.1e9 : au ? 8.4e9 : 61e9);
  const fx = nz ? 0.58 : au ? 0.65 : 1;
  return {
    symbol, market: nz ? "New Zealand" : au ? "Australia" : "United States", sector: sectors[i % sectors.length], industry: "Demo industry", country: nz ? "New Zealand" : au ? "Australia" : "United States",
    market_cap: cap, market_cap_usd: cap * fx, currency: nz ? "NZD" : au ? "AUD" : "USD", pe: 12 + ((i * 7) % 30), forward_pe: 11 + ((i * 5) % 25), dividend_yield: i % 3 ? 0.005 * (i % 7) : null,
    beta: 0.6 + (i % 5) * 0.2, revenue_growth: -0.05 + (i % 6) * 0.04, profit_margin: 0.04 + (i % 5) * 0.05, to_target: -0.1 + (i % 5) * 0.08, recommendation: ["buy", "hold", "strong_buy"][i % 3], place52: (0.62 + i * 0.36) % 1, low52: 61.2, high52: 98.4,
    vol: 0.16 + (i % 6) * 0.07, vol_place: (i * 0.29) % 1, stretch: ((i * 13) % 9) / 2 - 2, half_life: i % 4 ? 8 + i * 3 : null, mean_price: 100 + i * 5,
    vs_1m: -0.06 + ((i * 7) % 11) * 0.012, vs_1y: -0.3 + ((i * 5) % 13) * 0.06,
  };
}

// Made-up Congress trades for the browser demo (invented members and demo tickers only).
const CG_MEMBERS: [string, string, string, string][] = [
  ["Alex Demo", "House", "I", "ZZ03"], ["Sam Sample", "House", "D", "ZZ01"], ["Pat Example", "Senate", "R", "ZY"],
  ["Lee Placeholder", "Senate", "D", "ZX"], ["Kim Testcase", "House", "R", "ZW07"], ["Jo Mockley", "House", "D", "ZV12"],
];
const CG_RANGES: [number, number][] = [[1001, 15000], [15001, 50000], [50001, 100000], [100001, 250000], [250001, 500000], [1000001, 5000000]];
let cgAll: import("./types").CongressTrade[] | null = null;
function cgTrades() {
  if (cgAll) return cgAll;
  let seed = 7;
  const r = () => ((seed = (seed * 16807) % 2147483647) / 2147483647);
  const out: import("./types").CongressTrade[] = [];
  const now = Date.now();
  for (let i = 0; i < 420; i++) {
    const [member, chamber, party, state] = CG_MEMBERS[Math.floor(r() * CG_MEMBERS.length)];
    const sym = `DEMO${String(1 + Math.floor(r() * 9)).padStart(2, "0")}`;
    const traded = new Date(now - Math.floor(r() * 900) * 86400000);
    const filed = new Date(Math.min(now, traded.getTime() + Math.floor(5 + r() * 40) * 86400000));
    const [low, high] = CG_RANGES[Math.min(CG_RANGES.length - 1, Math.floor(r() * r() * CG_RANGES.length))];
    const side = r() < 0.55 ? "buy" : r() < 0.95 ? "sell" : "exchange";
    out.push({ chamber: chamber as "House" | "Senate", member, state, party, ticker: sym, symbol: sym, asset: `${sym} Demo Corp`, side, partial: side === "sell" && r() < 0.3, owner: ["Self", "Spouse", "Joint"][Math.floor(r() * 3)], traded: traded.toISOString().slice(0, 10), filed: filed.toISOString().slice(0, 10), low, high, doc: String(i) });
  }
  out.sort((a, b) => b.traded.localeCompare(a.traded));
  return (cgAll = out);
}
function demoCongress(q: import("./types").CongressQuery) {
  const since = q.days ? new Date(Date.now() - q.days * 86400000).toISOString().slice(0, 10) : "";
  const t = cgTrades().filter((x) => x.traded >= since && (!q.symbol || x.symbol === q.symbol.toUpperCase()) && (!q.member || x.member.toLowerCase().includes(q.member.toLowerCase())) && (!q.chamber || x.chamber === q.chamber) && (!q.side || x.side === q.side));
  const mid = (x: import("./types").CongressTrade) => (x.low + x.high) / 2;
  const months = new Map<string, { month: string; bought: number; sold: number; buys: number; sells: number }>();
  for (const x of [...t].reverse()) {
    const m = months.get(x.traded.slice(0, 7)) ?? { month: x.traded.slice(0, 7), bought: 0, sold: 0, buys: 0, sells: 0 };
    if (x.side === "buy") { m.bought += mid(x); m.buys++; } else if (x.side === "sell") { m.sold += mid(x); m.sells++; }
    months.set(m.month, m);
  }
  const tally = (key: (x: import("./types").CongressTrade) => string, detail: (x: import("./types").CongressTrade) => string, other: (x: import("./types").CongressTrade) => string) => {
    const map = new Map<string, { name: string; detail: string; trades: number; bought: number; sold: number; last: string; top: string[]; c: Map<string, number> }>();
    for (const x of t) {
      const e = map.get(key(x)) ?? { name: key(x), detail: detail(x), trades: 0, bought: 0, sold: 0, last: "", top: [], c: new Map() };
      e.trades++;
      if (x.side === "buy") e.bought += mid(x); else if (x.side === "sell") e.sold += mid(x);
      if (x.traded > e.last) e.last = x.traded;
      e.c.set(other(x), (e.c.get(other(x)) ?? 0) + 1);
      map.set(e.name, e);
    }
    return [...map.values()].map(({ c, ...e }) => ({ ...e, top: [...c.entries()].sort((a, b) => b[1] - a[1]).map(([k]) => k).slice(0, 5) })).sort((a, b) => b.bought + b.sold - (a.bought + a.sold));
  };
  return {
    trades: t.slice(0, q.limit || 1500), matched: t.length, months: [...months.values()],
    members: tally((x) => x.member, (x) => `${x.chamber} ${x.party}-${x.state}`, (x) => x.symbol),
    symbols: tally((x) => x.symbol, (x) => x.asset, (x) => x.member),
    status: { trades: cgTrades().length, reports_read: 180, waiting: 0, paper: 3, checked_at: Math.floor(Date.now() / 1000) - 1800, error: null, senate: "Senate disclosures answered 403" },
  };
}

// Made-up "what happened next" results for the browser demo.
function demoAfter(q: import("./types").AfterQuery) {
  let seed = 11;
  const r = () => ((seed = (seed * 16807) % 2147483647) / 2147483647);
  const fams: [string, string, string, number, number][] = [
    ["cg-buy-filed", "Congress", "Buys, from the day they were reported", 1840, 0.004],
    ["cg-sell-filed", "Congress", "Sells, from the day they were reported", 1510, -0.002],
    ["cg-buy-traded", "Congress", "Buys, from the member's trade date", 1840, 0.009],
    ["cg-sell-traded", "Congress", "Sells, from the member's trade date", 1510, 0.001],
    ["res-beat", "Results", "Beat expectations", 820, 0.011],
    ["res-miss", "Results", "Missed expectations", 310, -0.017],
    ["res-bigbeat", "Results", "Beat by 10% or more", 260, 0.02],
    ["sec-5.02", "Announcements (US, SEC 8-K)", "Directors or bosses change", 640, -0.003],
    ["sec-1.01", "Announcements (US, SEC 8-K)", "Major agreement signed", 410, 0.006],
    ["sec-4.02", "Announcements (US, SEC 8-K)", "Past accounts unreliable", 12, -0.06],
    ["sig-rsi-under-30--oversold-", "Chart signals", "RSI under 30 (oversold)", 2210, 0.001],
    ["sig-golden-cross--50-over-200-day-", "Chart signals", "Golden cross (50 over 200-day)", 540, 0.004],
    ["news-takeover-or-merger", "News (Newsdesk)", "Takeover or merger", 6, 0.03],
  ];
  const H = [1, 4.2, 12.6, 25, 50];
  const stat = (n: number, drift: number, k: number) => {
    const med = drift * H[k] * 0.6 + (r() - 0.5) * 0.004 * H[k];
    const t = n < 30 ? 1 : (med / (0.02 * Math.sqrt(H[k]))) * Math.sqrt(n) * 0.3;
    return { n: Math.max(0, Math.round(n * (1 - k * 0.12))), median: med, mean: med * 1.2, beat: Math.min(0.8, 0.5 + med * 0.8), rose: Math.min(0.85, 0.52 + med * 0.8), t, verdict: n < 30 ? "too few" : Math.abs(t) < 2 ? "no clear link" : med > 0 ? "better than the market" : "worse than the market" };
  };
  const rows = fams.map(([id, group, name, n, d]) => ({ family: { id, group, name, about: "Demo figures, made up." }, n: q.watched ? Math.round(n / 9) : n, stats: [0, 1, 2, 3, 4].map((k) => stat(q.watched ? n / 9 : n, d, k)) }));
  const fam = fams.find((f) => f[0] === q.family) ?? fams[0];
  const days = Array.from({ length: 43 }, (_, i) => i * 3);
  const med = days.map((d) => fam[4] * d * 0.6 + Math.sin(d / 9) * 0.002);
  const syms = ["DEMO01", "DEMO02", "DEMO03", "DEMO05", "DEMO07", "DEMO08", "DEMO09"];
  const groupRows = (vals: string[]) => vals.map((v, i) => ({ value: v, n: Math.round(400 / (i + 1)), stats: [0, 1, 2, 3, 4].map((k) => stat(400 / (i + 1), fam[4] * (1 + (r() - 0.5) * 2), k)) }));
  const breakdown: [string, ReturnType<typeof groupRows>][] = fam[1] === "Congress"
    ? [["Member", groupRows(CG_MEMBERS.map((m) => m[0]))], ["Party", groupRows(["D", "R", "I"])], ["Chamber", groupRows(["House", "Senate"])], ["Size", groupRows(["$1K–15K", "$15K–50K", "$50K–250K", "$250K+"])], ["Share", groupRows(syms)]]
    : [["Share", groupRows(syms)]];
  const cases = cgTrades().slice(0, 40).map((t, i) => ({ symbol: t.symbol, date: t.filed, detail: `${t.member} ${t.side === "buy" ? "bought" : "sold"}, reported`, ex: [0, 1, 2, 3, 4].map((k) => (i < 3 && k > 0) || (i < 12 && k > 2) ? null : (r() - 0.45) * 0.03 * H[k] ** 0.5) }));
  return {
    horizons: ["1W", "1M", "3M", "6M", "1Y"], rows,
    path: { days, mean: med.map((m) => m * 1.2), median: med, q25: med.map((m, i) => m - 0.004 * Math.sqrt(days[i] + 1)), q75: med.map((m, i) => m + 0.004 * Math.sqrt(days[i] + 1)), n: days.map(() => fam[3]) },
    breakdown, cases,
    status: { built_at: Math.floor(Date.now() / 1000) - 600, cases: 14000, missing: 37, waiting: 0, sec_error: null },
  };
}

// ── Demo markets and sectors: made-up companies ──────────────────────────────

const MK_NAMES = [["^NZ50", "NZX 50"], ["^GSPC", "S&P 500"], ["^AXJO", "ASX 200"], ["^FTSE", "FTSE 100"], ["^GDAXI", "DAX"], ["^HSI", "Hang Seng"]].map(([symbol, label]) => ({ symbol, label }));
const MK_SECTORS = ["Technology", "Financial Services", "Healthcare", "Industrials", "Consumer Cyclical", "Consumer Defensive", "Communication Services", "Energy", "Utilities", "Real Estate", "Basic Materials"];
const MK_DAYS: Record<string, number> = { "1D": 1, "1W": 5, "1M": 21, "3M": 63, "6M": 126, YTD: 240, "1Y": 252, "3Y": 756, "5Y": 1260 };

/** The same sums as mm-core's `breakdown`, for made-up members. */
function demoSums(rows: { sector: string; weight: number; change: number | null; value: number | null; contribution: number | null }[]) {
  const base = rows.reduce((a, m) => a + (m.change == null ? 0 : m.weight / (1 + m.change)), 0);
  rows.forEach((m) => (m.contribution = m.change == null ? null : (m.weight / (1 + m.change) / base) * m.change));
  const sum = (sector: string): import("./types").SectorSum => {
    const at = rows.map((m, i) => ({ m, i })).filter((x) => !sector || x.m.sector === sector);
    const moved = at.filter((x) => x.m.change != null).sort((a, b) => b.m.change! - a.m.change!);
    const start = moved.reduce((a, x) => a + x.m.weight / (1 + x.m.change!), 0);
    const gain = moved.reduce((a, x) => a + x.m.contribution!, 0);
    return {
      sector, count: at.length, weight: at.reduce((a, x) => a + x.m.weight, 0), change: start ? (gain * base) / start : null, contribution: start ? gain : null,
      up: moved.filter((x) => x.m.change! > 0).length, down: moved.filter((x) => x.m.change! < 0).length,
      value: at.reduce((a, x) => a + (x.m.value ?? 0), 0), value_change: moved.reduce((a, x) => a + (x.m.value ?? 0) * (1 - 1 / (1 + x.m.change!)), 0),
      best: moved[0]?.i ?? null, worst: moved[moved.length - 1]?.i ?? null,
    };
  };
  const sectors = [...new Set(rows.map((m) => m.sector))].map(sum).sort((a, b) => b.weight - a.weight);
  return { sectors, total: sum("") };
}

function demoMarket(symbol: string, period: string): import("./types").MarketView {
  const n = symbol === "^NZ50" ? 50 : 90;
  const k = MK_NAMES.findIndex((m) => m.symbol === symbol);
  const label = MK_NAMES[k]?.label ?? symbol;
  const r = rng(hash(symbol)), move = rng(hash(symbol + period));
  const swing = 0.013 * Math.sqrt(MK_DAYS[period] ?? 1);
  const members: import("./types").MemberRow[] = Array.from({ length: n }, (_, i) => {
    const value = (6e10 * (0.6 + r() * 0.8)) / Math.pow(i + 1, 0.9);
    return {
      symbol: `DEMO${k + 1}${String(i + 1).padStart(2, "0")}`, name: `Demo Company ${String.fromCharCode(65 + (i % 26))}${i + 1}`, sector: MK_SECTORS[Math.floor(r() * MK_SECTORS.length)], industry: "Demo industry", currency: "NZD",
      price: 2 + r() * 90, change: i === 40 ? null : Math.max(-0.9, (move() + move() + move() - 1.45) * swing), weight: value, weight_known: i < 10, contribution: null, value, elsewhere: i === 12,
      pe: r() < 0.1 ? null : 8 + r() * 40, forward_pe: 8 + r() * 30, growth: r() < 0.1 ? null : (r() + r() + r() - 1.1) * 0.35, growth_year: null, dividend_yield: r() < 0.2 ? null : r() * 0.06, place52: r(), vs200: (r() - 0.45) * 0.4, rating: ["Buy", "Hold", "Strong Buy", "Sell"][Math.floor(r() * 4)],
    };
  });
  // As in the app, growth is the gap between the two P/Es.
  for (const m of members) { m.forward_pe = m.growth == null ? null : (m.pe ?? 20) / (1 + m.growth); m.growth_year = m.growth == null ? null : m.growth * 0.4 + (m.weight % 7) * 0.015; if (m.pe == null) m.growth = null; }
  const all = members.reduce((a, m) => a + m.weight, 0);
  members.forEach((m) => (m.weight /= all));
  const { sectors, total } = demoSums(members);
  const known = members.filter((m) => m.change != null);
  return {
    symbol, label, period, currency: "NZD", index_change: total.change == null ? null : total.change + 0.0004, index_price: START[symbol] ?? 5000, total, average: known.reduce((a, m) => a + m.change!, 0) / known.length,
    top10: members.slice(0, 10).reduce((a, m) => a + m.weight, 0), sectors, members, notes: ["Made-up companies for the browser demo."], quotes_at: NOW, error: null,
  };
}

function demoPrivate(period: string): import("./types").PrivateView {
  const r = rng(77), move = rng(hash("private" + period));
  const kinds: [string, string][] = [["Software", "Technology"], ["Data and Analytics", "Technology"], ["Financial Services", "Financial Services"], ["Health Care", "Healthcare"], ["Space", "Industrials"], ["Energy", "Energy"], ["Food and Beverage", "Consumer Defensive"]];
  const rows = Array.from({ length: 40 }, (_, i) => {
    const [business, sector] = kinds[Math.floor(r() * kinds.length)];
    const value = 9e10 / Math.pow(i + 1, 1.2);
    return { symbol: `DEMO${i + 1}.PVT`, name: `Demo Labs ${i + 1}`, business, sector, price: 3 + r() * 200, change: (move() - 0.35) * 0.05 * Math.sqrt(MK_DAYS[period] ?? 1), valuation: value, value, weight: value, contribution: null, raised_total: value / 8, round_date: NOW - Math.floor(r() * 700) * 86400, round_amount: value / 30, round_class: `Series ${"ABCDEF"[Math.floor(r() * 6)]}` };
  });
  const { sectors, total } = demoSums(rows);
  return { companies: rows, sectors, total, fetched_at: NOW, error: null };
}

function demoBreadth(symbol: string): import("./types").BreadthHistory {
  const r = rng(hash("hist" + symbol)), n = 100;
  const walk = (lo: number, hi: number, from: number) => { let x = (lo + hi) / 2; return Array.from({ length: n }, (_, i) => { x = Math.min(hi, Math.max(lo, x + (r() - 0.5) * 0.12)); return i < from ? null : x; }); };
  const path = (drift: number) => { let x = 100; return Array.from({ length: n }, (_, i) => { if (i) x *= 1 + drift + (r() - 0.5) * 0.03; return x; }); };
  return { weeks: Array.from({ length: n }, (_, i) => NOW - (n - 1 - i) * 7 * 86400), above50: walk(0.15, 0.9, 10), above200: walk(0.3, 0.8, 41), highs: walk(0, 0.2, 52), lows: walk(0, 0.1, 52), market: path(0.002), equal: path(0.0012), sectors: MK_SECTORS.map((s) => [s, path(0.0015)]) };
}
function demoHealth(symbol: string, period: string): import("./types").HealthView {
  const v = demoMarket(symbol, period), history = demoBreadth(symbol);
  const part = (rows: import("./types").MemberRow[], test: (m: import("./types").MemberRow) => boolean) => rows.filter(test).length / Math.max(1, rows.length);
  const stand = (rows: import("./types").MemberRow[]) => ({ count: rows.length, above50: part(rows, (m) => (m.vs200 ?? 0) > 0.03), above200: part(rows, (m) => (m.vs200 ?? 0) > 0), highs: rows.filter((m) => m.place52! > 0.95).length, lows: rows.filter((m) => m.place52! < 0.04).length });
  const change = v.total.change ?? 0, up = change >= 0, share = (up ? v.total.up : v.total.down) / v.members.length;
  const by = [...v.members].sort((a, b) => ((b.contribution ?? 0) - (a.contribution ?? 0)) * (up ? 1 : -1)).slice(0, 10);
  return {
    period, history, error: null, leaders: by.map((m) => [m.symbol, m.change]), leaders_points: by.reduce((a, m) => a + (m.contribution ?? 0), 0),
    row: { symbol, label: v.label, change: v.index_change, average: v.average, up: v.total.up, down: v.total.down, above200_then: history.above200[86], verdict: `${share >= 0.6 ? "Broad" : share < 0.5 ? "Narrow" : "Mixed"} ${up ? "rise" : "fall"}`, quotes_at: NOW, ...stand(v.members) },
    sectors: v.sectors.map((s) => ({ sector: s.sector, change: s.change, ...stand(v.members.filter((m) => m.sector === s.sector)) })),
  };
}
function demoRotation(symbol: string, short: number, long: number): import("./types").RotationView {
  const h = demoBreadth(symbol), v = demoMarket(symbol, "1D"), n = h.weeks.length;
  const corner = (s: import("./types").Spot): import("./types").Corner => (s.long >= 0 ? (s.short >= 0 ? "leading" : "slipping") : s.short >= 0 ? "catching up" : "lagging");
  const sectors = h.sectors.map(([sector, p]) => {
    const lead = (i: number, k: number) => p[i] / p[i - k] / (h.market[i] / h.market[i - k]) - 1;
    const trail = Array.from({ length: 9 }, (_, k) => n - 9 + k).map((i) => ({ t: h.weeks[i], long: lead(i, long), short: lead(i, short) }));
    const now = corner(trail[8]), was = corner(trail[4]), s = v.sectors.find((x) => x.sector === sector);
    return { sector, count: s?.count ?? 0, weight: s?.weight ?? 0, corner: now, was: was === now ? null : was, trail };
  });
  return { symbol, label: v.label, short, long, sectors: sectors.sort((a, b) => b.trail[8].long - a.trail[8].long), quotes_at: NOW, error: null };
}
/** The same sums as mm-core's `race`. */
function demoRace(symbol: string, weeks: number, step: number): import("./types").RaceView {
  const h = demoBreadth(symbol), last = h.weeks.length - 1, start = last - Math.min(weeks, last), at: number[] = [];
  for (let i = last; i > start; i -= step) at.unshift(i);
  const runners = h.sectors.map(([sector, p]) => ({ sector, change: at.map((i) => p[i] / p[start] - 1), place: [] as number[] }));
  at.forEach((_, k) => [...runners].sort((a, b) => b.change[k] - a.change[k]).forEach((r, i) => r.place.push(i + 1)));
  runners.sort((a, b) => a.place[at.length - 1] - b.place[at.length - 1]);
  return { symbol, label: MK_NAMES.find((m) => m.symbol === symbol)?.label ?? symbol, race: { start: h.weeks[start], times: at.map((i) => h.weeks[i]), market: at.map((i) => h.market[i] / h.market[start] - 1), runners }, quotes_at: NOW, error: null };
}

/** The same sums as mm-core's `yeardays`, for made-up prices. */
function demoDays(symbol: string): import("./types").DaysView {
  const all = daily(symbol).map((b) => ({ date: new Date(b.t * 1000).toISOString().slice(0, 10), close: b.c }));
  const days = all.slice(1).map((b, i) => ({ ...b, change: b.close / all[i].close - 1 }));
  const grow = (d: typeof days) => (d.length ? d.reduce((a, x) => a * (1 + x.change), 1) - 1 : null);
  const last = Number(all[all.length - 1].date.slice(0, 4));
  const year = (y: number): import("./types").ShareYear => {
    const d = days.filter((x) => x.date.startsWith(String(y))), by = [...d].sort((a, b) => b.change - a.change);
    let top = d[0], fall = { from: d[0].date, to: d[0].date, change: 0 };
    for (const x of d) { if (x.close > top.close) top = x; if (x.close / top.close - 1 < fall.change) fall = { from: top.date, to: x.date, change: x.close / top.close - 1 }; }
    return { year: y, change: grow(d), days: d, months: Array.from({ length: 12 }, (_, m) => grow(d.filter((x) => Number(x.date.slice(5, 7)) === m + 1))), up: d.filter((x) => x.change > 0).length, down: d.filter((x) => x.change < 0).length, best: by[0], worst: by[by.length - 1], fall };
  };
  const years = Array.from({ length: 20 }, (_, i) => year(last - i));
  return {
    symbol, name: MK_NAMES.find((m) => m.symbol === symbol)?.label ?? `Demo company ${symbol}`, price: all[all.length - 1].close, years: years.slice(0, 6),
    seasons: Array.from({ length: 12 }, (_, m) => { const x = years.slice(1).map((y) => y.months[m]!); return { years: x.length, average: x.reduce((a, b) => a + b, 0) / x.length, rose: x.filter((v) => v > 0).length }; }), note: null,
  };
}

/** Made-up figures for the map: nothing here is a real country's. */
function demoWorld(period: string): import("./types").WorldView {
  const codes = [...COUNTRIES_SHAPES.map((c) => c[0]).filter(Boolean), "SGP", "HKG"], r = rng(hash("world" + period)), f = rng(99);
  const big = new Set(["NZL", "AUS", "USA", "CAN", "MEX", "BRA", "GBR", "IRL", "FRA", "DEU", "ITA", "ESP", "PRT", "NLD", "BEL", "CHE", "SWE", "NOR", "DNK", "FIN", "POL", "GRC", "TUR", "ISR", "SAU", "EGY", "ZAF", "IND", "CHN", "HKG", "TWN", "KOR", "JPN", "SGP", "MYS", "IDN", "THA", "PHL", "VNM"]);
  const swing = 0.012 * Math.sqrt(MK_DAYS[period] ?? 1);
  const place = (value: number, note: string | null = null, symbol: string | null = null) => ({ value, note, symbol });
  const fill = (make: (c: string) => ReturnType<typeof place> | null) => codes.flatMap((code) => { const p = make(code); return p ? [{ code, ...p }] : []; });
  const rate = new Map(codes.map((c) => [c, Math.round((f() ** 2 * 14 + 0.25) * 4) / 4]));
  const some = codes.filter((c) => big.has(c));
  return {
    period, quotes_at: NOW, error: null, measures: [
      { key: "market", when: "main share index", places: fill((c) => (big.has(c) ? place((r() + r() - 0.9) * swing, "Demo index", "^NZ50") : null)) },
      { key: "inflation", when: "made-up figures", places: fill(() => (f() < 0.05 ? null : place(f() ** 3 * 25 + 0.5))) },
      { key: "growth", when: "made-up figures", places: fill(() => (f() < 0.05 ? null : place((f() + f()) * 4.5 - 2))) },
      { key: "jobless", when: "made-up figures", places: fill(() => (f() < 0.4 ? null : place(f() ** 2 * 18 + 2))) },
      { key: "debt", when: "made-up figures", places: fill(() => (f() < 0.1 ? null : place(f() ** 1.5 * 150 + 10))) },
      { key: "rate", when: "made-up figures", places: fill((c) => (some.includes(c) ? place(rate.get(c)!, "Nov 2031") : null)) },
      { key: "moved", when: "made-up figures", places: fill((c) => (some.includes(c) ? place((Math.round(f() * 10) - 6) / 4, `now ${rate.get(c)!.toFixed(2)}%`) : null)) },
    ],
  };
}
/** Only the markets, sectors and yield of a question are read here; the app itself reads all of it. */
function demoFind(question: string): import("./types").FindView {
  const all = MK_NAMES.flatMap((k) => { const v = demoMarket(k.symbol, "1Y"), m = demoMarket(k.symbol, "1M"), d = demoMarket(k.symbol, "1D"), q = demoMarket(k.symbol, "3M");
    return v.members.map((x, i): import("./types").Facts => ({ symbol: x.symbol, name: x.name, sector: x.sector, industry: x.industry, markets: [k.label], currency: x.currency, price: x.price, changes: [d.members[i].change, null, m.members[i].change, q.members[i].change, null, null, x.change, null, null], value_usd: (x.value ?? 0) * 0.6, pe: x.pe, forward_pe: x.forward_pe, growth: x.pe && x.forward_pe ? x.pe / x.forward_pe - 1 : null, price_to_book: 2, dividend_yield: x.dividend_yield, place52: x.place52, vs50: x.vs200, vs200: x.vs200, rating: 2, rating_text: x.rating, volume_x: 0.4 + ((i * 7) % 20) / 8, results_days: (i * 5) % 80 })); });
  const parts = question.split(",").map((s) => s.trim()).filter(Boolean), low = parts.map((s) => s.toLowerCase());
  const markets = MK_NAMES.filter((m) => low.includes(m.label.toLowerCase())).map((m) => m.label);
  const least = Number(/yield > ([\d.]+)/.exec(question)?.[1] ?? 0) / 100;
  const rows = all.filter((f) => (!markets.length || markets.includes(f.markets[0])) && (f.dividend_yield ?? 0) >= least && (!low.includes("above 200d") || f.vs200! > 0)).sort((a, b) => (least ? b.dividend_yield! - a.dividend_yield! : b.value_usd! - a.value_usd!));
  return { rows: rows.slice(0, 300), found: rows.length, of: all.length, read: parts.length ? parts : ["every market"], problems: [], waiting: [], oldest: NOW - 3000 };
}

// ── Demo: one share looked into, and alerts. Made-up people, firms and figures ──

const isoDay = (daysAgo: number) => iso(new Date((NOW - daysAgo * 86400) * 1000));
const PEOPLE = [["A. Example", "Chief Executive Officer"], ["B. Sample", "Chief Financial Officer"], ["C. Demo", "Director"], ["D. Placeholder", "Director"]];
const FIRMS = ["Demo Securities", "Example Bank", "Sample Partners", "Placeholder Research"];

function demoWhy(symbol: string, period: string): import("./types").WhyView {
  const r = rng(hash(symbol + period)), k = Math.sqrt(MK_DAYS[period] ?? 1), q = quote(symbol);
  const total = period === "1D" ? q.price! / q.prev_close! - 1 : (r() - 0.4) * 0.05 * k, index = (r() - 0.45) * 0.015 * k, beta = 0.7 + r() * 0.9, sector = index + (r() - 0.5) * 0.012 * k;
  const c = daily(symbol).slice(-250), change = (i: number) => c[i].c / c[i - 1].c - 1;
  const big = c.map((_, i) => i).slice(1).sort((a, b) => Math.abs(change(b)) - Math.abs(change(a))).slice(0, 10).sort((a, b) => b - a);
  const kinds: [string, string][] = [["results", "Results: EPS 1.42 (+6.10%), expected EPS 1.34"], ["rating", "Demo Securities raised to Buy, target up from 90 to 110"], ["rating", "Example Bank cut to Hold, target down from 120 to 95"]];
  return {
    symbol, name: q.name!, period, price: q.price!, currency: q.currency!, market: "S&P 500", sector: "Technology", index_change: index, sector_change: sector, sector_count: 41, beta,
    parts: { total, market: beta * index, sector: sector - index, own: total - beta * index - (sector - index) }, times: Math.abs(total) / (0.017 * k), usual_day: 0.017, volume_x: period === "1D" ? 1.8 : null, from: isoDay(MK_DAYS[period] ?? 1),
    reasons: [{ date: isoDay(0), kind: "results", text: kinds[0][1] }, { date: isoDay(1), kind: "rating", text: kinds[1][1] }, { date: isoDay(1), kind: "economy", text: "US Demo CPI m/m: 0.3%, expected 0.2%" }, { date: isoDay(1), kind: "insider", text: "A. Example (chief executive officer) sold 1.2M worth" }],
    stories: demoNews(symbol, 10).slice(-5), news_note: null, note: null,
    big: big.map((i, n) => { const market = (r() - 0.5) * 0.02, ch = change(i), own = ch - beta * market; return { day: Math.floor(c[i].t / 86400), change: ch, market, own, times: Math.abs(own) / 0.017, reasons: n % 3 === 1 ? [] : [{ date: iso(new Date(c[i].t * 1000)), kind: kinds[n % 3][0], text: kinds[n % 3][1] }] }; }),
  };
}

// ── Forecasts: made-up lines from the made-up prices ─────────────────────

const LINE_KEYS = ["blend", "trend", "growth", "pull", "similar"];
const dayNum = (t: number) => Math.floor((t + 9 * 3600) / 86400);

/** Log moves for each method, and the usual spread, `n` days on from bar `end`. */
function demoLines(symbol: string, end: number, n: number) {
  const c = daily(symbol).map((b) => b.c), r = rng(hash(`${symbol}f${end}`)), x = Math.log(c[end]);
  const back = Math.min(504, Math.max(40, 2 * n)), avg = c.slice(end - 251, end + 1).reduce((a, b) => a + b, 0) / 252;
  const slope = (x - Math.log(c[end - back])) / back, long = (x - Math.log(c[Math.max(0, end - 2000)])) / Math.min(end, 2000), gap = Math.log(avg) - x;
  let w = 0;
  const wob = Array.from({ length: n }, () => (w += (r() - 0.48) * 0.012));
  const days = Array.from({ length: n }, (_, i) => i + 1);
  const l: Record<string, number[]> = { trend: days.map((d) => slope * d), growth: days.map((d) => long * d), pull: days.map((d) => gap * (1 - 0.988 ** d)), similar: wob };
  l.blend = days.map((_, i) => (l.trend[i] + l.growth[i] + l.pull[i] + l.similar[i]) / 4);
  const rets = c.slice(end - 60, end + 1).map((p, i, a) => (i ? Math.log(p / a[i - 1]) : 0));
  const sd = Math.sqrt(rets.reduce((a, b) => a + b * b, 0) / 60);
  return { l, spread: days.map((d) => sd * Math.sqrt(d)) };
}

function demoPaths(start: number, l: Record<string, number[]>, spread: number[], r: (() => number) | null): import("./types").ForecastPath[] {
  const at = (z: number) => spread.map((s) => start * Math.exp(z * s)), miss = spread[spread.length - 1] * 0.8;
  const test = (k: number) => (r ? { tries: 118, separate: 59, miss: miss * k, miss_still: miss, inside: null, verdict: k < 0.95 ? "better" : k > 1.05 ? "worse" : "same" } : null);
  return [
    { key: "range", mid: [], low: at(-1.28), high: at(1.28), low50: at(-0.67), high50: at(0.67), how: "From how jumpy it is now, settling back to its usual. Four times in five the price should end inside the lighter band, half the time inside the darker one. It says how far, never which way.", test: r ? { tries: 118, separate: 59, miss: null, miss_still: null, inside: 0.79, verdict: null } : null },
    ...LINE_KEYS.map((k) => ({ key: k, mid: l[k].map((x) => start * Math.exp(x)), low: [], high: [], low50: [], high50: [], how: ({ blend: "The average of trend, growth, pull back and look-alikes.", trend: "The pace of the last 126 trading days carries on.", growth: "Its average growth over up to ten years carries on.", pull: "Drawn back to its own average of the last year, as fast as such gaps have been closing.", similar: "The middle of what followed the 12 past stretches most like its last three months." } as Record<string, string>)[k], test: test(({ blend: 0.98, trend: 1.18, growth: 0.93, pull: 1.07, similar: 1.02 } as Record<string, number>)[k]) })),
  ];
}

function demoAhead(symbol: string, range: string, choice: string, analysts: boolean, options: boolean): import("./types").ChartForecast {
  const empty = { symbol, start: 0, start_day: 0, days: [], times: [], ahead: 0, paths: [], missing: [], week: null };
  if (["1D", "5D", "1M"].includes(range)) return demoWithin(empty, symbol, range, choice);
  const d = daily(symbol), start = d[d.length - 1].c, bars = chart(symbol, range).bars, last = dayNum(bars[bars.length - 1].t);
  const ahead = ({ "1W": 5, "1M": 21, "3M": 63, "6M": 126, "1Y": 252 } as Record<string, number>)[choice] ?? (range === "3M" ? 21 : ["6M", "YTD", "1Y"].includes(range) ? 63 : 252);
  const step = range === "MAX" ? 21 : ["10Y", "20Y"].includes(range) ? 5 : 1, n = Math.floor(ahead / step);
  const days: number[] = [];
  for (let x = last + 1; days.length < n; x++) if (step === 21 ? (x - last) % 30 === 0 : step === 5 ? (x - last) % 7 === 0 : (x + 3) % 7 < 5) days.push(x);
  const { l, spread } = demoLines(symbol, d.length - 1, ahead), pick = (v: number[]) => days.map((_, i) => v[(i + 1) * step - 1]);
  const paths = demoPaths(start, Object.fromEntries(Object.entries(l).map(([k, v]) => [k, pick(v)])), pick(spread), rng(1));
  const missing: [string, string][] = [];
  const to = (t: number) => days.map((_, i) => start * (t / start) ** Math.min(1, ((i + 1) * step) / 252));
  if (analysts) paths.push({ key: "analysts", mid: to(start * 1.12), low: to(start * 0.85), high: to(start * 1.35), low50: [], high50: [], how: "On the way to 14 analysts' average price target for a year from now.", test: null });
  if (options && !symbol.includes(".") && !symbol.startsWith("^")) paths.push({ key: "options", mid: [], low: pick(spread).map((s) => start * (1 - s * 0.85)), high: pick(spread).map((s) => start * (1 + s * 0.85)), low50: [], high50: [], how: "The move option buyers are paying for. The price ends inside a bit more than half the time.", test: null });
  else if (options) missing.push(["options", "Yahoo has option prices for US shares only."]);
  return { symbol, start, start_day: last, days, times: [], ahead, paths, missing, note: null, week: null };
}

/** The bars after `t` over the next `n` made-up trading days, with how many days ahead each ends. */
function demoBars(t: number, n: number, step: number) {
  const out: { t: number; at: number }[] = [], per = Math.floor(23400 / step) || 1, left = (dayNum(t) * 86400 + 52200 + 23400 - t) / step - 1;
  for (let d = dayNum(t), at = 0; Math.round(at * 1e6) < n * 1e6 && d < dayNum(t) + 60; d++) {
    if ((d + 3) % 7 >= 5) continue;
    for (let k = 0; k < per; k++) { const x = d * 86400 + 52200 + k * step; if (x > t && at < n - 1e-9) { at += 1 / per; out.push({ t: x, at }); } }
    if (n === 1 && left > 0 && out.length) break;
  }
  return out;
}
const lineAt = (v: number[], at: number) => { const i = Math.min(v.length - 1, Math.floor(at - 1e-9)), a = i > 0 ? v[i - 1] : 0; return a + (v[i] - a) * Math.min(1, at - i); };
const spreadAt = (v: number[], at: number) => Math.sqrt(lineAt(v.map((x) => x * x), at));

function demoWithin(empty: Omit<import("./types").ChartForecast, "note">, symbol: string, range: string, choice: string): import("./types").ChartForecast {
  const bars = chart(symbol, range).bars, last = bars[bars.length - 1], ahead = range === "1D" && choice !== "1W" ? 1 : choice === "1M" && range !== "1D" ? 21 : 5;
  const to = demoBars(last.t, ahead, range === "1D" && ahead === 1 ? 300 : range === "5D" && ahead === 5 ? 900 : 3600), { l, spread } = demoLines(symbol, daily(symbol).length - 1, ahead);
  const paths = demoPaths(last.c, Object.fromEntries(Object.entries(l).map(([k, v]) => [k, to.map((x) => lineAt(v, x.at))])), to.map((x) => spreadAt(spread, x.at)), rng(1));
  return { ...empty, start: last.c, start_day: dayNum(last.t), times: to.map((x) => x.t), ahead, paths: ahead === 1 ? paths.slice(0, 1) : paths, note: ahead === 1 ? "The rest of today's trading. Only the likely range: the other methods say nothing useful about one day." : null };
}

/** The Mondays with a made-up saved forecast, newest first, with the bar each starts from. */
function demoWeeks(symbol: string) {
  const d = daily(symbol), day = d.map((b) => dayNum(b.t)), today = dayNum(NOW), first = today - ((today + 3) % 7);
  return Array.from({ length: 30 }, (_, k) => {
    const monday = first - 7 * k, end = day.findIndex((x) => x >= monday) < 0 ? d.length - 1 : day.findIndex((x) => x >= monday) - 1;
    let to = d.length - 1;
    while (to > 0 && day[to] >= monday + 5) to--;
    return { monday, end, start: d[end].c, start_day: day[end], real: day[to] >= monday ? d[to].c / d[end].c - 1 : null, finished: k > 0, ahead: k < 9 };
  });
}

function demoWeekly(symbol: string, range: string, week: number | null): import("./types").ChartForecast {
  if (["10Y", "20Y", "MAX"].includes(range)) return { symbol, start: 0, start_day: 0, days: [], times: [], ahead: 0, paths: [], missing: [], week: null, note: "Weekly forecasts show on 1D to 5Y charts." };
  const all = demoWeeks(symbol), i = Math.max(0, all.findIndex((w) => w.monday === week)), w = all[i], { l, spread } = demoLines(symbol, w.end, 5);
  const within = ["1D", "5D", "1M"].includes(range), bars = within ? chart(symbol, range).bars : [];
  // The chart's own bars in that week, then those to come.
  const had = bars.filter((b) => dayNum(b.t) >= w.monday && dayNum(b.t) < w.monday + 5).map((b) => b.t), last = bars[bars.length - 1]?.t ?? 0;
  const come = i === 0 && within ? demoBars(last, 5, range === "1D" ? 300 : range === "5D" ? 900 : 3600).map((x) => x.t).filter((t) => dayNum(t) < w.monday + 5 && (range !== "1D" || dayNum(t) <= Math.max(w.monday, dayNum(last)))) : [];
  const times = [...had, ...come], at = times.map((t) => { const same = times.filter((x) => dayNum(x) === dayNum(t)); return dayNum(t) - w.monday + (same.indexOf(t) + 1) / same.length; });
  const lines = within ? Object.fromEntries(Object.entries(l).map(([k, v]) => [k, at.map((x) => lineAt(v, x))])) : l, wide = within ? at.map((x) => spreadAt(spread, x)) : spread;
  return { symbol, start: w.start, start_day: w.start_day, days: within ? [] : [0, 1, 2, 3, 4].map((x) => w.monday + x), times, ahead: 5, paths: demoPaths(w.start, lines, wide, null), missing: [], note: within && !times.length ? "That week is before this chart starts: choose a longer one." : null, week: { monday: w.monday, made_at: (w.monday - 1) * 86400, made_ahead: w.ahead, finished: w.finished, real: w.real, older: i < all.length - 1, newer: i > 0 } };
}

function demoWeekRows(symbol: string, days = 5): import("./types").WeekRow[] {
  return demoWeeks(symbol).map((w) => {
    const { l, spread } = demoLines(symbol, w.end, 5), k0 = days - 1, s = spread[k0] * 1.28, part = Math.sqrt(days / 5), real = w.real == null ? null : w.real * part;
    return { week: w.monday, ahead: w.ahead, finished: w.finished, said: Object.fromEntries(LINE_KEYS.map((k) => [k, Math.exp(l[k][k0]) - 1])), low: Math.exp(-s) - 1, high: Math.exp(s) - 1, real, inside: w.finished && real != null ? Math.abs(Math.log(1 + real)) <= s : null };
  });
}

function demoScores(scope: string, only: boolean, days: number | null): import("./types").ForecastScores {
  const watched = [...new Set(watch.flatMap((w) => w.items.map((i) => i.symbol)))].filter(Boolean), one = scope !== "watch" && scope !== "all" && !scope.startsWith("mk:"), list = one ? [scope] : scope.startsWith("mk:") ? watched.slice(0, 6) : [...new Set([...watch.flatMap((w) => w.items.map((i) => i.symbol)), ...(scope === "all" ? MARKETS.map((m) => m.symbol) : [])])].filter(Boolean);
  const all = list.flatMap((s) => demoWeekRows(s, days ?? 5).filter((r) => r.ahead || !only).map((r) => ({ s, r }))), done = all.filter((x) => x.r.finished && x.r.real != null);
  const mean = (v: number[]) => v.reduce((a, b) => a + b, 0) / (v.length || 1), off = (said: number, real: number) => Math.abs((1 + said) / (1 + real) - 1);
  const group = (x: typeof done) => ({ week: 0, symbol: "", name: "", tries: x.length, ahead: x.filter((y) => y.r.ahead).length, miss: Object.fromEntries(LINE_KEYS.map((k) => [k, mean(x.map((y) => off(y.r.said[k], y.r.real!)))])), still: mean(x.map((y) => off(0, y.r.real!))), inside: mean(x.map((y) => Number(y.r.inside))) });
  const g = group(done), weeks = [...new Set(done.map((x) => x.r.week))].sort((a, b) => b - a);
  return {
    choices: [["^NZ50", "NZX 50"], ["^GSPC", "S&P 500"]].map(([s, name]) => ({ scope: `mk:${s}`, name, shares: 6 })), watched: watched.map((s) => [s, quote(s).name!]), everything: watched.length + MARKETS.length,
    symbol: one ? scope : "", name: one ? quote(scope).name! : "", inside: done.length ? g.inside : null, tries: g.tries, ahead: g.ahead, rows: one ? all.map((x) => x.r) : [],
    weeks: one ? [] : weeks.map((w) => ({ ...group(done.filter((x) => x.r.week === w)), week: w })), shares: one ? [] : list.map((s) => ({ ...group(done.filter((x) => x.s === s)), symbol: s, name: quote(s).name! })),
    methods: done.length ? LINE_KEYS.map((k) => { const m = g.miss[k] / g.still; return [k, { tries: g.tries, weeks: weeks.length, miss: g.miss[k], miss_still: g.still, right_way: mean(done.map((x) => Number(x.r.said[k] * x.r.real! > 0))), verdict: weeks.length < 8 ? "few" : m < 0.97 ? "better" : m > 1.05 ? "worse" : "same" }]; }) : [],
  };
}

function demoPeers(symbol: string): import("./types").PeersView {
  const r = rng(hash(symbol + "p"));
  const row = (f: import("./types").Facts) => ({ f, margin: 0.05 + r() * 0.3, revenue_growth: -0.05 + r() * 0.4, return_on_equity: 0.05 + r() * 0.35, to_target: -0.1 + r() * 0.4 });
  const all = demoFind("sort value").rows, q = quote(symbol);
  return { symbol, base: row({ ...all[4], symbol, name: q.name!, price: q.price! }), peers: all.slice(0, 9).filter((_, i) => i !== 4).map(row), shared: "Demo industry", private: demoPrivate("1Y").companies.slice(0, 5), waiting: [] };
}

function demoPeople(symbol: string): import("./types").PeopleView {
  const r = rng(hash(symbol + "i"));
  const kinds = ["sell", "sell", "buy", "award", "sell", "option", "gift"], acts = ["same", "up", "same", "down", "new"];
  const trades = Array.from({ length: 24 }, (_, i) => { const [who, role] = PEOPLE[Math.floor(r() * 4)], kind = kinds[Math.floor(r() * kinds.length)], shares = Math.round(500 + r() * 40000); return { at: NOW - (3 + i * 9) * 86400, who, role, kind, shares, value: ["buy", "sell"].includes(kind) ? shares * (40 + r() * 60) : null }; });
  const ratings = Array.from({ length: 22 }, (_, i) => { const action = acts[Math.floor(r() * 5)], b = 70 + Math.round(r() * 50), up = action === "up" ? 12 : action === "down" ? -14 : Math.round((r() - 0.4) * 15); return { at: NOW - (2 + i * 8) * 86400, firm: FIRMS[Math.floor(r() * 4)], action, from: action === "up" ? "Hold" : action === "down" ? "Buy" : action === "new" ? "" : "Buy", to: action === "down" ? "Hold" : "Buy", target: b + up, target_before: action === "new" ? null : b }; });
  const sum = (k: string): [number, number] => { const t = trades.filter((x) => x.kind === k && x.at > NOW - 182 * 86400); return [t.length, t.reduce((a, x) => a + x.value!, 0)]; };
  const q = quote(symbol), names = watch.flatMap((w) => w.items.map((i) => i.symbol));
  return {
    symbol, name: q.name!, price: q.price!, currency: q.currency!, people: { trades, ratings, views: [0, 1, 2, 3].map((m) => ({ months_ago: m, strong_buy: 6 - m, buy: 12, hold: 5 + m, sell: 1, strong_sell: m > 1 ? 1 : 0 })) },
    bought: sum("buy"), sold: sum("sell"), fetched_at: NOW - 7200, note: null, read: 9, watched: 10,
    feed: names.slice(0, 8).map((s, i) => ({ symbol: s, name: quote(s).name!, at: NOW - (1 + i * 2) * 86400, trade: i % 2 ? { ...trades[i], kind: i === 3 ? "buy" : "sell", value: 250000 * (i + 1) } : null, rating: i % 2 ? null : { ...ratings[i], action: i % 4 ? "down" : "up" } })),
  };
}

function demoMove(symbol: string): import("./types").MoveView {
  const r = rng(hash(symbol + "o")), q = quote(symbol), us = !symbol.includes("."), iv = 0.018 + r() * 0.01, res = 0.05 + r() * 0.03;
  const past = Array.from({ length: 12 }, (_, i) => { const e = 1 + r(); return { date: isoDay(60 + i * 91), change: (r() - 0.45) * 0.16, detail: `EPS ${(e * 1.05).toFixed(2)}, expected EPS ${e.toFixed(2)}` }; });
  return {
    symbol, name: q.name!, currency: q.currency!, price: q.price!, results_at: us ? NOW + 31 * 86400 : null, results_move: us ? res : null, past, past_average: past.reduce((a, p) => a + Math.abs(p.change), 0) / 12, usual_day: 0.017,
    puts_open: us ? 0.55 + r() * 0.8 : null, puts_traded: us ? 0.5 + r() * 0.8 : null, guard: us ? { days: 25, below: q.price! * 0.95, above: q.price! * 1.05, put: 0.021 + r() * 0.006, call: 0.016 + r() * 0.004 } : null,
    points: us ? [4, 11, 25, 39, 60, 88, 179].map((d) => ({ expiry: NOW + d * 86400, days: d, size: 0.8 * Math.sqrt(iv * iv * d * 0.7 + (d > 31 ? res * res : 0)) })) : [], fetched_at: us ? NOW - 300 : null,
    note: us ? null : "Yahoo has option prices for US shares only, so there is no expected move here. Its past moves on results still help.",
  };
}

const demoAlerts: { rules: { id: number; symbol: string; over: boolean; level: number; note: string; made: number; fired: number | null }[]; log: import("./types").AlertsView["log"] } = {
  rules: [
    { id: 1, symbol: "DEMO1", over: true, level: 400, note: "", made: NOW - 9e5, fired: null },
    { id: 2, symbol: "DEMO4.NZ", over: false, level: 30, note: "have another look", made: NOW - 8e5, fired: null },
    { id: 3, symbol: "^NZ50", over: true, level: 12800, note: "", made: NOW - 7e5, fired: NOW - 9e4 },
  ],
  log: [
    { at: NOW - 1500, kind: "sector", symbol: "^NZ50", title: "Energy is pulling ahead of the NZX 50", body: "Energy +3.1% today, the NZX 50 +0.4%" },
    { at: NOW - 5200, kind: "release", symbol: "", title: "US: CPI m/m 0.4%, higher than expected", body: "for Nov, expected 0.3%, before 0.2%" },
    { at: NOW - 9000, kind: "move", symbol: "DEMO2", title: "Demo company 2 +6.2% today", body: "Now 84.10 USD" },
    { at: NOW - 40000, kind: "results", symbol: "DEMO3", title: "Demo company 3 reports tomorrow", body: "DEMO3, expected EPS 1.20" },
    { at: NOW - 61000, kind: "congress", symbol: "DEMO1", title: "Jane Example (D-CA) bought Demo company 1", body: "DEMO1, US$15k to 50k on 3 Dec, reported 19 Dec" },
    { at: NOW - 70000, kind: "stress", symbol: "^NZ50", title: "NZX 50 has turned stressed", body: "68% likely, from how it has been moving. In such spells it swings by about 24% a year, against 7% in calm ones" },
    { at: NOW - 82000, kind: "range", symbol: "DEMO5.AX", title: "Demo company 5 is below its forecast range", body: "DEMO5.AX is at 41.20, -8.4% this week. The forecast made before Monday had it between 42.10 and 48.30 by now, 19 weeks in 20" },
    { at: NOW - 90000, kind: "level", symbol: "^NZ50", title: "NZX 50 reached 12800", body: "Now 12804.11 NZD" },
    { at: NOW - 110000, kind: "stopped", symbol: "DEMO7", title: "Demo company 7 is no longer listed", body: "Yahoo no longer has DEMO7: it was taken over, renamed or taken off the exchange. Last price 57.20 USD, from 3 Dec 2026" },
    { at: NOW - 130000, kind: "insider", symbol: "DEMO7", title: "Demo company 7: insider buying", body: "C. Demo (director) bought 420k worth" },
  ],
};
let demoPrefs: import("./types").AlertPrefs = {
  how: { rating: "list", sector: "app", congress: "app", range: "app" }, release: "surprise", release_where: "NZ,AU,US", congress: "both", congress_min: 15000, stress: "in", range_odds: 95, short_rise: 1, announced: "sensitive", step_pct: 3, direction: "both", again: false, results_days: 1, insider_min: 100000, ratings: "both", sector_gap: 2, sector_markets: "NZX 50, S&P 500",
  lists: null, held: false, own: { DEMO2: 8, DEMO7: 0 }, quiet: true, quiet_from: "22:00", quiet_to: "07:00", quiet_weekend: false, levels_through: true, most: 3, sound: false,
};
let demoPaused = 0;
function demoAlertsView(): import("./types").AlertsView {
  const own = Object.entries(demoPrefs.own).map(([s, x]) => [s, quote(s).name!, x] as [string, string, number]);
  return { log: demoAlerts.log, prefs: structuredClone(demoPrefs), own, lists: watch.map((w) => [w.id, w.name]), paused_until: demoPaused, quiet: false, waiting: 0, rules: demoAlerts.rules.map((x) => { const q = quote(x.symbol); return { ...x, name: q.name!, price: q.price!, away: x.level / q.price! - 1 }; }) };
}
function demoAddAlert(text: string): string {
  const own = /^(\S+)\s+([\d.]+)\s*%$/.exec(text.trim());
  if (own) { demoPrefs.own[own[1].toUpperCase()] = Number(own[2]); return `You'll be told when ${own[1].toUpperCase()} moves ${own[2]}% in a day`; }
  const m = /^(\S+?)\s*([<>])\s*\$?([\d.,]+)\s*(.*)$/.exec(text);
  if (!m) throw "Type a share, a side and a price: ALERT NVDA > 200";
  demoAlerts.rules.unshift({ id: Date.now(), symbol: m[1].toUpperCase(), over: m[2] === ">", level: Number(m[3].replace(/,/g, "")), note: m[4], made: NOW, fired: null });
  return `You'll be told when ${m[1].toUpperCase()} is at or ${m[2] === ">" ? "above" : "below"} ${m[3]}`;
}

// ── Demo holdings: made up, like everything else here ────────────────────────

const held = (platform: string, name: string, ticker: string, units: number | null, cost: number | null, value: number, currency: string, sector: string, fund = false): import("./types").HoldingRow => ({ platform, name, ticker, units, cost, value, currency, sector, fund });
const DEMO_HELD = [
  held("Broker A", "Demo Chips", "DEMO1", 60, 9800, 0, "USD", "Technology"), held("Broker A", "Demo Cloud", "DEMO2", 24, 5200, 0, "USD", "Technology"),
  held("Broker B", "Demo Medical", "DEMO3.NZ", 90, 12900, 0, "NZD", "Healthcare"), held("Broker B", "Demo Power", "DEMO4.NZ", 45, 7600, 0, "NZD", "Utilities"),
  held("Broker B", "Demo Bank", "DEMO5.AX", 20, 5200, 0, "AUD", "Financial Services"), held("Broker A", "Demo Payments", "DEMO6", 12, 8100, 0, "USD", "Financial Services"),
  held("Broker B", "Demo Freight", "DEMO7.NZ", 22, 7300, 0, "NZD", "Industrials"), held("Broker A", "Demo Robotics ETF", "DEMO8", 15, null, 0, "USD", "Industrials", true),
  held("Demo Funds", "Demo World Fund", "", null, null, 21000, "Global mix, unhedged", "", true), held("Demo Bank", "Term deposit", "", null, null, 9000, "NZD", ""),
];
let demoHeld = structuredClone(DEMO_HELD);

function demoShares(period: string): import("./types").SharesView {
  const n = MK_DAYS[period] ?? 21, back = (s: string) => daily(s).slice(-n - 1), FX: Record<string, number> = { USD: 1.7, AUD: 1.1, NZD: 1 };
  // A gentle made-up drift in each exchange rate.
  const fx = (cur: string, i: number) => (cur === "NZD" ? 1 : FX[cur] * (1 - (0.05 * (n - i)) / 252 + 0.004 * Math.sin((n - i) / 9)));
  const rows = demoHeld, live = rows.filter((r) => r.ticker && r.units);
  const cur = (s: string) => (s.endsWith(".NZ") ? "NZD" : s.endsWith(".AX") ? "AUD" : "USD"), bench = (s: string) => ({ NZD: "^NZ50", AUD: "^AXJO", USD: "^GSPC" })[cur(s)]!;
  const move = (s: string) => { const c = back(s); return c[c.length - 1].c / c[0].c - 1; };
  const lines = live.map((h): import("./types").MyShare => {
    const c = back(h.ticker), k = cur(h.ticker), p0 = c[0].c, p1 = c[c.length - 1].c, f0 = fx(k, 0), f1 = fx(k, n), before = h.units! * p0 * f0, value = h.units! * p1 * f1;
    const beta = 0.6 + (hash(h.ticker) % 90) / 100, market = before * beta * move(bench(h.ticker)), sector = h.fund ? 0 : before * ((hash(h.sector + period) % 60) - 28) / 1000, rate = h.units! * p1 * (f1 - f0);
    return { symbol: h.ticker, name: h.name, sector: h.sector, fund: h.fund, units: h.units!, price: p1, currency: k, change: p1 / p0 - 1, value, live: true, cost: h.cost, causes: { before, add: value - before, market, sector, own: value - before - rate - market - sector, fx: rate }, market: MARKETS.find((m) => m.symbol === bench(h.ticker))!.label, beta };
  }).sort((a, b) => b.value! - a.value!);
  const add = (f: (c: import("./types").Causes) => number) => lines.reduce((a, l) => a + f(l.causes!), 0);
  const total = { before: add((c) => c.before), add: add((c) => c.add), market: add((c) => c.market), sector: add((c) => c.sector), own: add((c) => c.own), fx: add((c) => c.fx) };
  const lc = Number(settings.limit_company ?? 10) / 100, lg = Number(settings.limit_group ?? 25) / 100;
  const mixOf = (all: boolean): import("./types").Spread => {
    const items = rows.flatMap((r) => { const l = lines.find((x) => x.symbol === r.ticker); return l ? [{ r, value: l.value!, currency: l.currency! }] : all ? [{ r, value: r.value ?? 0, currency: r.currency }] : []; }), sum = items.reduce((a, i) => a + i.value, 0);
    const by = (limit: number, key: (i: (typeof items)[number]) => string | null, fine: RegExp) => { const m = new Map<string, number>(); for (const i of items) { const k = key(i); if (k) m.set(k, (m.get(k) ?? 0) + i.value); } return [...m].map(([name, value]) => ({ name, value, share: value / sum, over: value / sum > limit && !fine.test(name) })).sort((a, b) => b.value - a.value); };
    return { company: by(lc, (i) => (i.r.ticker && !i.r.fund ? i.r.name : null), /^$/), sector: by(lg, (i) => i.r.sector || "Funds, cash and other", /^Funds,/), currency: by(lg, (i) => i.currency, /NZD|mix/), platform: by(lg, (i) => i.r.platform, /^$/) };
  };
  const track = (f: (i: number) => number): [number, number][] => Array.from({ length: n + 1 }, (_, i) => [Math.floor(daily("^GSPC").slice(-n - 1)[i].t / 86400), f(i) / f(0) - 1]);
  const hist = new Map(live.map((h) => [h.ticker, back(h.ticker)])), us = back("^GSPC"), nz = back("^NZ50");
  const mine = track((i) => live.reduce((a, h) => a + h.units! * hist.get(h.ticker)![i].c * fx(cur(h.ticker), i), 0) || 1), sp500 = track((i) => us[i].c * fx("USD", i)), nzx50 = track((i) => nz[i].c);
  const costed = lines.filter((l) => l.cost != null);
  return {
    saved_at: rows.length ? NOW - 2 * 86400 : null, rows: structuredClone(rows), period, lines, value: lines.reduce((a, l) => a + l.value!, 0), total, costed: [costed.reduce((a, l) => a + l.value!, 0), costed.reduce((a, l) => a + l.cost!, 0)],
    sp500: sp500[n][1], nzx50: nzx50[n][1], mix: mixOf(false), mix_all: mixOf(true), limit_company: lc, limit_group: lg, track: { mine, sp500, nzx50 }, left_out: [], prices_at: NOW, note: null,
  };
}

// Made-up buys and sells: days ago, share, units, and what was paid or received.
const dealt = (ago: number, ticker: string, units: number, cash: number | null, currency: string): import("./types").Trade => ({ date: isoDay(ago), ticker, name: DEMO_HELD.find((h) => h.ticker === ticker)?.name ?? "Demo Shipping", units, cash, currency });
const DEMO_TRADES = [
  dealt(2150, "DEMO3.NZ", 60, null, "NZD"), dealt(1900, "DEMO9.NZ", 200, null, "NZD"), dealt(1720, "DEMO1", 40, null, "USD"), dealt(1420, "DEMO2", 24, null, "USD"), dealt(1105, "DEMO3.NZ", 50, null, "NZD"),
  dealt(980, "DEMO9.NZ", -200, null, "NZD"), dealt(760, "DEMO1", 20, null, "USD"), dealt(610, "DEMO5.AX", 20, null, "AUD"), dealt(520, "DEMO6", 12, null, "USD"), dealt(430, "DEMO3.NZ", -20, null, "NZD"), dealt(260, "DEMO4.NZ", 40, null, "NZD"),
];
let demoTrades = structuredClone(DEMO_TRADES);

function demoReturns(symbol: string | null): import("./types").ReturnsView {
  type Trade = import("./types").Trade;
  type Earned = import("./types").Earned;
  const end = Math.floor(NOW / 86400), num = (d: string) => Math.floor(Date.parse(d) / 86_400_000), FX: Record<string, number> = { USD: 1.7, AUD: 1.1, NZD: 1 };
  const close = (s: string, d: number) => { const b = daily(s), i = b.findIndex((x) => x.t / 86400 > d); return b[i < 0 ? b.length - 1 : Math.max(0, i - 1)].c; };
  const quoted = (s: string) => (s.endsWith(".NZ") || s === "^NZ50" ? "NZD" : s.endsWith(".AX") ? "AUD" : "USD"), worthOne = (s: string, d: number) => close(s, d) * FX[quoted(s)];
  const names = [...new Set(demoTrades.map((t) => t.ticker))], one = symbol && names.includes(symbol) ? symbol : null;
  // Money in and out, units by day, and two dividends a year of 1.5% each. With an index, the same money there.
  const story = (s: string, index?: string) => {
    const buys: [number, number][] = [], sells: [number, number][] = [], divs: [number, number][] = [], steps: [number, number][] = [];
    let have = 0, twin = 0;
    for (const t of demoTrades.filter((x: Trade) => x.ticker === s)) {
      const d = num(t.date), cash = t.cash == null ? Math.abs(t.units) * worthOne(s, d) : t.cash * (FX[t.currency] ?? 1);
      if (t.units > 0) { buys.push([d, cash]); if (index) twin += cash / worthOne(index, d); }
      else { const part = Math.min(1, -t.units / (have || 1)); if (index) { sells.push([d, twin * part * worthOne(index, d)]); twin *= 1 - part; } else sells.push([d, cash]); }
      have = Math.max(0, have + t.units);
      steps.push([d, index ? twin : have]);
    }
    const units = (d: number) => steps.reduce((a, x) => (x[0] <= d ? x[1] : a), 0);
    if (!index && !FUNDS.has(s)) for (let d = steps[0][0] + 90 + (hash(s) % 80); d <= end; d += 182) if (units(d)) divs.push([d, units(d) * worthOne(s, d) * 0.015]);
    return { buys, sells, divs, units, worth: (d: number) => units(d) * worthOne(index ?? s, d) };
  };
  type Told = ReturnType<typeof story>;
  const upTo = (l: [number, number][], from: number, to: number) => l.reduce((a, x) => (x[0] > from && x[0] <= to ? a + x[1] : a), 0), sum = (l: Told[], f: (s: Told) => number) => l.reduce((a, x) => a + f(x), 0);
  const earned = (l: Told[], from: number, to: number): Earned => {
    const before = sum(l, (s) => s.worth(from)), bought = sum(l, (s) => upTo(s.buys, from, to)), sold = sum(l, (s) => upTo(s.sells, from, to)), dividends = sum(l, (s) => upTo(s.divs, from, to)), worth = sum(l, (s) => s.worth(to));
    const flows: [number, number][] = [...(before ? [[from, before] as [number, number]] : []), ...l.flatMap((s) => [...s.buys, ...[...s.sells, ...s.divs].map(([d, x]): [number, number] => [d, -x])]).filter((x) => x[0] > from && x[0] <= to)];
    const first = flows.length ? Math.min(...flows.map((f) => f[0])) : null, last = worth ? to : Math.max(...flows.map((f) => f[0]));
    let lo = -0.99, hi = 5;
    for (let i = 0; i < 50; i++) { const r = (lo + hi) / 2; if (flows.reduce((a, [d, x]) => a + x * (1 + r) ** ((last - d) / 365.25), 0) > worth) hi = r; else lo = r; }
    const yearly = first != null && last - first >= 364;
    return { before, bought, sold, dividends, worth, gain: worth + sold + dividends - before - bought, first, yearly, rate: first == null ? null : yearly ? lo : (1 + lo) ** ((last - first) / 365.25) - 1 };
  };
  const mine = names.map((s) => story(s)), inUs = names.map((s) => story(s, "^GSPC")), inNz = names.map((s) => story(s, "^NZ50")), picked = <T>(l: T[]) => l.filter((_, i) => !one || names[i] === one);
  const lines = names.map((s, i): import("./types").ReturnLine => { const h = demoHeld.find((x) => x.ticker === s), units = mine[i].units(end); return { symbol: s, name: h?.name ?? "Demo Shipping", units, held: h?.units != null && h.units !== units ? h.units : null, ...earned([mine[i]], 0, end), sp500: earned([inUs[i]], 0, end).rate, nzx50: earned([inNz[i]], 0, end).rate, guessed: demoTrades.filter((t) => t.ticker === s && t.cash == null).length, short: false }; }).sort((x, y) => y.worth - x.worth);
  const all = earned(picked(mine), 0, end), first = all.first ?? end, step = Math.max(1, Math.ceil((end - first) / 300)), days = Array.from({ length: Math.floor((end - first) / step) + 1 }, (_, i) => end - i * step).reverse();
  const point = (l: Told[], day: number) => { const worth = sum(l, (s) => s.worth(day)), net = sum(l, (s) => upTo(s.buys, 0, day) - upTo(s.sells, 0, day) - upTo(s.divs, 0, day)); return { day, worth, net, gain: worth - net }; };
  const year = (d: number) => new Date(d * 86_400_000).getUTCFullYear(), years = Array.from({ length: year(end) - year(first) + 1 }, (_, i) => year(end) - i);
  const move = (s: string, a: number, b: number) => worthOne(s, b) / worthOne(s, a) - 1;
  return {
    trades: structuredClone(demoTrades), lines, one, all, sp500: names.length ? earned(picked(inUs), 0, end) : null, nzx50: names.length ? earned(picked(inNz), 0, end) : null,
    course: names.length ? days.map((d) => point(picked(mine), d)) : [], sp500_course: names.length ? days.map((d) => point(picked(inUs), d).gain) : [], nzx50_course: names.length ? days.map((d) => point(picked(inNz), d).gain) : [],
    years: names.length ? years.map((y) => { const a = num(`${y - 1}-12-31`), b = Math.min(end, num(`${y}-12-31`)); return { year: y, ...earned(picked(mine), a, b), sp500: move("^GSPC", Math.max(a, first), b), nzx50: move("^NZ50", Math.max(a, first), b) }; }) : [],
    dividends: names.flatMap((s, i) => (one && s !== one ? [] : mine[i].divs.map(([d, amount]) => ({ date: new Date(d * 86_400_000).toISOString().slice(0, 10), symbol: s, amount })))).sort((x, y) => y.date.localeCompare(x.date)),
    untraded: demoHeld.filter((h) => h.ticker && h.units && !names.includes(h.ticker)).map((h) => ({ symbol: h.ticker, name: h.name, units: h.units!, cost: h.cost })), prices_at: NOW, note: null,
  };
}
const FUNDS = new Set(["DEMO8"]);

function demoSharesEvents(period: string): import("./types").SharesEvents {
  const past: [number, string, string, string][] = [[0, "DEMO1", "results", "Results: EPS 1.42 (+6.10%), expected EPS 1.34"], [4, "DEMO2", "rating", "Example Bank cut to Hold, target down from 120 to 95"], [16, "DEMO5.AX", "dividend", "Shares went ex-dividend (1.10 AUD a share): the price usually drops by about that much"], [24, "DEMO6", "insider", "A. Example (chief executive officer) sold 1.2M worth"], [47, "DEMO3.NZ", "results", "Results: EPS 0.61 (+3.20%), expected EPS 0.59"], [130, "DEMO7.NZ", "rating", "Demo Securities raised to Buy, target up from 90 to 110"]];
  const days = Math.round(((MK_DAYS[period] ?? 21) * 7) / 5);
  return { past: past.filter((x) => x[0] <= days).map(([d, symbol, kind, text]) => ({ symbol, kind, text, date: isoDay(d) })), next: [{ symbol: "DEMO2", kind: "results", text: "Results (expected)", date: isoDay(-37) }, { symbol: "DEMO5.AX", kind: "dividend", text: "Ex-dividend", date: isoDay(-44) }] };
}

// What Window Dock would be sent, from the made-up prices above.

const dockAlerts: DockPreview["alerts"] = [{ id: "demo", title: "DEMO1 up 5.2% today", detail: "Now 105.20, was 100.00 at the last close." }];

const dockViewOn = (id: string) => (settings[`dock_view_${id}`] ?? (id === "glance" ? "1" : "0")) === "1";

function demoDock(): DockPreview {
  const level = (c: number) => (c > 0 ? "up" : "down"), sign = (c: number, d: number) => `${c > 0 ? "+" : "-"}${Math.abs(c).toFixed(d)}%`;
  const moved = (s: string) => { const q = quote(s); return ((q.price ?? 1) / (q.prev_close ?? 1) - 1) * 100; };
  const day = (t: number) => new Date(t * 1000).toLocaleDateString("en-NZ", { weekday: "short", day: "numeric", month: "short", timeZone: "UTC" }).replace(",", "");
  const numbers = settings.dock_prices_on === "0" ? [] : settings.dock_prices.split(",").filter(Boolean).map((s) => {
    const q = quote(s), c = moved(s), values: (number | null)[] = [], bars = chart(s, "5D").bars.slice(-190);
    bars.forEach((b, i) => { if (i && b.t - bars[i - 1].t > 3 * 3600) values.push(null); values.push(b.c); });
    return { label: s.replace(/\W/g, "").slice(0, 4), name: q.name ?? s, value: sign(c, 1), level: level(c), detail: `${(q.price ?? 0).toFixed(2)}, ${c > 0 ? "up" : "down"} ${Math.abs((q.price ?? 0) - (q.prev_close ?? 0)).toFixed(2)} today`, graph: { values, from: day(bars[0].t), to: "now" } };
  });
  const line = (s: string) => chart(s, "1D").bars.filter((_, i) => i % 3 === 2).map((b) => b.c);
  const move = (s: string, label = s) => ({ label, value: sign(moved(s), 2), level: level(moved(s)), values: line(s) });
  const list = ["DEMO1", "DEMO2", "DEMO3", "SAMPLE"].map((s) => move(s));
  const count = `${list.filter((r) => r.level === "up").length} up, ${list.filter((r) => r.level === "down").length} down`;
  const near = [{ label: "DEMO1 above 110", value: "1.4% to go", level: "warn", share: 0.93 }, { label: "SAMPLE below 40", value: "9.0% to go", share: 0.55 }];
  const next = [{ label: "US CPI m/m +1 more", value: "in 1 h 25 min", level: "warn" }, { label: "Demo One results", value: "in 3 days" }, { label: "RBNZ cash rate decision", value: "in 12 days" }];
  const views = [
    { id: "glance", name: "At a glance", rows: [{ label: `My list: ${count}` }, ...list, ...near, ...next, move("^N225", "Nikkei 225, open"), move("^FTSE", "FTSE 100, closed")] },
    { id: "today", name: "My list today", rows: [{ label: count }, ...list] },
    { id: "levels", name: "Near my alerts", rows: near },
    { id: "next", name: "What's next", rows: next },
    { id: "markets", name: "Markets now", rows: [["^NZ50", "NZX 50, open"], ["^AXJO", "ASX 200, open"], ["^GSPC", "S&P 500, closed"]].map(([s, label]) => move(s, label)) },
  ].filter((v) => dockViewOn(v.id));
  const now = Date.now() / 1000;
  return { installed: true, now, written: now - 4, numbers, alerts: dockAlerts, views };
}

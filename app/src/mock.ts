// Made-up demo data for working on the screens in a browser. Nothing here is real: prices are
// random walks from a fixed seed. The desktop app never uses this file.

import type { Analysis, Bar, ChartData, Pin, Quote, ScanRow, Watchlist } from "./types";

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
const settings: Record<string, string> = { quote_secs: "30", closed_secs: "900", alert_step_pct: "3", close_to_tray: "1", pinned_on_top: "1", chart_style: "candles", layout: "" };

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

function chart(symbol: string, range: string): ChartData {
  let bars: Bar[];
  let warm: Bar[];
  const d = daily(symbol);
  const days: Record<string, number> = { "3M": 63, "6M": 126, YTD: 240, "1Y": 252, "5Y": 1260 };
  let start = 0;
  if (range === "1D") { warm = intraday(symbol, 3, 300); start = warm.length - Math.round(6.5 * 12); }
  else if (range === "5D") { warm = intraday(symbol, 8, 900); start = warm.length - 5 * 26; }
  else if (range === "1M") { warm = intraday(symbol, 60, 3600); start = warm.length - 22 * 7; }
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
    market_time: NOW, updated_at: NOW,
  };
}

function dirOf(c: number[], n: number): "Up" | "Down" | "Sideways" {
  const a = sma(c, n);
  const x = a[a.length - 1]!, y = a[a.length - 6]!;
  const s = (x / y - 1) * 100;
  return s > 0.3 ? "Up" : s < -0.3 ? "Down" : "Sideways";
}

function analysis(symbol: string): Analysis {
  const d = daily(symbol);
  const c = d.map((b) => b.c);
  const last = c[c.length - 1];
  const y = d.slice(-252);
  const hi = Math.max(...y.map((b) => b.h)), lo = Math.min(...y.map((b) => b.l));
  const r = rsi(c);
  const rv = r[r.length - 1]!;
  const ret = (n: number) => (last / c[c.length - 1 - n] - 1) * 100;
  const tl = d.length - 120;
  return {
    symbol, label: null, quote: quote(symbol), exchange: symbol.endsWith(".NZ") ? "NZX" : "New York", open: true, benchmark: symbol.endsWith(".NZ") ? "NZX 50" : "S&P 500",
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
        { t: d[d.length - 30].t, text: "Crossed above 50-day average", tone: 1 },
        { t: d[d.length - 8].t, text: "RSI back under 70", tone: -1 },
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
      from_high_pct: (last / t.high_52w - 1) * 100, from_low_pct: (last / t.low_52w - 1) * 100, latest: t.signals[1],
      agree: dirs.every((d) => d === "Up") ? 1 : dirs.every((d) => d === "Down") ? -1 : 0,
    };
  });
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

export async function call(cmd: string, a: Record<string, any>): Promise<unknown> {
  switch (cmd) {
    case "app_info": return { version: "demo", home: "(demo data, not real prices)", markets: MARKETS, macro_board: MACRO, alerts_paused_until: 0 };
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
    case "chart": return chart(a.symbol, a.range);
    case "analysis": return analysis(a.symbol);
    case "scanner": return scan(a.symbols);
    case "movers": {
      const q = (a.symbols as string[]).map(quote).map((x) => ({ x, c: (x.price! / x.prev_close! - 1) * 100 })).sort((p, q) => q.c - p.c);
      return { up: q.filter((p) => p.c > 0).slice(0, a.n).map((p) => p.x), down: q.filter((p) => p.c < 0).reverse().slice(0, a.n).map((p) => p.x), rising: q.filter((p) => p.c > 0).length, falling: q.filter((p) => p.c < 0).length };
    }
    case "sparklines": return Object.fromEntries((a.symbols as string[]).map((s) => [s, chart(s, "1D").bars.map((b) => [b.t, b.c])]));
    case "search": return [{ symbol: String(a.query).toUpperCase(), name: "Demo search result", exchange: "Demo", kind: "EQUITY" }];
    case "pins": return structuredClone(pins);
    case "add_pin": { const id = Date.now(); pins.push({ id, kind: a.kind, symbol: a.symbol, range: a.range }); fire("pins-changed", null); return id; }
    case "remove_pin": pins = pins.filter((p) => p.id !== a.id); fire("pins-changed", null); return;
    case "order_pins": pins = (a.ids as number[]).map((id) => pins.find((p) => p.id === id)!).filter(Boolean); fire("pins-changed", null); return;
    case "settings": return { ...settings };
    case "set_setting": settings[a.key] = a.value; return;
    case "toggle_pinned":
    case "open_pinned": window.open("#pinned", "pinned", "width=380,height=900"); return;
    default: return null;
  }
}

function fire(event: string, payload: unknown) {
  (listeners.get(event) ?? []).forEach((f) => f(payload));
}

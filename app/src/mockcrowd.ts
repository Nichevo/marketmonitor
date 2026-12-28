// Made-up figures for the browser demo of the pages about other people's money (REBAL, WHO,
// CROWD) and the calendar's lines about rebalancing. Nothing here is real.

import type { AfterThat, CalEvent, CrowdView, FundsWhat, FuturesFull, FuturesRow, Gauge, Points, PositionsView, RebalanceView, Tested } from "./types";

const DAY = 86_400, TODAY = Math.floor(Date.now() / 1000 / DAY);
const iso = (d: number) => new Date(d * DAY * 1000).toISOString().slice(0, 10);

function rng(seed: number) {
  let s = seed >>> 0;
  return () => ((s = (s * 1664525 + 1013904223) >>> 0) / 4294967296);
}
const hash = (s: string) => [...s].reduce((h, c) => Math.imul(h ^ c.charCodeAt(0), 16777619) >>> 0, 2166136261);
const bell = (r: () => number) => (r() + r() + r() + r() - 2) * 1.7;

// ── Rebalancing ──────────────────────────────────────────────────────────

const date = (y: number, m: number, d: number) => Math.floor(Date.UTC(y, m, d) / 1000 / DAY);
/** Not over a weekend. */
const open = (d: number) => { const w = (d + 4) % 7; return w === 6 ? d - 1 : w === 0 ? d - 2 : d; };
const friday = (y: number, m: number, n: number) => { const first = date(y, m, 1), w = (first + 4) % 7; return first + ((5 - w + 7) % 7) + (n - 1) * 7; };

const LINES: Record<FundsWhat, [string, string, number]> = {
  sp: ["US", "S&P 500 rebalances", 3], russell: ["US", "Russell indexes rebuilt", 3], msci: ["WW", "MSCI indexes change", 3], asx: ["AU", "S&P/ASX 200 rebalances", 2],
  nzx: ["NZ", "S&P/NZX 50 rebalances", 3], monthend: ["US", "Month end: funds rebalance", 2], quarterend: ["US", "Quarter end: funds rebalance", 2],
};

/** The days between two, with this month's end leaning to buying. */
export function fundDays(from: number, to: number): { what: FundsWhat; day: string; event: CalEvent }[] {
  const out: { what: FundsWhat; day: string; event: CalEvent }[] = [];
  const now = new Date(TODAY * DAY * 1000);
  const add = (what: FundsWhat, day: number, leans = false) => {
    const [country, title, impact] = LINES[what], late = country === "US" ? 1 : 0;
    const at = what === "msci" ? null : day * DAY + (country === "US" ? 21 : country === "AU" ? 5 : 4) * 3600;
    out.push({ what, day: iso(day), event: { date: iso(day + late), at, country, title: leans ? title.replace("funds rebalance", "funds lean to buying shares") : title, kind: "rebalance", impact, actual: null, forecast: null, previous: null, symbol: null, source: "index rules", confirmed: what !== "msci" || day < TODAY + 200, revised: null, period: null } });
  };
  for (let k = -1; k < 15; k++) {
    const y = now.getUTCFullYear(), m = now.getUTCMonth() + k, end = open(date(y, m + 1, 0)), month = ((m % 12) + 12) % 12;
    if (month % 3 === 2) { const f = friday(y, m, 3); add("nzx", f); add("asx", f); add("sp", f); }
    if (month === 5) add("russell", friday(y, m, 4));
    if (month === 11) add("russell", friday(y, m, 2));
    if (month % 3 === 1) add("msci", end);
    add(month % 3 === 2 ? "quarterend" : "monthend", end, k === 0);
  }
  return out.filter((d) => d.event.date >= iso(from) && d.event.date <= iso(to)).sort((a, b) => a.event.date.localeCompare(b.event.date));
}

export function demoRebalance(): RebalanceView {
  const r = rng(11), cases = Array.from({ length: 280 }, (_, i) => {
    const drift = 0.25 + bell(r) * 0.75, shares = 0.002 - drift * 0.004 + bell(r) * 0.017;
    return { end: open(date(new Date().getUTCFullYear(), new Date().getUTCMonth() - 280 + i, 0)), drift, shares, bonds: bell(r) * 0.007, after: 0.002 + bell(r) * 0.018 };
  });
  const by = [...cases].sort((a, b) => a.drift - b.drift), n = Math.floor(by.length / 3), mean = (v: number[]) => v.reduce((a, b) => a + b, 0) / v.length;
  const third = (side: "buy" | "little" | "sell", g: typeof cases) => ({ side, from: g[0].drift, to: g[g.length - 1].drift, n: g.length, shares: mean(g.map((c) => c.shares)), bonds: mean(g.map((c) => c.bonds)), after: mean(g.map((c) => c.after)), rose: g.filter((c) => c.shares > 0).length });
  const now = new Date(TODAY * DAY * 1000), end = open(date(now.getUTCFullYear(), now.getUTCMonth() + 1, 0));
  let left = 0;
  for (let d = TODAY + 1; d <= end; d++) if (open(d) === d) left++;
  const looked: RebalanceView["looked"] = ([["sp", "S&P 500", 1.6, 0.0064, 0.0073], ["russell", "Russell 2000", 1.5, 0.0104, 0.0099], ["msci", "S&P 500", 1.2, 0.0061, 0.007], ["msci", "S&P/ASX 200", 1.5, 0.0066, 0.0064], ["msci", "S&P/NZX 50", 1.8, 0.0054, 0.0051], ["asx", "S&P/ASX 200", 2.0, 0.006, 0.0066], ["nzx", "S&P/NZX 50", 2.3, 0.0055, 0.0053], ["monthend", "S&P 500", 1.1, 0.0069, 0.0071], ["quarterend", "S&P 500", 1.0, 0.0072, 0.0074]] as [FundsWhat, string, number, number, number][])
    .map(([what, market, volume, moved, usual], i) => ({ what, market, study: { n: what === "monthend" ? 134 : what === "russell" ? 17 : 66, first: date(2010, 2, 19 + i), volume, moved, usual } }));
  return {
    dates: fundDays(TODAY, TODAY + 365).filter((d) => d.event.date >= iso(TODAY)), lean: { since: open(date(now.getUTCFullYear(), now.getUTCMonth(), 0)), day: open(TODAY - 1), shares: -0.031, bonds: 0.008, drift: -0.94, side: "buy" }, month_end: iso(end), left,
    record: { cases, thirds: [third("buy", by.slice(0, n)), third("little", by.slice(n, by.length - n)), third("sell", by.slice(by.length - n))], usual: 0.0021, usual_rose: 0.58, apart: 3.1 }, looked, since: 2010, note: null,
  };
}

// ── Who's buying ─────────────────────────────────────────────────────────

const MONEY = ["Pension and other big funds", "Hedge funds", "Banks and dealers", "Other big traders", "Small traders"];
const THINGS = ["Hedge funds", "Producers and users", "Banks and dealers", "Other big traders", "Small traders"];
const FUTURES: [string, string, string, string, number, number][] = [
  ["13874+", "S&P 500", "Shares", "^GSPC", 31, 4800], ["20974+", "Nasdaq-100", "Shares", "NQ=F", 18, 17000], ["239742", "US small companies", "Shares", "^RUT", -4, 2100], ["244042", "Emerging markets", "Shares", "EEM", 9, 44],
  ["043602", "US 10-year bonds", "Bonds", "IEF", 36, 95], ["020601", "US long bonds", "Bonds", "TLT", 22, 90],
  ["112741", "NZ dollar", "Currencies", "NZDUSD=X", -30, 0.6], ["232741", "Australian dollar", "Currencies", "AUDUSD=X", -26, 0.66], ["099741", "Euro", "Currencies", "EURUSD=X", 28, 1.09], ["096742", "British pound", "Currencies", "GBPUSD=X", -8, 1.27], ["097741", "Japanese yen", "Currencies", "JPY=X", 12, 0.0067],
  ["133741", "Bitcoin", "Crypto", "BTC-USD", 24, 60000],
  ["088691", "Gold", "Commodities", "GC=F", 34, 2300], ["084691", "Silver", "Commodities", "SI=F", 21, 27], ["085692", "Copper", "Commodities", "HG=F", 8, 4.1], ["067651", "Oil", "Commodities", "CL=F", 11, 74], ["023651", "Natural gas", "Commodities", "NG=F", -7, 2.9],
];
const place = (v: number[]) => { const past = v.slice(-157, -1), now = v[v.length - 1]; return past.filter((x) => x < now).length / past.length; };
/** Made up from the figures: some spells when it was far out, and what "followed". */
const followed = (seed: string, times = 14): Tested => {
  const r = rng(hash(seed)), one = (n: number, b: number): AfterThat => ({ times: n, month: b / 3 + (r() - 0.5) * 0.012, quarter: b + (r() - 0.5) * 0.03, rose: 0.56 + r() * 0.2 });
  return { high: one(times + Math.floor(r() * 9), 0.018), low: one(times - 4 + Math.floor(r() * 9), 0.024), usual: { times: 890, month: 0.007, quarter: 0.021, rose: 0.68 } };
};

function full([code, name, group, symbol, base, cost]: (typeof FUTURES)[number]): FuturesFull {
  const r = rng(hash(code)), weeks = 1020, last = TODAY - ((TODAY + 1) % 7) - 1, v = [base, -base * 0.8, -base * 0.25, base * 0.05];
  const trail: [number, number[]][] = [], prices: number[] = [];
  let p = cost * 0.3;
  for (let i = 0; i < weeks; i++) {
    const push = bell(r);
    v[0] += (base - v[0]) * 0.03 + push * 1.7;
    v[1] += (-base * 0.8 - v[1]) * 0.04 - push * 1.2 + bell(r) * 0.8;
    v[2] += (-base * 0.25 - v[2]) * 0.05 + bell(r) * 0.6;
    v[3] += (base * 0.05 - v[3]) * 0.06 + bell(r) * 0.4;
    p *= 1 + 0.0012 + push * 0.006 + bell(r) * 0.012;
    trail.push([last - (weeks - 1 - i) * 7, [...v, -(v[0] + v[1] + v[2] + v[3])]]);
    prices.push(p);
  }
  const scale = cost / p, groups = group === "Commodities" ? THINGS : MONEY;
  return {
    code, name, group, symbol, kind: group === "Commodities" ? "commodity" : "financial", groups, day: last, trail, prices: prices.map((x) => x * scale),
    bets: groups.map((_, g) => { const own = trail.map((t) => t[1][g]), n = own[weeks - 1]; return { long: 1e5 * (1 + n / 100), short: 1e5, net: n, week: n - own[weeks - 2], month: n - own[weeks - 5], place: place(own) }; }),
    tested: groups.map((g) => followed(code + g)),
  };
}
let futures: FuturesFull[] | null = null;
const allFutures = () => (futures ??= FUTURES.map(full));

export function demoPositions(): PositionsView {
  const next = new Date(TODAY * DAY * 1000);
  do next.setUTCDate(next.getUTCDate() + 1); while (![3, 5].includes(next.getUTCDay()));
  return { rows: allFutures().map((f): FuturesRow => ({ code: f.code, name: f.name, group: f.group, symbol: f.symbol, kind: f.kind, groups: f.groups, day: f.day, bets: f.bets, trail: f.trail.slice(-157) })), next: next.getTime() / 1000 + 20.5 * 3600, read: Date.now() / 1000 - 4000, note: null };
}
export const demoMarketPositions = (code: string) => allFutures().find((f) => f.code === code)!;

// ── The crowd ────────────────────────────────────────────────────────────

const FED = "the US Federal Reserve, by FRED";
export function demoCrowd(): CrowdView {
  // Where it hovers, how much it wanders, its last value, days between figures, how many.
  const make = (key: string, source: string, mid: number, wild: number, end: number, step: number, n: number, jumps = 0): Gauge => {
    // Quarterly figures come out ten weeks late.
    const r = rng(hash(key)), trail: Points = [], day = TODAY - (step === 91 ? 90 : 2);
    let v = mid;
    for (let i = 0; i < n; i++) {
      v += (mid - v) * 0.07 + bell(r) * wild + (jumps && r() < 0.012 ? jumps * (0.5 + r()) : 0);
      // The last few steps lead to where it is to end.
      const left = n - 1 - i;
      trail.push([Math.round(day - left * step), left < 8 ? v + ((end - v) * (8 - left)) / 8 : v]);
    }
    const past = trail.slice(0, -1).map((p) => p[1]);
    return { key, value: end, day, before: trail.filter((p) => p[0] <= day - 28 && p[0] >= day - 60).pop()?.[1] ?? null, place: n < 40 ? null : past.filter((x) => x < end).length / past.length, trail, span: (n - 1) * step, tested: n < 40 ? { high: null, low: null, usual: null } : followed(key, 18), source };
  };
  const gauge = (key: string) => { const f = demoMarketPositions("13874+"), g = { big: 0, hedge: 1, small: 4 }[key]!, own: Points = f.trail.slice(-157).map(([d, v]) => [d, v[g]]); return { key, value: own[156][1], day: f.day, before: own[152][1], place: f.bets[g].place, trail: own, span: 156 * 7, tested: f.tested[g], source: "CFTC" }; };
  return {
    gauges: [gauge("big"), gauge("hedge"), gauge("small"), make("flows", FED, 1.8, 0.7, 0.6, 91, 81), make("cash", FED, 1.6, 0.4, 3.1, 7, 521), make("margin", FED, 8, 5, 27, 91, 81), make("vix", "Yahoo", 18, 1.3, 13.4, 7, 521, 14), make("term", "Yahoo", 0.9, 0.022, 0.84, 7, 521, 0.22),
      make("skew", "Yahoo", 134, 3.2, 137, 7, 521), make("puts", "Yahoo", 1.32, 0.12, 1.41, 1.4, 23), make("credit", "Moody's, by FRED", 2, 0.05, 2.04, 7, 521, 0.6), make("short_us", "Yahoo", 2.6, 0.05, 2.71, 15, 4), make("short_au", "ASIC", 4.6, 0.12, 5.4, 7, 52)],
    missing: [],
  };
}

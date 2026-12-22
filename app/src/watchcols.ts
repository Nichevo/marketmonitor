// Watchlist columns, sorting and groups. Extra columns come from the company details the app
// downloads in the background (watch_info); each watchlist remembers its own columns. Sorting
// and grouping apply to every list.

import { big, esc, price } from "./fmt";
import { range52 } from "./markets";
import type { Quote, WatchInfo } from "./types";

export type Col = {
  key: string;
  head: string;
  help: string;
  /** Cell text. */
  show: (i: WatchInfo) => string;
  /** Sort value; null sorts last. */
  value: (i: WatchInfo) => number | string | null;
  tone?: (i: WatchInfo) => number | null;
};

const pc = (x: number | null | undefined, d = 1) => (x == null || !Number.isFinite(x) ? "—" : `${(x * 100).toFixed(d)}%`);
const sp = (x: number | null | undefined, d = 1) => (x == null || !Number.isFinite(x) ? "—" : `${x > 0 ? "+" : ""}${(x * 100).toFixed(d)}%`);
const n1 = (x: number | null | undefined) => (x == null || !Number.isFinite(x) || x <= 0 ? "—" : x.toFixed(1));
const REC: Record<string, string> = { strong_buy: "Strong buy", buy: "Buy", hold: "Hold", underperform: "Under", sell: "Sell", strong_sell: "Strong sell" };

/** "62% of the way from its year's low of 61.20 to its high of 98.40". */
export const yearWords = (i: WatchInfo) => (i.place52 == null ? "" : `${pc(i.place52, 0)} of the way from its year's low${i.low52 == null ? "" : ` of ${price(i.low52)}`} to its high${i.high52 == null ? "" : ` of ${price(i.high52)}`}`);
/** Whether each watchlist row has a small year-range bar under today's chart. */
export const yearBars = () => localStorage.getItem("mm.wyear") !== "0";
export const setYearBars = (on: boolean) => localStorage.setItem("mm.wyear", on ? "1" : "0");

export const COLS: Col[] = [
  { key: "cap", head: "MKT VALUE", help: "Market value in the share's own currency; sorts in US dollars", show: (i) => (i.market_cap == null ? "—" : `${big(i.market_cap)}<small> ${esc(i.currency ?? "")}</small>`), value: (i) => i.market_cap_usd ?? null },
  { key: "pe", head: "P/E", help: "Price against profit over the last 12 months", show: (i) => n1(i.pe), value: (i) => (i.pe && i.pe > 0 ? i.pe : null) },
  { key: "fpe", head: "FWD P/E", help: "Price against the profit analysts expect in the next financial year", show: (i) => n1(i.forward_pe), value: (i) => (i.forward_pe && i.forward_pe > 0 ? i.forward_pe : null) },
  { key: "yield", head: "YIELD", help: "Dividend yield", show: (i) => pc(i.dividend_yield, 2), value: (i) => i.dividend_yield ?? null },
  { key: "growth", head: "REV GROWTH", help: "Revenue growth on a year earlier", show: (i) => sp(i.revenue_growth, 0), value: (i) => i.revenue_growth ?? null, tone: (i) => i.revenue_growth ?? null },
  { key: "margin", head: "MARGIN", help: "Net profit margin", show: (i) => pc(i.profit_margin, 0), value: (i) => i.profit_margin ?? null },
  { key: "target", head: "TO TARGET", help: "Upside to the analysts' average target", show: (i) => sp(i.to_target, 0), value: (i) => i.to_target ?? null, tone: (i) => i.to_target ?? null },
  { key: "rec", head: "ANALYSTS", help: "The analysts' average view", show: (i) => esc(REC[i.recommendation ?? ""] ?? "—"), value: (i) => i.recommendation ?? null },
  { key: "r52", head: "52W", help: "Where the price sits between its lowest (left) and highest (right) of the last year; green near the high, orange near the low. Hover for the prices", show: (i) => (i.place52 == null ? "—" : `<span title="${yearWords(i)}">${range52(i.place52)}</span>`), value: (i) => i.place52 ?? null },
  { key: "vol", head: "VOL", help: "How jumpy the share is now: yearly volatility from daily moves, recent days counting most (EWMA). Hover for where it sits in its last-year range", show: (i) => (i.vol == null ? "—" : `<span title="${i.vol_place == null ? "" : `${(i.vol_place * 100).toFixed(0)}% of the way from its calmest to its jumpiest in the last year`}">${(i.vol * 100).toFixed(0)}%${i.vol_place != null && i.vol_place > 0.8 ? "▲" : i.vol_place != null && i.vol_place < 0.2 ? "▽" : ""}</span>`), value: (i) => i.vol ?? null },
  { key: "stretch", head: "STRETCH", help: "How far the price sits above (+) or below (−) its own six-month mean, in its usual spreads (Ornstein-Uhlenbeck). Past ±2 is unusual. Hover for the mean and how fast gaps have closed", show: (i) => (i.stretch == null ? "—" : `<span title="mean ${i.mean_price?.toFixed(2) ?? "—"}${i.half_life ? ` · gaps have halved in about ${Math.round(i.half_life)} trading days` : " · not pulled back to a mean lately (trending)"}">${i.stretch > 0 ? "+" : ""}${i.stretch.toFixed(1)}${i.half_life ? "" : "*"}</span>`), value: (i) => i.stretch ?? null },
  { key: "vs1m", head: "VS MKT 1M", help: "Lead over the market (S&P 500, or each share's home market: Settings) over the last month, in percentage points; price only, no dividends", show: (i) => sp(i.vs_1m, 1), value: (i) => i.vs_1m ?? null, tone: (i) => i.vs_1m ?? null },
  { key: "vs1y", head: "VS MKT 1Y", help: "Lead over the market (S&P 500, or each share's home market: Settings) over the last year, in percentage points; price only, no dividends", show: (i) => sp(i.vs_1y, 0), value: (i) => i.vs_1y ?? null, tone: (i) => i.vs_1y ?? null },
  { key: "beta", head: "BETA", help: "How much it moves with its market: 1 = the same", show: (i) => (i.beta == null ? "—" : i.beta.toFixed(2)), value: (i) => i.beta ?? null },
  { key: "sector", head: "SECTOR", help: "Yahoo's sector", show: (i) => esc(i.sector ?? "—"), value: (i) => i.sector ?? null },
  { key: "industry", head: "INDUSTRY", help: "Yahoo's industry", show: (i) => esc(i.industry ?? "—"), value: (i) => i.industry ?? null },
  { key: "country", head: "COUNTRY", help: "Where the company is based", show: (i) => esc(i.country ?? "—"), value: (i) => i.country ?? null },
  { key: "market", head: "MARKET", help: "Where it trades", show: (i) => esc(i.market), value: (i) => i.market },
];

export const DEFAULT_COLS = ["cap", "pe", "yield"];
export const PRESETS: [string, string[]][] = [
  ["Simple", []],
  ["Value", ["cap", "pe", "fpe", "yield", "r52"]],
  ["Growth", ["cap", "growth", "margin", "fpe", "target"]],
  ["Business", ["sector", "industry", "country", "cap"]],
  ["Risk", ["vol", "stretch", "beta", "r52"]],
  ["Vs market", ["vs1m", "vs1y", "beta", "cap"]],
];

export function listCols(listId: number): string[] {
  try {
    const v = JSON.parse(localStorage.getItem(`mm.wcols.${listId}`) ?? "null");
    if (Array.isArray(v)) return v.filter((k) => COLS.some((c) => c.key === k));
  } catch { /* ignore */ }
  return DEFAULT_COLS;
}
export const setListCols = (listId: number, cols: string[]) => localStorage.setItem(`mm.wcols.${listId}`, JSON.stringify(cols));

export type Sort = { key: string; dir: 1 | -1 };
export const getSort = (): Sort | null => {
  try { return JSON.parse(localStorage.getItem("mm.wsort") ?? "null"); } catch { return null; }
};
/** Click on a header: down first for numbers (biggest at the top), then up, then list order. */
export function nextSort(cur: Sort | null, key: string, text: boolean): Sort | null {
  const first: 1 | -1 = text ? 1 : -1;
  const s: Sort | null = !cur || cur.key !== key ? { key, dir: first } : cur.dir === first ? { key, dir: (-first) as 1 | -1 } : null;
  localStorage.setItem("mm.wsort", JSON.stringify(s));
  return s;
}

export type Group = "none" | "market" | "sector";
export const getGroup = (): Group => (localStorage.getItem("mm.wgroup") as Group) || "none";
export const GROUP_NEXT: Record<Group, Group> = { none: "market", market: "sector", sector: "none" };
export const setGroup = (g: Group) => localStorage.setItem("mm.wgroup", g);

type Base = { sym: string; name: string; q: Quote | undefined; chg: number | null };
/** Sort value for a base column or an extra one. */
export function sortValue(key: string, b: Base, i: WatchInfo | undefined): number | string | null {
  if (key === "sym") return b.sym;
  if (key === "name") return b.name || null;
  if (key === "chg") return b.chg;
  if (key === "last") return b.q?.price ?? null;
  const c = COLS.find((x) => x.key === key);
  return c && i ? c.value(i) : null;
}

/** Orders items by the sort, missing values last whichever way. */
export function sorted<T>(items: T[], val: (t: T) => number | string | null, dir: 1 | -1): T[] {
  return [...items].sort((a, b) => {
    const x = val(a), y = val(b);
    if (x == null && y == null) return 0;
    if (x == null) return 1;
    if (y == null) return -1;
    return (typeof x === "string" ? x.localeCompare(String(y)) : x - (y as number)) * dir;
  });
}

export const GROUP_LABEL: Record<Group, string> = { none: "NO GROUPS", market: "BY MARKET", sector: "BY SECTOR" };
export const groupOf = (g: Group, i: WatchInfo | undefined, unlisted: boolean): string =>
  unlisted ? "Unlisted" : g === "market" ? i?.market ?? "Other" : i?.sector ?? "Not downloaded yet";

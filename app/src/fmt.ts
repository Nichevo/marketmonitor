// Formatting and tiny DOM helpers shared by every screen.

import type { Quote } from "./types";

export const $ = <T extends HTMLElement = HTMLElement>(sel: string, root: ParentNode = document) => root.querySelector<T>(sel)!;

export function esc(s: unknown): string {
  return String(s ?? "").replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" })[c]!);
}

/** Price with sensible decimals for its size. */
export function price(p: number | null | undefined): string {
  if (p == null || !isFinite(p)) return "—";
  const a = Math.abs(p);
  const d = a >= 1000 ? 0 : a >= 100 ? 2 : a >= 1 ? 2 : a >= 0.1 ? 4 : 5;
  return p.toLocaleString("en-NZ", { minimumFractionDigits: d, maximumFractionDigits: d });
}

/** An exchange rate, where the second decimal is a lot. */
export function rate(x: number | null | undefined): string {
  return x == null || !isFinite(x) ? "—" : x.toLocaleString("en-NZ", { minimumSignificantDigits: 4, maximumSignificantDigits: 4 });
}

export function pct(x: number | null | undefined, digits = 2): string {
  if (x == null || !isFinite(x)) return "—";
  // Signed by what is shown: a change too small to see is 0.00%, not −0.00%.
  const shown = Math.abs(x).toFixed(digits);
  return (Number(shown) === 0 ? "" : x > 0 ? "+" : "−") + shown + "%";
}

export function signed(x: number | null | undefined): string {
  if (x == null || !isFinite(x)) return "—";
  return (x > 0 ? "+" : x < 0 ? "−" : "") + price(Math.abs(x));
}

export function big(x: number | null | undefined): string {
  if (x == null || !isFinite(x)) return "—";
  const a = Math.abs(x);
  // From where the smaller unit would round up to a thousand.
  if (a >= 999.95e9) return (x / 1e12).toFixed(2) + "T";
  if (a >= 999.95e6) return (x / 1e9).toFixed(1) + "B";
  if (a >= 999.5e3) return (x / 1e6).toFixed(1) + "M";
  if (a >= 1e3) return (x / 1e3).toFixed(0) + "K";
  return x.toFixed(0);
}

export function tone(x: number | null | undefined): string {
  if (x == null || !isFinite(x) || Math.abs(x) < 0.005) return "flat";
  return x > 0 ? "up" : "down";
}

/** A mark for a share that no longer trades, in place of its move today; nothing for the rest. */
export function stoppedMark(q: Quote | undefined | null): string {
  if (!q?.stopped) return "";
  const from = q.market_time ? new Date(q.market_time * 1000).toLocaleDateString("en-NZ", { day: "numeric", month: "short", year: "numeric" }) : "";
  const [mark, why] = {
    gone: ["STOPPED", `Yahoo no longer has it: it was taken over, renamed or taken off the exchange. The price is from ${from}`],
    quiet: ["NO TRADES", `No trades since ${from}: halted, suspended or hardly ever traded`],
    unknown: ["NOT FOUND", "Yahoo doesn't know this ticker: check how it is written"],
  }[q.stopped];
  return `<span class="chip stopped" title="${esc(why)}">${mark}</span>`;
}

export function change(q: Quote | undefined | null): number | null {
  if (!q || q.stopped || q.price == null || !q.prev_close) return null;
  return (q.price / q.prev_close - 1) * 100;
}

export function dirArrow(d: string | null | undefined): string {
  return d === "Up" ? "▲" : d === "Down" ? "▼" : d ? "►" : "·";
}
export function dirTone(d: string | null | undefined): string {
  return d === "Up" ? "up" : d === "Down" ? "down" : "flat";
}

export function ago(t: number | null | undefined): string {
  if (!t) return "never";
  const s = Math.max(0, Date.now() / 1000 - t);
  if (s < 60) return `${Math.round(s)}s ago`;
  if (s < 3600) return `${Math.round(s / 60)}m ago`;
  if (s < 86400) return `${Math.round(s / 3600)}h ago`;
  return `${Math.round(s / 86400)}d ago`;
}

export function dateStr(t: number): string {
  return new Date(t * 1000).toLocaleDateString("en-NZ", { day: "numeric", month: "short", year: "numeric" });
}

/** A small SVG line/area chart with the previous close as a dashed line. */
export function miniChart(points: [number, number][], opts: { w: number; h: number; base?: number | null; labels?: boolean }): string {
  const { w, h } = opts;
  if (points.length < 2) {
    const msg = h >= 40 ? `<text x="50%" y="50%" text-anchor="middle" class="mini-empty">waiting for prices</text>` : "";
    return `<svg class="mini" width="100%" height="${h}">${msg}</svg>`;
  }
  const ys = points.map((p) => p[1]);
  const base = opts.base ?? ys[0];
  let lo = Math.min(...ys, base), hi = Math.max(...ys, base);
  if (hi === lo) { hi += 1; lo -= 1; }
  const pad = opts.labels ? 12 : 2;
  // Evenly spaced bars, so nights and weekends don't leave flat gaps.
  const n = points.length - 1;
  const x = (i: number) => (i / n) * (w - 2) + 1;
  const y = (v: number) => pad + (1 - (v - lo) / (hi - lo)) * (h - 2 * pad);
  const up = ys[ys.length - 1] >= base;
  const col = up ? "var(--up)" : "var(--down)";
  const line = points.map((p, i) => `${i ? "L" : "M"}${x(i).toFixed(1)},${y(p[1]).toFixed(1)}`).join("");
  const area = `${line}L${x(n).toFixed(1)},${h - 1}L${x(0).toFixed(1)},${h - 1}Z`;
  const by = y(base).toFixed(1);
  const lab = opts.labels
    ? `<text x="2" y="9" class="mini-lab">${esc(price(hi))}</text><text x="2" y="${h - 2}" class="mini-lab">${esc(price(lo))}</text>`
    : "";
  return `<svg class="mini" width="100%" height="${h}" viewBox="0 0 ${w} ${h}" preserveAspectRatio="none">
    <path d="${area}" fill="${col}" opacity="0.10"/>
    <line x1="0" x2="${w}" y1="${by}" y2="${by}" stroke="var(--muted)" stroke-dasharray="2 3" stroke-width="0.8" vector-effect="non-scaling-stroke"/>
    <path d="${line}" fill="none" stroke="${col}" stroke-width="1.4" vector-effect="non-scaling-stroke"/>${lab}</svg>`;
}

/** The fixed symbol meant by a typed name: "NZ50", "nzx 50" or "S&P 500" become "^NZ50",
 *  "^NZ50", "^GSPC" (same rules as defaults::resolve on the Rust side). */
export function resolveSymbol(typed: string, fixed: { symbol: string; label: string }[]): string {
  const t = typed.trim();
  const norm = (s: string) => s.toUpperCase().replace(/[^A-Z0-9]/g, "");
  const n = norm(t);
  if (!n) return t;
  const exact = fixed.find((f) => f.symbol.toUpperCase() === t.toUpperCase());
  if (exact) return exact.symbol;
  const f = fixed.find((x) => (x.symbol.startsWith("^") && x.symbol.slice(1).toUpperCase() === t.toUpperCase()) || norm(x.label) === n);
  // A US share class: Yahoo writes BRK.B as BRK-B.
  return f ? f.symbol : t.toUpperCase().replace(/^([A-Z]{1,5})\.([AB])$/, "$1-$2");
}

/** Exchange clocks for the header, each with the index whose price shows whether it is trading. */
export const CLOCKS: { code: string; tz: string; index: string; open: [number, number][] }[] = [
  { code: "AKL", tz: "Pacific/Auckland", index: "^NZ50", open: [[600, 1005]] },
  { code: "SYD", tz: "Australia/Sydney", index: "^AXJO", open: [[600, 960]] },
  { code: "TYO", tz: "Asia/Tokyo", index: "^N225", open: [[540, 690], [750, 930]] },
  { code: "HKG", tz: "Asia/Hong_Kong", index: "^HSI", open: [[570, 720], [780, 960]] },
  { code: "LON", tz: "Europe/London", index: "^FTSE", open: [[480, 990]] },
  { code: "FRA", tz: "Europe/Berlin", index: "^GDAXI", open: [[540, 1050]] },
  { code: "NYC", tz: "America/New_York", index: "^GSPC", open: [[570, 960]] },
];

export function clock(tz: string, open: [number, number][]): { time: string; open: boolean } {
  const parts = new Intl.DateTimeFormat("en-GB", { timeZone: tz, hour: "2-digit", minute: "2-digit", weekday: "short", hour12: false }).formatToParts(new Date());
  const get = (t: string) => parts.find((p) => p.type === t)?.value ?? "";
  const hh = Number(get("hour")) % 24, mm = Number(get("minute"));
  const wd = get("weekday");
  const mins = hh * 60 + mm;
  const isOpen = !["Sat", "Sun"].includes(wd) && open.some(([a, b]) => mins >= a && mins < b);
  return { time: `${String(hh).padStart(2, "0")}:${String(mm).padStart(2, "0")}`, open: isOpen };
}

/** A dollar amount in short form: 15000 → "$15K", 1000001 → "$1M". */
export function usdShort(x: number): string {
  const a = Math.abs(x);
  const s = a >= 999.95e6 ? `${+(a / 1e9).toFixed(1)}B` : a >= 999.5e3 ? `${+(a / 1e6).toFixed(1)}M` : a >= 1e3 ? `${Math.round(a / 1e3)}K` : `${Math.round(a)}`;
  return `${x < 0 ? "-" : ""}$${s}`;
}

/** A disclosed amount range: "$1K–15K", "over $50M". */
export function amountRange(low: number, high: number): string {
  if (high <= low) return `over ${usdShort(low)}`;
  return `${usdShort(low)}–${usdShort(high).slice(1)}`;
}

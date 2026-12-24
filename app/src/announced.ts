// What companies tell the New Zealand and Australian exchanges (page ANN): your companies', or
// everyone's on one exchange. Click a line to read the announcement at its exchange.

import { api } from "./api";
import { ago, esc, price, tone } from "./fmt";
import { bare, p1 } from "./markets";
import type { Announced, AnnounceView, Quote, Weight } from "./types";

type Hooks = { openSymbol: (s: string) => void; setStatus: (m: string) => void; quote: (s: string) => Quote | undefined };

const SCOPES: [string, string, string][] = [["mine", "MY COMPANIES", "On your watchlists or the My shares page"], ["NZX", "ALL OF NZX", ""], ["ASX", "ALL OF ASX", ""]];
const LEAST: [Weight, string, string][] = [
  ["sensitive", "★ PRICE SENSITIVE", "What the exchange marked as likely to move the price, and trading halts"],
  ["news", "NEWS", "Everything but paperwork"],
  ["routine", "EVERYTHING", "Holders' and directors' notices, share counts and fund values too"],
];
const DAYS: [number, string][] = [[1, "24H"], [7, "7D"], [30, "30D"], [365, "1Y"]];
const ABOUT: Record<string, [string, string]> = {
  halt: ["HALT", "#b91c1c"], results: ["RESULTS", "#1e3a8a"], deal: ["DEAL", "#0f766e"], people: ["PEOPLE", "#6d28d9"], meeting: ["MEETING", "#6b7280"], dividend: ["DIVIDEND", "#6b7280"],
  holders: ["HOLDERS", "#9aa1aa"], shares: ["SHARES", "#9aa1aa"], fund: ["FUND", "#9aa1aa"], news: ["NEWS", "#475569"],
};

const stored = (k: string, or: string) => localStorage.getItem(`mm.an.${k}`) ?? or;
const F = { scope: stored("scope", "mine"), least: stored("least", "news") as Weight, days: Number(stored("days", "7")), words: "", symbol: "" };
const save = () => (["scope", "least", "days"] as const).forEach((k) => localStorage.setItem(`mm.an.${k}`, String(F[k])));

/** Reads "NZX", "ASX" or a share after ANN. */
export function announcedFor(arg: string, resolve: (s: string) => string) {
  const a = arg.trim().toUpperCase();
  F.words = "";
  F.symbol = a && a !== "NZX" && a !== "ASX" ? resolve(a) : "";
  if (!F.symbol && a) F.scope = a;
  // One share's are few: a year of them.
  if (F.symbol && F.days < 365) F.days = 365;
}

const clock = (t: number) => new Date(t * 1000).toLocaleTimeString("en-NZ", { hour: "numeric", minute: "2-digit" });
const dayName = (t: number) => new Date(t * 1000).toLocaleDateString("en-NZ", { weekday: "long", day: "numeric", month: "long", year: "numeric" });
export const aboutChip = (a: Announced) => `<span class="hl-tag" style="background:${ABOUT[a.about]?.[1] ?? "#475569"}">${ABOUT[a.about]?.[0] ?? esc(a.about.toUpperCase())}</span>`;

function table(v: AnnounceView, hooks: Hooks): string {
  let last = "";
  const rows = v.rows.map((a) => {
    const day = dayName(a.at), head = day === last ? "" : `<tr class="an-day"><td colspan="7">${esc(day)}</td></tr>`;
    last = day;
    const q = hooks.quote(a.symbol);
    return `${head}<tr class="click an-row ${a.weight === "routine" ? "an-small" : ""}" data-id="${esc(a.id)}" data-s="${esc(a.symbol)}" title="Read it at ${a.exchange}">
      <td class="muted">${clock(a.at)}</td><td><span class="cc co an-sym" title="Open its chart">${esc(bare(a.symbol))}</span>${F.scope === "mine" || F.symbol ? "" : a.followed ? ` <span class="an-mine" title="You follow it">●</span>` : ""}</td>
      <td class="name">${esc(a.name ?? "")}</td><td>${aboutChip(a)}</td><td class="an-title">${a.weight === "sensitive" ? `<span class="star" title="Price sensitive">★</span>` : ""}${esc(a.title)}</td>
      <td class="num ${tone(a.change == null ? null : a.change * 100)}">${a.change == null ? "" : p1(a.change)}</td><td class="num">${q?.price == null ? "" : price(q.price)}</td></tr>`;
  });
  return `<table class="t an-table"><thead><tr><th>TIME</th><th>SYM</th><th>COMPANY</th><th>ABOUT</th><th>ANNOUNCEMENT</th><th class="num" title="The share's change on the day it could first move the price. Other things move prices too.">THAT DAY</th><th class="num">PRICE NOW</th></tr></thead><tbody>${rows.join("")}</tbody></table>`;
}

function nothing(v: AnnounceView): string {
  if (F.words) return "Nothing fits those words.";
  if (F.scope === "mine" && !F.symbol) return "Nothing from your companies in this time. Companies on NZX and the ASX count when they are on a watchlist or the My shares page.";
  if (F.scope === "ASX" && !v.asx_read) return `The ASX's list couldn't be read${v.note ? `: ${esc(v.note)}` : ""}.`;
  return "Nothing in this time.";
}

let seq = 0;
let redraw: (() => void) | null = null;
/** Reads the page's list again, keeping what is typed. */
export const refreshAnnounced = () => redraw?.();

export async function renderAnnounced(el: HTMLElement, hooks: Hooks) {
  const pick = (cls: string, of: [string | number, string, string?][], now: string | number) => of.map(([v, l, t]) => `<button class="tool ${cls} ${v === now ? "on" : ""}" data-v="${v}" title="${esc(t ?? "")}">${l}</button>`).join("");
  el.innerHTML = `<div class="cg-page an-page">
    <div class="cg-bar"><span class="code">AN</span><b>ANNOUNCEMENTS</b>
      ${F.symbol ? `<button class="tool on an-x" title="Back to the lists">${esc(F.symbol)} ✕</button><button class="tool an-chart">CHART</button>` : pick("an-scope", SCOPES, F.scope)}
      <span class="sep"></span>${pick("an-least", LEAST, F.least)}<span class="sep"></span>${pick("an-days", DAYS, F.days)}
      <span class="sp"></span><input class="cg-q an-q" spellcheck="false" placeholder="words or a ticker…" value="${esc(F.words)}"></div>
    <section class="pane an-list"><div class="body"><div class="empty">Loading…</div></div></section>
    <div class="cg-foot muted"></div></div>`;
  const again = () => { save(); renderAnnounced(el, hooks); };
  const wire = (cls: string, set: (v: string) => void) => el.querySelectorAll<HTMLButtonElement>(`.${cls}`).forEach((b) => (b.onclick = () => { set(b.dataset.v!); again(); }));
  wire("an-scope", (v) => (F.scope = v));
  wire("an-least", (v) => (F.least = v as Weight));
  wire("an-days", (v) => (F.days = Number(v)));
  el.querySelector<HTMLButtonElement>(".an-x")?.addEventListener("click", () => { F.symbol = ""; again(); });
  el.querySelector<HTMLButtonElement>(".an-chart")?.addEventListener("click", () => hooks.openSymbol(F.symbol));
  const box = el.querySelector<HTMLInputElement>(".an-q")!, body = el.querySelector<HTMLElement>(".an-list .body")!, foot = el.querySelector<HTMLElement>(".cg-foot")!;

  const fill = async () => {
    const mine = ++seq;
    let v: AnnounceView;
    try {
      v = await api.announcements({ scope: F.scope, symbol: F.symbol || undefined, least: F.least, days: F.days, words: F.words });
    } catch (e) {
      if (mine === seq && el.isConnected) body.innerHTML = `<div class="empty">${esc(e)}</div>`;
      return;
    }
    if (mine !== seq || !body.isConnected) return;
    // "FPH" was found as FPH.NZ.
    if (F.symbol && v.symbol && v.symbol !== F.symbol) { F.symbol = v.symbol; el.querySelector(".an-x")!.textContent = `${F.symbol} ✕`; }
    body.innerHTML = v.rows.length ? table(v, hooks) : `<div class="empty">${nothing(v)}</div>`;
    body.querySelectorAll<HTMLElement>(".an-row").forEach((r) => (r.onclick = () => api.openStory(r.dataset.id!).catch((e) => hooks.setStatus(String(e)))));
    body.querySelectorAll<HTMLElement>(".an-sym").forEach((c) => (c.onclick = (e) => { e.stopPropagation(); hooks.openSymbol(c.closest<HTMLElement>("tr")!.dataset.s!); }));
    const read = [v.nzx_read ? `NZX read ${ago(v.nzx_read)}` : "NZX not read yet", v.asx_read ? `ASX read ${ago(v.asx_read)}` : ""].filter(Boolean).join(" · ");
    const since = v.nzx_since && v.nzx_since > Date.now() / 1000 - F.days * 86400 && F.scope !== "ASX" ? ` NZX lists only the last two days or so, so its announcements are here from ${new Date(v.nzx_since * 1000).toLocaleDateString("en-NZ", { day: "numeric", month: "long" })} on, when the app was open.` : "";
    foot.innerHTML = `${v.matched > v.rows.length ? `Newest ${v.rows.length} of ${v.matched.toLocaleString()}. ` : ""}${read}.${since} Click a line to read it at its exchange, a ticker for its chart. Alerts on these: ALERT page.${v.note ? ` <span class="err">⚠ ${esc(v.note)}</span>` : ""}`;
    hooks.setStatus(`${v.matched.toLocaleString()} announcement${v.matched === 1 ? "" : "s"}.`);
  };
  redraw = () => { if (el.isConnected && body.isConnected) fill(); };
  let typing = 0;
  box.oninput = () => { clearTimeout(typing); typing = window.setTimeout(() => { F.words = box.value.trim(); fill(); }, 250); };
  await fill();
}

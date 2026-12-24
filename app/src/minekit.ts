// What the two halves of the My shares page share: THIS PERIOD (mine.ts) and SINCE BOUGHT
// (bought.ts). What was chosen last, amounts that can be hidden, lines over time, and dialogs.

import { day } from "./dig";
import { esc } from "./fmt";

export type MineHooks = { openSymbol: (s: string) => void; openWhy: (s: string, period: string) => void; setStatus: (m: string) => void };
export type By = "cause" | "share" | "sector";
export type MixBy = "sector" | "company" | "currency" | "platform";

const saved = (k: string, d: string) => localStorage.getItem(`mm.mine.${k}`) ?? d;
export const P = {
  view: saved("view", "period") as "period" | "bought",
  period: saved("period", "1M"), by: saved("by", "cause") as By, mix: saved("mix", "sector") as MixBy,
  /** The mix counts funds and cash from the table too. */
  all: saved("all", "0") === "1",
  hide: saved("hide", "0") === "1",
  /** The chart since bought: the gain, or what it is worth. */
  line: saved("line", "gain") as "gain" | "worth",
  /** The share looked at; empty for all of them. */
  one: "",
};
export function remember() {
  for (const [k, v] of [["view", P.view], ["period", P.period], ["by", P.by], ["mix", P.mix], ["all", P.all ? "1" : "0"], ["hide", P.hide ? "1" : "0"], ["line", P.line]]) localStorage.setItem(`mm.mine.${k}`, v);
}

export const whole = (n: number) => Math.round(Math.abs(n)).toLocaleString("en-NZ");
export const HIDDEN = "•••";
export const amount = (n: number | null) => (n == null ? "—" : P.hide ? HIDDEN : (n < 0 ? "−" : "") + whole(n));
export const moved = (n: number) => (Math.round(n) > 0 ? "+" : Math.round(n) < 0 ? "−" : "") + whole(n);
export const unitsText = (u: number) => u.toLocaleString("en-NZ", { maximumFractionDigits: 4 });
export const pick = (cls: string, list: [string, string][], on: string) => list.map(([k, n]) => `<button class="tool ${cls} ${k === on ? "on" : ""}" data-v="${k}">${n}</button>`).join("");

/** The start of the bar at the top, the same for both halves. */
export const barStart = () => `<span class="code">MINE</span><b>MY SHARES</b><span class="sep"></span>${pick("mi-view", [["period", "THIS PERIOD"], ["bought", "SINCE BOUGHT"]], P.view)}<span class="sep"></span>`;
export const hideButton = () => `<button class="tool mi-hide ${P.hide ? "on" : ""}" title="Leave only percentages on screen">${P.hide ? "SHOW AMOUNTS" : "HIDE AMOUNTS"}</button>`;

/** Name, day number with a value, and the line's colour; the last is drawn on top and named first. */
export type Line = [string, [number, number][], string];

export function drawLines(box: HTMLElement, lines: Line[], look: { show: (n: number) => string; zero: string; right?: number }) {
  const w = Math.max(260, box.clientWidth), h = Math.max(140, box.clientHeight), top = 24, foot = 18, right = look.right ?? 52;
  const all = lines.flatMap((l) => l[1]), lo = Math.min(0, ...all.map((p) => p[1])), hi = Math.max(0, ...all.map((p) => p[1])), a = Math.min(...all.map((p) => p[0])), b = Math.max(...all.map((p) => p[0]));
  const x = (d: number) => 6 + ((d - a) / (b - a || 1)) * (w - right - 6), y = (c: number) => top + ((hi - c) / (hi - lo || 1)) * (h - top - foot);
  const date = (d: number) => day(new Date(d * 86_400_000).toISOString().slice(0, 10));
  const ticks = [hi, 0, lo].filter((t, i, q) => q.every((o, j) => j >= i || Math.abs(y(o) - y(t)) > 14));
  const last = (p: [number, number][]) => (p.length ? look.show(p[p.length - 1][1]) : "—");
  box.innerHTML = `<div class="mi-key">${[...lines].reverse().map(([n, p, c]) => `<span><i class="${c}"></i>${esc(n)} <b>${last(p)}</b></span>`).join("")}</div>
    <svg class="hl-svg mi-svg" width="${w}" height="${h}">${ticks.map((t) => `<line class="${t ? "g" : "g0"}" x1="6" x2="${w - right}" y1="${y(t)}" y2="${y(t)}"/><text class="ax" x="${w - right + 5}" y="${y(t) + 4}">${t ? look.show(t) : look.zero}</text>`).join("")}
    ${lines.map(([, p, c]) => `<path class="${c}" d="${p.map(([d, r], i) => `${i ? "L" : "M"}${x(d).toFixed(1)} ${y(r).toFixed(1)}`).join("")}"/>`).join("")}
    <text class="ax" x="6" y="${h - 5}">${date(a)}</text><text class="ax" x="${w - right}" y="${h - 5}" text-anchor="end">${date(b)}</text><line class="mi-cur" y1="${top}" y2="${h - foot}" visibility="hidden"/></svg><div class="mi-tip" hidden></div>`;
  const svg = box.querySelector("svg")!, cur = box.querySelector(".mi-cur")!, tip = box.querySelector<HTMLElement>(".mi-tip")!, mine = lines[lines.length - 1][1];
  const at = (p: [number, number][], d: number) => { let r: number | null = null; for (const q of p) { if (q[0] > d) break; r = q[1]; } return r == null ? "—" : look.show(r); };
  svg.onpointermove = (e) => {
    const d = a + ((e.clientX - svg.getBoundingClientRect().left - 6) / (w - right - 6)) * (b - a);
    const [near] = mine.reduce((m, q) => (Math.abs(q[0] - d) < Math.abs(m[0] - d) ? q : m));
    cur.setAttribute("x1", String(x(near)));
    cur.setAttribute("x2", String(x(near)));
    cur.setAttribute("visibility", "visible");
    tip.innerHTML = `<b>${date(near)}</b>${[...lines].reverse().map(([n, p]) => `<br>${esc(n)} ${at(p, near)}`).join("")}`;
    tip.hidden = false;
    tip.style.left = `${x(near) > w / 2 ? x(near) - tip.offsetWidth - 8 : x(near) + 8}px`;
  };
  svg.onpointerleave = () => { tip.hidden = true; cur.setAttribute("visibility", "hidden"); };
}

/** A box over the page. `frame` fills it, as often as there are steps; [data-x] closes it. */
export function modal() {
  document.querySelector(".modal")?.remove();
  const m = document.createElement("div");
  m.className = "modal mi-dialog";
  document.body.appendChild(m);
  const close = () => m.remove();
  const frame = (title: string, body: string, foot: string) => {
    m.innerHTML = `<div><header><b>${title}</b></header><div class="mi-in">${body}<p class="err" hidden></p></div><div class="foot">${foot}</div></div>`;
    m.querySelector<HTMLElement>("[data-x]")!.onclick = close;
  };
  const fail = (e: unknown) => { const err = m.querySelector<HTMLElement>(".err")!; err.hidden = false; err.textContent = String(e); err.scrollIntoView(); };
  return { m, close, frame, fail, ok: () => m.querySelector<HTMLButtonElement>("[data-ok]")! };
}

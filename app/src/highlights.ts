// The few things most worth a look today (page TODAY): ten large points at first, the most
// important on top, and a button for any more, each in a sentence or two with a button to the page that has the rest.
// The engine chooses them (crates/mm-core/src/highlights.rs); a tick puts one away.

import { api } from "./api";
import { esc } from "./fmt";
import { SCREENS } from "./menu";
import type { Highlight, HighlightsView } from "./types";

type Hooks = { setStatus: (m: string) => void; open: (cmd: string) => void };

const TAGS: Record<Highlight["tone"], string> = { up: "▲ UP", down: "▼ DOWN", check: "CHECK", ahead: "COMING UP", news: "NEWS" };
const EVERY = 5 * 60_000;

/** The name of the page a command opens, as the menu has it. */
function pageName(cmd: string): string {
  if (cmd === "REGIME") return "Market mood";
  if (/^ECON \w\w BRIEF$/.test(cmd)) return "The economy";
  return SCREENS.flatMap((g) => g.items).find((s) => s.cmd && (cmd === s.cmd || cmd.startsWith(`${s.cmd} `)))?.name ?? "Chart";
}

const point = (p: Highlight, i: number) => `<li class="kp-item kp-${p.tone} ${p.done ? "done" : ""}" data-i="${i}">
    <button class="kp-tick" role="checkbox" aria-checked="${p.done}" title="${p.done ? "Take the tick away" : "Looked at: gone from tomorrow, until there is something new about it"}">${p.done ? "✓" : ""}</button>
    <div class="kp-tag">${TAGS[p.tone]}</div>
    <div class="kp-text"><h3>${esc(p.head)}${p.mine && !["mine", "limit"].includes(p.kind) ? ` <span class="kp-mine">YOU OWN IT</span>` : ""}</h3><p>${esc(p.why)}</p></div>
    <button class="kp-open">${esc(pageName(p.cmd))} ›</button></li>`;

function summary(v: HighlightsView): string {
  const day = new Date(v.at * 1000).toLocaleDateString("en-NZ", { weekday: "long", day: "numeric", month: "long", timeZone: "Pacific/Auckland" });
  const open = v.points.filter((p) => !p.done).length;
  return `${day} · ${open ? `${open} thing${open === 1 ? "" : "s"} worth a look` : v.points.length ? "all looked at" : "nothing stands out"}`;
}

export async function renderHighlights(el: HTMLElement, hooks: Hooks) {
  el.innerHTML = `<div class="cg-page kp-page"><div class="cg-bar"><span class="code">HL</span><b>HIGHLIGHTS</b><span class="kp-sum muted"></span></div>
    <div class="kp-body"><div class="empty">Loading…</div></div><div class="cg-foot muted"></div></div>`;
  const q = <T extends HTMLElement>(s: string) => el.querySelector<T>(s)!;
  const body = q(".kp-body");
  let v: HighlightsView | null = null;
  let all = false;

  const draw = () => {
    if (!v) return;
    q(".kp-sum").textContent = summary(v);
    body.innerHTML = v.points.length
      ? `<ol class="kp-list">${(all ? v.points : v.points.slice(0, v.points.length - v.more)).map(point).join("")}</ol>${v.more ? `<button class="kp-more" aria-expanded="${all}">${all ? "Show fewer" : `Show ${v.more} more`}</button>` : ""}`
      : `<div class="empty kp-none"><b>Nothing stands out right now.</b><br>No unusual moves among the shares you follow, and nothing big in the next few days.</div>`;
    q(".cg-foot").textContent = `The most important first. A tick puts one away from tomorrow on, until there is something new about it or a month has passed. None of it is advice to buy or sell.`;
    const more = body.querySelector<HTMLElement>(".kp-more");
    if (more) more.onclick = () => { all = !all; draw(); body.querySelector<HTMLElement>(".kp-more")?.focus(); };
    body.querySelectorAll<HTMLElement>(".kp-item").forEach((li) => {
      const p = v!.points[Number(li.dataset.i)];
      li.onclick = () => hooks.open(p.cmd);
      li.querySelector<HTMLElement>(".kp-tick")!.onclick = (e) => {
        e.stopPropagation();
        p.done = !p.done;
        api.tickHighlights(p.ids, p.done).catch((err) => hooks.setStatus(String(err)));
        draw();
        body.querySelector<HTMLElement>(`[data-i="${li.dataset.i}"] .kp-tick`)?.focus();
      };
    });
  };
  const fill = async () => {
    v = await api.highlights();
    if (body.isConnected) draw();
  };
  await fill();
  const timer = setInterval(() => { if (body.isConnected) fill().catch(() => undefined); else clearInterval(timer); }, EVERY);
}

// MINE: your own shares. What they are worth, what drove the gain over a period (the market, the
// sector, the company, the exchange rate), how they did against the market, how much sits in one
// place, and what happened to the companies. Holdings are pasted from a spreadsheet and kept on
// this PC. HIDE AMOUNTS leaves only percentages on screen.

import { api } from "./api";
import { drawSteps, type Step } from "./contrib";
import { day, KIND_CHIP, pane } from "./dig";
import { ago, esc, price } from "./fmt";
import { PERIOD_WORDS, bar, bare, keep, p1, pts, t1 } from "./markets";
import type { Causes, HoldingRow, MixSlice, MyShare, SharesEvents, SharesView } from "./types";

type Hooks = { openSymbol: (s: string) => void; openWhy: (s: string, period: string) => void; setStatus: (m: string) => void };
type By = "cause" | "share" | "sector";
type MixBy = "sector" | "company" | "currency" | "platform";

const MINE_PERIODS = ["1D", "1W", "1M", "3M", "6M", "YTD", "1Y"];
const saved = (k: string, d: string) => localStorage.getItem(`mm.mine.${k}`) ?? d;
const P = {
  period: saved("period", "1M"), by: saved("by", "cause") as By, mix: saved("mix", "sector") as MixBy,
  /** The mix counts funds and cash from the table too. */
  all: saved("all", "0") === "1",
  hide: saved("hide", "0") === "1",
  /** The share whose causes are shown; empty for all of them. */
  one: "",
};
function remember() {
  for (const [k, v] of [["period", P.period], ["by", P.by], ["mix", P.mix], ["all", P.all ? "1" : "0"], ["hide", P.hide ? "1" : "0"]]) localStorage.setItem(`mm.mine.${k}`, v);
}

const whole = (n: number) => Math.round(Math.abs(n)).toLocaleString("en-NZ");
const HIDDEN = "•••";
const amount = (n: number | null) => (n == null ? "—" : P.hide ? HIDDEN : (n < 0 ? "−" : "") + whole(n));
const moved = (n: number) => (Math.round(n) > 0 ? "+" : Math.round(n) < 0 ? "−" : "") + whole(n);
const pick = (cls: string, list: [string, string][], on: string) => list.map(([k, n]) => `<button class="tool ${cls} ${k === on ? "on" : ""}" data-v="${k}">${n}</button>`).join("");
const unitsText = (u: number) => u.toLocaleString("en-NZ", { maximumFractionDigits: 4 });

// ── Top line ─────────────────────────────────────────────────────────────

function read(v: SharesView): string {
  const t = v.total;
  if (!t.before) return "";
  const size = (x: number) => (P.hide ? `${Math.abs((x / t.before) * 100).toFixed(1)} points` : `NZ$${whole(x)}`);
  const parts: [string, number][] = [["markets", t.market], ["sectors", t.sector], ["the companies themselves", t.own], ["the exchange rate", t.fx]];
  parts.sort((a, b) => Math.abs(b[1]) - Math.abs(a[1]));
  const say = ([n, x]: [string, number]) => `${n} ${x < 0 ? "took off" : "added"} ${size(x)}`;
  const out = [`${say(parts[0]).replace(/^./, (c) => c.toUpperCase())} and ${say(parts[1])}.`];
  const rows = v.lines.filter((l) => l.causes).sort((a, b) => b.causes!.add - a.causes!.add), top = rows[0], low = rows[rows.length - 1];
  if (rows.length > 1) {
    const said = [top.causes!.add > 0 ? `${top.name} helped most` : "", low.causes!.add < 0 ? `${low.name} hurt most` : ""].filter(Boolean);
    if (said.length) out.push(`${said.join(" and ")}.`);
  }
  if (v.sp500 != null) {
    const d = (t.add / t.before - v.sp500) * 100;
    out.push(Math.abs(d) < 0.05 ? "That is level with the S&P 500 in NZ dollars." : `That is ${Math.abs(d).toFixed(1)} points ${d < 0 ? "behind" : "ahead of"} the S&P 500 in NZ dollars.`);
  }
  return esc(out.join(" "));
}

function head(v: SharesView): string {
  const t = v.total, [now, cost] = v.costed;
  const box = (name: string, text: string, x: number | null, tip = "") => `<div title="${esc(tip)}"><small>${name}</small><b class="${x == null ? "" : t1(x)}">${text}</b></div>`;
  const both = (add: number, of: number) => `${P.hide ? "" : `${moved(add)} `}${p1(add / of)}`;
  const uncosted = v.lines.filter((l) => l.cost == null).length;
  return `${box("Worth now", `NZ$${amount(v.value)}`, null)}
    ${box(PERIOD_WORDS[v.period].replace(/^./, (c) => c.toUpperCase()), t.before ? both(t.add, t.before) : "—", t.before ? t.add / t.before : null)}
    ${box("Since bought", cost ? both(now - cost, cost) : "no costs yet", cost ? now / cost - 1 : null, uncosted ? `${uncosted} share${uncosted === 1 ? " has" : "s have"} no cost in the table and ${uncosted === 1 ? "is" : "are"} left out` : "")}
    <p>${read(v)}</p>`;
}

// ── What drove it ────────────────────────────────────────────────────────

function drawDrivers(el: HTMLElement, v: SharesView, again: () => void) {
  const box = el.querySelector<HTMLElement>(".mi-drive .body")!;
  const one = v.lines.find((l) => l.symbol === P.one), t: Causes | null = one ? one.causes : v.total;
  el.querySelector(".mi-drive .title")!.textContent = one ? `WHAT DROVE ${bare(one.symbol)}` : "WHAT DROVE IT";
  el.querySelector<HTMLElement>(".mi-one")!.hidden = !one;
  el.querySelector<HTMLElement>(".mi-all")!.hidden = !!one;
  if (!t || !t.before) { box.innerHTML = `<div class="empty">No prices for this period.</div>`; return; }
  const step = (label: string, tip: string, add: number, more: Partial<Step> = {}): Step => ({ label, tip, add, note: "", from: 0, ...more });
  let steps: Step[];
  if (one || P.by === "cause") {
    steps = [
      step(one ? one.market : "Markets", one ? `${one.market}'s move${one.beta == null ? "" : `, times ${one.beta.toFixed(2)}: how closely this share follows it`}` : "Each share's own market, times how closely the share follows it", t.market),
      step(one ? "Its sector" : "Sectors", "How the rest of the sector did against the market", t.sector),
      step(one ? (one.fund ? "The fund itself" : "The company itself") : "The companies", "What is left over", t.own),
      step("Exchange rate", "What the NZ dollar's own move did", t.fx),
    ];
  } else if (P.by === "share") {
    const rows = v.lines.filter((l) => l.causes).sort((a, b) => Math.abs(b.causes!.add) - Math.abs(a.causes!.add));
    const fits = Math.max(4, Math.floor(box.clientHeight / 17) - 5), cut = rows.length <= fits + 1 ? rows.length : fits, rest = rows.slice(cut);
    steps = rows.slice(0, cut).sort((a, b) => b.causes!.add - a.causes!.add).map((l) => step(bare(l.symbol), l.name, l.causes!.add, { symbol: l.symbol, note: p1(l.causes!.add / l.causes!.before) }));
    if (rest.length) steps.push(step(`${rest.length} others`, "Smaller changes added together", rest.reduce((a, l) => a + l.causes!.add, 0), { rest: true }));
  } else {
    const by = new Map<string, number>();
    for (const l of v.lines) if (l.causes) by.set(l.sector || "Funds and other", (by.get(l.sector || "Funds and other") ?? 0) + l.causes.add);
    steps = [...by].sort((a, b) => b[1] - a[1]).map(([s, x]) => step(s, s, x));
  }
  const base = t.before;
  if (P.hide) steps.forEach((s) => (s.add /= base));
  drawSteps(box, steps, {
    left: 160, right: 64, show: P.hide ? pts : moved, tip: P.hide ? (n) => `${(n * 100).toFixed(2)} points` : (n) => `NZ$${whole(n)}`,
    foot: [`In ${P.hide ? "percentage points" : "NZ dollars"}; each bar starts where the last ended.`, one ? `${one.name}: ${p1(t.add / base, 2)} in NZ dollars` : `All of your shares: ${p1(t.add / base, 2)}`],
  });
  box.querySelectorAll<SVGGElement>(".cb-go").forEach((g) => (g.onclick = () => { P.one = g.dataset.s!; again(); }));
}

// ── Holdings ─────────────────────────────────────────────────────────────

function table(v: SharesView): string {
  const top = Math.max(...v.lines.map((l) => Math.abs(l.causes?.add ?? 0)));
  const added = (c: Causes | null, base: number) => (c ? `<span class="${t1(P.hide ? c.add / base : c.add)}">${P.hide ? pts(c.add / base) : moved(c.add)}</span>` : "—");
  const gain = (value: number | null, cost: number | null) => (value == null || cost == null ? `<td class="num muted">no cost</td><td class="num muted">—</td>` : `<td class="num ${t1(value / cost - 1)}">${P.hide ? HIDDEN : moved(value - cost)}</td><td class="num ${t1(value / cost - 1)}">${p1(value / cost - 1)}</td>`);
  const row = (l: MyShare) => `<tr class="click ${l.symbol === P.one ? "sel" : ""}" data-s="${esc(l.symbol)}" title="Click for what drove it; double-click for its chart">
    <td class="sym">${esc(bare(l.symbol))}</td><td class="name">${esc(l.name)}</td><td class="num">${P.hide ? HIDDEN : unitsText(l.units)}</td>
    <td class="num">${l.price == null ? `<span class="err" title="Yahoo has no price for ${esc(l.symbol)}: check its ticker under EDIT">no price</span>` : `${price(l.price)} <span class="muted">${esc(l.currency ?? "")}</span>`}</td>
    <td class="num ${t1(l.change)}">${p1(l.change)}</td><td class="num">${amount(l.value)}</td><td class="num">${l.value == null || !v.value ? "—" : `${((l.value / v.value) * 100).toFixed(1)}%`}</td>
    <td class="num">${bar(l.causes?.add ?? null, top)}${added(l.causes, v.total.before)}</td>${gain(l.value, l.cost)}</tr>`;
  const [now, cost] = v.costed;
  return `<table class="t"><thead><tr><th>SHARE</th><th>COMPANY</th><th class="num">UNITS</th><th class="num">PRICE</th><th class="num" title="Over the period, in the share's own currency">CHANGE</th><th class="num">VALUE NZ$</th><th class="num" title="Its part of these shares">WEIGHT</th><th class="num" title="${P.hide ? "Percentage points it added to your shares' change" : "What it added in NZ dollars"}, exchange rate included">${P.hide ? "ADDED (PTS)" : "ADDED NZ$"}</th><th class="num">SINCE BOUGHT</th><th class="num">%</th></tr></thead><tbody>
    ${v.lines.map(row).join("")}
    <tr class="mk-total"><td><b>All</b></td><td></td><td></td><td></td><td></td><td class="num"><b>${amount(v.value)}</b></td><td></td><td class="num"><b>${added(v.total.before ? v.total : null, v.total.before)}</b></td>${gain(cost ? now : null, cost || null)}</tr></tbody></table>`;
}

// ── Against the market ───────────────────────────────────────────────────

function drawTrack(el: HTMLElement, v: SharesView) {
  const box = el.querySelector<HTMLElement>(".mi-vs .body")!, lines: [string, [number, number][], string][] = [["NZX 50", v.track.nzx50, "z"], ["S&P 500", v.track.sp500, "s"], ["Your shares", v.track.mine, "m"]];
  if (v.period === "1D") { box.innerHTML = `<div class="empty">Pick a week or longer to see the line.<br>Today: your shares ${p1(v.total.before ? v.total.add / v.total.before : null, 2)}, S&amp;P 500 ${p1(v.sp500, 2)}, NZX 50 ${p1(v.nzx50, 2)}, in NZ dollars.</div>`; return; }
  if (v.track.mine.length < 2) { box.innerHTML = `<div class="empty">Not enough price history yet for this period.</div>`; return; }
  const w = Math.max(260, box.clientWidth), h = Math.max(140, box.clientHeight), top = 24, foot = 18, right = 52;
  const all = lines.flatMap((l) => l[1]), lo = Math.min(0, ...all.map((p) => p[1])), hi = Math.max(0, ...all.map((p) => p[1])), a = Math.min(...all.map((p) => p[0])), b = Math.max(...all.map((p) => p[0]));
  const x = (d: number) => 6 + ((d - a) / (b - a || 1)) * (w - right - 6), y = (c: number) => top + ((hi - c) / (hi - lo || 1)) * (h - top - foot);
  const date = (d: number) => day(new Date(d * 86_400_000).toISOString().slice(0, 10));
  const ticks = [hi, 0, lo].filter((t, i, q) => q.every((o, j) => j >= i || Math.abs(y(o) - y(t)) > 14));
  const last = (p: [number, number][]) => p[p.length - 1]?.[1] ?? null;
  box.innerHTML = `<div class="mi-key">${[...lines].reverse().map(([n, p, c]) => `<span><i class="${c}"></i>${esc(n)} <b>${p1(last(p))}</b></span>`).join("")}</div>
    <svg class="hl-svg mi-svg" width="${w}" height="${h}">${ticks.map((t) => `<line class="${t ? "g" : "g0"}" x1="6" x2="${w - right}" y1="${y(t)}" y2="${y(t)}"/><text class="ax" x="${w - right + 5}" y="${y(t) + 4}">${t ? p1(t) : "0%"}</text>`).join("")}
    ${lines.map(([, p, c]) => `<path class="${c}" d="${p.map(([d, r], i) => `${i ? "L" : "M"}${x(d).toFixed(1)} ${y(r).toFixed(1)}`).join("")}"/>`).join("")}
    <text class="ax" x="6" y="${h - 5}">${date(a)}</text><text class="ax" x="${w - right}" y="${h - 5}" text-anchor="end">${date(b)}</text><line class="mi-cur" y1="${top}" y2="${h - foot}" visibility="hidden"/></svg><div class="mi-tip" hidden></div>`;
  const svg = box.querySelector("svg")!, cur = box.querySelector(".mi-cur")!, tip = box.querySelector<HTMLElement>(".mi-tip")!, mine = v.track.mine;
  const at = (p: [number, number][], d: number) => { let r: number | null = null; for (const q of p) { if (q[0] > d) break; r = q[1]; } return r; };
  svg.onpointermove = (e) => {
    const d = a + ((e.clientX - svg.getBoundingClientRect().left - 6) / (w - right - 6)) * (b - a);
    const [near] = mine.reduce((m, q) => (Math.abs(q[0] - d) < Math.abs(m[0] - d) ? q : m));
    cur.setAttribute("x1", String(x(near)));
    cur.setAttribute("x2", String(x(near)));
    cur.setAttribute("visibility", "visible");
    tip.innerHTML = `<b>${date(near)}</b>${[...lines].reverse().map(([n, p]) => `<br>${esc(n)} ${p1(at(p, near))}`).join("")}`;
    tip.hidden = false;
    tip.style.left = `${x(near) > w / 2 ? x(near) - tip.offsetWidth - 8 : x(near) + 8}px`;
  };
  svg.onpointerleave = () => { tip.hidden = true; cur.setAttribute("visibility", "hidden"); };
}

// ── Mix ──────────────────────────────────────────────────────────────────

const MIX: [MixBy, string][] = [["sector", "SECTOR"], ["company", "COMPANY"], ["currency", "CURRENCY"], ["platform", "PLATFORM"]];

function mixBody(v: SharesView): string {
  const list = (P.all ? v.mix_all : v.mix)[P.mix], limit = P.mix === "company" ? v.limit_company : v.limit_group;
  const top = Math.max(limit * 1.15, ...list.map((s) => s.share));
  const row = (s: MixSlice) => `<tr title="${esc(s.name)}${P.hide ? "" : `: NZ$${whole(s.value)}`}"><td class="mi-name">${esc(s.name)}</td><td class="mi-bar"><i class="${s.over ? "over" : ""}" style="width:${((s.share / top) * 100).toFixed(1)}%"></i><u style="left:${((limit / top) * 100).toFixed(1)}%"></u></td><td class="num">${s.over ? `<span class="hl-tag hl-warn">OVER</span> ` : ""}${(s.share * 100).toFixed(1)}%</td></tr>`;
  return `${list.length ? `<table class="t mi-mix"><tbody>${list.map(row).join("")}</tbody></table>` : `<div class="empty">Nothing to show here.</div>`}
    <div class="mi-lim muted">The line is your limit for one ${P.mix}: <input type="number" min="1" max="100" value="${+(limit * 100).toFixed(1)}"/> %. ${P.all ? "Counts funds and cash at the value you pasted." : "These shares only, without funds and cash."}</div>`;
}

// ── Events ───────────────────────────────────────────────────────────────

function eventsBody(e: SharesEvents | null, period: string): string {
  if (!e) return `<div class="empty">Looking up results, dividends, ratings and insiders…</div>`;
  const only = (l: SharesEvents["past"]) => (P.one ? l.filter((x) => x.symbol === P.one) : l);
  const row = (x: SharesEvents["past"][number]) => `<tr class="click" data-s="${esc(x.symbol)}"><td class="muted">${day(x.date)}</td><td class="sym">${esc(bare(x.symbol))}</td><td>${KIND_CHIP(x.kind)}</td><td class="dg-wrap">${esc(x.text)}</td></tr>`;
  const part = (title: string, l: SharesEvents["past"]) => `<tr class="grp"><td colspan="4">${title}</td></tr>${l.length ? l.map(row).join("") : `<tr><td colspan="4" class="muted">Nothing on file</td></tr>`}`;
  return `<table class="t"><tbody>${part("COMING UP", only(e.next))}${part(PERIOD_WORDS[period].toUpperCase(), only(e.past))}</tbody></table>`;
}

// ── Page ─────────────────────────────────────────────────────────────────

let watcher: ResizeObserver | null = null;

export async function renderMine(el: HTMLElement, hooks: Hooks) {
  const again = () => renderMine(el, hooks);
  el.innerHTML = `<div class="cg-page mk-page mi-page">
    <div class="cg-bar"><span class="code">MINE</span><b>MY SHARES</b><span class="sep"></span>${pick("mi-p", MINE_PERIODS.map((p) => [p, p]), P.period)}<span class="sep"></span><button class="tool mi-hide ${P.hide ? "on" : ""}" title="Leave only percentages on screen">${P.hide ? "SHOW AMOUNTS" : "HIDE AMOUNTS"}</button><button class="tool mi-paste" title="Paste your holdings table again, after buying or selling">PASTE</button><button class="tool mi-edit" title="Look over and correct what was pasted">EDIT</button><span class="mk-sum"></span></div>
    <div class="mk-body"><div class="empty">Pricing your shares… The first time takes up to half a minute.</div></div>
    <div class="cg-foot muted">Assumes you held today's units for the whole period. Prices leave out dividends (the NZX 50 counts them). The market's part is the index's move times how closely each share followed it over the past year. Your holdings stay on this PC: only tickers are sent, to look up prices.</div></div>`;
  const on = (sel: string, fn: (b: HTMLButtonElement) => void) => el.querySelectorAll<HTMLButtonElement>(sel).forEach((b) => (b.onclick = () => { fn(b); remember(); }));
  let v: SharesView | null = null, ev: SharesEvents | null = null;
  on(".mi-p", (b) => { P.period = b.dataset.v!; again(); });
  on(".mi-hide", () => { P.hide = !P.hide; again(); });
  on(".mi-paste", () => dialog(null, hooks, again));
  on(".mi-edit", () => dialog(v?.rows.length ? v.rows : null, hooks, again));

  const page = el.querySelector(".mi-page")!;
  const draw = () => {
    // A slow answer can arrive after another period or page has been opened.
    if (!v || !page.isConnected) return;
    const body = el.querySelector<HTMLElement>(".mk-body")!;
    watcher?.disconnect();
    if (!v.saved_at) {
      body.innerHTML = `<section class="pane"><div class="body mi-start"><h3>See how your own shares are doing</h3><p>Copy your holdings table from your spreadsheet, headings included, and paste it here. It needs a ticker (its own column, or in brackets after the name, like <code>Example Co (EXC)</code>) and the number of units. A cost column adds your gain since you bought.</p><p>It is kept only in this PC's database.</p><button class="tool on">PASTE HOLDINGS</button></div></section>`;
      body.querySelector("button")!.onclick = () => dialog(null, hooks, again);
      return;
    }
    if (P.one && !v.lines.some((l) => l.symbol === P.one)) P.one = "";
    const tools = `<span class="mi-one" hidden><button class="mi-why" title="Its results, news and biggest days">WHY</button> <button class="mi-back">ALL SHARES</button></span><span class="mi-all">${pick("mi-by", [["cause", "CAUSE"], ["share", "SHARE"], ["sector", "SECTOR"]], P.by)}</span>`;
    const sub = (cls: string, html: string) => `<div class="${cls}">${html}</div>`;
    body.innerHTML = `${sub("mi-head pane", head(v))}
      ${sub("mi-top", pane("+-", "WHAT DROVE IT", tools, "", "mi-drive") + pane("HO", "HOLDINGS", `pasted ${ago(v.saved_at)}; click one for what drove it`, v.lines.length ? table(v) : `<div class="empty">No shares with a ticker and units were found in the table. Press EDIT to add them.</div>`, "mi-hold"))}
      ${sub("mi-low", pane("VS", "AGAINST THE MARKET", "in NZ dollars", "", "mi-vs") + pane("MX", "MIX", `${pick("mi-m", MIX, P.mix)} <span class="sep"></span> ${pick("mi-w", [["0", "SHARES"], ["1", "EVERYTHING"]], P.all ? "1" : "0")}`, mixBody(v)) + pane("EV", "WHAT HAPPENED, WHAT'S NEXT", "", eventsBody(ev, v.period)))}`;
    const sum = v.left_out.length ? `<span class="muted">left out of the period, no price: ${v.left_out.map((s) => esc(bare(s))).join(", ")}</span>` : "";
    el.querySelector(".mk-sum")!.innerHTML = `${v.note ? `<span class="err">⚠ ${esc(v.note.slice(0, 120))}</span> ` : ""}${sum}`;
    on(".mi-by", (b) => { P.by = b.dataset.v as By; draw(); });
    on(".mi-m", (b) => { P.mix = b.dataset.v as MixBy; draw(); });
    on(".mi-w", (b) => { P.all = b.dataset.v === "1"; draw(); });
    on(".mi-back", () => { P.one = ""; draw(); });
    on(".mi-why", () => hooks.openWhy(P.one, P.period));
    body.querySelectorAll<HTMLElement>("tr[data-s]").forEach((r) => {
      r.onclick = (e) => { if (e.detail < 2) { const at = body.querySelector(".mi-hold .body")!.scrollTop; P.one = P.one === r.dataset.s ? "" : r.dataset.s!; draw(); body.querySelector(".mi-hold .body")!.scrollTop = at; } else { P.one = ""; hooks.openSymbol(r.dataset.s!); } };
    });
    const lim = body.querySelector<HTMLInputElement>(".mi-lim input")!;
    lim.onchange = async () => {
      const n = Number(lim.value);
      if (!(n > 0 && n <= 100)) return hooks.setStatus("A limit is between 1 and 100 percent.");
      await api.setSetting(P.mix === "company" ? "limit_company" : "limit_group", String(n));
      again();
    };
    const size = () => { if (v && el.querySelector(".mi-drive")) { drawDrivers(el, v, draw); drawTrack(el, v); } };
    watcher = new ResizeObserver(size);
    body.querySelectorAll(".mi-drive .body, .mi-vs .body").forEach((b) => watcher!.observe(b));
    size();
  };
  let busy = false;
  keep(el, ".mi-page", async () => {
    const got = await api.myShares(P.period);
    return () => {
      // Leave the page alone while a limit is being typed.
      if (v && document.activeElement?.closest(".mi-lim")) return;
      v = got;
      draw();
      hooks.setStatus(v.saved_at ? `${v.lines.length} shares priced${v.prices_at ? ` ${ago(v.prices_at)}` : ""}.` : "No holdings pasted yet.");
      if (!v.saved_at || busy) return;
      busy = true;
      api.mySharesEvents(P.period).then((e) => { ev = e; if (!document.activeElement?.closest(".mi-lim")) draw(); }).catch((e) => hooks.setStatus(String(e))).finally(() => (busy = false));
    };
  }, hooks);
}

// ── Pasting ──────────────────────────────────────────────────────────────

/** Paste a table, look over what was read from it, then save. With `rows`, starts at the second step. */
function dialog(rows: HoldingRow[] | null, hooks: Hooks, again: () => void) {
  document.querySelector(".modal")?.remove();
  const m = document.createElement("div");
  m.className = "modal mi-dialog";
  document.body.appendChild(m);
  const close = () => m.remove();
  const frame = (title: string, body: string, foot: string) => {
    m.innerHTML = `<div><header><b>${title}</b></header><div class="mi-in">${body}</div><div class="foot">${foot}</div></div>`;
    m.querySelector<HTMLElement>("[data-x]")!.onclick = close;
  };
  const paste = () => {
    frame("Paste your holdings", `<p>In your spreadsheet, select the whole holdings tab (Ctrl+A), copy it, and paste it below. Include the row of headings.</p><textarea spellcheck="false" placeholder="Platform    Holding    Value    Units    Cost …"></textarea><p class="err" hidden></p>`, `<button class="tool" data-x>Cancel</button><button class="tool on" data-ok>Read it</button>`);
    const ta = m.querySelector("textarea")!, err = m.querySelector<HTMLElement>(".err")!;
    ta.focus();
    const go = async () => {
      try {
        const got = await api.readHoldings(ta.value);
        check(got.rows, got.skipped);
      } catch (e) { err.hidden = false; err.textContent = String(e); }
    };
    m.querySelector<HTMLElement>("[data-ok]")!.onclick = go;
    ta.addEventListener("paste", () => setTimeout(go));
  };
  const check = (list: HoldingRow[], skipped: number) => {
    const shares = list.filter((r) => r.ticker || r.units != null), rest = list.filter((r) => !shares.includes(r));
    const num = (n: number | null) => (n == null ? "" : String(+n.toFixed(6)));
    const costs = shares.filter((r) => r.cost == null).length;
    frame("Is this right?", `<p>${shares.length} share${shares.length === 1 ? "" : "s"} to price live. Tickers are Yahoo's: NZ shares end in .NZ, Australian ones in .AX, US ones have no ending. Clear a ticker to leave a share at the value you pasted.${costs ? ` ${costs} ha${costs === 1 ? "s" : "ve"} no cost, so ${costs === 1 ? "its" : "their"} gain since you bought can't be shown.` : ""}</p>
      <table class="t"><thead><tr><th>HOLDING</th><th>PLATFORM</th><th>TICKER</th><th class="num">UNITS</th><th class="num">COST NZ$</th></tr></thead><tbody>${shares.map((r, i) => `<tr data-i="${i}"><td class="dg-wrap">${esc(r.name)}</td><td class="muted">${esc(r.platform)}</td><td><input data-k="ticker" spellcheck="false" value="${esc(r.ticker)}"/></td><td class="num"><input data-k="units" inputmode="decimal" value="${num(r.units)}"/></td><td class="num"><input data-k="cost" inputmode="decimal" value="${num(r.cost)}"/></td></tr>`).join("")}</tbody></table>
      <p class="muted">${rest.length} other line${rest.length === 1 ? "" : "s"} (funds, cash) kept at the value pasted, for the mix.${skipped ? ` ${skipped} without a value or units skipped.` : ""}</p><p class="err" hidden></p>`,
      `<button class="tool" data-del>Delete all holdings</button><span class="grow"></span><button class="tool" data-again>Paste again</button><button class="tool" data-x>Cancel</button><button class="tool on" data-ok>Save</button>`);
    const err = m.querySelector<HTMLElement>(".err")!;
    const fail = (t: string) => { err.hidden = false; err.textContent = t; err.scrollIntoView(); };
    m.querySelector<HTMLElement>("[data-again]")!.onclick = paste;
    m.querySelector<HTMLElement>("[data-del]")!.onclick = async () => {
      if (!confirm("Delete your holdings from MarketMonitor? Your spreadsheet isn't touched.")) return;
      await api.saveHoldings([]);
      P.one = "";
      close();
      again();
    };
    m.querySelector<HTMLElement>("[data-ok]")!.onclick = async () => {
      const out: HoldingRow[] = [];
      for (const [i, r] of shares.entries()) {
        const get = (k: string) => m.querySelector<HTMLInputElement>(`tr[data-i="${i}"] [data-k="${k}"]`)!.value.replace(/[$,\s]/g, "");
        const units = get("units") ? Number(get("units")) : null, cost = get("cost") ? Number(get("cost")) : null;
        if ((units != null && !(units > 0)) || (cost != null && !(cost > 0))) return fail(`Check the units and cost of ${r.name}.`);
        out.push({ ...r, ticker: get("ticker").toUpperCase(), units, cost });
      }
      try { await api.saveHoldings([...out, ...rest]); } catch (e) { return fail(String(e)); }
      close();
      hooks.setStatus("Holdings saved on this PC.");
      again();
    };
  };
  if (rows) check(rows, 0);
  else paste();
}

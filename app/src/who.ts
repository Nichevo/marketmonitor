// Who's buying (page WHO): what pension funds, hedge funds, banks and small traders hold in US
// futures on the big markets, from the regulator's reports twice a week. Each group's bet is set
// beside its own past three years, and never read as a signal.

import { api } from "./api";
import { HIGH, LOW, dayName, drawBand, followedTable, middle, placeWords, track } from "./bandkit";
import { ago, esc, price } from "./fmt";
import type { Bet, FuturesFull, FuturesRow, Points, PositionsView } from "./types";

type Hooks = { openSymbol: (s: string) => void; setStatus: (m: string) => void };

const F = { code: localStorage.getItem("mm.who.code") ?? "13874+", group: Number(localStorage.getItem("mm.who.group") ?? 0), all: localStorage.getItem("mm.who.all") === "1" };
const save = () => { localStorage.setItem("mm.who.code", F.code); localStorage.setItem("mm.who.group", String(F.group)); localStorage.setItem("mm.who.all", F.all ? "1" : "0"); };

/** Who is in each group, by the name the engine gives it. */
const ABOUT: Record<string, string> = {
  "Pension and other big funds": "Pension funds, insurers, endowments and big investment funds. Most of what they own is not in futures, so this is how they are leaning, not all they hold.",
  "Hedge funds": "Hedge funds and traders who follow trends. A big short here is often half of another trade: they own the shares or bonds themselves and sell the future against them.",
  "Banks and dealers": "They mostly take the other side of what their customers want, so this is close to a mirror of everyone else.",
  "Other big traders": "Big traders who fit none of the other groups, such as companies' own treasuries.",
  "Small traders": "Everyone too small to have to report. It is the nearest thing here to ordinary people, though small firms are in it too.",
  "Producers and users": "Companies that produce it or use it, protecting themselves against the price. They tend to sell more as it rises.",
};
const HEADS: Record<string, string> = { "Pension and other big funds": "BIG FUNDS", "Hedge funds": "HEDGE FUNDS", "Banks and dealers": "BANKS", "Other big traders": "OTHER BIG", "Small traders": "SMALL TRADERS", "Producers and users": "PRODUCERS, USERS" };
const PAST = "the past three years' weeks";

const points = (x: number) => `${Math.abs(x) < 0.05 ? "" : x > 0 ? "+" : "−"}${Math.abs(x).toFixed(1)}`;
const net = (x: number) => `${points(x)}%`;
const where = (b: Bet) => (b.place == null ? "Not enough past to compare with yet" : `${points(b.net)}% of the contracts usually open: ${placeWords(b.place, PAST)}${b.month == null ? "" : `. ${points(b.month)} points in four weeks`}`);

function table(v: PositionsView): string {
  let out = "", kind = "", group = "";
  for (const r of v.rows) {
    if (r.kind !== kind) {
      out += `${out ? "</tbody>" : ""}<thead><tr><th>${r.kind === "commodity" ? "THINGS" : "MARKET"}</th>${r.groups.map((g) => `<th title="${esc(ABOUT[g] ?? "")}">${HEADS[g] ?? esc(g.toUpperCase())}</th>`).join("")}</tr></thead><tbody>`;
      kind = r.kind;
      group = "";
    }
    if (r.group !== group && r.kind === "financial") out += `<tr class="wb-grp"><td colspan="6">${esc(r.group.toUpperCase())}</td></tr>`;
    group = r.group;
    out += `<tr data-c="${esc(r.code)}"><td class="name">${esc(r.name)}</td>${r.bets.map((b, i) => `<td class="wb-cell ${b.place != null && b.place >= HIGH ? "hi" : b.place != null && b.place <= LOW ? "lo" : ""}" data-g="${i}" tabindex="0" title="${esc(`${r.groups[i]}, ${r.name}. ${where(b)}`)}"><span class="wb-net">${net(b.net)}</span>${track(b.place, "")}</td>`).join("")}</tr>`;
  }
  return `<table class="t wb-table">${out}</tbody></table>`;
}

/** The bets that are furthest out now, in a line at the top. */
function unusual(v: PositionsView): string {
  const all = v.rows.flatMap((r) => r.bets.map((b, i) => ({ r, b, i }))).filter((x) => x.b.place != null && (x.b.place >= HIGH || x.b.place <= LOW) && !/^(Banks|Other)/.test(x.r.groups[x.i]));
  if (!v.rows.length) return "";
  if (!all.length) return "Nobody is far from their usual place now.";
  all.sort((a, b) => Math.abs(b.b.place! - 0.5) - Math.abs(a.b.place! - 0.5));
  return `Far from their usual place: ${all.slice(0, 4).map(({ r, b, i }) => `<button class="wb-jump" data-c="${esc(r.code)}" data-g="${i}">${esc(r.groups[i] === "Pension and other big funds" ? "big funds" : r.groups[i].toLowerCase())} in ${esc(r.name)} <b class="${b.place! >= HIGH ? "pb-hi" : "pb-lo"}">${b.place! >= HIGH ? "▲" : "▼"}</b></button>`).join(" ")}${all.length > 4 ? ` <span class="muted">and ${all.length - 4} more</span>` : ""}`;
}

function words(f: FuturesFull, g: number): string {
  const b = f.bets[g], who = f.groups[g], name = who === "Pension and other big funds" ? "Pension and other big funds" : who;
  const side = Math.abs(b.net) < 0.5 ? "about as many bets on a rise as on a fall" : b.net > 0 ? "more bets on a rise than on a fall" : "more bets on a fall than on a rise";
  const out = [`On ${dayName(f.day)} ${esc(name.toLowerCase())} held ${side}: <b>${net(b.net)}</b> of the contracts usually open.`];
  if (b.place != null) out.push(`That is ${placeWords(b.place, PAST)}${b.place >= HIGH ? `, so <b class="pb-hi">unusually high</b> for them.` : b.place <= LOW ? `, so <b class="pb-lo">unusually low</b> for them.` : ", so nothing unusual for them."}`);
  if (b.month != null && Math.abs(b.month) >= 0.5) out.push(`It ${b.month > 0 ? "rose" : "fell"} ${Math.abs(b.month).toFixed(1)} points in four weeks.`);
  return `<p>${out.join(" ")}</p><p class="muted">${ABOUT[who] ?? ""}</p>`;
}

function verdict(f: FuturesFull, g: number): string {
  const t = f.tested[g];
  if (!t.usual || (!t.high && !t.low)) return "";
  const gap = Math.max(...[t.high, t.low].map((a) => (a ? Math.abs(a.quarter - t.usual!.quarter) : 0)));
  const few = Math.min(...[t.high, t.low].flatMap((a) => (a ? [a.times] : [])));
  return `<p class="muted">${gap < 0.015 ? "In the past it made hardly any difference to what came next." : `The averages differ, but they rest on as few as ${few} separate times: far too few to trade on.`}</p>`;
}

let redraw: (() => void) | null = null;
/** New reports have come. */
export const refreshWho = () => redraw?.();
let seq = 0;

/** The market to open the page on, and whose bets: "WHO GOLD", "WHO GOLD SMALL". */
let asked = "";
export const whoOn = (typed: string) => { asked = typed.trim().toUpperCase(); };

function answer(rows: FuturesRow[]) {
  const words = asked.split(/\s+/).filter(Boolean), said = ["BIG", "HEDGE", "BANKS", "SMALL"].find((w) => words.length > 1 && w === words[words.length - 1]);
  const name = (said ? words.slice(0, -1) : words).join(" ");
  asked = "";
  const r = name && (rows.find((x) => x.name.toUpperCase() === name) ?? rows.find((x) => ` ${x.name.toUpperCase()}`.includes(` ${name}`)));
  if (!r) return;
  F.code = r.code;
  const g = said ? r.groups.findIndex((x) => (HEADS[x] ?? "").startsWith(said)) : -1;
  if (g >= 0) F.group = g;
}

export async function renderWho(el: HTMLElement, hooks: Hooks) {
  el.innerHTML = `<div class="cg-page wb-page"><div class="cg-bar"><span class="code">WB</span><b>WHO'S BUYING</b><span class="wb-far"></span></div>
    <div class="wb-cols"><section class="pane wb-list"><div class="body"><div class="empty">Loading…</div></div></section>
      <section class="pane wb-one"><header><span class="code">BT</span><span class="title wb-title"></span><span class="sp"></span><button class="wb-span" data-a="0">3 YEARS</button><button class="wb-span" data-a="1">ALL</button><button class="wb-chart">CHART</button></header>
        <div class="wb-tabs"></div><div class="wb-h muted wb-h1"></div><div class="wb-bet"></div><div class="wb-h muted">ITS PRICE</div><div class="wb-price"></div><div class="hl-read wb-read"></div><div class="wb-next"></div></section></div>
    <div class="cg-foot muted"></div></div>`;
  const q = <T extends HTMLElement>(s: string) => el.querySelector<T>(s)!;
  const body = q(".wb-list .body"), bet = q(".wb-bet"), cost = q(".wb-price");
  let full: FuturesFull | null = null;

  const draw = () => {
    if (!full || !bet.isConnected) return;
    const f = full, from = F.all ? 0 : Math.max(0, f.trail.length - 157);
    const own: Points = f.trail.slice(from).map(([d, v]) => [d, v[F.group]]), past: Points = f.trail.slice(-157).map(([d, v]) => [d, v[F.group]]);
    const paid = f.trail.slice(from).flatMap(([d], i) => (f.prices[from + i] == null ? [] : [[d, f.prices[from + i]!] as [number, number]]));
    drawBand(bet, own, { show: (n) => net(n), tick: (n) => (n ? `${n > 0 ? "+" : "−"}${Math.abs(n)}%` : "0"), band: middle(past), zero: true, name: `${f.groups[F.group]} in ${f.name}` });
    if (paid.length > 1) drawBand(cost, paid, { show: (n) => price(n), name: `Price of ${f.name}` });
    else cost.innerHTML = `<div class="empty">Its prices are still coming.</div>`;
  };
  new ResizeObserver(draw).observe(bet);

  const one = async () => {
    const mine = ++seq;
    save();
    body.querySelectorAll<HTMLElement>(".wb-cell").forEach((c) => c.classList.toggle("sel", c.parentElement!.dataset.c === F.code && Number(c.dataset.g) === F.group));
    el.querySelectorAll<HTMLButtonElement>(".wb-span").forEach((b) => b.classList.toggle("on", (b.dataset.a === "1") === F.all));
    if (full?.code !== F.code) {
      const got = await api.marketPositions(F.code).catch((e) => { if (mine === seq) q(".wb-read").textContent = String(e); return null; });
      if (mine !== seq || !bet.isConnected || !got) return;
      full = got;
    }
    const f = full, g = F.group;
    q(".wb-title").textContent = f.name.toUpperCase();
    q(".wb-chart").onclick = () => hooks.openSymbol(f.symbol);
    q(".wb-tabs").innerHTML = f.groups.map((n, i) => `<button class="tool ${i === g ? "on" : ""}" data-g="${i}" title="${esc(n)}">${HEADS[n] ?? esc(n)}</button>`).join("");
    q(".wb-tabs").querySelectorAll<HTMLButtonElement>("button").forEach((b) => (b.onclick = () => { F.group = Number(b.dataset.g); one(); }));
    q(".wb-h1").textContent = "BETS ON A RISE LESS BETS ON A FALL, % OF ALL CONTRACTS · SHADED: WHERE THEY MOSTLY WERE FOR THREE YEARS";
    // The words first: the graphs take the room they leave.
    q(".wb-read").innerHTML = words(f, g);
    q(".wb-next").innerHTML = followedTable(f.tested[g], { high: "After they were unusually high", low: "After they were unusually low" }, f.name) + (verdict(f, g) && `<div class="hl-read">${verdict(f, g)}</div>`);
    draw();
  };
  const pick = (code: string, g: number) => { F.code = code; F.group = g; one(); };

  const fill = async () => {
    const v = await api.positions();
    if (!body.isConnected) return;
    if (!v.rows.length) {
      body.innerHTML = `<div class="empty">${v.note ? `The regulator's reports couldn't be read: ${esc(v.note)}. They will be tried again within the hour.` : "The regulator's reports are on their way. The first time takes a minute or two after the app opens."}</div>`;
      el.querySelector<HTMLElement>(".wb-one")!.hidden = true;
      return;
    }
    el.querySelector<HTMLElement>(".wb-one")!.hidden = false;
    answer(v.rows);
    if (!v.rows.some((r) => r.code === F.code)) F.code = v.rows[0].code;
    body.innerHTML = table(v);
    q(".wb-far").innerHTML = unusual(v);
    el.querySelectorAll<HTMLElement>(".wb-cell").forEach((c) => {
      c.onclick = () => pick(c.parentElement!.dataset.c!, Number(c.dataset.g));
      c.onkeydown = (e) => { if (e.key === "Enter" || e.key === " ") { e.preventDefault(); c.click(); } };
    });
    el.querySelectorAll<HTMLElement>("tr[data-c] td.name").forEach((c) => (c.onclick = () => pick(c.parentElement!.dataset.c!, F.group)));
    el.querySelectorAll<HTMLElement>(".wb-jump").forEach((b) => (b.onclick = () => pick(b.dataset.c!, Number(b.dataset.g))));
    const day = Math.max(...v.rows.map((r: FuturesRow) => r.day)), next = new Date(v.next * 1000).toLocaleString("en-NZ", { weekday: "long", hour: "numeric", minute: "2-digit" });
    q(".cg-foot").textContent = `Positions on ${dayName(day)}, from the CFTC, the US futures regulator. It counts Mondays and Wednesdays and publishes two days later: next about ${next} your time.${v.read ? ` Looked for new ones ${ago(v.read)}.` : ""}${v.note ? ` The last try failed: ${v.note}.` : ""} The dot shows where a group's bet is in its own past three years; blue and amber are the highest and lowest tenth. Nobody publishes this for single shares or for New Zealand. Not a sign to buy or sell.`;
    hooks.setStatus(`${v.rows.length} markets, positions on ${dayName(day, false)}.`);
    full = null;
    one();
  };
  el.querySelectorAll<HTMLButtonElement>(".wb-span").forEach((b) => (b.onclick = () => { F.all = b.dataset.a === "1"; one(); }));
  redraw = () => { if (body.isConnected) fill().catch(() => undefined); };
  await fill();
}

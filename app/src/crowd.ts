// What everyone else is doing and fearing (page CROWD): who is buying, borrowing, paying to be
// safe and betting on falls, each measure beside its own past. They are never added up to one
// score, and none of them says what to do.

import { api } from "./api";
import { HIGH, LOW, dayName, drawBand, followedTable, middle, placeWords } from "./bandkit";
import { esc } from "./fmt";
import type { CrowdView, Gauge } from "./types";

type Hooks = { setStatus: (m: string) => void; open: (command: string) => void };

/** `worry`: a high figure means people are worried, so it is drawn the other way round. `at`:
 *  what it measures; `what`: how to read it; `page`: where there is more. */
interface Measure { key: string; name: string; at: string; what: string; show: (n: number) => string; worry?: boolean; step: string; page?: [string, string]; zero?: boolean }

const n1 = (x: number) => `${x < 0 ? "−" : ""}${Math.abs(x).toFixed(1)}`;
const signed = (x: number) => `${x > 0 ? "+" : ""}${n1(x)}%`;

const GROUPS: { title: string; items: Measure[] }[] = [
  { title: "WHO IS BUYING SHARES", items: [
    { key: "big", name: "Pension and other big funds", at: "Bets on a rise less bets on a fall in S&P 500 futures, % of all", what: "How far pension funds, insurers and big investment funds lean towards US shares in futures. They are slow to change their minds.", show: signed, step: "weeks", page: ["WHO", "every market"], zero: true },
    { key: "hedge", name: "Hedge funds", at: "The same, for hedge funds", what: "Hedge funds are nearly always short here, because many own shares and sell the future against them. So look at the change, not at the minus sign.", show: signed, step: "weeks", page: ["WHO", "every market"], zero: true },
    { key: "small", name: "Small traders", at: "The same, for those too small to report", what: "The nearest thing to ordinary people in these figures. It stands in for the well-known survey of small investors' mood (AAII), which may not be copied by programs.", show: signed, step: "weeks", page: ["WHO", "every market"], zero: true },
    { key: "flows", name: "Money into share funds", at: "Shares US funds bought less those they sold in a year, % of what they held", what: "Funds buy shares when people put money in, and sell them when people take it out. Big inflows often come after a good run. It comes out late: once a quarter, ten weeks after it ends.", show: signed, step: "quarters", zero: true },
    { key: "cash", name: "Money into cash funds", at: "What people in the US keep in money market funds, change in three months", what: "Cash funds are where people wait when shares look risky. They also fill up when interest rates are high, so a high figure isn't always worry. By week, but published once a month.", show: signed, worry: true, step: "weeks", zero: true },
    { key: "margin", name: "Borrowed to buy shares", at: "What people owe their brokers in the US, change in a year", what: "Money borrowed against shares. It grows when people feel sure of themselves, and has to be paid back in a hurry when prices fall. Also once a quarter, ten weeks late.", show: signed, step: "quarters", zero: true },
  ] },
  { title: "WHAT THEY PAY TO BE SAFE", items: [
    { key: "vix", name: "Expected swings (VIX)", at: "How much option prices expect the S&P 500 to swing in a month, as a yearly figure", what: "It jumps when prices fall. Very low means nobody expects trouble; very high has more often come near the end of a fall than at its start.", show: n1, worry: true, step: "weeks" },
    { key: "term", name: "Worry about right now", at: "Expected swings over one month, divided by over three", what: "Usually under 1, as more can happen in three months. Over 1 means people fear the next few weeks more than what comes after.", show: (x) => x.toFixed(2), worry: true, step: "weeks" },
    { key: "skew", name: "Cover against a crash (SKEW)", at: "How dear options are that only pay after a very big fall", what: "High means people pay a lot for protection against a crash. It has often been high in quiet, rising markets too, so it is a poor warning.", show: (x) => x.toFixed(0), worry: true, step: "weeks" },
    { key: "puts", name: "Puts for each call", at: "Options that pay when the S&P 500 falls, for each one that pays when it rises, traded in a day (SPY)", what: "More puts than usual means more people are insuring themselves or betting on a fall. The app counts this itself after each US trading day, because no free source has the past, so it needs some months before it can compare.", show: (x) => x.toFixed(2), worry: true, step: "days", page: ["MOVE", "one share"] },
  ] },
  { title: "HOW LENDERS FEEL", items: [
    { key: "credit", name: "Extra interest companies pay", at: "What companies with a middling credit rating pay over the US government", what: "Lenders ask for more when they fear not being paid back. They are often quicker to worry than shareholders.", show: (x) => `${x.toFixed(2)}%`, worry: true, step: "weeks" },
    { key: "junk", name: "Risky companies' bonds", at: "Against US government bonds, over three months (HYG and IEF)", what: "When the bonds of companies deep in debt fall behind the government's, lenders are getting nervous. This stands in for the extra interest companies pay, which needs a FRED key.", show: signed, step: "weeks", zero: true },
  ] },
  { title: "WHO IS BETTING ON FALLS", items: [
    { key: "short_us", name: "US shares sold short", at: "Average of the 500 biggest US companies, % of their shares", what: "Short sellers borrow shares and sell them, hoping to buy them back for less. New figures come every two weeks, and the app keeps its own past of them, so it needs some months before it can compare.", show: (x) => `${x.toFixed(2)}%`, worry: true, step: "reports", page: ["SHORT", "share by share"] },
    { key: "short_au", name: "Australian shares sold short", at: "Average of the 200 most shorted shares on the ASX, % of their shares", what: "The same for Australia, from its regulator, for every trading day.", show: (x) => `${x.toFixed(2)}%`, worry: true, step: "weeks", page: ["SHORT", "share by share"] },
  ] },
];
const ALL = GROUPS.flatMap((g) => g.items);

/** Where a figure is between worried (0) and eager (1), in its own past. */
const mood = (m: Measure, g: Gauge) => (g.place == null ? null : m.worry ? 1 - g.place : g.place);
const word = (x: number | null) => (x == null ? "" : x >= HIGH ? "EAGER" : x <= LOW ? "WORRIED" : "");
const pastOf = (g: Gauge, step: string) => { const y = g.span / 365.25; return `the past ${y >= 1.8 ? `${Math.round(y)} years'` : y >= 0.9 ? "year's" : `${Math.max(1, Math.round(y * 12))} months'`} ${step}`; };
const WHY: Record<string, string> = { key: "needs a free FRED key: see Settings (SET)", soon: "on its way" };

const F = { key: localStorage.getItem("mm.crowd.key") ?? "vix" };

function row(m: Measure, v: CrowdView): string {
  const g = v.gauges.find((x) => x.key === m.key), gone = v.missing.find((x) => x[0] === m.key);
  if (!g) return gone ? `<tr class="cw-none"><td class="cw-name">${esc(m.name)}<small>${esc(m.at)}</small></td><td colspan="3" class="muted">${esc(WHY[gone[1]] ?? `the last try failed: ${gone[1]}`)}</td></tr>` : "";
  const x = mood(m, g), w = word(x), up = g.before == null ? 0 : g.value - g.before;
  const month = g.before == null ? "—" : m.show(g.before) === m.show(g.value) ? "same" : m.show(g.before);
  return `<tr class="click" data-k="${m.key}" tabindex="0"><td class="cw-name">${esc(m.name)}<small>${esc(m.at)}</small></td><td class="num"><b>${esc(m.show(g.value))}</b></td><td class="num muted" title="About a month before">${esc(month)}${up && month !== "same" ? ` <span>${up > 0 ? "↗" : "↘"}</span>` : ""}</td>
    <td class="cw-where">${x == null ? `<span class="muted">${g.trail.length < 2 ? "first figure" : `${g.trail.length} figures so far`}, too few to compare</span>` : `<span class="cw-track" title="${esc(placeWords(g.place!, pastOf(g, m.step)))}"><i class="${x >= HIGH ? "hi" : x <= LOW ? "lo" : ""}" style="left:${(x * 100).toFixed(1)}%"></i></span><b class="cw-word ${x >= HIGH ? "pb-hi" : x <= LOW ? "pb-lo" : ""}">${w}</b>`}</td></tr>`;
}

/** A measure's name inside a sentence. */
const inside = (name: string) => { const n = name.replace(/ \(.*/, ""); return /^(US|Australian)\b/.test(n) ? n : n[0].toLowerCase() + n.slice(1); };

/** What it adds up to in a sentence, without adding it up. */
function short(v: CrowdView): string {
  const x = ALL.flatMap((m) => { const g = v.gauges.find((q) => q.key === m.key), at = g ? mood(m, g) : null; return at == null ? [] : [{ m, at }]; });
  if (!x.length) return "The figures are on their way.";
  const eager = x.filter((q) => q.at >= HIGH), worried = x.filter((q) => q.at <= LOW), names = (l: typeof x) => l.map((q) => `<button class="cw-jump" data-k="${q.m.key}">${esc(inside(q.m.name))}</button>`).join(", ");
  if (!eager.length && !worried.length) return `None of the ${x.length} measures is far from its usual place.`;
  const calm = x.length - eager.length - worried.length;
  return [eager.length ? `<b class="pb-hi">${eager.length} unusually eager</b>: ${names(eager)}.` : "", worried.length ? `<b class="pb-lo">${worried.length} unusually worried</b>: ${names(worried)}.` : "", `${calm === 0 ? "None" : calm} of ${x.length} in between.`].filter(Boolean).join(" ");
}

function reading(m: Measure, g: Gauge): string {
  const x = mood(m, g), past = pastOf(g, m.step);
  const now = g.place == null ? `It is too early to say whether that is unusual: ${g.trail.length === 1 ? "this is the first figure" : `there are ${g.trail.length} figures so far`}.`
    : `That is ${placeWords(g.place, past)}${x! >= HIGH ? `: <b class="pb-hi">unusually eager</b>.` : x! <= LOW ? `: <b class="pb-lo">unusually worried</b>.` : ", so nothing unusual."}`;
  return `<p><b>${esc(m.show(g.value))}</b> on ${dayName(g.day)}. ${now}</p><p>${esc(m.what)}</p>`;
}

function verdict(g: Gauge): string {
  const t = g.tested;
  if (!t.usual || (!t.high && !t.low)) return "";
  const gaps = [t.high, t.low].flatMap((a) => (a ? [a.quarter - t.usual!.quarter] : []));
  const few = Math.min(...[t.high, t.low].flatMap((a) => (a ? [a.times] : [])));
  const rose = [t.high, t.low, t.usual].every((a) => !a || a.rose > 0.5);
  return `<div class="hl-read muted">${Math.max(...gaps.map(Math.abs)) < 0.015 ? "In the past it made little difference to what shares did next." : `The averages differ, but rest on as few as ${few} separate times.${rose ? " Shares rose after most of them, as they do after most weeks." : ""}`}</div>`;
}

let redraw: (() => void) | null = null;
/** New figures have come. */
export const refreshCrowd = () => redraw?.();

/** The measure to open the page on: "CROWD VIX". */
export function crowdOn(typed: string) {
  const m = ALL.find((x) => x.key.toUpperCase() === typed.trim().toUpperCase());
  if (m) F.key = m.key;
}

export async function renderCrowd(el: HTMLElement, hooks: Hooks) {
  el.innerHTML = `<div class="cg-page cw-page"><div class="cg-bar"><span class="code">CW</span><b>THE CROWD</b><span class="cw-short"></span></div>
    <div class="cw-cols"><section class="pane cw-list"><div class="body"><div class="empty">Loading…</div></div></section>
      <section class="pane cw-one"><header><span class="code">MS</span><span class="title cw-title"></span><span class="sp"></span><button class="cw-more" hidden></button></header>
        <div class="cw-h muted"></div><div class="cw-graph"></div><div class="hl-read cw-read"></div><div class="cw-next"></div><div class="cw-from muted"></div></section></div>
    <div class="cg-foot muted">Each dot shows where a measure is in its own past, from worried on the left to eager on the right. The last tenth at either end counts as unusual. A crowd at one end can stay there for months: this shows the mood, it is not a sign to buy or sell.</div></div>`;
  const q = <T extends HTMLElement>(s: string) => el.querySelector<T>(s)!;
  const body = q(".cw-list .body"), graph = q(".cw-graph"), pane = q(".cw-one");
  let v: CrowdView | null = null;
  let draw = () => {};
  new ResizeObserver(() => draw()).observe(graph);

  const one = (key: string) => {
    const m = ALL.find((x) => x.key === key), g = v?.gauges.find((x) => x.key === key);
    if (!m || !g) return;
    F.key = key;
    localStorage.setItem("mm.crowd.key", key);
    body.querySelectorAll<HTMLElement>("tr[data-k]").forEach((r) => r.classList.toggle("sel", r.dataset.k === key));
    q(".cw-title").textContent = m.name.toUpperCase();
    const more = q<HTMLButtonElement>(".cw-more");
    more.hidden = !m.page;
    if (m.page) { more.textContent = `${m.page[1].toUpperCase()} (${m.page[0]})`; more.onclick = () => hooks.open(m.page![0]); }
    q(".cw-h").textContent = `${m.at.toUpperCase()}${g.trail.length > 10 ? " · SHADED: WHERE IT MOSTLY WAS" : ""}`;
    q(".cw-read").innerHTML = reading(m, g);
    q(".cw-next").innerHTML = followedTable(g.tested, { high: `After it was unusually ${m.worry ? "high (worried)" : "high (eager)"}`, low: `After it was unusually ${m.worry ? "low (eager)" : "low (worried)"}` }, "S&P 500") + verdict(g);
    q(".cw-from").textContent = `From ${g.source}.`;
    draw = () => { if (graph.isConnected) drawBand(graph, g.trail, { show: m.show, band: middle(g.trail), zero: m.zero, name: m.name }); };
    draw();
  };

  const fill = async () => {
    v = await api.crowd();
    if (!body.isConnected) return;
    body.innerHTML = `<table class="t cw-table"><thead><tr><th>MEASURE</th><th class="num">NOW</th><th class="num" title="About a month before">MONTH AGO</th><th class="cw-where"><span class="cw-ends"><span>◂ WORRIED</span><span>EAGER ▸</span></span></th></tr></thead>
      ${GROUPS.map((g) => { const rows = g.items.map((m) => row(m, v!)).join(""); return rows ? `<tbody><tr class="cw-grp"><td colspan="4">${g.title}</td></tr>${rows}</tbody>` : ""; }).join("")}</table>`;
    q(".cw-short").innerHTML = short(v);
    el.querySelectorAll<HTMLElement>("[data-k]").forEach((r) => {
      r.onclick = () => one(r.dataset.k!);
      if (r.tagName === "TR") r.onkeydown = (e) => { if (e.key === "Enter" || e.key === " ") { e.preventDefault(); one(r.dataset.k!); } };
    });
    pane.hidden = !v.gauges.length;
    one(v.gauges.some((g) => g.key === F.key) ? F.key : v.gauges[0]?.key ?? "");
    hooks.setStatus(v.gauges.length ? `${v.gauges.length} measures of what other people are doing.` : "");
  };
  redraw = () => { if (body.isConnected) fill().catch(() => undefined); };
  await fill();
}

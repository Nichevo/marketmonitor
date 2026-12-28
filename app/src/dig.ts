// One share looked into, on five tabs (the fifth, DAYS, is in days.ts). WHY: what was behind its move. PEERS: beside its closest
// rivals. INS: what insiders and analysts did. MOVE: how far option prices say it could go.
// And ALERT: price levels to be told about, what else to be told about, and past alerts.

import { api } from "./api";
import { ago, dateStr, esc, pct, price, resolveSymbol, tone } from "./fmt";
import { PERIODS, PERIOD_WORDS, bar, bare, keep, money, p1, pts, share, t1 } from "./markets";
import type { AlertPrefs, AlertsView, Fixed, MoveView, PeersView, PeopleView, PeerRow, Reason, WhyView } from "./types";

export type DigPage = "why" | "peers" | "people" | "move" | "days" | "alerts";
export type DigHooks = { openSymbol: (s: string) => void; setStatus: (m: string) => void; show: (page: DigPage) => void; openCompany: (s: string) => void; openCalendar: () => void; fixed: Fixed[] };

/** The share and period the pages are on, kept between visits. */
export const D = { symbol: localStorage.getItem("mm.dig.symbol") ?? "", period: localStorage.getItem("mm.dig.period") ?? "1D" };
export function digSymbol(s: string) {
  D.symbol = s;
  localStorage.setItem("mm.dig.symbol", s);
}

const TABS: [DigPage, string, string][] = [
  ["why", "WHY DID IT MOVE", "The market's part, its sector's and its own, with what happened (WHY)"],
  ["peers", "PEERS", "Beside its closest rivals, private ones included (PEERS)"],
  ["people", "INSIDERS + ANALYSTS", "Directors' and officers' trades, and analysts' changes (INS)"],
  ["move", "EXPECTED MOVE", "How far option prices say it could go, and on its results (MOVE)"],
  ["days", "YEAR BY DAY", "Every day of its last years as a coloured square, and how each month usually goes (DAYS)"],
];

export const day = (iso: string) => new Date(iso + "T00:00:00Z").toLocaleDateString("en-NZ", { timeZone: "UTC", day: "numeric", month: "short", year: "2-digit" });
const size = (x: number, d = 1) => `${Math.abs(x * 100).toFixed(d)}%`;
/** An index, currency or coin rather than a company: only DAYS works for those. */
export const MARKET = /[\^=]|-USD$|\.NYB$/;
export const shell = (page: DigPage, extra: string, body: string, foot: string) => `<div class="cg-page mk-page dg-page dg-${page}">
  <div class="cg-bar"><input class="dg-sym" spellcheck="false" title="Type a share and press Enter" value="${esc(D.symbol)}"/><span class="mk-tabs">${TABS.filter(([k]) => k === "days" || !MARKET.test(D.symbol)).map(([k, n, help]) => `<button class="tool dg-tab ${k === page ? "on" : ""}" data-t="${k}" title="${help}">${n}</button>`).join("")}</span><span class="sep"></span><button class="tool dg-chart">CHART</button>${MARKET.test(D.symbol) ? "" : `<button class="tool dg-co">COMPANY</button>`}${extra}<span class="mk-sum"></span></div>
  <div class="mk-body mk-half"><div class="empty">${body}</div></div><div class="cg-foot muted">${foot}</div></div>`;

export function bind(el: HTMLElement, hooks: DigHooks, again: () => void) {
  el.querySelectorAll<HTMLButtonElement>(".dg-tab").forEach((b) => (b.onclick = () => hooks.show(b.dataset.t as DigPage)));
  el.querySelector<HTMLButtonElement>(".dg-chart")!.onclick = () => hooks.openSymbol(D.symbol);
  const co = el.querySelector<HTMLButtonElement>(".dg-co");
  if (co) co.onclick = () => hooks.openCompany(D.symbol);
  const input = el.querySelector<HTMLInputElement>(".dg-sym")!;
  input.onkeydown = (e) => { if (e.key === "Enter" && input.value.trim()) { digSymbol(resolveSymbol(input.value.trim(), hooks.fixed)); again(); } };
}
export const pane = (code: string, title: string, note: string, body: string, cls = "mk-grow", key = code) => `<section class="pane ${cls}"><header><span class="code">${code}</span><span class="title">${title}</span><span class="sp"></span><span class="muted">${note}</span></header><div class="body" data-keep="${key}">${body}</div></section>`;
const opens = (el: HTMLElement, hooks: DigHooks) => el.querySelectorAll<HTMLElement>("tr[data-s]").forEach((r) => (r.onclick = () => hooks.openSymbol(r.dataset.s!)));

// ── Why ──────────────────────────────────────────────────────────────────

const KIND: Record<string, [string, string]> = {
  results: ["RESULTS", "#1e3a8a"], rating: ["ANALYST", "#6d28d9"], announced: ["ANNOUNCED", "#0f766e"], dividend: ["DIVIDEND", "#6b7280"], split: ["SPLIT", "#6b7280"], company: ["COMPANY", "#0f766e"],
  report: ["REPORT", "#6b7280"], insider: ["INSIDER", "#b45309"], economy: ["ECONOMY", "#0f766e"],
};
export const KIND_CHIP = (k: string) => `<span class="hl-tag" style="background:${KIND[k]?.[1] ?? "#6b7280"}">${KIND[k]?.[0] ?? esc(k.toUpperCase())}</span>`;

/** The short answer: whose move it was. */
function whose(v: WhyView): [string, string] {
  const p = v.parts;
  if (!p) return ["", ""];
  if (v.times != null && v.times < 0.5) return ["An ordinary move", "hl-mid"];
  const parts: [string, number][] = [["Mostly the market", p.market], [`Mostly its sector`, p.sector ?? 0], ["Mostly its own", p.own]];
  const pull = parts.filter(([, x]) => Math.sign(x) === Math.sign(p.total)).sort((a, b) => Math.abs(b[1]) - Math.abs(a[1]));
  const all = pull.reduce((a, [, x]) => a + Math.abs(x), 0);
  if (!pull.length || Math.abs(pull[0][1]) < all * 0.6) return ["A mix", "hl-mid"];
  return [pull[0][0], pull[0][0] === "Mostly its own" ? "hl-warn" : "hl-mid"];
}

function whyRead(v: WhyView): string {
  const p = v.parts;
  if (!p) return "There is no price change for this period.";
  const out = [`${esc(v.name)} is ${p.total >= 0 ? "up" : "down"} <b class="${t1(p.total)}">${size(p.total)}</b> ${PERIOD_WORDS[v.period]}.`];
  if (v.beta == null) out.push(`It has too short a price history to know how closely it follows the ${esc(v.market)}, so it is taken to move one for one.`);
  else out.push(v.beta < 0.15 ? `It has hardly followed the ${esc(v.market)} over the past year, so almost none of a move is put down to the market.` : `It usually moves about ${v.beta.toFixed(1)}% for each 1% in the ${esc(v.market)}, which is ${v.index_change! >= 0 ? "up" : "down"} ${size(v.index_change!)}.`);
  if (v.times != null) out.push(v.times < 0.5 ? "The whole move is well within what is ordinary for it." : v.times < 1.5 ? "That is about an ordinary move for it." : `That is ${v.times.toFixed(1)} times an ordinary move for it.`);
  if (v.volume_x != null && (v.volume_x >= 1.5 || v.volume_x <= 0.6)) out.push(`Trading was ${v.volume_x.toFixed(1)} times the usual.`);
  if (!v.reasons.length && Math.abs(v.times ?? 0) >= 1.5) out.push("Nothing on file explains it: look at the news, or at the wider market.");
  return out.join(" ");
}

function split(v: WhyView): string {
  const p = v.parts;
  if (!p) return "";
  const rows: [string, number | null, string][] = [
    [`The market`, p.market, v.beta == null ? `${esc(v.market)} ${p1(v.index_change)}` : `${esc(v.market)} ${p1(v.index_change)} × ${v.beta.toFixed(2)}`],
    ["Its sector", p.sector, p.sector == null ? "too few companies to say" : `the ${v.sector_count} other ${esc(v.sector ?? "")} companies ${p1(v.sector_change)}, against the market`],
    ["The company itself", p.own, "what is left over"],
  ];
  const top = Math.max(...rows.map((r) => Math.abs(r[1] ?? 0)), Math.abs(p.total));
  return `<table class="t dg-split"><tbody>${rows.map(([n, x, how]) => `<tr><td>${n}</td><td class="num">${bar(x, top)}<span class="${t1(x)}">${pts(x)}</span></td><td class="muted">${how}</td></tr>`).join("")}
    <tr class="mk-total"><td><b>The move</b></td><td class="num">${bar(p.total, top)}<b class="${t1(p.total)}">${pts(p.total)}</b></td><td class="muted">percentage points</td></tr></tbody></table>`;
}

const reasonRow = (r: Reason) => `<tr><td class="muted">${day(r.date)}</td><td>${KIND_CHIP(r.kind)}</td><td class="dg-wrap">${esc(r.text)}</td></tr>`;

export async function renderWhy(el: HTMLElement, hooks: DigHooks) {
  const again = () => renderWhy(el, hooks);
  el.innerHTML = shell("why", `<span class="sep"></span>${PERIODS.slice(0, 7).map((p) => `<button class="tool dg-p ${p === D.period ? "on" : ""}" data-p="${p}">${p}</button>`).join("")}`, "Taking the move apart…",
    "The market's part is the index's move times how strongly this share followed it over the past year. The sector's part is how the rest of its sector did against the market. An ordinary move leaves out its biggest days. Things that happened near a move are not proof that they caused it. Dates are New Zealand dates.");
  bind(el, hooks, again);
  el.querySelectorAll<HTMLButtonElement>(".dg-p").forEach((b) => (b.onclick = () => { D.period = b.dataset.p!; localStorage.setItem("mm.dig.period", D.period); again(); }));
  keep(el, ".dg-why", async () => {
    const v = await api.why(D.symbol, D.period);
    return () => {
      const [w, cls] = whose(v);
      el.querySelector(".mk-sum")!.innerHTML = `<b>${esc(v.name)}</b> ${price(v.price)} <b class="${t1(v.parts?.total)}">${p1(v.parts?.total, 2)}</b> ${w ? `<span class="hl-tag ${cls}">${w}</span>` : ""}${v.note ? ` <span class="err">⚠ ${esc(v.note.slice(0, 90))}</span>` : ""}`;
      const body = el.querySelector<HTMLElement>(".mk-body")!;
      const nothing = v.period === "1D" ? "No results, rating change, dividend or big economic release found." : "No results, rating change, dividend or company filing found in this period.";
      body.innerHTML = `<div class="mk-col">
        ${pane("WY", "WHOSE MOVE WAS IT", PERIOD_WORDS[v.period], `<div class="hl-read">${whyRead(v)}</div>${split(v)}`, "mk-fit")}
        ${pane("EV", "WHAT HAPPENED", `since ${day(v.from)}`, v.reasons.length ? `<table class="t"><tbody>${v.reasons.map(reasonRow).join("")}</tbody></table>` : `<div class="empty">${nothing}</div>`)}
        ${pane("NW", "NEWS", "most important first; click to open", v.stories.length ? `<table class="t"><tbody>${v.stories.map((s, i) => `<tr class="click" data-n="${i}"><td class="muted">${ago(s.at)}</td><td class="dg-wrap">${s.market_moving ? "<b>" : ""}${esc(s.title)}${s.market_moving ? "</b>" : ""} <span class="muted">${s.articles} article${s.articles === 1 ? "" : "s"}</span></td></tr>`).join("")}</tbody></table>` : `<div class="empty">${v.news_note ? `No news: ${esc(v.news_note)}` : "No stories in Newsdesk for this period."}</div>`)}</div>
        ${pane("BG", "ITS BIGGEST DAYS OF THE PAST YEAR", "beyond what the market explains", v.big.length ? `<table class="t"><thead><tr><th>DATE</th><th class="num">CHANGE</th><th class="num" title="The market's own change that day">MARKET</th><th class="num" title="The part the market doesn't explain">ITS OWN</th><th class="num" title="Its own part against an ordinary day">× USUAL</th><th>AROUND THEN</th></tr></thead><tbody>
          ${v.big.map((b) => `<tr><td>${dateStr(b.day * 86400)}</td><td class="num ${t1(b.change)}">${p1(b.change)}</td><td class="num ${t1(b.market)}">${p1(b.market)}</td><td class="num ${t1(b.own)}">${p1(b.own)}</td><td class="num">${b.times.toFixed(1)}</td><td class="dg-wrap">${b.reasons.length ? b.reasons.map((r) => `<div>${KIND_CHIP(r.kind)} ${esc(r.text)}</div>`).join("") : `<span class="muted">nothing on file</span>`}</td></tr>`).join("")}</tbody></table>` : `<div class="empty">No day stood out, or there is too little price history.</div>`)}`;
      body.querySelectorAll<HTMLElement>("tr[data-n]").forEach((r) => (r.onclick = () => { const s = v.stories[Number(r.dataset.n)]; if (s.link) api.openStory(s.link).catch((e) => hooks.setStatus(String(e))); }));
      hooks.setStatus(`${v.name}: ${w || "no price change"} ${PERIOD_WORDS[v.period]}.`);
    };
  }, hooks);
}

// ── Peers ────────────────────────────────────────────────────────────────

const middle = (x: (number | null)[]) => { const a = x.filter((n): n is number => n != null).sort((p, q) => p - q); return a.length ? (a[Math.floor((a.length - 1) / 2)] + a[Math.ceil((a.length - 1) / 2)]) / 2 : null; };
interface PCol { head: string; help: string; get: (p: PeerRow) => number | null; show: (x: number | null) => string; color?: boolean }
const ch = (i: number) => (p: PeerRow) => p.f.changes[i];
const n1 = (x: number | null) => (x == null ? "—" : x.toFixed(1));
const PCOLS: PCol[] = [
  { head: "VALUE US$", help: "What the company is worth, in US dollars", get: (p) => p.f.value_usd, show: (x) => money(x, "USD") },
  { head: "1M", help: "Change over a month", get: ch(2), show: (x) => p1(x), color: true },
  { head: "1Y", help: "Change over a year", get: ch(6), show: (x) => p1(x), color: true },
  { head: "5Y", help: "Change over five years", get: ch(8), show: (x) => p1(x, 0), color: true },
  { head: "P/E", help: "Price against profit over the last 12 months", get: (p) => p.f.pe, show: n1 },
  { head: "FWD P/E", help: "Price against the profit analysts expect in the next financial year", get: (p) => p.f.forward_pe, show: n1 },
  { head: "SALES GROWTH", help: "Latest quarter's sales against a year before", get: (p) => p.revenue_growth, show: (x) => p1(x), color: true },
  { head: "MARGIN", help: "Profit left from each dollar of sales", get: (p) => p.margin, show: (x) => p1(x) },
  { head: "ROE", help: "Profit against shareholders' money in the company", get: (p) => p.return_on_equity, show: (x) => p1(x, 0) },
  { head: "YIELD", help: "Dividends over a year against the price", get: (p) => p.f.dividend_yield, show: (x) => (x ? share(x) : "—") },
  { head: "TO TARGET", help: "From the price to the analysts' average target", get: (p) => p.to_target, show: (x) => p1(x, 0), color: true },
];

function peersRead(v: PeersView): string {
  const out: string[] = [];
  const say = (get: (p: PeerRow) => number | null, words: (more: number, of: number) => string) => {
    const mine = get(v.base), rest = v.peers.map(get).filter((x): x is number => x != null);
    if (mine != null && rest.length >= 3) out.push(words(rest.filter((x) => mine > x).length, rest.length));
  };
  say((p) => p.f.forward_pe, (m, n) => `On expected earnings it is dearer than ${m} of ${n}`);
  say((p) => p.revenue_growth, (m, n) => `its sales are growing faster than ${m} of ${n}`);
  say((p) => p.margin, (m, n) => `it keeps more profit from its sales than ${m} of ${n}`);
  say((p) => p.f.changes[6], (m, n) => `and its share price beat ${m} of ${n} over a year`);
  return out.length ? `${out.join(", ")}.` : "Too few figures to compare.";
}

export async function renderPeers(el: HTMLElement, hooks: DigHooks) {
  el.innerHTML = shell("peers", "", "Finding its closest rivals…", "Peers are companies in the same industry nearest in size, from the sixteen markets on the Markets page; when an industry has too few, the sector is used. Private companies are matched on their line of business and sector, and their prices are Yahoo's estimates.");
  bind(el, hooks, () => renderPeers(el, hooks));
  keep(el, ".dg-peers", async () => {
    const v = await api.peers(D.symbol);
    return () => {
      const b = v.base.f, rows = [v.base, ...v.peers];
      el.querySelector(".mk-sum")!.innerHTML = `<b>${esc(b.name)}</b> <span class="muted">${esc(v.shared)}</span>`;
      const cells = (p: PeerRow) => PCOLS.map((c) => `<td class="num ${c.color ? t1(c.get(p)) : ""}">${c.show(c.get(p))}</td>`).join("");
      const body = el.querySelector<HTMLElement>(".mk-body")!;
      body.className = "mk-body dg-stack";
      body.innerHTML = `${pane("PR", `CLOSEST IN ${esc(v.shared.toUpperCase())}`, "click for a chart; right-click for more", `<div class="hl-read">${peersRead(v)}</div>
          <table class="t mk-members"><thead><tr><th>SYM</th><th>COMPANY</th><th>MARKET</th>${PCOLS.map((c) => `<th class="num" title="${esc(c.help)}">${c.head}</th>`).join("")}<th>ANALYSTS</th></tr></thead><tbody>
          ${rows.map((p, i) => `<tr class="click ${i ? "" : "sel"}" data-s="${esc(p.f.symbol)}"><td><b>${esc(p.f.symbol)}</b></td><td class="name">${esc(p.f.name)}</td><td class="name">${esc(p.f.markets.map((m) => m.replace(/ \(.*\)/, "")).join(", ") || "—")}</td>${cells(p)}<td class="name">${esc(p.f.rating_text ?? "—")}</td></tr>`).join("")}
          <tr class="mk-total"><td></td><td><b>Middle of the peers</b></td><td></td>${PCOLS.map((c) => `<td class="num"><b>${c.show(middle(v.peers.map(c.get)))}</b></td>`).join("")}<td></td></tr></tbody></table>${v.waiting.length ? `<div class="hl-read muted">Still downloading: ${v.waiting.map(esc).join(", ")}. More peers may appear.</div>` : ""}`)}
        ${pane("PV", "PRIVATE COMPANIES IN THE SAME LINE", "estimated prices", v.private.length ? `<table class="t"><thead><tr><th>COMPANY</th><th>WHAT IT DOES</th><th class="num">VALUED AT</th><th class="num">RAISED</th><th class="num">LAST ROUND</th></tr></thead><tbody>${v.private.map((p) => `<tr><td><b>${esc(p.name)}</b></td><td class="dg-wrap">${esc(p.business)}</td><td class="num">${money(p.valuation, "USD")}</td><td class="num">${money(p.raised_total, "USD")}</td><td class="num">${p.round_date ? `${esc(p.round_class ?? "")} ${dateStr(p.round_date)}` : "—"}</td></tr>`).join("")}</tbody></table>` : `<div class="empty">None on file in this line of business. The list has about a hundred private companies, mostly in the US.</div>`)}`;
      opens(body, hooks);
      hooks.setStatus(`${b.name}: ${v.peers.length} listed peers and ${v.private.length} private.`);
    };
  }, hooks);
}

// ── Insiders and analysts ────────────────────────────────────────────────

const DID: Record<string, [string, string]> = { buy: ["bought", "up"], sell: ["sold", "down"], gift: ["gave away", "muted"], award: ["was awarded", "muted"], option: ["used options", "muted"], other: ["other", "muted"] };
const ACT: Record<string, [string, string]> = { up: ["RAISED", "up"], down: ["CUT", "down"], new: ["STARTED", ""], same: ["KEPT", "muted"] };
const target = (r: { target: number | null; target_before: number | null }) => (r.target == null ? "—" : `${r.target_before != null && r.target_before !== r.target ? `<span class="muted">${price(r.target_before)} →</span> ` : ""}<span class="${r.target_before == null ? "" : tone(r.target - r.target_before)}">${price(r.target)}</span>`);

function viewsBars(v: PeopleView): string {
  const s = v.people.views;
  if (!s.length) return `<div class="empty">No analysts' counts for this share.</div>`;
  const C: [keyof typeof s[0], string, string][] = [["strong_buy", "strong buy", "#0a7a3d"], ["buy", "buy", "#6bab84"], ["hold", "hold", "#b9bdb4"], ["sell", "sell", "#dc8a5f"], ["strong_sell", "strong sell", "#c2410c"]];
  return `<table class="t"><tbody>${s.map((m) => {
    const n = C.reduce((a, [k]) => a + m[k], 0) || 1;
    return `<tr><td class="muted">${m.months_ago ? `${m.months_ago} month${m.months_ago === 1 ? "" : "s"} ago` : "now"}</td><td style="width:70%"><span class="dg-views">${C.map(([k, w, c]) => (m[k] ? `<i style="width:${(m[k] / n) * 100}%;background:${c}" title="${m[k]} ${w}">${m[k]}</i>` : "")).join("")}</span></td></tr>`;
  }).join("")}</tbody></table><div class="hl-read muted">${C.map(([, w, c]) => `<span style="color:${c}">■</span> ${w}`).join(" &nbsp; ")}</div>`;
}

function peopleRead(v: PeopleView): string {
  const [bn, bv] = v.bought, [sn, sv] = v.sold, out: string[] = [];
  if (!v.people.trades.length) out.push("Yahoo has no insider trades for this share: it covers US shares well and most others hardly at all.");
  else if (!bn && !sn) out.push("Insiders neither bought nor sold on the market in the last six months.");
  else out.push(`Over six months insiders ${bn ? `<b class="up">bought ${money(bv)}</b> in ${bn} trade${bn === 1 ? "" : "s"}` : "bought nothing"} and ${sn ? `<b class="down">sold ${money(sv)}</b> in ${sn}` : "sold nothing"}. Selling is common, as many are paid in shares; buying with their own money says more.`);
  const since = Date.now() / 1000 - 90 * 86400, r = v.people.ratings.filter((x) => x.at >= since);
  if (v.people.ratings.length) out.push(`In three months analysts raised it ${r.filter((x) => x.action === "up").length} times and cut it ${r.filter((x) => x.action === "down").length}.`);
  return out.join(" ");
}

export async function renderPeople(el: HTMLElement, hooks: DigHooks) {
  el.innerHTML = shell("people", "", "Reading insiders' trades and analysts' changes…", "Insiders are directors, officers and large holders, from their own filings. Bought and sold count only trades on the market, not awards or options. From Yahoo, read once a day for watched companies.");
  bind(el, hooks, () => renderPeople(el, hooks));
  keep(el, ".dg-people", async () => {
    const v = await api.people(D.symbol);
    return () => {
      const cur = v.currency, p = v.people;
      el.querySelector(".mk-sum")!.innerHTML = `<b>${esc(v.name)}</b> ${price(v.price)}${v.note ? ` <span class="err">⚠ ${esc(v.note.slice(0, 90))}</span>` : ""}${v.fetched_at ? ` <span class="muted">read ${ago(v.fetched_at)}</span>` : ""}`;
      const body = el.querySelector<HTMLElement>(".mk-body")!;
      body.innerHTML = `<div class="mk-col">
        ${pane("RD", "IN SHORT", "", `<div class="hl-read">${peopleRead(v)}</div>`, "mk-fit")}
        ${pane("IN", "INSIDER TRADES", "newest first", p.trades.length ? `<table class="t"><thead><tr><th>DATE</th><th>WHO</th><th>ROLE</th><th>DID</th><th class="num">SHARES</th><th class="num">WORTH</th></tr></thead><tbody>${p.trades.slice(0, 80).map((t) => `<tr class="${t.kind === "buy" ? "dg-buy" : ""}"><td class="muted">${dateStr(t.at)}</td><td class="name">${esc(t.who)}</td><td class="name muted">${esc(t.role)}</td><td class="${DID[t.kind]?.[1] ?? ""}">${DID[t.kind]?.[0] ?? esc(t.kind)}</td><td class="num">${t.shares == null ? "—" : Math.round(t.shares).toLocaleString("en-NZ")}</td><td class="num">${worth(t.value, cur)}</td></tr>`).join("")}</tbody></table>` : `<div class="empty">No insider trades on file for this share.</div>`)}
        ${pane("WL", "ACROSS YOUR WATCHLISTS", `${v.read} of ${v.watched} companies read`, v.feed.length ? `<table class="t"><tbody>${v.feed.map((f) => `<tr class="click" data-g="${esc(f.symbol)}" data-s="${esc(f.symbol)}" title="${esc(f.name)}"><td class="muted">${dateStr(f.at)}</td><td><b>${esc(bare(f.symbol))}</b></td><td class="dg-wrap">${f.trade ? `${esc(f.trade.who)} <span class="muted">${esc(f.trade.role.toLowerCase())}</span> <span class="${DID[f.trade.kind]?.[1] ?? ""}">${DID[f.trade.kind]?.[0] ?? ""}</span> ${worth(f.trade.value, cur, true)}` : f.rating ? `${esc(f.rating.firm)} <span class="${ACT[f.rating.action]?.[1] ?? ""}">${(ACT[f.rating.action]?.[0] ?? "").toLowerCase()}</span> to ${esc(f.rating.to)}, target ${target(f.rating)}` : ""}</td></tr>`).join("")}</tbody></table>` : `<div class="empty">Nothing yet. Watched companies are read in the background, 25 at a time.</div>`)}</div>
        <div class="mk-col">
        ${pane("AN", "WHAT ANALYSTS SAY", "how many say what", viewsBars(v), "mk-fit")}
        ${pane("RT", "RATING CHANGES", "newest first", p.ratings.length ? `<table class="t"><thead><tr><th>DATE</th><th>FIRM</th><th></th><th>RATING</th><th class="num">TARGET</th></tr></thead><tbody>${p.ratings.slice(0, 120).map((r) => `<tr><td class="muted">${dateStr(r.at)}</td><td class="name">${esc(r.firm)}</td><td class="${ACT[r.action]?.[1] ?? ""}">${ACT[r.action]?.[0] ?? ""}</td><td>${r.from && r.from !== r.to ? `<span class="muted">${esc(r.from)} →</span> ` : ""}${esc(r.to)}</td><td class="num">${target(r)}</td></tr>`).join("")}</tbody></table>` : `<div class="empty">No rating changes on file. Yahoo lists them for US shares.</div>`)}</div>`;
      body.querySelectorAll<HTMLElement>("tr[data-g]").forEach((r) => (r.onclick = () => { digSymbol(r.dataset.g!); renderPeople(el, hooks); }));
      hooks.setStatus(`${v.name}: ${p.trades.length} insider trades and ${p.ratings.length} rating changes on file.`);
    };
  }, hooks);
}
/** A trade's value; small ones in thousands. In the watchlist list currencies differ, so no sign. */
function worth(x: number | null, cur: string | null, plain = false): string {
  if (!x) return "—";
  return x < 1e6 ? `${plain ? "" : "$"}${Math.round(x / 1000)}k` : money(x, plain ? null : cur);
}

// ── Expected move ────────────────────────────────────────────────────────

/** The range option prices allow for, widening with time. */
function cone(box: HTMLElement, v: MoveView) {
  const w = Math.max(320, box.clientWidth), h = Math.max(180, box.clientHeight), L = 54, R = 74, T = 14, B = 22, P = v.price!;
  const pt = [{ days: 0, size: 0 }, ...v.points];
  const far = pt[pt.length - 1].days || 1, top = Math.max(...pt.map((p) => p.size)) * 1.1 || 0.1;
  const x = (d: number) => L + Math.sqrt(Math.max(0, d) / far) * (w - L - R), y = (f: number) => T + (1 - (f + top) / (2 * top)) * (h - T - B);
  const up = pt.map((p) => `${x(p.days).toFixed(1)},${y(p.size).toFixed(1)}`), dn = pt.map((p) => `${x(p.days).toFixed(1)},${y(-p.size).toFixed(1)}`).reverse();
  const last = pt[pt.length - 1], r = v.results_at ? (v.results_at - Date.now() / 1000) / 86400 : null;
  let lx = -99;
  box.innerHTML = `<svg width="${w}" height="${h}" class="hl-svg"><polygon points="${[...up, ...dn].join(" ")}" fill="#1e3a8a" fill-opacity="0.12" stroke="#1e3a8a" stroke-opacity="0.5"/>
    <line x1="${L}" x2="${w - R}" y1="${y(0)}" y2="${y(0)}" stroke="#9aa1aa" stroke-dasharray="3 3"/>
    ${[-1, -0.5, 0, 0.5, 1].map((f) => `<text x="${L - 5}" y="${y((f * top) / 1.1) + 4}" text-anchor="end" class="ax">${price(P * (1 + (f * top) / 1.1))}</text>`).join("")}
    ${r != null && r > 0 && r < far ? `<line x1="${x(r)}" x2="${x(r)}" y1="${T}" y2="${h - B}" stroke="#b45309" stroke-dasharray="4 3"/><text x="${x(r) + 4}" y="${T + 9}" fill="#b45309" font-weight="600">results</text>` : ""}
    ${v.points.map((p) => { const px = x(p.days), show = px - lx > 52; if (show) lx = px; return `<circle cx="${px}" cy="${y(p.size)}" r="2.5" fill="#1e3a8a"/><circle cx="${px}" cy="${y(-p.size)}" r="2.5" fill="#1e3a8a"/>${show ? `<text x="${px}" y="${h - 6}" text-anchor="middle" class="ax">${new Date(p.expiry * 1000).toLocaleDateString("en-NZ", { timeZone: "UTC", day: "numeric", month: "short" })}</text>` : ""}`; }).join("")}
    <text x="${w - R + 6}" y="${y(last.size) + 4}" class="up" font-weight="600">+${size(last.size, 0)}</text><text x="${w - R + 6}" y="${y(-last.size) + 4}" class="down" font-weight="600">−${size(last.size, 0)}</text></svg>`;
}

function moveRead(v: MoveView): string {
  const out: string[] = [];
  const month = v.points.find((p) => p.days >= 20) ?? v.points[v.points.length - 1];
  if (month && v.price) out.push(`Option prices allow for about <b>${size(month.size)}</b> either way by ${dateStr(month.expiry)}: roughly ${price(v.price * (1 - month.size))} to ${price(v.price * (1 + month.size))}.`);
  if (v.results_at) out.push(`Next results: ${dateStr(v.results_at)}.`);
  if (v.results_move != null) {
    out.push(`They put about <b>${size(v.results_move)}</b> on the results themselves.`);
    if (v.past_average != null) {
      const x = v.results_move / v.past_average;
      out.push(`The ${v.past.length} past results on file moved it ${size(v.past_average)} on average, so options look ${x > 1.25 ? "dear: a bigger move than usual is expected" : x < 0.8 ? "calm: a smaller move than usual is expected" : "about in line with the past"}.`);
    }
  } else if (v.past_average != null) out.push(`The ${v.past.length} past results on file moved it ${size(v.past_average)} on average.`);
  if (v.usual_day != null) out.push(`An ordinary day for it is ${size(v.usual_day)}.`);
  if (v.note) out.push(esc(v.note));
  return out.join(" ");
}

/** Which way the bets lean: puts against calls, and what each side costs. */
function leanRead(v: MoveView): string {
  const g = v.guard, two = (x: number) => x.toFixed(2);
  if (v.puts_open == null && v.puts_traded == null && !g) return "";
  const bets = [v.puts_open != null ? `<b>${two(v.puts_open)}</b> puts are open for each call` : "", v.puts_traded != null ? `<b>${two(v.puts_traded)}</b> were traded for each call in the last trading day` : ""].filter(Boolean).join(", and ");
  const lean = v.puts_open == null ? "" : v.puts_open >= 1.2 ? " That leans to insurance against a fall, or bets on one." : v.puts_open <= 0.6 ? " That leans to bets on a rise." : " The open ones don't lean either way.";
  const day = !v.puts_open || !v.puts_traded ? "" : v.puts_traded >= v.puts_open * 1.6 ? " Many more puts than usual changed hands that day, though that can be one big order." : v.puts_traded <= v.puts_open * 0.5 ? " Many more calls than usual changed hands that day, though that can be one big order." : "";
  const cost = !g ? "" : ` By ${dateStr(Date.now() / 1000 + g.days * 86400)}, cover that pays below ${price(g.below)} costs <b>${size(g.put, 2)}</b> of the share's price, and the same bet on a rise above ${price(g.above)} costs <b>${size(g.call, 2)}</b>.${g.put > g.call * 1.25 ? " A fall is feared more than a rise is hoped for, which is usual for big companies." : g.call > g.put * 1.25 ? " People pay more for a rise than for cover against a fall, which is unusual: they are eager." : " The two cost about the same."}`;
  return `${bets ? `${bets}.${lean}${day}` : ""}${cost}`;
}

export async function renderMove(el: HTMLElement, hooks: DigHooks) {
  el.innerHTML = shell("move", "", "Reading option prices…", "The expected move is what a call plus a put at today's price cost together, against the share price. It says how far, never which way, and moves end up inside it a bit more than half the time. The part for results is worked out from the expiries just before and just after them. Option prices are Yahoo's, kept 20 minutes, and thin outside US trading hours. Not advice.");
  bind(el, hooks, () => renderMove(el, hooks));
  keep(el, ".dg-move", async () => {
    const v = await api.expectedMoves(D.symbol);
    return () => {
      el.querySelector(".mk-sum")!.innerHTML = `<b>${esc(v.name)}</b> ${price(v.price)}${v.fetched_at ? ` <span class="muted">options read ${ago(v.fetched_at)}</span>` : ""}`;
      const body = el.querySelector<HTMLElement>(".mk-body")!;
      const top = Math.max(...v.past.map((p) => Math.abs(p.change)), v.results_move ?? 0, 0.01);
      body.innerHTML = `<div class="mk-col">
        ${pane("RD", "IN SHORT", "", `<div class="hl-read">${moveRead(v)}</div>`, "mk-fit")}
        ${leanRead(v) ? pane("PC", "WHICH WAY THE BETS LEAN", "puts pay when it falls, calls when it rises", `<div class="hl-read">${leanRead(v)}</div>`, "mk-fit") : ""}
        <section class="pane mk-grow2"><header><span class="code">XM</span><span class="title">WHERE OPTIONS SAY IT COULD BE</span><span class="sp"></span><span class="muted">by expiry date</span></header>${v.points.length && v.price ? `<div class="hl-chart dg-cone"></div>` : `<div class="empty">No option prices for this share.</div>`}</section>
        ${v.points.length ? pane("EX", "BY EXPIRY", "", `<table class="t"><thead><tr><th>EXPIRY</th><th class="num">DAYS</th><th class="num">EITHER WAY</th><th class="num">LOW</th><th class="num">HIGH</th></tr></thead><tbody>${v.points.map((p) => `<tr><td>${dateStr(p.expiry)}</td><td class="num">${Math.max(0, Math.round(p.days))}</td><td class="num">${size(p.size)}</td><td class="num">${price(v.price! * (1 - p.size))}</td><td class="num">${price(v.price! * (1 + p.size))}</td></tr>`).join("")}</tbody></table>`) : ""}</div>
        ${pane("PS", "WHAT PAST RESULTS DID", "from the close before to the close after", v.past.length ? `<table class="t"><thead><tr><th>DATE</th><th>THE MOVE</th><th>RESULTS</th></tr></thead><tbody>${v.past.map((p) => `<tr><td>${day(p.date)}</td><td>${bar(p.change, top)}<span class="${t1(p.change)}">${p1(p.change)}</span>${v.results_move != null && Math.abs(p.change) > v.results_move ? ` <span class="muted" title="Bigger than options expect this time">›</span>` : ""}</td><td class="dg-wrap muted">${esc(p.detail)}</td></tr>`).join("")}</tbody></table>` : `<div class="empty">No past results dates on file for this share.</div>`)}`;
      const c = body.querySelector<HTMLElement>(".dg-cone");
      if (c) { const draw = () => c.isConnected && cone(c, v); draw(); new ResizeObserver(draw).observe(c); }
      hooks.setStatus(v.results_move != null ? `${v.name}: about ${size(v.results_move)} expected on results.` : `${v.name}.`);
    };
  }, hooks);
}

// ── Alerts ───────────────────────────────────────────────────────────────

const KINDS: Record<string, string> = { move: "MOVE", level: "PRICE", stopped: "STOPPED", announced: "ANNOUNCED", results: "RESULTS", insider: "INSIDER", rating: "RATING", people: "PEOPLE", sector: "SECTOR", release: "RELEASE", congress: "CONGRESS", stress: "MARKET", range: "RANGE", short: "SHORT" };
const WHERE: [string, string][] = [["NZ", "New Zealand"], ["NZ,AU", "NZ and Australia"], ["NZ,AU,US", "NZ, Australia and the US"], ["NZ,AU,US,EU,GB,CN,JP", "the big economies too"], ["ALL", "every country"]];
const HOWS: [string, string][] = [["popup", "Windows pop-up"], ["app", "In the app, no pop-up"], ["list", "Just add to the list"], ["off", "Off"]];
let typed = "";
/** Words to start the next alert with (ALERT NVDA). */
export const startAlert = (t: string) => { typed = t; };
const clock = (t: number) => new Date(t * 1000).toLocaleString("en-NZ", { weekday: "short", hour: "numeric", minute: "2-digit" });
/** "Paused until Tue, 8:00 am", or nothing when alerts are on. */
export const pausedWords = (until: number) => (until * 1000 <= Date.now() ? "" : until > Date.now() / 1000 + 400 * 86400 ? "Paused until you resume" : `Paused until ${clock(until)}`);

export async function renderAlerts(el: HTMLElement, hooks: DigHooks) {
  el.innerHTML = `<div class="cg-page mk-page dg-page dg-alerts"><div class="cg-bar"><b>ALERT ME WHEN</b><input class="dg-new" spellcheck="false" placeholder="NVDA > 200  or  FPH.NZ < 30 a note  or  NVDA 8%" title="A share or market, > or <, a price, and a note if you like. With a % instead: that share's own daily move." value="${esc(typed)}"/><button class="tool on dg-add">ADD</button>
      <span class="sep"></span><span class="dg-pause"></span></div>
    <div class="mk-body mk-half"><div class="mk-col">
      ${pane("TL", "WHAT TO TELL ME ABOUT", "", "", "mk-fit")}
      ${pane("LV", "PRICE LEVELS", "each goes off once, then waits to be set again", "")}</div>
      <div class="mk-col">
      ${pane("WH", "WHEN AND HOW", "", "", "mk-fit")}
      ${pane("OW", "SHARES WITH THEIR OWN SETTING", "right-click any share to add one", "", "mk-fit")}
      ${pane("LG", "ALERTS SO FAR", `<button class="tool dg-clear">CLEAR</button>`, "")}</div></div>
    <div class="cg-foot muted">Price levels and moves are checked each time prices refresh (Settings, F9), so a level crossed and uncrossed between two refreshes can be missed; only a price from the current trading day counts. Those two also put a red dot on Window Dock until this window is next opened, unless they are off or only added to the list. Announcements are read every ten minutes while companies report, and economic results soon after they are due; the rest is checked every half hour. MarketMonitor has to be running; closing the window keeps it in the tray. Windows' own Do not disturb can also hide pop-ups.</div></div>`;
  typed = "";
  const [tl, lv, wh, ow, lg] = [...el.querySelectorAll<HTMLElement>(".pane > .body")];
  const input = el.querySelector<HTMLInputElement>(".dg-new")!, pause = el.querySelector<HTMLElement>(".dg-pause")!;
  const act = async (f: () => Promise<unknown>) => { try { const r = await f(); if (typeof r === "string") hooks.setStatus(r); input.classList.remove("bad"); } catch (e) { hooks.setStatus(String(e)); return false; } await draw(); return true; };
  const add = async () => { if (input.value.trim() && (await act(() => api.addAlert(input.value.trim())))) input.value = ""; };
  input.onkeydown = (e) => { if (e.key === "Enter") add(); };
  el.querySelector<HTMLButtonElement>(".dg-add")!.onclick = add;
  el.querySelector<HTMLButtonElement>(".dg-clear")!.onclick = () => act(() => api.clearAlertLog());

  /** Changes one choice on top of what is saved now, so nothing set elsewhere is lost. */
  const change = (f: (p: AlertPrefs, v: AlertsView) => void) => act(async () => { const v = await api.alertsView(), p = v.prefs; f(p, v); await api.saveAlertPrefs(p); return "Saved"; });
  const num = (k: string, v: number, step: number, max: number) => `<input type="number" min="0" max="${max}" step="${step}" data-p="${k}" value="${v}">`;
  const pick = (k: string, v: string, of: [string, string][]) => `<select data-p="${k}">${of.map(([x, w]) => `<option value="${x}" ${x === v ? "selected" : ""}>${w}</option>`).join("")}</select>`;
  const tick = (k: string, v: boolean, words: string, title = "") => `<label title="${title}"><input type="checkbox" data-p="${k}" ${v ? "checked" : ""}> ${words}</label>`;
  const wire = (box: HTMLElement) => box.querySelectorAll<HTMLInputElement | HTMLSelectElement>("[data-p]").forEach((i) => (i.onchange = () => {
    const k = i.dataset.p!;
    if (i instanceof HTMLInputElement && i.type === "number" && (i.value === "" || !i.checkValidity())) { hooks.setStatus(`Type a number from ${i.min} to ${i.max}`); return; }
    change((p, v) => {
      if (k.startsWith("how:")) p.how[k.slice(4)] = i.value;
      else if (k === "all") p.lists = (i as HTMLInputElement).checked ? null : v.lists.map(([id]) => id);
      else if (k.startsWith("list:")) { const id = Number(k.slice(5)); p.lists = (p.lists ?? []).filter((x) => x !== id).concat((i as HTMLInputElement).checked ? [id] : []); }
      else if (k === "range_odds") p.range_odds = Number(i.value);
      else Object.assign(p, { [k]: i instanceof HTMLInputElement && i.type === "checkbox" ? i.checked : i instanceof HTMLInputElement && i.type === "number" ? Number(i.value) : i.value });
    });
  }));

  const draw = async () => {
    const v: AlertsView = await api.alertsView();
    if (!lv.isConnected) return;
    const p = v.prefs;
    const until = pausedWords(v.paused_until);
    pause.innerHTML = until ? `<b class="err">${until}</b> <button class="tool on" data-pause="off">RESUME</button>` : `<span class="muted">Pause all</span> <button class="tool" data-pause="60">1 HOUR</button><button class="tool" data-pause="240">4 HOURS</button><button class="tool" data-pause="morning">UNTIL 8 AM</button><button class="tool" data-pause="on">UNTIL I RESUME</button>`;
    pause.innerHTML += `${v.quiet && !until ? ` <b>Quiet now</b>` : ""}${v.waiting ? ` <span class="muted">${v.waiting} waiting</span>` : ""}`;
    pause.querySelectorAll<HTMLButtonElement>("button").forEach((b) => (b.onclick = () => act(() => api.pauseAlerts(b.dataset.pause!))));

    const kind = (k: string, words: string, more: string) => { const how = p.how[k] ?? "popup"; return `<tr class="${how === "off" ? "muted" : ""}"><td>${pick(`how:${k}`, how, HOWS)}</td><td class="dg-wrap"><b>${words}</b> <span>${more}</span></td></tr>`; };
    const names = v.lists.filter(([id]) => p.lists?.includes(id)).length;
    tl.innerHTML = `<table class="t dg-kinds"><tbody>
      ${kind("move", "Moves in a day", `${pick("direction", p.direction, [["both", "up or down"], ["up", "up only"], ["down", "down only"]])} by ${num("step_pct", p.step_pct, 0.5, 100)} % <label title="At 3%: again at 6%, 9% and so on. Off: once a day for each share."><input type="checkbox" data-p="again" ${p.again ? "checked" : ""}> and again at each further step</label>`)}
      ${kind("level", "Price levels", `<span class="muted">the ones set below</span>`)}
      ${kind("announced", "NZX and ASX announcements", pick("announced", p.announced, [["sensitive", "price sensitive, and trading halts"], ["news", "all but paperwork"]]))}
      ${kind("results", "Results due", `within ${num("results_days", p.results_days, 1, 30)} days <span class="muted">0 = on the day</span>`)}
      ${kind("insider", "Insiders buying", `${num("insider_min", p.insider_min, 50000, 1e12)} or more <span class="muted">in the share's currency</span>`)}
      ${kind("rating", "Analysts changing a rating", pick("ratings", p.ratings, [["both", "raised or cut"], ["up", "raised only"], ["down", "cut only"]]))}
      ${kind("sector", "A sector breaking away", `by ${num("sector_gap", p.sector_gap, 0.5, 100)} points from its market in a day, in <input type="text" data-p="sector_markets" value="${esc(p.sector_markets)}" title="Names or symbols, with commas">`)}
      ${kind("stopped", "A share that stops trading", `<span class="muted">delisted, renamed, or no trades for two weeks</span>`)}
      ${kind("short", "Short sellers piling in", `${num("short_rise", p.short_rise, 0.1, 50)} points more in a month <span class="muted">of the company, ASX shares</span>`)}
      ${kind("range", "Outside its forecast range", `${pick("range_odds", String(p.range_odds), [["80", "as 1 week in 5 is"], ["95", "as 1 week in 20 is"], ["99", "as 1 week in 100 is"]])} <span class="muted">once a week</span>`)}
      ${kind("congress", "Congress trading a share", `${pick("congress", p.congress, [["both", "buying or selling"], ["buy", "buying only"], ["sell", "selling only"]])} US$ ${num("congress_min", p.congress_min, 5000, 1e12)} or more`)}
      ${kind("stress", "A market turning stressed", `${pick("stress", p.stress, [["in", "when it turns"], ["both", "and when it settles down"]])} <span class="muted">the markets in the regime box</span>`)}
      ${kind("release", "Economic results", `${pick("release", p.release, [["surprise", "surprises and rate decisions"], ["all", "every big release"]])} in ${pick("release_where", p.release_where, WHERE.some(([x]) => x === p.release_where) ? WHERE : [...WHERE, [p.release_where, p.release_where]])}`)}
      </tbody></table><div class="settings dg-set dg-lists"><b>For shares on</b> ${tick("all", !p.lists, "all watchlists")}${p.lists ? v.lists.map(([id, n]) => tick(`list:${id}`, p.lists!.includes(id), esc(n))).join("") : ""}${tick("held", p.held, "and My shares", "Shares pasted into the My shares page. Results, insiders and ratings are only read for shares that are also on a watchlist.")}
      ${p.lists && !names && !p.held ? `<span class="err">No shares chosen: only price levels, sectors, markets, economic results and shares with their own step will tell you anything.</span>` : ""}</div>`;
    wire(tl);

    wh.innerHTML = `<div class="settings dg-set">
      <div class="dg-row">${tick("quiet", p.quiet, "Quiet from")}<input type="time" data-p="quiet_from" value="${esc(p.quiet_from)}"> to <input type="time" data-p="quiet_to" value="${esc(p.quiet_to)}">${tick("quiet_weekend", p.quiet_weekend, "and all weekend", "Saturday and Sunday by this PC's clock. In New Zealand, New York's Friday trading falls on Saturday morning.")}</div>
      ${tick("levels_through", p.levels_through, "Price levels still tell me in quiet hours")}
      <div class="dg-row">When more than ${`<input type="number" min="1" max="20" step="1" data-p="most" value="${p.most}">`} come at once, show them as one</div>
      <div class="dg-row">${tick("sound", p.sound, "Pop-ups make a sound")}<button class="tool dg-test">SEND A TEST</button></div>
      <div class="muted">What comes while paused or quiet goes on the list, and is summed up in one alert afterwards.</div></div>`;
    wire(wh);
    wh.querySelector<HTMLButtonElement>(".dg-test")!.onclick = () => act(async () => { await api.testAlert(); return "Test sent, to Window Dock too. No pop-up? Check Windows Settings, System, Notifications."; });

    ow.innerHTML = v.own.length ? `<table class="t"><tbody>${v.own.map(([s, n, x]) => `<tr data-s="${esc(s)}"><td><b>${esc(bare(s))}</b></td><td class="name">${esc(n ?? "")}</td><td>${x ? `moves of ${x}%` : "muted, apart from price levels"}</td><td class="num"><button class="tool" data-own="${esc(s)}" title="Back with the other shares">✕</button></td></tr>`).join("")}</tbody></table>` : `<div class="empty">None. Type <b>NVDA 8%</b> above for a share's own step, or right-click a share to mute it.</div>`;
    ow.querySelectorAll<HTMLButtonElement>("button").forEach((b) => (b.onclick = () => act(() => api.ownAlert(b.dataset.own!, null))));

    lv.innerHTML = v.rules.length ? `<table class="t"><thead><tr><th>SYM</th><th>COMPANY</th><th>WHEN</th><th class="num">NOW</th><th class="num" title="How far the price has to go">TO GO</th><th>NOTE</th><th></th></tr></thead><tbody>${v.rules.map((r) => `<tr class="${r.fired ? "muted" : ""}" data-s="${esc(r.symbol)}"><td><b>${esc(bare(r.symbol))}</b></td><td class="name">${esc(r.name ?? "")}</td><td>${r.over ? "at or above" : "at or below"} <b>${price(r.level)}</b></td><td class="num">${price(r.price)}</td><td class="num">${r.fired ? `went off ${ago(r.fired)}` : r.away == null ? "—" : pct(r.away * 100, 1)}</td><td class="dg-wrap">${esc(r.note)}</td><td class="num">${r.fired ? `<button class="tool" data-again="${r.id}" title="Set it again">AGAIN</button>` : ""}<button class="tool" data-x="${r.id}" title="Remove">✕</button></td></tr>`).join("")}</tbody></table>` : `<div class="empty">None set. Type one above, or right-click a share anywhere and pick "Alert at a price".</div>`;
    lv.querySelectorAll<HTMLButtonElement>("button").forEach((b) => (b.onclick = () => act(() => api.changeAlert(Number(b.dataset.x ?? b.dataset.again), b.dataset.again != null))));
    lg.innerHTML = v.log.length ? `<table class="t"><tbody>${v.log.map((l) => `<tr class="click" data-s="${esc(l.symbol)}"><td class="muted">${ago(l.at)}</td><td><span class="hl-tag hl-mid">${KINDS[l.kind] ?? esc(l.kind)}</span></td><td class="dg-wrap"><b>${esc(l.title)}</b> <span class="muted">${esc(l.body)}</span></td></tr>`).join("")}</tbody></table>` : `<div class="empty">No alerts yet.</div>`;
    opens(lg, hooks);
    // An economic result belongs to no share: its page is the calendar.
    lg.querySelectorAll<HTMLElement>('tr[data-s=""]').forEach((r) => (r.onclick = () => hooks.openCalendar()));
  };
  await draw();
  input.focus();
}

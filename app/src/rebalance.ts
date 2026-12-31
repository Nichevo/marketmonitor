// The days funds have to trade whatever they think of the price (page REBAL): index funds when
// their index changes, and funds with a fixed mix at the end of a month. With which way the
// second kind leans now, and what markets did on such days before.

import { api } from "./api";
import { dayLabel, nzTime } from "./calendar";
import { dayName } from "./bandkit";
import { esc, tone } from "./fmt";
import type { FundsWhat, RebalanceView } from "./types";

type Hooks = { setStatus: (m: string) => void };

const WHAT: Record<FundsWhat, [string, string]> = {
  sp: ["S&P 500", "Funds that follow the index buy what goes in and sell what comes out, at the close of trading."],
  russell: ["Russell", "The indexes of smaller US companies are made up afresh. One of the busiest closes of the year."],
  msci: ["MSCI", "The indexes most worldwide funds follow, New Zealand's part included. Every country's funds trade at its own close."],
  asx: ["S&P/ASX", "Funds that follow Australia's indexes trade at the close."],
  nzx: ["S&P/NZX", "Funds that follow New Zealand's indexes trade at the close."],
  monthend: ["Month end", "Funds with a fixed mix, such as 60% shares and 40% bonds, sell what has run ahead and buy what fell behind."],
  quarterend: ["Quarter end", "The same, with those that put their mix right four times a year."],
};

const p1 = (x: number) => { const n = Math.abs(x * 100).toFixed(1); return `${n === "0.0" ? "" : x > 0 ? "+" : "−"}${n}%`; };
const p2 = (x: number) => `${(x * 100).toFixed(2)}%`;
const coloured = (x: number) => `<span class="${Math.abs(x) < 0.0005 ? "" : tone(x)}">${p1(x)}</span>`;
const LEAN = { buy: "FUNDS LEAN TO BUYING SHARES", sell: "FUNDS LEAN TO SELLING SHARES", little: "LITTLE TO PUT RIGHT" };

function nowWords(v: RebalanceView): string {
  const l = v.lean;
  if (!l) return `<p>There are no prices to work this out from yet${v.note ? `: ${esc(v.note)}` : ""}.</p>`;
  const why = { buy: "Shares have fallen behind bonds, so a fund with a fixed mix has to buy shares to get back to it.", sell: "Shares have run ahead of bonds, so a fund with a fixed mix has to sell some to get back to it.", little: "That is close to where it should be, so there is little to put right." }[l.side];
  const left = v.left > 0 ? `${v.left} trading day${v.left > 1 ? "s" : ""} left until ${v.month_end ? dayLabel(v.month_end) : "the month's end"}.` : "The month has ended.";
  return `<p class="rb-lean"><b class="rb-tag ${l.side}">${LEAN[l.side]}</b> ${left}</p>
    <p>Since ${dayName(l.since, false)} US shares are ${coloured(l.shares)} and government bonds ${coloured(l.bonds)}. A fund that started at 60% shares is now at <b>${(60 + l.drift).toFixed(1)}%</b>. ${why}</p>`;
}

function recordWords(v: RebalanceView): string {
  const r = v.record;
  if (!r) return "";
  const [low, , high] = r.thirds, first = new Date(r.cases[0].end * 86_400_000).getUTCFullYear();
  const share = (n: number, of: number) => `${Math.round((n / of) * 100)}%`;
  const row = (n: string, tip: string, a: { shares: number; after: number; n: number; rose: number }, on: boolean) => `<tr class="${on ? "rb-on" : ""}" title="${esc(tip)}"><td>${n}${on ? ` <span class="muted">◂ this month</span>` : ""}</td><td class="num">${a.n}</td><td class="num">${coloured(a.shares)}</td><td class="num">${share(a.rose, a.n)}</td><td class="num">${coloured(a.after)}</td></tr>`;
  const names = { buy: "Shares lagged most", little: "In between", sell: "Shares ran ahead most" };
  return `<table class="t rb-thirds"><thead><tr><th>EVERY MONTH SINCE ${first}, IN THIRDS</th><th class="num">MONTHS</th><th class="num" title="The S&P 500 over the month's last five trading days, on average">LAST 5 DAYS</th><th class="num" title="How often it rose in them">ROSE</th><th class="num" title="The first five trading days of the next month">NEXT 5 DAYS</th></tr></thead><tbody>
      ${r.thirds.map((t) => row(names[t.side], `A 60/40 fund had drifted by ${t.from.toFixed(1)} to ${t.to.toFixed(1)} points before the last five days`, t, v.lean?.side === t.side)).join("")}
      <tr class="muted"><td>Any five days</td><td></td><td class="num">${p1(r.usual)}</td><td class="num">${Math.round(r.usual_rose * 100)}%</td><td></td></tr></tbody></table>
    <p>${low.shares > r.usual && r.apart >= 2 ? `When shares had fallen behind, they did better than usual in the month's last week; when they had run ahead, ${high.shares < 0 ? "they slipped" : "they did worse"}. That gap is bigger than chance alone would often make.` : "The gap between the groups is small enough to be chance."} It is an average: each dot is one month, and they are all over the place.</p>`;
}

/** Every month end: how far the mix had drifted, and what shares did in the last week. */
function dots(box: HTMLElement, v: RebalanceView) {
  const r = v.record;
  if (!r) { box.innerHTML = `<div class="empty">No past to look at yet.</div>`; return; }
  const w = Math.max(280, box.clientWidth), h = Math.max(150, box.clientHeight), L = 40, R = 12, T = 16, B = 30;
  // A few months were so wild that the rest would be squeezed together: those sit at the edge.
  const wide = (k: "drift" | "shares") => { const s = r.cases.map((c) => Math.abs(c[k])).sort((a, b) => a - b); return s[Math.floor(s.length * 0.985)] * 1.08; };
  const mx = wide("drift"), my = wide("shares"), clip = (x: number, m: number) => Math.max(-m, Math.min(m, x));
  const x = (d: number) => L + ((clip(d, mx) + mx) / (2 * mx)) * (w - L - R), y = (s: number) => T + ((my - clip(s, my)) / (2 * my)) * (h - T - B);
  const gy = [-0.04, -0.02, 0, 0.02, 0.04].filter((g) => Math.abs(g) < my), gx = [-3, -2, -1, 0, 1, 2, 3].filter((g) => Math.abs(g) < mx);
  const now = v.lean?.drift;
  box.innerHTML = `<svg class="hl-svg" width="${w}" height="${h}" role="img" aria-label="Drift of the mix against the S&P 500's last week, by month">
    ${gy.map((g) => `<line class="${g ? "pb-grid" : "pb-zero"}" x1="${L}" x2="${w - R}" y1="${y(g)}" y2="${y(g)}"/><text class="ax" x="${L - 5}" y="${y(g) + 4}" text-anchor="end">${g ? `${g > 0 ? "+" : "−"}${Math.abs(g * 100)}%` : "0"}</text>`).join("")}
    ${gx.map((g) => `<text class="ax" x="${x(g)}" y="${h - 17}" text-anchor="middle">${g > 0 ? "+" : g < 0 ? "−" : ""}${Math.abs(g)}</text>`).join("")}
    <text class="ax" x="${L}" y="${h - 4}">◂ shares had lagged</text><text class="ax" x="${(L + w - R) / 2}" y="${h - 4}" text-anchor="middle">points over 60%</text><text class="ax" x="${w - R}" y="${h - 4}" text-anchor="end">shares had run ahead ▸</text>
    ${r.cases.map((c, i) => `<circle class="rb-dot" data-i="${i}" cx="${x(c.drift).toFixed(1)}" cy="${y(c.shares).toFixed(1)}" r="3"/>`).join("")}
    ${r.thirds.map((t) => `<line class="rb-mean" x1="${x(t.from)}" x2="${x(t.to)}" y1="${y(t.shares)}" y2="${y(t.shares)}"/>`).join("")}
    ${now == null ? "" : `<line class="rb-now" x1="${x(now)}" x2="${x(now)}" y1="${T}" y2="${h - B}"/><text class="rb-nowt" x="${x(now)}" y="${T - 5}" text-anchor="${now > mx * 0.6 ? "end" : now < -mx * 0.6 ? "start" : "middle"}">this month</text>`}
    </svg><div class="hl-tip"></div>`;
  const tip = box.querySelector<HTMLElement>(".hl-tip")!;
  let lit: Element | null = null;
  box.onpointermove = (e) => {
    const o = box.getBoundingClientRect(), px = e.clientX - o.left, py = e.clientY - o.top;
    let best = -1, far = 18 * 18;
    r.cases.forEach((c, i) => { const q = (x(c.drift) - px) ** 2 + (y(c.shares) - py) ** 2; if (q < far) { far = q; best = i; } });
    lit?.classList.remove("on");
    lit = best < 0 ? null : box.querySelector(`[data-i="${best}"]`);
    lit?.classList.add("on");
    tip.style.display = best < 0 ? "none" : "block";
    if (best < 0) return;
    const c = r.cases[best];
    tip.innerHTML = `<b>${new Date(c.end * 86_400_000).toLocaleDateString("en-NZ", { timeZone: "UTC", month: "long", year: "numeric" })}</b><br>mix ${c.drift >= 0 ? "+" : "−"}${Math.abs(c.drift).toFixed(1)} points, then shares ${p1(c.shares)}`;
    tip.style.left = `${px > w / 2 ? x(c.drift) - tip.offsetWidth - 10 : x(c.drift) + 10}px`;
  };
  box.onpointerleave = () => { tip.style.display = "none"; lit?.classList.remove("on"); };
}

function dates(v: RebalanceView): string {
  const soon = (d: string) => { const n = Math.round((Date.parse(d) - Date.parse(new Date().toLocaleDateString("en-CA", { timeZone: "Pacific/Auckland" }))) / 86_400_000); return n <= 0 ? "today" : n === 1 ? "tomorrow" : n < 14 ? `in ${n} days` : n < 60 ? `in ${Math.round(n / 7)} weeks` : `in ${Math.round(n / 30.4)} months`; };
  return `<table class="t rb-dates"><thead><tr><th>NZ DATE</th><th title="When the market closes, in New Zealand time">NZ TIME</th><th></th><th>WHO TRADES</th></tr></thead><tbody>
    ${v.dates.map((d) => { const e = d.event; return `<tr title="${esc(WHAT[d.what][1])}"><td>${esc(dayLabel(e.date, true))}</td><td>${esc(nzTime(e.at))}</td><td><span class="cc cc-${esc(e.country)}">${esc(e.country)}</span></td><td>${esc(e.title)}${e.confirmed ? "" : ` <span class="chip flat" title="The usual day: not published yet">est.</span>`} <span class="muted">${soon(e.date)}</span></td></tr>`; }).join("")}</tbody></table>`;
}

function studies(v: RebalanceView): string {
  const top = Math.max(2, ...v.looked.map((l) => l.study.volume ?? 0));
  return `<table class="t rb-looked"><thead><tr><th>DAY</th><th>MARKET</th><th class="num">TIMES</th><th title="Shares traded, against an ordinary day around then">TRADING</th><th class="num" title="The average size of the day's move, up or down">MOVED</th><th class="num" title="The same for the 20 days before">USUALLY</th></tr></thead><tbody>
    ${v.looked.map((l) => { const s = l.study; return `<tr title="${esc(WHAT[l.what][1])}"><td>${WHAT[l.what][0]}</td><td>${esc(l.market)}</td><td class="num">${s.n}</td><td>${s.volume == null ? `<span class="muted">no figures</span>` : `<span class="rb-vol"><i style="width:${((s.volume / top) * 100).toFixed(0)}%"></i><u style="left:${(100 / top).toFixed(1)}%"></u></span> <b>${s.volume.toFixed(1)}×</b>`}</td><td class="num">${p2(s.moved)}</td><td class="num muted">${p2(s.usual)}</td></tr>`; }).join("")}</tbody></table>`;
}

function studyWords(v: RebalanceView): string {
  const busy = v.looked.filter((l) => (l.study.volume ?? 0) >= 1.4), wild = v.looked.filter((l) => l.study.moved > l.study.usual * 1.25);
  if (!v.looked.length) return "";
  return `<p>${busy.length ? `Index days are busy: up to ${Math.max(...busy.map((l) => l.study.volume!)).toFixed(1)} times an ordinary day's trading.` : "Trading on these days is about ordinary."} ${wild.length ? `Prices moved more than usual on ${wild.map((l) => `${WHAT[l.what][0]} days (${esc(l.market)})`).join(", ")}.` : "But the whole market hardly moves more than on other days. What moves is the few shares that go in or out, often from the day the change is announced."}</p>`;
}

export async function renderRebalance(el: HTMLElement, hooks: Hooks) {
  el.innerHTML = `<div class="cg-page rb-page"><div class="cg-bar"><span class="code">RB</span><b>REBALANCING</b><span class="muted">days when funds have to trade, whatever the price</span></div>
    <div class="rb-cols">
      <div class="rb-col"><section class="pane rb-fit"><header><span class="code">ME</span><span class="title">THIS MONTH'S END</span></header><div class="hl-read rb-now-words"><p class="muted">Working it out…</p></div></section>
        <section class="pane rb-grow"><header><span class="code">PM</span><span class="title">PAST MONTH ENDS</span><span class="sp"></span><span class="muted">S&P 500 over the last five trading days</span></header><div class="rb-plot"><div class="empty">Loading…</div></div><div class="hl-read rb-record"></div></section></div>
      <div class="rb-col"><section class="pane rb-grow"><header><span class="code">DT</span><span class="title">THE NEXT TWELVE MONTHS</span><span class="sp"></span><span class="muted">also on the calendar (CAL)</span></header><div class="body rb-list"><div class="empty">Loading…</div></div></section>
        <section class="pane rb-fit"><header><span class="code">DM</span><span class="title">DO THEY MOVE MARKETS?</span><span class="sp"></span><span class="muted rb-since"></span></header><div class="rb-studies"><div class="empty">Loading…</div></div></section></div></div>
    <div class="cg-foot muted">The dates come from the index makers' own rules and calendars. Month ends use the S&P 500 and a fund of 7 to 10-year US government bonds; New Zealand's KiwiSaver funds do the same with their own mix. Funds spread their trades over days and some trade on other dates, so this is a lean, not a forecast. Not advice.</div></div>`;
  const v = await api.rebalancing();
  if (!el.isConnected) return;
  const q = (s: string) => el.querySelector<HTMLElement>(s)!;
  q(".rb-now-words").innerHTML = nowWords(v);
  q(".rb-record").innerHTML = recordWords(v);
  q(".rb-list").innerHTML = dates(v);
  q(".rb-studies").innerHTML = v.looked.length ? `${studies(v)}<div class="hl-read">${studyWords(v)}</div>` : `<div class="empty">No past prices to look at yet.</div>`;
  q(".rb-since").textContent = `every such day since ${v.since}`;
  const plot = q(".rb-plot"), draw = () => plot.isConnected && dots(plot, v);
  draw();
  new ResizeObserver(draw).observe(plot);
  const next = v.dates[0];
  hooks.setStatus(next ? `Next: ${next.event.title}, ${dayLabel(next.event.date)}.` : "");
}

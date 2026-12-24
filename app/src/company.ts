// The Company page (DES / CO): what a company does, its size and valuation, figures by year
// with margins and growth, the analysts' view, and its dates: next results and ex-dividend,
// recent results against forecast, dividends paid, report filings, and the latest news.

import { api } from "./api";
import { big, esc, pct, price } from "./fmt";
import { dayLabel } from "./calendar";
import type { Announced, CalEvent, CompanyPage, CompanyProfile, FigRow, Story } from "./types";
import { renderReport, reportsBox } from "./reports";
import { estimatesTable, scenarioBox } from "./forecast";

type Ctx = { openDeep: (s: string) => void; openSymbol: (s: string) => void; setStatus: (m: string) => void };

const pc = (x: number | null | undefined, d = 1) => (x == null || !Number.isFinite(x) ? "—" : `${(x * 100).toFixed(d)}%`);
const num = (x: number | null | undefined, d = 1) => (x == null || !Number.isFinite(x) ? "—" : x.toFixed(d));
const money = (x: number | null | undefined) => (x == null ? "—" : big(x));
const tone = (x: number | null | undefined) => (x == null ? "" : x > 0 ? "up" : x < 0 ? "down" : "");

const REC: Record<string, string> = { strong_buy: "Strong buy", buy: "Buy", hold: "Hold", underperform: "Underperform", sell: "Sell", strong_sell: "Strong sell" };

function kv(label: string, value: string, title = ""): string {
  return `<div class="co-kv"${title ? ` title="${esc(title)}"` : ""}><span>${esc(label)}</span><b>${value}</b></div>`;
}

function rangeBar(lo: number | null, hi: number | null, at: number | null, label: string): string {
  if (lo == null || hi == null) return "";
  const x = at == null ? null : Math.max(0, Math.min(1, at)) * 100;
  return `<div class="co-range" title="${esc(label)}"><span>${esc(price(lo))}</span><i>${x == null ? "" : `<b style="left:${x.toFixed(0)}%"></b>`}</i><span>${esc(price(hi))}</span></div>`;
}

function valuation(p: CompanyProfile, page: CompanyPage): string {
  return `<div class="co-box"><h4>SIZE AND VALUE</h4>
    ${kv("Market value", `${money(p.market_cap)} <small>${esc(p.currency ?? "")}</small>`)}
    ${kv("Enterprise value", money(p.enterprise_value), "Market value plus debt minus cash")}
    ${kv("P/E (last 12 months)", num(p.pe), "Share price divided by the last year's earnings per share")}
    ${kv("P/E (next financial year)", num(p.forward_pe), "On analysts' expected earnings")}
    ${kv("PEG", num(p.peg, 2), "P/E divided by expected growth; around 1 is often called fair")}
    ${kv("Price to book", num(p.price_to_book), "Share price against the accounts' net assets per share")}
    ${kv("EV / EBITDA", num(p.ev_to_ebitda))}
    ${kv("Dividend yield", pc(p.dividend_yield, 2))}
    ${kv("Payout ratio", pc(p.payout_ratio, 0), "Share of profit paid out as dividends")}
    ${kv("Beta", num(p.beta, 2), "How much it moves with its market: 1 = the same, 2 = twice as much")}
    <div class="co-kv"><span>52-week range</span><b>${page.place52 == null ? "" : pc(page.place52, 0) + " up"}</b></div>
    ${rangeBar(p.low52, p.high52, page.place52, "Where the price sits between its 52-week low and high")}
  </div>
  <div class="co-box"><h4>ANALYSTS</h4>
    ${p.analysts ? `${kv("View", esc(REC[p.recommendation ?? ""] ?? p.recommendation ?? "—"))}${kv("Analysts", String(p.analysts))}
    ${kv("Target (average)", `${esc(price(p.target_mean))}${page.to_target == null ? "" : ` <span class="${tone(page.to_target)}">${esc(pct(page.to_target * 100, 1))}</span>`}`)}
    ${rangeBar(p.target_low, p.target_high, p.target_mean != null && p.target_low != null && p.target_high != null && p.target_high > p.target_low ? (p.target_mean - p.target_low) / (p.target_high - p.target_low) : null, "Lowest to highest analyst target; the mark is the average")}` : `<div class="muted">No analyst coverage in Yahoo's data.</div>`}
  </div>
  <div class="co-box"><h4>OWNERSHIP</h4>
    ${kv("Shares on issue", money(p.shares))}
    ${kv("Held by insiders", pc(p.insiders))}
    ${kv("Held by institutions", pc(p.institutions))}
    ${kv("Short ratio (days)", num(p.short_ratio))}
  </div>`;
}

function about(p: CompanyProfile): string {
  const where = [p.city, p.country].filter(Boolean).join(", ");
  return `<div class="co-box"><h4>WHAT IT DOES</h4>
    <div class="co-sum">${esc(p.summary ?? "No description in Yahoo's data.")}</div>
    <div class="co-facts">${[p.sector && `<span>${esc(p.sector)}</span>`, p.industry && `<span>${esc(p.industry)}</span>`, where && `<span>${esc(where)}</span>`, p.employees && `<span>${p.employees.toLocaleString("en-NZ")} staff</span>`, p.website && `<span class="link" data-web="${esc(p.website)}">${esc(p.website.replace(/^https?:\/\//, ""))}</span>`].filter(Boolean).join("")}</div>
    ${p.officers.length ? `<div class="co-off">${p.officers.slice(0, 5).map(([n, t]) => `<div><b>${esc(n)}</b> <span class="muted">${esc(t)}</span></div>`).join("")}</div>` : ""}
  </div>`;
}

/** Revenue and profit bars by year. */
function barsSvg(rows: FigRow[]): string {
  const rs = rows.filter((r) => r.revenue != null);
  if (rs.length < 2) return "";
  const W = 1000, H = 150, pad = 18;
  const hi = Math.max(...rs.map((r) => Math.max(r.revenue ?? 0, r.net_income ?? 0)), 1);
  const lo = Math.min(0, ...rs.map((r) => r.net_income ?? 0));
  const y = (v: number) => pad + (1 - (v - lo) / (hi - lo)) * (H - 2 * pad);
  const bw = (W - 20) / rs.length;
  const bars = rs.map((r, i) => {
    const x = 10 + i * bw;
    const rv = r.revenue ?? 0, ni = r.net_income ?? 0;
    return `<rect x="${(x + bw * 0.12).toFixed(1)}" y="${y(rv).toFixed(1)}" width="${(bw * 0.38).toFixed(1)}" height="${(y(0) - y(rv)).toFixed(1)}" fill="#1e3a8a" opacity="0.8"><title>Revenue ${big(rv)}</title></rect>
      <rect x="${(x + bw * 0.52).toFixed(1)}" y="${Math.min(y(ni), y(0)).toFixed(1)}" width="${(bw * 0.38).toFixed(1)}" height="${Math.abs(y(0) - y(ni)).toFixed(1)}" fill="${ni >= 0 ? "#0a7a3d" : "#c2410c"}"><title>Net profit ${big(ni)}</title></rect>
      <text x="${(x + bw / 2).toFixed(1)}" y="${H - 3}" text-anchor="middle" class="co-ax">${esc(r.end.slice(0, 4))}</text>`;
  }).join("");
  return `<svg class="co-bars" viewBox="0 0 ${W} ${H}"><line x1="0" x2="${W}" y1="${y(0).toFixed(1)}" y2="${y(0).toFixed(1)}" stroke="#d0d4cc"/>${bars}</svg>
    <div class="co-legend"><span style="color:#1e3a8a">■</span> Revenue <span style="color:#0a7a3d">■</span> Net profit</div>`;
}

function figures(page: CompanyPage, quarters: boolean): string {
  const rs = quarters ? page.quarters : page.years;
  if (!rs.length) return `<div class="co-box"><h4>FIGURES</h4><div class="muted">No figures in Yahoo's data for this company.</div></div>`;
  const cur = rs[rs.length - 1].currency ?? page.profile?.financial_currency ?? "";
  const lines: [string, (r: FigRow) => string, string?][] = [
    ["Revenue", (r) => money(r.revenue)],
    ["  growth", (r) => `<span class="${tone(r.revenue_growth)}">${pc(r.revenue_growth)}</span>`, quarters ? "On the same quarter a year earlier" : "On the year before"],
    ["Gross margin", (r) => pc(r.gross_margin)],
    ["Operating margin", (r) => pc(r.operating_margin)],
    ["Net profit", (r) => `<span class="${tone(r.net_income)}">${money(r.net_income)}</span>`],
    ["  growth", (r) => `<span class="${tone(r.income_growth)}">${pc(r.income_growth)}</span>`],
    ["Net margin", (r) => pc(r.net_margin)],
    ["Free cash flow", (r) => `<span class="${tone(r.free_cash_flow)}">${money(r.free_cash_flow)}</span>`, "Cash from the business after investment spending"],
    ["Research", (r) => money(r.research)],
    ["Dividends paid", (r) => money(r.dividends_paid)],
    ["Cash", (r) => money(r.cash)],
    ["Debt", (r) => money(r.debt)],
    ["Net cash", (r) => `<span class="${tone(r.net_cash)}">${money(r.net_cash)}</span>`, "Cash minus debt; negative means net debt"],
    ["Equity", (r) => money(r.equity)],
    ...(quarters ? [] : [["Return on equity", (r: FigRow) => pc(r.return_on_equity), "Net profit against the accounts' equity"] as [string, (r: FigRow) => string, string]]),
    ["Shares", (r) => money(r.shares)],
  ];
  const head = rs.map((r) => `<th class="num">${esc(quarters ? r.end.slice(0, 7) : `FY ${r.end.slice(0, 4)}`)}</th>`).join("");
  const body = lines.map(([l, f, t]) => `<tr${t ? ` title="${esc(t)}"` : ""}><td class="${l.startsWith(" ") ? "muted sub" : ""}">${esc(l.trim())}</td>${rs.map((r) => `<td class="num">${f(r)}</td>`).join("")}</tr>`).join("");
  const growth = !quarters && (page.revenue_cagr != null || page.income_cagr != null)
    ? `<div class="muted co-cagr">Over these years: revenue ${pc(page.revenue_cagr)} a year, net profit ${pc(page.income_cagr)} a year.</div>` : "";
  return `<div class="co-box"><h4>FIGURES <span class="muted">${esc(cur)}, years ending ${esc(rs[rs.length - 1].end.slice(5))}</span>
      <span class="sp"></span><button class="co-q${quarters ? "" : " on"}" data-q="0">YEARS</button><button class="co-q${quarters ? " on" : ""}" data-q="1">QUARTERS</button></h4>
    ${quarters ? "" : barsSvg(rs)}
    <table class="t co-fig"><thead><tr><th></th>${head}</tr></thead><tbody>${body}</tbody></table>${growth}
    <div class="muted co-src">From Yahoo Finance's copy of the accounts; check odd jumps against the report.</div></div>`;
}

function evRow(e: CalEvent, extra = ""): string {
  return `<div class="co-ev"><span class="muted">${esc(dayLabel(e.date, true))}</span> ${esc(e.title)}${e.forecast ? ` <span class="muted">fcst ${esc(e.forecast)}</span>` : ""}${e.actual ? ` <b>${esc(e.actual)}</b>` : ""}${extra}</div>`;
}

function dates(page: CompanyPage): string {
  return `<div class="co-box"><h4>COMING UP</h4>${page.upcoming.length ? page.upcoming.map((e) => evRow(e, e.confirmed ? "" : ` <span class="chip">expected</span>`)).join("") : `<div class="muted">No dates announced yet.</div>`}</div>
    <div class="co-box"><h4>RESULTS <span class="muted">earnings per share, forecast vs actual</span></h4>${page.results.length ? page.results.map((e) => evRow(e)).join("") : `<div class="muted">None saved.</div>`}</div>
    <div class="co-box"><h4>DIVIDENDS</h4>${page.dividends.length ? page.dividends.map((e) => evRow(e)).join("") : `<div class="muted">None paid in the saved history.</div>`}</div>
    <div class="co-box co-reports"></div>
    ${page.filings.length ? `<div class="co-box"><h4>REPORTS FILED <span class="muted">US filings</span></h4>${page.filings.map((e) => evRow(e)).join("")}</div>` : ""}`;
}

function newsBox(stories: Story[] | null, note: string | null): string {
  if (stories == null) return `<div class="co-box"><h4>NEWS</h4><div class="muted">Loading…</div></div>`;
  return `<div class="co-box"><h4>NEWS <span class="muted">Newsdesk, last 30 days</span></h4>${stories.length ? stories.slice(0, 12).map((s) => `<div class="co-ev link" data-url="${esc(s.link)}" title="Open in Newsdesk"><span class="muted">${esc(new Date(s.at * 1000).toLocaleDateString("en-NZ", { day: "numeric", month: "short" }))}</span> ${s.market_moving ? "★ " : ""}${esc(s.title)} <span class="muted">${s.outlets}</span></div>`).join("") : `<div class="muted">${esc(note ?? "No stories lately.")}</div>`}</div>`;
}

let current = "";

export async function renderCompany(el: HTMLElement, symbol: string, ctx: Ctx, refresh = false) {
  current = symbol;
  let quarters = localStorage.getItem("mm.co.q") === "1";
  el.innerHTML = `<div class="full"><section class="pane grow co" id="p-co">
    <header><span class="code">CO</span><span class="title">COMPANY</span><b class="co-sym">${esc(symbol)}</b>
      <span class="sp"></span><span class="muted co-when"></span>
      <button id="co-deep" title="Ten years and more of its accounts, what changed each year, and its annual reports (DEEP)">TEN YEARS</button><button id="co-chart" title="Open the chart in the workspace">CHART</button><button id="co-refresh" title="Download the details again">REFRESH</button></header>
    <div class="co-body"><div class="empty">Loading ${esc(symbol)}…</div></div></section></div>`;
  el.querySelector<HTMLButtonElement>("#co-deep")!.onclick = () => ctx.openDeep(symbol);
  el.querySelector<HTMLButtonElement>("#co-chart")!.onclick = () => ctx.openSymbol(symbol);
  el.querySelector<HTMLButtonElement>("#co-refresh")!.onclick = () => renderCompany(el, symbol, ctx, true);
  const [page, news] = await Promise.all([api.company(symbol, refresh), api.news(symbol, 30).catch(() => null)]);
  if (current !== symbol) return;
  const body = el.querySelector<HTMLElement>(".co-body")!;
  const p = page.profile;
  el.querySelector(".co-when")!.textContent = page.fetched_at ? `Yahoo, ${new Date(page.fetched_at * 1000).toLocaleString("en-NZ", { day: "numeric", month: "short", hour: "2-digit", minute: "2-digit" })}` : "";
  if (!p) {
    body.innerHTML = `<div class="empty">${esc(page.note ?? `No details for ${symbol}.`)}</div>`;
    return;
  }
  const q = page.quote;
  const chg = q?.price != null && q.prev_close ? (q.price / q.prev_close - 1) * 100 : null;
  const head = `<div class="co-head"><div><div class="muted">${esc([page.symbol, p.exchange, p.sector, p.industry].filter(Boolean).join(" · "))}</div><h2>${esc(p.name ?? page.symbol)}</h2></div>
    ${q?.price != null ? `<div class="co-px">${esc(price(q.price))} <small>${esc(q.currency ?? p.currency ?? "")}</small> <span class="${tone(chg)}">${esc(pct(chg))}</span></div>` : ""}
    <div class="co-quick">${kv("Market value", money(p.market_cap))}${kv("P/E", num(p.pe))}${kv("Yield", pc(p.dividend_yield, 2))}${kv("Revenue growth", `<span class="${tone(p.revenue_growth)}">${pc(p.revenue_growth)}</span>`)}${kv("Net margin", pc(p.profit_margin))}${kv("Next results", page.upcoming.find((e) => e.kind === "results") ? esc(dayLabel(page.upcoming.find((e) => e.kind === "results")!.date)) : "—")}</div></div>
    ${page.note ? `<div class="co-note">${esc(page.note)}</div>` : ""}`;
  let toldBox = `<h4>ANNOUNCEMENTS</h4><div class="muted">Loading…</div>`;
  let reportId = 0;
  const draw = () => {
    body.innerHTML = `${head}<div class="co-cols">
      <div class="co-col">${valuation(p, page)}</div>
      <div class="co-col co-mid">${reportId ? "" : about(p) + figures(page, quarters) + estimatesTable(p) + `<div class="co-box co-fc"></div>`}</div>
      <div class="co-col">${dates(page)}${/\.(NZ|AX)$/.test(symbol) ? `<div class="co-box co-an">${toldBox}</div>` : ""}${newsBox(news?.stories ? [...news.stories].sort((a, b) => b.at - a.at) : [], news?.note ?? null)}</div></div>`;
    body.querySelectorAll<HTMLButtonElement>(".co-q").forEach((b) => (b.onclick = () => { quarters = b.dataset.q === "1"; localStorage.setItem("mm.co.q", quarters ? "1" : "0"); draw(); }));
    const mid = body.querySelector<HTMLElement>(".co-mid")!;
    if (reportId) renderReport(mid, reportId, () => { reportId = 0; draw(); }, ctx.setStatus).catch((e) => ctx.setStatus(String(e)));
    const fc = body.querySelector<HTMLElement>(".co-fc");
    if (fc) scenarioBox(fc, page, ctx.setStatus);
    reportsBox(body.querySelector<HTMLElement>(".co-reports")!, page.symbol, (id) => { reportId = id; draw(); }, ctx.setStatus).catch(() => undefined);
    body.querySelectorAll<HTMLElement>("[data-web]").forEach((x) => (x.onclick = () => api.openWeb(x.dataset.web!).catch(() => undefined)));
    openLinks(body, ctx);
  };
  draw();
  if (!/\.(NZ|AX)$/.test(symbol)) return;
  const told = await api.shareAnnouncements(symbol, 365).catch(() => []);
  toldBox = announcedBox(told);
  const box = body.querySelector<HTMLElement>(".co-an");
  if (current !== symbol || !box) return;
  box.innerHTML = toldBox;
  openLinks(box, ctx);
}

const openLinks = (el: HTMLElement, ctx: Ctx) => el.querySelectorAll<HTMLElement>("[data-url]").forEach((x) => (x.onclick = () => api.openStory(x.dataset.url!).catch(() => ctx.setStatus("Only Newsdesk links open from here"))));

/** The latest announcements to its exchange, with the share's change that day. */
function announcedBox(told: Announced[]): string {
  return `<h4>ANNOUNCEMENTS <span class="muted">to its exchange, past year, without paperwork</span></h4>${told.length ? told.slice(0, 12).map((a) => `<div class="co-ev link" data-url="${esc(a.id)}" title="Read it at ${esc(a.exchange)}"><span class="muted">${esc(new Date(a.at * 1000).toLocaleDateString("en-NZ", { day: "numeric", month: "short" }))}</span> ${a.weight === "sensitive" ? "★ " : ""}${esc(a.title)}${a.change == null ? "" : ` <span class="${tone(a.change)}" title="The share's change that day">${pct(a.change * 100, 1)}</span>`}</div>`).join("") : `<div class="muted">None saved yet. NZX lists only the last two days or so.</div>`}`;
}

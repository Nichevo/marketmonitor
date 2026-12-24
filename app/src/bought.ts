// SINCE BOUGHT, the other half of the My shares page (RETURNS): what your shares have earned
// from the days you bought them, with dividends and sales counted, next to the same money in the
// S&P 500 and the NZX 50. Trades come from a broker's file, a pasted table, or one at a time.

import { api } from "./api";
import { day, pane } from "./dig";
import { ago, esc } from "./fmt";
import { bare, keep, p1, t1 } from "./markets";
import { HIDDEN, P, amount, barStart, drawLines, hideButton, modal, moved, pick, remember, unitsText, whole, type Line, type MineHooks } from "./minekit";
import type { Earned, ReadTrades, ReturnLine, ReturnsView, Trade } from "./types";

const iso = (n: number) => new Date(n * 86_400_000).toISOString().slice(0, 10);
const today = () => new Date().toLocaleDateString("en-CA", { timeZone: "Pacific/Auckland" });
const many = (n: number, word: string) => `${n.toLocaleString("en-NZ")} ${word}${n === 1 ? "" : "s"}`;
const month = (n: number) => new Date(n * 86_400_000).toLocaleDateString("en-NZ", { timeZone: "UTC", month: "long", year: "numeric" });

// ── Top line ─────────────────────────────────────────────────────────────

/** "9.1% a year", or for less than a year what it came to in all. */
const rate = (e: Earned | null) => (e?.rate == null ? "—" : `${p1(e.rate)}${e.yearly ? " a year" : ""}`);

function read(v: ReturnsView): string {
  const e = v.all, out: string[] = [];
  if (e.first == null) return "";
  if (!P.hide) out.push(`Since ${month(e.first)} you put in NZ$${whole(e.bought)}${e.sold + e.dividends > 0 ? ` and got back NZ$${whole(e.sold + e.dividends)} in ${[e.sold ? "sales" : "", e.dividends ? "dividends" : ""].filter(Boolean).join(" and ")}` : ""}.`);
  const than = (name: string, o: Earned | null) => {
    if (!o || o.rate == null || e.rate == null) return "";
    const d = (e.rate - o.rate) * 100;
    return Math.abs(d) < 0.05 ? `level with ${name}` : `${Math.abs(d).toFixed(1)} points ${d > 0 ? "ahead of" : "behind"} ${name}`;
  };
  const said = [than("the S&P 500", v.sp500), than("the NZX 50", v.nzx50)].filter(Boolean);
  if (said.length) out.push(`Your return${e.yearly ? " a year" : ""} is ${said.join(" and ")}, with the same money put in on the same days.`);
  if (!v.one) {
    const l = v.lines.filter((x) => !x.short).sort((a, b) => b.gain - a.gain), top = l[0], low = l[l.length - 1];
    const names = l.length > 1 ? [top.gain > 0 ? `${top.name || bare(top.symbol)} earned most` : "", low.gain < 0 ? `${low.name || bare(low.symbol)} lost most` : ""].filter(Boolean) : [];
    if (names.length) out.push(`${names.join(" and ")}.`);
  }
  return esc(out.join(" "));
}

function head(v: ReturnsView): string {
  const e = v.all, box = (name: string, text: string, x: number | null, tip = "") => `<div title="${esc(tip)}"><small>${name}</small><b class="${x == null ? "" : t1(x)}">${text}</b></div>`;
  const same = "What the same money, put in and taken out on the same days, would have earned there: in NZ dollars, dividends counted";
  return `${box("Worth now", `NZ$${amount(e.worth)}`, null)}
    ${P.hide ? "" : box("Gain in all", moved(e.gain), e.gain, "Worth now, plus sales and dividends, less what was paid")}
    ${box("Return", rate(e), e.rate, "The return on the money while it was in, like interest on a savings account; for less than a year, what it came to in all")}
    ${box("Same in the S&amp;P 500", rate(v.sp500), null, same)}${box("Same in the NZX 50", rate(v.nzx50), null, same)}
    <p>${read(v)}</p>`;
}

// ── Chart ────────────────────────────────────────────────────────────────

function drawCourse(el: HTMLElement, v: ReturnsView) {
  const box = el.querySelector<HTMLElement>(".mi-course .body")!;
  if (v.course.length < 2) { box.innerHTML = `<div class="empty">The line starts the day after the first purchase.</div>`; return; }
  // With amounts hidden, everything is a part of all the money put in.
  const of = P.hide ? v.all.bought || 1 : 1, line = (f: (i: number) => number): [number, number][] => v.course.map((p, i) => [p.day, f(i) / of]);
  const name = v.one ? bare(v.one) : "Your shares";
  const lines: Line[] = P.line === "worth"
    ? [["Paid, less sales and dividends", line((i) => v.course[i].net), "z"], ["Worth", line((i) => v.course[i].worth), "m"]]
    : [...(v.nzx50_course.length ? [["NZX 50", line((i) => v.nzx50_course[i]), "z"] as Line] : []), ...(v.sp500_course.length ? [["S&P 500", line((i) => v.sp500_course[i]), "s"] as Line] : []), [name, line((i) => v.course[i].gain), "m"]];
  drawLines(box, lines, { show: P.hide ? (n) => p1(n) : P.line === "worth" ? (n) => (n < 0 ? "−" : "") + whole(n) : moved, zero: "0", right: 66 });
}

// ── Shares ───────────────────────────────────────────────────────────────

function table(v: ReturnsView): string {
  const money = (n: number) => (n ? amount(n) : `<span class="muted">—</span>`), r = (x: number | null, yearly: boolean) => (x == null ? "—" : `${p1(x)}${yearly ? "" : `<span class="muted" title="In all: less than a year">*</span>`}`);
  const row = (l: ReturnLine) => {
    const flag = l.short ? `<span class="err" title="Your trades sell more than they bought: a purchase is missing, so it is left out of the totals">⚠</span>` : l.held != null ? `<span class="err" title="Your trades add up to ${unitsText(l.units)} units; the holdings table says ${unitsText(l.held)}">⚠</span>` : "";
    return `<tr class="click ${l.symbol === P.one ? "sel" : ""} ${l.units ? "" : "muted"}" data-s="${esc(l.symbol)}" title="Click for this one alone; double-click for its chart">
      <td class="sym">${esc(bare(l.symbol))} ${flag}</td><td class="name">${esc(l.name)}</td><td class="muted">${l.first == null ? "" : day(iso(l.first))}</td>
      <td class="num">${amount(l.bought)}${l.guessed ? `<span class="muted" title="${many(l.guessed, "trade")} without an amount: that day's closing price is used"> ~</span>` : ""}</td><td class="num">${money(l.sold)}</td><td class="num">${money(l.dividends)}</td><td class="num">${l.units ? amount(l.worth) : "sold"}</td>
      <td class="num ${t1(l.gain)}">${P.hide ? HIDDEN : moved(l.gain)}</td><td class="num ${t1(l.rate)}"><b>${r(l.rate, l.yearly)}</b></td><td class="num">${r(l.sp500, l.yearly)}</td><td class="num">${r(l.nzx50, l.yearly)}</td></tr>`;
  };
  const e = v.lines.filter((l) => !l.short).reduce((a, l) => ({ bought: a.bought + l.bought, sold: a.sold + l.sold, dividends: a.dividends + l.dividends, worth: a.worth + l.worth, gain: a.gain + l.gain }), { bought: 0, sold: 0, dividends: 0, worth: 0, gain: 0 });
  const total = `<tr class="mk-total"><td><b>All</b></td><td></td><td></td><td class="num"><b>${amount(e.bought)}</b></td><td class="num"><b>${money(e.sold)}</b></td><td class="num"><b>${money(e.dividends)}</b></td><td class="num"><b>${amount(e.worth)}</b></td><td class="num ${t1(e.gain)}"><b>${P.hide ? HIDDEN : moved(e.gain)}</b></td><td class="num">${v.one ? "" : `<b class="${t1(v.all.rate)}">${r(v.all.rate, v.all.yearly)}</b>`}</td><td class="num">${v.one ? "" : r(v.sp500?.rate ?? null, v.all.yearly)}</td><td class="num">${v.one ? "" : r(v.nzx50?.rate ?? null, v.all.yearly)}</td></tr>`;
  const missing = v.untraded.length ? `<div class="mi-check">${many(v.untraded.length, "share")} in your holdings ${v.untraded.length === 1 ? "has" : "have"} no trades yet: ${v.untraded.slice(0, 8).map((u) => esc(bare(u.symbol))).join(", ")}${v.untraded.length > 8 ? "…" : ""} <button class="tool mi-dates">ADD THEIR PURCHASE DATES</button></div>` : "";
  return `<table class="t"><thead><tr><th>SHARE</th><th>COMPANY</th><th>SINCE</th><th class="num">PAID NZ$</th><th class="num">SOLD FOR</th><th class="num">DIVIDENDS</th><th class="num">WORTH NOW</th><th class="num">GAIN</th><th class="num" title="On the money while it was in it; * for less than a year, what it came to in all">A YEAR</th><th class="num" title="The same money on the same days in the S&amp;P 500, in NZ dollars">S&amp;P 500</th><th class="num" title="The same money on the same days in the NZX 50">NZX 50</th></tr></thead><tbody>${v.lines.map(row).join("")}${v.lines.length > 1 ? total : ""}</tbody></table>${missing}`;
}

// ── Years, dividends, trades ─────────────────────────────────────────────

function yearsBody(v: ReturnsView): string {
  const now = Number(today().slice(0, 4));
  const row = (y: ReturnsView["years"][number]) => `<tr><td><b>${y.year}</b>${y.year === now ? ` <span class="muted">so far</span>` : ""}</td><td class="num">${amount(y.bought - y.sold)}</td><td class="num">${amount(y.dividends)}</td><td class="num ${t1(y.gain)}">${P.hide ? HIDDEN : moved(y.gain)}</td><td class="num ${t1(y.rate)}"><b>${p1(y.rate)}</b></td><td class="num">${p1(y.sp500)}</td><td class="num">${p1(y.nzx50)}</td></tr>`;
  return `<table class="t"><thead><tr><th>YEAR</th><th class="num" title="Bought less sold">PUT IN</th><th class="num">DIVIDENDS</th><th class="num">GAIN</th><th class="num" title="On the money while it was in">RETURN</th><th class="num" title="The index itself over the year (from your first purchase, in the first one), in NZ dollars">S&amp;P 500</th><th class="num">NZX 50</th></tr></thead><tbody>${v.years.map(row).join("")}</tbody></table>`;
}

function dividendsBody(v: ReturnsView): string {
  if (!v.dividends.length) return `<div class="empty">No dividends so far.</div>`;
  const years = v.years.filter((y) => y.dividends > 0), top = Math.max(...years.map((y) => y.dividends)), last = v.dividends.filter((d) => d.date > iso(Math.floor(Date.now() / 86_400_000) - 365)).reduce((a, d) => a + d.amount, 0);
  const bars = `<table class="t mi-mix"><tbody>${years.map((y) => `<tr><td class="mi-name">${y.year}</td><td class="mi-bar"><i style="width:${((y.dividends / top) * 100).toFixed(1)}%"></i></td><td class="num">${amount(y.dividends)}</td></tr>`).join("")}</tbody></table>`;
  const list = v.dividends.slice(0, 60).map((d) => `<tr class="click" data-s="${esc(d.symbol)}"><td class="muted">${day(d.date)}</td><td class="sym">${esc(bare(d.symbol))}</td><td class="num">${amount(d.amount)}</td></tr>`).join("");
  return `<div class="mi-lim muted">${P.hide ? "" : `NZ$${whole(last)} in the past year${v.all.worth ? `, ` : "."}`}${v.all.worth ? `${((last / v.all.worth) * 100).toFixed(1)}% of what ${v.one ? "it is" : "they are"} worth now.` : ""} By the day the share went ex-dividend, before tax.</div>${bars}<table class="t"><tbody><tr class="grp"><td colspan="3">LATEST</td></tr>${list}</tbody></table>`;
}

function tradesBody(v: ReturnsView): string {
  const rows = v.trades.map((t, i) => ({ t, i })).filter((x) => !v.one || x.t.ticker === v.one).reverse();
  return `<table class="t"><tbody>${rows.map(({ t, i }) => `<tr class="click" data-t="${i}" title="Click to change or delete it"><td class="muted">${day(t.date)}</td><td class="sym">${esc(bare(t.ticker))}</td><td>${t.units < 0 ? "Sold" : "Bought"}</td><td class="num">${P.hide ? HIDDEN : unitsText(Math.abs(t.units))}</td><td class="num">${t.cash == null ? `<span class="muted">closing price</span>` : P.hide ? HIDDEN : `${t.cash.toLocaleString("en-NZ", { minimumFractionDigits: 2, maximumFractionDigits: 2 })} <span class="muted">${esc(t.currency)}</span>`}</td></tr>`).join("")}</tbody></table>`;
}

// ── Page ─────────────────────────────────────────────────────────────────

let watcher: ResizeObserver | null = null;

export async function renderBought(el: HTMLElement, hooks: MineHooks, again: () => void) {
  el.innerHTML = `<div class="cg-page mk-page mi-page mi-bought">
    <div class="cg-bar">${barStart()}${hideButton()}<button class="tool mi-file" title="Paste trades, or read them from a broker's file">ADD TRADES</button><button class="tool mi-one-trade" title="Type one purchase or sale">ADD ONE</button><span class="mk-sum"></span></div>
    <div class="mk-body"><div class="empty">Working out your returns… The first time takes up to half a minute.</div></div>
    <div class="cg-foot muted">In NZ dollars, at each day's exchange rate. Dividends are Yahoo's, before tax, for the units you held on the day. A return a year is the return on the money while it was in. The S&amp;P 500 and NZX 50 columns are the same money on the same days, with their dividends. Your trades stay on this PC: only tickers are sent, to look up prices.</div></div>`;
  const on = (sel: string, fn: (b: HTMLButtonElement) => void) => el.querySelectorAll<HTMLButtonElement>(sel).forEach((b) => (b.onclick = () => { fn(b); remember(); }));
  let v: ReturnsView | null = null;
  on(".mi-view", (b) => { P.view = b.dataset.v as typeof P.view; again(); });
  on(".mi-hide", () => { P.hide = !P.hide; again(); });
  on(".mi-file", () => pasteTrades(v, hooks, again));
  on(".mi-one-trade", () => oneTrade(v, null, hooks, again));
  const page = el.querySelector(".mi-page")!;
  const look = async (one: string) => { P.one = one; const got = await api.myReturns(one || null); if (P.one === one) { v = got; draw(); } };
  const draw = () => {
    if (!v || !page.isConnected) return;
    const body = el.querySelector<HTMLElement>(".mk-body")!;
    watcher?.disconnect();
    if (!v.trades.length) {
      body.innerHTML = `<section class="pane"><div class="body mi-start"><h3>What have your shares really earned?</h3><p>With the days you bought and sold, this page shows the return on your money with dividends counted, for each share and all together, and what the same money would have made in the S&amp;P 500 or the NZX 50.</p><p>Download the list of your trades from your broker as a CSV file and read it in here, or copy a table from a spreadsheet: it needs a date, a ticker and the number of units. Prices, fees and amounts are used when they are there; without them, that day's closing price is.</p><p>It is kept only in this PC's database.</p>
        <button class="tool on mi-file2">READ A BROKER'S FILE</button>${v.untraded.length ? ` <button class="tool mi-dates">TYPE PURCHASE DATES FOR MY ${many(v.untraded.length, "share").toUpperCase()}</button>` : ""} <button class="tool mi-one2">ADD ONE TRADE</button></div></section>`;
      on(".mi-file2", () => pasteTrades(v, hooks, again));
      on(".mi-one2", () => oneTrade(v, null, hooks, again));
      on(".mi-dates", () => purchaseDates(v!, hooks, again));
      return;
    }
    const at = new Map([...body.querySelectorAll<HTMLElement>("[data-keep]")].map((b) => [b.dataset.keep, b.scrollTop]));
    const sub = (cls: string, html: string) => `<div class="${cls}">${html}</div>`, back = v.one ? `<button class="tool mi-back">ALL SHARES</button> ` : "";
    body.innerHTML = `${sub("mi-head pane", head(v))}
      ${sub("mi-top", pane("GA", v.one ? `${esc(bare(v.one))} SINCE BOUGHT` : "SINCE THE FIRST PURCHASE", `${back}${pick("mi-line", [["gain", "GAIN"], ["worth", "WORTH"]], P.line)}`, "", "mi-course") + pane("RE", "RETURNS", "click one for it alone", table(v), "mi-hold"))}
      ${sub("mi-low", pane("YR", "YEAR BY YEAR", v.one ? esc(bare(v.one)) : "", yearsBody(v)) + pane("DV", "DIVIDENDS", v.one ? esc(bare(v.one)) : "", dividendsBody(v)) + pane("TR", "TRADES", many(v.one ? v.trades.filter((t) => t.ticker === v!.one).length : v.trades.length, "trade"), tradesBody(v)))}`;
    body.querySelectorAll<HTMLElement>("[data-keep]").forEach((b) => (b.scrollTop = at.get(b.dataset.keep) ?? 0));
    el.querySelector(".mk-sum")!.innerHTML = v.note ? `<span class="err">⚠ ${esc(v.note.slice(0, 120))}</span>` : "";
    on(".mi-line", (b) => { P.line = b.dataset.v as typeof P.line; draw(); });
    on(".mi-back", () => { look("").catch((e) => hooks.setStatus(String(e))); });
    on(".mi-dates", () => purchaseDates(v!, hooks, again));
    body.querySelectorAll<HTMLElement>("tr[data-s]").forEach((r) => {
      r.onclick = (e) => { const s = r.dataset.s!; if (e.detail < 2) look(P.one === s ? "" : s).catch((x) => hooks.setStatus(String(x))); else { P.one = ""; hooks.openSymbol(s); } };
    });
    body.querySelectorAll<HTMLElement>("tr[data-t]").forEach((r) => (r.onclick = () => oneTrade(v, Number(r.dataset.t), hooks, again)));
    const size = () => { if (v && el.querySelector(".mi-course")) drawCourse(el, v); };
    watcher = new ResizeObserver(size);
    watcher.observe(body.querySelector(".mi-course .body")!);
    size();
  };
  keep(el, ".mi-page", async () => {
    const one = P.one, got = await api.myReturns(one || null);
    return () => {
      // Another share was picked while this was on its way.
      if (v && P.one !== one) return;
      v = got;
      if (P.one && !v.one) P.one = "";
      draw();
      hooks.setStatus(v.trades.length ? `${many(v.trades.length, "trade")} in ${many(v.lines.length, "share")}${v.prices_at ? `, priced ${ago(v.prices_at)}` : ""}.` : "No trades yet.");
    };
  }, hooks);
}

// ── Adding and changing trades ───────────────────────────────────────────

const plain = (s: string) => s.replace(/[$,\s]/g, "");
const listed = (v: ReturnsView | null) => [...new Map([...(v?.untraded ?? []), ...(v?.lines ?? [])].map((x) => [x.symbol, x.name]))];

/** Paste a table or read a file, look over what was found, then save. */
function pasteTrades(v: ReturnsView | null, hooks: MineHooks, again: () => void) {
  const { m, close, frame, fail, ok } = modal();
  const paste = () => {
    frame("Add your trades", `<p>Choose the CSV file of your trades or transactions from your broker, or paste a table below, with its row of headings. It needs a date, a ticker (or the company's name) and the number of units. Trades that are here already aren't added twice.</p><p><input type="file" accept=".csv,.tsv,.txt"/></p><textarea spellcheck="false" placeholder="Date    Ticker    Type    Units    Price    Fees    Currency"></textarea>`, `<button class="tool" data-x>Cancel</button><button class="tool on" data-ok>Read it</button>`);
    const ta = m.querySelector("textarea")!, file = m.querySelector<HTMLInputElement>("[type=file]")!;
    const go = async (text: string) => { try { check(await api.readTrades(text)); } catch (e) { fail(e); } };
    ta.focus();
    ok().onclick = () => go(ta.value);
    ta.addEventListener("paste", () => setTimeout(() => go(ta.value)));
    file.onchange = async () => { if (file.files?.[0]) await go(await file.files[0].text()); };
  };
  const check = (got: ReadTrades) => {
    const by = new Map<string, Trade[]>();
    for (const t of got.trades) by.set(t.ticker, [...(by.get(t.ticker) ?? []), t]);
    const shares = [...by], sold = got.trades.filter((t) => t.units < 0).length, bare0 = got.trades.filter((t) => t.cash == null).length, had = v?.trades.length ?? 0;
    const left = [...got.others.map(([k, n]) => `${n} × ${esc(k.toLowerCase())}`), got.unread ? `${many(got.unread, "line")} that couldn't be read` : ""].filter(Boolean);
    frame("Is this right?", `<p>${many(got.trades.length - sold, "purchase")} and ${many(sold, "sale")} of ${many(shares.length, "share")}, ${day(got.trades[0].date)} to ${day(got.trades[got.trades.length - 1].date)}. Tickers are Yahoo's: NZ shares end in .NZ, Australian ones in .AX, US ones have no ending. Clear a ticker to leave a share out.${bare0 ? ` ${many(bare0, "trade")} without an amount will use that day's closing price.` : ""}</p>
      <table class="t"><thead><tr><th>SHARE</th><th>TICKER</th><th class="num">TRADES</th><th>FIRST</th><th>LAST</th><th class="num" title="As in the file, before any share splits">UNITS LEFT</th></tr></thead><tbody>${shares.map(([s, l], i) => `<tr data-i="${i}"><td class="dg-wrap">${esc(l.find((t) => t.name)?.name ?? s)}</td><td><input data-k="ticker" spellcheck="false" value="${esc(s)}"/></td><td class="num">${l.length}</td><td class="muted">${day(l[0].date)}</td><td class="muted">${day(l[l.length - 1].date)}</td><td class="num">${unitsText(l.reduce((a, t) => a + t.units, 0))}</td></tr>`).join("")}</tbody></table>
      ${left.length ? `<p class="muted">Left out: ${left.join(", ")}. Dividends and share splits are looked up, so they aren't needed.</p>` : ""}`,
      `${had ? `<button class="tool" data-all title="The ${had} trades here now are deleted first">Replace all my trades</button>` : ""}<span class="grow"></span><button class="tool" data-again>Back</button><button class="tool" data-x>Cancel</button><button class="tool on" data-ok>${had ? "Add the new ones" : "Save"}</button>`);
    m.querySelector<HTMLElement>("[data-again]")!.onclick = paste;
    const save = async (add: boolean) => {
      const out = shares.flatMap(([, l], i) => { const s = m.querySelector<HTMLInputElement>(`tr[data-i="${i}"] input`)!.value.trim().toUpperCase(); return s ? l.map((t) => ({ ...t, ticker: s })) : []; });
      if (!out.length) return fail("Every ticker is empty, so there is nothing to save.");
      let n = 0;
      try { n = await api.saveTrades(out, add); } catch (e) { return fail(e); }
      close();
      again();
      hooks.setStatus(add && had ? (n ? `${many(n, "new trade")} added${out.length > n ? `; ${out.length - n} were here already` : ""}.` : "All of those were here already.") : `${many(n, "trade")} saved on this PC.`);
    };
    ok().onclick = () => save(true);
    const all = m.querySelector<HTMLElement>("[data-all]");
    if (all) all.onclick = () => { if (confirm(`Delete the ${had} trades here now and keep only these ${got.trades.length}?`)) save(false); };
  };
  paste();
}

/** One trade: a new one, or `at` in the list to change or delete. */
function oneTrade(v: ReturnsView | null, at: number | null, hooks: MineHooks, again: () => void) {
  const { m, close, frame, fail, ok } = modal(), old = at == null ? null : v!.trades[at];
  const coin = old?.currency ?? "NZD", coins = [...new Set(["NZD", "USD", "AUD", "GBP", "EUR", coin])];
  frame(old ? "Change this trade" : "Add a trade", `<table class="mi-form"><tbody>
      <tr><td>Share</td><td><input data-k="ticker" list="mi-listed" spellcheck="false" placeholder="FPH.NZ, BHP.AX, NVDA" value="${esc(old?.ticker ?? P.one)}"/><datalist id="mi-listed">${listed(v).map(([s, n]) => `<option value="${esc(s)}">${esc(n)}</option>`).join("")}</datalist></td></tr>
      <tr><td></td><td><select data-k="way"><option value="1">Bought</option><option value="-1" ${old && old.units < 0 ? "selected" : ""}>Sold</option></select></td></tr>
      <tr><td>On</td><td><input data-k="date" type="date" max="${today()}" value="${old?.date ?? ""}"/></td></tr>
      <tr><td>Units</td><td><input data-k="units" inputmode="decimal" value="${old ? Math.abs(old.units) : ""}"/></td></tr>
      <tr><td>Amount</td><td><input data-k="cash" inputmode="decimal" value="${old?.cash ?? ""}"/> <select data-k="currency">${coins.map((c) => `<option ${c === coin ? "selected" : ""}>${esc(c)}</option>`).join("")}</select></td></tr></tbody></table>
      <p class="muted">The amount is all of it, fees included. Leave it empty to use that day's closing price. Units are as they were then: later share splits are worked in.</p>`,
    `${old ? `<button class="tool" data-del>Delete it</button>` : ""}<span class="grow"></span><button class="tool" data-x>Cancel</button><button class="tool on" data-ok>Save</button>`);
  const get = (k: string) => m.querySelector<HTMLInputElement>(`[data-k="${k}"]`)!.value;
  const rest = () => v!.trades.filter((_, i) => i !== at);
  const done = async (list: Trade[], add: boolean, said: string) => {
    try { await api.saveTrades(list, add); } catch (e) { return fail(e); }
    close();
    again();
    hooks.setStatus(said);
  };
  ok().onclick = () => {
    const units = Number(plain(get("units"))), cash = get("cash").trim() ? Number(plain(get("cash"))) : null, ticker = get("ticker").trim().toUpperCase();
    if (!ticker) return fail("Which share? NZ ones end in .NZ, Australian ones in .AX.");
    if (!get("date")) return fail("Which day was it?");
    if (!(units > 0)) return fail("How many units?");
    if (cash != null && !(cash >= 0)) return fail("Check the amount.");
    const t: Trade = { date: get("date"), ticker, name: old?.ticker === ticker ? old.name : listed(v).find(([s]) => s === ticker)?.[1] ?? "", units: units * Number(get("way")), cash, currency: get("currency") };
    return old ? done([...rest(), t], false, "Trade changed.") : done([...(v?.trades ?? []), t], false, "Trade added.");
  };
  const del = m.querySelector<HTMLElement>("[data-del]");
  if (del) del.onclick = () => done(rest(), false, "Trade deleted.");
}

/** A purchase date for each share in the holdings table that has no trades. */
function purchaseDates(v: ReturnsView, hooks: MineHooks, again: () => void) {
  const { m, close, frame, fail, ok } = modal();
  frame("When did you buy them?", `<p>For shares bought in one go. Leave a date empty to skip a share. Without a cost, that day's closing price is used. Bought more than once? Use ADD ONE for each time, or your broker's file.</p>
    <table class="t"><thead><tr><th>SHARE</th><th>COMPANY</th><th>BOUGHT ON</th><th class="num">UNITS</th><th class="num">COST NZ$</th></tr></thead><tbody>${v.untraded.map((u, i) => `<tr data-i="${i}"><td class="sym">${esc(bare(u.symbol))}</td><td class="dg-wrap">${esc(u.name)}</td><td><input data-k="date" type="date" max="${today()}"/></td><td class="num"><input data-k="units" inputmode="decimal" value="${+u.units.toFixed(6)}"/></td><td class="num"><input data-k="cost" inputmode="decimal" value="${u.cost == null ? "" : +u.cost.toFixed(2)}"/></td></tr>`).join("")}</tbody></table>`,
    `<button class="tool" data-x>Cancel</button><button class="tool on" data-ok>Save</button>`);
  ok().onclick = async () => {
    const out: Trade[] = [];
    for (const [i, u] of v.untraded.entries()) {
      const get = (k: string) => plain(m.querySelector<HTMLInputElement>(`tr[data-i="${i}"] [data-k="${k}"]`)!.value), date = get("date"), units = Number(get("units")), cash = get("cost") ? Number(get("cost")) : null;
      if (!date) continue;
      if (!(units > 0) || (cash != null && !(cash >= 0))) return fail(`Check the units and cost of ${u.name || u.symbol}.`);
      out.push({ date, ticker: u.symbol, name: u.name, units, cash, currency: "NZD" });
    }
    if (!out.length) return fail("Type at least one date.");
    try { await api.saveTrades(out, true); } catch (e) { return fail(e); }
    close();
    again();
    hooks.setStatus(`${many(out.length, "purchase")} saved on this PC.`);
  };
}

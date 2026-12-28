// The economic calendar page (F10): a month at a glance like a bank's monthly economic
// calendar. Every big economy's releases and central bank decisions (seven with buttons, the
// others under MORE), public holidays, the days funds have to rebalance, and the results and dividend dates of the companies in the watchlists. Times are New Zealand times.

import { api } from "./api";
import { esc } from "./fmt";
import { openRelease } from "./release";
import type { CalDay, CalEvent, CalMonth } from "./types";

export const COUNTRIES = ["NZ", "AU", "US", "EU", "GB", "JP", "CN"] as const;
const isMain = (c: string) => (COUNTRIES as readonly string[]).includes(c);
const MONTHS = ["JAN", "FEB", "MAR", "APR", "MAY", "JUN", "JUL", "AUG", "SEP", "OCT", "NOV", "DEC"];
const WEEKDAYS = ["MON", "TUE", "WED", "THU", "FRI", "SAT", "SUN"];

/** `countries`: every economy ticked. `big`: the ones under MORE show high-impact releases only. */
interface Filters { countries: string[]; big: boolean; impact: number; companies: boolean; holidays: boolean; funds: boolean; table: boolean; byCountry: boolean; v: number }

/** Ticked under MORE until changed: the biggest of the rest. */
const MORE_FIRST = ["DE", "FR", "CA", "IN", "KR"];

function loadFilters(): Filters {
  const d: Filters = { countries: [...COUNTRIES, ...MORE_FIRST], big: true, impact: 2, companies: true, holidays: true, funds: true, table: false, byCountry: false, v: 2 };
  try {
    const old = JSON.parse(localStorage.getItem("mm.cal") ?? "{}");
    // Before MORE there was one button for the few other countries.
    if (!old.v && Array.isArray(old.countries)) old.countries = [...new Set([...old.countries, ...MORE_FIRST])];
    return { ...d, ...old, v: 2 };
  } catch { return d; }
}

const nzNow = () => new Date(new Date().toLocaleString("en-US", { timeZone: "Pacific/Auckland" }));
const todayStr = () => {
  const n = nzNow();
  return `${n.getFullYear()}-${String(n.getMonth() + 1).padStart(2, "0")}-${String(n.getDate()).padStart(2, "0")}`;
};

/** "14:00" in New Zealand time, or "" when the time is not known. */
export function nzTime(at: number | null): string {
  if (at == null) return "";
  return new Date(at * 1000).toLocaleTimeString("en-NZ", { timeZone: "Pacific/Auckland", hour: "2-digit", minute: "2-digit", hour12: false });
}

/** "Wed 10 Feb" from YYYY-MM-DD. */
export function dayLabel(date: string, withYear = false): string {
  const [y, m, d] = date.split("-").map(Number);
  const dt = new Date(Date.UTC(y, m - 1, d));
  return dt.toLocaleDateString("en-NZ", { timeZone: "UTC", weekday: "short", day: "numeric", month: "short", ...(withYear ? { year: "numeric" } : {}) });
}

/** Does an event pass the filters? */
export function shown(e: CalEvent, f: Filters): boolean {
  if (e.symbol) return f.companies;
  // Some change in every country at once.
  if (e.kind === "rebalance") return f.funds && e.impact >= Math.min(f.impact, 2) && (e.country === "WW" || f.countries.includes(e.country));
  if (!f.countries.includes(e.country)) return false;
  if (e.kind === "holiday") return f.holidays;
  return e.kind === "rates" || e.impact >= (isMain(e.country) || !f.big ? f.impact : 3);
}

/** The short figure for a grid line: the actual result, else the forecast. */
function figure(e: CalEvent): string {
  if (e.actual) return `<b>${esc(e.actual)}</b>`;
  if (e.forecast) return `<span class="muted">f ${esc(e.forecast)}</span>`;
  return "";
}

export const COUNTRY_NAMES: Record<string, [string, string]> = {
  NZ: ["🇳🇿", "New Zealand"], AU: ["🇦🇺", "Australia"], US: ["🇺🇸", "United States"], EU: ["🇪🇺", "Euro area"], GB: ["🇬🇧", "United Kingdom"],
  JP: ["🇯🇵", "Japan"], CN: ["🇨🇳", "China"], CA: ["🇨🇦", "Canada"], CH: ["🇨🇭", "Switzerland"], DE: ["🇩🇪", "Germany"], FR: ["🇫🇷", "France"],
  IT: ["🇮🇹", "Italy"], ES: ["🇪🇸", "Spain"], TW: ["🇹🇼", "Taiwan"], HK: ["🇭🇰", "Hong Kong"], KR: ["🇰🇷", "South Korea"], IN: ["🇮🇳", "India"],
  NL: ["🇳🇱", "Netherlands"], SE: ["🇸🇪", "Sweden"], NO: ["🇳🇴", "Norway"], PL: ["🇵🇱", "Poland"], TR: ["🇹🇷", "Turkey"], SG: ["🇸🇬", "Singapore"],
  WW: ["🌐", "Worldwide"], ID: ["🇮🇩", "Indonesia"], BR: ["🇧🇷", "Brazil"], MX: ["🇲🇽", "Mexico"], ZA: ["🇿🇦", "South Africa"],
};

/** The economies under MORE, by name. */
const MORE = Object.keys(COUNTRY_NAMES).filter((c) => !isMain(c) && c !== "WW").sort((a, b) => COUNTRY_NAMES[a][1].localeCompare(COUNTRY_NAMES[b][1]));

/** The figure before, with what it was first published as when that has changed. */
const before = (e: CalEvent) => `${e.revised ? `<span class="was" title="First published as ${esc(e.revised)}, changed since">was ${esc(e.revised)}</span> ` : ""}${esc(e.previous ?? "")}`;
const period = (e: CalEvent) => (e.period ? ` <span class="muted">${esc(e.period)}</span>` : "");
/** Releases have a history to show; talks, minutes and holidays do not. */
const hasPast = (e: CalEvent) => !e.symbol && (e.kind === "data" || e.kind === "rates") && !!(e.actual || e.previous || e.forecast);
const pastAttr = (e: CalEvent) => (e.kind === "rebalance" ? ` data-rb="1" title="Click for what happens on these days"` : hasPast(e) ? ` data-rc="${esc(e.country)}" data-rt="${esc(e.title)}" title="Click for past results"` : "");

/** "0.4%" minus "0.2%" as "+0.2", when both are numbers in the same unit. */
export function surprise(actual: string | null, forecast: string | null): number | null {
  const n = (s: string | null) => {
    if (!s) return null;
    const m = /^\s*([<>]?)(-?[\d.]+)\s*([%KMBT]?)/i.exec(s);
    return m ? { v: Number(m[2]), u: m[3].toUpperCase() } : null;
  };
  const a = n(actual), f = n(forecast);
  if (!a || !f || a.u !== f.u || !Number.isFinite(a.v) || !Number.isFinite(f.v)) return null;
  return Math.round((a.v - f.v) * 1000) / 1000;
}

const SOURCES: Record<string, string> = { "yahoo calendar": "Yahoo", yahoo: "Yahoo", forexfactory: "ForexFactory", nager: "Nager.Date", "built-in": "built in", "index rules": "the index makers' rules" };
const KIND_LABEL: Record<string, string> = { rates: "Rate decision", data: "Data", holiday: "Holiday", results: "Results", dividend: "Dividend", split: "Split", company: "Company", rebalance: "Rebalancing" };

let year = 0;
let month = 0;
let selected = "";
let data: CalMonth | null = null;
interface Hooks { openSymbol: (s: string) => void; setStatus: (m: string) => void; openFunds: () => void }
let ctx: Hooks | null = null;

export async function renderCalendar(el: HTMLElement, c: Hooks, ym?: [number, number]) {
  ctx = c;
  if (ym) [year, month] = ym;
  if (!year) {
    const n = nzNow();
    year = n.getFullYear();
    month = n.getMonth() + 1;
  }
  if (!selected) selected = todayStr();
  el.innerHTML = `<div class="full"><section class="pane grow cal" id="p-cal">
    <header><span class="code">F10</span><span class="title">ECONOMIC CALENDAR</span>
      <button id="cal-prev" title="Previous month">◀</button><b id="cal-month"></b><button id="cal-next" title="Next month">▶</button><button id="cal-today">TODAY</button>
      <span class="sep"></span>
      ${COUNTRIES.map((k) => `<button class="cf cc-${k}" data-c="${k}">${k}</button>`).join("")}<button class="cm" aria-expanded="false" title="More economies">MORE</button>
      <span class="sep"></span>
      <button class="ci" data-i="1" title="Every release">ALL</button><button class="ci" data-i="2" title="Medium and high impact">MED+</button><button class="ci" data-i="3" title="High impact only">HIGH</button>
      <span class="sep"></span>
      <button class="ct" data-t="companies" title="Results and dividends of watchlist companies">COMPANIES</button><button class="ct" data-t="holidays">HOLIDAYS</button><button class="ct" data-t="funds" title="Days when index funds and balanced funds have to trade">REBALANCING</button>
      <span class="sep"></span>
      <button class="cv" data-v="month" title="Month at a glance">MONTH</button><button class="cv" data-v="table" title="Every announcement with previous, forecast and actual">TABLE</button><button class="cg" title="Group the table by country instead of by day">BY COUNTRY</button>
      <span class="sp"></span><span class="muted">NZ times</span></header>
    <div class="cal-pop" hidden>
        ${MORE.map((k) => `<label><input type="checkbox" value="${k}"> ${COUNTRY_NAMES[k][0]} ${esc(COUNTRY_NAMES[k][1])}</label>`).join("")}
        <label class="wide"><input type="checkbox" value="" class="big"> Only their high-impact releases</label></div>
    <div class="cal-body"><div class="cal-grid"></div><div class="cal-side"></div></div><div class="cal-table"></div>
  </section></div>`;
  const f = loadFilters();
  const save = () => { localStorage.setItem("mm.cal", JSON.stringify(f)); draw(); };
  const sync = () => {
    el.querySelectorAll<HTMLButtonElement>(".cf").forEach((b) => b.classList.toggle("on", f.countries.includes(b.dataset.c!)));
    const more = MORE.filter((c) => f.countries.includes(c)).length;
    el.querySelector(".cm")!.textContent = more ? `MORE (${more})` : "MORE";
    el.querySelector(".cm")!.classList.toggle("on", more > 0);
    el.querySelectorAll<HTMLInputElement>(".cal-pop input").forEach((i) => (i.checked = i.value ? f.countries.includes(i.value) : f.big));
    el.querySelectorAll<HTMLButtonElement>(".ci").forEach((b) => b.classList.toggle("on", Number(b.dataset.i) === f.impact));
    el.querySelectorAll<HTMLButtonElement>(".ct").forEach((b) => b.classList.toggle("on", !!f[b.dataset.t as "companies" | "holidays" | "funds"]));
    el.querySelectorAll<HTMLButtonElement>(".cv").forEach((b) => b.classList.toggle("on", (b.dataset.v === "table") === f.table));
    el.querySelector<HTMLButtonElement>(".cg")!.classList.toggle("on", f.byCountry);
    el.querySelector<HTMLButtonElement>(".cg")!.style.display = f.table ? "" : "none";
    el.querySelector<HTMLElement>(".cal-body")!.style.display = f.table ? "none" : "";
    el.querySelector<HTMLElement>(".cal-table")!.style.display = f.table ? "" : "none";
  };
  const toggle = (k: string) => { f.countries = f.countries.includes(k) ? f.countries.filter((x) => x !== k) : [...f.countries, k]; sync(); save(); };
  el.querySelectorAll<HTMLButtonElement>(".cf").forEach((b) => (b.onclick = () => {
    toggle(b.dataset.c!);
  }));
  const pop = el.querySelector<HTMLElement>(".cal-pop")!, cm = el.querySelector<HTMLButtonElement>(".cm")!;
  const showPop = (on: boolean) => {
    pop.hidden = !on;
    pop.style.left = `${cm.offsetLeft}px`;
    pop.style.top = `${cm.offsetTop + cm.offsetHeight}px`;
    cm.setAttribute("aria-expanded", String(on));
  };
  cm.onclick = () => showPop(pop.hidden);
  el.addEventListener("pointerdown", (e) => { if (!(e.target as HTMLElement).closest(".cal-pop, .cm")) showPop(false); });
  pop.onkeydown = (e) => { if (e.key === "Escape") { e.stopPropagation(); showPop(false); cm.focus(); } };
  pop.onchange = (e) => {
    const i = e.target as HTMLInputElement;
    if (i.value) toggle(i.value);
    else { f.big = i.checked; sync(); save(); }
  };
  el.querySelectorAll<HTMLButtonElement>(".ci").forEach((b) => (b.onclick = () => { f.impact = Number(b.dataset.i); sync(); save(); }));
  el.querySelectorAll<HTMLButtonElement>(".ct").forEach((b) => (b.onclick = () => { const k = b.dataset.t as "companies" | "holidays" | "funds"; f[k] = !f[k]; sync(); save(); }));
  el.querySelectorAll<HTMLButtonElement>(".cv").forEach((b) => (b.onclick = () => { f.table = b.dataset.v === "table"; sync(); save(); }));
  el.querySelector<HTMLButtonElement>(".cg")!.onclick = () => { f.byCountry = !f.byCountry; sync(); save(); };
  const go = (d: number) => {
    month += d;
    if (month < 1) { month = 12; year--; }
    if (month > 12) { month = 1; year++; }
    load();
  };
  el.querySelector<HTMLButtonElement>("#cal-prev")!.onclick = () => go(-1);
  el.querySelector<HTMLButtonElement>("#cal-next")!.onclick = () => go(1);
  el.querySelector<HTMLButtonElement>("#cal-today")!.onclick = () => { const n = nzNow(); year = n.getFullYear(); month = n.getMonth() + 1; selected = todayStr(); load(); };
  sync();

  async function load() {
    el.querySelector("#cal-month")!.textContent = `${MONTHS[month - 1]} ${year}`;
    try {
      data = await api.calendarMonth(year, month);
      draw();
      // A busy month is taller than the window.
      el.querySelector(".cal-d.today")?.scrollIntoView({ block: "nearest" });
      if (data.problems.length) c.setStatus(`Calendar: ${data.problems.join(" · ")}`);
    } catch (e) {
      c.setStatus(`Calendar: ${e}`);
    }
  }

  function draw() {
    if (!data) return;
    if (f.table) return drawTable();
    const grid = el.querySelector<HTMLElement>(".cal-grid")!;
    const today = todayStr();
    const head = WEEKDAYS.map((w, i) => `<div class="cal-h ${i >= 5 ? "we" : ""}">${w}</div>`).join("");
    const cell = (d: CalDay, i: number) => {
      const evs = d.events.filter((e) => shown(e, f));
      const hols = evs.filter((e) => e.kind === "holiday");
      const rest = evs.filter((e) => e.kind !== "holiday");
      const num = Number(d.date.slice(8));
      return `<div class="cal-d ${d.in_month ? "" : "out"} ${i >= 5 ? "we" : ""} ${d.date === today ? "today" : ""} ${d.date === selected ? "sel" : ""} ${hols.length ? "hol" : ""}" data-d="${d.date}">
        <div class="cal-n">${num}${num === 1 || !d.in_month && num <= 7 ? ` <span class="muted">${MONTHS[Number(d.date.slice(5, 7)) - 1]}</span>` : ""}</div>
        ${hols.map((h) => `<div class="hl">${esc(h.title.replace(/ holiday: /, ": "))}</div>`).join("")}
        ${rest.map((e) => line(e, data!.names)).join("")}
      </div>`;
    };
    grid.innerHTML = head + data.weeks.map((w) => w.map(cell).join("")).join("");
    grid.querySelectorAll<HTMLElement>(".cal-d").forEach((d) => (d.onclick = () => { selected = d.dataset.d!; draw(); }));
    grid.querySelectorAll<HTMLElement>(".ev[data-s]").forEach((x) => (x.ondblclick = (e) => { e.stopPropagation(); ctx?.openSymbol(x.dataset.s!); }));
    grid.querySelectorAll<HTMLElement>(".ev.k-rebalance").forEach((x) => (x.ondblclick = (e) => { e.stopPropagation(); ctx?.openFunds(); }));
    grid.querySelectorAll<HTMLElement>(".ev[data-rt]").forEach((x) => (x.ondblclick = (e) => { e.stopPropagation(); openRelease(x.dataset.rc!, x.dataset.rt!); }));
    drawSide();
  }

  /** Every announcement of the month in one table: time, country, release, previous, forecast, actual, surprise. */
  function drawTable() {
    const box = el.querySelector<HTMLElement>(".cal-table")!;
    const today = todayStr();
    const names = data!.names;
    const evs = data!.weeks.flat().filter((d) => d.in_month).flatMap((d) => d.events).filter((e) => e.kind !== "holiday" && shown(e, f));
    const country = (c: string) => { const n = COUNTRY_NAMES[c]; return n ? `<span class="cflag">${n[0]}</span> ${esc(n[1])}` : esc(c); };
    const row = (e: CalEvent, showDate: boolean, showCountry: boolean) => {
      const s = surprise(e.actual, e.forecast);
      const past = e.date < today || (e.date === today && e.at != null && e.at * 1000 < Date.now());
      return `<tr class="imp${e.impact} ${e.symbol || hasPast(e) || e.kind === "rebalance" ? "click" : ""} ${e.kind === "rates" ? "cb" : ""} ${past ? "" : "fut"}" ${e.symbol ? `data-s="${esc(e.symbol)}"` : pastAttr(e)}>
        ${showDate ? `<td class="muted">${esc(dayLabel(e.date))}</td>` : ""}<td>${esc(nzTime(e.at))}</td>
        ${showCountry ? `<td>${e.symbol ? `<span class="cc cc-${esc(e.country)}">${esc(e.symbol)}</span>` : country(e.country)}</td>` : ""}
        <td>${esc(e.symbol ? `${names[e.symbol] ?? e.symbol}: ${e.title}` : e.title)}${period(e)}${e.confirmed ? "" : ` <span class="chip flat">est.</span>`}</td>
        <td class="imp">${"●".repeat(e.impact)}<span class="muted">${"○".repeat(3 - e.impact)}</span></td>
        <td class="num muted">${before(e)}</td><td class="num">${esc(e.forecast ?? "")}</td><td class="num"><b>${esc(e.actual ?? "")}</b></td>
        <td class="num">${s == null ? "" : `<span class="${s > 0 ? "sur-up" : s < 0 ? "sur-dn" : "muted"}">${s > 0 ? "+" : ""}${s}</span>`}</td></tr>`;
    };
    const head = (showDate: boolean, showCountry: boolean) => `<tr>${showDate ? "<th>DATE</th>" : ""}<th>NZ TIME</th>${showCountry ? "<th>COUNTRY</th>" : ""}<th>ANNOUNCEMENT</th><th>IMPACT</th><th class="num">PREVIOUS</th><th class="num">FORECAST</th><th class="num">ACTUAL</th><th class="num" title="Actual minus forecast">SURPRISE</th></tr>`;
    let body = "";
    if (f.byCountry) {
      const order = [...COUNTRIES, ...new Set(evs.map((e) => e.country))];
      for (const c of [...new Set(order)]) {
        const list = evs.filter((e) => e.country === c);
        if (!list.length) continue;
        body += `<tbody><tr class="grp"><td colspan="8">${country(c)}</td></tr>${list.map((e) => row(e, true, false)).join("")}</tbody>`;
      }
      box.innerHTML = `<table class="t cal-tbl"><thead>${head(true, false)}</thead>${body}</table>`;
    } else {
      const days = [...new Set(evs.map((e) => e.date))];
      for (const d of days) body += `<tbody><tr class="grp ${d === today ? "today" : ""}"><td colspan="8">${esc(dayLabel(d, true))}${d === today ? " · TODAY" : ""}</td></tr>${evs.filter((e) => e.date === d).map((e) => row(e, false, true)).join("")}</tbody>`;
      box.innerHTML = `<table class="t cal-tbl"><thead>${head(false, true)}</thead>${body}</table>`;
    }
    if (!evs.length) box.innerHTML = `<div class="empty">Nothing this month with the filters set.</div>`;
    box.querySelectorAll<HTMLElement>("tr[data-s]").forEach((x) => (x.ondblclick = () => ctx?.openSymbol(x.dataset.s!)));
    listen(box);
    box.querySelector("tr.grp.today")?.scrollIntoView({ block: "start" });
  }

  function drawSide() {
    const side = el.querySelector<HTMLElement>(".cal-side")!;
    const all = data!.weeks.flat();
    const day = all.find((d) => d.date === selected);
    const evs = (day?.events ?? []).filter((e) => shown(e, { ...f, impact: 1 }));
    const names = data!.names;
    const rows = evs.map((e) => `<tr class="imp${e.impact} ${e.symbol || hasPast(e) || e.kind === "rebalance" ? "click" : ""}" ${e.symbol ? `data-s="${esc(e.symbol)}"` : pastAttr(e)}>
        <td>${esc(nzTime(e.at))}</td><td><span class="cc cc-${esc(e.country)}">${esc(e.symbol ? e.symbol : e.country)}</span></td>
        <td>${esc(e.symbol ? `${names[e.symbol] ?? e.symbol}: ${e.title}` : e.title)}${period(e)}${e.confirmed ? "" : ` <span class="chip flat" title="Estimated date">est.</span>`}<div class="muted small">${e.kind === "data" ? "" : `${esc(KIND_LABEL[e.kind] ?? e.kind)} · `}${"●".repeat(e.impact)}${"○".repeat(3 - e.impact)} · ${esc(SOURCES[e.source] ?? e.source)}</div></td>
        <td class="num"><b>${esc(e.actual ?? "")}</b></td><td class="num">${esc(e.forecast ?? "")}</td><td class="num muted">${before(e)}</td></tr>`).join("");
    // The next high-impact events from today, across the month on screen.
    const today = todayStr();
    const next = all.filter((d) => d.date >= today).flatMap((d) => d.events).filter((e) => shown(e, f) && e.kind !== "holiday" && (e.impact >= 3 || e.symbol || e.kind === "rebalance")).slice(0, 14);
    side.innerHTML = `<h4>${esc(selected ? dayLabel(selected, true) : "")}</h4>
      ${evs.length ? `<table class="t"><thead><tr><th>NZ</th><th></th><th>EVENT</th><th class="num">ACTUAL</th><th class="num">FCAST</th><th class="num">PREV</th></tr></thead><tbody>${rows}</tbody></table>` : `<div class="empty">Nothing on this day with the filters set.</div>`}
      <h4>COMING UP</h4>
      ${next.length ? `<table class="t"><tbody>${next.map((e) => `<tr class="${e.symbol || hasPast(e) || e.kind === "rebalance" ? "click" : ""}" ${e.symbol ? `data-s="${esc(e.symbol)}"` : pastAttr(e)}><td class="muted">${esc(dayLabel(e.date))}</td><td>${esc(nzTime(e.at))}</td><td><span class="cc cc-${esc(e.country)}">${esc(e.symbol ?? e.country)}</span></td><td>${esc(e.title)}</td></tr>`).join("")}</tbody></table>` : `<div class="empty">Nothing big left this month. Use ▶ for next month.</div>`}
      <div class="muted small cal-note">Click a release for its past results; double-click a company to chart it. Results come from Yahoo, usually within a few minutes, with what the figure before was changed to; New Zealand's also from interest.co.nz. Forecasts come from ForexFactory for this week and next. Release dates reach about five weeks ahead; central bank meetings are built in for 2027. Holidays: Nager.Date. Rebalancing: days when funds have to trade (REBAL).</div>`;
    side.querySelectorAll<HTMLElement>("tr[data-s]").forEach((r) => (r.onclick = () => ctx?.openSymbol(r.dataset.s!)));
    listen(side);
  }

  function listen(box: HTMLElement) {
    box.querySelectorAll<HTMLElement>("tr[data-rb]").forEach((r) => (r.onclick = () => ctx?.openFunds()));
    box.querySelectorAll<HTMLElement>("tr[data-rt]").forEach((r) => (r.onclick = () => openRelease(r.dataset.rc!, r.dataset.rt!)));
  }

  await load();
}

function line(e: CalEvent, names: Record<string, string>): string {
  const who = e.symbol ? `<span class="cc co" title="${esc(names[e.symbol] ?? e.symbol)}">${esc(e.symbol.replace(/\.(NZ|AX)$/, ""))}</span>` : `<span class="cc cc-${esc(e.country)}">${esc(e.country)}</span>`;
  const tip = [e.title, e.actual && `actual ${e.actual}`, e.forecast && `forecast ${e.forecast}`, e.previous && `previous ${e.previous}`, e.revised && `first published as ${e.revised}`, !e.confirmed && "estimated date"].filter(Boolean).join(" · ");
  return `<div class="ev imp${e.impact} k-${e.kind}" title="${esc(tip)}"${e.symbol ? ` data-s="${esc(e.symbol)}"` : hasPast(e) ? ` data-rc="${esc(e.country)}" data-rt="${esc(e.title)}"` : ""}><span class="tm">${esc(nzTime(e.at))}</span>${who}<span class="ti">${esc(e.title)}</span>${figure(e)}</div>`;
}

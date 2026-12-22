// Year by day (DAYS): every trading day of a share's last years as a coloured square, a column to
// a week, so rough patches stand out. Beside it each month's move, and how that month usually goes.

import { api } from "./api";
import { D, bind, day, pane, shell, type DigHooks } from "./dig";
import { esc, price } from "./fmt";
import { css, ink, legend, niceTop, shade } from "./heat";
import { keep, p1, t1 } from "./markets";
import type { DaysView, YearDay } from "./types";

const MONTHS = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
/** Monday 0 to Sunday 6. */
const weekday = (d: Date) => (d.getUTCDay() + 6) % 7;
const utc = (iso: string) => new Date(iso + "T00:00:00Z");

/** The column a day falls in: weeks since the year's first Monday week. */
function column(d: Date): number {
  const jan = new Date(Date.UTC(d.getUTCFullYear(), 0, 1));
  return Math.floor((Math.round((d.getTime() - jan.getTime()) / 86_400_000) + weekday(jan)) / 7);
}

const fullDay = (v: DaysView) => niceTop(v.years.flatMap((y) => y.days.map((d) => d.change)));

function drawDays(box: HTMLElement, v: DaysView) {
  const w = Math.max(420, box.clientWidth), h = Math.max(300, box.clientHeight), top = fullDay(v), n = v.years.length;
  const rows = v.years.some((y) => y.days.some((d) => weekday(utc(d.date)) > 4)) ? 7 : 5;
  const L = 66, HEAD = 18, block = (h - 6) / n;
  const c = Math.max(5, Math.min((w - L - 8) / 54, (block - HEAD - 8) / rows, 26));
  const x = (k: number) => L + k * c;
  box.innerHTML = `<svg width="${w}" height="${h}" class="hl-svg dy">
    ${v.years.map((y, i) => {
      const y0 = i * block + HEAD, foot = y0 + rows * c;
      const months = MONTHS.map((m, k) => {
        const first = new Date(Date.UTC(y.year, k, 1)), col = column(first), r = Math.min(rows, weekday(first));
        // A step round the first of the month, so months can be told apart.
        const edge = k ? `<path class="dy-edge" d="M${x(col + (r ? 1 : 0))} ${y0}V${y0 + r * c}H${x(col)}V${foot}"/>` : "";
        return `${edge}<text x="${x(col + (r ? 1 : 0)) + 2}" y="${y0 - 5}" class="ax">${m}</text>`;
      }).join("");
      const cells = y.days.map((d, k) => { const t = utc(d.date); return `<rect data-y="${i}" data-d="${k}" x="${(x(column(t)) + 0.5).toFixed(1)}" y="${(y0 + weekday(t) * c + 0.5).toFixed(1)}" width="${(c - 1).toFixed(1)}" height="${(c - 1).toFixed(1)}" fill="${css(shade(d.change, top))}"/>`; }).join("");
      return `<text x="6" y="${y0 + 12}" class="dy-year">${y.year}</text><text x="6" y="${y0 + 27}" class="${t1(y.change)}">${y.change == null ? "" : p1(y.change)}</text>${cells}${months}`;
    }).join("")}</svg><div class="hl-tip"></div>`;
  const svg = box.querySelector<SVGSVGElement>("svg")!, tip = box.querySelector<HTMLElement>(".hl-tip")!;
  svg.onmousemove = (e) => {
    const t = (e.target as SVGElement).dataset, d: YearDay | undefined = v.years[Number(t.y ?? -1)]?.days[Number(t.d)];
    tip.style.display = d ? "block" : "none";
    if (!d) return;
    tip.innerHTML = `<b>${utc(d.date).toLocaleDateString("en-NZ", { timeZone: "UTC", weekday: "short", day: "numeric", month: "short", year: "numeric" })}</b> <span class="${t1(d.change)}">${p1(d.change, 2)}</span> <span class="muted">closed at ${price(d.close)}</span>`;
    const b = svg.getBoundingClientRect(), px = e.clientX - b.left, py = e.clientY - b.top;
    tip.style.left = `${px + 14 + tip.offsetWidth > w ? px - 10 - tip.offsetWidth : px + 14}px`;
    tip.style.top = `${py + 40 > h ? py - 30 : py + 16}px`;
  };
  svg.onmouseleave = () => (tip.style.display = "none");
}

function monthsTable(v: DaysView): string {
  const top = niceTop(v.years.flatMap((y) => y.months.filter((m): m is number => m != null)));
  const cell = (m: number | null, d = 1) => { if (m == null) return `<td class="num muted">—</td>`; const c = shade(m, top); return `<td class="num" style="background:${css(c)};color:${ink(c)}">${(m * 100).toFixed(d)}</td>`; };
  const long = Math.max(...v.seasons.map((s) => s.years));
  return `<table class="t dy-m"><thead><tr><th></th>${MONTHS.map((m) => `<th class="num">${m}</th>`).join("")}<th class="num">YEAR</th></tr></thead><tbody>
    ${v.years.map((y) => `<tr><td><b>${y.year}</b></td>${y.months.map((m) => cell(m)).join("")}<td class="num ${t1(y.change)}"><b>${y.change == null ? "—" : (y.change * 100).toFixed(1)}</b></td></tr>`).join("")}
    <tr class="mk-total"><td title="The average of up to 20 years; the month under way is left out">Usual</td>${v.seasons.map((s) => cell(s.average)).join("")}<td></td></tr>
    <tr><td title="How many of those years the month rose">Rose</td>${v.seasons.map((s) => `<td class="num" title="${s.rose} of ${s.years} years">${s.years ? `${s.rose}/${s.years}` : "—"}</td>`).join("")}<td></td></tr></tbody></table>
    <div class="hl-read muted">Percent. "Usual" is the average of ${long} year${long === 1 ? "" : "s"}. A month that usually rose is a habit of the past, not a promise.</div>`;
}

function yearsTable(v: DaysView): string {
  const one = (d: YearDay | null) => (d ? `<span class="${t1(d.change)}">${p1(d.change)}</span> <span class="muted">${day(d.date).replace(/ \d+$/, "")}</span>` : "—");
  return `<table class="t"><thead><tr><th>YEAR</th><th class="num">CHANGE</th><th class="num">DAYS UP</th><th class="num">BEST DAY</th><th class="num">WORST DAY</th><th class="num" title="From a high to the lowest close after it, inside the year">DEEPEST FALL</th></tr></thead><tbody>
    ${v.years.map((y) => `<tr><td><b>${y.year}</b></td><td class="num ${t1(y.change)}">${p1(y.change)}</td><td class="num">${y.up + y.down ? `${Math.round((y.up / (y.up + y.down)) * 100)}%` : "—"}</td><td class="num">${one(y.best)}</td><td class="num">${one(y.worst)}</td><td class="num">${y.fall ? `<span class="down">${p1(y.fall.change)}</span> <span class="muted">${day(y.fall.from).replace(/ \d+$/, "")} to ${day(y.fall.to).replace(/ \d+$/, "")}</span>` : "—"}</td></tr>`).join("")}</tbody></table>`;
}

export async function renderDays(el: HTMLElement, hooks: DigHooks) {
  el.innerHTML = shell("days", "", "Reading the daily prices…", "Each square is a trading day, coloured by its change from the close before; a column is a week, Monday at the top. Blank squares are holidays or days not traded. Prices only, without dividends.");
  bind(el, hooks, () => renderDays(el, hooks));
  keep(el, ".dg-days", async () => {
    const v = await api.yearDays(D.symbol);
    return () => {
      const now = v.years[0];
      el.querySelector(".mk-sum")!.innerHTML = `<b>${esc(v.name)}</b> ${price(v.price)} <b class="${t1(now?.change)}">${p1(now?.change)}</b> <span class="muted">this year</span>${v.note ? ` <span class="err">⚠ ${esc(v.note.slice(0, 90))}</span>` : ""}`;
      const body = el.querySelector<HTMLElement>(".mk-body")!;
      body.className = "mk-body dy-body";
      body.innerHTML = `<section class="pane"><header><span class="code">DY</span><span class="title">YEAR BY DAY</span><span class="sp"></span>${legend(fullDay(v), "Days")}</header><div class="hl-chart"></div></section>
        <div class="mk-col">${pane("MO", "EACH MONTH", "against the month before", monthsTable(v), "mk-fit")}${pane("YR", "EACH YEAR", "", yearsTable(v))}</div>`;
      const chart = body.querySelector<HTMLElement>(".hl-chart")!, draw = () => { if (chart.isConnected) drawDays(chart, v); };
      draw();
      new ResizeObserver(draw).observe(chart);
      hooks.setStatus(`${v.name}: ${v.years.length} years, day by day.`);
    };
  }, hooks);
}

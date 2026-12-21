// Forecasts on the Company page: the analysts' estimates (this and next quarter, this and next
// year, and how they have been revised), and price scenarios from sliders for revenue growth,
// profit margin and P/E. The sums are in mm-core (forecast.rs); this only draws them.

import { api } from "./api";
import { big, esc, price } from "./fmt";
import type { CompanyPage, CompanyProfile, Estimate, Forecast, ForecastInputs } from "./types";

const pc = (x: number | null | undefined, d = 1) => (x == null || !Number.isFinite(x) ? "—" : `${x > 0 ? "+" : ""}${(x * 100).toFixed(d)}%`);
const plain = (x: number | null | undefined, d = 1) => (x == null || !Number.isFinite(x) ? "—" : `${(x * 100).toFixed(d)}%`);
const tone = (x: number | null | undefined) => (x == null ? "" : x > 0 ? "up" : x < 0 ? "down" : "");
const PERIOD: Record<string, string> = { "0q": "This quarter", "+1q": "Next quarter", "0y": "This year", "+1y": "Next year" };

/** The analysts' estimates table (inside the ANALYSTS box). */
export function estimatesTable(p: CompanyProfile): string {
  const es = (p.estimates ?? []).filter((e) => PERIOD[e.period]);
  if (!es.length) return "";
  const rev = (e: Estimate) => (e.eps != null && e.eps_90d_ago ? e.eps / e.eps_90d_ago - 1 : null);
  const row = (e: Estimate) => {
    const r = rev(e);
    const updown = e.up_30d || e.down_30d ? ` <span class="muted" title="Analysts who raised / cut their estimate in the last 30 days">▲${e.up_30d ?? 0} ▼${e.down_30d ?? 0}</span>` : "";
    return `<tr title="${esc(`Period ending ${e.end ?? "?"}; EPS range ${price(e.eps_low)} to ${price(e.eps_high)} from ${e.eps_analysts ?? "?"} analysts`)}">
      <td>${esc(PERIOD[e.period])}</td><td>${esc(price(e.eps))}</td><td class="${tone(e.eps_growth)}">${pc(e.eps_growth, 0)}</td>
      <td>${e.revenue == null ? "—" : esc(big(e.revenue))}</td><td class="${tone(e.revenue_growth)}">${pc(e.revenue_growth, 0)}</td>
      <td class="${tone(r)}" title="Change in the average EPS estimate over 90 days">${pc(r)}${updown}</td></tr>`;
  };
  return `<div class="co-box"><h4>ANALYSTS' ESTIMATES <span class="muted">average of analysts; earnings per share in ${esc(es[0].currency ?? p.currency ?? "")}</span></h4><table class="co-est"><thead><tr><th>ESTIMATE</th><th>EPS</th><th>vs yr ago</th><th>REVENUE</th><th>vs yr ago</th><th>90d revision</th></tr></thead>
    <tbody>${es.map(row).join("")}</tbody></table></div>`;
}

type Slider = { key: keyof ForecastInputs; label: string; min: number; max: number; step: number; show: (v: number) => string; help: string };
const SLIDERS: Slider[] = [
  { key: "growth", label: "Revenue growth a year", min: -0.2, max: 0.5, step: 0.005, show: (v) => plain(v), help: "Middle case. Low is 5 points less, high 5 points more." },
  { key: "margin", label: "Profit margin at the end", min: -0.2, max: 0.6, step: 0.005, show: (v) => plain(v), help: "Net profit as a share of revenue. Low is 15% lower, high 15% higher." },
  { key: "pe", label: "P/E at the end", min: 5, max: 60, step: 0.5, show: (v) => v.toFixed(1), help: "What the market pays for a year's profit. Low is 25% lower, high 25% higher." },
  { key: "years", label: "Years ahead", min: 1, max: 10, step: 1, show: (v) => String(v), help: "Margin and P/E move evenly from today's to the end value." },
  { key: "dilution", label: "New shares a year", min: -0.05, max: 0.1, step: 0.0025, show: (v) => pc(v), help: "From the share count history; negative = buy-backs." },
];

function fanSvg(f: Forecast, start: number, years: number): string {
  const all = f.cases.flatMap((c) => c.path).concat(start);
  const hi = Math.max(...all) * 1.05, lo = Math.min(0, Math.min(...all) * 0.95);
  const W = 1000, H = 190, x = (i: number) => 40 + (i / years) * (W - 120), y = (v: number) => H - 18 - ((v - lo) / (hi - lo || 1)) * (H - 30);
  const line = (path: number[]) => [start, ...path].map((v, i) => `${i ? "L" : "M"}${x(i).toFixed(1)},${y(v).toFixed(1)}`).join("");
  const low = f.cases.find((c) => c.name === "low"), high = f.cases.find((c) => c.name === "high");
  const band = low && high ? `<path class="fc-band" d="${line(high.path)}${[...low.path].reverse().map((v, i) => `L${x(years - i).toFixed(1)},${y(v).toFixed(1)}`).join("")}L${x(0)},${y(start)}Z"/>` : "";
  const labels = f.cases.map((c) => `<text x="${x(years) + 6}" y="${y(c.price) + 4}" class="fc-l ${c.name}">${esc(price(c.price))}</text>`).join("");
  const ticks = Array.from({ length: years + 1 }, (_, i) => `<text x="${x(i)}" y="${H - 3}" class="fc-t">${i ? `+${i}y` : "now"}</text>`).join("");
  return `<svg class="fc-svg" viewBox="0 0 ${W} ${H}"><line x1="${x(0)}" x2="${x(years)}" y1="${y(start)}" y2="${y(start)}" class="fc-now"/>${band}
    ${f.cases.map((c) => `<path class="fc-line ${c.name}" d="${line(c.path)}"/>`).join("")}${labels}${ticks}</svg>`;
}

/** The PRICE SCENARIOS box: sliders, a fan of three price paths and their table. */
export function scenarioBox(el: HTMLElement, page: CompanyPage, setStatus: (m: string) => void) {
  const start = page.forecast;
  if (!start) {
    el.innerHTML = `<h4>PRICE SCENARIOS</h4><div class="muted">Needs a share price and a year of revenue figures.</div>`;
    return;
  }
  const key = `mm.fc.${page.symbol}`;
  let saved: Partial<ForecastInputs> = {};
  try { saved = JSON.parse(localStorage.getItem(key) ?? "{}"); } catch { /* ignore */ }
  const inputs: ForecastInputs = { ...start.inputs, ...saved, price: start.inputs.price, revenue: start.inputs.revenue, value_now: start.inputs.value_now };
  const cur = page.quote?.currency ?? page.profile?.currency ?? "";
  el.innerHTML = `<h4>PRICE SCENARIOS <span class="muted">what the price could be if…</span><span class="sp"></span><button class="fc-reset" title="Back to the starting values">RESET</button></h4>
    <div class="fc-grid"><div class="fc-sliders">${SLIDERS.map((s) => `<label title="${esc(s.help)}"><span>${esc(s.label)}</span><input type="range" data-k="${s.key}" min="${s.min}" max="${s.max}" step="${s.step}"><b data-v="${s.key}"></b></label>`).join("")}
      <div class="muted fc-basis">${start.basis.map(esc).join("<br>")}<br>Revenue ${esc(big(start.inputs.revenue))} last year; today ${esc(price(start.inputs.price))} ${esc(cur)}.</div></div>
      <div class="fc-out"><div class="fc-chart"></div><table class="fc-table"></table><div class="fc-implied muted"></div></div></div>
    <div class="muted fc-warn">A simple model, not advice: dividends are left out, and real results rarely follow a straight line.</div>`;
  const draw = async () => {
    for (const s of SLIDERS) {
      const input = el.querySelector<HTMLInputElement>(`input[data-k="${s.key}"]`)!;
      input.value = String(inputs[s.key]);
      el.querySelector<HTMLElement>(`[data-v="${s.key}"]`)!.textContent = s.show(inputs[s.key] as number);
    }
    let f: Forecast;
    try { f = await api.forecast(inputs); } catch (e) { setStatus(String(e)); return; }
    el.querySelector<HTMLElement>(".fc-chart")!.innerHTML = f.cases.length ? fanSvg(f, inputs.price, inputs.years) : `<div class="muted">No scenario from these figures.</div>`;
    const NAME: Record<string, string> = { low: "Low", mid: "Middle", high: "High" };
    el.querySelector<HTMLElement>(".fc-table")!.innerHTML = `<thead><tr><th>CASE</th><th>GROWTH</th><th>MARGIN</th><th>P/E</th><th>PROFIT</th><th>PRICE IN ${inputs.years}Y</th><th>A YEAR</th></tr></thead><tbody>
      ${f.cases.map((c) => `<tr class="${c.name}"><td>${NAME[c.name]}</td><td>${plain(c.growth)}</td><td>${plain(c.margin)}</td><td>${c.pe.toFixed(1)}</td><td>${esc(big(c.profit))}</td><td><b>${esc(price(c.price))}</b></td><td class="${tone(c.yearly)}">${pc(c.yearly)}</td></tr>`).join("")}</tbody>`;
    const g0 = f.growth_for_0, g10 = f.growth_for_10;
    el.querySelector<HTMLElement>(".fc-implied")!.innerHTML = g0 == null && g10 == null ? "" :
      `With the middle margin and P/E, today's price needs revenue growth of <b>${plain(g0)}</b> a year to hold its value and <b>${plain(g10)}</b> to return 10% a year.`;
  };
  el.querySelectorAll<HTMLInputElement>("input[data-k]").forEach((input) => (input.oninput = () => {
    const k = input.dataset.k as keyof ForecastInputs;
    (inputs as unknown as Record<string, number>)[k] = Number(input.value);
    const { growth, margin, pe, years, dilution } = inputs;
    localStorage.setItem(key, JSON.stringify({ growth, margin, pe, years, dilution }));
    draw();
  }));
  el.querySelector<HTMLButtonElement>(".fc-reset")!.onclick = () => { localStorage.removeItem(key); Object.assign(inputs, start.inputs); draw(); };
  draw();
}

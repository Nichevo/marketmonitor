// The value map (VALUE): a dot for each company, by its price against its profit over the last 12
// months (up) and how much higher analysts expect that profit to be in the next financial year
// (right). Cheap and growing is the bottom right corner.

import { api } from "./api";
import { esc, price } from "./fmt";
import { M, bare, bindToolbar, foot, keep, names, p1, share, toolbar } from "./markets";
import type { Hooks } from "./markets";
import type { MarketView, MemberRow } from "./types";

interface Dot { m: MemberRow; pe: number; growth: number; x: number; y: number; r: number; off: boolean }

const L = 46, R = 14, T = 12, B = 34;
const at = (sorted: number[], q: number) => sorted[Math.min(sorted.length - 1, Math.max(0, Math.round(q * (sorted.length - 1))))];
const middle = (a: number[]) => { const s = [...a].sort((x, y) => x - y); return s.length ? (s[Math.floor((s.length - 1) / 2)] + s[Math.ceil((s.length - 1) / 2)]) / 2 : 0; };
const has = (m: MemberRow) => m.pe != null && m.pe > 0 && rise(m) != null;

/** Profit a share behind a P/E, in the share's own currency. */
const profit = (m: MemberRow, pe: number | null) => { const x = m.price != null && pe ? m.price / pe : null; return x != null && x >= 0.1 && x < 1 ? x.toFixed(2) : price(x); };
/** What GROWTH starts from: the last 12 months, or this financial year's forecast. */
let from: "past" | "year" = localStorage.getItem("mm.value.from") === "year" ? "year" : "past";
const rise = (m: MemberRow) => (from === "year" ? m.growth_year : m.growth);
/** The profit a share that GROWTH starts from. */
const start = (m: MemberRow) => (from === "past" ? profit(m, m.pe) : profit(m, m.forward_pe && rise(m) != null ? m.forward_pe * (1 + rise(m)!) : null));
/** What the two figures compare, said on the page itself. */
const how = () => `<div class="vm-how"><span><b>P/E</b> = today's price ÷ profit per share over the <b>last 12 months</b>.</span>
  <span class="vm-from"><b>GROWTH</b> to <b>next financial year</b> from ${[["past", "LAST 12 MONTHS"], ["year", "THIS FINANCIAL YEAR"]].map(([k, n]) => `<button class="tool ${k === from ? "on" : ""}" data-from="${k}">${n}</button>`).join("")}</span>
  <span>${from === "past" ? "Profit per share analysts expect in the next financial year (the one after the year under way) against the last 12 months as reported. That is one to two years ahead, not a yearly rate." : "Profit per share analysts expect in the next financial year against what they expect for the year under way. That is a one-year rate, with one-off costs usually left out of both."}</span></div>`;

/** The middle company's P/E and growth, and the companies on the cheap, growing side of both. */
function read(v: MarketView) {
  const all = v.members.filter(has), pe = middle(all.map((m) => m.pe!)), growth = middle(all.map((m) => rise(m)!));
  // Growing means growing at all, also where the middle company is shrinking.
  const corner = all.filter((m) => m.pe! < pe && rise(m)! > Math.max(0, growth));
  return { all, pe, growth, corner };
}

function drawValue(box: HTMLElement, v: MarketView, watched: Set<string>, hooks: Hooks) {
  const { all, pe, growth, corner } = read(v);
  if (all.length < 3) { box.innerHTML = `<div class="empty">Too few companies here have a P/E and an earnings forecast.</div>`; return; }
  const w = Math.max(360, box.clientWidth), h = Math.max(260, box.clientHeight), good = new Set(corner);
  const pes = all.map((m) => m.pe!).sort((a, b) => a - b), gs = all.map((m) => rise(m)!).sort((a, b) => a - b);
  // The wildest few in a hundred sit on the edge, so they don't squash the rest.
  const lo = Math.max(1, at(pes, 0.01) * 0.9), hi = at(pes, 0.97) * 1.1, pad = (at(gs, 0.95) - at(gs, 0.03)) * 0.05 + 0.005;
  const g0 = Math.min(0, at(gs, 0.03)) - pad, g1 = Math.max(0.05, at(gs, 0.95)) + pad;
  const x = (g: number) => L + ((Math.min(g1, Math.max(g0, g)) - g0) / (g1 - g0)) * (w - L - R);
  // A P/E of 10 against 20 matters as much as 20 against 40, so equal steps are equal ratios.
  const y = (p: number) => T + (1 - Math.log(Math.min(hi, Math.max(lo, p)) / lo) / Math.log(hi / lo)) * (h - T - B);
  const top = Math.max(...all.map((m) => m.weight), 1e-9);
  const dots: Dot[] = all.map((m) => ({ m, pe: m.pe!, growth: rise(m)!, x: x(rise(m)!), y: y(m.pe!), r: 3 + Math.sqrt(m.weight / top) * 13, off: m.pe! < lo || m.pe! > hi || rise(m)! < g0 || rise(m)! > g1 })).sort((a, b) => b.r - a.r);
  const on = (d: Dot) => !M.only || d.m.sector === M.only;
  const raw = (g1 - g0) / 7, ten = 10 ** Math.floor(Math.log10(raw)), by = [1, 2, 5, 10].map((k) => k * ten).find((k) => k >= raw)!;
  const gt: number[] = [];
  for (let i = Math.ceil(g0 / by); i * by <= g1; i++) gt.push(i * by);
  const pt = [2, 3, 5, 7, 10, 15, 20, 30, 50, 70, 100, 150, 200].filter((p) => p > lo && p < hi);
  // Names where there is room: watched shares, then the cheap and growing, then the biggest.
  const taken: [number, number, number][] = [[w - R - 100, w - R, y(pe) - 7]], labels: string[] = [];
  const rank = (d: Dot) => (watched.has(d.m.symbol) ? 0 : good.has(d.m) ? 1 : 2);
  for (const d of dots.filter(on).sort((a, b) => rank(a) - rank(b) || b.r - a.r)) {
    const t = bare(d.m.symbol), tw = t.length * 6.1, left = d.x + d.r + tw + 6 > w - R, a = left ? d.x - d.r - 3 - tw : d.x + d.r + 3;
    if (taken.some(([p, q, ty]) => a < q && a + tw > p && Math.abs(ty - d.y) < 11) || dots.some((o) => o !== d && on(o) && o.x + o.r > a && o.x - o.r < a + tw && Math.abs(o.y - d.y) < o.r + 4)) continue;
    taken.push([a, a + tw, d.y]);
    labels.push(`<text x="${a.toFixed(1)}" y="${(d.y + 3.5).toFixed(1)}" class="sw-lab ${watched.has(d.m.symbol) ? "sw-mine" : ""}">${esc(t)}</text>`);
  }
  const gx = x(Math.max(0, growth)), my = y(pe);
  box.innerHTML = `<svg width="${w}" height="${h}" class="hl-svg vm">
    <rect x="${gx}" y="${my}" width="${w - R - gx}" height="${h - B - my}" class="vm-good"/>
    ${pt.map((p) => `<line x1="${L}" x2="${w - R}" y1="${y(p)}" y2="${y(p)}" class="sw-grid"/><text x="${L - 6}" y="${y(p) + 4}" text-anchor="end" class="ax">${p}</text>`).join("")}
    ${gt.map((g) => `<line x1="${x(g)}" x2="${x(g)}" y1="${T}" y2="${h - B}" class="${Math.abs(g) < 1e-9 ? "sw-zero" : "sw-grid"}"/><text x="${x(g)}" y="${h - B + 13}" text-anchor="middle" class="ax">${Math.abs(g) < 1e-9 ? "0" : p1(g, 0)}</text>`).join("")}
    <line x1="${L}" x2="${w - R}" y1="${my}" y2="${my}" class="sw-index"/><line x1="${x(growth)}" x2="${x(growth)}" y1="${T}" y2="${h - B}" class="sw-index"/>
    ${dots.map((d) => `<circle class="vm-dot ${good.has(d.m) ? "good" : ""} ${watched.has(d.m.symbol) ? "mine" : ""} ${on(d) ? "" : "dim"} ${d.off ? "off" : ""}" data-s="${esc(d.m.symbol)}" cx="${d.x.toFixed(1)}" cy="${d.y.toFixed(1)}" r="${d.r.toFixed(1)}"/>`).join("")}${labels.join("")}
    <text x="${L + 6}" y="${T + 12}" class="vm-zone">DEAR, NOT GROWING MUCH</text><text x="${w - R - 6}" y="${T + 12}" text-anchor="end" class="vm-zone">DEAR, GROWING</text>
    <text x="${L + 6}" y="${h - B - 8}" class="vm-zone">CHEAP, NOT GROWING MUCH</text><text x="${w - R - 6}" y="${h - B - 8}" text-anchor="end" class="vm-zone good">CHEAP AND GROWING</text>
    <text x="${w - R - 4}" y="${my - 4}" text-anchor="end" class="sw-ilab">middle P/E ${pe.toFixed(1)}</text>
    <text x="${(L + w - R) / 2}" y="${h - 5}" text-anchor="middle" class="ax">growth: profit expected next financial year against ${from === "past" ? "the last 12 months" : "this financial year"} →</text><text x="11" y="${(T + h - B) / 2}" transform="rotate(-90 11 ${(T + h - B) / 2})" text-anchor="middle" class="ax">P/E: price against profit over the last 12 months →</text>
    <circle class="sw-at" r="0"/></svg><div class="hl-tip"></div>`;
  const svg = box.querySelector<SVGSVGElement>("svg")!, tip = box.querySelector<HTMLElement>(".hl-tip")!, ring = box.querySelector<SVGCircleElement>(".sw-at")!;
  const find = (e: MouseEvent) => {
    const b = svg.getBoundingClientRect(), px = e.clientX - b.left, py = e.clientY - b.top;
    let best: Dot | null = null, gap = 6;
    // The smallest dot under the pointer, which may lie on a bigger one.
    for (const d of dots) { const g = Math.hypot(d.x - px, d.y - py) - d.r; if (on(d) && (g < gap || (g < 0 && best && d.r < best.r))) { gap = Math.min(gap, g); best = d; } }
    return best;
  };
  svg.onmousemove = (e) => {
    const d = find(e);
    svg.style.cursor = d ? "pointer" : "";
    tip.style.display = d ? "block" : "none";
    ring.setAttribute("r", d ? String(d.r + 2.5) : "0");
    if (!d) return;
    ring.setAttribute("cx", String(d.x)); ring.setAttribute("cy", String(d.y));
    tip.innerHTML = `<b>${esc(d.m.symbol)}</b> ${esc(d.m.name)}<div>P/E ${d.pe.toFixed(1)} · growth ${p1(d.growth, 0)} · ${share(d.m.weight)} of the index</div><div>Profit per share: ${start(d.m)} ${from === "past" ? "in the last 12 months" : "expected this financial year"}, ${profit(d.m, d.m.forward_pe)} ${from === "past" ? "expected " : ""}next financial year</div><div class="muted">${esc(d.m.sector)}${d.off ? " · off the scale, drawn at the edge" : ""}</div>`;
    tip.style.left = `${Math.max(4, Math.min(d.x + d.r + 8, w - tip.offsetWidth - 6))}px`;
    tip.style.top = `${d.y + d.r + 8 + tip.offsetHeight > h ? d.y - d.r - 8 - tip.offsetHeight : d.y + d.r + 8}px`;
  };
  svg.onmouseleave = () => { tip.style.display = "none"; ring.setAttribute("r", "0"); };
  svg.onclick = (e) => { const d = find(e); if (d) hooks.openSymbol(d.m.symbol); };
}

function cornerTable(v: MarketView): string {
  const rows = read(v).corner.filter((m) => !M.only || m.sector === M.only).map((m) => ({ m, each: m.pe! / (rise(m)! * 100) })).sort((a, b) => a.each - b.each);
  if (!rows.length) return `<div class="empty">None${M.only ? ` in ${esc(M.only)}` : ""}.</div>`;
  return `<table class="t"><thead><tr><th>SYM</th><th>COMPANY</th>${from === "past" ? `<th class="num" title="Profit per share over the last 12 months, as the company reported it, in the share's own currency">PROFIT 12M</th>` : `<th class="num" title="Profit per share analysts expect in the financial year under way, in the share's own currency">THIS FIN. YEAR</th>`}<th class="num" title="Profit per share analysts expect in the next financial year, the one after the year under way">NEXT FIN. YEAR</th><th class="num" title="The rise from the first figure to the second">GROWTH</th><th class="num" title="Today's price against profit per share over the last 12 months">P/E</th><th class="num" title="P/E for each point of growth: lower is cheaper for the growth. ${from === "past" ? "Like a PEG, but lower, since this growth covers more than a year" : "Often called PEG"}">P/E ÷ GROWTH</th></tr></thead><tbody>
    ${rows.map(({ m, each }) => `<tr class="click" data-s="${esc(m.symbol)}" title="${esc(m.name)}, ${esc(m.sector)}. Click for its chart; right-click for more"><td><b>${esc(bare(m.symbol))}</b></td><td class="name">${esc(m.name)}</td><td class="num">${start(m)}</td><td class="num">${profit(m, m.forward_pe)}</td><td class="num">${p1(rise(m), 0)}</td><td class="num">${m.pe!.toFixed(1)}</td><td class="num">${each.toFixed(2)}</td></tr>`).join("")}</tbody></table>`;
}

export async function renderValuePage(el: HTMLElement, hooks: Hooks) {
  const list = await names();
  el.innerHTML = `<div class="cg-page mk-page vm-page">${toolbar("value", list, false)}${how()}
    <div class="mk-body mk-swarm"><div class="empty">Loading the companies… The first time takes up to half a minute.</div></div><div class="cg-foot muted"></div></div>`;
  const again = () => renderValuePage(el, hooks);
  bindToolbar(el, hooks, again);
  el.querySelectorAll<HTMLButtonElement>("[data-from]").forEach((b) => (b.onclick = () => { from = b.dataset.from as typeof from; localStorage.setItem("mm.value.from", from); again(); }));
  keep(el, ".vm-page", async () => {
    const [v, lists] = await Promise.all([api.marketView(M.market, "1D"), api.watchlists().catch(() => [])]);
    const watched = new Set(lists.flatMap((l) => l.items.map((i) => i.symbol)));
    return () => {
      if (M.only && !v.sectors.some((s) => s.sector === M.only)) M.only = "";
      const { all, pe, growth, corner } = read(v), out = v.members.length - all.length;
      el.querySelector(".mk-sum")!.innerHTML = `<b>${esc(v.label)}</b> <span class="muted">middle company:</span> P/E ${pe ? pe.toFixed(1) : "—"}, <span class="muted">growth</span> ${p1(growth, 0)}`;
      el.querySelector(".cg-foot")!.innerHTML = `${from === "past" ? "Very large growth often means the last 12 months were poor, or held one-off costs: they count profit as reported, while analysts usually leave one-offs out. " : "Very large growth often means this year is a poor one. P/E still uses the last 12 months as reported, one-off costs included. "}${out ? `${out} companies have no P/E (they lost money over the last 12 months) or no ${from === "past" ? "forecast" : "profit forecast for both years"} and are left out. ` : ""}Cheap can be cheap for a reason. ${foot(v)}`;
      const body = el.querySelector<HTMLElement>(".mk-body")!;
      body.innerHTML = `<section class="pane"><header><span class="code">VM</span><span class="title">${esc(v.label.toUpperCase())} VALUE MAP</span><select class="vm-sec"><option value="">Every sector</option>${v.sectors.map((s) => `<option ${s.sector === M.only ? "selected" : ""}>${esc(s.sector)}</option>`).join("")}</select><span class="sp"></span><span class="muted">bigger dot = more weight${watched.size ? " · black ring = on a watchlist" : ""} · dashed = the middle company</span></header><div class="hl-chart"></div></section>
        <section class="pane"><header><span class="code">CG</span><span class="title">CHEAP AND GROWING</span><span class="muted vm-n"></span><span class="sp"></span><span class="muted">cheapest for their growth first</span></header><div class="body vm-list" data-keep="corner"></div></section>`;
      const chart = body.querySelector<HTMLElement>(".hl-chart")!;
      const draw = () => { if (chart.isConnected) drawValue(chart, v, watched, hooks); };
      const fill = () => {
        const box = body.querySelector<HTMLElement>(".vm-list")!;
        box.innerHTML = cornerTable(v);
        body.querySelector(".vm-n")!.textContent = String(box.querySelectorAll("tr[data-s]").length);
        box.querySelectorAll<HTMLElement>("tr[data-s]").forEach((r) => (r.onclick = () => hooks.openSymbol(r.dataset.s!)));
      };
      body.querySelector<HTMLSelectElement>(".vm-sec")!.onchange = (e) => { M.only = (e.target as HTMLSelectElement).value; draw(); fill(); };
      draw();
      fill();
      new ResizeObserver(draw).observe(chart);
      hooks.setStatus(`${v.label}: ${corner.length} companies cost less than the middle one and their profit is expected to rise more.`);
    };
  }, hooks);
}

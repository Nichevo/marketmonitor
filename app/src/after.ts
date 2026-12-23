// "What happened next" (command AFTER): pick a kind of event (a Congress member's disclosed buy,
// results that beat, an announcement, a chart signal, a news story) and see what the share
// usually did over the next week, month, 3 months, 6 months and year against its market.
// Every figure shows how many cases it rests on, and says "too few" or "no clear link" when
// the result could be chance. Past patterns, not predictions.

import { api } from "./api";
import { ago, esc, pct } from "./fmt";
import type { AfterPath, AfterRow, AfterStat, AfterView } from "./types";

type Hooks = { openSymbol: (s: string) => void; setStatus: (m: string) => void };

const A = {
  watched: localStorage.getItem("mm.af.watched") === "1",
  days: Number(localStorage.getItem("mm.af.days") ?? 0),
  h: Number(localStorage.getItem("mm.af.h") ?? 1),
  family: localStorage.getItem("mm.af.family") ?? "cg-buy-filed",
  tag: "",
};
const save = () => {
  localStorage.setItem("mm.af.watched", A.watched ? "1" : "0");
  localStorage.setItem("mm.af.days", String(A.days));
  localStorage.setItem("mm.af.h", String(A.h));
  localStorage.setItem("mm.af.family", A.family);
};

const pc = (x: number | null | undefined, d = 1) => pct(x == null ? null : x * 100, d);
const tone = (x: number | null | undefined) => (x == null ? "" : x > 0 ? "up" : x < 0 ? "down" : "");
const verdictCell = (s: AfterStat | undefined) => {
  if (!s || s.n === 0) return `<span class="muted">not yet</span>`;
  const cls = s.verdict === "better than the market" ? "up" : s.verdict === "worse than the market" ? "down" : "muted";
  return `<span class="${cls}" title="${esc(s.verdict)}">${esc(s.verdict.replace(" than the market", ""))}</span>`;
};
/** A median cell, faded when there are too few cases or no clear link. */
const medCell = (s: AfterStat | undefined) => {
  if (!s || s.n === 0) return `<td class="num muted">—</td>`;
  const weak = s.verdict === "too few" || s.verdict === "no clear link";
  return `<td class="num ${tone(s.median)} ${weak ? "af-weak" : ""}" title="${s.n} cases · typical ${pc(s.median)} · average ${pc(s.mean)} · beat the market ${(s.beat * 100).toFixed(0)}% of the time · ${esc(s.verdict)}">${pc(s.median)}</td>`;
};

function pathChart(p: AfterPath | null): string {
  if (!p || p.days.length < 2) return `<div class="empty">Not enough cases yet for a path.</div>`;
  const W = 600, H = 200, L = 44, B = 18;
  const all = [...p.q25, ...p.q75, ...p.mean, 0];
  const lo = Math.min(...all), hi = Math.max(...all);
  const span = hi - lo || 0.01;
  const x = (d: number) => L + (d / p.days[p.days.length - 1]) * (W - L - 6);
  const y = (v: number) => 6 + (1 - (v - lo) / span) * (H - B - 12);
  const line = (vs: number[]) => vs.map((v, i) => `${i ? "L" : "M"}${x(p.days[i]).toFixed(1)},${y(v).toFixed(1)}`).join("");
  const band = `${line(p.q75)}${p.q25.map((v, i) => [i, v] as const).reverse().map(([i, v]) => `L${x(p.days[i]).toFixed(1)},${y(v).toFixed(1)}`).join("")}Z`;
  const ticks = [lo, (lo + hi) / 2, hi].map((v) => `<text x="${L - 4}" y="${y(v) + 3}" text-anchor="end" class="cg-ax">${pc(v, 0)}</text>`).join("");
  const dticks = [0, 21, 63, 126].filter((d) => d <= p.days[p.days.length - 1]).map((d) => `<text x="${x(d)}" y="${H - 4}" text-anchor="middle" class="cg-ax">${d === 0 ? "start" : d === 21 ? "1M" : d === 63 ? "3M" : "6M"}</text>`).join("");
  return `<svg class="af-path" viewBox="0 0 ${W} ${H}">
    <path d="${band}" fill="rgba(29,78,216,0.12)"/>
    <line x1="${L}" x2="${W - 6}" y1="${y(0)}" y2="${y(0)}" stroke="#5b6470" stroke-dasharray="3 3"/>
    <path d="${line(p.mean)}" fill="none" stroke="#a16207" stroke-width="1.2" stroke-dasharray="4 2"/>
    <path d="${line(p.median)}" fill="none" stroke="#1d4ed8" stroke-width="2"/>
    ${ticks}${dticks}
    <text x="${L + 4}" y="14" class="cg-ax">— typical (median) · - - average · band: middle half of cases · against the market</text>
  </svg>`;
}

let seq = 0;

export async function renderAfter(el: HTMLElement, hooks: Hooks) {
  const my = ++seq;
  let v: AfterView;
  try { v = await api.after({ watched: A.watched, days: A.days, family: A.family }); } catch (e) { hooks.setStatus(`What happened next: ${e}`); return; }
  if (my !== seq) return;
  const H = v.horizons;
  const reload = () => renderAfter(el, hooks);

  // Kinds of event, by group.
  const groups = new Map<string, AfterRow[]>();
  for (const r of v.rows) groups.set(r.family.group, [...(groups.get(r.family.group) ?? []), r]);
  const table = [...groups.entries()]
    .map(([g, rows]) => `<tr class="grp"><td colspan="${H.length + 3}">${esc(g)}</td></tr>` + rows
      .sort((a, b) => (b.stats[A.h]?.median ?? -9) - (a.stats[A.h]?.median ?? -9))
      .map((r) => `<tr class="af-row ${r.family.id === A.family ? "sel" : ""}" data-f="${esc(r.family.id)}"><td>${esc(r.family.name)}</td><td class="num">${r.n.toLocaleString()}</td>${r.stats.map(medCell).join("")}<td>${verdictCell(r.stats[A.h])}</td></tr>`)
      .join(""))
    .join("");

  const sel = v.rows.find((r) => r.family.id === A.family);
  const tags = v.breakdown.map(([k]) => k);
  if (!tags.includes(A.tag)) A.tag = tags.find((t) => t !== "Share") ?? tags[0] ?? "";
  const bd = v.breakdown.find(([k]) => k === A.tag)?.[1] ?? [];
  const detail = sel
    ? `<div class="af-title"><b>${esc(sel.family.name)}</b> <span class="muted">${esc(sel.family.group)} · ${esc(sel.family.about)}</span></div>
      <table class="t af-stats"><thead><tr><th></th>${H.map((h) => `<th class="num">${h}</th>`).join("")}</tr></thead><tbody>
        <tr><td class="muted">Cases</td>${sel.stats.map((s) => `<td class="num">${s.n || "—"}</td>`).join("")}</tr>
        <tr><td class="muted">Typical vs market</td>${sel.stats.map(medCell).join("")}</tr>
        <tr><td class="muted">Average vs market</td>${sel.stats.map((s) => `<td class="num ${tone(s.mean)}">${s.n ? pc(s.mean) : "—"}</td>`).join("")}</tr>
        <tr><td class="muted">Beat the market</td>${sel.stats.map((s) => `<td class="num">${s.n ? (s.beat * 100).toFixed(0) + "%" : "—"}</td>`).join("")}</tr>
        <tr><td class="muted">Share rose</td>${sel.stats.map((s) => `<td class="num">${s.n ? (s.rose * 100).toFixed(0) + "%" : "—"}</td>`).join("")}</tr>
        <tr><td class="muted">Verdict</td>${sel.stats.map((s) => `<td class="num">${verdictCell(s)}</td>`).join("")}</tr>
      </tbody></table>
      ${pathChart(v.path)}
      <div class="af-tags">BY ${tags.map((t) => `<button class="tool af-tag ${t === A.tag ? "on" : ""}" data-t="${esc(t)}">${esc(t.toUpperCase())}</button>`).join("")}</div>
      <table class="t af-bd"><thead><tr><th>${esc(A.tag)}</th><th class="num">CASES</th>${H.map((h) => `<th class="num">${h}</th>`).join("")}<th>${H[A.h]}</th></tr></thead><tbody>
        ${bd.map((g) => `<tr ${A.tag === "Share" ? `class="af-sym" data-s="${esc(g.value)}"` : ""}><td>${esc(g.value)}</td><td class="num">${g.n}</td>${g.stats.map(medCell).join("")}<td>${verdictCell(g.stats[A.h])}</td></tr>`).join("")}
      </tbody></table>
      <div class="af-sub">LATEST CASES <span class="muted">(change against the market; double-click to open the chart)</span></div>
      <table class="t af-cases"><thead><tr><th>DATE</th><th>SYM</th><th>WHAT</th>${H.map((h) => `<th class="num">${h}</th>`).join("")}</tr></thead><tbody>
        ${v.cases.map((c) => `<tr data-s="${esc(c.symbol)}"><td>${esc(c.date)}</td><td><b>${esc(c.symbol)}</b></td><td class="muted af-what">${esc(c.detail)}</td>${c.ex.map((x) => `<td class="num ${tone(x)}">${x == null ? `<span class="muted">not yet</span>` : pc(x)}</td>`).join("")}</tr>`).join("")}
      </tbody></table>`
    : `<div class="empty">Pick a kind of event on the left.</div>`;

  const st = v.status;
  const statusBits = [
    st.built_at ? `${st.cases.toLocaleString()} events measured ${ago(st.built_at)}` : "Measuring for the first time…",
    st.waiting ? `${st.waiting.toLocaleString()} shares' prices still downloading` : "",
    st.missing ? `${st.missing} shares with no price history (delisted or renamed), left out` : "",
    st.sec_error ? `<span class="err" title="${esc(st.sec_error)}">⚠ ${esc(st.sec_error.slice(0, 70))}</span>` : "",
  ].filter(Boolean).join(" · ");

  el.innerHTML = `<div class="af-page">
    <div class="cg-bar">
      <span class="code">AN</span><b>WHAT HAPPENED NEXT</b><span class="muted">what shares did after each kind of event, against their market</span>
      <span class="sp"></span>
      <button class="tool af-w ${A.watched ? "" : "on"}" data-w="0">ALL SHARES</button><button class="tool af-w ${A.watched ? "on" : ""}" data-w="1">WATCHLIST</button>
      <span class="sep"></span>
      ${([["3Y", 1096], ["10Y", 3653], ["ALL", 0]] as [string, number][]).map(([l, d]) => `<button class="tool af-d ${A.days === d ? "on" : ""}" data-d="${d}">${l}</button>`).join("")}
      <span class="sep"></span>
      <span class="muted">SORT BY</span>${H.map((h, i) => `<button class="tool af-h ${A.h === i ? "on" : ""}" data-h="${i}">${h}</button>`).join("")}
    </div>
    <div class="af-body">
      <section class="pane"><header><span class="code">EV</span><span class="title">KINDS OF EVENT</span><span class="sp"></span><span class="muted">typical change against the market</span></header>
        <div class="body"><table class="t af-list"><thead><tr><th>EVENT</th><th class="num">CASES</th>${H.map((h) => `<th class="num">${h}</th>`).join("")}<th>AT ${H[A.h]}</th></tr></thead><tbody>${table || `<tr><td colspan="9" class="muted">${st.built_at ? "No events yet." : "Measuring… (the first time takes a few minutes after prices download)"}</td></tr>`}</tbody></table></div></section>
      <section class="pane"><header><span class="code">DT</span><span class="title">DETAIL</span></header><div class="body af-detail">${detail}</div></section>
    </div>
    <div class="cg-foot muted">${statusBits} · Typical = median. Faded figures rest on fewer than 30 cases or could easily be chance (no clear link). Past patterns, not predictions; shares that later disappeared are left out, which flatters results.</div>
  </div>`;

  el.querySelectorAll<HTMLButtonElement>(".af-w").forEach((b) => (b.onclick = () => { A.watched = b.dataset.w === "1"; save(); reload(); }));
  el.querySelectorAll<HTMLButtonElement>(".af-d").forEach((b) => (b.onclick = () => { A.days = Number(b.dataset.d); save(); reload(); }));
  el.querySelectorAll<HTMLButtonElement>(".af-h").forEach((b) => (b.onclick = () => { A.h = Number(b.dataset.h); save(); reload(); }));
  el.querySelectorAll<HTMLElement>(".af-row").forEach((r) => (r.onclick = () => { A.family = r.dataset.f!; save(); reload(); }));
  el.querySelectorAll<HTMLButtonElement>(".af-tag").forEach((b) => (b.onclick = () => { A.tag = b.dataset.t!; reload(); }));
  el.querySelectorAll<HTMLElement>(".af-cases tr[data-s], .af-sym").forEach((r) => (r.ondblclick = () => hooks.openSymbol(r.dataset.s!)));
  hooks.setStatus("What happened next: click a kind of event for its detail.");
}

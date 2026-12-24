// Market models: the REGIME box on the workspace (calm / normal / stressed markets from a hidden
// Markov model), and the RISK page with changing correlations between the shares in a list
// (DCC-GARCH) and suggested mixes of them (Markowitz, Black-Litterman). All computed on this PC
// from saved daily prices. Suggestions, not advice.

import { api } from "./api";
import { esc } from "./fmt";
import type { CorrView, MixView, RegimeRead, VsView } from "./types";

type Hooks = { openSymbol: (s: string) => void; setStatus: (m: string) => void };
type List = { id: number; name: string; symbols: string[] };

const STATE = ["CALM", "NORMAL", "STRESSED"];
const STATE_CLS = ["rg-calm", "rg-norm", "rg-stress"];
const STATE_COL = ["#0a7a3d", "#9aa1aa", "#c2410c"];
const pc = (x: number | null | undefined, d = 0) => (x == null || !isFinite(x) ? "—" : `${x > 0 ? "+" : ""}${(x * 100).toFixed(d)}%`);
const pl = (x: number | null | undefined, d = 0) => (x == null || !isFinite(x) ? "—" : `${(x * 100).toFixed(d)}%`);
const dayStr = (d: number) => new Date(d * 86400000).toISOString().slice(0, 10);

// ── REGIME box ─────────────────────────────────────────────────────────────

export async function renderRegimeBox(pane: HTMLElement, hooks: Hooks) {
  const body = pane.querySelector<HTMLElement>(".body")!;
  // The models are fitted anew after a day's prices came in, which can take some seconds.
  if (!body.childElementCount) body.innerHTML = `<div class="empty">Working out the mood of each market…</div>`;
  let rs: RegimeRead[];
  try { rs = await api.regimes(); } catch { body.innerHTML = `<div class="empty">Regimes not available.</div>`; return; }
  if (!body.isConnected) return;
  if (!rs.length) { body.innerHTML = `<div class="empty">Waiting for daily history of the regime markets (a year or more is needed).</div>`; return; }
  const read = rs.filter((r) => r.probs.length);
  body.innerHTML = `<div class="rg-what muted">How jumpy each market is, not which way it will go.</div><table class="t rg-box"><tbody>${rs.map((r) => {
    if (!r.probs.length) return `<tr data-s="${esc(r.symbol)}"><td><b>${esc(r.name)}</b></td><td colspan="3" class="muted">${esc(r.note ?? "not enough history yet")}</td></tr>`;
    const tip = `${r.name}: hidden Markov model fitted on ${r.years.toFixed(0)} years of daily moves.\n` +
      r.ret.map((_, k) => `${STATE[k]}: volatility ${pl(r.vol[k])} a year, drift ${pc(r.ret[k])} a year, lasts ~${Math.round(1 / Math.max(1e-6, 1 - r.stay[k]))} trading days`).join("\n") +
      `\nToday: ${r.probs.map((p, k) => `${STATE[k].toLowerCase()} ${pl(p)}`).join(", ")}. Last close ${dayStr(r.last_day)}.`;
    const w = 250 / Math.max(1, r.strip.length);
    const strip = `<svg class="rg-strip" viewBox="0 0 250 10" preserveAspectRatio="none">${r.strip.map((s, i) => `<rect x="${(i * w).toFixed(2)}" width="${(w + 0.2).toFixed(2)}" height="10" fill="${STATE_COL[s]}"/>`).join("")}</svg>`;
    const week = Math.pow(r.stay[r.state], 5);
    return `<tr data-s="${esc(r.symbol)}" title="${esc(tip + `\nChance it is still ${STATE[r.state].toLowerCase()} in a week: about ${pl(week)}.`)}"><td><b>${esc(r.name)}</b></td><td><span class="rg-tag ${STATE_CLS[r.state]} ${r.probs[r.state] < 0.7 ? "rg-unsure" : ""}" ${r.probs[r.state] < 0.7 ? `title="Unsure: under 70%"` : ""}>${STATE[r.state]}${r.probs[r.state] < 0.7 ? "?" : ""}</span> <span class="muted">${pl(r.probs[r.state])}</span></td><td class="num ${r.days_in <= 3 ? "rg-new" : "muted"}" ${r.days_in <= 3 ? `title="Changed mood in the last 3 trading days"` : ""}>${r.days_in <= 3 ? "NEW " : ""}${r.days_in}d</td><td class="rg-cell">${strip}</td></tr>`;
  }).join("")}</tbody></table>
  <div class="rg-sum">${STATE.map((n, k) => `<span class="rg-tag ${STATE_CLS[k]}">${read.filter((r) => r.state === k).length}</span> ${n.toLowerCase()}`).join(" &nbsp; ")} <span class="muted">of ${read.length} · add or remove markets in Settings (Research)</span></div>
  <div class="rg-foot muted">Strip: <span style="color:#0a7a3d">■</span> calm <span style="color:#9aa1aa">■</span> normal <span style="color:#c2410c">■</span> stressed. <b>CALM</b> small daily swings, prices have usually drifted up · <b>NORMAL</b> ordinary swings · <b>STRESSED</b> big swings, prices have usually fallen. % = how sure the model is today; d = trading days in this mood; the strip is the last year, day by day (hover a row for each mood's usual swings and how long it lasts).</div>`;
  body.querySelectorAll<HTMLElement>("tr[data-s]").forEach((r) => (r.onclick = () => hooks.openSymbol(r.dataset.s!)));
}

// ── RISK page ──────────────────────────────────────────────────────────────

type Tab = "corr" | "mix" | "vs";
type MatKind = "now" | "year_ago" | "usual" | "change";
const R = {
  tab: (localStorage.getItem("mm.risk.tab") as Tab) || "corr",
  list: Number(localStorage.getItem("mm.risk.list") ?? 0),
  weekly: localStorage.getItem("mm.risk.weekly") === "1",
  days: Number(localStorage.getItem("mm.risk.days") ?? 1096),
  mat: (localStorage.getItem("mm.risk.mat") as MatKind) || "now",
  pair: null as [number, number] | null,
  cap: Number(localStorage.getItem("mm.mix.cap") ?? 0.25),
  targets: localStorage.getItem("mm.mix.targets") === "1",
  views: JSON.parse(localStorage.getItem("mm.mix.views") ?? "{}") as Record<string, { ret: number; confidence: number }>,
  vsPeriod: Number(localStorage.getItem("mm.vs.period") ?? 4),
  vsShow: (localStorage.getItem("mm.vs.show") as "bars" | "lines") || "bars",
  vsSort: Number(localStorage.getItem("mm.vs.sort") ?? -1),
  vsPick: "",
  home: false,
};
const save = () => {
  localStorage.setItem("mm.risk.tab", R.tab);
  localStorage.setItem("mm.risk.list", String(R.list));
  localStorage.setItem("mm.risk.weekly", R.weekly ? "1" : "0");
  localStorage.setItem("mm.risk.days", String(R.days));
  localStorage.setItem("mm.risk.mat", R.mat);
  localStorage.setItem("mm.mix.cap", String(R.cap));
  localStorage.setItem("mm.mix.targets", R.targets ? "1" : "0");
  localStorage.setItem("mm.mix.views", JSON.stringify(R.views));
  localStorage.setItem("mm.vs.period", String(R.vsPeriod));
  localStorage.setItem("mm.vs.show", R.vsShow);
  localStorage.setItem("mm.vs.sort", String(R.vsSort));
};

/** Blue for moving together, orange for moving apart. */
function corrColor(c: number): string {
  const a = Math.min(1, Math.abs(c));
  return c >= 0 ? `rgba(29,78,216,${(a * 0.85).toFixed(2)})` : `rgba(194,65,12,${(a * 0.85).toFixed(2)})`;
}

function lineChart(days: number[], series: { vals: number[]; color: string; width?: number; dash?: string }[], lo: number, hi: number, label: string): string {
  if (days.length < 2) return "";
  const W = 600, H = 170, L = 40, B = 18;
  const x = (i: number) => L + (i / (days.length - 1)) * (W - L - 6);
  const y = (v: number) => 8 + (1 - (v - lo) / (hi - lo || 1)) * (H - B - 14);
  const path = (vs: number[]) => vs.map((v, i) => `${i ? "L" : "M"}${x(i).toFixed(1)},${y(v).toFixed(1)}`).join("");
  const ticks = [lo, (lo + hi) / 2, hi].map((v) => `<text x="${L - 4}" y="${y(v) + 3}" text-anchor="end" class="cg-ax">${v.toFixed(1)}</text><line x1="${L}" x2="${W - 6}" y1="${y(v)}" y2="${y(v)}" stroke="#eceee9"/>`).join("");
  const years = new Map<string, number>();
  days.forEach((d, i) => { const yr = dayStr(d).slice(0, 4); if (!years.has(yr)) years.set(yr, i); });
  const xt = [...years.entries()].filter(([, i]) => i > 0).map(([yr, i]) => `<text x="${x(i)}" y="${H - 4}" text-anchor="middle" class="cg-ax">${yr}</text>`).join("");
  return `<svg class="rk-line" viewBox="0 0 ${W} ${H}">${ticks}${xt}${lo < 0 && hi > 0 ? `<line x1="${L}" x2="${W - 6}" y1="${y(0)}" y2="${y(0)}" stroke="#5b6470" stroke-dasharray="3 3"/>` : ""}
    ${series.map((s) => `<path d="${path(s.vals)}" fill="none" stroke="${s.color}" stroke-width="${s.width ?? 1.5}" ${s.dash ? `stroke-dasharray="${s.dash}"` : ""}/>`).join("")}
    <text x="${L + 4}" y="12" class="cg-ax">${esc(label)}</text></svg>`;
}

function corrBody(v: CorrView): string {
  if (v.status) return `<div class="empty">${esc(v.status)}</div>`;
  const n = v.symbols.length;
  const m = R.mat === "change" ? v.now.map((r, i) => r.map((c, j) => c - v.usual[i][j])) : (v[R.mat] as number[][]);
  if (!m.length) return `<div class="empty">No matrix for this choice (needs a year of history).</div>`;
  const head = `<tr><th></th>${v.symbols.map((s) => `<th class="rk-vh" title="${esc(s)}">${esc(s.replace(/\.(NZ|AX)$/, ""))}</th>`).join("")}</tr>`;
  const rows = v.symbols.map((s, i) => `<tr><th class="rk-rh">${esc(s)}</th>${m[i].map((c, j) => i === j ? `<td class="rk-c rk-d"></td>` : `<td class="rk-c ${R.pair && ((R.pair[0] === i && R.pair[1] === j) || (R.pair[0] === j && R.pair[1] === i)) ? "sel" : ""}" data-i="${i}" data-j="${j}" style="background:${corrColor(R.mat === "change" ? c * 2 : c)}" title="${esc(s)} with ${esc(v.symbols[j])}: now ${v.now[i][j].toFixed(2)}, usual ${v.usual[i][j].toFixed(2)}${v.year_ago.length ? `, a year ago ${v.year_ago[i][j].toFixed(2)}` : ""}">${(R.mat === "change" && c > 0 ? "+" : "") + c.toFixed(2).replace(/^(-?)0\./, "$1.")}</td>`).join("")}</tr>`).join("");
  // Pairs worth knowing.
  const pairs: { i: number; j: number; now: number; usual: number }[] = [];
  for (let i = 0; i < n; i++) for (let j = i + 1; j < n; j++) pairs.push({ i, j, now: v.now[i][j], usual: v.usual[i][j] });
  const pairRow = (p: (typeof pairs)[0]) => `<tr class="rk-p" data-i="${p.i}" data-j="${p.j}"><td><b>${esc(v.symbols[p.i])}</b> · <b>${esc(v.symbols[p.j])}</b></td><td class="num">${p.now.toFixed(2)}</td><td class="num muted">${p.usual.toFixed(2)}</td><td class="num ${p.now - p.usual > 0 ? "rk-tog" : "rk-apart"}">${p.now - p.usual > 0 ? "+" : ""}${(p.now - p.usual).toFixed(2)}</td></tr>`;
  const list = (title: string, ps: typeof pairs) => `<tr class="grp"><td colspan="4">${title}</td></tr>${ps.slice(0, 5).map(pairRow).join("")}`;
  const most = [...pairs].sort((a, b) => b.now - a.now);
  const least = [...pairs].sort((a, b) => a.now - b.now);
  const moved = [...pairs].sort((a, b) => Math.abs(b.now - b.usual) - Math.abs(a.now - a.usual));
  const avgNow = v.average[v.average.length - 1] ?? 0;
  const avgUsual = v.average.reduce((a, b) => a + b, 0) / Math.max(1, v.average.length);
  const lo = Math.min(0, ...v.average, ...(v.pair ?? [])), hi = Math.max(...v.average, ...(v.pair ?? []), 0.5);
  const pairName = R.pair && v.pair ? `${v.symbols[R.pair[0]]} with ${v.symbols[R.pair[1]]}` : "";
  return `<div class="rk-body">
    <section class="pane"><header><span class="code">CM</span><span class="title">MATRIX</span><span class="sp"></span>
      ${([["now", "NOW"], ["year_ago", "A YEAR AGO"], ["usual", "USUAL"], ["change", "NOW − USUAL"]] as [MatKind, string][]).map(([k, l]) => `<button class="tool rk-m ${R.mat === k ? "on" : ""}" data-m="${k}">${l}</button>`).join("")}</header>
      <div class="body"><table class="rk-mat"><thead>${head}</thead><tbody>${rows}</tbody></table>
      <div class="muted rk-key"><span style="background:${corrColor(0.8)}">&nbsp;&nbsp;</span> move together <span style="background:${corrColor(-0.6)}">&nbsp;&nbsp;</span> move apart · 1 = always together, 0 = unrelated · click a square to follow that pair over time</div></div></section>
    <section class="pane"><header><span class="code">CT</span><span class="title">OVER TIME</span></header>
      <div class="body rk-right">
        <div class="rk-sum">Average correlation between these shares: <b>${avgNow.toFixed(2)}</b> now, <span class="muted">${avgUsual.toFixed(2)} usually</span>. ${avgNow > avgUsual + 0.08 ? "They are moving together more than usual, so spreading money across them is doing less than usual." : avgNow < avgUsual - 0.08 ? "They are moving together less than usual: mixing them is doing more than usual." : "About their usual."}</div>
        ${lineChart(v.days, [{ vals: v.average, color: "#1d4ed8", width: 2 }, ...(v.pair ? [{ vals: v.pair, color: "#a16207", width: 1.4 }] : [])], lo, Math.min(1, hi), `— average of all pairs${pairName ? ` · — ${pairName}` : ""}`)}
        <table class="t rk-pairs"><thead><tr><th>PAIR</th><th class="num">NOW</th><th class="num">USUAL</th><th class="num">CHANGE</th></tr></thead><tbody>
          ${list("MOST TOGETHER", most)}${list("MOST APART", least)}${list("CHANGED MOST", moved)}
        </tbody></table>
      </div></section>
  </div>
  <div class="cg-foot muted">${v.returns} ${v.weekly ? "weekly" : "daily"} moves on the dates all these shares traded · DCC-GARCH (a ${v.a}, b ${v.b}): each share's moves are scaled by its own changing volatility, then correlations update a little each ${v.weekly ? "week" : "day"}.${v.missing.length ? ` Left out (too little shared history, or over 25 shares): ${esc(v.missing.join(", "))}.` : ""}${v.weekly ? "" : " Shares on markets that close at different times (NZ and US) look less related day to day than they are: WEEKLY fixes that."}</div>`;
}

function mixBody(v: MixView): string {
  if (v.status) return `<div class="empty">${esc(v.status)}${v.skipped.length ? ` Not shares, so left out: ${esc(v.skipped.join(", "))}.` : ""}</div>`;
  const shares = v.rows.map((r, i) => {
    const vw = R.views[r.symbol];
    return `<tr><td><b class="rk-open" data-s="${esc(r.symbol)}">${esc(r.symbol)}</b></td><td class="num">${pl(r.market_w)}</td><td class="num ${r.past >= 0 ? "up" : "down"}">${pc(r.past)}</td><td class="num">${pl(r.vol)}</td><td class="num muted">${pc(r.implied, 1)}</td>
      <td class="num"><input class="mx-view" data-i="${i}" type="number" step="1" placeholder="${r.view != null && !vw ? (r.view * 100).toFixed(0) : ""}" value="${vw ? (vw.ret * 100).toFixed(0) : ""}" title="Your expected return for a year, in %. Empty = no view${r.view != null && !vw ? " (the analysts' target is used)" : ""}"></td>
      <td><select class="mx-conf" data-i="${i}" ${vw ? "" : "disabled"}>${[[0.25, "unsure"], [0.5, "fairly sure"], [0.8, "sure"]].map(([c, l]) => `<option value="${c}" ${vw && Math.abs(vw.confidence - (c as number)) < 0.01 ? "selected" : ""}>${l}</option>`).join("")}</select></td>
      <td class="num ${r.blended >= 0 ? "up" : "down"}">${pc(r.blended, 1)}</td></tr>`;
  }).join("");
  const mixHead = v.mixes.map((m) => `<th class="num" title="${esc(m.note)}">${esc(m.name.toUpperCase())}</th>`).join("");
  const bar = (w: number) => `<span class="mx-bar" style="width:${Math.round(w * 60)}px"></span>`;
  const mixRows = v.rows.map((r, i) => `<tr><td><b>${esc(r.symbol)}</b></td>${v.mixes.map((m) => `<td class="num">${m.weights[i] < 0.005 ? `<span class="muted">—</span>` : `${bar(m.weights[i])}${pl(m.weights[i])}`}</td>`).join("")}</tr>`).join("");
  const stat = (label: string, f: (m: MixView["mixes"][0]) => string, cls = "") => `<tr class="mx-stat ${cls}"><td class="muted">${label}</td>${v.mixes.map((m) => `<td class="num">${f(m)}</td>`).join("")}</tr>`;
  return `<div class="rk-body">
    <section class="pane"><header><span class="code">SH</span><span class="title">SHARES AND YOUR VIEWS</span></header>
      <div class="body"><table class="t mx-shares"><thead><tr><th>SYM</th><th class="num" title="Share of these companies' combined market value">MKT W</th><th class="num" title="Yearly return over the period measured">PAST/YR</th><th class="num" title="Yearly volatility">VOL</th><th class="num" title="The yearly return the market's own mix implies (what investors together seem to expect)">IMPLIED</th><th class="num">YOUR VIEW %</th><th>HOW SURE</th><th class="num" title="Implied returns moved towards your views (Black-Litterman)">BLENDED</th></tr></thead><tbody>${shares}</tbody></table>
      <div class="mx-ctl"><label>Most in one share <input type="range" id="mx-cap" min="5" max="100" step="5" value="${Math.round(R.cap * 100)}"> <b id="mx-capv">${Math.round(R.cap * 100)}%</b></label>
        <label><input type="checkbox" id="mx-tg" ${R.targets ? "checked" : ""}> use the analysts' price targets as views (unsure)</label>
        <button class="tool" id="mx-clear">CLEAR VIEWS</button></div>
      <div class="muted mx-help">Implied returns come from the market itself: bigger, steadier companies are expected to earn about what makes their current size make sense. A view you type pulls a share's expected return towards it, and the more sure you are, the further. The mixes then use those blended returns.</div></div></section>
    <section class="pane"><header><span class="code">MX</span><span class="title">SUGGESTED MIXES</span></header>
      <div class="body"><table class="t mx-mixes"><thead><tr><th></th>${mixHead}</tr></thead><tbody>${mixRows}
        ${stat("Expected return/yr", (m) => pc(m.ret, 1))}${stat("Volatility/yr", (m) => pl(m.vol, 1))}${stat("Return per risk", (m) => (m.vol > 0 ? (m.ret / m.vol).toFixed(2) : "—"))}${stat("Past return/yr", (m) => pc(m.past, 1), "muted")}
      </tbody></table>
      <div class="mx-notes">${v.mixes.map((m) => `<div><b>${esc(m.name)}</b> <span class="muted">${esc(m.note)}</span></div>`).join("")}</div></div></section>
  </div>
  <div class="cg-foot muted">${v.years.toFixed(1)} years of daily moves on shared trading dates · covariance shrunk 20% towards each share's own volatility · average correlation ${v.avg_corr.toFixed(2)} · Long only, at most ${pl(v.cap)} in one share.${v.skipped.length ? ` Not shares, left out: ${esc(v.skipped.join(", "))}.` : ""}${v.missing.length ? ` Too little history: ${esc(v.missing.join(", "))}.` : ""} Suggestions from past prices and your views, not advice; they ignore fees, tax and currency.</div>`;
}

const LINE_COLS = ["#1d4ed8", "#0a7a3d", "#a16207", "#7c3aed", "#0f766e", "#c2410c", "#db2777", "#475569", "#65a30d", "#0891b2"];

function vsBody(v: VsView): string {
  if (v.status) return `<div class="empty">${esc(v.status)}</div>`;
  const P = v.period;
  const rows = v.rows.filter((r) => r.excess[P] != null);
  const tooNew = v.rows.filter((r) => r.excess[P] == null).map((r) => r.symbol);
  const ex = rows.map((r) => r.excess[P]!).sort((a, b) => a - b);
  const median = ex.length ? (ex.length % 2 ? ex[(ex.length - 1) / 2] : (ex[ex.length / 2 - 1] + ex[ex.length / 2]) / 2) : null;
  const beat = ex.filter((x) => x > 0).length;
  const mName = v.own_market ? "its home market" : "the S&P 500";
  const summary = rows.length
    ? `<b>${beat} of ${rows.length}</b> beat ${esc(mName)} over ${v.periods[P]}${v.own_market ? "" : ` (S&amp;P 500 <span class="${(v.market_ret[P] ?? 0) >= 0 ? "up" : "down"}">${pc(v.market_ret[P], 1)}</span>)`}; the middle one ${median != null && median >= 0 ? "led" : "trailed"} by <b>${Math.abs((median ?? 0) * 100).toFixed(1)} pts</b>.`
    : "No shares with enough history for this period.";
  // Bars, best to worst, the market as the zero line.
  const sorted = [...rows].sort((a, b) => b.excess[P]! - a.excess[P]!);
  const maxAbs = Math.max(0.01, ...sorted.map((r) => Math.abs(r.excess[P]!)));
  const bars = `<div class="vs-bars">${sorted.map((r) => {
    const x = r.excess[P]!;
    const w = (Math.abs(x) / maxAbs) * 50;
    return `<div class="vs-bar ${R.vsPick === r.symbol ? "sel" : ""}" data-s="${esc(r.symbol)}" title="${esc(r.symbol)}: ${pc(r.ret[P], 1)} against ${esc(r.market)}; lead ${pc(x, 1)}${r.beta != null ? ` · beta ${r.beta.toFixed(2)}` : ""}"><span class="vs-l">${esc(r.symbol)}</span><span class="vs-track"><span class="vs-fill ${x >= 0 ? "pos" : "neg"}" style="${x >= 0 ? `left:50%` : `right:50%`};width:${w.toFixed(1)}%"></span><span class="vs-zero"></span></span><span class="vs-n ${x >= 0 ? "up" : "down"}">${x >= 0 ? "+" : ""}${(x * 100).toFixed(1)}</span></div>`;
  }).join("")}</div>`;
  // Lines: every share from 0% at the start, the market thick and black.
  const lines = (() => {
    const vals = R.vsShow === "lines" ? rows.flatMap((r) => r.path) : [];
    if (!vals.length) return "";
    const all = [...vals, ...v.market_path, 0];
    const lo = Math.min(...all), hi = Math.max(...all);
    const W = 900, H = 360, L = 44, B = 18;
    const y = (z: number) => 8 + (1 - (z - lo) / (hi - lo || 1)) * (H - B - 14);
    const path = (ps: number[]) => ps.map((z, i) => `${i ? "L" : "M"}${(L + (i / Math.max(1, ps.length - 1)) * (W - L - 70)).toFixed(1)},${y(z).toFixed(1)}`).join("");
    const ticks = [lo, 0, hi].map((z) => `<text x="${L - 4}" y="${y(z) + 3}" text-anchor="end" class="cg-ax">${pc(z)}</text><line x1="${L}" x2="${W - 70}" y1="${y(z)}" y2="${y(z)}" stroke="#eceee9"/>`).join("");
    const ls = rows.map((r, k) => {
      const pick = R.vsPick === r.symbol;
      const col = LINE_COLS[k % LINE_COLS.length];
      return `<g class="vs-ln ${pick ? "sel" : ""} ${R.vsPick && !pick ? "dim" : ""}" data-s="${esc(r.symbol)}"><path d="${path(r.path)}" fill="none" stroke="${col}" stroke-width="${pick ? 2.4 : 1.1}"><title>${esc(r.symbol)} ${pc(r.ret[P], 1)}</title></path><text x="${W - 66}" y="${y(r.path[r.path.length - 1] ?? 0) + 3}" class="cg-ax" fill="${col}">${esc(r.symbol)}</text></g>`;
    }).join("");
    return `<svg class="vs-lines" viewBox="0 0 ${W} ${H}">${ticks}${ls}<path d="${path(v.market_path)}" fill="none" stroke="#14171a" stroke-width="3"><title>S&amp;P 500 ${pc(v.market_ret[P], 1)}</title></path><text x="${L + 4}" y="14" class="cg-ax">each share's change since the start · thick black: S&amp;P 500 · click a line or a name to pick it out</text></svg>`;
  })();
  const sortKey = R.vsSort;
  const table = [...v.rows].sort((a, b) => sortKey < 0 ? a.symbol.localeCompare(b.symbol) : (b.excess[sortKey] ?? -9) - (a.excess[sortKey] ?? -9));
  return `<div class="vs-body">
    <div class="vs-sum">${summary}</div>
    <div class="vs-top">${R.vsShow === "bars" ? bars : lines}</div>
    <table class="t vs-table"><thead><tr><th class="vs-sort" data-k="-1">SYM</th><th>AGAINST</th>${v.periods.map((p, i) => `<th class="num vs-sort ${sortKey === i ? "on" : ""}" data-k="${i}" title="Lead over the market in percentage points; click to sort">${p}</th>`).join("")}<th class="num" title="How much it moves with the market over ${v.periods[P]} (1 = the same)">BETA</th><th class="num" title="How closely it follows the market (1 = exactly)">CORR</th></tr></thead><tbody>
      ${table.map((r) => `<tr data-s="${esc(r.symbol)}" class="${R.vsPick === r.symbol ? "sel" : ""}"><td><b>${esc(r.symbol)}</b></td><td class="muted">${esc(r.market)}</td>${r.excess.map((x, i) => `<td class="num ${x == null ? "muted" : x >= 0 ? "up" : "down"}" title="${x == null ? "too new" : `share ${pc(r.ret[i], 1)}`}">${x == null ? "too new" : `${x >= 0 ? "+" : ""}${(x * 100).toFixed(1)}`}</td>`).join("")}<td class="num">${r.beta?.toFixed(2) ?? "—"}</td><td class="num">${r.corr?.toFixed(2) ?? "—"}</td></tr>`).join("")}
      <tr class="mx-stat"><td class="muted">${v.own_market ? "S&amp;P 500" : "S&amp;P 500"}</td><td></td>${v.market_ret.map((x) => `<td class="num muted">${pc(x, 1)}</td>`).join("")}<td></td><td></td></tr>
    </tbody></table>
  </div>
  <div class="cg-foot muted">Lead = the share's price change minus the market's, in percentage points, over the same dates up to the market's latest close (a share's last price carried over days it didn't trade). Price only: dividends are not included on either side, so high-yield shares look worse than they did. Each share in its own currency. ${tooNew.length ? `Too new for ${v.periods[P]}: ${esc(tooNew.join(", "))}.` : ""}${v.skipped.length ? ` Not shares, left out: ${esc(v.skipped.join(", "))}.` : ""} The G1 chart's VS MKT button draws the same market line on any share.</div>`;
}

let seq = 0;
export async function renderRisk(el: HTMLElement, hooks: Hooks, lists: List[], current: number, tab?: Tab) {
  if (tab) { R.tab = tab; save(); }
  if (!lists.some((l) => l.id === R.list)) R.list = current;
  const list = lists.find((l) => l.id === R.list) ?? lists[0];
  const symbols = list?.symbols ?? [];
  const my = ++seq;
  const reload = () => renderRisk(el, hooks, lists, current);
  el.innerHTML = `<div class="af-page">
    <div class="cg-bar">
      <span class="code">RK</span><b>RISK</b>
      <button class="tool rk-t ${R.tab === "vs" ? "on" : ""}" data-t="vs">VS MARKET</button><button class="tool rk-t ${R.tab === "corr" ? "on" : ""}" data-t="corr">CORRELATIONS</button><button class="tool rk-t ${R.tab === "mix" ? "on" : ""}" data-t="mix">MIXES</button>
      <span class="sep"></span><span class="muted">LIST</span><select id="rk-list">${lists.map((l) => `<option value="${l.id}" ${l.id === list?.id ? "selected" : ""}>${esc(l.name)} (${l.symbols.length})</option>`).join("")}</select>
      <span class="sep"></span>${R.tab === "vs"
        ? `${["1W", "1M", "3M", "YTD", "1Y", "5Y"].map((l, i) => `<button class="tool vs-p ${R.vsPeriod === i ? "on" : ""}" data-p="${i}">${l}</button>`).join("")}<span class="sep"></span><button class="tool vs-s ${R.vsShow === "bars" ? "on" : ""}" data-v="bars">BARS</button><button class="tool vs-s ${R.vsShow === "lines" ? "on" : ""}" data-v="lines">LINES</button><span class="sep"></span><button class="tool vs-m" data-m="sp500">S&amp;P 500</button><button class="tool vs-m" data-m="home" title="NZX 50 for NZ shares, ASX 200 for Australian, and so on">HOME MARKET</button>`
        : ([["1Y", 366], ["3Y", 1096], ["5Y", 1827], ["10Y", 3653]] as [string, number][]).map(([l, d]) => `<button class="tool rk-d ${R.days === d ? "on" : ""}" data-d="${d}">${l}</button>`).join("")}
      ${R.tab === "corr" ? `<span class="sep"></span><button class="tool rk-w ${R.weekly ? "" : "on"}" data-w="0">DAILY</button><button class="tool rk-w ${R.weekly ? "on" : ""}" data-w="1">WEEKLY</button>` : ""}
      <span class="sp"></span><span class="muted">computed on this PC from saved daily prices</span>
    </div>
    <div class="rk-main"><div class="empty">Working it out…</div></div>
  </div>`;
  el.querySelectorAll<HTMLButtonElement>(".rk-t").forEach((b) => (b.onclick = () => { R.tab = b.dataset.t as Tab; save(); reload(); }));
  el.querySelectorAll<HTMLButtonElement>(".rk-d").forEach((b) => (b.onclick = () => { R.days = Number(b.dataset.d); save(); reload(); }));
  el.querySelectorAll<HTMLButtonElement>(".rk-w").forEach((b) => (b.onclick = () => { R.weekly = b.dataset.w === "1"; save(); reload(); }));
  el.querySelector<HTMLSelectElement>("#rk-list")!.onchange = (e) => { R.list = Number((e.target as HTMLSelectElement).value); R.pair = null; save(); reload(); };
  const main = el.querySelector<HTMLElement>(".rk-main")!;
  el.querySelectorAll<HTMLButtonElement>(".vs-p").forEach((b) => (b.onclick = () => { R.vsPeriod = Number(b.dataset.p); save(); reload(); }));
  el.querySelectorAll<HTMLButtonElement>(".vs-s").forEach((b) => (b.onclick = () => { R.vsShow = b.dataset.v as "bars" | "lines"; save(); reload(); }));
  el.querySelectorAll<HTMLButtonElement>(".vs-m").forEach((b) => (b.onclick = async () => { await api.setSetting("vs_market", b.dataset.m!); reload(); }));
  try {
    if (R.tab === "vs") {
      const v = await api.vsMarket({ symbols, period: R.vsPeriod, own_market: (await api.settings()).vs_market === "home" });
      if (my !== seq) return;
      el.querySelectorAll<HTMLButtonElement>(".vs-m").forEach((b) => b.classList.toggle("on", (b.dataset.m === "home") === v.own_market));
      main.innerHTML = vsBody(v);
      main.querySelectorAll<HTMLElement>(".vs-sort").forEach((h) => (h.onclick = () => { R.vsSort = Number(h.dataset.k); save(); reload(); }));
      main.querySelectorAll<HTMLElement>(".vs-bar, .vs-ln, .vs-table tr[data-s]").forEach((r) => {
        r.onclick = () => { R.vsPick = R.vsPick === r.dataset.s ? "" : r.dataset.s!; reload(); };
        r.ondblclick = () => hooks.openSymbol(r.dataset.s!);
      });
      hooks.setStatus("Against the market: click a share to pick it out, double-click to open its chart.");
    } else if (R.tab === "corr") {
      const v = await api.correlations({ symbols, days: R.days, weekly: R.weekly, pair: R.pair });
      if (my !== seq) return;
      main.innerHTML = corrBody(v);
      main.querySelectorAll<HTMLButtonElement>(".rk-m").forEach((b) => (b.onclick = () => { R.mat = b.dataset.m as MatKind; save(); reload(); }));
      main.querySelectorAll<HTMLElement>(".rk-c[data-i], .rk-p").forEach((c) => (c.onclick = () => { R.pair = [Number(c.dataset.i), Number(c.dataset.j)]; reload(); }));
      hooks.setStatus("Correlations: click a square or a pair to follow it over time.");
    } else {
      const views = Object.entries(R.views).filter(([s]) => symbols.includes(s)).map(([symbol, x]) => ({ symbol, ret: x.ret, confidence: x.confidence }));
      const v = await api.mix({ symbols, days: R.days, cap: R.cap, views, use_targets: R.targets });
      if (my !== seq) return;
      main.innerHTML = mixBody(v);
      main.querySelectorAll<HTMLInputElement>(".mx-view").forEach((i) => (i.onchange = () => {
        const sym = v.rows[Number(i.dataset.i)].symbol;
        if (i.value.trim() === "") delete R.views[sym];
        else R.views[sym] = { ret: Number(i.value) / 100, confidence: R.views[sym]?.confidence ?? 0.5 };
        save(); reload();
      }));
      main.querySelectorAll<HTMLSelectElement>(".mx-conf").forEach((s) => (s.onchange = () => {
        const sym = v.rows[Number(s.dataset.i)].symbol;
        if (R.views[sym]) { R.views[sym].confidence = Number(s.value); save(); reload(); }
      }));
      const cap = main.querySelector<HTMLInputElement>("#mx-cap");
      if (cap) {
        cap.oninput = () => (main.querySelector("#mx-capv")!.textContent = `${cap.value}%`);
        cap.onchange = () => { R.cap = Number(cap.value) / 100; save(); reload(); };
      }
      const tg = main.querySelector<HTMLInputElement>("#mx-tg");
      if (tg) tg.onchange = () => { R.targets = tg.checked; save(); reload(); };
      const clr = main.querySelector<HTMLButtonElement>("#mx-clear");
      if (clr) clr.onclick = () => { for (const s of symbols) delete R.views[s]; save(); reload(); };
      main.querySelectorAll<HTMLElement>(".rk-open").forEach((b) => (b.ondblclick = () => hooks.openSymbol(b.dataset.s!)));
      hooks.setStatus("Mixes: type a view (expected yearly return) to tilt the Black-Litterman mix.");
    }
  } catch (e) {
    main.innerHTML = `<div class="empty">${esc(String(e))}</div>`;
  }
}

// News from Newsdesk: a pane in the workspace (under the chart, beside the trend read) and a
// full page (F11). Three lists: the share on screen, every watchlist company, and Newsdesk's
// "Markets and finance" topic. Price-sensitive announcements to NZX and the ASX are among them. Click a headline to open the story in Newsdesk.

import { api } from "./api";
import { esc } from "./fmt";
import type { NewsFeed, Story } from "./types";

export type NewsTab = "this" | "watchlist" | "market";
const TABS: [NewsTab, string][] = [["watchlist", "WATCHLIST"], ["market", "MARKETS"], ["this", "THIS SHARE"]];

let feed: NewsFeed | null = null;
let feedKey = "";
let feedAt = 0;
let loading: Promise<NewsFeed | null> | null = null;

/** "3h", "2d" since a time. */
function since(t: number): string {
  const s = Date.now() / 1000 - t;
  if (s < 3600) return `${Math.max(1, Math.round(s / 60))}m`;
  if (s < 86400) return `${Math.round(s / 3600)}h`;
  return `${Math.round(s / 86400)}d`;
}

/** The feed for a symbol, fetched at most every 4 minutes unless forced. */
export async function getFeed(symbol: string, days: number, force = false): Promise<NewsFeed | null> {
  const key = `${symbol}|${days}`;
  if (!force && feed && feedKey === key && Date.now() - feedAt < 240_000) return feed;
  if (loading && feedKey === key) return loading;
  feedKey = key;
  loading = api.newsFeed(symbol, days).then((f) => { feed = f; feedAt = Date.now(); return f; }).catch(() => null).finally(() => (loading = null));
  return loading;
}

function rows(list: Story[], opts: { showSymbols: boolean; limit: number }): string {
  if (!list.length) return "";
  return list.slice(0, opts.limit).map((s) => `<div class="nw ${s.market_moving ? "mv" : ""}" data-link="${esc(s.link)}" title="${esc(s.exchange ? `Announced to ${s.exchange}: click to read it there` : s.outlet_names.slice(0, 6).join(", "))}">
      <span class="ago">${since(s.at)}</span>
      <span class="hd">${s.market_moving ? `<span class="star" title="${s.exchange ? "Price sensitive" : "Market-moving"}">★</span>` : ""}${esc(s.title)}</span>
      ${opts.showSymbols && s.symbols.length ? s.symbols.slice(0, 3).map((x) => `<span class="cc co" data-s="${esc(x)}">${esc(x.replace(/\.(NZ|AX)$/, ""))}</span>`).join("") : ""}
      <span class="muted ol">${s.exchange ? esc(s.exchange) : s.outlets}</span>
    </div>`).join("");
}

function emptyText(tab: NewsTab, f: NewsFeed | null, symbol: string): string {
  if (!f) return "Loading news…";
  if (f.note) return `${esc(f.note)}. News comes from Newsdesk on this PC (address in Settings, F9).`;
  if (tab === "this") return `No stories about ${esc(symbol)} lately. Newsdesk has nothing tagged for it yet.`;
  if (tab === "watchlist") return "No stories about your watchlist companies lately.";
  return "No markets stories lately.";
}

function bind(el: HTMLElement, openSymbol: (s: string) => void) {
  el.querySelectorAll<HTMLElement>(".nw").forEach((r) => (r.onclick = () => { if (r.dataset.link) api.openStory(r.dataset.link).catch(() => undefined); }));
  el.querySelectorAll<HTMLElement>(".nw [data-s]").forEach((c) => (c.onclick = (e) => { e.stopPropagation(); openSymbol(c.dataset.s!); }));
}

/** The workspace pane. */
export async function renderNewsPane(el: HTMLElement, symbol: string, openSymbol: (s: string) => void, force = false) {
  const tab = (localStorage.getItem("mm.newsTab") as NewsTab) || "watchlist";
  const head = el.querySelector<HTMLElement>(".ntabs");
  const body = el.querySelector<HTMLElement>(".body");
  if (!head || !body) return;
  const draw = (f: NewsFeed | null) => {
    const counts: Record<NewsTab, number> = { this: f?.this.length ?? 0, watchlist: f?.watchlist.length ?? 0, market: f?.market.length ?? 0 };
    head.innerHTML = TABS.map(([k, n]) => `<button class="${k === tab ? "on" : ""}" data-t="${k}">${k === "this" ? esc(symbol.replace(/^\^/, "")) : n} <span class="muted">${f ? counts[k] : ""}</span></button>`).join("");
    head.querySelectorAll<HTMLButtonElement>("button").forEach((b) => (b.onclick = () => { localStorage.setItem("mm.newsTab", b.dataset.t!); renderNewsPane(el, symbol, openSymbol); }));
    const list = f ? f[tab] : [];
    body.innerHTML = rows(list, { showSymbols: tab !== "this", limit: 80 }) || `<div class="empty">${emptyText(tab, f, symbol)}</div>`;
    bind(body, openSymbol);
  };
  if (feed && feedKey.startsWith(symbol + "|")) draw(feed);
  else draw(null);
  draw(await getFeed(symbol, 3, force));
}

/** The full page (F11): the three lists side by side, with a choice of days. */
export async function renderNewsView(el: HTMLElement, symbol: string, openSymbol: (s: string) => void, openAnnounced: () => void) {
  const days = Number(localStorage.getItem("mm.newsDays") ?? 3);
  el.innerHTML = `<div class="full"><section class="pane grow"><header><span class="code">F11</span><span class="title">NEWS</span>
      ${[1, 3, 7, 30].map((d) => `<button class="tool nd ${d === days ? "on" : ""}" data-d="${d}">${d === 1 ? "24H" : d + "D"}</button>`).join("")}
      <button class="tool" id="nw-refresh">REFRESH</button><button class="tool" id="nw-ann" title="What companies told NZX and the ASX (ANN)">ANNOUNCEMENTS</button><span class="sp"></span><span class="muted">click a headline to open it, a ticker to chart it · ★ market-moving · number = outlets · NZX, ASX = announced there</span></header>
      <div class="news-cols"><div><h4>YOUR WATCHLIST</h4><div class="nl" data-k="watchlist"></div></div><div><h4>MARKETS AND FINANCE</h4><div class="nl" data-k="market"></div></div><div><h4>${esc(symbol)}</h4><div class="nl" data-k="this"></div></div></div>
    </section></div>`;
  el.querySelectorAll<HTMLButtonElement>(".nd").forEach((b) => (b.onclick = () => { localStorage.setItem("mm.newsDays", b.dataset.d!); renderNewsView(el, symbol, openSymbol, openAnnounced); }));
  el.querySelector<HTMLButtonElement>("#nw-ann")!.onclick = openAnnounced;
  el.querySelector<HTMLButtonElement>("#nw-refresh")!.onclick = () => fill(true);
  const fill = async (force: boolean) => {
    const f = await getFeed(symbol, days, force);
    el.querySelectorAll<HTMLElement>(".nl").forEach((n) => {
      const k = n.dataset.k as NewsTab;
      n.innerHTML = (f && rows(f[k], { showSymbols: k !== "this", limit: 200 })) || `<div class="empty">${emptyText(k, f, symbol)}</div>`;
      bind(n, openSymbol);
    });
  };
  el.querySelectorAll<HTMLElement>(".nl").forEach((n) => (n.innerHTML = `<div class="empty">Loading news…</div>`));
  await fill(false);
}

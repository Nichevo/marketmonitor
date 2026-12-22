// The scrolling ticker: prices and news, drawn the same way in the main window and in the strip
// that stays on screen while the main window is minimised.

import { api } from "./api";
import { change, esc, pct, price, tone } from "./fmt";
import { getFeed } from "./news";
import type { Quote, TapeItem } from "./types";

type Settings = Record<string, string>;

/** Ticker size [line height, letters] and speed from Settings. Speed is in screen pixels a
 *  second, so a longer list does not scroll faster. The heights are also in src-tauri/src/strip.rs. */
const TAPE_SIZE: Record<string, [number, number]> = { small: [24, 12], medium: [30, 14], large: [38, 18], huge: [46, 22] };
const TAPE_SPEED: Record<string, number> = { "very slow": 20, slow: 35, medium: 60, fast: 100 };

/** Sets the size and speed of the tapes inside `root`. */
export function styleTapes(root: HTMLElement, settings: Settings) {
  const [h, f] = TAPE_SIZE[settings.tape_size] ?? TAPE_SIZE.medium;
  root.style.setProperty("--tape-h", `${h}px`);
  root.style.setProperty("--tape-font", `${f}px`);
  const speed = TAPE_SPEED[settings.tape_speed] ?? TAPE_SPEED.slow;
  // The animation moves the strip by its own width (which includes one screen of padding).
  root.querySelectorAll<HTMLElement>(".tape-inner").forEach((el) => {
    const secs = Math.max(20, Math.round(el.scrollWidth / speed));
    if (el.dataset.secs !== String(secs)) {
      el.dataset.secs = String(secs);
      el.style.animationDuration = `${secs}s`;
    }
  });
}

/** Replaces a tape's contents only when they changed, so clicks and hovering aren't disturbed. */
function put(el: HTMLElement, html: string): boolean {
  if (el.dataset.html === html) return false;
  el.innerHTML = html;
  el.dataset.html = html;
  return true;
}

const move = (q: Quote | undefined) => {
  const c = change(q);
  return `<span class="${tone(c)}">${c == null ? "" : (c >= 0 ? "▲" : "▼") + pct(c).replace(/^[+−-]/, "")}</span>`;
};

/** The price tape. Indexes carry a dot: green while their market trades, grey when it is shut. */
export function drawPrices(el: HTMLElement, items: TapeItem[], quotes: Map<string, Quote>, label: (s: string) => string, open: (s: string) => void) {
  const html = items.map(({ symbol: s, open: on }) => {
    const q = quotes.get(s);
    const dot = on == null ? "" : `<span class="dot ${on ? "open" : ""}"></span>`;
    return `<span data-s="${esc(s)}" class="${on == null ? "" : on ? "ix" : "ix shut"}"${on === false ? ` title="Closed: last close and that day's move"` : ""}>${dot}<b>${esc(label(s))}</b>${price(q?.price)} ${move(q)}</span>`;
  }).join("");
  if (put(el, html)) el.querySelectorAll<HTMLElement>("span[data-s]").forEach((x) => (x.onclick = () => open(x.dataset.s!)));
}

/** The news tape: market-moving and the most important markets stories, then your watchlist
 *  companies' stories, each with the company's price and today's move. */
export async function drawNewsTape(el: HTMLElement, symbol: string, settings: Settings, quotes: Map<string, Quote>, open: (s: string) => void, force = false) {
  const f = await getFeed(symbol, 3, force);
  let html: string;
  if (!f || f.note) {
    html = `<span class="muted">News ticker: ${esc(f?.note ?? "loading")}. News comes from Newsdesk on this PC.</span>`;
  } else {
    const day = Date.now() / 1000 - 36 * 3600;
    const market = f.market.filter((s) => s.at >= day).slice(0, 15);
    const mine = f.watchlist.filter((s) => s.at >= day || s.market_moving).slice(0, 25);
    const company = (x: string) => {
      const q = settings.news_prices === "0" ? undefined : quotes.get(x);
      return `<span class="who" data-s="${esc(x)}" title="${q ? "Latest price and the day's move. " : ""}Click for the chart"><span class="cc co">${esc(x.replace(/\.(NZ|AX)$/, ""))}</span>${q?.price == null ? "" : `${price(q.price)} ${move(q)}`}</span>`;
    };
    const item = (s: (typeof market)[number], tag: string) =>
      `<span data-link="${esc(s.link)}">${s.market_moving ? `<span class="star">★</span>` : ""}${s.symbols.length ? s.symbols.slice(0, 2).map(company).join("") : `<span class="tag">${tag}</span>`}${esc(s.title)}</span>`;
    html = [...market.map((s) => item(s, "MARKETS")), ...mine.map((s) => item(s, ""))].join("") || `<span class="muted">No news in the last day and a half.</span>`;
  }
  if (!put(el, html)) return;
  el.querySelectorAll<HTMLElement>("span[data-link]").forEach((x) => (x.onclick = () => { if (x.dataset.link) api.openStory(x.dataset.link).catch(() => undefined); }));
  el.querySelectorAll<HTMLElement>("span[data-s]").forEach((x) => (x.onclick = (e) => { e.stopPropagation(); open(x.dataset.s!); }));
}

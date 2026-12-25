// The ticker strip: a thin window along the top of the screen while the main window is
// minimised, or all the time if chosen in Settings, or any size another program gives it. Click a price or a company to come back to its chart; right-click for its settings and to put a price on Window Dock; ✕ hides it until next time.

import { api, on } from "./api";
import { esc } from "./fmt";
import { drawNewsTape, drawPrices, styleTapes } from "./tape";
import type { Quote, TapeItem } from "./types";

export async function startStrip(root: HTMLElement) {
  root.innerHTML = `<div class="strip">
    <button class="logo" title="Open MarketMonitor"><b>MM</b></button>
    <div class="tapes"><div class="tape prices"><div class="tape-inner"></div></div><div class="tape news" hidden><div class="tape-inner"></div></div></div>
    <button class="shut" title="Hide the ticker until MarketMonitor is next minimised (right-click the ticker to turn it off)">✕</button>
  </div>`;
  const box = root.querySelector<HTMLElement>(".strip")!;
  const prices = box.querySelector<HTMLElement>(".prices .tape-inner")!;
  const newsTape = box.querySelector<HTMLElement>(".news")!, news = newsTape.querySelector<HTMLElement>(".tape-inner")!;
  const open = (s?: string) => api.openMain(s).catch(() => undefined);
  box.querySelector<HTMLButtonElement>(".logo")!.onclick = () => open();
  box.querySelector<HTMLButtonElement>(".shut")!.onclick = () => api.hideStrip();

  // Its settings, anywhere on it.
  box.oncontextmenu = (e) => { e.preventDefault(); api.tickerMenu((e.target as HTMLElement).closest<HTMLElement>("[data-s]")?.dataset.s).catch(() => undefined); };

  const info = await api.appInfo();
  const labels = new Map([...info.markets, ...info.macro_board].map((f) => [f.symbol, f.label]));
  const quotes = new Map<string, Quote>((await api.quotes()).map((q) => [q.symbol, q]));
  let settings = await api.settings();
  let items: TapeItem[] = [];
  const style = () => styleTapes(box, settings, { fit: box.clientHeight });
  const draw = async (force = false) => {
    items = await api.tape().catch(() => items);
    drawPrices(prices, items, quotes, (s) => labels.get(s) ?? quotes.get(s)?.name ?? s, open);
    if (!items.length) prices.innerHTML = `<span class="muted">${esc("The ticker is empty: add tickers to a watchlist, or turn indexes on in Settings.")}</span>`;
    newsTape.hidden = settings.float_news !== "1";
    if (!newsTape.hidden) await drawNewsTape(news, "", settings, quotes, open, force);
    style();
  };
  await draw();
  // Any size it is given, now and later: the lines fill it and carry on from where they were.
  new ResizeObserver(() => style()).observe(box);
  on<Quote[]>("quotes", (qs) => { qs.forEach((q) => quotes.set(q.symbol, q)); draw(); });
  on("settings-changed", async () => { settings = await api.settings(); draw(); });
  // Markets open and shut, and news arrives, whether or not a price moved.
  setInterval(() => draw(), 60_000);
  setInterval(() => draw(true), 300_000);
}

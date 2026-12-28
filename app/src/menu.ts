// The ALL SCREENS menu: every page in the app, grouped by what it is for, so none of the typed
// commands need remembering. Opened from the top bar, with Ctrl+K, or by typing MENU.
// A new page needs a line here as well as its command.

import { esc } from "./fmt";

/** Name, what it is for, the command that opens it (also shown), and extra words the filter finds it by.
 *  `share`: the page is about one share, so the share in the box is added to the command;
 *  "any" also takes an index, currency or coin. */
export interface Screen { name: string; what: string; cmd: string; key?: string; words?: string; share?: "company" | "any" }

export const SCREENS: { title: string; items: Screen[] }[] = [
  { title: "Every day", items: [
    { name: "Highlights", what: "The few things most worth a look today, in plain words", cmd: "TODAY", words: "summary key points review important overview brief start" },
    { name: "Workspace", what: "Watchlist, chart, news and markets together", cmd: "WORK", key: "F2", words: "home main start movers macro regime" },
    { name: "My shares", what: "Your own holdings: gains, what drove them, and the mix", cmd: "MINE", words: "portfolio holdings mine own units cost currency" },
    { name: "My returns", what: "What your shares earned since you bought them, dividends counted", cmd: "RETURNS", words: "trades buys sells bought sold performance dividends yearly irr" },
    { name: "Graph wall", what: "A small chart of everything you follow", cmd: "WALL", key: "F3", words: "graphs" },
    { name: "News", what: "Your companies, the markets, this share", cmd: "NEWS", key: "F11", words: "stories headlines newsdesk" },
    { name: "Announcements", what: "What companies told NZX and the ASX", cmd: "ANN", words: "exchange notices price sensitive trading halt disclosure" },
    { name: "Calendar", what: "Rate decisions, data releases, results, holidays", cmd: "CAL", key: "F10", words: "economic rates dates dividends" },
    { name: "Alerts", what: "What to be told about and how, quiet hours, price levels, past alerts", cmd: "ALERTS", words: "notify notification popup mute pause quiet sound" },
  ] },
  { title: "One share", items: [
    { name: "Chart", what: "Price history with trend lines and signals", cmd: "", share: "any", words: "studio graph price" },
    { name: "Company details", what: "What it does, value, figures by year, reports", cmd: "DES", share: "company", words: "description profile pe revenue analysts forecast estimates" },
    { name: "Ten years in detail", what: "Accounts, what changed each year, sales by part, reports", cmd: "DEEP", share: "company", words: "deep annual reports accounts history segments division region margins" },
    { name: "Why did it move?", what: "The market's part, its sector's and its own", cmd: "WHY", share: "company", words: "reason" },
    { name: "Peers", what: "Beside its closest rivals", cmd: "PEERS", share: "company", words: "compare competitors" },
    { name: "Insiders and analysts", what: "Directors' trades and rating changes", cmd: "INS", share: "company", words: "buying selling target" },
    { name: "Expected move", what: "How far option prices say it could go (US)", cmd: "MOVE", share: "company", words: "options results" },
    { name: "Forecast record", what: "Each week's saved forecast and how it did", cmd: "ACCURACY", share: "any", words: "predict prediction accuracy weekly score methods" },
    { name: "Year by day", what: "Every day of six years as a coloured square", cmd: "DAYS", share: "any", words: "seasons months calendar" },
  ] },
  { title: "A whole market", items: [
    { name: "Companies", what: "Everything in an index, and what moved it", cmd: "MKT", words: "markets members weights table" },
    { name: "Contribution bars", what: "How the big movers add up to the index's move", cmd: "CONTRIB", words: "waterfall" },
    { name: "Heat map", what: "A box per company: size is weight, colour is move", cmd: "HEAT", words: "treemap" },
    { name: "Market health", what: "Whether most companies or only a few are behind it", cmd: "HEALTH", words: "breadth" },
    { name: "Value map", what: "Cheap or dear against expected growth", cmd: "VALUE", words: "pe earnings" },
  ] },
  { title: "Sectors", items: [
    { name: "Sectors", what: "Each sector's gain or loss and its companies", cmd: "SECT", words: "private industries" },
    { name: "Swarm", what: "Every company as a dot, by sector", cmd: "SWARM", words: "beeswarm" },
    { name: "Ranking race", what: "How sectors changed places over time", cmd: "RACE" },
    { name: "Sector rotation", what: "Which are gaining or losing ground", cmd: "ROT", words: "leading lagging" },
  ] },
  { title: "Find ideas", items: [
    { name: "Idea finder", what: "Companies that fit your conditions, in 16 markets", cmd: "FIND", words: "screen search yield" },
    { name: "Trend scanner", what: "Trend and latest signal for all you follow", cmd: "SCAN", key: "F4", words: "rsi" },
    { name: "What happened next", what: "What shares did after each kind of event", cmd: "AFTER", words: "stats history events" },
    { name: "Congress trades", what: "What US politicians bought and sold", cmd: "CONG", words: "politicians senate house" },
  ] },
  { title: "Other people's money", items: [
    { name: "The crowd", what: "What everyone else is doing and fearing, each beside its own past", cmd: "CROWD", words: "sentiment mood fear greed vix skew puts calls credit spreads margin debt flows retail" },
    { name: "Who's buying", what: "Pension funds, hedge funds, banks and small traders in the big markets", cmd: "WHO", words: "cot cftc positions futures smart money retail institutions" },
    { name: "Short selling", what: "How much of each US or Australian share is sold short", cmd: "SHORT", words: "shorts asic asx australia bets against squeeze interest" },
    { name: "Rebalancing", what: "Days when funds have to trade, and which way they lean", cmd: "REBAL", words: "rebalance index month quarter end msci russell pension dates" },
  ] },
  { title: "Your lists compared", items: [
    { name: "Ten years, all companies", what: "Growth, margins, debt and share count side by side", cmd: "DEEP ALL", words: "deep accounts history annual reports" },
    { name: "Against the market", what: "Each share against the S&P 500 or home market", cmd: "VS", words: "versus benchmark" },
    { name: "Moving together", what: "Which shares rise and fall as one", cmd: "CORR", words: "correlation risk" },
    { name: "Suggested mixes", what: "How much of each, by different methods", cmd: "MIX", words: "portfolio weights risk black-litterman" },
  ] },
  { title: "The economy", items: [
    { name: "Brief", what: "The picture in a few lines, and what's new", cmd: "ECON BRIEF", words: "economy summary f12" },
    { name: "Figures", what: "Every figure for a country, with its history", cmd: "ECON FIGURES", words: "economy inflation gdp jobs imf" },
    { name: "Compare countries", what: "Eight economies side by side", cmd: "ECON COMPARE", words: "economy" },
    { name: "Central banks", what: "Who is raising, cutting or holding rates", cmd: "ECON BANKS", words: "economy interest ocr fed rbnz" },
    { name: "World map", what: "Countries by shares, inflation, growth or debt", cmd: "MAP", words: "economy rates unemployment" },
  ] },
  { title: "The app", items: [
    { name: "Add tickers", what: "Put shares on the current watchlist", cmd: "ADD", key: "F8", words: "watchlist" },
    { name: "Pinned panel", what: "Your pinned charts at the side of the screen", cmd: "PANEL", key: "F7", words: "pin side" },
    { name: "Ticker", what: "What scrolls past, and keeping it on screen when minimised", cmd: "TICKER", words: "tape strip indexes settings minimise" },
    { name: "Preview of Window Dock", what: "The prices, graphs, alerts and views sent to the bar at the side of the screen", cmd: "DOCK", words: "windowdock windowsdock card feed" },
    { name: "Settings", what: "Prices, alerts, ticker tape, addresses", cmd: "SET", key: "F9", words: "options" },
    { name: "Sources and log", what: "Which sources work, what failed and when, the background jobs", cmd: "SOURCES", words: "status health error problem crash errors failing" },
    { name: "Backups", what: "The daily copy of your lists, holdings and settings, and putting one back", cmd: "BACKUP", words: "restore save settings" },
    { name: "New versions", what: "What the newest version brings, and installing it", cmd: "UPDATE", words: "update upgrade install version settings" },
    { name: "Help", what: "Every command, and how each page works", cmd: "HELP", key: "F1", words: "commands" },
  ] },
];

/** Every word typed must start a word of the screen's name, purpose, command, group or extra words. */
export function matches(s: Screen, group: string, typed: string): boolean {
  const words = `${s.name} ${s.what} ${s.cmd} ${s.key ?? ""} ${s.words ?? ""} ${group}`.toLowerCase().split(/[^a-z0-9&]+/);
  return typed.toLowerCase().split(/[^a-z0-9&]+/).filter(Boolean).every((t) => words.some((w) => w.startsWith(t)));
}

export interface MenuHooks {
  /** The command of the page on screen, to mark it. */
  here: string;
  /** The share the "One share" pages start on; empty when there is none yet. */
  share: string;
  /** Whether a typed name is a company rather than an index, currency or coin. */
  isCompany: (typed: string) => boolean;
  run: (command: string) => void;
  /** Opens a share's chart (not as a command: some tickers are also command words). */
  chart: (symbol: string) => void;
}

export function closeScreens() {
  document.querySelector(".screens")?.remove();
}

/** Opens the menu, or closes it when it is open. */
export function toggleScreens(hooks: MenuHooks) {
  if (document.querySelector(".screens")) return closeScreens();
  document.querySelector(".modal")?.remove();
  const m = document.createElement("div");
  m.className = "modal screens";
  const isHere = (s: Screen) => !!s.cmd && s.cmd === hooks.here;
  const item = (s: Screen, id: string) => `<button class="scr${isHere(s) ? " here" : ""}" data-id="${id}"${isHere(s) ? ` title="On screen now"` : ""}><b>${esc(s.name)}</b><code>${esc(s.key ?? (s.cmd || "TICKER"))}</code><small>${esc(s.what)}</small></button>`;
  m.innerHTML = `<div role="dialog" aria-label="All screens"><header><b>ALL SCREENS</b><input class="scr-find" spellcheck="false" autocomplete="off" placeholder="Type to narrow: rates, rivals, dividends…"/><span class="muted">Enter opens the marked one · Esc closes</span><button class="tool" data-x title="Close (Esc)">✕</button></header>
    <div class="scr-groups">${SCREENS.map((g, gi) => `<section><h4>${esc(g.title)}${g.items.some((s) => s.share) ? `<input class="scr-share" spellcheck="false" autocomplete="off" value="${esc(hooks.share)}" placeholder="TICKER" title="The share these pages open for"/>` : ""}</h4>${g.items.map((s, i) => item(s, `${gi}.${i}`)).join("")}</section>`).join("")}</div>
    <div class="scr-none muted" hidden>No screen matches. Every command is listed under Help (F1).</div>
    <div class="scr-foot muted">The code beside each name is its key, or what to type in the command line.</div></div>`;
  document.body.appendChild(m);

  const find = m.querySelector<HTMLInputElement>(".scr-find")!;
  const share = m.querySelector<HTMLInputElement>(".scr-share")!;
  const foot = m.querySelector<HTMLElement>(".scr-foot")!;
  const buttons = [...m.querySelectorAll<HTMLButtonElement>(".scr")];
  const screen = (b: HTMLElement) => { const [g, i] = b.dataset.id!.split(".").map(Number); return { s: SCREENS[g].items[i], group: SCREENS[g].title }; };
  const shown = () => buttons.filter((b) => !b.hidden);
  const mark = (b?: HTMLElement) => { buttons.forEach((x) => x.classList.toggle("on", x === b)); b?.scrollIntoView({ block: "nearest" }); };

  const open = (b: HTMLElement) => {
    const { s } = screen(b);
    let cmd = s.cmd;
    if (s.share) {
      const sym = share.value.trim();
      if (!sym || (s.share === "company" && !hooks.isCompany(sym))) {
        foot.textContent = `${s.name} is about one company. Type its ticker in the One share box, such as NVDA or FPH.NZ.`;
        foot.classList.add("ask");
        share.focus();
        share.select();
        mark(b);
        return;
      }
      if (!s.cmd) { closeScreens(); return hooks.chart(sym); }
      cmd = `${s.cmd} ${sym}`;
    }
    closeScreens();
    hooks.run(cmd);
  };
  const narrow = () => {
    buttons.forEach((b) => { const { s, group } = screen(b); b.hidden = !matches(s, group, find.value); });
    m.querySelectorAll<HTMLElement>("section").forEach((x) => (x.hidden = !x.querySelector(".scr:not([hidden])")));
    m.querySelector<HTMLElement>(".scr-none")!.hidden = shown().length > 0;
    // A match on the name comes before one on the description.
    const typed = find.value.trim().toLowerCase();
    mark(typed ? shown().find((b) => screen(b).s.name.toLowerCase().split(" ").some((w) => w.startsWith(typed))) ?? shown()[0] : undefined);
  };

  buttons.forEach((b) => (b.onclick = () => open(b)));
  find.oninput = narrow;
  m.querySelector<HTMLElement>("[data-x]")!.onclick = closeScreens;
  m.onclick = (e) => { if (e.target === m) closeScreens(); };
  m.onkeydown = (e) => {
    const at = shown().findIndex((b) => b.classList.contains("on"));
    if (e.key === "Escape") { e.stopPropagation(); closeScreens(); }
    else if (e.key === "ArrowDown" || e.key === "ArrowUp") {
      e.preventDefault();
      const all = shown(), by = e.key === "ArrowDown" ? 1 : -1;
      if (all.length) mark(all[at < 0 ? (by > 0 ? 0 : all.length - 1) : (at + by + all.length) % all.length]);
    } else if (e.key === "Enter" && e.target instanceof HTMLInputElement) {
      e.preventDefault();
      // Enter in the share box with nothing marked opens its chart.
      const b = shown()[at] ?? (e.target === share ? buttons.find((x) => screen(x).s.share) : undefined);
      if (b) open(b);
    }
  };
  find.focus();
}

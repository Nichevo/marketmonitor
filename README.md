# MarketMonitor

A Windows desktop market terminal, written in Rust (Tauri 2). Light, dense, keyboard-first.

- **Highlights** (`TODAY`): ten large points at first with what is most worth a look now, in plain words, the
  most important on top, each with a button to the page behind it. Big moves in a day or a month, highs and lows
  of the year, your own shares, results and rate
  decisions coming up, and what is out of the ordinary elsewhere. A tick puts one away.
- **Workspace** (F2): watchlists with today's sparkline and a year-range bar, chart studio, trend read, long view,
  world markets, macro board (currencies, rates, commodities, crypto) and movers.
  Drag a block by its title bar, or use the BLOCKS menu, to put it in the left or right column,
  above or under the chart, or in the bottom row.
- **All screens** (☰ ALL SCREENS at the top, Ctrl+K, or `MENU`): one menu of every page, grouped by what
  it is for. Type to narrow it; pages about one share open for the ticker in its box.
- **Chart studio**: 1D to MAX (back to the first trading day Yahoo has), candles / line / area,
  20/50/200-day averages, Bollinger bands, volume, RSI and MACD panes, log scale, support and
  resistance, the computed trend line, signal markers, and your own trend lines and levels.
  Right-click any share to open it in this chart (G1) or in a second one under it (G2).
- **Charts in NZ dollars** (NZ$ on the chart studio, G2 and the graph wall, or `NZD`): a share or index
  from abroad with each bar at the exchange rate of its own time, and the change split into what the
  share did and what its currency did. Yahoo's exchange rates start in December 2003.
- **Forecasts** (FORECAST on the chart studio): lines for where a share might go, each switched on or
  off: a likely range from how jumpy it is (GARCH), the recent trend, long-run growth, a pull back to
  its average, what followed similar past stretches, their average, analysts' targets and option
  prices. On 1D it is the likely range for the rest of the day; 5D and 1M look up to a month ahead.
  HOW GOOD? tries each on the share's own past against saying the price won't move.
- **Weekly forecasts** (WEEKLY on the same strip, the FORECASTS box, and `ACCURACY`): each weekend the
  coming week's forecast is saved for every share whose prices are kept, never changed, and measured when the week
  is over. The year before is worked out afterwards from the prices known at the time, and marked so.
- **Graph wall** (F3): a small live chart for every market, macro series and watchlist entry.
- **Trend scanner** (F4): short/medium/long trend, RSI, distance from 52-week high and low, and
  the latest signal for everything you follow, sortable.
- **Economic calendar** (F10): a month at a glance like a bank's monthly economic calendar.
  Central bank decisions, data releases (forecast, previous and actual), public holidays, and
  results and dividend dates of watchlist companies, for NZ, Australia, the US, Europe, the UK,
  Japan and China, and twenty more economies under MORE. Results come within a few minutes, with
  what the figure before was changed to; click a release for its past results against the
  forecasts. Dates and times are New Zealand time. REBALANCING adds the days when funds have to trade.
- **News** (pane under the chart, full page F11): stories from Newsdesk about your watchlist
  companies, Newsdesk's markets and finance topic, and the share on screen. Click a headline to
  open it in Newsdesk.
- **Chart events and news**: EVENTS marks results, dividends, splits and annual/quarterly
  reports, plus the big releases and rate decisions for the share's own market; NEWS marks
  stories from Newsdesk. Point at a bar to read them; a strip lists what is coming up.
- **Markets** (`MKT`, or `MKT S&P 500`): the companies in an index. Each one's weight, its move over
  a day to five years, and the percentage points it added to or took off the index, with value, P/E,
  yield, 52-week place and analysts' view. Sort, search, or narrow to a sector. Sixteen markets,
  from the NZX 50 and S&P 500 to the Nikkei and Nifty.
- **Contribution bars** (`CONTRIB`, or `CONTRIB NZX 50`): on the Markets page, how the biggest risers and
  fallers, or the sectors, add up to the index's move.
- **Heat map** (`HEAT`, or `HEAT S&P 500`): a box for every company in a market, grouped by sector,
  sized by its weight and coloured by its move.
- **Value map** (`VALUE`, or `VALUE NZX 50`): a dot for every company, by its P/E on the last 12 months
  and how much higher analysts expect profit to be in the next financial year, with the cheap and
  growing ones listed. Growth can start from the last 12 months or from this year's forecast.
- **Ranking race** (`RACE`, or `RACE S&P 500`): how a market's sectors changed places over 3 months to
  2 years.
- **Year by day** (`DAYS NVDA`, `DAYS NZX 50`): every trading day of the last six years as a coloured
  square, each month's move and how that month usually goes.
- **World map** (`MAP`, on the Economy page): countries coloured by share market, inflation, growth,
  unemployment, government debt or central bank rate.
- **Sectors** (`SECT`): what each sector gained or lost over the period, its best and worst company,
  the companies in it, private companies in the same line of business, and sectors compared
  across markets.
- **Market health** (`HEALTH`): whether most companies or only a few are behind a rise or fall. The share
  of companies above their 50- and 200-day averages over two years, the index against the average
  company, and new highs and lows, for every market and sector.
- **Swarm** (`SWARM`, or `SWARM S&P 500`): the Sectors page as a chart. A row for each sector and a dot
  for each company, placed by its move, sized by its weight, with watched shares ringed.
- **Sector rotation** (`ROT`): sectors placed by how they did against their market over a longer stretch
  and lately: leading, slipping, lagging or catching up, with their path over the last weeks.
- **Idea finder** (`FIND NZX, yield > 5, above 200d`): every company in the sixteen markets that fits
  typed conditions, with ready-made ideas and saved searches.
- **Short selling** (`SHORT`): how much of each US or Australian share is sold short, what is rising and
  falling, its past reports and the days needed to buy it all back. Also beside the share's price.
- **Who's buying** (`WHO`, or `WHO GOLD`): what big investors (pension funds, insurers), hedge funds, dealers
  and small traders hold in the futures on 17 big markets, each against its own past, with what the
  market did after a group was last that far to one side. It is not a signal to buy or sell.
- **Crowd** (`CROWD`): short selling, puts against calls, worry in the lending market, borrowed money,
  small traders' bets and money going in and out of funds on one page, each against its own past.
- **Rebalancing** (`REBAL`): when index funds and balanced funds have to trade over the coming year, which way
  the month end leans, and how shares really moved around past month ends.
- **Why did it move?** (`WHY NVDA`, `WHY NVDA 1M`): a share's move split into the market's part, its
  sector's and its own, with the results, rating changes, dividends, insider trades and news from
  then, and its biggest days of the past year.
- **My shares** (`MINE`): paste a holdings table from a spreadsheet to see what your own shares are
  worth, what drove the gain (markets, sectors, the companies, the exchange rate), how they did
  against the S&P 500 and NZX 50, and what is over your limits. Holdings stay in the local database.
- **My returns** (`RETURNS`, or SINCE BOUGHT on the My shares page): what your shares have earned since
  you bought them, a year, with dividends and sales counted, next to the same money put into the
  S&P 500 and the NZX 50 on the same days. Read the trades from a broker's CSV file, paste a table with
  a date, a ticker and units, or type them. Without an amount, that day's closing price is used.
- **Ten years in detail** (`DEEP NVDA`, `DEEP ALL`): 15 years or so of accounts, what changed each
  year, sales by division, product and region, and the last ten annual reports, downloaded and read
  one by one by the local model. Each company is shown
  beside its rivals and the leaders of its industry, and `DEEP ALL` puts all of them side by side. Figures come
  from the SEC, or from a file you put in `data/history/SYMBOL.json` for companies that don't file
  there; Yahoo fills the newest years. New annual reports are added by themselves (see below).
- **Peers** (`PEERS NVDA`): a company beside the ones in its industry nearest in size, and private
  companies in the same line of business.
- **Insiders and analysts** (`INS NVDA`): directors' and officers' trades, rating and target changes,
  and the latest across your watchlists. Yahoo has these mainly for US shares.
- **Expected move** (`MOVE NVDA`): how far option prices say a US share could go by each expiry and on
  its next results, beside what past results did, and whether puts or calls are ahead.
- **Alerts** (`ALERT NVDA > 200`, `ALERTS`): price levels, results due, insider buying and rating
  changes, a sector pulling away from its market, an economic result that surprises, a member of
  Congress trading a share you follow, a market turning stressed, a price outside its weekly
  forecast's range, and short sellers piling into a US or ASX share, with a list of past alerts. Each kind can pop
  up in Windows, show in the app only, just go on the list, or be off, with its own limits, for the
  watchlists you pick. Quiet hours, pausing, a share's own step (`ALERT NVDA 8%`) and `MUTE NVDA`.
- **Stopped shares**: one that was taken over, renamed or taken off its exchange is marked STOPPED, and
  one without a trade for two weeks NO TRADES. An alert says so once, and Yahoo is then only asked now and then.
- **Ticker** (`TICKER`): watchlist companies with share market indexes mixed in, mostly the ones
  trading now, and a news ticker with each company's price beside its story. When the window is
  minimised (or always, if you choose) it can stay along the top of the screen, with other windows starting below it. Right-click
  it for its settings. It can also be left for the separate Window Dock app to place.
- **Tray and pinned panel**: closing the window keeps it in the tray. Pin charts (F6) to a narrow
  always-on-top panel (F7) docked to the right edge of the screen. Drag the lines between its charts, movers and
  news to size them, or use SIZES to choose which shrinks first when the panel is short of space.
- **Alerts**: a notification when a watchlist share moves 3% in a day, once a day for each share (and
  at 6%, 9%… if you choose).
- **Window Dock**: the separate Window Dock app can show today's change for up to 6 shares or markets
  (right-click one, Show on Window Dock; the list is in Settings), each with a graph of its last 5 trading days. `DOCK` shows a preview of everything it is sent. Its card can show all in one: your
  list's biggest moves, the nearest price levels, what's next, and markets that aren't on the bar. Four longer views of the same can be turned on in Settings. Moves and price levels also put a red dot
  on MarketMonitor's button there, until the main window is next opened or for a day. They are shared through
  `%LOCALAPPDATA%\WindowDock\feeds\marketmonitor.json`, rewritten every 15 seconds and deleted on quitting.
- **Prices for your other programs**: one that never goes online itself can leave a list of symbols in a
  folder on the PC and gets their closes and newest prices back in a file ([how](#prices-for-other-programs)).
- **Newsletter reader** (off until switched on in Settings): writes one small page of market moves for a reader
  on this PC, after Wall Street closes and after the ASX closes ([what is in it](#a-page-for-the-newsletter-reader)).
- **Simplicity's funds** (`SEARCH simplicity`): the unit prices of its 17 New Zealand funds since each began, with symbols of
  their own such as `NZ-SHARE.SIMP` and `KS-GROWTH.SIMP`. A price comes a working day or two after its day.
- **Command line**: type `NVDA 5Y`, `ADD FPH.NZ, 2330.TW`, `WL Chips`, `SEARCH fisher paykel`,
  `PIN`, `WALL`, `SCAN`, `CAL MAR`, `HELP`. Press `/` to jump to it.

## Install

Download the installer from the newest [release](https://github.com/Nichevo/marketmonitor/releases)
and run it. It installs for the current user only; no admin rights needed. Windows SmartScreen may
warn because the installer is not code-signed: choose *More info → Run anyway*.

After that it updates itself when you say so: **NEW VERSION** in the bottom bar (or `UPDATE`) shows
what is new and has the button. The installer must have the SHA-256 that GitHub gives for it, your
lists and settings are backed up first, and the program opens again by itself. Settings turns the
looking off, and can have it open in the tray when Windows starts.

Every merge into `main` becomes a version once all checks have passed; its number is that of the
build. Pull request builds are not published, but their installer is an artifact of the run.

## Where data is kept

Everything lives in one SQLite file, `data\marketmonitor.db`, under:

1. the folder in the `MARKETMONITOR_HOME` environment variable, if set;
2. otherwise `D:\Marketmonitor` when a D: drive exists;
3. otherwise `%APPDATA%\MarketMonitor`.

Each symbol's full history downloads once (daily and monthly back to the start, hourly for two
years, 5-minute for 60 days). After that only new bars are fetched. 5-minute bars older than 60
days are folded into hourly bars to keep the file small. Settings → *Delete downloaded prices*
starts afresh and keeps watchlists, pins, settings and the results of past releases.

Every share the screens name (Congress trades, index and sector members, shares in the news) gets
the same history in the background, then its daily prices every day. The first time takes a few
hours and a few GB.

### Prices for other programs

A program on the same PC can ask for prices with a file `%LOCALAPPDATA%\MarketMonitor prices\<name>.wanted.json`:

```json
{ "symbols": ["DEMO.NZ", "NZDUSD=X"] }
```

While MarketMonitor runs (in the tray will do) it looks there every 15 seconds and answers with `<name>.prices.json`:

```json
{
  "app": "MarketMonitor",
  "saved": "2027-01-21T06:00:00Z",
  "prices": [
    {
      "symbol": "DEMO.NZ",
      "currency": "NZD",
      "closes": { "2027-01-20": 2.45, "2027-01-21": 2.5 },
      "last": { "at": "2027-01-21T03:45:00Z", "price": 2.5 }
    }
  ],
  "unknown": []
}
```

`closes` goes back a year, by the date on the symbol's own exchange, and leaves out a day that isn't over yet.
`last` is the newest price. Prices in pence are `GBp`, as Yahoo has them. A symbol in neither list is still
being downloaded. `saved` moves on at least every half hour, unless Yahoo can't be reached. Up to 300 symbols a
list; anything else in the list is ignored.

`closes` goes back a year. A program that needs more says from which day on, for the symbols where it does:

```json
{ "symbols": ["DEMO.NZ", "NZDUSD=X"], "since": { "DEMO.NZ": "2017-01-01" } }
```

Those closes are then in `<name>.past.json`, as far back as Yahoo has them. It is written again after each
download of new closes, not with every new price:

```json
{ "app": "MarketMonitor", "saved": "2027-01-21T06:00:00Z", "closes": { "DEMO.NZ": { "2017-01-03": 1.2, "2017-01-04": 1.21 } } }
```

### A page for the newsletter reader

With the switch in Settings on, MarketMonitor writes `%LOCALAPPDATA%\MarketMonitor prices\reader.markets.json`: 45
minutes after New York closes and 45 minutes after the ASX closes (closing prices are up to 20 minutes late), when that market
traded, and at most two more in a New Zealand day when the S&P 500, NZX 50 or ASX 200 has moved 3 usual days since the last one. A
time missed while the PC was off is made up for at the next start. Switching it off deletes the file.

It has 12 markets with a month of closes, a breakdown by sector and company of a share index that moved 3 usual days, up to
6 companies of those three indexes that did (split into market, sector and own part, with a Newsdesk story and company results
from around that time), economic figures of the last day or since the last file, and the next important ones. Changes are fractions, an interest
rate's are percentage points; times are UTC and a `day` in `coming` is New Zealand's date. Holdings, watchlists, price levels,
alerts and the exchanges' announcements are never in it and don't affect what is.

### Announcements

`ANN` lists what companies told NZX and the ASX: yours, one share's (`ANN ZZQ.NZ`) or a whole
exchange's, with the share's change that day. Paperwork (fund values, share counts, directors' and
large holders' notices) is left out unless you ask for everything. Price-sensitive ones and trading
halts of the companies you follow are also among the news and on the ticker, marked A on the chart, and
can set off an alert. Only headlines are kept; a click opens the announcement at its exchange.

### When something doesn't work

The light in the bottom bar turns orange when an outside source keeps failing, a background job
crashed or the backup failed. Click it (or type `SOURCES`) for when each source last worked and what
is wrong, what each background job is doing, and the log. A job that crashes is started again by
itself. The log is in `data\logs`; it holds no share names or amounts.

### Backups

Once a day a small copy of what can't be downloaded again goes to `data\backups`, or to the folder
chosen in Settings (one on another disk or in Dropbox also survives a broken disk): watchlists, pins,
holdings, alerts, settings, the window's layout and drawings, weekly forecasts, results of past
releases, NZX announcements, and what was read from company reports. Prices are left out. They are kept daily for a week,
weekly for two months, then monthly for a year. Settings → *Backups* makes one at once or puts one
back; what is there at the time is backed up first. If the database is ever damaged, MarketMonitor sets
it aside, starts a new one and offers the latest backup.

Each backup is an ordinary SQLite file and holds your holdings and API keys, so keep the folder private.

### Related companies

Each company you follow brings in its rivals and the leaders of its industry, whose accounts are
downloaded too. `data/related.json` names them, with a few words on why:

```json
{ "ZZQ.NZ": [{ "symbol": "ZZB", "name": "Example Widgets", "why": "Makes the same widgets" }] }
```

A company the file leaves out gets the two largest and the three nearest in size in its own industry,
from the markets already downloaded; an empty list (`[]`) gives it none. A `.NZ` or `.AX` company with
only Yahoo's few years also goes back up to ten years through its older annual reports, each of which
prints the year before beside its own.

### Yearly accounts and new annual reports

`data/history/SYMBOL.json` is a file of your own for a company that does not file with the SEC. The
app only reads it. When the company's next annual report comes out, the app downloads it, finds last
year's figures in it and takes this year's from beside them, checks that totals add up, and leaves
blank what it is not sure of. The new year goes into `data/history/added/SYMBOL.json`, never over a
figure already held, and a copy from before each change is kept in `data/history/added/backup`. A
year you later put into your own file wins over the added one.

New reports are looked for daily once a year has ended: for `.NZ` and `.AX` shares on ASX's
announcement list (many NZX companies are listed there too; the service is for personal use), and for
others where the file says:

```json
"reports": { "page": "https://example.com/reports/annual-report-{year}/" }
"reports": { "page": "https://example.com/sitemap.xml", "link": ["/news/{next}/", "annual-report|full-year"] }
```

`{year}` is the financial year and `{next}` the year after. `link` lists what the report's address has
to contain. Companies that file with the SEC need no file; their newest report comes once a contact is
set in Settings. Years a source stops giving are kept.

## Data sources

- Yahoo Finance chart and search endpoints (unofficial, free, may be delayed or change).
  Quotes every 30 s for markets that are open, every 15 min for closed ones.
- Simplicity's website for the unit prices of its own funds, which Yahoo doesn't have: one CSV for each fund, asked for
  a few times a day at most. When a file isn't at its address any more, the page of the fund says where it is.
- Calendar: Yahoo's economic calendar (27 economies: results, the figure before and its revision,
  five weeks ahead; twice a day, and every few minutes while a result is due. It keeps only the
  latest result of each release, so the app saves them all), ForexFactory's weekly calendar
  (forecasts for this week and next, every
  3 hours), interest.co.nz (NZ releases with actual figures, back six months), Nager.Date (public
  holidays), central bank meeting dates built in (RBNZ, RBA, Fed, ECB, BoE, BoJ, BoC, through 2027).
- Company dates: Yahoo (results with expected and reported earnings per share, ex-dividend
  dates, splits, US 10-K/10-Q filings), refreshed daily for watchlist shares.
- Announcements: NZX's public page of the latest 200 (about two days' worth, so they are saved) and the
  ASX's lists of today and the working day before, every ten minutes while companies report and
  seldom otherwise; a company's own past ones from the ASX. For your own reading: both exchanges
  limit other uses.
- Short selling: ASIC's table for every trading day, about four working days later. The past year is
  read once, a few days at a time, and only when you follow an ASX share or open the page. For US shares,
  Yahoo's copy of the exchanges' report, new twice a month and about ten days late. It gives only the newest
  one and the one before, so the app keeps the reports it has seen.
- Who's buying: the US futures regulator's reports of who holds what (CFTC, Commitments of Traders), back to
  2006, new twice a week.
- Crowd: Yahoo (VIX, VIX3M, SKEW, two bond funds, options on the S&P 500 fund SPY), the CFTC, and with a
  FRED key the gap between company and government borrowing rates, what people keep in cash funds, and the
  Federal Reserve's quarterly figures for money borrowed from brokers and for the shares that funds bought.
  Puts against calls has no free history, so it builds up from the first day the app reads it.
- Rebalance dates are worked out by rule from each index's published timetable, not downloaded.
- Index members: Yahoo for most; a public list on GitHub for the S&P 500; lists built into the app for
  the NZX 50 (replaceable in Settings) and Euro Stoxx 50. Yahoo has none for the Nikkei, KOSPI, Taiwan
  and CSI 300, so those pages use the largest companies on the exchange. The biggest weights
  come from a fund that tracks the index; the rest are estimated from company size.
- Private companies: about a hundred that Yahoo estimates a share price for (private share sales and
  funding rounds). Treat them as rough.
- News: Newsdesk's local API (`/api/entity/company:SYMBOL/stories`), default
  `http://127.0.0.1:8020` (Settings).

- Economy (F12): Worldmodel's local API, default `http://127.0.0.1:8000` (Settings), with FRED for
  what it lacks and the IMF's outlook (its data service for programs, once a week). The short read is written by rules in `mm-core`, not a model.

## Build from source

Needs Rust (stable) and Node 22. On Linux also the WebKitGTK dev packages (see the workflow).

```sh
cd app
npm ci
npm run dev          # screens in a browser with made-up demo data
npx tauri dev        # the desktop app
npx tauri build      # installer in target/release/bundle/nsis
cargo test --workspace
```

## Layout

| Path | What |
| --- | --- |
| `crates/mm-core` | Pure calculations: bars, indicators, trend read, long view, symbols, market hours, calendar merge |
| `crates/mm-sources` | Yahoo, Simplicity, calendar feeds and Newsdesk: URL building and parsing (tested on made-up answers) plus fetching |
| `crates/mm-store` | The SQLite store: bars, quotes, watchlists, pins, settings, and its backups |
| `crates/mm-service` | Sync (quotes, history top-ups), chart ranges, scanner, alerts |
| `app/src-tauri` | Desktop shell: window, tray, pinned panel, poller, commands |
| `app/src` | Screens (TypeScript, lightweight-charts) |

See `SECURITY.md` for what must never go into this repository.

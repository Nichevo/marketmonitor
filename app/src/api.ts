// Calls into the Rust side. Opened in a plain browser (npm run dev), the screens use made-up
// demo data from mock.ts instead, so the layout can be worked on without the desktop app.

import type { HighlightsView, RebalanceView, PositionsView, FuturesFull, CrowdView, DockPreview, DockSwitch, ShareShort, ShortView, Announced, AnnounceQuery, AnnounceView, BackupsView, UpdateView, Startup, Light, UpkeepView, Restored, ChartForecast, ForecastScores, DeepList, DeepView, HoldingRow, ReadTrades, ReturnsView, Trade, SharesEvents, SharesView, AlertPrefs, AlertsView, WhyView, PeersView, PeopleView, MoveView, HealthRow, HealthView, RotationView, RaceView, DaysView, WorldView, FindView, Alert, Analysis, AppInfo, CalEvent, CalMonth, ChartData, CompanyPage, ReportAnswer, ReportDetail, ReportModels, ReportRow, EconHistory, ReleaseHistory, EconomyPage, EconBrief, CompareRow, BanksPage, Found, Movers, News, NewsFeed, Pin, Quote, TapeItem, ScanRow, Watchlist, Forecast, ForecastInputs, WatchInfo, CongressQuery, CongressView, AfterQuery, AfterView, RegimeRead, CorrQuery, CorrView, MixQuery, MixView, VsView, GridRow, MarketName, MarketView, PrivateView } from "./types";
import * as mock from "./mock";

export const inTauri = typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;

async function call<T>(cmd: string, args: Record<string, unknown> = {}): Promise<T> {
  if (!inTauri) return mock.answer(cmd, args) as Promise<T>;
  const { invoke } = await import("@tauri-apps/api/core");
  return invoke<T>(cmd, args);
}

export async function on<T>(event: string, fn: (payload: T) => void): Promise<void> {
  if (!inTauri) {
    mock.on(event, fn as (p: unknown) => void);
    return;
  }
  const { listen } = await import("@tauri-apps/api/event");
  await listen<T>(event, (e) => fn(e.payload));
}

export const api = {
  appInfo: () => call<AppInfo>("app_info"),
  watchlists: () => call<Watchlist[]>("watchlists"),
  createWatchlist: (name: string) => call<number>("create_watchlist", { name }),
  renameWatchlist: (id: number, name: string) => call<void>("rename_watchlist", { id, name }),
  deleteWatchlist: (id: number) => call<void>("delete_watchlist", { id }),
  addItems: (id: number, text: string) => call<number>("add_items", { id, text }),
  removeItem: (id: number) => call<void>("remove_item", { id }),
  quotes: () => call<Quote[]>("quotes"),
  tape: () => call<TapeItem[]>("tape"),
  openMain: (symbol?: string) => call<void>("open_main", { symbol: symbol ?? null }),
  /** On a symbol, the menu can also put it on Window Dock. */
  tickerMenu: (symbol?: string) => call<void>("ticker_menu", { symbol: symbol ?? null }),
  /** Puts a symbol among the prices on Window Dock, or takes it off. */
  dockShow: (symbol: string, on: boolean) => call<string>("dock_show", { symbol, on }),
  /** The views offered to Window Dock, each with its setting. */
  dockPreview: () => call<DockPreview>("dock_preview"),
  dockSwitches: () => call<DockSwitch[]>("dock_switches"),
  hideStrip: () => call<void>("hide_strip"),
  /** `home`: in NZ dollars, where that can be done. */
  chart: (symbol: string, range: string, home = false) => call<ChartData>("chart", { symbol, range, home }),
  chartForecast: (symbol: string, range: string, ahead: string, analysts: boolean, options: boolean) => call<ChartForecast>("chart_forecast", { symbol, range, ahead, analysts, options }),
  weeklyForecast: (symbol: string, range: string, week: number | null) => call<ChartForecast>("weekly_forecast", { symbol, range, week }),
  forecastScores: (scope: string, aheadOnly: boolean, days: number | null) => call<ForecastScores>("forecast_scores", { scope, aheadOnly, days }),
  calendarMonth: (year: number, month: number) => call<CalMonth>("calendar_month", { year, month }),
  company: (symbol: string, refresh = false) => call<CompanyPage>("company", { symbol, refresh }),
  watchInfo: (symbols: string[]) => call<WatchInfo[]>("watch_info", { symbols }),
  announcements: (query: AnnounceQuery) => call<AnnounceView>("announcements", { query }),
  shareAnnouncements: (symbol: string, days: number) => call<Announced[]>("share_announcements", { symbol, days }),
  shortSelling: (query: { market: string; scope: string; words: string }) => call<ShortView>("short_selling", { query }),
  shareShort: (symbol: string) => call<ShareShort | null>("share_short", { symbol }),
  rebalancing: () => call<RebalanceView>("rebalancing"),
  positions: () => call<PositionsView>("positions"),
  marketPositions: (code: string) => call<FuturesFull>("market_positions", { code }),
  crowd: () => call<CrowdView>("crowd"),
  highlights: () => call<HighlightsView>("highlights"),
  tickHighlights: (ids: string[], done: boolean) => call<void>("tick_highlights", { ids, done }),
  congress: (query: CongressQuery) => call<CongressView>("congress", { query }),
  after: (query: AfterQuery) => call<AfterView>("after", { query }),
  regimes: () => call<RegimeRead[]>("regimes"),
  marketNames: () => call<MarketName[]>("market_names"),
  marketView: (symbol: string, period: string) => call<MarketView>("market_view", { symbol, period }),
  privateMarket: (period: string) => call<PrivateView>("private_market", { period }),
  sectorGrid: (period: string) => call<GridRow[]>("sector_grid", { period }),
  marketHealth: (symbol: string, period: string) => call<HealthView>("market_health", { symbol, period }),
  healthBoard: (period: string) => call<HealthRow[]>("health_board", { period }),
  sectorRotation: (symbol: string, short: number, long: number) => call<RotationView>("sector_rotation", { symbol, short, long }),
  sectorRace: (symbol: string, weeks: number, step: number) => call<RaceView>("sector_race", { symbol, weeks, step }),
  yearDays: (symbol: string) => call<DaysView>("year_days", { symbol }),
  worldMap: (period: string) => call<WorldView>("world_map", { period }),
  why: (symbol: string, period: string) => call<WhyView>("why", { symbol, period }),
  peers: (symbol: string) => call<PeersView>("peers", { symbol }),
  people: (symbol: string) => call<PeopleView>("people", { symbol }),
  expectedMoves: (symbol: string) => call<MoveView>("expected_moves", { symbol }),
  readHoldings: (text: string) => call<{ rows: HoldingRow[]; skipped: number }>("read_holdings", { text }),
  saveHoldings: (rows: HoldingRow[]) => call<void>("save_holdings", { rows }),
  myShares: (period: string) => call<SharesView>("my_shares", { period }),
  mySharesEvents: (period: string) => call<SharesEvents>("my_shares_events", { period }),
  readTrades: (text: string) => call<ReadTrades>("read_trades", { text }),
  saveTrades: (trades: Trade[], add: boolean) => call<number>("save_trades", { trades, add }),
  myReturns: (symbol: string | null) => call<ReturnsView>("my_returns", { symbol }),
  alertsView: () => call<AlertsView>("alerts_view"),
  addAlert: (text: string) => call<string>("add_alert", { text }),
  changeAlert: (id: number, again: boolean) => call<void>("change_alert", { id, again }),
  clearAlertLog: () => call<void>("clear_alert_log"),
  findIdeas: (question: string) => call<FindView>("find_ideas", { question }),
  correlations: (query: CorrQuery) => call<CorrView>("correlations", { query }),
  mix: (query: MixQuery) => call<MixView>("mix", { query }),
  vsMarket: (query: { symbols: string[]; period?: number; own_market?: boolean }) => call<VsView>("vs_market", { query }),
  forecast: (inputs: ForecastInputs) => call<Forecast>("forecast", { inputs }),
  deep: (symbol: string, refresh = false) => call<DeepView>("deep", { symbol, refresh }),
  deepParts: (symbol: string) => call<boolean>("deep_parts", { symbol }),
  deepReports: (symbol: string) => call<number>("deep_reports", { symbol }),
  deepRead: (symbols: string[]) => call<void>("deep_read", { symbols }),
  deepStop: () => call<void>("deep_stop"),
  deepList: () => call<DeepList>("deep_list"),
  reports: (symbol: string) => call<ReportRow[]>("reports", { symbol }),
  addReport: (symbol: string, path: string) => call<ReportRow>("add_report", { symbol, path }),
  report: (id: number) => call<ReportDetail>("report", { id }),
  reportPage: (id: number, page: number) => call<string>("report_page", { id, page }),
  readReport: (id: number) => call<void>("read_report", { id }),
  askReport: (id: number, question: string) => call<ReportAnswer>("ask_report", { id, question }),
  deleteReport: (id: number) => call<void>("delete_report", { id }),
  openReportFile: (id: number) => call<void>("open_report_file", { id }),
  reportModels: () => call<ReportModels>("report_models"),
  economy: (country: string) => call<EconomyPage>("economy", { country }),
  economyBrief: (country: string) => call<EconBrief>("economy_brief", { country }),
  economyBanks: (country: string) => call<BanksPage>("economy_banks", { country }),
  economyCompare: () => call<CompareRow[]>("economy_compare"),
  econHistory: (key: string) => call<EconHistory>("econ_history", { key }),
  releaseHistory: (country: string, title: string) => call<ReleaseHistory>("release_history", { country, title }),
  chartEvents: (symbol: string, years: number) => call<CalEvent[]>("chart_events", { symbol, years }),
  news: (symbol: string, days: number) => call<News>("news", { symbol, days }),
  newsFeed: (symbol: string, days: number) => call<NewsFeed>("news_feed", { symbol, days }),
  openStory: (url: string) => call<void>("open_story", { url }),
  openWeb: (url: string) => call<void>("open_web", { url }),
  analysis: (symbol: string, home = false) => call<Analysis>("analysis", { symbol, home }),
  scanner: (symbols: string[]) => call<ScanRow[]>("scanner", { symbols }),
  movers: (symbols: string[], n: number) => call<Movers>("movers", { symbols, n }),
  sparklines: (symbols: string[]) => call<Record<string, [number, number][]>>("sparklines", { symbols }),
  search: (query: string) => call<Found[]>("search", { query }),
  pins: () => call<Pin[]>("pins"),
  addPin: (kind: string, symbol: string, range: string) => call<number>("add_pin", { kind, symbol, range }),
  removePin: (id: number) => call<void>("remove_pin", { id }),
  orderPins: (ids: number[]) => call<void>("order_pins", { ids }),
  openPinned: () => call<void>("open_pinned"),
  closePinned: () => call<void>("close_pinned"),
  togglePinned: () => call<boolean>("toggle_pinned"),
  quit: () => call<void>("quit_app"),
  pinnedOnTop: (on: boolean) => call<void>("pinned_on_top", { on }),
  /** Minutes, "morning", "on" (until resumed) or "off" (alerts on again). */
  pauseAlerts: (how: string) => call<void>("pause_alerts", { how }),
  saveAlertPrefs: (prefs: AlertPrefs) => call<void>("save_alert_prefs", { prefs }),
  /** A share's own step for moves; 0 mutes it, null puts it back with the rest. */
  ownAlert: (symbol: string, step: number | null) => call<string>("own_alert", { symbol, step }),
  testAlert: () => call<void>("test_alert"),
  settings: () => call<Record<string, string>>("settings"),
  setSetting: (key: string, value: string) => call<void>("set_setting", { key, value }),
  refreshNow: () => call<void>("refresh_now"),
  clearDownloads: () => call<void>("clear_downloads"),
  upkeep: () => call<UpkeepView>("upkeep"),
  light: () => call<Light>("light"),
  openLogs: () => call<void>("open_logs"),
  startup: () => call<Startup>("startup"),
  setStartup: (on: boolean) => call<Startup>("set_startup", { on }),
  updates: () => call<UpdateView>("updates"),
  lookForUpdates: () => call<UpdateView>("look_for_updates"),
  /** Fetches the newest version, then closes to install it. */
  installUpdate: () => call<void>("install_update"),
  backups: () => call<BackupsView>("backups"),
  /** The window's layout and choices, for the next backup. */
  keepUi: (json: string) => call<void>("keep_ui", { json }),
  backUpNow: () => call<void>("back_up_now"),
  restoreBackup: (file: string) => call<Restored>("restore_backup", { file }),
  reloadWindows: () => call<void>("reload_windows"),
  redownload: (symbol: string) => call<void>("redownload", { symbol }),
};

export type { Alert };

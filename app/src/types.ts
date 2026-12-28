// Shapes of what the Rust side sends (see crates/mm-service and crates/mm-store).

export interface Bar { t: number; o: number; h: number; l: number; c: number; v: number }

/** No longer trades: a wrong ticker, one Yahoo no longer has, or weeks without a trade. */
export type Stopped = "unknown" | "gone" | "quiet";
export interface Quote {
  stopped?: Stopped | null;
  symbol: string;
  name?: string | null;
  currency?: string | null;
  exchange?: string | null;
  price?: number | null;
  prev_close?: number | null;
  day_high?: number | null;
  day_low?: number | null;
  volume?: number | null;
  market_time?: number | null;
  updated_at: number;
  error?: string | null;
}

/** One thing in the ticker; `open` is set for share market indexes only. */
export interface TapeItem { symbol: string; open: boolean | null }

/** A view offered to Window Dock, and the setting that turns it on. */
export interface DockSwitch { key: string; name: string; what: string; on: boolean }
/** What Window Dock's file holds; see dock.rs, dockprices.rs and dockviews.rs. */
export interface DockGraph { values: (number | null)[]; from: string; to: string }
export interface DockNumber { label: string; name: string; value: string; level?: string; detail: string; graph?: DockGraph }
export interface DockRow { label: string; value?: string; level?: string; share?: number; values?: number[] }
export interface DockPreview {
  /** Whether Window Dock is on this PC; without it nothing is written. */
  installed: boolean;
  now: number;
  written: number | null;
  numbers: DockNumber[];
  alerts: { id: string; title: string; detail: string }[];
  views: { id: string; name: string; rows: DockRow[] }[];
}

export interface Item { id: number; symbol: string; label: string }
export interface Watchlist { id: number; name: string; items: Item[] }
export interface Pin { id: number; kind: string; symbol: string; range: string }
export interface Fixed { symbol: string; label: string; group: string }

export interface AppInfo {
  version: string;
  home: string;
  markets: Fixed[];
  macro_board: Fixed[];
}

export type Dir = "Up" | "Down" | "Sideways";

export interface Band { mid: number; upper: number; lower: number }
export interface Macd { macd: number; signal: number; hist: number }

export interface ChartData {
  symbol: string;
  range: string;
  bar_label: string;
  bars: Bar[];
  sma20: (number | null)[];
  sma50: (number | null)[];
  sma200: (number | null)[];
  /** Kalman trend: smoothed price and its daily change in percent. */
  kalman: ([number, number] | null)[];
  /** The market to compare with and its close as of each bar (daily and longer charts). */
  market_symbol?: string | null; market_name?: string | null; market?: (number | null)[];
  bands: (Band | null)[];
  rsi: (number | null)[];
  macd: (Macd | null)[];
  change_pct: number | null;
  high: number | null;
  low: number | null;
  /** Set when the chart was turned into NZ dollars. */
  abroad?: Abroad | null;
  /** NZ dollars were asked for, but it stays as it is: why. */
  as_is?: string | null;
}
/** The currency a chart came from: NZ dollars for one of it as of each bar, and for one of the
 *  price's own units (a penny) now; the change in its own currency, and that currency's own. */
export interface Abroad { currency: string; rates: (number | null)[]; each: number; own_pct: number | null; rate_pct: number | null; from: number | null }

/** How a method did when tried on a share's own past. */
export interface ForecastTest { tries: number; separate: number; miss: number | null; miss_still: number | null; inside: number | null; verdict: string | null }
/** One forecast method: prices at each date, as a line, a range or both. */
export interface ForecastPath { key: string; mid: number[]; low: number[]; high: number[]; low50: number[]; high50: number[]; how: string; test: ForecastTest | null }
/** Days are counted from 1970. */
export interface ChartForecast {
  symbol: string; start: number; start_day: number; days: number[]; times: number[]; ahead: number; paths: ForecastPath[]; missing: [string, string][]; note: string | null;
  week: { monday: number; made_at: number; made_ahead: boolean; finished: boolean; real: number | null; older: boolean; newer: boolean } | null;
}
export interface WeekRow { week: number; ahead: boolean; finished: boolean; said: Record<string, number>; low: number; high: number; real: number | null; inside: boolean | null }
export interface WeekGroup { week: number; symbol: string; name: string; tries: number; ahead: number; miss: Record<string, number>; still: number; inside: number }
export interface ForecastScores {
  symbol: string; name: string; inside: number | null; tries: number; ahead: number; rows: WeekRow[]; weeks: WeekGroup[]; shares: WeekGroup[];
  choices: { scope: string; name: string; shares: number }[]; watched: [string, string][]; everything: number;
  methods: [string, { tries: number; weeks: number; miss: number; miss_still: number; right_way: number; verdict: string }][];
}

export interface Row { label: string; value: string; why: string; tone: number }
export interface Signal { t: number; text: string; tone: number }
export interface Line { kind: string; t1: number; p1: number; t2: number; p2: number; now: number }

export interface TrendRead {
  short: Dir;
  medium: Dir;
  long: Dir | null;
  rows: Row[];
  support: number | null;
  resistance: number | null;
  trend_line: Line | null;
  signals: Signal[];
  high_52w: number;
  low_52w: number;
}

export interface LongStats {
  years: number;
  growth_a_year: number;
  worst_fall: number;
  worst_fall_year: number;
  years_up: number;
  full_years: number;
  vs_4y_average: number | null;
}

export interface Analysis {
  symbol: string;
  label: string | null;
  quote: Quote | null;
  exchange: string;
  open: boolean;
  benchmark: string;
  trend: TrendRead | null;
  long: LongStats | null;
  avg_volume: number | null;
  first_bar: number | null;
  returns: [string, number | null][];
  /** Worked out from prices in NZ dollars. */
  in_home?: boolean;
}

export interface ScanRow {
  symbol: string;
  short: Dir;
  medium: Dir;
  long: Dir | null;
  rsi: number | null;
  from_high_pct: number;
  from_low_pct: number;
  latest: Signal | null;
  agree: number;
}

export interface Movers { up: Quote[]; down: Quote[]; rising: number; falling: number }
export interface Found { symbol: string; name: string; exchange: string; kind: string }
export interface Alert { kind: string; symbol: string; title: string; body: string }

export const RANGES = ["1D", "5D", "1M", "3M", "6M", "YTD", "1Y", "5Y", "10Y", "20Y", "MAX"] as const;
export type RangeCode = (typeof RANGES)[number];

// ── Calendar and chart events (crates/mm-core/src/calendar.rs) ──────────────

export type EventKind = "rates" | "data" | "holiday" | "results" | "dividend" | "split" | "company" | "rebalance";

export interface CalEvent {
  /** New Zealand date, YYYY-MM-DD. */
  date: string;
  /** Exact time (Unix seconds) when known. */
  at: number | null;
  country: string;
  title: string;
  kind: EventKind;
  /** 1 low, 2 medium, 3 high. */
  impact: number;
  actual: string | null;
  forecast: string | null;
  previous: string | null;
  symbol: string | null;
  source: string;
  confirmed: boolean;
  /** What the figure before was first published as, when it has been changed since. */
  revised?: string | null;
  /** What a figure is for: "Nov", "Q3". */
  period?: string | null;
}

export interface PastRelease {
  date: string; at: number | null; period: string | null; actual: string | null; forecast: string | null; previous: string | null;
  /** What the figure was changed to by the next release. */
  later: string | null;
}
export interface ReleaseHistory { country: string; title: string; past: PastRelease[]; long: EconHistory | null }

export interface CalDay { date: string; in_month: boolean; events: CalEvent[] }
export interface CalMonth { year: number; month: number; weeks: CalDay[][]; names: Record<string, string>; problems: string[] }

export interface Story {
  symbols: string[];
  id: string;
  title: string;
  at: number;
  articles: number;
  outlets: number;
  score: number | null;
  market_moving: boolean;
  outlet_names: string[];
  link: string;
  /** "NZX" or "ASX": a company's announcement there, not a story. */
  exchange?: string;
}
export type Weight = "routine" | "news" | "sensitive";
export interface Announced {
  id: string; symbol: string; at: number; title: string; sort: string; sensitive: boolean;
  exchange: string; about: string; weight: Weight; name: string | null; followed: boolean; change: number | null;
}
export interface AnnounceQuery { scope: string; symbol?: string; least?: Weight; days: number; words: string }
export interface AnnounceView { symbol: string | null; rows: Announced[]; matched: number; nzx_read: number | null; asx_read: number | null; nzx_since: number | null; note: string | null }
export interface News { stories: Story[]; note: string | null }
export interface NewsFeed { symbol: string; this: Story[]; watchlist: Story[]; market: Story[]; note: string | null; base: string }

export interface EconSummary {
  value: number; date: string; prev: number | null; change: number | null; year_ago: number | null;
  low10: number; high10: number; rank10: number; streak: number; stale: boolean; notes: string[];
  /** Days between figures: about 1, 7, 30, 91 or 365. */
  gap: number;
}
export interface EconTile {
  key: string; country: string; group: string; label: string; unit: string; why: string; series: string;
  summary: EconSummary | null; spark: [string, number][]; problem: string | null;
  /** Its place among the BRIEF view's key figures. */
  order: number | null;
}
export interface EconRelease {
  date: string; at: number | null; title: string; impact: number; kind: string;
  actual: string | null; forecast: string | null; previous: string | null;
  surprise: number | null; fx_move: number | null; index_move: number | null;
  /** What Worldmodel expects, and how far off it usually is. */
  expects: string | null; usual_miss: string | null;
  /** The date is a guess from the usual timing. */
  about: boolean;
}
export interface EconItem { id: string; code: string; tag: string; head: string; detail: string; chart: string }
export interface EconBrief { picture: { title: string; text: string }[]; missed: EconItem[] }
export interface CompareCell { country: string; key: string; summary: EconSummary | null; tone: string }
export interface CompareRow { row: string; label: string; unit: string; cells: CompareCell[] }
export interface CentralBank {
  code: string; rate: number; date: string; stance: "raising" | "cutting" | "hold"; path: string;
  moved: string | null; moved_by: number | null; year_change: number | null;
  inflation: number | null; inflation_date: string | null; inflation_gap: number | null;
  /** The rate less inflation; null when inflation is out of date. */
  real: number | null;
  next: string | null;
  /** A meeting since the latest figure whose result is not in yet. */
  waiting: string | null;
}
export interface WorldBank { place: string; name: string; rate: number; month: string; moved: string | null; moved_by: number | null; year_change: number | null }
export interface BanksPage {
  lines: { title: string; text: string }[]; banks: CentralBank[]; others: WorldBank[];
  /** ["2031-05", cut, raised] by month. */
  moves: [string, number, number][]; counted: number;
}
export interface EconomyPage {
  country: string; name: string; tiles: EconTile[]; releases: EconRelease[]; upcoming: EconRelease[];
  fx_label: string; index_label: string; note: string | null;
  outlook?: { label: string; unit: string; values: (number | null)[] }[]; outlook_years?: number[]; outlook_from?: number;
}
export interface EconHistory {
  key: string; label: string; unit: string; why: string; series: string; country: string;
  points: [string, number][]; summary: EconSummary | null;
  /** The inflation target to draw, for inflation figures. */
  target: [number, number] | null;
}

export interface CompanyProfile {
  symbol: string; name: string | null; exchange: string | null; currency: string | null; financial_currency: string | null;
  sector: string | null; industry: string | null; country: string | null; city: string | null; website: string | null;
  employees: number | null; summary: string | null; officers: [string, string][];
  market_cap: number | null; enterprise_value: number | null; pe: number | null; forward_pe: number | null; peg: number | null;
  price_to_book: number | null; ev_to_ebitda: number | null; dividend_yield: number | null; payout_ratio: number | null;
  beta: number | null; low52: number | null; high52: number | null; revenue: number | null; revenue_growth: number | null;
  earnings_growth: number | null; gross_margin: number | null; operating_margin: number | null; profit_margin: number | null;
  return_on_equity: number | null; cash: number | null; debt: number | null; free_cash_flow: number | null; shares: number | null;
  insiders: number | null; institutions: number | null; short_ratio: number | null;
  target_low: number | null; target_mean: number | null; target_high: number | null; recommendation: string | null; analysts: number | null;
  estimates?: Estimate[];
}
export interface Estimate {
  period: string; end: string | null; eps: number | null; eps_low: number | null; eps_high: number | null; eps_year_ago: number | null;
  eps_analysts: number | null; revenue: number | null; revenue_low: number | null; revenue_high: number | null; revenue_year_ago: number | null;
  revenue_analysts: number | null; revenue_growth: number | null; eps_growth: number | null; eps_30d_ago: number | null; eps_90d_ago: number | null;
  up_30d: number | null; down_30d: number | null; currency: string | null;
}
export interface ForecastInputs {
  price: number; revenue: number; value_now: number; margin_now: number | null; pe_now: number | null;
  growth: number; margin: number; pe: number; years: number; dilution: number;
}
export interface ForecastCase { name: string; growth: number; margin: number; pe: number; path: number[]; revenue: number; profit: number; price: number; yearly: number }
export interface Forecast { cases: ForecastCase[]; growth_for_10: number | null; growth_for_0: number | null }
export interface FigRow {
  end: string; currency: string | null; revenue: number | null; revenue_growth: number | null; gross_margin: number | null;
  operating_margin: number | null; net_margin: number | null; net_income: number | null; income_growth: number | null;
  free_cash_flow: number | null; research: number | null; dividends_paid: number | null; cash: number | null; debt: number | null;
  net_cash: number | null; equity: number | null; return_on_equity: number | null; shares: number | null;
}
export interface CompanyPage {
  symbol: string; profile: CompanyProfile | null; quote: Quote | null; place52: number | null; to_target: number | null;
  years: FigRow[]; quarters: FigRow[]; revenue_cagr: number | null; income_cagr: number | null;
  upcoming: CalEvent[]; results: CalEvent[]; filings: CalEvent[]; dividends: CalEvent[];
  forecast: { inputs: ForecastInputs; basis: string[] } | null;
  fetched_at: number | null; note: string | null;
}

export interface ReportRow { id: number; symbol: string; title: string; file: string; added_at: number; pages: number; summary: string | null; model: string | null; read_at: number | null }
export interface ReportPoint { text: string; page: number | null; checked: boolean | null }
export interface ReportFigure { measure: string; this: string; last: string; change: string; page: number | null; checked: boolean | null }
export interface ReportSummary { period: string; headline: string; figures: ReportFigure[]; outlook: ReportPoint[]; dividends: ReportPoint[]; debt: ReportPoint[]; risks: ReportPoint[]; changes: ReportPoint[]; tone: string }
export interface ReportDetail { row: ReportRow; summary: ReportSummary | null }
export interface ReportProgress { id: number; step: number; of: number; note: string; done: boolean; error: string | null }
export interface ReportAnswer { answer: string; pages: number[]; looked_at: number[] }
export interface ReportModels { models: string[]; pick: string | null; note: string | null }

export interface WatchInfo {
  symbol: string; market: string; sector: string | null; industry: string | null; country: string | null;
  market_cap: number | null; market_cap_usd: number | null; currency: string | null; pe: number | null; forward_pe: number | null;
  dividend_yield: number | null; beta: number | null; revenue_growth: number | null; profit_margin: number | null;
  to_target: number | null; recommendation: string | null; place52: number | null; low52: number | null; high52: number | null;
  vol: number | null; vol_place: number | null; stretch: number | null; half_life: number | null; mean_price: number | null;
  vs_1m: number | null; vs_1y: number | null;
}

export interface VsRow { symbol: string; market: string; excess: (number | null)[]; ret: (number | null)[]; beta: number | null; corr: number | null; path: number[]; lead: number[] }
export interface VsView { periods: string[]; period: number; market: string; own_market: boolean; market_ret: (number | null)[]; days: number[]; market_path: number[]; rows: VsRow[]; skipped: string[]; status: string }

/** Calm (0) / normal (1) / stressed (2) reading for a market (hidden Markov model). */
export interface RegimeRead {
  symbol: string; name: string; state: number; probs: number[]; days_in: number;
  ret: number[]; vol: number[]; stay: number[]; strip: number[]; last_day: number; years: number; note?: string | null;
}
export interface CorrQuery { symbols: string[]; days?: number; weekly?: boolean; pair?: [number, number] | null }
export interface CorrView {
  symbols: string[]; missing: string[]; returns: number; weekly: boolean; a: number; b: number;
  now: number[][]; year_ago: number[][]; usual: number[][]; days: number[]; average: number[]; pair: number[] | null; status: string;
}
export interface MixQuery { symbols: string[]; cap?: number; views?: { symbol: string; ret: number; confidence: number }[]; use_targets?: boolean; days?: number }
export interface MixRow { symbol: string; past: number; vol: number; implied: number; blended: number; market_w: number; view: number | null }
export interface Mix { key: string; name: string; note: string; weights: number[]; ret: number; vol: number; past: number }
export interface MixView { symbols: string[]; missing: string[]; skipped: string[]; rows: MixRow[]; mixes: Mix[]; avg_corr: number; years: number; cap: number; status: string }

/** A US Congress member's share trade, from their Periodic Transaction Report. */
export interface CongressTrade {
  chamber: "House" | "Senate";
  member: string;
  state: string;
  party: string;
  ticker: string;
  symbol: string;
  asset: string;
  side: "buy" | "sell" | "exchange";
  partial: boolean;
  owner: string;
  traded: string;
  filed: string;
  low: number;
  high: number;
  doc: string;
}
export interface CongressMonth { month: string; bought: number; sold: number; buys: number; sells: number }
export interface CongressTally { name: string; detail: string; trades: number; bought: number; sold: number; last: string; top: string[] }
export interface CongressQuery { days?: number; symbol?: string; member?: string; chamber?: string; side?: string; watched?: boolean; limit?: number }
export interface CongressView {
  trades: CongressTrade[];
  matched: number;
  months: CongressMonth[];
  members: CongressTally[];
  symbols: CongressTally[];
  status: { trades: number; reports_read: number; waiting: number; paper: number; checked_at: number | null; error: string | null; senate: string | null };
}

/** "What happened next": what shares did after kinds of events, against their market. */
export interface AfterStat { n: number; median: number; mean: number; beat: number; rose: number; t: number; verdict: string }
export interface AfterFamily { id: string; group: string; name: string; about: string }
export interface AfterRow { family: AfterFamily; n: number; stats: AfterStat[] }
export interface AfterPath { days: number[]; mean: number[]; median: number[]; q25: number[]; q75: number[]; n: number[] }
export interface AfterGroupRow { value: string; n: number; stats: AfterStat[] }
export interface AfterCase { symbol: string; date: string; detail: string; ex: (number | null)[] }
export interface AfterView {
  horizons: string[];
  rows: AfterRow[];
  path: AfterPath | null;
  breakdown: [string, AfterGroupRow[]][];
  cases: AfterCase[];
  status: { built_at: number; cases: number; missing: number; waiting: number; sec_error: string | null };
}
export interface AfterQuery { watched?: boolean; days?: number; family?: string }

// ── Markets taken apart (crates/mm-service/src/markets.rs) ──────────────────
// Changes, weights and contributions are fractions (0.05 = 5%).

export interface MarketName { symbol: string; label: string }
export interface SectorSum {
  sector: string; count: number; weight: number; change: number | null; contribution: number | null;
  up: number; down: number; value: number; value_change: number;
  /** Largest gain and fall: positions in the companies list. */
  best: number | null; worst: number | null;
}
export interface MemberRow {
  symbol: string; name: string; sector: string; industry: string | null; currency: string | null;
  price: number | null; change: number | null; weight: number; weight_known: boolean; contribution: number | null;
  value: number | null; elsewhere: boolean; pe: number | null; forward_pe: number | null;
  /** Profit a share expected next financial year against the last 12 months. */
  growth: number | null;
  /** The same against the profit expected this financial year. */
  growth_year: number | null; dividend_yield: number | null;
  place52: number | null; vs200: number | null; rating: string | null;
}
export interface MarketView {
  symbol: string; label: string; period: string; currency: string | null; index_change: number | null; index_price: number | null;
  total: SectorSum; average: number | null; top10: number; sectors: SectorSum[]; members: MemberRow[];
  notes: string[]; quotes_at: number; error: string | null;
}
export interface PrivateRow {
  symbol: string; name: string; business: string; sector: string; price: number | null; change: number | null;
  valuation: number | null; raised_total: number | null; round_date: number | null; round_amount: number | null; round_class: string | null;
}
export interface PrivateView { companies: PrivateRow[]; sectors: SectorSum[]; total: SectorSum; fetched_at: number; error: string | null }
export interface GridRow { symbol: string; label: string; change: number | null; sectors: [string, number | null][]; quotes_at: number }

/** Two years of weekly breadth; every list is as long as `weeks`. */
export interface BreadthHistory {
  weeks: number[]; above50: (number | null)[]; above200: (number | null)[]; highs: (number | null)[]; lows: (number | null)[];
  market: number[]; equal: number[]; sectors: [string, number[]][];
}
export interface HealthRow {
  symbol: string; label: string; count: number; change: number | null; average: number | null; up: number; down: number;
  above50: number | null; above200: number | null; above200_then: number | null; highs: number; lows: number; verdict: string | null; quotes_at: number;
}
export interface SectorHealth { sector: string; count: number; change: number | null; above50: number | null; above200: number | null; highs: number; lows: number }
export interface HealthView {
  period: string; row: HealthRow; leaders: [string, number | null][]; leaders_points: number | null; sectors: SectorHealth[]; history: BreadthHistory; error: string | null;
}
export interface Spot { t: number; long: number; short: number }
export type Corner = "leading" | "slipping" | "lagging" | "catching up";
export interface RotationSector { sector: string; count: number; weight: number; corner: Corner; was: Corner | null; trail: Spot[] }
export interface RotationView { symbol: string; label: string; short: number; long: number; sectors: RotationSector[]; quotes_at: number; error: string | null }
/** Sectors in order of their change since `start`, at each of `times`; the one first now comes first. */
export interface Race { start: number; times: number[]; market: number[]; runners: { sector: string; change: number[]; place: number[] }[] }
export interface RaceView { symbol: string; label: string; race: Race | null; quotes_at: number; error: string | null }
/** A share's years by day (days.ts). */
export interface YearDay { date: string; close: number; change: number }
export interface ShareYear {
  year: number; change: number | null; days: YearDay[]; months: (number | null)[]; up: number; down: number;
  best: YearDay | null; worst: YearDay | null; fall: { from: string; to: string; change: number } | null;
}
export interface DaysView { symbol: string; name: string; price: number | null; years: ShareYear[]; seasons: { years: number; average: number | null; rose: number }[]; note: string | null }
/** The Economy page's MAP view. Share markets are fractions, the rest percent as published. */
export interface WorldPlace { code: string; value: number; note: string | null; symbol: string | null }
export interface WorldMeasure { key: string; when: string; places: WorldPlace[] }
export interface WorldView { period: string; measures: WorldMeasure[]; quotes_at: number; error: string | null }
/** What the idea finder knows about a company. Fractions, not percentages. */
export interface Facts {
  symbol: string; name: string; sector: string; industry: string | null; markets: string[]; currency: string | null; price: number | null;
  /** 1D 1W 1M 3M 6M YTD 1Y 3Y 5Y */
  changes: (number | null)[];
  value_usd: number | null; pe: number | null; forward_pe: number | null; growth: number | null; price_to_book: number | null; dividend_yield: number | null;
  place52: number | null; vs50: number | null; vs200: number | null; rating: number | null; rating_text: string | null; volume_x: number | null; results_days: number | null;
}
export interface FindView { rows: Facts[]; found: number; of: number; read: string[]; problems: string[]; waiting: string[]; oldest: number | null }

/** Your own shares (mine.ts). */
export interface HoldingRow { platform: string; name: string; ticker: string; units: number | null; cost: number | null; value: number | null; currency: string; sector: string; fund: boolean }
/** A change in NZ dollars: `market`, `sector`, `own` and `fx` add up to `add`. */
export interface Causes { before: number; add: number; market: number; sector: number; own: number; fx: number }
export interface MyShare {
  symbol: string; name: string; sector: string; fund: boolean; units: number; price: number | null; currency: string | null; change: number | null;
  value: number | null; live: boolean; cost: number | null; causes: Causes | null; market: string; beta: number | null;
}
export interface MixSlice { name: string; value: number; share: number; over: boolean }
export interface Spread { company: MixSlice[]; sector: MixSlice[]; currency: MixSlice[]; platform: MixSlice[] }
export interface SharesView {
  saved_at: number | null; rows: HoldingRow[]; period: string; lines: MyShare[]; value: number; total: Causes; costed: [number, number];
  sp500: number | null; nzx50: number | null; mix: Spread; mix_all: Spread; limit_company: number; limit_group: number;
  track: { mine: [number, number][]; sp500: [number, number][]; nzx50: [number, number][] };
  left_out: string[]; prices_at: number | null; note: string | null;
}
export interface SharesEvents { past: (Reason & { symbol: string })[]; next: (Reason & { symbol: string })[] }

/** A buy, or a sale when `units` is below zero (bought.ts). `cash` null: that day's closing price. */
export interface Trade { date: string; ticker: string; name: string; units: number; cash: number | null; currency: string }
export interface ReadTrades { trades: Trade[]; others: [string, number][]; unread: number }
/** `rate`: a year's when `yearly`, else what it came to in all. Days are day numbers. */
export interface Earned { before: number; bought: number; sold: number; dividends: number; worth: number; gain: number; rate: number | null; yearly: boolean; first: number | null }
export interface ReturnLine extends Earned { symbol: string; name: string; units: number; held: number | null; sp500: number | null; nzx50: number | null; guessed: number; short: boolean }
export interface YearLine extends Earned { year: number; sp500: number | null; nzx50: number | null }
export interface ReturnsView {
  trades: Trade[]; lines: ReturnLine[]; one: string | null; all: Earned; sp500: Earned | null; nzx50: Earned | null;
  course: { day: number; worth: number; net: number; gain: number }[]; sp500_course: number[]; nzx50_course: number[];
  years: YearLine[]; dividends: { date: string; symbol: string; amount: number }[]; untraded: { symbol: string; name: string; units: number; cost: number | null }[];
  prices_at: number | null; note: string | null;
}

/** One share looked into (dig.ts). */
export interface Reason { date: string; kind: string; text: string }
export interface DayMove { day: number; change: number; market: number | null; own: number; times: number; reasons: Reason[] }
export interface WhyView {
  symbol: string; name: string; period: string; price: number | null; currency: string | null; market: string; sector: string | null;
  index_change: number | null; sector_change: number | null; sector_count: number; beta: number | null;
  parts: { total: number; market: number; sector: number | null; own: number } | null;
  times: number | null; usual_day: number | null; volume_x: number | null; from: string; reasons: Reason[]; stories: Story[]; news_note: string | null; big: DayMove[]; note: string | null;
}
export interface PeerRow { f: Facts; margin: number | null; revenue_growth: number | null; return_on_equity: number | null; to_target: number | null }
export interface PeersView { symbol: string; base: PeerRow; peers: PeerRow[]; shared: string; private: PrivateRow[]; waiting: string[] }
export interface InsiderTrade { at: number; who: string; role: string; kind: string; shares: number | null; value: number | null }
export interface RatingChange { at: number; firm: string; action: string; from: string; to: string; target: number | null; target_before: number | null }
export interface AnalystViews { months_ago: number; strong_buy: number; buy: number; hold: number; sell: number; strong_sell: number }
export interface PeopleView {
  symbol: string; name: string; people: { trades: InsiderTrade[]; ratings: RatingChange[]; views: AnalystViews[] }; bought: [number, number]; sold: [number, number];
  price: number | null; currency: string | null; fetched_at: number | null; note: string | null; read: number; watched: number;
  feed: { symbol: string; name: string; trade: InsiderTrade | null; rating: RatingChange | null; at: number }[];
}
// ── Other people's money (crates/mm-service/src: rebalance.rs, positions.rs, crowd.rs) ──────────

/** A figure by day (days since 1970), oldest first. */
export type Points = [number, number][];

export type FundsWhat = "sp" | "russell" | "msci" | "asx" | "nzx" | "monthend" | "quarterend";
export type LeanSide = "sell" | "buy" | "little";
export interface RebalanceView {
  dates: { what: FundsWhat; day: string; event: CalEvent }[];
  lean: { since: number; day: number; shares: number; bonds: number; drift: number; side: LeanSide } | null;
  month_end: string | null;
  left: number;
  record: {
    cases: { end: number; drift: number; shares: number; bonds: number; after: number | null }[];
    thirds: { side: LeanSide; from: number; to: number; n: number; shares: number; bonds: number; after: number; rose: number }[];
    usual: number; usual_rose: number; apart: number;
  } | null;
  looked: { what: FundsWhat; market: string; study: { n: number; first: number; volume: number | null; moved: number; usual: number } }[];
  since: number;
  note: string | null;
}

export interface Bet { long: number; short: number; net: number; week: number | null; month: number | null; place: number | null }
export interface FuturesRow { code: string; name: string; group: string; symbol: string; kind: "financial" | "commodity"; groups: string[]; day: number; bets: Bet[]; trail: [number, number[]][] }
export interface PositionsView { rows: FuturesRow[]; next: number; read: number | null; note: string | null }
export interface AfterThat { times: number; month: number; quarter: number; rose: number }
export interface Tested { high: AfterThat | null; low: AfterThat | null; usual: AfterThat | null }
export interface FuturesFull extends FuturesRow { prices: (number | null)[]; tested: Tested[] }

export interface Gauge { key: string; value: number; day: number; before: number | null; place: number | null; trail: Points; span: number; tested: Tested; source: string }
// crates/mm-core/src/highlights.rs
export interface Highlight { ids: string[]; kind: string; tone: "up" | "down" | "check" | "ahead" | "news"; head: string; why: string; cmd: string; mine: boolean; done: boolean }
export interface HighlightsView { points: Highlight[]; left: number; at: number }

export interface CrowdView { gauges: Gauge[]; missing: [string, string][] }

export interface MoveView {
  symbol: string; name: string; currency: string | null; price: number | null; points: { expiry: number; days: number; size: number }[]; results_at: number | null; results_move: number | null;
  puts_open: number | null; puts_traded: number | null; guard: { days: number; below: number; above: number; put: number; call: number } | null;
  past: { date: string; change: number; detail: string }[]; past_average: number | null; usual_day: number | null; fetched_at: number | null; note: string | null;
}
export interface AlertRule { id: number; symbol: string; over: boolean; level: number; note: string; made: number; fired: number | null; name: string | null; price: number | null; away: number | null }
/** The choices on the ALERT page. `lists` null = all watchlists; `own` = a share's own step, 0 when muted. */
/** An Australian share sold short: percent of the company, points of change, and [day since 1970, percent]. */
export interface ShortRow { symbol: string; name: string; pct: number; week: number | null; month: number | null; high: number; cover: number | null; value: number | null; followed: boolean; trail: Points }
export interface ShortView { day: number | null; since: number | null; of: number; matched: number; rows: ShortRow[]; read: number | null; note: string | null }
export interface ShareShort extends ShortRow { day: number; rank: number; of: number; level: string }

export interface AlertPrefs {
  how: Record<string, string>; announced: string; step_pct: number; direction: string; again: boolean; results_days: number; insider_min: number; ratings: string; sector_gap: number; sector_markets: string;
  release: string; release_where: string; congress: string; congress_min: number; stress: string; range_odds: number; short_rise: number;
  lists: number[] | null; held: boolean; own: Record<string, number>; quiet: boolean; quiet_from: string; quiet_to: string; quiet_weekend: boolean; levels_through: boolean; most: number; sound: boolean;
}
export interface AlertsView {
  rules: AlertRule[]; log: { at: number; kind: string; symbol: string; title: string; body: string }[]; prefs: AlertPrefs;
  own: [string, string | null, number][]; lists: [number, string][]; paused_until: number; quiet: boolean; waiting: number;
}

/** One company's accounts over many years (DEEP). Percentages are fractions: 0.18 is 18%. */
export type DeepUnit = "money" | "each" | "shares" | "count" | "percent" | "times" | "days";
export interface DeepYear { label: string; end: string; source: string; url: string | null }
export interface DeepLine { key: string; label: string; group: string; unit: DeepUnit; about: string | null; values: (number | null)[] }
export interface DeepFinding { year: string; tone: "good" | "bad" | "note"; weight: number; text: string }
export interface DeepSplit { title: string; unit: DeepUnit | null; parts: { name: string; values: (number | null)[] }[] }
export interface DeepNote { year: string; kind: string; text: string; source: string | null; page: number | null }
export interface DeepReport { id: number; year: string | null; title: string; pages: number; read_at: number | null; summary: ReportSummary | null }
export interface DeepStretch {
  from: string; to: string; years: number; revenue_growth: number | null; eps_growth: number | null;
  operating_margin_then: number | null; operating_margin_now: number | null; free_cash_margin_now: number | null;
  return_on_capital: number | null; shares_change: number | null; net_cash: number | null; loss_years: number; down_years: number;
}
/** A year the app added to a company's own file from a new report. */
export interface DeepAdded { year: string; figures: number; reports: { title: string; url: string | null; read_on: string }[] }
export interface DeepView {
  symbol: string; name: string; currency: string; years: DeepYear[]; rows: DeepLine[]; findings: DeepFinding[]; splits: DeepSplit[]; notes: DeepNote[];
  reports: DeepReport[]; ten: DeepStretch | null; five: DeepStretch | null; share_splits: string[]; sec: boolean; fetched_at: number | null; note: string | null;
  added: DeepAdded[]; problem: string | null; beside: DeepRow[];
}
export interface DeepRow { symbol: string; name: string; currency: string; years: number; stretch: DeepStretch | null; revenue: (number | null)[]; reports: number; read: number; followed: boolean; related_to: string[]; why: string | null }
export interface DeepList { rows: DeepRow[]; waiting: number; without: string[]; reading: boolean }

// ── Sources and log ────────────────────────────────────────────────────────

/** Times are seconds since 1970. */
export interface SourceRow {
  name: string; what: string; local: boolean; state: "new" | "ok" | "failing";
  seen: { last_ok: number | null; last_fail: number | null; fails: number; since: number | null; why: string | null };
}
export interface JobRow { name: string; what: string; working_since: number | null; last_done: number | null; next: number | null; crashes: number; last_crash: number | null }
export interface UpkeepView {
  now: number; sources: SourceRow[]; jobs: JobRow[]; bytes: number; symbols: number; last_backup: Backup | null; backup_problem: string | null;
  log: { at: string; kind: "info" | "problem"; text: string }[]; log_folder: string;
}
/** What is in trouble, for the status bar. */
export interface Light { failing: string[]; crashed: string[]; backup: boolean }

// ── Backups ────────────────────────────────────────────────────────────────

export interface BackupHolds { watchlists: number; shares: number; holdings: number; alerts: number; forecasts: number; results: number; reports: number }
/** `at` is in this PC's own time. */
export interface Backup { file: string; at: string; bytes: number; holds: BackupHolds | null }
export interface BackupsView { folder: string; usual_folder: boolean; list: Backup[]; now: BackupHolds; offer: boolean; problem: string | null }
/** Opening by itself when Windows starts. */
export interface Startup { can: boolean; on: boolean }
export interface NewVersion { version: string; what: string; at: number; page: string; url: string; bytes: number; sha256: string }
export interface UpdateView { ran: { now: string; before: string | null; since: number }; ready: NewVersion[]; got: NewVersion[]; checked: number | null; auto: boolean; can_install: boolean }
export interface Restored { ui: string | null; reports: number; gone: number }

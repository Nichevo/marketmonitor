//! Commands the screens call through `invoke`. Errors go back as plain text for the status bar.

use crate::startup::Startup;
use crate::{windows, AppState};
use mm_core::calendar::Event;
use mm_service::backups::{BackupsView, Restored};
use mm_service::updates::UpdateView;
use mm_service::dockprices;
use mm_service::dockviews;
use mm_service::alerts::{Alert, Delivery, DockAlert, Prefs};
use mm_service::announcements::{AnnounceQuery, AnnounceRow, AnnounceView};
use mm_service::shorts::{ShareShort, ShortQuery, ShortView};
use mm_service::calendar::{Month, NewsFeed};
use mm_service::charts::{ChartData, Range};
use mm_service::company::CompanyPage;
use mm_service::deep::{DeepList, DeepView};
use mm_service::reports::{Answer, Progress, ReportDetail};
use mm_store::ReportRow;
use mm_service::econ_banks::BanksPage;
use mm_service::econ_brief::{CompareRow, EconomyBrief};
use mm_service::economy::{EconHistory, EconomyPage};
use mm_sources::newsdesk::Story;
use mm_service::defaults::{Fixed, MACRO, MARKETS};
use mm_service::scan::{Movers, ScanRow};
use mm_service::sync::Analysis;
use mm_service::upkeep::{log_folder, Light, UpkeepView};
use mm_service::Need;
use mm_sources::updates::Place;
use mm_sources::yahoo::Found;
use mm_store::{Pin, Quote, Watchlist};
use serde::Serialize;
use std::collections::HashMap;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use tauri::{AppHandle, Emitter, State};

type St<'a> = State<'a, Arc<AppState>>;
type Res<T> = Result<T, String>;

fn e<E: std::fmt::Display>(err: E) -> String {
    err.to_string()
}

#[derive(Serialize)]
pub struct AppInfo {
    version: String,
    home: String,
    markets: &'static [Fixed],
    macro_board: &'static [Fixed],
}

#[tauri::command]
pub async fn app_info(app: AppHandle, st: St<'_>) -> Res<AppInfo> {
    Ok(AppInfo {
        version: app.package_info().version.to_string(),
        home: st.svc.home.display().to_string(),
        markets: MARKETS,
        macro_board: MACRO,
    })
}

// ── Watchlists ──────────────────────────────────────────────────────────────

#[tauri::command]
pub async fn watchlists(st: St<'_>) -> Res<Vec<Watchlist>> {
    st.svc.store().watchlists().map_err(e)
}

#[tauri::command]
pub async fn create_watchlist(st: St<'_>, name: String) -> Res<i64> {
    st.svc.store().create_watchlist(name.trim()).map_err(e)
}

#[tauri::command]
pub async fn rename_watchlist(st: St<'_>, id: i64, name: String) -> Res<()> {
    st.svc.store().rename_watchlist(id, name.trim()).map_err(e)
}

#[tauri::command]
pub async fn delete_watchlist(st: St<'_>, id: i64) -> Res<()> {
    st.svc.store().delete_watchlist(id).map_err(e)
}

/// Adds tickers typed or pasted: separated by commas, semicolons, tabs or new lines.
#[tauri::command]
pub async fn add_items(st: St<'_>, id: i64, text: String) -> Res<usize> {
    let tickers: Vec<String> = text
        .split([',', ';', '\n', '\r', '\t'])
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
        .map(|s| mm_service::defaults::market_symbol(s).unwrap_or_else(|| s.to_string()))
        .collect();
    let n = st.svc.store().add_items(id, &tickers).map_err(e)?;
    st.poke.notify_one();
    Ok(n)
}

#[tauri::command]
pub async fn remove_item(st: St<'_>, id: i64) -> Res<()> {
    st.svc.store().remove_item(id).map_err(e)
}

// ── Prices and analysis ─────────────────────────────────────────────────────

#[tauri::command]
pub async fn quotes(st: St<'_>) -> Res<Vec<Quote>> {
    st.svc.store().quotes().map_err(e)
}

/// Gets a share's prices ready to draw. Waits only when part of its history was never
/// downloaded; otherwise what is saved is drawn at once and the newest bars follow.
async fn have_history(app: &AppHandle, st: &AppState, symbol: &str, need: Need) {
    match need {
        Need::Nothing => {}
        Need::Download => {
            let _ = st.svc.ensure_history(symbol).await;
        }
        Need::TopUp => {
            let (app, svc, symbol) = (app.clone(), st.svc.clone(), symbol.to_string());
            tauri::async_runtime::spawn(async move {
                if svc.ensure_history(&symbol).await.unwrap_or(false) {
                    let _ = app.emit("history", &symbol);
                }
            });
        }
    }
}

#[tauri::command]
pub async fn chart(app: AppHandle, st: St<'_>, symbol: String, range: String, home: Option<bool>) -> Res<ChartData> {
    let r = Range::parse(&range).ok_or_else(|| format!("unknown range {range}"))?;
    let home = home == Some(true);
    have_history(&app, &st, &symbol, st.svc.open_symbol(&symbol)).await;
    if home {
        have_rates(&app, &st, &symbol).await;
        have_rates(&app, &st, st.svc.chart_market(&symbol)).await;
    }
    st.svc.chart_in(&symbol, r, chrono::Utc::now(), home).map_err(e)
}

/// The exchange rates that turn a symbol's prices into NZ dollars. Twice, as the first lot can
/// show that others are needed.
async fn have_rates(app: &AppHandle, st: &AppState, symbol: &str) {
    st.svc.learn_currency(symbol).await;
    for _ in 0..2 {
        for r in st.svc.rates_needed(symbol) {
            have_history(app, st, &r, st.svc.history_need(&r)).await;
        }
    }
}

/// New forecast lines for a chart, from the latest close.
#[tauri::command]
pub async fn chart_forecast(st: St<'_>, symbol: String, range: String, ahead: String, analysts: bool, options: bool) -> Res<mm_service::ahead::ChartForecast> {
    let r = Range::parse(&range).ok_or_else(|| format!("unknown range {range}"))?;
    st.svc.chart_forecast(&symbol, r, &ahead, analysts, options).await.map_err(e)
}

/// The forecast saved for a week (the newest when none is named) as chart lines.
#[tauri::command]
pub async fn weekly_forecast(st: St<'_>, symbol: String, range: String, week: Option<i64>) -> Res<mm_service::ahead::ChartForecast> {
    let r = Range::parse(&range).ok_or_else(|| format!("unknown range {range}"))?;
    st.svc.weekly_forecast(&symbol, r, week).map_err(e)
}

/// How the saved weekly forecasts did: a share's, the watchlists' ("watch"), a market's ("mk:^NZ50") or all.
#[tauri::command]
pub async fn forecast_scores(st: St<'_>, scope: String, ahead_only: bool, days: Option<usize>) -> Res<mm_service::ahead::Scores> {
    let svc = st.svc.clone();
    tauri::async_runtime::spawn_blocking(move || svc.forecast_scores(&scope, ahead_only, days)).await.map_err(e)?.map_err(e)
}

#[tauri::command]
pub async fn analysis(app: AppHandle, st: St<'_>, symbol: String, home: Option<bool>) -> Res<Analysis> {
    let home = home == Some(true);
    have_history(&app, &st, &symbol, st.svc.open_symbol(&symbol)).await;
    let bench = mm_service::defaults::benchmark_for(&symbol);
    have_history(&app, &st, bench, st.svc.open_symbol(bench)).await;
    if home {
        have_rates(&app, &st, &symbol).await;
        have_rates(&app, &st, bench).await;
    }
    st.svc.analysis(&symbol, home).map_err(e)
}

#[tauri::command]
pub async fn scanner(st: St<'_>, symbols: Vec<String>) -> Res<Vec<ScanRow>> {
    st.svc.scanner(&symbols).map_err(e)
}

#[tauri::command]
pub async fn movers(st: St<'_>, symbols: Vec<String>, n: usize) -> Res<Movers> {
    let q: Vec<Quote> = st.svc.store().quotes().map_err(e)?.into_iter().filter(|q| symbols.contains(&q.symbol)).collect();
    Ok(mm_service::scan::movers(&q, n))
}

/// What the ticker shows, in order.
#[tauri::command]
pub async fn tape(st: St<'_>) -> Res<Vec<mm_core::tape::TapeItem>> {
    st.svc.tape(chrono::Utc::now()).map_err(e)
}

#[tauri::command]
pub async fn sparklines(st: St<'_>, symbols: Vec<String>) -> Res<HashMap<String, Vec<(i64, f64)>>> {
    symbols.into_iter().map(|s| st.svc.sparkline(&s).map(|v| (s, v)).map_err(e)).collect()
}

#[tauri::command]
pub async fn search(st: St<'_>, query: String) -> Res<Vec<Found>> {
    st.svc.search(&query).await.map_err(e)
}

// ── Calendar and chart events ───────────────────────────────────────────────

/// The Company page: details, figures by year, dates. `refresh` downloads again.
#[tauri::command]
pub async fn company(st: St<'_>, symbol: String, refresh: bool) -> Res<CompanyPage> {
    Ok(st.svc.company(&symbol, refresh).await)
}

/// Market, sector, size and valuation for watchlist columns and groups.
#[tauri::command]
pub async fn watch_info(st: St<'_>, symbols: Vec<String>) -> Res<Vec<mm_service::watchinfo::WatchInfo>> {
    Ok(st.svc.watch_info(&symbols))
}

/// US Congress members' share trades for the Congress page, its box and chart marks.
#[tauri::command]
pub async fn congress(st: St<'_>, query: mm_service::congress::CongressQuery) -> Res<mm_service::congress::CongressView> {
    Ok(st.svc.congress(&query))
}

/// Announcements to NZX and the ASX, for their page.
#[tauri::command]
pub async fn announcements(st: St<'_>, query: AnnounceQuery) -> Res<AnnounceView> {
    st.svc.announcements_view(&query).await.map_err(e)
}

/// One share's announcements, for its chart and company page. The first time, its past ones are
/// downloaded.
#[tauri::command]
pub async fn share_announcements(st: St<'_>, symbol: String, days: i64) -> Res<Vec<AnnounceRow>> {
    Ok(st.svc.share_announcements(&symbol, days.clamp(1, 3650)).await)
}

/// How much of each Australian or US share is sold short, for its page.
#[tauri::command]
pub async fn short_selling(st: St<'_>, query: ShortQuery) -> Res<ShortView> {
    st.svc.short_view(&query).await.map_err(e)
}

/// The same for one share, for its chart.
#[tauri::command]
pub async fn share_short(st: St<'_>, symbol: String) -> Res<Option<ShareShort>> {
    st.svc.share_short(&symbol).map_err(e)
}

/// The days funds have to trade, and which way balanced ones lean.
#[tauri::command]
pub async fn rebalancing(st: St<'_>) -> Res<mm_service::rebalance::RebalanceView> {
    st.svc.rebalance_view().await.map_err(e)
}

/// Who holds the bets in US futures: every market, or one with its whole past.
#[tauri::command]
pub async fn positions(st: St<'_>) -> Res<mm_service::positions::PositionsView> {
    Ok(st.svc.positions_view())
}

#[tauri::command]
pub async fn market_positions(st: St<'_>, code: String) -> Res<mm_service::positions::MarketFull> {
    st.svc.market_positions(&code).await.map_err(e)
}

/// What other people are doing and fearing, each measure beside its own past.
#[tauri::command]
pub async fn crowd(st: St<'_>) -> Res<mm_service::crowd::CrowdView> {
    Ok(st.svc.crowd_view())
}

/// The few things most worth a look now.
#[tauri::command]
pub async fn highlights(st: St<'_>) -> Res<mm_service::highlights::HighlightsView> {
    Ok(st.svc.highlights_view().await)
}

/// Ticks highlights off, or takes the tick away.
#[tauri::command]
pub async fn tick_highlights(st: St<'_>, ids: Vec<String>, done: bool) -> Res<()> {
    st.svc.tick_highlights(&ids, done);
    Ok(())
}

/// The "what happened next" page: what shares did after each kind of event.
#[tauri::command]
pub async fn after(st: St<'_>, query: mm_service::after::AfterQuery) -> Res<mm_service::after::AfterView> {
    Ok(st.svc.after_view(&query))
}

/// The markets that can be taken apart (pages MKT and SECT).
#[tauri::command]
pub async fn market_names() -> Res<Vec<mm_service::markets::MarketName>> {
    Ok(mm_service::markets::market_names())
}

/// An index's members, weights, moves and contributions over a period, and its sectors.
#[tauri::command]
pub async fn market_view(st: St<'_>, symbol: String, period: String) -> Res<mm_service::markets::MarketView> {
    st.svc.market_view(&symbol, &period).await.map_err(e)
}

/// Private companies with estimated share prices, by sector.
#[tauri::command]
pub async fn private_market(st: St<'_>, period: String) -> Res<mm_service::markets::PrivateView> {
    Ok(st.svc.private_market(&period).await)
}

/// Sector moves in every market downloaded so far.
#[tauri::command]
pub async fn sector_grid(st: St<'_>, period: String) -> Res<Vec<mm_service::markets::GridRow>> {
    let svc = st.svc.clone();
    tauri::async_runtime::spawn_blocking(move || svc.sector_grid(&period)).await.map_err(e)
}

/// How many companies are behind a market's move.
#[tauri::command]
pub async fn market_health(st: St<'_>, symbol: String, period: String) -> Res<mm_service::health::HealthView> {
    st.svc.market_health(&symbol, &period).await.map_err(e)
}

/// Every downloaded market's health in a line.
#[tauri::command]
pub async fn health_board(st: St<'_>, period: String) -> Res<Vec<mm_service::health::HealthRow>> {
    let svc = st.svc.clone();
    tauri::async_runtime::spawn_blocking(move || svc.health_board(&period)).await.map_err(e)
}

/// Which sectors are gaining or losing ground on their market.
#[tauri::command]
pub async fn sector_rotation(st: St<'_>, symbol: String, short: usize, long: usize) -> Res<mm_service::health::RotationView> {
    st.svc.sector_rotation(&symbol, short, long).await.map_err(e)
}

/// How a market's sectors changed places over a stretch.
#[tauri::command]
pub async fn sector_race(st: St<'_>, symbol: String, weeks: usize, step: usize) -> Res<mm_service::health::RaceView> {
    st.svc.sector_race(&symbol, weeks, step).await.map_err(e)
}

/// Every day of a symbol's last years, and how each month usually goes.
#[tauri::command]
pub async fn year_days(st: St<'_>, symbol: String) -> Res<mm_service::yeardays::DaysView> {
    st.svc.year_days(&symbol).await.map_err(e)
}

/// Share markets and economic figures by country, for the Economy page's MAP view.
#[tauri::command]
pub async fn world_map(st: St<'_>, period: String) -> Res<mm_service::world::WorldView> {
    Ok(st.svc.world_map(&period).await)
}

/// Companies in the downloaded markets that fit a typed question.
#[tauri::command]
pub async fn find_ideas(st: St<'_>, question: String) -> Res<mm_service::finder::FindView> {
    Ok(st.svc.find_ideas(&question).await)
}

/// What was behind a share's move.
#[tauri::command]
pub async fn why(st: St<'_>, symbol: String, period: String) -> Res<mm_service::dig::WhyView> {
    st.svc.why(&symbol, &period).await.map_err(e)
}

/// A company beside its closest rivals.
#[tauri::command]
pub async fn peers(st: St<'_>, symbol: String) -> Res<mm_service::dig::PeersView> {
    st.svc.peers(&symbol).await.map_err(e)
}

/// Insider trades and analysts' changes.
#[tauri::command]
pub async fn people(st: St<'_>, symbol: String) -> Res<mm_service::dig::PeopleView> {
    st.svc.people_view(&symbol).await.map_err(e)
}

/// How far option prices say a share could move.
#[tauri::command]
pub async fn expected_moves(st: St<'_>, symbol: String) -> Res<mm_service::dig::MoveView> {
    st.svc.expected_moves(&symbol).await.map_err(e)
}

/// Reads a pasted holdings table without saving it, for a look first.
#[tauri::command]
pub async fn read_holdings(text: String) -> Res<mm_core::holdings::Pasted> {
    mm_core::holdings::parse(&text)
}

/// Saves your holdings on this PC, in place of any before. An empty list deletes them.
#[tauri::command]
pub async fn save_holdings(st: St<'_>, rows: Vec<mm_core::holdings::Row>) -> Res<()> {
    st.svc.save_holdings(rows).map_err(e)
}

/// Your shares: worth, gains, what drove them and how they are spread.
#[tauri::command]
pub async fn my_shares(st: St<'_>, period: String) -> Res<mm_service::holdings::SharesView> {
    st.svc.my_shares(&period).await.map_err(e)
}

/// What happened to the companies you hold, and what is coming up.
#[tauri::command]
pub async fn my_shares_events(st: St<'_>, period: String) -> Res<mm_service::holdings::SharesEvents> {
    Ok(st.svc.my_shares_events(&period).await)
}

/// Reads buys and sells from a broker's file without saving them, for a look first.
#[tauri::command]
pub async fn read_trades(st: St<'_>, text: String) -> Res<mm_core::trades::ReadTrades> {
    st.svc.read_trades(&text).map_err(e)
}

/// Saves buys and sells on this PC: added to those before, or in their place. Says how many were new.
#[tauri::command]
pub async fn save_trades(st: St<'_>, trades: Vec<mm_core::trades::Trade>, add: bool) -> Res<usize> {
    st.svc.save_trades(trades, add).map_err(e)
}

/// What your shares, or one of them, earned since you bought them.
#[tauri::command]
pub async fn my_returns(st: St<'_>, symbol: Option<String>) -> Res<mm_service::returns::ReturnsView> {
    st.svc.my_returns(symbol.as_deref()).await.map_err(e)
}

/// Price levels set, and the alerts given so far.
#[tauri::command]
pub async fn alerts_view(st: St<'_>) -> Res<mm_service::rules::AlertsView> {
    Ok(st.svc.alerts_view())
}

/// Sets a level alert from typed words ("NVDA > 200").
#[tauri::command]
pub async fn add_alert(st: St<'_>, text: String) -> Res<String> {
    let said = st.svc.add_alert(&text).map_err(e)?;
    st.poke.notify_one();
    Ok(said)
}

/// Removes a level alert, or sets one that went off again.
#[tauri::command]
pub async fn change_alert(st: St<'_>, id: i64, again: bool) -> Res<()> {
    st.svc.change_alert(id, again);
    Ok(())
}

#[tauri::command]
pub async fn clear_alert_log(st: St<'_>) -> Res<()> {
    st.svc.clear_alert_log();
    Ok(())
}

/// Saves the choices on the ALERT page.
#[tauri::command]
pub async fn save_alert_prefs(st: St<'_>, prefs: Prefs) -> Res<()> {
    st.svc.save_alert_prefs(prefs);
    Ok(())
}

/// Gives a share its own step for move alerts, mutes it (0), or puts it back with the rest.
#[tauri::command]
pub async fn own_alert(st: St<'_>, symbol: String, step: Option<f64>) -> Res<String> {
    st.svc.set_own_step(&symbol, step).map_err(e)
}

/// Shows an example alert right away, here and on Window Dock, whatever is chosen.
#[tauri::command]
pub async fn test_alert(app: AppHandle, st: St<'_>) -> Res<()> {
    let a = Alert { kind: "test".into(), title: "Test alert".into(), body: "This is what an alert looks like".into(), ..Default::default() };
    let now = chrono::Local::now();
    st.dock.add(vec![DockAlert { id: format!("{} test {}", now.format("%Y-%m-%d"), now.timestamp_millis()), title: a.title.clone(), detail: a.body.clone() }]);
    crate::poller::tell(&app, &Delivery { popup: vec![a.clone()], app: vec![a], ..Default::default() }, st.svc.alert_prefs().sound);
    Ok(())
}

/// Calm / normal / stressed readings for the regime markets (workspace box).
#[tauri::command]
pub async fn regimes(st: St<'_>) -> Res<Vec<mm_service::models::RegimeRead>> {
    let svc = st.svc.clone();
    tauri::async_runtime::spawn_blocking(move || svc.regime_view()).await.map_err(e)
}

/// Changing correlations between shares (DCC-GARCH on daily or weekly returns).
#[tauri::command]
pub async fn correlations(st: St<'_>, query: mm_service::models::CorrQuery) -> Res<mm_service::models::CorrView> {
    let svc = st.svc.clone();
    tauri::async_runtime::spawn_blocking(move || svc.correlations(&query)).await.map_err(e)
}

/// Suggested mixes of the shares in a list (Markowitz, Black-Litterman).
#[tauri::command]
pub async fn mix(st: St<'_>, query: mm_service::models::MixQuery) -> Res<mm_service::models::MixView> {
    let svc = st.svc.clone();
    tauri::async_runtime::spawn_blocking(move || svc.mix(&query)).await.map_err(e)
}

/// Every share in a list against the S&P 500 (or each one's home market).
#[tauri::command]
pub async fn vs_market(st: St<'_>, query: mm_service::models::VsQuery) -> Res<mm_service::models::VsView> {
    let svc = st.svc.clone();
    tauri::async_runtime::spawn_blocking(move || svc.vs_market_view(&query)).await.map_err(e)
}

/// Low, middle and high price scenarios for the sliders' values (no network).
#[tauri::command]
pub fn forecast(inputs: mm_core::forecast::Inputs) -> mm_core::forecast::Forecast {
    mm_core::forecast::forecast(&inputs)
}

// ── Reports (read by the local model) ───────────────────────────────────────

#[tauri::command]
pub async fn reports(st: St<'_>, symbol: String) -> Res<Vec<ReportRow>> {
    Ok(st.svc.reports(&symbol))
}

/// Saves a report PDF picked on this PC for a company.
#[tauri::command]
pub async fn add_report(st: St<'_>, symbol: String, path: String) -> Res<ReportRow> {
    st.svc.add_report(&symbol, &path).await.map_err(e)
}

#[tauri::command]
pub async fn report(st: St<'_>, id: i64) -> Res<ReportDetail> {
    st.svc.report_detail(id).map_err(e)
}

#[tauri::command]
pub async fn report_page(st: St<'_>, id: i64, page: usize) -> Res<String> {
    st.svc.report_page(id, page).map_err(e)
}

/// Starts reading a report with the local model; progress arrives as "report" events.
#[tauri::command]
pub async fn read_report(app: AppHandle, st: St<'_>, id: i64) -> Res<()> {
    let st = st.inner().clone();
    tauri::async_runtime::spawn(async move {
        let a = app.clone();
        let r = st.svc.read_report(id, move |p| {
            let _ = a.emit("report", p);
        }).await;
        if let Err(err) = r {
            let _ = app.emit("report", Progress { id, step: 0, of: 0, note: String::new(), done: true, error: Some(err.to_string()) });
        }
    });
    Ok(())
}

#[tauri::command]
pub async fn ask_report(st: St<'_>, id: i64, question: String) -> Res<Answer> {
    st.svc.ask_report(id, &question).await.map_err(e)
}

#[tauri::command]
pub async fn delete_report(st: St<'_>, id: i64) -> Res<()> {
    st.svc.delete_report(id).map_err(e)
}

/// Opens the saved PDF in the PC's PDF viewer.
#[tauri::command]
pub async fn open_report_file(st: St<'_>, id: i64) -> Res<()> {
    let r = st.svc.report_detail(id).map_err(e)?;
    let f = std::path::PathBuf::from(&r.row.file);
    if !f.starts_with(st.svc.home.join("data").join("reports")) || !f.exists() {
        return Err("the report file is missing".into());
    }
    open_in_browser(&r.row.file).map_err(e)
}

// ── Ten years of accounts (DEEP) ────────────────────────────────────────────

#[tauri::command]
pub async fn deep(st: St<'_>, symbol: String, refresh: bool) -> Res<DeepView> {
    Ok(st.svc.deep(&symbol, refresh).await)
}

/// Downloads sales by division, product and region; true when there is something new to show.
#[tauri::command]
pub async fn deep_parts(st: St<'_>, symbol: String) -> Res<bool> {
    st.svc.deep_parts(&symbol).await.map_err(e)
}

/// Downloads the last ten annual reports; each step arrives as a "deep-status" event.
#[tauri::command]
pub async fn deep_reports(app: AppHandle, st: St<'_>, symbol: String) -> Res<usize> {
    st.svc.deep_reports(&symbol, |m| { let _ = app.emit("deep-status", m); }).await.map_err(e)
}

/// Starts the local model on every unread annual report of these companies. Steps arrive as
/// "report" and "deep-status" events, the end as "deep-read".
#[tauri::command]
pub async fn deep_read(app: AppHandle, st: St<'_>, symbols: Vec<String>) -> Res<()> {
    let st = st.inner().clone();
    tauri::async_runtime::spawn(async move {
        let (a, b) = (app.clone(), app.clone());
        let r = st.svc.deep_read(&symbols, move |p| { let _ = a.emit("report", p); }, move |m| { let _ = b.emit("deep-status", m); }).await;
        let said = match r {
            Ok(0) => "No report was read".to_string(),
            Ok(1) => "1 report read".to_string(),
            Ok(n) => format!("{n} reports read"),
            Err(err) => format!("Reading stopped: {err}"),
        };
        let _ = app.emit("deep-read", said);
    });
    Ok(())
}

/// Stops reading after the part the model is on.
#[tauri::command]
pub async fn deep_stop() -> Res<()> {
    mm_service::reports::stop_reading();
    Ok(())
}

#[tauri::command]
pub async fn deep_list(st: St<'_>) -> Res<DeepList> {
    let st = st.inner().clone();
    tauri::async_runtime::spawn_blocking(move || st.svc.deep_list()).await.map_err(e)
}

#[derive(Serialize)]
pub struct ReportModels {
    models: Vec<String>,
    pick: Option<String>,
    note: Option<String>,
}

#[tauri::command]
pub async fn report_models(st: St<'_>) -> Res<ReportModels> {
    let (models, pick, note) = st.svc.report_models().await;
    Ok(ReportModels { models, pick, note })
}

/// The Economy page's short read: where things stand, and what you might have missed.
#[tauri::command]
pub async fn economy_brief(st: St<'_>, country: String) -> Res<EconomyBrief> {
    Ok(st.svc.economy_brief(&country))
}

/// The Economy page's BANKS view: the central banks side by side.
#[tauri::command]
pub async fn economy_banks(st: St<'_>, country: String) -> Res<BanksPage> {
    Ok(st.svc.economy_banks(&country))
}

/// The Economy page's COMPARE view: every economy side by side.
#[tauri::command]
pub async fn economy_compare(st: St<'_>) -> Res<Vec<CompareRow>> {
    Ok(st.svc.economy_compare())
}

/// The Economy page (F12) for one country.
#[tauri::command]
pub async fn economy(st: St<'_>, country: String) -> Res<EconomyPage> {
    Ok(st.svc.economy(&country))
}

/// One indicator's whole history.
/// Past results of one release on the calendar.
#[tauri::command]
pub async fn release_history(st: St<'_>, country: String, title: String) -> Res<mm_service::calendar::ReleaseHistory> {
    Ok(st.svc.release_history(&country, &title))
}

#[tauri::command]
pub async fn econ_history(st: St<'_>, key: String) -> Res<EconHistory> {
    st.svc.econ_history(&key).ok_or_else(|| "no such indicator".to_string())
}

#[tauri::command]
pub async fn calendar_month(st: St<'_>, year: i32, month: u32) -> Res<Month> {
    st.svc.month(year, month).map_err(e)
}

/// A chart's markers: company dates (fetched first if more than a day old) and the big
/// releases for the symbol's economy.
#[tauri::command]
pub async fn chart_events(st: St<'_>, symbol: String, years: i64) -> Res<Vec<Event>> {
    st.svc.sync_company(&symbol).await;
    st.svc.chart_events(&symbol, years).map_err(e)
}

#[derive(Serialize)]
pub struct News {
    stories: Vec<Story>,
    note: Option<String>,
}

/// News stories about a company from Newsdesk (if it is running on this PC).
#[tauri::command]
pub async fn news(st: St<'_>, symbol: String, days: i64) -> Res<News> {
    Ok(match st.svc.news(&symbol, days).await {
        Ok(stories) => News { stories, note: None },
        Err(note) => News { stories: vec![], note: Some(note) },
    })
}

/// The news pane: the open share, the watchlist companies and the markets topic.
#[tauri::command]
pub async fn news_feed(st: St<'_>, symbol: String, days: i64) -> Res<NewsFeed> {
    Ok(st.svc.news_feed(&symbol, days).await)
}

/// Opens a Newsdesk story in the web browser (only Newsdesk addresses), or an announcement at its
/// exchange, by its number.
#[tauri::command]
pub async fn open_story(st: St<'_>, url: String) -> Res<()> {
    if let Some(page) = mm_sources::announcements::page_of(&url) {
        return open_in_browser(&page).map_err(e);
    }
    if !mm_sources::newsdesk::base_ok(&url) {
        return Err("only Newsdesk links open from here".into());
    }
    let _ = &st;
    open_in_browser(&url).map_err(e)
}

/// Opens a company's website (plain http/https addresses only).
#[tauri::command]
pub async fn open_web(url: String) -> Res<()> {
    let ok = (url.starts_with("https://") || url.starts_with("http://")) && url.len() < 300 && !url.chars().any(|c| c.is_whitespace() || c == '"' || c == '^' || c == '&' || c == '|' || c == '<' || c == '>');
    if !ok {
        return Err("not a web address".into());
    }
    open_in_browser(&url).map_err(e)
}

fn open_in_browser(url: &str) -> std::io::Result<()> {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // CREATE_NO_WINDOW: no console flashes up.
        std::process::Command::new("rundll32").args(["url.dll,FileProtocolHandler", url]).creation_flags(0x0800_0000).spawn().map(|_| ())
    }
    #[cfg(not(windows))]
    {
        std::process::Command::new("xdg-open").arg(url).spawn().map(|_| ())
    }
}

// ── Pins and the pinned panel ───────────────────────────────────────────────

#[tauri::command]
pub async fn pins(st: St<'_>) -> Res<Vec<Pin>> {
    let mut s = st.svc.store();
    // Pins made by typing an index name ("NZ50") get the real symbol ("^NZ50").
    for p in s.pins().map_err(e)? {
        let fixed = mm_service::defaults::resolve(&p.symbol);
        if fixed != p.symbol {
            s.repoint_pin(p.id, &fixed).map_err(e)?;
        }
    }
    s.pins().map_err(e)
}

#[tauri::command]
pub async fn add_pin(app: AppHandle, st: St<'_>, kind: String, symbol: String, range: String) -> Res<i64> {
    let symbol = mm_service::defaults::resolve(&symbol);
    let id = st.svc.store().add_pin(&kind, &symbol, &range).map_err(e)?;
    let _ = app.emit("pins-changed", ());
    st.poke.notify_one();
    Ok(id)
}

#[tauri::command]
pub async fn remove_pin(app: AppHandle, st: St<'_>, id: i64) -> Res<()> {
    st.svc.store().remove_pin(id).map_err(e)?;
    let _ = app.emit("pins-changed", ());
    Ok(())
}

#[tauri::command]
pub async fn order_pins(app: AppHandle, st: St<'_>, ids: Vec<i64>) -> Res<()> {
    st.svc.store().order_pins(&ids).map_err(e)?;
    let _ = app.emit("pins-changed", ());
    Ok(())
}

#[tauri::command]
pub async fn open_pinned(app: AppHandle) -> Res<()> {
    windows::open_pinned(&app).map_err(e)
}

/// F7: open the pinned panel, or close it when it is open.
#[tauri::command]
pub async fn toggle_pinned(app: AppHandle) -> Res<bool> {
    windows::toggle_pinned(&app).map_err(e)
}

#[tauri::command]
pub async fn close_pinned(app: AppHandle, st: St<'_>) -> Res<()> {
    use tauri::Manager;
    if let Some(w) = app.get_webview_window("pinned") {
        w.close().map_err(e)?;
    }
    st.svc.store().set_setting("pinned_open", "0").map_err(e)
}

#[tauri::command]
pub async fn pinned_on_top(app: AppHandle, on: bool) -> Res<()> {
    windows::set_pinned_on_top(&app, on);
    Ok(())
}

/// Brings the main window back from the ticker strip, on a symbol's chart when one was clicked.
#[tauri::command]
pub async fn open_main(app: AppHandle, symbol: Option<String>) -> Res<()> {
    windows::show_main(&app);
    if let Some(s) = symbol {
        app.emit_to("main", "open-symbol", s).map_err(e)?;
    }
    Ok(())
}

/// Puts a symbol among the prices on Window Dock, or takes it off.
#[tauri::command]
pub async fn dock_show(app: AppHandle, st: St<'_>, symbol: String, on: bool) -> Res<String> {
    let said = st.svc.dock_show(&symbol, on).map_err(e)?;
    st.show_prices();
    let _ = app.emit("settings-changed", ());
    Ok(said)
}

/// What Window Dock is sent, for the preview (DOCK).
#[tauri::command]
pub async fn dock_preview(st: St<'_>) -> Res<mm_service::dock::Preview> {
    Ok(st.dock.preview(chrono::Utc::now().timestamp()))
}

/// The switches of the views offered to Window Dock.
#[tauri::command]
pub async fn dock_switches(st: St<'_>) -> Res<Vec<dockviews::Switch>> {
    Ok(st.svc.dock_switches())
}

/// The ticker's right-click menu, at the mouse. On a symbol, it can go on Window Dock.
#[tauri::command]
pub async fn ticker_menu(window: tauri::WebviewWindow, st: St<'_>, showing: tauri::State<'_, crate::ticker_menu::Showing>, symbol: Option<String>) -> Res<()> {
    crate::ticker_menu::show(&window, st.inner(), &showing, symbol.as_deref()).map_err(e)
}

/// Closes the ticker strip until the main window is next minimised.
#[tauri::command]
pub async fn hide_strip(st: St<'_>) -> Res<()> {
    st.strip_dismissed.store(true, Ordering::SeqCst);
    st.strip.notify_one();
    Ok(())
}

#[tauri::command]
pub async fn pause_alerts(app: AppHandle, st: St<'_>, how: String) -> Res<()> {
    st.svc.pause_alerts(&how).map_err(e)?;
    let _ = app.emit("settings-changed", ());
    Ok(())
}

// ── Settings and data ───────────────────────────────────────────────────────

/// Settings the screens can change, with their defaults.
const SETTINGS: &[(&str, &str)] = &[
    ("quote_secs", "30"),
    ("closed_secs", "900"),
    ("close_to_tray", "1"),
    ("pinned_on_top", "1"),
    ("chart_style", "candles"),
    ("layout", ""),
    ("newsdesk_url", "http://127.0.0.1:8020"),
    ("chart_events", "1"),
    ("tape_size", "medium"),
    ("tape_speed", "slow"),
    ("news_tape", "1"),
    ("news_prices", "1"),
    ("tape_indexes", "mostly"),
    ("tape_other", "1"),
    ("float_tape", "minimised"),
    ("float_news", "0"),
    ("float_reserve", "1"),
    ("float_dock", "0"),
    ("pinned_movers", "0"),
    ("chart_news", "1"),
    ("calendar_countries", "NZ,AU,US,EU,GB,JP,CN"),
    ("calendar_min_impact", "2"),
    ("econ_series", ""),
    ("fred_api_key", ""),
    ("worldmodel_url", "http://127.0.0.1:8000"),
    ("ollama_url", "http://127.0.0.1:11434"),
    ("report_model", ""),
    ("report_pause_newsdesk", "1"),
    ("sec", "on"),
    ("sec_contact", ""),
    ("deep_auto_read", "1"),
    ("regime_symbols", "^GSPC,^IXIC,^NZ50,^AXJO,^FTSE,^GDAXI,^N225,^HSI,^KS11,GC=F,BZ=F,NZDUSD=X,BTC-USD"),
    ("vs_market", "sp500"),
    ("members:^NZ50", ""),
    ("limit_company", "10"),
    ("limit_group", "25"),
    (dockprices::CHOSEN, dockprices::DEFAULT),
    (dockprices::ON, "1"),
    ("backup_dir", ""),
    ("update_check", "1"),
    (mm_service::reader::ON, "0"),
];

pub fn default_setting(key: &str) -> Option<&'static str> {
    SETTINGS.iter().find(|(k, _)| *k == key).map(|(_, d)| *d).or_else(|| dockviews::switch_default(key))
}

/// A setting as it is now: saved, or its default.
pub fn setting_now(st: &AppState, key: &str) -> String {
    st.svc.store().setting(key).ok().flatten().unwrap_or_else(|| default_setting(key).unwrap_or_default().to_string())
}

#[tauri::command]
pub async fn settings(st: St<'_>) -> Res<HashMap<String, String>> {
    let s = st.svc.store();
    SETTINGS.iter().map(|(k, d)| Ok((k.to_string(), s.setting(k).map_err(e)?.unwrap_or_else(|| d.to_string())))).collect()
}

#[tauri::command]
pub async fn set_setting(app: AppHandle, st: St<'_>, key: String, value: String) -> Res<()> {
    change_setting(&app, st.inner(), &key, &value)
}

/// Saves a setting and puts it into effect.
pub fn change_setting(app: &AppHandle, st: &Arc<AppState>, key: &str, value: &str) -> Res<()> {
    if default_setting(key).is_none() {
        return Err(format!("unknown setting {key}"));
    }
    st.svc.store().set_setting(key, value).map_err(e)?;
    if key == "pinned_on_top" {
        windows::set_pinned_on_top(app, value != "0");
    }
    if key == dockprices::CHOSEN || key == dockprices::ON {
        st.show_prices();
    }
    if dockviews::switch_default(key).is_some() {
        st.show_views();
    }
    if key.starts_with("float_") || key == "tape_size" {
        st.strip.notify_one();
    }
    if key == "fred_api_key" || key == "econ_series" || key == "worldmodel_url" {
        st.svc.retry_failed_series();
        let (state, app2) = (st.clone(), app.clone());
        tauri::async_runtime::spawn(async move {
            if state.svc.sync_worldmodel().await + state.svc.sync_indicators().await > 0 {
                let _ = app2.emit("economy", ());
            }
        });
    }
    let _ = app.emit("settings-changed", ());
    Ok(())
}

/// Quits the app completely (the window's close button only hides it to the tray).
#[tauri::command]
pub async fn quit_app(app: AppHandle, st: St<'_>) -> Res<()> {
    st.quitting.store(true, Ordering::SeqCst);
    app.exit(0);
    Ok(())
}

#[tauri::command]
pub async fn refresh_now(st: St<'_>) -> Res<()> {
    st.poke.notify_one();
    Ok(())
}

#[tauri::command]
pub async fn clear_downloads(st: St<'_>) -> Res<()> {
    st.svc.store().clear_downloads().map_err(e)?;
    st.poke.notify_one();
    Ok(())
}

// ── Sources and log ─────────────────────────────────────────────────────────

#[tauri::command]
pub async fn upkeep(st: St<'_>) -> Res<UpkeepView> {
    let svc = st.svc.clone();
    tauri::async_runtime::spawn_blocking(move || svc.upkeep_view()).await.map_err(e)
}

/// For the light in the status bar; changes arrive as "light" events.
#[tauri::command]
pub async fn light(st: St<'_>) -> Res<Light> {
    Ok(st.svc.light())
}

/// Opens the log's folder.
#[tauri::command]
pub async fn open_logs(st: St<'_>) -> Res<()> {
    open_in_browser(&log_folder(&st.svc.home).to_string_lossy()).map_err(e)
}

// ── Starting with Windows ───────────────────────────────────────────────────

#[tauri::command]
pub async fn startup() -> Res<Startup> {
    Ok(crate::startup::now())
}

#[tauri::command]
pub async fn set_startup(on: bool) -> Res<Startup> {
    crate::startup::set(on)
}

// ── New versions ────────────────────────────────────────────────────────────

/// Where new versions come from. The check on Windows puts a stand-in there.
pub fn versions_place() -> Place {
    Place::new(std::env::var("MARKETMONITOR_VERSIONS").ok().as_deref())
}

#[tauri::command]
pub async fn updates(st: St<'_>) -> Res<UpdateView> {
    Ok(st.svc.update_view())
}

#[tauri::command]
pub async fn look_for_updates(st: St<'_>) -> Res<UpdateView> {
    st.svc.look_for_updates(&versions_place()).await.map_err(e)
}

/// Fetches the newest version, backs up, starts its installer and quits. The installer replaces
/// the program and opens it again.
#[tauri::command]
pub async fn install_update(app: AppHandle, st: St<'_>) -> Res<()> {
    static BUSY: AtomicBool = AtomicBool::new(false);
    if !cfg!(windows) {
        return Err("Installing from here works on Windows only".into());
    }
    if BUSY.swap(true, Ordering::SeqCst) {
        return Err("It is already being installed".into());
    }
    let done = fetch_and_install(&app, st.inner()).await;
    BUSY.store(false, Ordering::SeqCst);
    done
}

async fn fetch_and_install(app: &AppHandle, st: &Arc<AppState>) -> Res<()> {
    let told = |x: f64| {
        let _ = app.emit("update-progress", x);
    };
    let setup = st.svc.fetch_update(&versions_place(), &told).await.map_err(|x| format!("{x:#}"))?;
    let svc = st.svc.clone();
    let _ = tauri::async_runtime::spawn_blocking(move || svc.back_up_first()).await;
    // Shows only its progress, installs over this version, and starts the program again.
    std::process::Command::new(&setup).args(["/P", "/R", "/UPDATE"]).spawn().map_err(|x| format!("The installer didn't start: {x}"))?;
    mm_service::upkeep::info("Closing to install the new version");
    st.quitting.store(true, Ordering::SeqCst);
    app.exit(0);
    Ok(())
}

// ── Backups ─────────────────────────────────────────────────────────────────

#[tauri::command]
pub async fn backups(st: St<'_>) -> Res<BackupsView> {
    let svc = st.svc.clone();
    tauri::async_runtime::spawn_blocking(move || svc.backups()).await.map_err(e)
}

/// The window's layout and choices, for the next backup.
#[tauri::command]
pub async fn keep_ui(st: St<'_>, json: String) -> Res<()> {
    st.svc.keep_ui(&json).map_err(e)
}

#[tauri::command]
pub async fn back_up_now(st: St<'_>) -> Res<()> {
    let svc = st.svc.clone();
    tauri::async_runtime::spawn_blocking(move || svc.back_up()).await.map_err(e)?.map(|_| ()).map_err(|x| format!("{x:#}"))
}

/// Puts a backup back. The window then writes its layout back and calls [`reload_windows`].
#[tauri::command]
pub async fn restore_backup(app: AppHandle, st: St<'_>, file: String) -> Res<Restored> {
    let svc = st.svc.clone();
    let (done, lost) = tauri::async_runtime::spawn_blocking(move || svc.restore(Path::new(&file))).await.map_err(e)?.map_err(|x| format!("{x:#}"))?;
    if !lost.is_empty() {
        let (svc, app) = (st.svc.clone(), app.clone());
        tauri::async_runtime::spawn_blocking(move || {
            let n = svc.read_lost_reports(&lost);
            let _ = app.emit("status", format!("Added {n} of {} reports again", lost.len()));
            let _ = app.emit("deep", ());
        });
    }
    windows::set_pinned_on_top(&app, setting_now(st.inner(), "pinned_on_top") != "0");
    st.strip.notify_one();
    st.poke.notify_one();
    Ok(done)
}

/// Every window starts afresh, after a restore.
#[tauri::command]
pub async fn reload_windows(app: AppHandle) -> Res<()> {
    app.emit("reload", ()).map_err(e)
}

#[tauri::command]
pub async fn redownload(st: St<'_>, symbol: String) -> Res<()> {
    st.svc.store().forget_symbol(&symbol).map_err(e)?;
    st.svc.ensure_history(&symbol).await.map(|_| ()).map_err(e)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A box on a screen whose setting isn't listed here looks fine but never saves.
    #[test]
    fn every_setting_on_a_screen_can_be_saved() {
        let screens = [include_str!("../../src/terminal.ts"), include_str!("../../src/dig.ts"), include_str!("../../src/updates.ts")].concat();
        let mut found = 0;
        for (key, _) in screens.split("<input ").skip(1).chain(screens.split("<select ").skip(1)).filter_map(|t| t.split('>').next()?.split_once("data-k=\"")?.1.split_once('"')) {
            if !key.contains('$') {
                found += 1;
                assert!(SETTINGS.iter().any(|(k, _)| *k == key), "{key} is on a screen but can't be saved");
            }
        }
        assert!(found > 10);
    }
}

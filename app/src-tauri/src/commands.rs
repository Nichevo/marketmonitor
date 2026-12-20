//! Commands the screens call through `invoke`. Errors go back as plain text for the status bar.

use crate::{windows, AppState};
use mm_service::charts::{ChartData, Range};
use mm_service::defaults::{Fixed, MACRO, MARKETS};
use mm_service::scan::{Movers, ScanRow};
use mm_service::sync::Analysis;
use mm_sources::yahoo::Found;
use mm_store::{Pin, Quote, Watchlist};
use serde::Serialize;
use std::collections::HashMap;
use std::sync::atomic::Ordering;
use std::sync::Arc;
use tauri::{AppHandle, Emitter, State};

type St<'a> = State<'a, Arc<AppState>>;
type Res<T> = Result<T, String>;

fn e<E: std::fmt::Display>(err: E) -> String {
    err.to_string()
}

#[derive(Serialize)]
pub struct AppInfo {
    version: &'static str,
    home: String,
    markets: &'static [Fixed],
    macro_board: &'static [Fixed],
    alerts_paused_until: i64,
}

#[tauri::command]
pub fn app_info(st: St) -> AppInfo {
    AppInfo {
        version: env!("CARGO_PKG_VERSION"),
        home: st.svc.home.display().to_string(),
        markets: MARKETS,
        macro_board: MACRO,
        alerts_paused_until: st.alerts_paused_until.load(Ordering::SeqCst),
    }
}

// ── Watchlists ──────────────────────────────────────────────────────────────

#[tauri::command]
pub fn watchlists(st: St) -> Res<Vec<Watchlist>> {
    st.svc.store().watchlists().map_err(e)
}

#[tauri::command]
pub fn create_watchlist(st: St, name: String) -> Res<i64> {
    st.svc.store().create_watchlist(name.trim()).map_err(e)
}

#[tauri::command]
pub fn rename_watchlist(st: St, id: i64, name: String) -> Res<()> {
    st.svc.store().rename_watchlist(id, name.trim()).map_err(e)
}

#[tauri::command]
pub fn delete_watchlist(st: St, id: i64) -> Res<()> {
    st.svc.store().delete_watchlist(id).map_err(e)
}

/// Adds tickers typed or pasted: separated by commas, semicolons, tabs or new lines.
#[tauri::command]
pub fn add_items(st: St, id: i64, text: String) -> Res<usize> {
    let tickers: Vec<String> = text.split([',', ';', '\n', '\r', '\t']).map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect();
    let n = st.svc.store().add_items(id, &tickers).map_err(e)?;
    st.poke.notify_one();
    Ok(n)
}

#[tauri::command]
pub fn remove_item(st: St, id: i64) -> Res<()> {
    st.svc.store().remove_item(id).map_err(e)
}

// ── Prices and analysis ─────────────────────────────────────────────────────

#[tauri::command]
pub fn quotes(st: St) -> Res<Vec<Quote>> {
    st.svc.store().quotes().map_err(e)
}

async fn have_history(st: &AppState, symbol: &str) {
    let missing = st.svc.store().fetched(symbol, "1d").ok().flatten().is_none();
    if missing {
        let _ = st.svc.ensure_history(symbol).await;
    }
}

#[tauri::command]
pub async fn chart(st: St<'_>, symbol: String, range: String) -> Res<ChartData> {
    let r = Range::parse(&range).ok_or_else(|| format!("unknown range {range}"))?;
    have_history(&st, &symbol).await;
    st.svc.chart(&symbol, r, chrono::Utc::now()).map_err(e)
}

#[tauri::command]
pub async fn analysis(st: St<'_>, symbol: String) -> Res<Analysis> {
    have_history(&st, &symbol).await;
    let bench = mm_service::defaults::benchmark_for(&symbol);
    have_history(&st, bench).await;
    st.svc.analysis(&symbol).map_err(e)
}

#[tauri::command]
pub fn scanner(st: St, symbols: Vec<String>) -> Res<Vec<ScanRow>> {
    st.svc.scanner(&symbols).map_err(e)
}

#[tauri::command]
pub fn movers(st: St, symbols: Vec<String>, n: usize) -> Res<Movers> {
    let q: Vec<Quote> = st.svc.store().quotes().map_err(e)?.into_iter().filter(|q| symbols.contains(&q.symbol)).collect();
    Ok(mm_service::scan::movers(&q, n))
}

#[tauri::command]
pub fn sparklines(st: St, symbols: Vec<String>) -> Res<HashMap<String, Vec<(i64, f64)>>> {
    symbols.into_iter().map(|s| st.svc.sparkline(&s).map(|v| (s, v)).map_err(e)).collect()
}

#[tauri::command]
pub async fn search(st: St<'_>, query: String) -> Res<Vec<Found>> {
    st.svc.search(&query).await.map_err(e)
}

// ── Pins and the pinned panel ───────────────────────────────────────────────

#[tauri::command]
pub fn pins(st: St) -> Res<Vec<Pin>> {
    st.svc.store().pins().map_err(e)
}

#[tauri::command]
pub fn add_pin(app: AppHandle, st: St, kind: String, symbol: String, range: String) -> Res<i64> {
    let id = st.svc.store().add_pin(&kind, &symbol, &range).map_err(e)?;
    let _ = app.emit("pins-changed", ());
    st.poke.notify_one();
    Ok(id)
}

#[tauri::command]
pub fn remove_pin(app: AppHandle, st: St, id: i64) -> Res<()> {
    st.svc.store().remove_pin(id).map_err(e)?;
    let _ = app.emit("pins-changed", ());
    Ok(())
}

#[tauri::command]
pub fn order_pins(app: AppHandle, st: St, ids: Vec<i64>) -> Res<()> {
    st.svc.store().order_pins(&ids).map_err(e)?;
    let _ = app.emit("pins-changed", ());
    Ok(())
}

#[tauri::command]
pub fn open_pinned(app: AppHandle) -> Res<()> {
    windows::open_pinned(&app).map_err(e)
}

#[tauri::command]
pub fn close_pinned(app: AppHandle, st: St) -> Res<()> {
    use tauri::Manager;
    if let Some(w) = app.get_webview_window("pinned") {
        w.close().map_err(e)?;
    }
    st.svc.store().set_setting("pinned_open", "0").map_err(e)
}

#[tauri::command]
pub fn pinned_on_top(app: AppHandle, on: bool) {
    windows::set_pinned_on_top(&app, on);
}

#[tauri::command]
pub fn pause_alerts(app: AppHandle, st: St, minutes: i64) {
    let until = if minutes <= 0 { 0 } else { chrono::Utc::now().timestamp() + minutes * 60 };
    st.alerts_paused_until.store(until, Ordering::SeqCst);
    let _ = app.emit("settings-changed", ());
}

// ── Settings and data ───────────────────────────────────────────────────────

/// Settings the screens can change, with their defaults.
const SETTINGS: &[(&str, &str)] = &[
    ("quote_secs", "30"),
    ("closed_secs", "900"),
    ("alert_step_pct", "3"),
    ("close_to_tray", "1"),
    ("pinned_on_top", "1"),
    ("chart_style", "candles"),
    ("layout", ""),
];

#[tauri::command]
pub fn settings(st: St) -> Res<HashMap<String, String>> {
    let s = st.svc.store();
    SETTINGS.iter().map(|(k, d)| Ok((k.to_string(), s.setting(k).map_err(e)?.unwrap_or_else(|| d.to_string())))).collect()
}

#[tauri::command]
pub fn set_setting(app: AppHandle, st: St, key: String, value: String) -> Res<()> {
    if !SETTINGS.iter().any(|(k, _)| *k == key) {
        return Err(format!("unknown setting {key}"));
    }
    st.svc.store().set_setting(&key, &value).map_err(e)?;
    if key == "pinned_on_top" {
        windows::set_pinned_on_top(&app, value != "0");
    }
    let _ = app.emit("settings-changed", ());
    Ok(())
}

#[tauri::command]
pub fn refresh_now(st: St) {
    st.poke.notify_one();
}

#[tauri::command]
pub fn clear_downloads(st: St) -> Res<()> {
    st.svc.store().clear_downloads().map_err(e)?;
    st.poke.notify_one();
    Ok(())
}

#[tauri::command]
pub async fn redownload(st: St<'_>, symbol: String) -> Res<()> {
    st.svc.store().forget_symbol(&symbol).map_err(e)?;
    st.svc.ensure_history(&symbol).await.map(|_| ()).map_err(e)
}

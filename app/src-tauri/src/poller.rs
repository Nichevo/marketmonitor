//! Background work: fresh quotes every few seconds for markets that are open (every 15 minutes
//! for closed ones), history top-ups every 30 minutes, prices for every other share mentioned,
//! the calendar, and move alerts.

use crate::AppState;
use chrono::Utc;
use mm_service::alerts::{Alert, Delivery};
use std::sync::Arc;
use std::time::Duration;
use tauri::{AppHandle, Emitter};
use tauri_plugin_notification::NotificationExt;

pub fn start(app: AppHandle, st: Arc<AppState>) {
    if st.svc.fix_market_names() > 0 {
        let _ = app.emit("watchlists", ());
    }
    let (a, s) = (app.clone(), st.clone());
    tauri::async_runtime::spawn(async move { quotes_loop(a, s).await });
    let (a, s) = (app.clone(), st.clone());
    tauri::async_runtime::spawn(async move { history_loop(a, s).await });
    let (a, s) = (app.clone(), st.clone());
    tauri::async_runtime::spawn(async move { mentioned_loop(a, s).await });
    let (a, s) = (app.clone(), st.clone());
    tauri::async_runtime::spawn(async move { economy_loop(a, s).await });
    let (a, s) = (app.clone(), st.clone());
    tauri::async_runtime::spawn(async move { congress_loop(a, s).await });
    let (a, s) = (app.clone(), st.clone());
    tauri::async_runtime::spawn(async move { markets_loop(a, s).await });
    let (a, s) = (app.clone(), st.clone());
    tauri::async_runtime::spawn(async move { after_loop(a, s).await });
    let (a, s) = (app.clone(), st.clone());
    tauri::async_runtime::spawn(async move { deep_loop(a, s).await });
    let (a, s) = (app.clone(), st.clone());
    tauri::async_runtime::spawn(async move { forecast_loop(a, s).await });
    let (a, s) = (app.clone(), st.clone());
    tauri::async_runtime::spawn(async move { release_loop(a, s).await });
    let s = st.clone();
    tauri::async_runtime::spawn(async move { backup_loop(s).await });
    tauri::async_runtime::spawn(async move { calendar_loop(app, st).await });
}

/// The daily backup: soon after midnight, or once the app is open that day. One that fails (the
/// folder's drive isn't there) is tried again; Settings says why.
async fn backup_loop(st: Arc<AppState>) {
    tokio::time::sleep(Duration::from_secs(4 * 60)).await;
    loop {
        let s = st.clone();
        let _ = tauri::async_runtime::spawn_blocking(move || s.svc.back_up_if_due()).await;
        tokio::time::sleep(Duration::from_secs(30 * 60)).await;
    }
}

/// The Economy page's figures (Worldmodel, FRED, IMF) and the watchlist's company details: on their own, so a long calendar or
/// company-dates pass never holds them up. Each source is only fetched when it is due.
async fn economy_loop(app: AppHandle, st: Arc<AppState>) {
    tokio::time::sleep(Duration::from_secs(5)).await;
    loop {
        if st.svc.sync_worldmodel().await + st.svc.sync_indicators().await + st.svc.sync_outlook().await > 0 {
            let _ = app.emit("economy", ());
        }
        // Company details for the watchlist's columns (25 a pass, weekly each).
        if st.svc.sync_sectors().await > 0 {
            let _ = app.emit("watch-info", ());
        }
        tokio::time::sleep(Duration::from_secs(10 * 60)).await;
    }
}

/// Shows alerts as Windows pop-ups and in the window, as chosen on the ALERT page. All of them
/// are in the list there too.
pub fn tell(app: &AppHandle, d: &Delivery, sound: bool) {
    for a in &d.popup {
        let mut n = app.notification().builder().title(&a.title).body(&a.body);
        if sound {
            // Windows' own sound; without one the pop-up is silent.
            n = n.sound("Default");
        }
        let _ = n.show();
    }
    for a in &d.app {
        let _ = app.emit("alert", a);
    }
}

/// Tells about new price alerts, and puts them in Window Dock's file at once: a dot makes no
/// noise, so pausing and quiet hours don't hold it back.
fn raise(app: &AppHandle, st: &AppState, alerts: Vec<Alert>) {
    let p = st.svc.alert_prefs();
    st.dock.add(alerts.iter().filter(|a| p.shown(&a.kind)).filter_map(|a| a.dock.clone()).collect());
    tell(app, &st.svc.deliver(alerts), p.sound);
}

/// The markets' members and period prices, and private companies: twice a day each, so their
/// pages open at once. Then watched companies' insiders and analysts, and the alerts that hang
/// on these.
async fn markets_loop(app: AppHandle, st: Arc<AppState>) {
    tokio::time::sleep(Duration::from_secs(45)).await;
    loop {
        st.svc.sync_markets().await;
        st.svc.sync_people().await;
        let alerts = st.svc.slow_alerts().await;
        tell(&app, &st.svc.deliver(alerts), st.svc.alert_prefs().sound);
        tokio::time::sleep(Duration::from_secs(30 * 60)).await;
    }
}

/// US Congress members' trade reports: a pass every minute while there is a backlog (the first
/// download reads a few thousand reports), then hourly.
async fn congress_loop(app: AppHandle, st: Arc<AppState>) {
    tokio::time::sleep(Duration::from_secs(60)).await;
    loop {
        if st.svc.sync_congress().await > 0 {
            let _ = app.emit("congress", ());
        }
        let wait = if st.svc.congress_waiting() > 0 { 60 } else { 3600 };
        tokio::time::sleep(Duration::from_secs(wait)).await;
    }
}

/// The "what happened next" page: daily prices for every share it measures (Congress trades'
/// shares included), SEC announcements, a history of news stories; then measures everything
/// again. Every 2 minutes while downloads are waiting, then hourly.
async fn after_loop(app: AppHandle, st: Arc<AppState>) {
    tokio::time::sleep(Duration::from_secs(90)).await;
    let mut passes = 0u32;
    loop {
        let got = st.svc.sync_after_prices().await + st.svc.sync_sec().await + st.svc.sync_story_history().await;
        passes += 1;
        // Measure again after new data, at most every 10 passes while downloading.
        if st.svc.after_stale() || (got > 0 && passes.is_multiple_of(10)) || (got > 0 && st.svc.after_waiting_count() == 0) {
            let svc = st.clone();
            let n = tauri::async_runtime::spawn_blocking(move || svc.svc.rebuild_after()).await.unwrap_or(0);
            if n > 0 {
                let _ = app.emit("after", ());
            }
        }
        let wait = if st.svc.after_waiting_count() > 0 { 120 } else { 3600 };
        tokio::time::sleep(Duration::from_secs(wait)).await;
    }
}

/// The week's forecasts for every share whose prices are kept (followed ones first), saved before the week starts. Checked every 20
/// minutes, as each share's prices come in.
async fn forecast_loop(app: AppHandle, st: Arc<AppState>) {
    tokio::time::sleep(Duration::from_secs(150)).await;
    loop {
        let s = st.clone();
        let all = tauri::async_runtime::spawn_blocking(move || s.svc.forecast_symbols()).await.unwrap_or_default();
        for part in all.chunks(200) {
            let (s, part) = (st.clone(), part.to_vec());
            if tauri::async_runtime::spawn_blocking(move || s.svc.save_weekly_for(&part)).await.unwrap_or(0) > 0 {
                let _ = app.emit("forecasts", ());
            }
        }
        tokio::time::sleep(Duration::from_secs(20 * 60)).await;
    }
}

/// Ten years of accounts for watched companies: a few a minute until all are here, then
/// checked hourly (each is fetched again weekly).
async fn deep_loop(app: AppHandle, st: Arc<AppState>) {
    tokio::time::sleep(Duration::from_secs(75)).await;
    loop {
        let got = st.svc.sync_deep().await;
        if got > 0 {
            let _ = app.emit("deep", ());
        }
        // New annual reports: found and added by themselves, then read by the local model.
        let a = app.clone();
        if !st.svc.sync_new_reports(move |m| { let _ = a.emit("deep-status", m); }).await.is_empty() {
            let _ = app.emit("deep", ());
        }
        let a = app.clone();
        if st.svc.sync_older_years(move |m| { let _ = a.emit("deep-status", m); }).await.is_some() {
            let _ = app.emit("deep", ());
        }
        let a = app.clone();
        if st.svc.read_new_reports(move |p| { let _ = a.emit("report", p); }).await > 0 {
            let _ = app.emit("deep", ());
        }
        let wait = if got > 0 && st.svc.deep_waiting() > 0 { 30 } else { 3600 };
        tokio::time::sleep(Duration::from_secs(wait)).await;
    }
}

/// The economic calendar feeds and company dates: checked every 30 minutes, each fetched only
/// when it is due (ForexFactory every 3 hours, company dates daily...).
async fn calendar_loop(app: AppHandle, st: Arc<AppState>) {
    tokio::time::sleep(Duration::from_secs(20)).await;
    loop {
        let n = st.svc.sync_economy().await + st.svc.sync_companies().await;
        if n > 0 {
            let _ = app.emit("calendar", n);
        }
        tokio::time::sleep(Duration::from_secs(30 * 60)).await;
    }
}

/// Results of economic releases: on its own, so that they come within minutes even while the
/// company dates are being fetched.
async fn release_loop(app: AppHandle, st: Arc<AppState>) {
    tokio::time::sleep(Duration::from_secs(12)).await;
    loop {
        let n = st.svc.sync_releases().await;
        if n > 0 {
            let _ = app.emit("calendar", n);
        }
        tokio::time::sleep(Duration::from_secs(st.svc.release_wait())).await;
    }
}

async fn quotes_loop(app: AppHandle, st: Arc<AppState>) {
    loop {
        let svc = &st.svc;
        let open_secs = svc.setting_f64("quote_secs", 30.0).max(10.0) as i64;
        let closed_secs = svc.setting_f64("closed_secs", 900.0).max(60.0) as i64;
        if let Ok(all) = svc.all_symbols() {
            let due = svc.due(&all, Utc::now(), open_secs, closed_secs);
            if !due.is_empty() {
                let quotes = svc.refresh(&due).await;
                let _ = app.emit("quotes", &quotes);
                raise(&app, &st, svc.price_alerts(&quotes));
            }
        }
        tell(&app, &svc.waited(), svc.alert_prefs().sound);
        tokio::select! {
            _ = tokio::time::sleep(Duration::from_secs(5)) => {}
            _ = st.poke.notified() => {
                // "Refresh now": forget when everything was last fetched.
                st.svc.forget_refresh_times();
            }
        }
    }
}

async fn history_loop(app: AppHandle, st: Arc<AppState>) {
    // Give the first quotes a head start.
    tokio::time::sleep(Duration::from_secs(3)).await;
    let mut last_tidy = 0i64;
    loop {
        let symbols = st.svc.all_symbols().unwrap_or_default();
        let total = symbols.len();
        for (i, s) in symbols.iter().enumerate() {
            let _ = app.emit("status", format!("History {}/{total}: {s}", i + 1));
            match st.svc.ensure_history(s).await {
                Ok(true) => {
                    let _ = app.emit("history", s);
                }
                Ok(false) => {}
                Err(e) => {
                    let _ = app.emit("status", format!("History for {s} failed: {e}"));
                }
            }
            // Be gentle with Yahoo.
            tokio::time::sleep(Duration::from_millis(400)).await;
        }
        let _ = app.emit("status", "History up to date");
        let now = Utc::now().timestamp();
        if now - last_tidy > 86400 {
            let _ = st.svc.tidy();
            last_tidy = now;
        }
        tokio::time::sleep(Duration::from_secs(30 * 60)).await;
    }
}

/// Prices for every share any screen names (Congress, markets and sectors, news...). The first
/// time through takes a few hours; after that it is mostly one request a share a day.
async fn mentioned_loop(app: AppHandle, st: Arc<AppState>) {
    // After the followed shares and the first market lists.
    tokio::time::sleep(Duration::from_secs(120)).await;
    loop {
        let due = st.svc.mentioned_due(Utc::now().timestamp());
        let mut wait = 10 * 60;
        for (i, d) in due.iter().enumerate() {
            if i % 25 == 0 {
                let _ = app.emit("status", format!("Prices for every share mentioned: {} to go", due.len() - i));
            }
            match st.svc.sync_mentioned(d).await {
                Ok(true) => {
                    let _ = app.emit("history", &d.symbol);
                }
                Ok(false) => {}
                Err(e) => {
                    let _ = app.emit("status", format!("Prices for shares mentioned: {} to go, trying again in 15 minutes ({e})", due.len() - i));
                    wait = 15 * 60;
                    break;
                }
            }
        }
        tokio::time::sleep(Duration::from_secs(wait)).await;
    }
}

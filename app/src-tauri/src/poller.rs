//! Background work: fresh quotes every few seconds for markets that are open (every 15 minutes
//! for closed ones), history top-ups every 30 minutes, prices for every other share mentioned and
//! for other programs that ask, the calendar, and move alerts. Each job starts again by itself if it crashes.

use crate::AppState;
use chrono::Utc;
use mm_core::upkeep::wait_after_crash;
use mm_service::alerts::{Alert, Delivery};
use mm_service::handouts::{self, Handouts};
use mm_service::reader::Tries;
use std::future::Future;
use std::sync::Arc;
use std::time::Duration;
use tauri::{AppHandle, Emitter};
use tauri_plugin_notification::NotificationExt;

pub fn start(app: AppHandle, st: Arc<AppState>) {
    if st.svc.fix_market_names() > 0 {
        let _ = app.emit("watchlists", ());
    }
    keep("quotes", &app, &st, quotes_loop);
    keep("history", &app, &st, history_loop);
    keep("mentioned", &app, &st, mentioned_loop);
    keep("handouts", &app, &st, handouts_loop);
    keep("reader", &app, &st, reader_loop);
    keep("dock", &app, &st, dock_loop);
    keep("graphs", &app, &st, graphs_loop);
    keep("economy", &app, &st, economy_loop);
    keep("congress", &app, &st, congress_loop);
    keep("announced", &app, &st, announced_loop);
    keep("shorts", &app, &st, shorts_loop);
    keep("crowd", &app, &st, crowd_loop);
    keep("markets", &app, &st, markets_loop);
    keep("after", &app, &st, after_loop);
    keep("accounts", &app, &st, deep_loop);
    keep("forecasts", &app, &st, forecast_loop);
    keep("releases", &app, &st, release_loop);
    keep("calendar", &app, &st, calendar_loop);
    keep("backup", &app, &st, backup_loop);
    keep("updates", &app, &st, update_loop);
    keep("ticker", &app, &st, crate::strip::run);
    keep("upkeep", &app, &st, upkeep_loop);
}

/// Runs a job for as long as the app is open. One that crashes is started again, after a wait
/// that grows if it keeps crashing; the others don't notice.
fn keep<F, Fut>(job: &'static str, app: &AppHandle, st: &Arc<AppState>, run: F)
where
    F: Fn(AppHandle, Arc<AppState>) -> Fut + Send + 'static,
    Fut: Future<Output = ()> + Send + 'static,
{
    let (app, st) = (app.clone(), st.clone());
    tauri::async_runtime::spawn(async move {
        let mut wait = None;
        loop {
            let began = std::time::Instant::now();
            st.svc.working(job);
            // In a task of its own, so that its crash ends only that.
            let _ = tauri::async_runtime::spawn(run(app.clone(), st.clone())).await;
            let secs = wait_after_crash(wait, began.elapsed().as_secs());
            wait = Some(secs);
            st.svc.crashed(job, secs);
            tokio::time::sleep(Duration::from_secs(secs)).await;
        }
    });
}

/// Waits before a job's next pass, and says so on the Sources page.
async fn rest(st: &AppState, job: &'static str, secs: u64) {
    st.svc.resting(job, secs);
    tokio::time::sleep(Duration::from_secs(secs)).await;
    st.svc.working(job);
}

/// Logs sources that fail or work again, and tells the window's status bar.
async fn upkeep_loop(app: AppHandle, st: Arc<AppState>) {
    let mut was = None;
    loop {
        rest(&st, "upkeep", 60).await;
        let _ = st.svc.look_after();
        let light = st.svc.light();
        if was.as_ref() != Some(&light) {
            let _ = app.emit("light", &light);
            was = Some(light);
        }
    }
}

/// The daily backup: soon after midnight, or once the app is open that day. One that fails (the
/// folder's drive isn't there) is tried again; Settings says why.
async fn backup_loop(_: AppHandle, st: Arc<AppState>) {
    rest(&st, "backup", 4 * 60).await;
    loop {
        let s = st.clone();
        let _ = tauri::async_runtime::spawn_blocking(move || s.svc.back_up_if_due()).await;
        rest(&st, "backup", 30 * 60).await;
    }
}

/// Asks GitHub for new versions a few times a day; the window's status bar shows one.
async fn update_loop(app: AppHandle, st: Arc<AppState>) {
    rest(&st, "updates", 60).await;
    loop {
        if st.svc.looks_for_updates() {
            if let Ok(v) = st.svc.look_for_updates(&crate::commands::versions_place()).await {
                let _ = app.emit("update", v);
            }
        }
        rest(&st, "updates", 6 * 3600).await;
    }
}

/// The Economy page's figures (Worldmodel, FRED, IMF) and the watchlist's company details: on their own, so a long calendar or
/// company-dates pass never holds them up. Each source is only fetched when it is due.
async fn economy_loop(app: AppHandle, st: Arc<AppState>) {
    rest(&st, "economy", 5).await;
    loop {
        if st.svc.sync_worldmodel().await + st.svc.sync_indicators().await + st.svc.sync_outlook().await > 0 {
            let _ = app.emit("economy", ());
        }
        // Company details for the watchlist's columns (25 a pass, weekly each).
        if st.svc.sync_sectors().await > 0 {
            let _ = app.emit("watch-info", ());
        }
        rest(&st, "economy", 10 * 60).await;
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
    rest(&st, "markets", 45).await;
    loop {
        st.svc.sync_markets().await;
        st.svc.sync_people().await;
        let alerts = st.svc.slow_alerts().await;
        tell(&app, &st.svc.deliver(alerts), st.svc.alert_prefs().sound);
        rest(&st, "markets", 30 * 60).await;
    }
}

/// What companies tell the New Zealand and Australian exchanges: every ten minutes in their
/// working day, seldom otherwise. Then the alerts on what is new.
async fn announced_loop(app: AppHandle, st: Arc<AppState>) {
    rest(&st, "announced", 15).await;
    loop {
        let new = st.svc.sync_announcements().await;
        if !new.is_empty() {
            let _ = app.emit("announced", new.len());
            tell(&app, &st.svc.deliver(st.svc.announcement_alerts(&new)), st.svc.alert_prefs().sound);
        }
        rest(&st, "announced", st.svc.announce_wait()).await;
    }
}

/// US Congress members' trade reports: a pass every minute while there is a backlog (the first
/// download reads a few thousand reports), then hourly.
async fn congress_loop(app: AppHandle, st: Arc<AppState>) {
    rest(&st, "congress", 60).await;
    loop {
        if st.svc.sync_congress().await > 0 {
            let _ = app.emit("congress", ());
        }
        let wait = if st.svc.congress_waiting() > 0 { 60 } else { 3600 };
        rest(&st, "congress", wait).await;
    }
}

/// ASIC's tables of short positions: a new one each trading day, a year of them the first time.
async fn shorts_loop(app: AppHandle, st: Arc<AppState>) {
    rest(&st, "shorts", 100).await;
    loop {
        if st.svc.sync_shorts().await.is_ok_and(|n| n > 0) {
            let _ = app.emit("shorts", ());
        }
        rest(&st, "shorts", 600).await;
    }
}

/// Who holds the bets in US futures, short selling in the US, options and lending: looked at every
/// 15 minutes, each fetched only when it is due.
async fn crowd_loop(app: AppHandle, st: Arc<AppState>) {
    rest(&st, "crowd", 130).await;
    loop {
        if st.svc.sync_crowd().await > 0 {
            let _ = app.emit("crowd", ());
        }
        rest(&st, "crowd", 15 * 60).await;
    }
}

/// The "what happened next" page: daily prices for every share it measures (Congress trades'
/// shares included), SEC announcements, a history of news stories; then measures everything
/// again. Every 2 minutes while downloads are waiting, then hourly.
async fn after_loop(app: AppHandle, st: Arc<AppState>) {
    rest(&st, "after", 90).await;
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
        rest(&st, "after", wait).await;
    }
}

/// The week's forecasts for every share whose prices are kept (followed ones first), saved before the week starts. Checked every 20
/// minutes, as each share's prices come in.
async fn forecast_loop(app: AppHandle, st: Arc<AppState>) {
    rest(&st, "forecasts", 150).await;
    loop {
        let s = st.clone();
        let all = tauri::async_runtime::spawn_blocking(move || s.svc.forecast_symbols()).await.unwrap_or_default();
        for part in all.chunks(200) {
            let (s, part) = (st.clone(), part.to_vec());
            if tauri::async_runtime::spawn_blocking(move || s.svc.save_weekly_for(&part)).await.unwrap_or(0) > 0 {
                let _ = app.emit("forecasts", ());
            }
        }
        rest(&st, "forecasts", 20 * 60).await;
    }
}

/// Ten years of accounts for watched companies: a few a minute until all are here, then
/// checked hourly (each is fetched again weekly).
async fn deep_loop(app: AppHandle, st: Arc<AppState>) {
    rest(&st, "accounts", 75).await;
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
        rest(&st, "accounts", wait).await;
    }
}

/// The economic calendar feeds and company dates: checked every 30 minutes, each fetched only
/// when it is due (ForexFactory every 3 hours, company dates daily...).
async fn calendar_loop(app: AppHandle, st: Arc<AppState>) {
    rest(&st, "calendar", 20).await;
    loop {
        let n = st.svc.sync_economy().await + st.svc.sync_companies().await;
        if n > 0 {
            let _ = app.emit("calendar", n);
        }
        rest(&st, "calendar", 30 * 60).await;
    }
}

/// Results of economic releases: on its own, so that they come within minutes even while the
/// company dates are being fetched.
async fn release_loop(app: AppHandle, st: Arc<AppState>) {
    rest(&st, "releases", 12).await;
    loop {
        let n = st.svc.sync_releases().await;
        if n > 0 {
            let _ = app.emit("calendar", n);
        }
        // New Zealand's results come with the other calendar feeds, so look every time.
        tell(&app, &st.svc.deliver(st.svc.release_alerts()), st.svc.alert_prefs().sound);
        rest(&st, "releases", st.svc.release_wait()).await;
    }
}

async fn quotes_loop(app: AppHandle, st: Arc<AppState>) {
    loop {
        st.svc.working("quotes");
        let svc = &st.svc;
        let open_secs = svc.setting_f64("quote_secs", 30.0).max(10.0) as i64;
        let closed_secs = svc.setting_f64("closed_secs", 900.0).max(60.0) as i64;
        if let Ok(all) = svc.quote_symbols() {
            let due = svc.due(&all, Utc::now(), open_secs, closed_secs);
            if !due.is_empty() {
                let quotes = svc.refresh(&due).await;
                let _ = app.emit("quotes", &quotes);
                raise(&app, &st, svc.price_alerts(&quotes));
            }
        }
        // Each time round, as a market shutting changes what is said too.
        st.show_prices();
        tell(&app, &svc.waited(), svc.alert_prefs().sound);
        svc.resting("quotes", 5);
        tokio::select! {
            _ = tokio::time::sleep(Duration::from_secs(5)) => {}
            _ = st.poke.notified() => {
                // "Refresh now": forget when everything was last fetched.
                st.svc.forget_refresh_times();
            }
        }
    }
}

/// Window Dock's views, from what is saved. Apart from the prices, so that a slow answer from
/// Yahoo doesn't hold them up.
async fn dock_loop(_: AppHandle, st: Arc<AppState>) {
    loop {
        let s = st.clone();
        let _ = tauri::async_runtime::spawn_blocking(move || s.show_views()).await;
        rest(&st, "dock", 3).await;
    }
}

/// The 5-minute prices behind the graphs on Window Dock: soon after a symbol is chosen, then topped up.
async fn graphs_loop(_: AppHandle, st: Arc<AppState>) {
    loop {
        if st.svc.sync_dock().await {
            st.show_prices();
        }
        rest(&st, "graphs", 3).await;
    }
}

async fn history_loop(app: AppHandle, st: Arc<AppState>) {
    // Give the first quotes a head start.
    rest(&st, "history", 3).await;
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
        rest(&st, "history", 30 * 60).await;
    }
}

/// Prices for every share any screen names (Congress, markets and sectors, news...). The first
/// time through takes a few hours; after that it is mostly one request a share a day.
async fn mentioned_loop(app: AppHandle, st: Arc<AppState>) {
    // After the followed shares and the first market lists.
    rest(&st, "mentioned", 120).await;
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
        rest(&st, "mentioned", wait).await;
    }
}

/// Prices for other programs on this PC that left a list of what they need. Someone may be waiting
/// for a price they just asked for, so it looks often.
async fn handouts_loop(_: AppHandle, st: Arc<AppState>) {
    let folder = handouts::folder();
    let mut handed = Handouts::default();
    loop {
        rest(&st, "handouts", 15).await;
        if let Some(folder) = &folder {
            st.svc.look_at_lists(folder, &mut handed).await;
        }
    }
}

/// The page of market moves for the newsletter reader, when it is switched on. A job of its own:
/// one page takes up to a minute of downloads.
async fn reader_loop(_: AppHandle, st: Arc<AppState>) {
    let folder = handouts::folder();
    let mut tries = Tries::default();
    loop {
        rest(&st, "reader", 30).await;
        if let Some(folder) = &folder {
            st.svc.look_at_reader(folder, &mut tries).await;
        }
    }
}

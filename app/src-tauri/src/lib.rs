//! The desktop shell: the main terminal window, the tray icon, the pinned always-on-top panel,
//! the ticker strip, the background poller and the commands the screens call. All the work is in `mm-service`.

mod commands;
mod poller;
mod startup;
mod strip;
mod ticker_menu;
mod windows;

use mm_service::dock::{self, Feed};
use mm_service::Service;
use std::sync::atomic::AtomicU64;
use std::sync::Arc;
use tauri::{Manager, WindowEvent};

pub struct AppState {
    pub svc: Arc<Service>,
    /// Wakes the poller early ("refresh now").
    pub poke: tokio::sync::Notify,
    /// Set while the app is quitting from the tray, so closing the window really closes.
    pub quitting: std::sync::atomic::AtomicBool,
    /// Wakes the ticker strip's task: the main window was minimised, restored or hidden.
    pub strip: tokio::sync::Notify,
    /// The strip was closed with its ✕; it comes back the next time the window is minimised.
    pub strip_dismissed: std::sync::atomic::AtomicBool,
    /// What Window Dock is told: alerts not seen yet, chosen prices, and views.
    pub dock: Feed,
}

impl AppState {
    /// Gives Window Dock the chosen prices as they are now.
    pub fn show_prices(&self) {
        self.dock.show(self.svc.dock_numbers(chrono::Utc::now()));
    }

    /// Gives Window Dock the views turned on, as they are now.
    pub fn show_views(&self) {
        self.dock.show_views(self.svc.dock_views(chrono::Utc::now()));
    }
}

pub fn run() {
    let context = tauri::generate_context!();
    let version = context.package_info().version.to_string();
    let home = mm_service::paths::home();
    mm_service::upkeep::start_log(&home, &version);
    let svc = Arc::new(Service::open(&home).expect("could not open the data folder"));
    svc.first_run_setup().expect("could not set up the first watchlist");
    svc.recall_sources();
    svc.started(&version);
    let state = Arc::new(AppState {
        svc,
        poke: tokio::sync::Notify::new(),
        quitting: std::sync::atomic::AtomicBool::new(false),
        strip: tokio::sync::Notify::new(),
        strip_dismissed: std::sync::atomic::AtomicBool::new(false),
        dock: Feed::new(dock::default_path(), std::env::current_exe().map(|p| p.to_string_lossy().into_owned()).unwrap_or_default()),
    });

    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| windows::show_main(app)))
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_dialog::init())
        .manage(state.clone())
        .manage(ticker_menu::Showing::default())
        .on_menu_event(|app, event| ticker_menu::clicked(app, app.state::<Arc<AppState>>().inner(), event.id.as_ref()))
        .invoke_handler(tauri::generate_handler![
            commands::app_info,
            commands::watchlists,
            commands::create_watchlist,
            commands::rename_watchlist,
            commands::delete_watchlist,
            commands::add_items,
            commands::remove_item,
            commands::quotes,
            commands::chart,
            commands::chart_forecast,
            commands::weekly_forecast,
            commands::forecast_scores,
            commands::calendar_month,
            commands::economy,
            commands::economy_banks,
            commands::economy_brief,
            commands::economy_compare,
            commands::company,
            commands::forecast,
            commands::watch_info,
            commands::congress,
            commands::announcements,
            commands::share_announcements,
            commands::short_selling,
            commands::share_short,
            commands::rebalancing,
            commands::positions,
            commands::market_positions,
            commands::crowd,
            commands::highlights,
            commands::tick_highlights,
            commands::after,
            commands::regimes,
            commands::market_names,
            commands::market_view,
            commands::private_market,
            commands::sector_grid,
            commands::market_health,
            commands::health_board,
            commands::sector_rotation,
            commands::sector_race,
            commands::year_days,
            commands::world_map,
            commands::find_ideas,
            commands::why,
            commands::peers,
            commands::people,
            commands::expected_moves,
            commands::read_holdings,
            commands::save_holdings,
            commands::my_shares,
            commands::my_shares_events,
            commands::read_trades,
            commands::save_trades,
            commands::my_returns,
            commands::alerts_view,
            commands::add_alert,
            commands::change_alert,
            commands::clear_alert_log,
            commands::save_alert_prefs,
            commands::own_alert,
            commands::test_alert,
            commands::correlations,
            commands::mix,
            commands::vs_market,
            commands::reports,
            commands::add_report,
            commands::report,
            commands::report_page,
            commands::read_report,
            commands::ask_report,
            commands::delete_report,
            commands::open_report_file,
            commands::report_models,
            commands::deep,
            commands::deep_parts,
            commands::deep_reports,
            commands::deep_read,
            commands::deep_stop,
            commands::deep_list,
            commands::econ_history,
            commands::release_history,
            commands::chart_events,
            commands::news,
            commands::news_feed,
            commands::open_story,
            commands::open_web,
            commands::analysis,
            commands::scanner,
            commands::movers,
            commands::sparklines,
            commands::pins,
            commands::add_pin,
            commands::remove_pin,
            commands::order_pins,
            commands::settings,
            commands::set_setting,
            commands::refresh_now,
            commands::quit_app,
            commands::search,
            commands::clear_downloads,
            commands::upkeep,
            commands::light,
            commands::open_logs,
            commands::startup,
            commands::set_startup,
            commands::updates,
            commands::look_for_updates,
            commands::install_update,
            commands::backups,
            commands::keep_ui,
            commands::back_up_now,
            commands::restore_backup,
            commands::reload_windows,
            commands::redownload,
            commands::open_pinned,
            commands::close_pinned,
            commands::toggle_pinned,
            commands::pinned_on_top,
            commands::pause_alerts,
            commands::tape,
            commands::open_main,
            commands::hide_strip,
            commands::ticker_menu,
            commands::dock_show,
            commands::dock_switches,
            commands::dock_preview,
        ])
        .setup(move |app| {
            windows::build_tray(app.handle())?;
            // Opened by Windows at sign-in, it waits in the tray.
            if !std::env::args().any(|a| a == startup::TRAY) {
                windows::show_main(app.handle());
            }
            if state.svc.store().setting("pinned_open").ok().flatten().as_deref() == Some("1") {
                let handle = app.handle().clone();
                tauri::async_runtime::spawn(async move {
                    let _ = windows::open_pinned(&handle);
                });
            }
            // Those saved last time, until the first fresh ones come.
            state.show_prices();
            poller::start(app.handle().clone(), state.clone());
            // Only here: a second copy has handed over and gone by now, so it never touches the file.
            std::thread::spawn(move || state.dock.run());
            Ok(())
        })
        .on_window_event(|window, event| {
            if matches!(event, WindowEvent::Moved(_) | WindowEvent::Resized(_)) {
                static PINNED: AtomicU64 = AtomicU64::new(0);
                static STRIP: AtomicU64 = AtomicU64::new(0);
                match window.label() {
                    "pinned" => return windows::remember_place(window, "pinned_place", &PINNED),
                    // Placed by Window Dock: the only time the strip can be resized.
                    strip::LABEL if window.is_resizable().unwrap_or(false) => return windows::remember_place(window, "float_place", &STRIP),
                    _ => {}
                }
            }
            // Minimising and restoring both arrive as a change of size.
            if window.label() == "main" && matches!(event, WindowEvent::Resized(_) | WindowEvent::Focused(_)) {
                window.app_handle().state::<Arc<AppState>>().strip.notify_one();
            }
            // Brought to the front: its alerts have been seen.
            if window.label() == "main" && matches!(event, WindowEvent::Focused(true)) {
                window.app_handle().state::<Arc<AppState>>().dock.seen();
            }
            if let WindowEvent::CloseRequested { api, .. } = event {
                let app = window.app_handle();
                let st = app.state::<Arc<AppState>>();
                if st.quitting.load(std::sync::atomic::Ordering::SeqCst) {
                    return;
                }
                if window.label() == "main" {
                    let to_tray = st.svc.store().setting("close_to_tray").ok().flatten().as_deref() != Some("0");
                    if to_tray {
                        api.prevent_close();
                        let _ = window.hide();
                        st.strip.notify_one();
                    } else {
                        app.exit(0);
                    }
                } else if window.label() == strip::LABEL {
                    // Closed by the person (Alt+F4) or another program: the same as its ✕.
                    st.strip_dismissed.store(true, std::sync::atomic::Ordering::SeqCst);
                    st.strip.notify_one();
                } else if window.label() == "pinned" {
                    // Never block the window thread on the store: note it in the background.
                    let svc = st.svc.clone();
                    std::thread::spawn(move || {
                        let _ = svc.store().set_setting("pinned_open", "0");
                    });
                }
            }
        })
        .build(context)
        .expect("error while starting MarketMonitor")
        .run(|app, event| {
            if let tauri::RunEvent::Exit = event {
                strip::release();
                mm_service::upkeep::info("Closed");
                app.state::<Arc<AppState>>().dock.close();
            }
        });
}

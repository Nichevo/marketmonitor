//! The tray icon and its menu, and the pinned panel docked to the right edge of the screen.

use crate::AppState;
use std::sync::atomic::Ordering;
use std::sync::Arc;
use tauri::menu::{CheckMenuItem, Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager, PhysicalPosition, PhysicalSize, WebviewUrl, WebviewWindowBuilder};

/// The tray's "always on top" tick, kept so the screens can change it too.
pub struct OnTopItem(pub CheckMenuItem<tauri::Wry>);

pub fn show_main(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.show();
        let _ = w.unminimize();
        let _ = w.set_focus();
    }
}

fn on_top_setting(app: &AppHandle) -> bool {
    let st = app.state::<Arc<AppState>>();
    let v = st.svc.store().setting("pinned_on_top").ok().flatten();
    v.as_deref() != Some("0")
}

/// Opens the pinned panel (or brings it forward): a narrow window down the right side of the
/// main screen, always on top unless turned off.
pub fn open_pinned(app: &AppHandle) -> tauri::Result<()> {
    if let Some(w) = app.get_webview_window("pinned") {
        w.show()?;
        w.set_focus()?;
        return Ok(());
    }
    let on_top = on_top_setting(app);
    let w = WebviewWindowBuilder::new(app, "pinned", WebviewUrl::App("index.html#pinned".into()))
        .title("MarketMonitor · pinned")
        .inner_size(380.0, 900.0)
        .min_inner_size(300.0, 300.0)
        .always_on_top(on_top)
        .resizable(true)
        .build()?;
    // Dock to the right edge of the monitor the main window is on.
    if let Some(m) = w.current_monitor()?.or(app.primary_monitor()?) {
        let (pos, size, scale) = (m.position(), m.size(), m.scale_factor());
        let width = (380.0 * scale) as u32;
        let height = size.height.saturating_sub((48.0 * scale) as u32);
        w.set_size(PhysicalSize::new(width, height))?;
        w.set_position(PhysicalPosition::new(pos.x + size.width as i32 - width as i32, pos.y))?;
    }
    let st = app.state::<Arc<AppState>>();
    let _ = st.svc.store().set_setting("pinned_open", "1");
    Ok(())
}

pub fn set_pinned_on_top(app: &AppHandle, on: bool) {
    let st = app.state::<Arc<AppState>>();
    let _ = st.svc.store().set_setting("pinned_on_top", if on { "1" } else { "0" });
    if let Some(w) = app.get_webview_window("pinned") {
        let _ = w.set_always_on_top(on);
    }
    if let Some(item) = app.try_state::<OnTopItem>() {
        let _ = item.0.set_checked(on);
    }
    let _ = app.emit("settings-changed", ());
}

pub fn build_tray(app: &AppHandle) -> tauri::Result<()> {
    let open = MenuItem::with_id(app, "open", "Open MarketMonitor", true, None::<&str>)?;
    let pinned = MenuItem::with_id(app, "pinned", "Show pinned panel", true, None::<&str>)?;
    let ontop = CheckMenuItem::with_id(app, "ontop", "Pinned panel always on top", true, on_top_setting(app), None::<&str>)?;
    let refresh = MenuItem::with_id(app, "refresh", "Refresh prices now", true, None::<&str>)?;
    let pause = MenuItem::with_id(app, "pause", "Pause alerts for 1 hour", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "Quit", true, None::<&str>)?;
    let sep = PredefinedMenuItem::separator(app)?;
    let sep2 = PredefinedMenuItem::separator(app)?;
    let menu = Menu::with_items(app, &[&open, &pinned, &ontop, &sep, &refresh, &pause, &sep2, &quit])?;

    app.manage(OnTopItem(ontop.clone()));
    let mut tray = TrayIconBuilder::with_id("main").tooltip("MarketMonitor").menu(&menu).show_menu_on_left_click(false);
    if let Some(icon) = app.default_window_icon() {
        tray = tray.icon(icon.clone());
    }
    tray.on_menu_event(|app, event| {
        let st = app.state::<Arc<AppState>>();
        match event.id.as_ref() {
            "open" => show_main(app),
            "pinned" => {
                let _ = open_pinned(app);
            }
            "ontop" => {
                let on = !on_top_setting(app);
                set_pinned_on_top(app, on);
            }
            "refresh" => st.poke.notify_one(),
            "pause" => {
                st.alerts_paused_until.store(chrono::Utc::now().timestamp() + 3600, Ordering::SeqCst);
                let _ = app.emit("settings-changed", ());
            }
            "quit" => {
                st.quitting.store(true, Ordering::SeqCst);
                app.exit(0);
            }
            _ => {}
        }
    })
    .on_tray_icon_event(|tray, event| {
        if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = event {
            show_main(tray.app_handle());
        }
    })
    .build(app)?;
    Ok(())
}

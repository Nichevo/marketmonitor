//! The tray icon and its menu, and the pinned panel docked to the right edge of the screen.

use crate::AppState;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use tauri::menu::{CheckMenuItem, Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager, WebviewUrl, WebviewWindowBuilder};

/// The tray's "always on top" tick, kept so the screens can change it too.
pub struct OnTopItem(pub CheckMenuItem<tauri::Wry>);

pub fn show_main(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.show();
        let _ = w.unminimize();
        let _ = w.set_focus();
        let st = app.state::<Arc<AppState>>();
        st.strip.notify_one();
        // Said here too: Windows reports no change when it was in front already.
        st.dock.seen();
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
    // Where the person left it last time, if that is still on a screen. Otherwise dock to the
    // right edge of the main screen. Size and place it while building, in logical pixels,
    // rather than moving it afterwards.
    let (mut x, mut y, mut w, mut h) = (None, 0.0, 380.0, 900.0);
    if let Some((sx, sy, sw, sh)) = saved_place(app, "pinned_place", (200.0, 200.0)) {
        x = Some(sx);
        y = sy;
        w = sw;
        h = sh;
    } else if let Ok(Some(m)) = app.primary_monitor() {
        let scale = m.scale_factor();
        let pos = m.position().to_logical::<f64>(scale);
        let size = m.size().to_logical::<f64>(scale);
        x = Some(pos.x + size.width - 380.0);
        y = pos.y;
        h = (size.height - 48.0).max(300.0);
    }
    let mut b = WebviewWindowBuilder::new(app, "pinned", WebviewUrl::App("index.html#pinned".into()))
        .title("MarketMonitor · pinned")
        .inner_size(w, h)
        .min_inner_size(300.0, 300.0)
        .always_on_top(on_top)
        .resizable(true);
    if let Some(x) = x {
        b = b.position(x, y);
    }
    b.build()?;
    let svc = app.state::<Arc<AppState>>().svc.clone();
    let _ = svc.store().set_setting("pinned_open", "1");
    Ok(())
}

/// Saves where a window is and how big (logical pixels) under `key`, half a second after the last
/// move or resize, off the window thread. `seq` is that window's own counter.
pub fn remember_place(window: &tauri::Window, key: &'static str, seq: &'static AtomicU64) {
    let (Ok(pos), Ok(size), Ok(scale)) = (window.outer_position(), window.inner_size(), window.scale_factor()) else { return };
    if window.is_minimized().unwrap_or(false) || size.width == 0 {
        return;
    }
    let p = pos.to_logical::<f64>(scale);
    let s = size.to_logical::<f64>(scale);
    let value = format!("{:.0},{:.0},{:.0},{:.0}", p.x, p.y, s.width, s.height);
    let me = seq.fetch_add(1, Ordering::SeqCst) + 1;
    let svc = window.app_handle().state::<Arc<AppState>>().svc.clone();
    std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_millis(500));
        if seq.load(Ordering::SeqCst) == me {
            let _ = svc.store().set_setting(key, &value);
        }
    });
}

/// The saved place, when its top-left corner is still on one of the screens.
pub fn saved_place(app: &AppHandle, key: &str, least: (f64, f64)) -> Option<(f64, f64, f64, f64)> {
    let v = app.state::<Arc<AppState>>().svc.store().setting(key).ok().flatten()?;
    let n: Vec<f64> = v.split(',').filter_map(|x| x.trim().parse().ok()).collect();
    let [x, y, w, h] = n[..] else { return None };
    if w < least.0 || h < least.1 {
        return None;
    }
    let on_screen = app.available_monitors().ok()?.iter().any(|m| {
        let scale = m.scale_factor();
        let pos = m.position().to_logical::<f64>(scale);
        let size = m.size().to_logical::<f64>(scale);
        x + 40.0 >= pos.x && x + 40.0 < pos.x + size.width && y + 10.0 >= pos.y && y + 10.0 < pos.y + size.height
    });
    on_screen.then_some((x, y, w, h))
}

/// Opens the panel, or closes it when open. Returns whether it is open now.
pub fn toggle_pinned(app: &AppHandle) -> tauri::Result<bool> {
    if let Some(w) = app.get_webview_window("pinned") {
        w.close()?;
        return Ok(false);
    }
    open_pinned(app)?;
    Ok(true)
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
    let pinned = MenuItem::with_id(app, "pinned", "Show / hide pinned panel", true, None::<&str>)?;
    let ontop = CheckMenuItem::with_id(app, "ontop", "Pinned panel always on top", true, on_top_setting(app), None::<&str>)?;
    let refresh = MenuItem::with_id(app, "refresh", "Refresh prices now", true, None::<&str>)?;
    let pause = MenuItem::with_id(app, "pause:60", "Pause alerts for 1 hour", true, None::<&str>)?;
    let morning = MenuItem::with_id(app, "pause:morning", "Pause alerts until 8 am", true, None::<&str>)?;
    let resume = MenuItem::with_id(app, "pause:off", "Resume alerts", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "Quit", true, None::<&str>)?;
    let sep = PredefinedMenuItem::separator(app)?;
    let sep2 = PredefinedMenuItem::separator(app)?;
    let menu = Menu::with_items(app, &[&open, &pinned, &ontop, &sep, &refresh, &pause, &morning, &resume, &sep2, &quit])?;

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
                // Windows are made off the menu handler, or the app's main loop can stall.
                let app = app.clone();
                tauri::async_runtime::spawn(async move {
                    let _ = toggle_pinned(&app);
                });
            }
            "ontop" => {
                let on = !on_top_setting(app);
                set_pinned_on_top(app, on);
            }
            "refresh" => st.poke.notify_one(),
            "quit" => {
                st.quitting.store(true, Ordering::SeqCst);
                app.exit(0);
            }
            id => {
                if let Some(how) = id.strip_prefix("pause:") {
                    let _ = st.svc.pause_alerts(how);
                    let _ = app.emit("settings-changed", ());
                }
            }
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

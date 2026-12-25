//! The ticker's right-click menu, in the window and on the strip. A Windows menu rather than one
//! drawn in the page, because the strip is too thin to hold one. Also the pinned panel's menu for
//! one symbol.

use crate::{commands, strip, windows, AppState};
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex};
use tauri::menu::{CheckMenuItem, IsMenuItem, Menu, MenuItem, PredefinedMenuItem, Submenu};
use tauri::{AppHandle, Emitter, Manager, WebviewWindow, Wry};

/// The menu showing now. Its clicks are only heard while it is kept.
#[derive(Default)]
pub struct Showing(Mutex<Option<Menu<Wry>>>);

type Choices = &'static [(&'static str, &'static str)];

/// Settings with several choices: key, heading, then each value and its words.
const PICKS: &[(&str, &str, Choices)] = &[
    ("tape_size", "Size", &[("small", "Small"), ("medium", "Medium"), ("large", "Large"), ("huge", "Huge")]),
    ("tape_speed", "Speed", &[("very slow", "Very slow"), ("slow", "Slow"), ("medium", "Medium"), ("fast", "Fast")]),
    ("tape_indexes", "Share market indexes", &[("mostly", "Mostly ones whose market is open"), ("open", "Only while their market is open"), ("all", "All of them, open or not"), ("none", "None")]),
    ("float_tape", "Keep along the top of the screen", &[("minimised", "When the window is minimised"), ("tray", "When it is minimised or closed to the tray"), ("always", "Always, even with the window open"), ("off", "Never")]),
];

/// Settings that are on or off.
const SWITCHES: &[(&str, &str)] = &[
    ("tape_other", "Currencies, rates, commodities and crypto"),
    ("news_prices", "Prices beside company news"),
    ("news_tape", "News ticker in the MarketMonitor window"),
    ("float_news", "News as a second line at the top of the screen"),
    ("float_reserve", "Other windows start below it"),
    ("float_dock", "Let Window Dock place it"),
];

/// Settings that mean nothing while Window Dock places the ticker.
const NOT_DOCKED: &[&str] = &["float_tape", "float_reserve"];

/// What clicking an item does: "tick:key=value" sets a setting.
fn setting_of(id: &str) -> Option<(&str, &str)> {
    id.strip_prefix("tick:")?.split_once('=')
}

/// "dock:1=NVDA" puts a symbol on Window Dock, "dock:0=NVDA" takes it off.
fn dock_of(id: &str) -> Option<(bool, &str)> {
    let (on, symbol) = id.strip_prefix("dock:")?.split_once('=')?;
    Some((on == "1", symbol))
}

pub fn show(win: &WebviewWindow, st: &Arc<AppState>, showing: &Showing, symbol: Option<&str>) -> tauri::Result<()> {
    let app = win.app_handle();
    let menu = Menu::new(app)?;
    let line = || PredefinedMenuItem::separator(app);
    if let Some(s) = symbol.filter(|s| !s.is_empty()) {
        let on = st.svc.dock_chosen().iter().any(|x| x == s);
        // A single & in a menu marks the next letter for the keyboard.
        menu.append(&CheckMenuItem::with_id(app, format!("dock:{}={s}", if on { "0" } else { "1" }), format!("Show {} on Window Dock", s.replace('&', "&&")), true, on, None::<&str>)?)?;
        menu.append(&line()?)?;
    }
    if win.label() == "pinned" {
        menu.append(&MenuItem::with_id(app, "ticker:settings", "Prices on Window Dock…", true, None::<&str>)?)?;
        *showing.0.lock().unwrap_or_else(|e| e.into_inner()) = Some(menu.clone());
        return win.popup_menu(&menu);
    }
    let docked = commands::setting_now(st, "float_dock") == "1";
    let usable = |key: &str| !(docked && NOT_DOCKED.contains(&key));
    for (key, head, choices) in PICKS {
        let now = commands::setting_now(st, key);
        let items = choices.iter().map(|(v, words)| CheckMenuItem::with_id(app, format!("tick:{key}={v}"), words, true, now == *v, None::<&str>)).collect::<tauri::Result<Vec<_>>>()?;
        let refs: Vec<&dyn IsMenuItem<Wry>> = items.iter().map(|i| i as _).collect();
        menu.append(&Submenu::with_items(app, head, usable(key), &refs)?)?;
    }
    menu.append(&line()?)?;
    for (key, words) in SWITCHES {
        let on = commands::setting_now(st, key) != "0";
        menu.append(&CheckMenuItem::with_id(app, format!("tick:{key}={}", if on { "0" } else { "1" }), words, usable(key), on, None::<&str>)?)?;
    }
    menu.append(&line()?)?;
    if win.label() == strip::LABEL {
        menu.append(&MenuItem::with_id(app, "ticker:hide", "Hide until next minimised", true, None::<&str>)?)?;
    }
    menu.append(&MenuItem::with_id(app, "ticker:settings", "All ticker settings…", true, None::<&str>)?)?;
    *showing.0.lock().unwrap_or_else(|e| e.into_inner()) = Some(menu.clone());
    win.popup_menu(&menu)
}

pub fn clicked(app: &AppHandle, st: &Arc<AppState>, id: &str) {
    match id {
        "ticker:hide" => {
            st.strip_dismissed.store(true, Ordering::SeqCst);
            st.strip.notify_one();
        }
        "ticker:settings" => {
            windows::show_main(app);
            let _ = app.emit_to("main", "open-settings", ());
        }
        _ => {
            if let Some((on, symbol)) = dock_of(id).map(|(on, s)| (on, s.to_string())) {
                let (app, st) = (app.clone(), st.clone());
                tauri::async_runtime::spawn(async move {
                    let said = st.svc.dock_show(&symbol, on).unwrap_or_else(|e| e.to_string());
                    st.show_prices();
                    let _ = app.emit("settings-changed", ());
                    let _ = app.emit("status", said);
                });
                return;
            }
            let Some((key, value)) = setting_of(id).map(|(k, v)| (k.to_string(), v.to_string())) else { return };
            // Off the window thread, which must never wait for the store.
            let (app, st) = (app.clone(), st.clone());
            tauri::async_runtime::spawn(async move {
                if commands::change_setting(&app, &st, &key, &value).is_ok() {
                    let _ = app.emit_to("main", "ticker-menu", ());
                }
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_item_is_a_setting_that_saves() {
        let page = include_str!("../../src/terminal.ts");
        for (key, _, choices) in PICKS {
            let default = commands::default_setting(key).expect(key);
            assert!(choices.iter().any(|(v, _)| *v == default), "{key} has no {default}");
            for (v, _) in *choices {
                assert!(page.contains(&format!("\"{v}\"")), "{v} is not on the Settings page");
            }
        }
        for (key, _) in SWITCHES {
            assert!(matches!(commands::default_setting(key), Some("0" | "1")), "{key}");
        }
        assert_eq!(setting_of("tick:tape_speed=very slow"), Some(("tape_speed", "very slow")));
        assert_eq!(setting_of("quit"), None);
        assert_eq!(dock_of("dock:1=ZZZQ=X"), Some((true, "ZZZQ=X")));
        assert_eq!(dock_of("dock:0=^ZZZQ"), Some((false, "^ZZZQ")));
        assert_eq!(dock_of("tick:a=b"), None);
    }
}

//! The ticker strip: a thin window along the top of the screen while the main window is
//! minimised, or all the time if chosen. One background task opens, places and closes it, so quick minimising and
//! restoring can't race.
//!
//! With "Let Window Dock place it" on, the strip is instead an ordinary window that another
//! program moves, sizes and hides: this task only opens it, and never touches it again.

use crate::{windows, AppState};
use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::Duration;
use tauri::{AppHandle, Manager, Monitor, PhysicalPosition, PhysicalSize, WebviewUrl, WebviewWindow, WebviewWindowBuilder};

pub const LABEL: &str = "strip";
/// Window Dock finds the window by this title, so it must not change.
const TITLE: &str = "MarketMonitor · ticker";
/// The smallest it can be made while Window Dock places it, in screen pixels.
const DOCK_MIN: (u32, u32) = (400, 40);

/// A rectangle in screen pixels: left, top, width, height.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

/// Height of one ticker line by size (the same as TAPE_SIZE in app/src/tape.ts).
fn line_height(size: &str) -> f64 {
    match size {
        "small" => 24.0,
        "large" => 38.0,
        "huge" => 46.0,
        _ => 30.0,
    }
}

/// Along the top of `area`, stopping short of the pinned panel when that sits in a top corner.
fn beside(area: Rect, h: i32, panel: Option<Rect>) -> Rect {
    let full = Rect { h, ..area };
    let Some(p) = panel.filter(|p| p.y < area.y + h && p.y + p.h > area.y) else { return full };
    let (left, right, edge) = (area.x, area.x + area.w, 40);
    let cut = if p.x + p.w >= right - edge && p.x < right {
        Rect { w: p.x - left, ..full }
    } else if p.x <= left + edge && p.x + p.w > left {
        Rect { x: p.x + p.w, w: right - p.x - p.w, ..full }
    } else {
        full
    };
    if cut.w >= 400 { cut } else { full }
}

/// Where the main window is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Main {
    Open,
    Minimised,
    Tray,
}

fn main_window(app: &AppHandle) -> Main {
    match app.get_webview_window("main") {
        Some(w) if !w.is_visible().unwrap_or(true) => Main::Tray,
        Some(w) if w.is_minimized().unwrap_or(false) => Main::Minimised,
        _ => Main::Open,
    }
}

/// Whether the choice in Settings wants the strip with the main window there.
fn wanted(mode: &str, main: Main) -> bool {
    match mode {
        "off" => false,
        "always" => true,
        "tray" => main != Main::Open,
        _ => main == Main::Minimised,
    }
}

/// Whether a strip closed with its ✕ may come back: once it isn't wanted any more, when the main
/// window is next minimised, or when the choice in Settings changes.
fn forget_closing(was: Option<&(String, Main)>, mode: &str, main: Main) -> bool {
    !wanted(mode, main) || was.is_some_and(|(m, w)| m != mode || (*w == Main::Open && main != Main::Open))
}

fn bounds(w: &WebviewWindow) -> Option<Rect> {
    let (p, s) = (w.outer_position().ok()?, w.outer_size().ok()?);
    Some(Rect { x: p.x, y: p.y, w: s.width as i32, h: s.height as i32 })
}

/// The screen the main window is on (a minimised window still counts as on its own screen).
fn screen(app: &AppHandle) -> Option<Monitor> {
    let main = app.get_webview_window("main").and_then(|w| w.current_monitor().ok().flatten());
    main.or_else(|| app.primary_monitor().ok().flatten())
}

/// What the strip was last asked to be: the whole band and whether it is kept clear.
#[derive(PartialEq, Clone, Copy)]
struct Band {
    area: Rect,
    h: i32,
    reserve: bool,
}

pub async fn run(app: AppHandle, st: Arc<AppState>) {
    let mut band: Option<(Band, i32)> = None;
    let mut was: Option<(String, Main)> = None;
    let mut was_docked = false;
    loop {
        let set = |k: &str| st.svc.store().setting(k).ok().flatten();
        let docked = set("float_dock").as_deref() == Some("1");
        // Window Dock's ticker stays open wherever the main window is.
        let mode = if docked { "always".into() } else { set("float_tape").unwrap_or_else(|| "minimised".into()) };
        let main = main_window(&app);
        let up = wanted(&mode, main);
        if forget_closing(was.as_ref(), &mode, main) {
            st.strip_dismissed.store(false, Ordering::SeqCst);
        }
        was = Some((mode, main));
        if docked != was_docked {
            // The two kinds of window are built differently, so start again.
            close(&app, &mut band).await;
            st.strip_dismissed.store(false, Ordering::SeqCst);
            was_docked = docked;
        }
        if docked {
            if st.strip_dismissed.load(Ordering::SeqCst) {
                close(&app, &mut band).await;
            } else if app.get_webview_window(LABEL).is_none() {
                let _ = open_docked(&app, set("tape_size").as_deref().unwrap_or(""), set("float_news").as_deref() == Some("1"));
            }
            // Nothing to keep an eye on: wait to be told the main window or a setting changed.
            tokio::select! {
                _ = tokio::time::sleep(Duration::from_secs(60)) => {}
                _ = st.strip.notified() => {}
            }
            continue;
        }
        let mon = if up && !st.strip_dismissed.load(Ordering::SeqCst) { screen(&app) } else { None };
        // Out of the way of full-screen video, games and slide shows on the same screen.
        let mon = mon.filter(|m| !os::full_screen_on(Rect { x: m.position().x, y: m.position().y, w: m.size().width as i32, h: m.size().height as i32 }));
        if let Some(m) = mon {
            let reserve = set("float_reserve").as_deref() != Some("0");
            let lines = if set("float_news").as_deref() == Some("1") { 2.0 } else { 1.0 };
            let h = (line_height(set("tape_size").as_deref().unwrap_or("")) * lines * m.scale_factor()).round() as i32;
            let work = m.work_area();
            // Our own kept-clear band is taken out of the work area, so measure from the screen.
            let y = if reserve { m.position().y } else { work.position.y };
            let want = Band { area: Rect { x: work.position.x, y, w: work.size.width as i32, h: m.size().height as i32 }, h, reserve };
            let _ = place(&app, &mut band, want, m.scale_factor());
        } else if app.get_webview_window(LABEL).is_some() || band.is_some() {
            close(&app, &mut band).await;
        }
        // While it is wanted, look again each second (full screen, the pinned panel, another screen).
        let wait = Duration::from_secs(if up { 1 } else { 60 });
        tokio::select! {
            _ = tokio::time::sleep(wait) => {}
            _ = st.strip.notified() => {}
        }
    }
}

/// Closes the strip and gives back its space, and waits until it has gone.
async fn close(app: &AppHandle, band: &mut Option<(Band, i32)>) {
    release();
    *band = None;
    if let Some(w) = app.get_webview_window(LABEL) {
        let _ = w.destroy();
    }
    for _ in 0..40 {
        if app.get_webview_window(LABEL).is_none() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

/// Opens the ticker as an ordinary window without a title bar, where it was last left (or along
/// the top the first time). From then on only other programs and the person move it.
fn open_docked(app: &AppHandle, size: &str, news: bool) -> tauri::Result<()> {
    let (x, y, w, h) = windows::saved_place(app, "float_place", (100.0, 20.0)).unwrap_or_else(|| {
        let h = (line_height(size) * if news { 2.0 } else { 1.0 }).max(DOCK_MIN.1 as f64);
        let Some(m) = screen(app) else { return (0.0, 0.0, 1200.0, h) };
        let (s, a) = (m.scale_factor(), m.work_area());
        (a.position.x as f64 / s, a.position.y as f64 / s, a.size.width as f64 / s, h)
    });
    let win = WebviewWindowBuilder::new(app, LABEL, WebviewUrl::App("index.html#strip".into()))
        .title(TITLE)
        .decorations(false)
        .shadow(false)
        .resizable(true)
        .min_inner_size(100.0, 16.0)
        .always_on_top(false)
        .focused(false)
        .position(x, y)
        .inner_size(w, h)
        .build()?;
    win.set_min_size(Some(PhysicalSize::new(DOCK_MIN.0, DOCK_MIN.1)))
}

/// Opens the strip if it isn't there and puts it in its place.
fn place(app: &AppHandle, band: &mut Option<(Band, i32)>, want: Band, scale: f64) -> tauri::Result<()> {
    let panel = app.get_webview_window("pinned").filter(|w| w.is_visible().unwrap_or(false) && !w.is_minimized().unwrap_or(false)).and_then(|w| bounds(&w));
    let win = match app.get_webview_window(LABEL) {
        Some(w) => w,
        None => {
            release();
            *band = None;
            let r = beside(want.area, want.h, panel);
            // Never takes the keyboard from the window being worked in.
            WebviewWindowBuilder::new(app, LABEL, WebviewUrl::App("index.html#strip".into()))
                .title(TITLE)
                .decorations(false)
                .shadow(false)
                .resizable(false)
                // Without this Windows won't make a window thinner than a title bar.
                .min_inner_size(100.0, 16.0)
                .skip_taskbar(true)
                .always_on_top(true)
                .focused(false)
                .focusable(false)
                .position(r.x as f64 / scale, r.y as f64 / scale)
                .inner_size(r.w as f64 / scale, r.h as f64 / scale)
                .build()?
        }
    };
    let top = match *band {
        Some((b, top)) if b == want => top,
        _ => {
            release();
            let r = Rect { h: want.h, ..want.area };
            let top = if want.reserve { os::reserve(&win, r).unwrap_or(r.y) } else { r.y };
            *band = Some((want, top));
            top
        }
    };
    let r = beside(Rect { y: top, ..want.area }, want.h, panel);
    if bounds(&win) != Some(r) {
        win.set_size(PhysicalSize::new(r.w as u32, r.h as u32))?;
        win.set_position(PhysicalPosition::new(r.x, r.y))?;
    }
    Ok(())
}

/// Gives back the space kept clear at the top of the screen. Also called when quitting.
pub fn release() {
    os::release();
}

/// Windows keeps a band of the screen clear for a registered "app bar", the way it does for the
/// taskbar: maximised windows start below it.
#[cfg(windows)]
mod os {
    use super::Rect;
    use std::sync::atomic::{AtomicIsize, Ordering};
    use tauri::WebviewWindow;
    use windows_sys::Win32::Foundation::RECT;
    use windows_sys::Win32::UI::Shell::{SHAppBarMessage, ABE_TOP, ABM_NEW, ABM_QUERYPOS, ABM_REMOVE, ABM_SETPOS, APPBARDATA};
    use windows_sys::Win32::UI::WindowsAndMessaging::{GetClassNameW, GetForegroundWindow, GetWindowLongW, GetWindowRect, IsZoomed, GWL_STYLE, WM_APP, WS_CAPTION};

    /// The window holding the band; 0 when none.
    static BAR: AtomicIsize = AtomicIsize::new(0);

    fn data(hwnd: isize) -> APPBARDATA {
        // SAFETY: APPBARDATA is plain numbers and handles, for which all zeros is valid.
        let mut d: APPBARDATA = unsafe { std::mem::zeroed() };
        d.cbSize = std::mem::size_of::<APPBARDATA>() as u32;
        d.hWnd = hwnd as _;
        d
    }

    /// Keeps `r` clear and returns where its top ended up (below a taskbar at the top).
    pub fn reserve(win: &WebviewWindow, r: Rect) -> Option<i32> {
        let hwnd = win.hwnd().ok()?.0 as isize;
        let mut d = data(hwnd);
        // The window ignores what Windows sends back; the strip checks its place itself.
        d.uCallbackMessage = WM_APP + 0x2D1;
        // SAFETY: `d` is a filled-in APPBARDATA that outlives each call.
        unsafe {
            if SHAppBarMessage(ABM_NEW, &mut d) == 0 {
                return None;
            }
            BAR.store(hwnd, Ordering::SeqCst);
            d.uEdge = ABE_TOP;
            d.rc = RECT { left: r.x, top: r.y, right: r.x + r.w, bottom: r.y + r.h };
            SHAppBarMessage(ABM_QUERYPOS, &mut d);
            d.rc.bottom = d.rc.top + r.h;
            SHAppBarMessage(ABM_SETPOS, &mut d);
        }
        Some(d.rc.top)
    }

    pub fn release() {
        let hwnd = BAR.swap(0, Ordering::SeqCst);
        if hwnd != 0 {
            // SAFETY: as above; an unknown window is ignored.
            unsafe { SHAppBarMessage(ABM_REMOVE, &mut data(hwnd)) };
        }
    }

    /// Whether the window in use fills this whole screen (a maximised one does not count).
    pub fn full_screen_on(m: Rect) -> bool {
        // SAFETY: plain queries about a window handle; each copes with one that has just gone.
        unsafe {
            let w = GetForegroundWindow();
            let mut r = RECT { left: 0, top: 0, right: 0, bottom: 0 };
            if w.is_null() || GetWindowRect(w, &mut r) == 0 {
                return false;
            }
            if r.left > m.x || r.top > m.y || r.right < m.x + m.w || r.bottom < m.y + m.h {
                return false;
            }
            if IsZoomed(w) != 0 && GetWindowLongW(w, GWL_STYLE) as u32 & WS_CAPTION == WS_CAPTION {
                return false;
            }
            // The desktop and Windows' own task switcher fill the screen too.
            let mut name = [0u16; 64];
            let n = GetClassNameW(w, name.as_mut_ptr(), name.len() as i32).max(0) as usize;
            let class = String::from_utf16_lossy(&name[..n]);
            !["Progman", "WorkerW", "XamlExplorerHostIslandWindow", "MultitaskingViewFrame", "ForegroundStaging", "Windows.UI.Core.CoreWindow"].contains(&class.as_str())
        }
    }
}

#[cfg(not(windows))]
mod os {
    use super::Rect;

    pub fn reserve(_: &tauri::WebviewWindow, _: Rect) -> Option<i32> {
        None
    }
    pub fn release() {}
    pub fn full_screen_on(_: Rect) -> bool {
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCREEN: Rect = Rect { x: 0, y: 0, w: 1920, h: 1080 };

    #[test]
    fn leaves_room_for_the_pinned_panel() {
        let full = Rect { h: 30, ..SCREEN };
        assert_eq!(beside(SCREEN, 30, None), full);
        assert_eq!(beside(SCREEN, 30, Some(Rect { x: 1540, y: 0, w: 380, h: 900 })), Rect { w: 1540, ..full });
        assert_eq!(beside(SCREEN, 30, Some(Rect { x: 0, y: 0, w: 380, h: 900 })), Rect { x: 380, w: 1540, ..full });
        // Lower down, in the middle, on another screen, or leaving too little: across the top.
        for p in [Rect { x: 1540, y: 200, w: 380, h: 700 }, Rect { x: 800, y: 0, w: 380, h: 900 }, Rect { x: 1920, y: 0, w: 380, h: 900 }, Rect { x: 200, y: 0, w: 1720, h: 900 }] {
            assert_eq!(beside(SCREEN, 30, Some(p)), full);
        }
    }

    #[test]
    fn when_the_strip_shows() {
        let all = |mode| [Main::Open, Main::Minimised, Main::Tray].map(|m| wanted(mode, m));
        assert_eq!(all("off"), [false, false, false]);
        assert_eq!(all("minimised"), [false, true, false]);
        assert_eq!(all("tray"), [false, true, true]);
        assert_eq!(all("always"), [true, true, true]);
    }

    #[test]
    fn closing_it_lasts_until_the_next_minimise() {
        let was = |m: &str, w| Some((m.to_string(), w));
        let forget = |was: Option<(String, Main)>, mode, main| forget_closing(was.as_ref(), mode, main);
        assert!(!forget(was("always", Main::Open), "always", Main::Open));
        assert!(forget(was("always", Main::Open), "always", Main::Minimised));
        assert!(!forget(was("always", Main::Minimised), "always", Main::Open));
        assert!(forget(was("off", Main::Open), "always", Main::Open));
        assert!(!forget(was("minimised", Main::Minimised), "minimised", Main::Minimised));
        assert!(forget(was("minimised", Main::Minimised), "minimised", Main::Open));
    }

    #[test]
    fn window_dock_knows_the_title() {
        assert_eq!(TITLE, "MarketMonitor · ticker");
    }

    #[test]
    fn heights_match_the_screens() {
        let ts = include_str!("../../src/tape.ts");
        for size in ["small", "medium", "large", "huge"] {
            assert!(ts.contains(&format!("{size}: [{},", line_height(size))), "{size} differs from tape.ts");
        }
    }
}

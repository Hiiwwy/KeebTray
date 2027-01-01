use crate::desktop::Control;
use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicBool, Ordering};
use tauri::{AppHandle, Emitter, Manager, WindowEvent};
#[cfg(windows)]
use windows::Win32::Foundation::HWND;

#[derive(Default)]
pub struct Panel {
    pair: AtomicBool,
    home: AtomicBool,
    glass: AtomicBool,
    #[cfg(windows)]
    resize_id: std::sync::atomic::AtomicUsize,
}
#[derive(Clone, Copy, Deserialize, Serialize)]
pub enum View {
    Home,
    Pair,
    Settings,
    Firmware,
    Hide,
    SyncAppearance,
}

#[cfg(windows)]
type SubclassProc = unsafe extern "system" fn(HWND, u32, usize, isize, usize, usize) -> isize;

#[cfg(windows)]
#[link(name = "comctl32")]
extern "system" {
    fn SetWindowSubclass(hwnd: HWND, proc: SubclassProc, id: usize, data: usize) -> i32;
    fn RemoveWindowSubclass(hwnd: HWND, proc: SubclassProc, id: usize) -> i32;
    fn DefSubclassProc(hwnd: HWND, msg: u32, wp: usize, lp: isize) -> isize;
}

#[cfg(windows)]
#[link(name = "user32")]
extern "system" {
    fn SetWindowPos(
        hwnd: HWND,
        after: HWND,
        x: i32,
        y: i32,
        width: i32,
        height: i32,
        flags: u32,
    ) -> i32;
}

#[cfg(windows)]
unsafe extern "system" fn panel_frame(
    hwnd: HWND,
    msg: u32,
    wp: usize,
    lp: isize,
    id: usize,
    _data: usize,
) -> isize {
    const WM_STYLECHANGING: u32 = 0x007c;
    const GWL_STYLE: i32 = -16;
    const WS_SYSMENU: u32 = 0x0008_0000;
    const WM_NCCALCSIZE: u32 = 0x0083;
    const WM_NCDESTROY: u32 = 0x0082;
    // Tao otherwise insets both forms of WM_NCCALCSIZE for a shadowed
    // undecorated window. Leave the proposed rectangle intact in both cases.
    if msg == WM_NCCALCSIZE {
        return 0;
    }
    // Tao reapplies the caption style on show. Keep its DWM shadow but
    // prevent the system close glyph from painting over the WebView.
    if msg == WM_STYLECHANGING && wp as i32 == GWL_STYLE && lp != 0 {
        #[repr(C)]
        struct StyleChange {
            old: u32,
            new: u32,
        }
        // WM_STYLECHANGING supplies a writable STYLESTRUCT for this call.
        unsafe { (*(lp as *mut StyleChange)).new &= !WS_SYSMENU };
    }
    if msg == WM_NCDESTROY {
        unsafe { RemoveWindowSubclass(hwnd, panel_frame, id) };
    }
    unsafe { DefSubclassProc(hwnd, msg, wp, lp) }
}

#[cfg(windows)]
fn configure_frame(w: &tauri::WebviewWindow, hwnd: HWND, rounded: bool) {
    const SWP_FRAMECHANGED: u32 = 0x0020;
    const KEEP_BOUNDS_AND_FOCUS: u32 = 0x0001 | 0x0002 | 0x0004 | 0x0010;
    // An identical (callback, id) updates the existing subclass on re-show.
    // Without it, keep Tao's shadow insets disabled.
    let installed = rounded && unsafe { SetWindowSubclass(hwnd, panel_frame, 1, 0) != 0 };
    let _ = w.set_shadow(installed);
    unsafe {
        SetWindowPos(
            hwnd,
            HWND::default(),
            0,
            0,
            0,
            0,
            KEEP_BOUNDS_AND_FOCUS | SWP_FRAMECHANGED,
        );
    }
}

#[cfg(windows)]
fn appearance(w: &tauri::WebviewWindow, theme: tauri::Theme) {
    use tauri::window::Color;
    use windows::core::HRESULT;

    #[repr(C)]
    #[derive(Default)]
    struct Margins {
        left: i32,
        right: i32,
        top: i32,
        bottom: i32,
    }

    #[link(name = "dwmapi")]
    extern "system" {
        fn DwmSetWindowAttribute(
            hwnd: HWND,
            attribute: u32,
            value: *const std::ffi::c_void,
            size: u32,
        ) -> HRESULT;
        fn DwmExtendFrameIntoClientArea(hwnd: HWND, margins: *const Margins) -> HRESULT;
    }
    const DWMWA_USE_IMMERSIVE_DARK_MODE: u32 = 20;
    const DWMWA_WINDOW_CORNER_PREFERENCE: u32 = 33;
    const DWMWCP_ROUND: i32 = 2;
    const DWMWA_BORDER_COLOR: u32 = 34;
    const DWMWA_COLOR_NONE: i32 = 0xFFFFFFFEu32 as i32;
    const DWMWA_SYSTEMBACKDROP_TYPE: u32 = 38;
    const DWMSBT_TRANSIENTWINDOW: i32 = 3;
    const DWMSBT_MAINWINDOW: i32 = 2;
    const DWMSBT_NONE: i32 = 1;

    let dark = theme == tauri::Theme::Dark;
    let glass = w.hwnd().is_ok_and(|handle| {
        let hwnd = HWND(handle.0);
        // All attributes below use a 32-bit integer copied during the call.
        let set = |attribute, value: i32| unsafe {
            DwmSetWindowAttribute(
                hwnd,
                attribute,
                std::ptr::from_ref(&value).cast(),
                std::mem::size_of_val(&value) as u32,
            )
            .is_ok()
        };
        set(DWMWA_USE_IMMERSIVE_DARK_MODE, i32::from(dark));
        let rounded = set(DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND);
        configure_frame(w, hwnd, rounded);
        let margins = Margins {
            left: -1,
            right: -1,
            top: -1,
            bottom: -1,
        };
        // DWM reads the stack-allocated margins synchronously. Do not leave
        // an extended glass frame behind if neither material is available.
        let extended = unsafe { DwmExtendFrameIntoClientArea(hwnd, &margins) }.is_ok();
        let available = extended
            && (set(DWMWA_SYSTEMBACKDROP_TYPE, DWMSBT_TRANSIENTWINDOW)
                || set(DWMWA_SYSTEMBACKDROP_TYPE, DWMSBT_MAINWINDOW));
        if available && w.set_background_color(Some(Color(0, 0, 0, 0))).is_ok() {
            set(DWMWA_BORDER_COLOR, DWMWA_COLOR_NONE);
            return true;
        }
        set(DWMWA_SYSTEMBACKDROP_TYPE, DWMSBT_NONE);
        unsafe {
            let _ = DwmExtendFrameIntoClientArea(hwnd, &Margins::default());
        }
        false
    });
    if !glass {
        let bg = if dark {
            Color(28, 30, 36, 255)
        } else {
            Color(244, 246, 249, 255)
        };
        let _ = w.set_background_color(Some(bg));
    }
    w.state::<Panel>().glass.store(glass, Ordering::Release);
    let _ = w.emit("glass", glass);
}

#[cfg(windows)]
fn resize(w: &tauri::WebviewWindow, x: i32, y: i32, width: i32, height: i32) {
    // Move and resize in one operation so the edge facing the taskbar stays fixed.
    if let Ok(handle) = w.hwnd() {
        const NO_ZORDER_OR_ACTIVATION: u32 = 0x0004 | 0x0010;
        unsafe {
            SetWindowPos(
                HWND(handle.0),
                HWND::default(),
                x,
                y,
                width,
                height,
                NO_ZORDER_OR_ACTIVATION,
            );
        }
    }
}
pub fn sync_home(app: &AppHandle) {
    let handle = app.clone();
    let _ = app.run_on_main_thread(move || {
        if handle.state::<Panel>().home.load(Ordering::Acquire)
            && handle
                .get_webview_window("main")
                .is_some_and(|w| w.is_visible().unwrap_or(false))
        {
            layout(&handle, View::Home)
        }
    });
}
fn layout(app: &AppHandle, view: View) {
    let Some(w) = app.get_webview_window("main") else {
        return;
    };
    #[cfg(windows)]
    if !w.is_visible().unwrap_or(false) {
        appearance(&w, w.theme().unwrap_or(tauri::Theme::Light));
    }
    let anchor = app
        .tray_by_id("keebtray")
        .and_then(|i| i.rect().ok().flatten())
        .map(|r| {
            r.position
                .to_physical::<i32>(w.scale_factor().unwrap_or(1.))
        });
    let monitor = anchor
        .and_then(|p| w.monitor_from_point(p.x as f64, p.y as f64).ok().flatten())
        .or_else(|| w.primary_monitor().ok().flatten());
    let Some(m) = monitor else { return };
    let area = m.work_area();
    let scale = m.scale_factor();
    let (width, height) = match view {
        View::Pair => (316., 268.),
        View::Settings | View::Firmware => (316., 344.),
        View::Home => (316., app.state::<Control>().home_height()),
        View::Hide | View::SyncAppearance => return,
    };
    let pad = (12. * scale).round() as i32;
    let width = ((width * scale).round() as i32).min((area.size.width as i32 - 2 * pad).max(1));
    let height = ((height * scale).round() as i32).min((area.size.height as i32 - 2 * pad).max(1));
    let right = area.position.x + area.size.width as i32;
    let bottom = area.position.y + area.size.height as i32;
    let x = anchor
        .map_or(right - width - pad, |p| p.x - width / 2)
        .clamp(area.position.x + pad, right - width - pad);
    let y = if anchor.is_some_and(|p| p.y < area.position.y + area.size.height as i32 / 2) {
        area.position.y + pad
    } else {
        bottom - height - pad
    };
    #[cfg(windows)]
    {
        let revision = w.state::<Panel>().resize_id.fetch_add(1, Ordering::AcqRel) + 1;
        // The full window is client area. Use the target rect directly.
        let (Ok(outer), Ok(origin)) = (w.outer_size(), w.outer_position()) else {
            return;
        };
        let at_top = y == area.position.y + pad;
        let current = Some(outer).filter(|s| s.width == width as u32);
        if let Some(size) =
            current.filter(|s| s.height != height as u32 && w.is_visible().unwrap_or(false))
        {
            let start = size.height as i32;
            let x = origin.x;
            std::thread::spawn(move || {
                // A newer view selection cancels pending frames, including queued ones.
                for frame in 1..=8 {
                    if w.state::<Panel>().resize_id.load(Ordering::Acquire) != revision {
                        break;
                    }
                    let t = 1. - (1. - frame as f64 / 8.).powi(3);
                    let h = start + ((height - start) as f64 * t).round() as i32;
                    let top = if at_top { y } else { y + height - h };
                    let window = w.clone();
                    if w.run_on_main_thread(move || {
                        if window.state::<Panel>().resize_id.load(Ordering::Acquire) == revision {
                            resize(&window, x, top, width, h);
                        }
                    })
                    .is_err()
                    {
                        break;
                    }
                    std::thread::sleep(std::time::Duration::from_millis(15));
                }
            });
        } else {
            resize(&w, x, y, width, height);
        }
    }
    #[cfg(not(windows))]
    {
        let _ = w.set_position(tauri::PhysicalPosition::new(x, y));
        let _ = w.set_size(tauri::PhysicalSize::new(width as u32, height as u32));
    }
}
#[tauri::command]
pub fn panel(app: AppHandle, view: View) {
    let Some(w) = app.get_webview_window("main") else {
        return;
    };
    // The first show can predate ESM event registration.
    if matches!(view, View::SyncAppearance) {
        let _ = w.emit("glass", app.state::<Panel>().glass.load(Ordering::Acquire));
        return;
    }
    if app.state::<Control>().flashing()
        || (app.state::<Control>().busy() && !matches!(view, View::Pair))
    {
        return;
    }
    if matches!(view, View::Hide) {
        if w.hide().is_ok() {
            app.state::<Control>().panel(false, false);
        }
        return;
    }
    app.state::<Panel>()
        .pair
        .store(matches!(view, View::Pair), Ordering::Release);
    app.state::<Panel>()
        .home
        .store(matches!(view, View::Home), Ordering::Release);
    layout(&app, view);
    let _ = w.emit("view", view);
    let opened = !w.is_visible().unwrap_or(true);
    if w.show().is_ok() {
        app.state::<Control>()
            .panel(matches!(view, View::Home), opened);
        let _ = w.set_focus();
    }
}
pub fn show(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        if app.state::<Panel>().pair.load(Ordering::Acquire) {
            panel(app.clone(), View::Pair)
        } else if !w.is_visible().unwrap_or(false) {
            panel(app.clone(), View::Home)
        } else {
            let _ = w.set_focus();
        }
    }
}
pub fn toggle(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        if w.is_visible().unwrap_or(false) {
            panel(app.clone(), View::Hide)
        } else if app.state::<Panel>().pair.load(Ordering::Acquire) {
            panel(app.clone(), View::Pair)
        } else {
            panel(app.clone(), View::Home)
        }
    }
}
pub fn event(w: &tauri::Window, event: &WindowEvent) {
    match event {
        #[cfg(windows)]
        WindowEvent::ThemeChanged(theme) => {
            if let Some(webview) = w.get_webview_window("main") {
                appearance(&webview, *theme);
            }
        }
        WindowEvent::CloseRequested { api, .. } => {
            api.prevent_close();
            if !w.state::<Control>().busy() && w.hide().is_ok() {
                w.state::<Control>().panel(false, false);
            }
        }
        WindowEvent::Focused(false) => {
            let window = w.clone();
            std::thread::spawn(move || {
                // Let a tray click finish before processing focus loss.
                std::thread::sleep(std::time::Duration::from_millis(180));
                if !window.state::<Panel>().pair.load(Ordering::Acquire)
                    && !window.state::<Control>().busy()
                    && !window.is_focused().unwrap_or(true)
                    && window.hide().is_ok()
                {
                    window.state::<Control>().panel(false, false);
                }
            });
        }
        _ => {}
    }
}

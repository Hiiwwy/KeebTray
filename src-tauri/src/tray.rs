use crate::{
    desktop::{Action, Control},
    i18n::{summary, Locale},
    state::*,
    window::{self, View},
};
use tauri::{
    image::Image,
    menu::{CheckMenuItem, Menu, MenuItem, PredefinedMenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    AppHandle, Manager, Wry,
};
struct Items {
    gauge: std::sync::Mutex<Gauge>,
    summary: MenuItem<Wry>,
    toggle: MenuItem<Wry>,
    vial: MenuItem<Wry>,
    pair: MenuItem<Wry>,
    firmware: MenuItem<Wry>,
    start: CheckMenuItem<Wry>,
    exit: MenuItem<Wry>,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Gauge {
    Offline,
    Unknown,
    Paused,
    Level(u8, Tint),
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Tint {
    Normal,
    Low,
    Critical,
    Charging,
}
impl Gauge {
    fn from_snapshot(s: &Snapshot) -> Self {
        if s.mode == Mode::VialPaused {
            return Self::Paused;
        }
        let Some(device) = &s.primary else {
            return Self::Offline;
        };
        let Some(p) = device.battery else {
            return Self::Unknown;
        };
        let tint = if device.charging == Some(true) {
            Tint::Charging
        } else if p <= s.config.critical {
            Tint::Critical
        } else if p <= s.config.low {
            Tint::Low
        } else {
            Tint::Normal
        };
        Self::Level(p.min(100), tint)
    }

    fn render(self, size: u32, light: bool) -> Image<'static> {
        let size = size.clamp(16, 64);
        let n = size as f32;
        let fg = if light { [24, 24, 27] } else { [255; 3] };
        let amber = if light { [217, 119, 6] } else { [251, 191, 36] };
        let color = match self {
            Self::Paused | Self::Level(_, Tint::Low) => amber,
            Self::Level(_, Tint::Critical) => {
                if light {
                    [220, 38, 38]
                } else {
                    [248, 113, 113]
                }
            }
            Self::Level(_, Tint::Normal | Tint::Charging) => {
                if light {
                    [22, 163, 74]
                } else {
                    [52, 211, 153]
                }
            }
            _ => fg,
        };
        let alpha = match self {
            Self::Offline => 140,
            Self::Paused => 220,
            _ => 255,
        };

        // Align the outline and the inner gap to the physical pixel grid.
        let w = (n * 0.84).round();
        let h = (n * 0.52).round();
        let tip = (n / 12.).round();
        let x = ((n - w - tip) * 0.5).round();
        let y = ((n - h) * 0.5).round();
        let inset = (n / 8.).round();
        // Even at fractional DPI, reserve at least half a pixel of clear space.
        let stroke = (n / 12.).round().clamp(1.5, inset - 0.5);
        let r = (n / 8.).round();
        let shell = RoundRect::new(x, y, w, h, r);
        let hole = RoundRect::new(
            x + stroke,
            y + stroke,
            w - 2. * stroke,
            h - 2. * stroke,
            (r - stroke).max(0.75),
        );
        let tip_h = 2. * (n / 12.).round();
        let pole = RoundRect::new(
            x + w - tip * 0.5,
            y + (h - tip_h) * 0.5,
            tip * 1.5,
            tip_h,
            tip * 0.5,
        );
        let (cx, cy) = (x + w * 0.5, y + h * 0.5);
        let (iw, ih) = (w - 2. * inset, h - 2. * inset);
        let mut marks = [None, None];
        match self {
            Self::Level(p, _) if p > 0 => {
                let width = (iw * p as f32 / 100.).max((n / 16.).floor());
                marks[0] = Some(RoundRect::new(x + inset, y + inset, width, ih, n / 24.));
            }
            Self::Unknown => {
                let width = (iw * 0.42).round();
                marks[0] = Some(RoundRect::new(
                    (cx - width / 2.).round(),
                    (cy - tip / 2.).round(),
                    width,
                    tip,
                    tip / 2.,
                ));
            }
            Self::Paused => {
                let left = (cx - 1.5 * tip).round();
                for (index, mark) in marks.iter_mut().enumerate() {
                    *mark = Some(RoundRect::new(
                        left + index as f32 * 2. * tip,
                        y + inset,
                        tip,
                        ih,
                        tip * 0.4,
                    ));
                }
            }
            _ => {}
        }

        // 4x4 subpixel coverage. The frame and the marks never overlap.
        let mut pixels = vec![0u8; (size * size * 4) as usize];
        for (i, pixel) in pixels.chunks_exact_mut(4).enumerate() {
            let px = (i % size as usize) as f32;
            let py = (i / size as usize) as f32;
            let (mut frame, mut fill) = (0u16, 0u16);
            for sy in 0..4 {
                for sx in 0..4 {
                    let u = px + (sx as f32 + 0.5) * 0.25;
                    let v = py + (sy as f32 + 0.5) * 0.25;
                    if (shell.inside(u, v) && !hole.inside(u, v)) || pole.inside(u, v) {
                        frame += 1;
                    } else if marks.iter().flatten().any(|m| m.inside(u, v)) {
                        fill += 1;
                    }
                }
            }
            if frame + fill > 0 {
                pixel[..3].copy_from_slice(if fill > 0 { &color } else { &fg });
                pixel[3] = ((frame * alpha + fill * 255 + 8) / 16) as u8;
            }
        }
        Image::new_owned(pixels, size, size)
    }
}

struct RoundRect {
    cx: f32,
    cy: f32,
    half_w: f32,
    half_h: f32,
    radius: f32,
}
impl RoundRect {
    fn new(x: f32, y: f32, w: f32, h: f32, r: f32) -> Self {
        let radius = r.min(w * 0.5).min(h * 0.5);
        Self {
            cx: x + w * 0.5,
            cy: y + h * 0.5,
            half_w: w * 0.5 - radius,
            half_h: h * 0.5 - radius,
            radius,
        }
    }
    // Rounded-box SDF <= 0, using squared distance to skip the square root.
    fn inside(&self, x: f32, y: f32) -> bool {
        let dx = ((x - self.cx).abs() - self.half_w).max(0.);
        let dy = ((y - self.cy).abs() - self.half_h).max(0.);
        dx * dx + dy * dy <= self.radius * self.radius
    }
}

#[cfg(windows)]
mod taskbar {
    use super::*;
    use winreg::{enums::HKEY_CURRENT_USER, RegKey};

    const THEMES: &str = r"Software\Microsoft\Windows\CurrentVersion\Themes";
    const SM_CXSMICON: i32 = 49;
    #[link(name = "user32")]
    extern "system" {
        fn GetSystemMetrics(index: i32) -> i32;
    }
    #[link(name = "advapi32")]
    extern "system" {
        fn RegNotifyChangeKeyValue(
            key: *mut std::ffi::c_void,
            subtree: i32,
            filter: u32,
            event: *mut std::ffi::c_void,
            async_mode: i32,
        ) -> i32;
    }

    pub fn icon(gauge: Gauge) -> Image<'static> {
        let light = RegKey::predef(HKEY_CURRENT_USER)
            .open_subkey(THEMES)
            .and_then(|key| key.open_subkey("Personalize"))
            .and_then(|key| key.get_value::<u32, _>("SystemUsesLightTheme"))
            .unwrap_or(0)
            == 1;
        // SAFETY: SM_CXSMICON takes no pointers and returns physical pixels.
        let size = unsafe { GetSystemMetrics(SM_CXSMICON) }.clamp(16, 64);
        gauge.render(size as u32, light)
    }

    pub fn watch(app: &tauri::App) {
        if let Some(window) = app.get_webview_window("main") {
            let handle = app.handle().clone();
            window.on_window_event(move |event| {
                if matches!(
                    event,
                    tauri::WindowEvent::ThemeChanged(_)
                        | tauri::WindowEvent::ScaleFactorChanged { .. }
                ) {
                    repaint(&handle);
                }
            });
        }
        // The taskbar can switch independently of the app theme. Sleep in the
        // registry notification API even if monitoring is paused or unchanged.
        let handle = app.handle().clone();
        let _ = std::thread::Builder::new()
            .name("tray-theme".into())
            .spawn(move || {
                let Ok(key) = RegKey::predef(HKEY_CURRENT_USER).open_subkey(THEMES) else {
                    return;
                };
                const REG_NOTIFY_CHANGE_LAST_SET: u32 = 4;
                loop {
                    // SAFETY: key lives throughout this synchronous wait. No event handle is used.
                    let status = unsafe {
                        RegNotifyChangeKeyValue(
                            key.raw_handle().cast(),
                            1,
                            REG_NOTIFY_CHANGE_LAST_SET,
                            std::ptr::null_mut(),
                            0,
                        )
                    };
                    if status != 0 {
                        break;
                    }
                    repaint(&handle);
                }
            });
    }
}

#[cfg(not(windows))]
mod taskbar {
    use super::*;
    pub fn icon(gauge: Gauge) -> Image<'static> {
        gauge.render(32, true)
    }
    pub fn watch(_: &tauri::App) {}
}

// Read the latest gauge on the UI thread, so a theme event queued while
// the battery is changing cannot restore an older reading.
fn repaint(app: &AppHandle) {
    let handle = app.clone();
    let _ = app.run_on_main_thread(move || {
        if let Some(tray) = handle.tray_by_id("keebtray") {
            let gauge = *handle.state::<Items>().gauge.lock().unwrap();
            let _ = tray.set_icon(Some(taskbar::icon(gauge)));
        }
    });
}

pub fn install(app: &tauri::App, l: Locale) -> tauri::Result<()> {
    let item = |id: &str, label: &str| MenuItem::with_id(app, id, label, true, None::<&str>);
    let summary = MenuItem::with_id(
        app,
        "status",
        l.pick("正在检测设备…", "Detecting devices…"),
        false,
        None::<&str>,
    )?;
    let toggle = item("toggle", l.pick("打开 / 隐藏面板", "Show / Hide Panel"))?;
    let vial = item("vial", l.pick("前往 Vial 改键", "Open Vial"))?;
    let pair = item("pair", l.pick("2.4G 接收器配对", "Pair 2.4G Receiver"))?;
    let firmware = item("firmware", l.pick("固件烧录", "Flash Firmware"))?;
    let start = CheckMenuItem::with_id(
        app,
        "start",
        l.pick("开机自启", "Launch at Startup"),
        true,
        false,
        None::<&str>,
    )?;
    let exit = item("exit", l.pick("退出程序", "Quit"))?;
    let line = PredefinedMenuItem::separator(app)?;
    let menu = Menu::with_items(
        app,
        &[
            &summary, &line, &toggle, &vial, &pair, &firmware, &start, &exit,
        ],
    )?;
    app.manage(Items {
        gauge: std::sync::Mutex::new(Gauge::Offline),
        summary,
        toggle,
        vial,
        pair,
        firmware,
        start,
        exit,
    });
    TrayIconBuilder::with_id("keebtray")
        .menu(&menu)
        .icon(taskbar::icon(Gauge::Offline))
        .show_menu_on_left_click(false)
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                window::toggle(tray.app_handle())
            }
        })
        .on_menu_event(|app, event| {
            let control = app.state::<Control>();
            if control.flashing() {
                return;
            }
            match event.id.as_ref() {
                "firmware" if !control.busy() && !control.paused() => {
                    window::panel(app.clone(), View::Firmware)
                }
                "toggle" => window::toggle(app),
                "pair" => window::panel(app.clone(), View::Pair),
                "start" => control.send(Action::ToggleStart),
                "vial" => control.send(if control.paused() {
                    Action::Resume
                } else {
                    Action::Pause
                }),
                "exit" if !control.busy() => app.exit(0),
                _ => {}
            }
        })
        .build(app)?;
    taskbar::watch(app);
    Ok(())
}
pub fn update(app: &AppHandle, s: &Snapshot) {
    let items = app.state::<Items>();
    let text = summary(s);
    let l = s.locale;
    let _ = items
        .toggle
        .set_text(l.pick("打开 / 隐藏面板", "Show / Hide Panel"));
    let _ = items
        .pair
        .set_text(l.pick("2.4G 接收器配对", "Pair 2.4G Receiver"));
    let _ = items
        .start
        .set_text(l.pick("开机自启", "Launch at Startup"));
    let _ = items.exit.set_text(l.pick("退出程序", "Quit"));

    if let Some(t) = app.tray_by_id("keebtray") {
        *items.gauge.lock().unwrap() = Gauge::from_snapshot(s);
        repaint(app);
        let _ = t.set_tooltip(Some(&text));
    }
    let _ = items.summary.set_text(text.replace('&', "&&"));
    let _ = items.vial.set_text(if s.mode == Mode::VialPaused {
        l.pick("恢复监控", "Resume Monitoring")
    } else {
        l.pick("前往 Vial 改键", "Open Vial")
    });
    let free = !matches!(s.mode, Mode::Flashing | Mode::Pairing);
    let _ = items
        .firmware
        .set_text(l.pick("固件烧录", "Flash Firmware"));
    let _ = items.firmware.set_enabled(s.mode.polls());
    let _ = items.toggle.set_enabled(s.mode != Mode::Flashing);
    let _ = items.start.set_enabled(s.mode != Mode::Flashing);
    let _ = items.vial.set_enabled(free);
    let _ = items.exit.set_enabled(free);
    let _ = items.pair.set_enabled(s.mode.polls());
    let _ = items.start.set_checked(s.config.autostart);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tray_pixel_grid_and_contrast() {
        for (input, size) in [(0, 16), (16, 16), (19, 19), (24, 24), (32, 32), (96, 64)] {
            for (light, fg) in [(false, [255, 255, 255]), (true, [24, 24, 27])] {
                let frame = Gauge::Offline.render(input, light);
                assert_eq!((frame.width(), frame.height()), (size, size));
                let pixels = frame.rgba();
                let center = ((size / 2) * size + size / 2) as usize * 4;
                assert_eq!(pixels[center + 3], 0);
                assert!(pixels.chunks_exact(4).any(|p| p[..3] == fg && p[3] == 140));
                let unknown = Gauge::Unknown.render(input, light);
                assert_eq!(unknown.rgba()[center + 3], 255);
                let coverage = |pct| {
                    Gauge::Level(pct, Tint::Normal)
                        .render(input, light)
                        .rgba()
                        .chunks_exact(4)
                        .map(|p| p[3] as u32)
                        .sum::<u32>()
                };
                let levels = [0, 1, 50, 100].map(coverage);
                assert!(levels.windows(2).all(|pair| pair[0] < pair[1]));
                let full = Gauge::Level(100, Tint::Normal).render(input, light);
                let row = &full.rgba()[center..center + size as usize / 2 * 4];
                // The right gap must separate two opaque areas of ink.
                let mut alphas = row.chunks_exact(4).map(|px| px[3]);
                assert!(alphas.any(|a| a < 255) && alphas.any(|a| a == 255));
            }
        }
    }

    #[test]
    fn tray_thresholds_charge_and_pause() {
        let mut s = Snapshot::default();
        assert_eq!(Gauge::from_snapshot(&s), Gauge::Offline);
        s.primary = Some(DeviceItem::default());
        assert_eq!(Gauge::from_snapshot(&s), Gauge::Unknown);
        for (p, charging, paused, dark, light) in [
            (21, false, false, [52, 211, 153], [22, 163, 74]),
            (20, false, false, [251, 191, 36], [217, 119, 6]),
            (10, false, false, [248, 113, 113], [220, 38, 38]),
            (10, true, false, [52, 211, 153], [22, 163, 74]),
            (10, true, true, [251, 191, 36], [217, 119, 6]),
        ] {
            s.mode = if paused {
                Mode::VialPaused
            } else {
                Mode::Monitoring
            };
            let device = s.primary.as_mut().unwrap();
            device.battery = Some(p);
            device.charging = Some(charging);
            for (is_light, rgb) in [(false, dark), (true, light)] {
                let image = Gauge::from_snapshot(&s).render(24, is_light);
                let at = |x: usize| &image.rgba()[(12 * 24 + x) * 4..(12 * 24 + x + 1) * 4];
                let shell = if is_light { [24, 24, 27] } else { [255; 3] };
                assert_eq!(at(1)[..3], shell);
                assert_eq!(at(if paused { 9 } else { 4 })[..3], rgb);
                if paused {
                    assert_eq!(at(11)[3], 0);
                    assert_eq!(at(13)[..3], rgb);
                }
            }
        }
    }
}

#![cfg_attr(all(not(debug_assertions), windows), windows_subsystem = "windows")]
#[cfg(any(windows, target_os = "macos"))]
use keebtray::{ble_policy, config, i18n, polling, protocol, state, vfw};
#[cfg(any(windows, target_os = "macos"))]
mod desktop;
#[cfg(any(windows, target_os = "macos"))]
mod transport;
#[cfg(any(windows, target_os = "macos"))]
mod tray;
#[cfg(any(windows, target_os = "macos"))]
mod vial;
#[cfg(any(windows, target_os = "macos"))]
mod window;
#[cfg(any(windows, target_os = "macos"))]
fn main() {
    desktop::run()
}
#[cfg(not(any(windows, target_os = "macos")))]
fn main() {
    eprintln!(
        "{}",
        keebtray::i18n::Locale::default().pick(
            "此平台仅支持核心逻辑测试。",
            "Only core tests are supported on this platform."
        )
    )
}

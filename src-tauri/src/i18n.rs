use crate::state::{Link, Mode, Snapshot};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Default, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Language {
    #[default]
    Auto,
    Zh,
    En,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Locale {
    Zh,
    En,
}

impl Language {
    pub fn resolve(self) -> Locale {
        match self {
            Self::Auto => system_locale(),
            Self::Zh => Locale::Zh,
            Self::En => Locale::En,
        }
    }
}
impl Default for Locale {
    fn default() -> Self {
        Language::Auto.resolve()
    }
}
#[cfg(any(windows, test))]
fn from_lang_id(id: u16) -> Locale {
    if id & 0x03ff == 0x04 {
        Locale::Zh
    } else {
        Locale::En
    }
}
#[cfg(windows)]
fn system_locale() -> Locale {
    #[link(name = "kernel32")]
    extern "system" {
        fn GetUserDefaultUILanguage() -> u16;
    }
    // SAFETY: returns the current user's UI LANGID without pointers.
    from_lang_id(unsafe { GetUserDefaultUILanguage() })
}
#[cfg(not(windows))]
fn system_locale() -> Locale {
    let tag = ["LC_ALL", "LANG"]
        .into_iter()
        .filter_map(|k| std::env::var(k).ok())
        .find(|v| !v.trim().is_empty())
        .unwrap_or_default();
    if tag.to_ascii_lowercase().starts_with("zh") {
        Locale::Zh
    } else {
        Locale::En
    }
}

impl Locale {
    pub fn pick<'a>(self, zh: &'a str, en: &'a str) -> &'a str {
        match self {
            Self::Zh => zh,
            Self::En => en,
        }
    }
    pub fn signal(self, rssi: i8) -> &'static str {
        match rssi {
            -55.. => self.pick("信号极佳", "Excellent signal"),
            -68.. => self.pick("信号良好", "Good signal"),
            -80.. => self.pick("信号一般", "Fair signal"),
            _ => self.pick("信号较弱", "Weak signal"),
        }
    }
    pub fn notification(self, name: &str, percent: u8) -> (&'static str, String) {
        match self {
            Self::Zh => (
                "键盘电量不足",
                format!("{name} 剩余 {percent}%，请及时充电。"),
            ),
            Self::En => (
                "Low Keyboard Battery",
                format!("{name} is at {percent}%. Please charge soon."),
            ),
        }
    }
}

// Keep message identities until publication. A saved language change can
// re-render a pairing result or a cached transport error without another I/O.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Msg {
    #[default]
    Empty,
    InvalidHex,
    InvalidAlias,
    InvalidBook,
    InvalidModel,
    InvalidVid,
    Duplicate,
    Thresholds,
    InvalidUrl,
    Https,
    Directory,
    ConfigRead,
    ConfigParse,
    ConfigWrite,
    Busy,
    KeyboardChanged,
    ReceiverChanged,
    UsbOpen,
    UsbChanged,
    ShortWrite,
    NoReply,
    BadId,
    Reselect,
    Unique,
    Writing,
    Identity,
    Verifying,
    Mismatch,
    Multiple,
    Interrupted,
    Timeout,
    UsbInfo,
    UsbScan,
    UsbWrite,
    UsbRead,
    BleUnsupported,
    BleScan,
    Worker,
    Cancelled,
    Unplugged,
    MockHid,
    HidInit,
    KeyboardSelect,
    Recheck,
    Reading,
    WiredDemo,
    Matched,
    Confirm,
    ReadBoth,
    MockBound,
    Reread,
    Bound,
    Autostart,
    Rename,
    NotDemo,
    Browser,
}

impl Msg {
    pub fn text(self, l: Locale) -> &'static str {
        match self {
            Self::Empty => "",
            Self::InvalidHex => l.pick(
                "VID 和 PID 需要 4 位十六进制数字。",
                "Use four hex digits for VID and PID.",
            ),
            Self::InvalidAlias => l.pick(
                "地址无效或名称长度不在 1 至 40 个字符内。",
                "Check the address and use a 1–40 character name.",
            ),
            Self::InvalidBook => l.pick(
                "地址簿需要有效的 16 位大写十六进制地址和 1 至 40 个字符的名称。",
                "Use a 16-digit uppercase hex address and a 1–40 character name.",
            ),
            Self::InvalidModel => l.pick(
                "型号名称需要 1 至 40 个字符。",
                "Use 1–40 characters for the model name.",
            ),
            Self::InvalidVid => l.pick("VID 无效。", "Invalid VID."),
            Self::Duplicate => l.pick(
                "相同 VID/PID 只能登记一次。",
                "This VID/PID is already registered.",
            ),
            Self::Thresholds => l.pick(
                "请设置 0 < 紧急提醒 < 低电量提醒 < 100。",
                "Use 0 < Crit < Low < 100.",
            ),
            Self::InvalidUrl => l.pick("网址无效", "Invalid URL."),
            Self::Https => l.pick(
                "请使用 HTTPS 网址。",
                "Enter an HTTPS URL without credentials.",
            ),
            Self::Directory => l.pick("配置目录无效", "Invalid settings folder."),
            Self::ConfigRead => l.pick("无法读取配置文件。", "Cannot read the settings file."),
            Self::ConfigParse => l.pick("配置文件格式无效。", "Invalid settings file."),
            Self::ConfigWrite => l.pick(
                "无法保存设置，请检查文件权限。",
                "Cannot save settings. Check file permissions.",
            ),
            Self::Busy => l.pick(
                "请先结束当前操作或恢复监控。",
                "Finish the current task or resume monitoring.",
            ),
            Self::KeyboardChanged => l.pick(
                "键盘 ID 无效或已变化，请重新读取。",
                "Invalid or changed keyboard ID. Read both again.",
            ),
            Self::ReceiverChanged => l.pick(
                "接收器 ID 已变化，请重新读取。",
                "Receiver ID changed. Read both again.",
            ),
            Self::UsbOpen => l.pick(
                "无法打开 USB 设备，请关闭其他改键工具。",
                "USB busy. Close other remapping tools.",
            ),
            Self::UsbChanged => l.pick(
                "USB 设备已变化，请重新读取。",
                "USB device changed. Read both again.",
            ),
            Self::ShortWrite => l.pick("USB 报告写入不完整", "Incomplete USB write."),
            Self::NoReply => l.pick(
                "未收到有效回复，请检查模式与固件。",
                "No valid reply. Check mode and firmware.",
            ),
            Self::BadId => l.pick("ID 无效", "Invalid device ID."),
            Self::Reselect => l.pick(
                "设备已变化，请重新选择。",
                "Devices changed. Select them again.",
            ),
            Self::Unique => l.pick(
                "请只保留一只目标型号的接收器，再重新读取。",
                "Keep one matching receiver. Read both again.",
            ),
            Self::Writing => l.pick(
                "正在写入绑定 ID，等待接收器重启…",
                "Writing ID. Waiting for restart…",
            ),
            Self::Identity => l.pick(
                "重新枚举后设备身份变化，请手动读回确认。",
                "Device changed after restart. Read both again.",
            ),
            Self::Verifying => l.pick(
                "接收器已重新枚举，正在核对保存的 ID…",
                "Receiver restarted. Checking saved ID…",
            ),
            Self::Mismatch => l.pick(
                "重启后 ID 与键盘不一致，请检查固件。",
                "ID mismatch after restart. Check firmware.",
            ),
            Self::Multiple => l.pick(
                "检测到多个同型号接收器，无法确认目标。请手动读回。",
                "Multiple matches. Check receiver and reread.",
            ),
            Self::Interrupted => l.pick(
                "USB 写入中断。未重发写命令，请重新读取两端。",
                "Write interrupted. No retry. Read both again.",
            ),
            Self::Timeout => l.pick(
                "未能确认断开和重启读回。未重发写命令，请重新读取两端。",
                "Restart unverified. No retry. Read both again.",
            ),
            Self::UsbInfo => l.pick(
                "无法读取 USB 设备信息。",
                "Cannot read USB device information.",
            ),
            Self::UsbScan => l.pick("无法枚举 USB 设备。", "Cannot list USB devices."),
            Self::UsbWrite => l.pick("无法写入 USB 报告。", "USB write failed."),
            Self::UsbRead => l.pick("无法读取 USB 报告。", "USB read failed."),
            Self::BleUnsupported => l.pick(
                "此平台暂不支持 BLE 监控。",
                "BLE monitoring is unavailable.",
            ),
            Self::BleScan => l.pick("无法读取系统蓝牙设备。", "Cannot list Bluetooth devices."),
            Self::Worker => l.pick("监控线程不可用", "Monitoring is unavailable."),
            Self::Cancelled => l.pick("操作已中断", "Operation interrupted."),
            Self::Unplugged => l.pick(
                "设备已断开，请重新读取。",
                "Device disconnected. Read both again.",
            ),
            Self::MockHid => l.pick("模拟模式禁止访问 HID。", "HID is unavailable in demo mode."),
            Self::HidInit => l.pick("无法初始化 HID。", "Cannot initialize HID."),
            Self::KeyboardSelect => l.pick("请重新选择键盘。", "Select the keyboard again."),
            Self::Recheck => l.pick("正在复核两端地址…", "Rechecking both IDs…"),
            Self::Reading => l.pick("正在读取两端地址…", "Reading both IDs…"),
            Self::WiredDemo => l.pick("请切到有线模拟场景。", "Select the Wired demo."),
            Self::Matched => l.pick("两端 ID 已一致，无需写入。", "IDs match. No write needed."),
            Self::Confirm => l.pick(
                "绑定会覆盖接收器当前的地址，请确认目标。",
                "Check target. Binding replaces its ID.",
            ),
            Self::ReadBoth => l.pick(
                "请选择并重新读取两端设备。",
                "Select both devices and read again.",
            ),
            Self::MockBound => l.pick(
                "模拟绑定完成，未写入硬件。",
                "Demo binding complete. No hardware written.",
            ),
            Self::Reread => l.pick("请重新读取。", "Read both again."),
            Self::Bound => l.pick(
                "绑定成功，已核对重启后的 ID。",
                "Bound. ID verified after restart.",
            ),
            Self::Autostart => l.pick("开机自启设置失败。", "Cannot change launch at startup."),
            Self::Rename => l.pick(
                "请确认无线设备仍在线且配置可读。",
                "Check the wireless connection and settings file.",
            ),
            Self::NotDemo => l.pick("未开启模拟模式。", "Demo mode is off."),
            Self::Browser => l.pick(
                "无法打开浏览器，请手动打开",
                "Cannot start browser. Open manually",
            ),
        }
    }
}
pub fn summary(s: &Snapshot) -> String {
    let l = s.locale;
    let reading = s.items.first();
    let prefix = if s.mock.is_some() {
        l.pick("[模拟] ", "[Demo] ")
    } else {
        ""
    };
    let text = match s.mode {
        Mode::VialPaused => l
            .pick(
                "Vial 改键中：已暂停监控并释放 HID 通道",
                "Vial Active · Monitoring paused · HID Released",
            )
            .to_string(),
        Mode::Flashing => l
            .pick("固件操作中…", "Firmware operation in progress…")
            .to_string(),
        Mode::Pairing => l
            .pick("正在核对 2.4G 配对信息…", "Checking receiver IDs…")
            .to_string(),
        _ if s.items.len() > 1 => s
            .items
            .iter()
            .map(|r| {
                let mut name: String = r.name.chars().take(16).collect();
                if name.len() < r.name.len() {
                    name.push('…');
                }
                if let Some(p) = r.battery {
                    name.push_str(&format!(" {p}%"));
                }
                name
            })
            .collect::<Vec<_>>()
            .join(" · "),
        _ => {
            if let Some(r) = reading {
                let mode = match r.link {
                    Link::Usb => "USB",
                    Link::Gazell => "2.4G",
                    _ => "BLE",
                };
                let mut parts = vec![r.name.clone(), mode.into()];
                if let Some(p) = r.battery {
                    parts.push(format!("{} {p}%", l.pick("电量", "Battery")))
                }
                if r.charging == Some(true) {
                    parts.push(l.pick("充电中", "Charging").into())
                }
                if let Some(v) = r.rssi.filter(|v| (-127..0).contains(v)) {
                    parts.push(l.signal(v).into())
                }
                parts.join(" · ")
            } else if s.channels.receiver {
                l.pick(
                    "接收器已插入（键盘休眠或未连接）",
                    "Receiver Ready · Keyboard asleep or disconnected",
                )
                .into()
            } else {
                l.pick("未检测到设备", "No Devices").into()
            }
        }
    };
    format!("{prefix}{text}")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{config::Config, state::DeviceItem};

    #[test]
    fn ui_language_and_preferences() {
        for id in [0x0804, 0x0404, 0x0c04, 0x1004] {
            assert_eq!(from_lang_id(id), Locale::Zh);
        }
        assert_eq!(from_lang_id(0x0409), Locale::En);
        let path =
            std::env::temp_dir().join(format!("keebtray-language-{}.json", std::process::id()));
        std::fs::write(&path, r#"{"ble":"legacy"}"#).unwrap();
        let mut c = Config::load(&path).unwrap();
        assert_eq!(c.language, Language::Auto);
        assert_eq!(c.ble_devices, ["legacy"]);
        for (lang, key, locale) in [
            (Language::Zh, "zh", Locale::Zh),
            (Language::En, "en", Locale::En),
            (Language::Auto, "auto", system_locale()),
        ] {
            c.language = lang;
            c.save(&path).unwrap();
            let json: serde_json::Value =
                serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
            assert_eq!(json["language"], key);
            let saved = Config::load(&path).unwrap();
            assert_eq!(saved, c);
            assert_eq!(saved.language.resolve(), locale);
        }
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn tray_summary_tracks_saved_language() {
        let mut s = Snapshot::default();
        s.config.language = Language::En;
        s.channels.gazell.push(DeviceItem {
            link: Link::Gazell,
            address: Some("010203040506ABCD".into()),
            battery: Some(84),
            rssi: Some(-58),
            ..Default::default()
        });
        s.aggregate();
        assert_eq!(
            summary(&s),
            "Gazell Keyboard · 2.4G · Battery 84% · Good signal"
        );
        s.config.learn("010203040506ABCD", "Kraze65");
        s.config.language = Language::Zh;
        s.aggregate();
        assert_eq!(summary(&s), "Kraze65 · 2.4G · 电量 84% · 信号良好");
        s.mode = Mode::VialPaused;
        assert!(summary(&s).contains("已暂停"));
        s.config.language = Language::En;
        s.aggregate();
        assert!(summary(&s).contains("HID Released"));
        assert_eq!(
            Msg::Verifying.text(s.locale),
            "Receiver restarted. Checking saved ID…"
        );
        assert_eq!(
            Locale::En.notification("Kraze65", 9).1,
            "Kraze65 is at 9%. Please charge soon."
        );
        for (v, zh, en) in [
            (-55, "信号极佳", "Excellent signal"),
            (-68, "信号良好", "Good signal"),
            (-80, "信号一般", "Fair signal"),
            (-81, "信号较弱", "Weak signal"),
        ] {
            assert_eq!(Locale::Zh.signal(v), zh);
            assert_eq!(Locale::En.signal(v), en);
        }
    }
}

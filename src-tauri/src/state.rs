use crate::config::{clean_name, Config, Model, Role};
use crate::i18n::Locale;
use crate::i18n::Msg;
use serde::Serialize;
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Serialize)]
pub enum Mode {
    #[default]
    Monitoring,
    Pairing,
    Flashing,
    VialPaused,
}
impl Mode {
    pub fn polls(self) -> bool {
        self == Self::Monitoring
    }
    pub fn transition(&mut self, to: Self) -> Result<(), Msg> {
        match (*self, to) {
            (Self::Monitoring, Self::Flashing | Self::Pairing | Self::VialPaused)
            | (Self::VialPaused | Self::Pairing | Self::Flashing, Self::Monitoring) => {
                *self = to;
                Ok(())
            }
            _ => Err(Msg::Busy),
        }
    }
}
#[derive(Serialize, PartialEq, Eq, PartialOrd, Ord, Debug, Default, Clone, Copy)]
pub enum Link {
    Gazell,
    Ble,
    #[default]
    Usb,
}
#[derive(Clone, Default, Serialize, PartialEq, Debug)]
pub struct DeviceItem {
    pub key: String,
    pub link: Link,
    pub name: String,
    pub battery: Option<u8>,
    pub mv: Option<u16>,
    pub charging: Option<bool>,
    pub rssi: Option<i8>,
    pub address: Option<String>,
    pub renameable: bool,
}
pub fn address_key(a: [u8; 8]) -> Option<String> {
    if a == [0; 8] || a == [255; 8] {
        return None;
    }
    Some(format!("{:016X}", u64::from_be_bytes(a)))
}
#[derive(Clone, Default, Serialize, PartialEq)]
pub struct Channels {
    #[serde(skip)]
    pub usb: Vec<DeviceItem>,
    #[serde(skip)]
    pub gazell: Vec<DeviceItem>,
    #[serde(skip)]
    pub ble: Vec<DeviceItem>,
    pub receiver: bool,
}
impl Channels {
    pub fn online(&self, c: &Config, locale: Locale) -> Vec<DeviceItem> {
        let mut items: Vec<DeviceItem> = Vec::new();
        for mut item in self
            .gazell
            .iter()
            .chain(&self.ble)
            .chain(&self.usb)
            .cloned()
        {
            if item.link == Link::Gazell {
                item.renameable = item.address.is_some();
                item.name = item
                    .address
                    .as_ref()
                    .and_then(|id| c.aliases.get(id))
                    .cloned()
                    .unwrap_or_else(|| locale.pick("Gazell 键盘", "Gazell Keyboard").into());
            }
            if item.link == Link::Ble && item.name.is_empty() {
                item.name = locale.pick("蓝牙设备", "Bluetooth Device").into();
            }
            if let Some(id) = &item.address {
                item.key = format!("addr:{id}");
                if let Some(other) = items.iter_mut().find(|r| r.key == item.key) {
                    if other.battery.is_none() && item.battery.is_some() {
                        *other = item;
                    }
                    continue;
                }
            }
            items.push(item);
        }
        // Sorting by identity within each link also keeps a renamed row in place.
        items.sort_by(|a, b| a.link.cmp(&b.link).then(a.key.cmp(&b.key)));
        items
    }
}

#[derive(Clone, Serialize, PartialEq, Debug)]
pub struct Device {
    pub id: String,
    pub model: Model,
    pub registered: bool,
}
/// If a receiver has no serial, even a single matching console is ambiguous
/// whenever another receiver of the same VID/PID is plugged in.
pub fn unique_receiver<'a>(
    serial: Option<&str>,
    same_model: impl Iterator<Item = Option<&'a str>>,
) -> bool {
    let serial = serial.filter(|s| !s.trim().is_empty());
    same_model
        .filter(|other| serial.is_none() || *other == serial)
        .take(2)
        .count()
        == 1
}

impl Device {
    pub fn raw_usb(usb: bool, page: u16, usage: u16) -> bool {
        usb && page == 0xff60 && usage == 0x61
    }

    // Role hints only. Both kinds of USB device expose the same Raw HID usage.
    // The three IDs come from xl_studio/dongle/keymaps/{hmc_universal,kraze67,x80_g}.
    fn receiver_hint(vid: u16, pid: u16, name: &str) -> bool {
        let lower = name.to_ascii_lowercase();
        matches!((vid, pid), (0x584c, 0x0020 | 0x6721 | 0x8021))
            || lower.ends_with("wireless_g")
            || lower.contains("接收器")
            || lower.contains("接收端")
            || lower
                .split(|c: char| !c.is_ascii_alphanumeric())
                .any(|word| matches!(word, "receiver" | "dongle" | "rx"))
    }

    // Enumeration is passive. Only a registered model may enter background I/O.
    pub fn candidate(
        models: &[Model],
        id: String,
        vid: u16,
        pid: u16,
        product: Option<&str>,
    ) -> Self {
        let (vendor, product_id) = (format!("{vid:04X}"), format!("{pid:04X}"));
        let model = models
            .iter()
            .find(|m| m.vid == vendor && m.pid == product_id);
        let registered = model.is_some();
        let model = model.cloned().unwrap_or_else(|| {
            let name = clean_name(product.unwrap_or_default());
            Model {
                role: if Self::receiver_hint(vid, pid, &name) {
                    Role::Receiver
                } else {
                    Role::Keyboard
                },
                vid: vendor,
                pid: product_id,
                name,
            }
        });
        Self {
            id,
            model,
            registered,
        }
    }
    // Unregistered keyboards may be read explicitly. A product string must
    // never authorize using an unregistered receiver as a binding target.
    pub fn pairable_as(&self, role: Role) -> bool {
        self.model.role == role && (self.registered || role == Role::Keyboard)
    }

    pub fn monitored_role(&self) -> Option<Role> {
        self.registered.then_some(self.model.role)
    }
}
#[derive(Clone, Serialize, PartialEq)]
pub struct Bluetooth {
    pub id: String,
    pub name: String,
    pub connected: bool,
}
#[derive(Clone, Serialize, PartialEq)]
pub struct Preview {
    pub ids: [String; 2],
    pub keyboard: String,
    pub receiver: String,
    pub matched: bool,
}
#[derive(Clone, Default, Serialize, PartialEq)]
pub struct Snapshot {
    pub locale: Locale,
    pub config: Config,
    pub builtins: Vec<Model>,
    pub mode: Mode,
    pub channels: Channels,
    pub items: Vec<DeviceItem>,
    #[serde(skip)]
    pub primary: Option<DeviceItem>,
    pub devices: Vec<Device>,
    pub bluetooth: Vec<Bluetooth>,
    pub preview: Option<Preview>,
    pub status: String,
    pub error: String,
    pub ble_error: String,
    pub hid_error: String,
    pub mock: Option<String>,
    pub revision: u64,
}

impl Snapshot {
    // Translate display-only names on a copy. Never change stored aliases,
    // custom models or the model identity checked during pairing.
    pub fn localize_names(&mut self) {
        let receiver = self
            .locale
            .pick("Magic-XKBD Gazell 接收器", "Magic-XKBD Gazell Receiver");
        let unnamed = self.locale.pick("USB 设备", "USB Device");
        for d in &mut self.devices {
            if !d.registered && d.model.name.is_empty() {
                d.model.name = unnamed.into();
            } else if self.builtins.contains(&d.model) && d.model.role == Role::Receiver {
                d.model.name = receiver.into();
            }
        }
        for m in &mut self.builtins {
            if m.role == Role::Receiver {
                m.name = receiver.into();
            }
        }
        for b in &mut self.bluetooth {
            if b.name.is_empty() {
                b.name = self.locale.pick("蓝牙设备", "Bluetooth Device").into();
            }
        }
    }

    pub fn aggregate(&mut self) {
        self.locale = self.config.language.resolve();
        let mut all = self.channels.online(&self.config, self.locale);
        self.primary = all
            .iter()
            .filter(|r| r.battery.is_some_and(|p| p <= self.config.low))
            .min_by_key(|r| r.battery)
            .or_else(|| all.iter().find(|r| r.battery.is_some()))
            .or_else(|| all.first())
            .cloned();
        all.truncate(3);
        self.items = all;
    }
    pub fn home_height(&self) -> f64 {
        let height = match self.home_count() {
            2 => 222.,
            3 => 274.,
            _ => 168.,
        };
        height + if self.mock.is_some() { 34. } else { 0. }
    }
    fn home_count(&self) -> usize {
        if self.mode == Mode::VialPaused {
            1
        } else {
            self.items.len().clamp(1, 3)
        }
    }
}
#[derive(Default)]
pub struct Alerts {
    low: bool,
    critical: bool,
}
impl Alerts {
    pub fn check(&mut self, r: &DeviceItem, c: &Config) -> bool {
        let Some(p) = r.battery else { return false };
        if p >= c.low.saturating_add(5).min(100) {
            self.low = false
        }
        if p >= c.critical.saturating_add(5).min(100) {
            self.critical = false
        }
        if r.charging == Some(true) {
            return false;
        }
        let notify = (p <= c.critical && !self.critical) || (p <= c.low && !self.low);
        self.low |= p <= c.low;
        self.critical |= p <= c.critical;
        notify
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn exclusive_modes_gate_polling() {
        let mut mode = Mode::default();
        for next in [Mode::VialPaused, Mode::Pairing, Mode::Flashing] {
            assert!(mode.polls());
            mode.transition(next).unwrap();
            assert!(!mode.polls());
            assert!(mode.transition(Mode::Flashing).is_err());
            assert!(mode.transition(Mode::Pairing).is_err());
            assert!(mode.transition(Mode::VialPaused).is_err());
            assert!(!mode.polls());
            mode.transition(Mode::Monitoring).unwrap();
        }
        assert!(mode.polls())
    }
    #[test]
    fn console_requires_unique_receiver() {
        assert!(unique_receiver(
            Some("a"),
            [Some("a"), Some("b")].into_iter()
        ));
        assert!(!unique_receiver(
            Some("a"),
            [Some("a"), Some("a")].into_iter()
        ));
        assert!(!unique_receiver(None, [None, None].into_iter()));
        assert!(!unique_receiver(Some(""), [None, Some("a")].into_iter()));
        assert!(unique_receiver(None, [None].into_iter()));
    }
    #[test]
    fn usb_candidate_is_passive_until_registered() {
        assert!(Device::raw_usb(true, 0xff60, 0x61));
        assert!(!Device::raw_usb(false, 0xff60, 0x61));
        assert!(!Device::raw_usb(true, 0xff31, 0x74));
        let mut models = crate::config::builtins();
        let raw = Device::candidate(&models, "1".into(), 0x952, 0x380, Some("  Test  "));
        assert_eq!(raw.model.name, "Test");
        assert_eq!(raw.model.role, Role::Keyboard);
        assert_eq!(raw.monitored_role(), None);
        models.push(raw.model);
        assert_eq!(
            Device::candidate(&models, "1".into(), 0x952, 0x380, None).monitored_role(),
            Some(Role::Keyboard)
        );
        assert_eq!(
            Device::candidate(&models, "2".into(), 0x833, 0x220, None).monitored_role(),
            Some(Role::Receiver)
        );
    }
    #[test]
    fn receiver_hints_are_passive_and_manual_roles_win() {
        for (vid, pid, name) in [
            (0x584c, 0x6721, None),
            (0x584c, 0x8021, Some("X80 Wireless_G")),
            (0x584c, 0x0020, None),
            (0x1234, 1, Some("Kraze67 Wireless_G")),
            (0x1234, 2, Some("2.4G RECEIVER")),
            (0x1234, 3, Some("USB-Dongle")),
            (0x1234, 4, Some("无线接收器")),
        ] {
            let d = Device::candidate(&[], "rx".into(), vid, pid, name);
            assert_eq!(d.model.role, Role::Receiver);
            assert_eq!(d.monitored_role(), None);
            assert!(!d.pairable_as(Role::Receiver));
            assert!(!d.pairable_as(Role::Keyboard));
        }
        let mut model = Device::candidate(&[], "k".into(), 0x584c, 0x8031, Some("X80_G"));
        assert!(model.pairable_as(Role::Keyboard));
        for role in [Role::Receiver, Role::Keyboard] {
            model.model.role = role;
            let d = Device::candidate(
                std::slice::from_ref(&model.model),
                "k".into(),
                0x584c,
                0x8031,
                Some("USB Receiver"),
            );
            assert_eq!(d.monitored_role(), Some(role));
            assert!(d.pairable_as(role));
        }
    }

    #[test]
    fn aliases_and_duplicate_links() {
        let mut s = Snapshot::default();
        s.config.language = crate::config::Language::Zh;
        s.channels.receiver = true;
        s.aggregate();
        assert!(s.items.is_empty());
        let a = address_key([1, 2, 3, 4, 5, 6, 0xab, 0xcd]).unwrap();
        assert_eq!(a, "010203040506ABCD");
        let mut item = DeviceItem {
            address: Some(a.clone()),
            ..Default::default()
        };
        s.channels.usb.push(item.clone());
        item.link = Link::Gazell;
        item.battery = Some(62);
        s.channels.gazell.push(item);
        s.aggregate();
        assert_eq!(s.items.len(), 1);
        assert_eq!(s.items[0].name, "Gazell 键盘");
        assert_eq!(s.items[0].battery, Some(62));
        s.config.learn(&a, "Kraze65");
        s.aggregate();
        assert_eq!(s.items[0].name, "Kraze65");
        assert!(s.items[0].renameable);
        s.config.rename(&a, "Home").unwrap();
        s.config.learn(&a, "USB");
        s.aggregate();
        assert_eq!(s.items[0].name, "Home");
    }
    #[test]
    fn compact_home_rows_and_heights() {
        let mut s = Snapshot::default();
        for (count, height) in [(0, 168.), (1, 168.), (2, 222.), (3, 274.)] {
            s.items.resize(count, DeviceItem::default());
            assert_eq!(s.home_count(), count.max(1));
            assert_eq!(s.home_height(), height);
            s.mock = Some("demo".into());
            assert_eq!(s.home_height(), height + 34.);
            s.mock = None;
        }
        s.mode = Mode::VialPaused;
        assert_eq!(s.home_height(), 168.);
    }
    #[test]
    fn stable_limit_and_lowest_icon() {
        let mut s = Snapshot::default();
        let row = |key: &str, link, battery| DeviceItem {
            key: key.into(),
            link,
            battery,
            ..Default::default()
        };
        s.channels.usb.push(row("usb", Link::Usb, None));
        s.channels.ble = vec![row("z", Link::Ble, Some(70)), row("a", Link::Ble, Some(58))];
        s.channels.gazell.push(row("r", Link::Gazell, Some(84)));
        s.aggregate();
        assert_eq!(
            s.items.iter().map(|r| r.key.as_str()).collect::<Vec<_>>(),
            ["r", "a", "z"]
        );
        assert_eq!(s.primary.as_ref().unwrap().key, "r");
        s.channels.ble.push(row("zz", Link::Ble, Some(8)));
        s.aggregate();
        assert_eq!(s.primary.as_ref().unwrap().battery, Some(8));
        assert_eq!(s.home_count(), 3);
        s.mode = Mode::VialPaused;
        assert_eq!(s.home_count(), 1);
    }
    #[test]
    fn hysteresis_skips_jitter_and_charging() {
        let mut a = Alerts::default();
        for (p, charging, expected) in [
            (21, false, false),
            (20, false, true),
            (21, false, false),
            (19, false, false),
            (10, false, true),
            (8, false, false),
            (30, true, false),
            (9, true, false),
            (9, false, true),
            (9, false, false),
        ] {
            assert_eq!(
                a.check(
                    &DeviceItem {
                        battery: Some(p),
                        charging: Some(charging),
                        ..Default::default()
                    },
                    &Config::default()
                ),
                expected
            );
        }
    }
}

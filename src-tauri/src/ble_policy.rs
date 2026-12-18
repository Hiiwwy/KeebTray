use crate::config::{BleMode, Model, Role};
use std::collections::HashMap;

// The Windows native hidapi backend uses the BLE device address as the
// serial number when HID has no serial. Never join on product name alone.
pub fn address(value: &str) -> Option<u64> {
    let hex = value.replace([':', '-'], "");
    if hex.len() != 12 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    u64::from_str_radix(&hex, 16)
        .ok()
        .filter(|a| *a != 0 && *a != 0xffffffffffff)
}

#[derive(Default, Debug, PartialEq, Eq, Clone)]
pub struct Hints(HashMap<u64, bool>);
impl Hints {
    pub fn observe(&mut self, mac: u64, usage: (u16, u16), ids: (u16, u16), models: &[Model]) {
        // Keep explicit pointing/game controls as a veto across composite collections.
        let allowed = match usage {
            (1, 2 | 4 | 5 | 8) | (5, _) => false,
            (1, 6) => true,
            _ if models.iter().any(|m| {
                m.role == Role::Keyboard
                    && u16::from_str_radix(&m.vid, 16) == Ok(ids.0)
                    && u16::from_str_radix(&m.pid, 16) == Ok(ids.1)
            }) =>
            {
                true
            }
            _ => return,
        };
        self.0
            .entry(mac)
            .and_modify(|old| *old &= allowed)
            .or_insert(allowed);
    }
    pub fn keyboard(&self, appearance: Option<u16>, mac: Option<u64>) -> bool {
        match appearance {
            Some(0x03c1) => true,
            None | Some(0 | 0x03c0) => mac.and_then(|a| self.0.get(&a)) == Some(&true),
            // A specific non-keyboard appearance overrides ambiguous HID reports.
            _ => false,
        }
    }
}

pub fn monitor(
    mode: BleMode,
    selected: &[String],
    id: &str,
    connected: bool,
    keyboard: impl FnOnce() -> bool,
) -> bool {
    connected
        && match mode {
            BleMode::Auto => keyboard(),
            BleMode::Manual => selected.iter().any(|s| s == id),
            BleMode::Off => false,
        }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn appearance_and_hid_must_identify_the_same_keyboard() {
        let mut hints = Hints::default();
        let models = crate::config::builtins();
        let mac = address("A1:B2:C3:D4:E5:F6").unwrap();
        hints.observe(mac, (1, 6), (0, 0), &models);
        assert!(hints.keyboard(Some(961), None));
        assert!(hints.keyboard(None, address("a1b2c3d4e5f6")));
        assert!(!hints.keyboard(None, Some(mac + 1)));
        for non_keyboard in [0x03c2, 0x03c3, 0x03c4, 0x0942, 0x00c1] {
            assert!(!hints.keyboard(Some(non_keyboard), Some(mac)));
        }
        let ids = (0x584c, 0x65a5);
        hints.observe(mac + 1, (0xff60, 0x61), ids, &models);
        assert!(hints.keyboard(Some(0x03c0), Some(mac + 1)));
        hints.observe(mac + 1, (1, 2), ids, &models);
        assert!(!hints.keyboard(None, Some(mac + 1)));
    }
    #[test]
    fn selection_and_connection_gate_detection() {
        let ids = ["a".to_owned()];
        assert!(monitor(BleMode::Auto, &[], "b", true, || true));
        assert!(!monitor(BleMode::Auto, &ids, "a", false, || panic!()));
        assert!(monitor(BleMode::Manual, &ids, "a", true, || panic!()));
        assert!(!monitor(BleMode::Manual, &ids, "b", true, || true));
        assert!(!monitor(BleMode::Off, &ids, "a", true, || panic!()));
    }
}

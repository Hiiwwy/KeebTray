pub use crate::i18n::Language;
use crate::i18n::Msg;
use serde::{Deserialize, Serialize};
use std::{
    collections::{HashMap, HashSet},
    fs,
    path::Path,
};

const LEGACY_ID: &str = "cn.mxkbd.gazell-light";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Role {
    Keyboard,
    Receiver,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Model {
    pub role: Role,
    pub name: String,
    pub vid: String,
    pub pid: String,
}
pub fn builtins() -> Vec<Model> {
    use Role::*;
    [
        (Keyboard, "Kraze65", "584C", "65A5"),
        (Receiver, "Kraze65 Wireless_G", "584C", "6721"),
    ]
    .into_iter()
    .map(|(role, name, vid, pid)| Model {
        role,
        name: name.into(),
        vid: vid.into(),
        pid: pid.into(),
    })
    .collect()
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum BleMode {
    #[default]
    Auto,
    Manual,
    Off,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    #[serde(default)]
    pub language: Language,
    pub custom: Vec<Model>,
    #[serde(default, skip_serializing)]
    pub ble: Option<String>,
    #[serde(default)]
    pub ble_mode: BleMode,
    #[serde(default)]
    pub ble_devices: Vec<String>,
    #[serde(default)]
    pub aliases: HashMap<String, String>,
    pub low: u8,
    pub critical: u8,
    pub autostart: bool,
    pub vial: String,
}
impl Default for Config {
    fn default() -> Self {
        Self {
            language: Language::Auto,
            custom: vec![],
            ble: None,
            ble_mode: BleMode::Auto,
            ble_devices: vec![],
            aliases: HashMap::new(),
            low: 20,
            critical: 10,
            autostart: false,
            vial: "https://vial.rocks".into(),
        }
    }
}
fn hex(input: &str) -> Result<String, Msg> {
    let v = input.trim().to_ascii_uppercase();
    let v = v.strip_prefix("0X").unwrap_or(&v);
    if v.len() != 4 || !v.bytes().all(|c| c.is_ascii_hexdigit()) {
        return Err(Msg::InvalidHex);
    }
    Ok(v.into())
}
pub fn clean_name(input: &str) -> String {
    input
        .chars()
        .filter(|c| !c.is_control())
        .collect::<String>()
        .trim()
        .to_owned()
}

fn alias_key(key: &str) -> bool {
    key.len() == 16
        && key
            .bytes()
            .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_lowercase())
        && key != "0000000000000000"
        && key != "FFFFFFFFFFFFFFFF"
}
impl Config {
    pub fn learn(&mut self, address: &str, name: &str) -> bool {
        let name = clean_name(name);
        if !alias_key(address) || name.is_empty() || self.aliases.contains_key(address) {
            return false;
        }
        self.aliases
            .insert(address.into(), name.chars().take(40).collect());
        true
    }
    pub fn rename(&mut self, address: &str, name: &str) -> Result<(), Msg> {
        let name = clean_name(name);
        if !alias_key(address) || !(1..=40).contains(&name.chars().count()) {
            return Err(Msg::InvalidAlias);
        }
        self.aliases.insert(address.into(), name);
        Ok(())
    }
    pub fn validate(&mut self) -> Result<(), Msg> {
        if let Some(old) = self.ble.take() {
            self.ble_devices.push(old);
        }
        let mut seen = HashSet::new();
        self.ble_devices
            .retain(|id| !id.trim().is_empty() && seen.insert(id.clone()));
        for (key, name) in &mut self.aliases {
            *name = clean_name(name);
            if !alias_key(key) || !(1..=40).contains(&name.chars().count()) {
                return Err(Msg::InvalidBook);
            }
        }
        let mut ids: HashSet<_> = builtins().into_iter().map(|m| (m.vid, m.pid)).collect();
        for m in &mut self.custom {
            m.name = m.name.trim().to_string();
            if !(1..=40).contains(&m.name.encode_utf16().count())
                || m.name.chars().any(char::is_control)
            {
                return Err(Msg::InvalidModel);
            }
            m.vid = hex(&m.vid)?;
            m.pid = hex(&m.pid)?;
            if matches!(m.vid.as_str(), "0000" | "FFFF") {
                return Err(Msg::InvalidVid);
            }
            if !ids.insert((m.vid.clone(), m.pid.clone())) {
                return Err(Msg::Duplicate);
            }
        }
        if self.critical == 0 || self.critical >= self.low || self.low >= 100 {
            return Err(Msg::Thresholds);
        }
        let url = url::Url::parse(&self.vial).map_err(|_| Msg::InvalidUrl)?;
        if url.scheme() != "https"
            || !url.has_host()
            || !url.username().is_empty()
            || url.password().is_some()
            || !self.vial.starts_with("https://")
            || self.vial.chars().any(char::is_control)
        {
            return Err(Msg::Https);
        }
        Ok(())
    }
    /// Only the desktop startup path imports a sibling application's settings.
    pub fn load_app(path: &Path) -> Result<Self, Msg> {
        if path.try_exists().map_err(|_| Msg::ConfigRead)? {
            return Self::load(path);
        }
        let base = path.parent().and_then(Path::parent).ok_or(Msg::Directory)?;
        let old = base.join(LEGACY_ID).join("config.json");
        // Decode before writing. Never upgrade the old file in place.
        let Some((config, _)) = Self::read(&old)? else {
            return Ok(Self::default());
        };
        config.save(path)?;
        Ok(config)
    }

    pub fn load(path: &Path) -> Result<Self, Msg> {
        let Some((data, upgrade)) = Self::read(path)? else {
            return Ok(Self::default());
        };
        if upgrade {
            // Read-only installations can still use the migrated in-memory list.
            let _ = data.save(path);
        }
        Ok(data)
    }

    fn read(path: &Path) -> Result<Option<(Self, bool)>, Msg> {
        let bytes = match fs::read(path) {
            Ok(b) => b,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(_) => return Err(Msg::ConfigRead),
        };
        let json: serde_json::Value =
            serde_json::from_slice(&bytes).map_err(|_| Msg::ConfigParse)?;
        let missing_mode = json.get("ble_mode").is_none();
        let mut data: Self = serde_json::from_value(json).map_err(|_| Msg::ConfigParse)?;
        let legacy = data.ble.is_some();
        // Older versions let users register the now built-in receiver manually.
        // Retire that duplicate only on import, never on a new Add request.
        let old_count = data.custom.len();
        let defaults = builtins();
        data.custom.retain(|m| {
            !defaults.iter().any(|d| {
                d.role == Role::Receiver
                    && hex(&m.vid).as_ref() == Ok(&d.vid)
                    && hex(&m.pid).as_ref() == Ok(&d.pid)
            })
        });
        let upgraded = legacy || missing_mode || old_count != data.custom.len();
        data.validate()?;
        if missing_mode && !data.ble_devices.is_empty() {
            data.ble_mode = BleMode::Manual;
        }
        Ok(Some((data, upgraded)))
    }

    pub fn save(&self, path: &Path) -> Result<(), Msg> {
        let mut validated = self.clone();
        validated.validate()?;
        let tmp = path.with_extension("json.tmp");
        let bytes = serde_json::to_vec_pretty(&validated).map_err(|_| Msg::ConfigWrite)?;
        fs::create_dir_all(path.parent().ok_or(Msg::Directory)?)
            .and_then(|_| fs::write(&tmp, bytes))
            .and_then(|_| fs::rename(tmp, path))
            .map_err(|_| Msg::ConfigWrite)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn app_imports_valid_settings_once_without_touching_the_original() {
        let dir = std::env::temp_dir().join(format!("keebtray-import-{}", std::process::id()));
        let old = dir.join(LEGACY_ID).join("config.json");
        let new = dir.join("io.keebtray.app/config.json");
        fs::create_dir(&dir).unwrap();
        assert_eq!(Config::load_app(&new).unwrap(), Config::default());
        fs::create_dir(old.parent().unwrap()).unwrap();
        fs::write(&old, "{").unwrap();
        assert!(Config::load_app(&new).is_err());
        assert!(!new.exists());

        let original =
            r#"{"language":"en","ble":"keyboard","aliases":{"010203040506ABAB":"Desk"},"low":25}"#;
        fs::write(&old, original).unwrap();
        let mut config = Config::load_app(&new).unwrap();
        assert_eq!(config.language, Language::En);
        assert_eq!(config.ble_mode, BleMode::Manual);
        assert_eq!(config.aliases["010203040506ABAB"], "Desk");
        assert_eq!(config.low, 25);
        assert_eq!(Config::load(&new).unwrap(), config);
        assert_eq!(fs::read_to_string(&old).unwrap(), original);

        config.low = 30;
        config.save(&new).unwrap();
        assert_eq!(Config::load_app(&new).unwrap(), config);
        fs::write(&new, "{").unwrap();
        assert!(Config::load_app(&new).is_err());
        assert_eq!(fs::read_to_string(&new).unwrap(), "{");
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn known_models() {
        let names: Vec<_> = builtins()
            .into_iter()
            .map(|m| (m.role, m.name, m.vid, m.pid))
            .collect();
        assert_eq!(
            names,
            vec![
                (
                    Role::Keyboard,
                    "Kraze65".into(),
                    "584C".into(),
                    "65A5".into()
                ),
                (
                    Role::Receiver,
                    "Kraze65 Wireless_G".into(),
                    "584C".into(),
                    "6721".into()
                )
            ]
        );
    }
    #[test]
    fn previously_added_receiver_upgrades_without_losing_other_settings() {
        let path = std::env::temp_dir().join(format!("keebtray-rx-{}.json", std::process::id()));
        fs::write(
            &path,
            r#"{"ble_mode":"Off","custom":[
            {"role":"keyboard","name":"Old entry","vid":"584c","pid":"6721"},
            {"role":"receiver","name":"Spare","vid":"0833","pid":"0220"}],
            "aliases":{"010203040506ABAB":"Desk"}}"#,
        )
        .unwrap();
        let mut c = Config::load(&path).unwrap();
        assert_eq!(c.custom.len(), 1);
        assert_eq!(c.custom[0].name, "Spare");
        assert_eq!(c.aliases["010203040506ABAB"], "Desk");
        assert_eq!(c.ble_mode, BleMode::Off);
        assert_eq!(Config::read(&path).unwrap(), Some((c.clone(), false)));
        c.custom.push(builtins().pop().unwrap());
        assert_eq!(c.validate(), Err(Msg::Duplicate));
        fs::remove_file(path).unwrap();
    }
    #[test]
    fn ble_modes_preserve_explicit_choices() {
        let path = std::env::temp_dir().join(format!("keebtray-modes-{}.json", std::process::id()));
        for (json, expected) in [
            (r#"{"ble_devices":[]}"#, BleMode::Auto),
            (r#"{"ble_devices":["a","b"]}"#, BleMode::Manual),
            (r#"{"ble_mode":"Auto","ble_devices":["a"]}"#, BleMode::Auto),
            (r#"{"ble_mode":"Off","ble_devices":["a"]}"#, BleMode::Off),
        ] {
            fs::write(&path, json).unwrap();
            let config = Config::load(&path).unwrap();
            assert_eq!(config.ble_mode, expected);
            assert_eq!(Config::load(&path).unwrap(), config);
        }
        fs::remove_file(path).unwrap();
    }
    #[test]
    fn migration_and_address_book() {
        let path = std::env::temp_dir().join(format!("keebtray-alias-{}.json", std::process::id()));
        fs::write(&path, r#"{"ble":"a"}"#).unwrap();
        let mut c = Config::load(&path).unwrap();
        assert_eq!(c.ble_mode, BleMode::Manual);
        assert_eq!(c.ble_devices, ["a"]);
        let saved: serde_json::Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        assert_eq!(saved["ble_devices"][0], "a");
        assert!(saved.get("ble").is_none());
        c.ble = Some("a".into());
        c.ble_devices.push("b".into());
        c.validate().unwrap();
        assert_eq!(c.ble_devices, ["a", "b"]);
        let addr = "010203040506ABAB";
        assert!(c.learn(addr, "Kraze65"));
        c.rename(addr, "  我的\n键盘 ").unwrap();
        assert!(!c.learn(addr, "USB"));
        assert_eq!(c.aliases[addr], "我的键盘");
        for key in [
            "123",
            "010203040506abab",
            "FFFFFFFFFFFFFFFF",
            "0000000000000000",
            "010203040506ABAG",
        ] {
            assert!(c.rename(key, "a").is_err());
        }
        assert!(c.rename(addr, "\n").is_err());
        assert!(c.rename(addr, &"a".repeat(41)).is_err());
        c.save(&path).unwrap();
        assert_eq!(Config::load(&path).unwrap(), c);
        c.aliases.insert("bogus".into(), "bad".into());
        assert!(c.save(&path).is_err());
        fs::remove_file(path).unwrap();
    }
    #[test]
    fn ids_and_preferences() {
        let mut c = Config::default();
        c.custom.push(
            builtins()
                .into_iter()
                .find(|m| m.role == Role::Keyboard)
                .unwrap(),
        );
        c.custom[0].role = Role::Receiver;
        assert!(c.validate().is_err());
        for vid in ["g123", "0000", "FFFF", "123", "+123", "12345"] {
            c.custom[0].vid = vid.into();
            assert!(c.validate().is_err())
        }
        c.custom[0].vid = " 0x01ab ".into();
        c.custom[0].pid = "0000".into();
        c.ble = Some("paired id".into());
        c.autostart = true;
        c.validate().unwrap();
        assert_eq!(c.custom[0].vid, "01AB");
        let path = std::env::temp_dir().join(format!("keebtray-test-{}.json", std::process::id()));
        c.save(&path).unwrap();
        assert_eq!(Config::load(&path).unwrap(), c);
        fs::remove_file(path).unwrap();
        c.vial = "file:///test".into();
        assert!(c.validate().is_err());
    }
}

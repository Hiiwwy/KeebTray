use crate::i18n::{Locale, Msg};
use crate::{
    config::{self, Config, Model, Role},
    state::*,
    transport::{
        ble::{self, BleProvider},
        hid::{Pair, Usb},
    },
    tray, vial, window,
};
use serde::Deserialize;
use std::{
    collections::HashMap,
    path::PathBuf,
    sync::{mpsc, Mutex},
    thread,
    time::{Duration, Instant},
};
use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_autostart::ManagerExt;
use tauri_plugin_notification::NotificationExt;
type Result<T> = std::result::Result<T, Msg>;
type Response = std::result::Result<(), String>;

#[derive(Deserialize)]
#[serde(tag = "kind")]
pub enum Action {
    Refresh,
    Pause,
    Resume,
    Inspect { ids: [String; 2] },
    Bind { ids: [String; 2] },
    Save { config: Config },
    Rename { address: String, name: String },
    ToggleStart,
    Demo { scene: String },
}
enum Work {
    Request(Action, Option<mpsc::Sender<Response>>),
    Plug,
    Ble(ble::Request, ble::Scan),
}
pub struct Control {
    tx: mpsc::Sender<Work>,
    last: Mutex<Snapshot>,
}
impl Control {
    pub fn send(&self, a: Action) {
        let _ = self.tx.send(Work::Request(a, None));
    }
    pub fn home_height(&self) -> f64 {
        self.last.lock().unwrap().home_height()
    }
    pub fn paused(&self) -> bool {
        self.last.lock().unwrap().mode == Mode::VialPaused
    }
    pub fn busy(&self) -> bool {
        self.last.lock().unwrap().mode == Mode::Pairing
    }
}
#[tauri::command]
fn snapshot(control: State<Control>) -> Snapshot {
    control.last.lock().unwrap().clone()
}

#[tauri::command]
async fn perform(control: State<'_, Control>, action: Action) -> Response {
    let locale = control.last.lock().unwrap().locale;
    let (tx, rx) = mpsc::channel();
    control
        .tx
        .send(Work::Request(action, Some(tx)))
        .map_err(|_| Msg::Worker.text(locale))?;
    tauri::async_runtime::spawn_blocking(move || rx.recv())
        .await
        .map_err(|_| Msg::Cancelled.text(locale))?
        .map_err(|_| Msg::Cancelled.text(locale))?
}

struct Worker {
    app: AppHandle,
    path: PathBuf,
    s: Snapshot,
    status: Msg,
    hid_error: Msg,
    ble_error: Msg,
    usb: Option<Usb>,
    pair: Option<Pair>,
    alerts: HashMap<String, Alerts>,
    ble_tx: mpsc::SyncSender<ble::Request>,
    pending_ble: Option<ble::Request>,
    due: Instant,
    #[cfg(debug_assertions)]
    demo_bound: Option<[u8; 8]>,
    config_loaded: bool,
}
impl Worker {
    fn models(&self) -> Vec<Model> {
        self.s
            .builtins
            .iter()
            .chain(&self.s.config.custom)
            .cloned()
            .collect()
    }
    fn publish(&mut self) {
        self.s.aggregate();
        self.s.preview = self.pair.as_ref().map(Pair::preview);
        let l = self.s.locale;
        let mut view = self.s.clone();
        view.status = self.status.text(l).into();
        view.hid_error = self.hid_error.text(l).into();
        view.ble_error = self.ble_error.text(l).into();
        view.localize_names();
        let control = self.app.state::<Control>();
        let mut last = control.last.lock().unwrap();
        if *last == view {
            return;
        }
        let resize = last.home_height() != view.home_height();
        self.s.revision += 1;
        view.revision = self.s.revision;
        *last = view.clone();
        drop(last);
        let _ = self.app.emit("snapshot", &view);
        if resize {
            window::sync_home(&self.app);
        }
        tray::update(&self.app, &view);
    }
    fn alert(&mut self) {
        if self.s.mock.is_some() {
            return;
        }
        for r in self.s.channels.online(&self.s.config, self.s.locale) {
            if r.battery.is_some()
                && self
                    .alerts
                    .entry(r.key.clone())
                    .or_default()
                    .check(&r, &self.s.config)
            {
                let percent = r.battery.unwrap_or_default();
                let (title, body) = self.s.locale.notification(&r.name, percent);
                let _ = self
                    .app
                    .notification()
                    .builder()
                    .title(title)
                    .body(body)
                    .show();
            }
        }
    }
    // Never overwrite an unreadable config, or repeat a successful hardware
    // transaction because the independent address-book save failed.
    fn learn(&mut self, entries: Vec<(String, String)>) {
        if !self.config_loaded || entries.is_empty() {
            return;
        }
        let mut next = self.s.config.clone();
        let mut changed = false;
        for (key, name) in entries {
            changed |= next.learn(&key, &name);
        }
        if !changed {
            return;
        }
        if self.s.mock.is_none() {
            if let Err(e) = next.save(&self.path) {
                self.s.error = format!(
                    "{} {}",
                    self.s
                        .locale
                        .pick("地址簿保存失败。", "Cannot save address book."),
                    e.text(self.s.locale)
                );
                return;
            }
        }
        self.s.config = next;
    }
    fn refresh(&mut self) {
        if !self.s.mode.polls() {
            return;
        }
        self.due = Instant::now() + Duration::from_secs(4);
        #[cfg(debug_assertions)]
        if let Some(scene) = self.s.mock.clone() {
            self.mock(&scene);
            self.publish();
            return;
        }
        let models = self.models();
        let result = self.usb().and_then(|u| u.sample(&models));
        let request = ble::Request {
            mode: self.s.config.ble_mode,
            selected: self.s.config.ble_devices.clone(),
            hints: if result.is_ok() && self.s.config.ble_mode == config::BleMode::Auto {
                self.usb
                    .as_ref()
                    .map(|usb| usb.bluetooth_hints(&models))
                    .unwrap_or_default()
            } else {
                Default::default()
            },
        };
        if self.pending_ble.as_ref() != Some(&request) {
            self.pending_ble = self.ble_tx.try_send(request.clone()).ok().map(|_| request);
        }
        let (devices, mut channels, error) =
            result.unwrap_or_else(|e| (vec![], Channels::default(), e));
        self.hid_error = error;
        if self.pair.as_ref().is_some_and(|p| !p.present(&devices)) {
            self.pair = None;
            self.status = Msg::Unplugged;
        }
        let entries = channels
            .usb
            .iter()
            .filter_map(|r| {
                let id = r.address.as_ref()?;
                (!self.s.config.aliases.contains_key(id)).then(|| (id.clone(), r.name.clone()))
            })
            .collect();
        self.learn(entries);
        self.s.devices = devices;
        channels.ble = std::mem::take(&mut self.s.channels.ble);
        self.s.channels = channels;
        self.alert();
        self.publish();
    }
    fn usb(&mut self) -> Result<&mut Usb> {
        if self.s.mock.is_some() {
            return Err(Msg::MockHid);
        }
        if self.usb.is_none() {
            self.usb = Some(Usb::new()?)
        }
        self.usb.as_mut().ok_or(Msg::HidInit)
    }
    fn pair_action(&mut self, ids: [String; 2], bind: bool) -> Result<()> {
        let keyboard = self
            .s
            .devices
            .iter()
            .find(|d| d.id == ids[0] && d.model.role == Role::Keyboard)
            .ok_or(Msg::KeyboardSelect)?
            .model
            .name
            .clone();
        self.s.mode.transition(Mode::Pairing)?;
        if let Some(usb) = &mut self.usb {
            usb.release_console()
        }
        let previous = self.pair.take();
        self.status = if bind { Msg::Recheck } else { Msg::Reading };
        self.publish();
        let result = self.exchange(ids, bind, previous);
        self.s.mode.transition(Mode::Monitoring)?;
        self.due = Instant::now();
        if let Some(key) = self.pair.as_ref().and_then(|p| address_key(p.addresses[0])) {
            let name = if keyboard.is_empty() {
                self.s.locale.pick("USB 键盘", "USB Keyboard").into()
            } else {
                keyboard
            };
            self.learn(vec![(key, name)]);
        }
        if result.is_err() {
            self.status = Msg::Empty
        }
        result
    }
    fn exchange(&mut self, ids: [String; 2], bind: bool, previous: Option<Pair>) -> Result<()> {
        let models = self.models();
        if !bind {
            #[cfg(debug_assertions)]
            if self.s.mock.is_some() {
                if !ids
                    .iter()
                    .all(|id| self.s.devices.iter().any(|d| d.id == *id))
                {
                    return Err(Msg::WiredDemo);
                }
                self.pair = Some(Pair {
                    ids: ids.clone(),
                    addresses: [demo_address(&ids[0]), self.demo_bound.unwrap_or([0xcd; 8])],
                });
            }
            if self.s.mock.is_none() {
                self.pair = Some(self.usb()?.inspect(&models, ids)?)
            }
            self.status = if self.pair.as_ref().is_some_and(|p| p.preview().matched) {
                Msg::Matched
            } else {
                Msg::Confirm
            };
            return Ok(());
        }
        let pair = previous.filter(|p| p.ids == ids).ok_or(Msg::ReadBoth)?;
        #[cfg(debug_assertions)]
        if self.s.mock.is_some() {
            thread::sleep(Duration::from_millis(650));
            self.demo_bound = Some(pair.addresses[0]);
            self.pair = Some(Pair {
                ids,
                addresses: [pair.addresses[0]; 2],
            });
            self.status = Msg::MockBound;
            return Ok(());
        }
        let mut usb = self.usb.take().ok_or(Msg::Reread)?;
        let result = usb.bind(&models, &pair, |message| {
            let _ = self.app.emit("progress", message.text(self.s.locale));
        });
        self.usb = Some(usb);
        self.status = if result? { Msg::Bound } else { Msg::Matched };
        self.pair = Some(Pair {
            ids,
            addresses: [pair.addresses[0]; 2],
        });
        Ok(())
    }
    fn set_start(&self, on: bool) -> Result<()> {
        let mgr = self.app.autolaunch();
        if on { mgr.enable() } else { mgr.disable() }.map_err(|_| Msg::Autostart)
    }
    fn save(&mut self, mut c: Config) -> Result<()> {
        c.validate()?;
        if self.s.mock.is_none() {
            let old = self.s.config.autostart;
            if old != c.autostart {
                self.set_start(c.autostart)?
            }
            if let Err(e) = c.save(&self.path) {
                if old != c.autostart {
                    let _ = self.set_start(old);
                }
                return Err(e);
            }
        }
        if self.s.config.ble_mode != c.ble_mode
            || self.s.config.ble_devices != c.ble_devices
            || (c.ble_mode == config::BleMode::Auto && self.s.config.custom != c.custom)
        {
            self.pending_ble = None;
            self.s.channels.ble.clear();
            self.ble_error = Msg::Empty;
        }
        if self.s.config.custom != c.custom {
            self.pair = None;
            self.status = Msg::Empty
        }
        self.config_loaded = true;
        self.s.config = c;
        self.due = Instant::now();
        Ok(())
    }
    fn handle(&mut self, a: Action) -> Result<()> {
        self.s.error.clear();
        match a {
            Action::Pause => {
                self.s.mode.transition(Mode::VialPaused)?;
                self.usb = None;
                self.pair = None;
                self.status = Msg::Empty;
                self.publish();
                if self.s.mock.is_none() {
                    vial::launch(&self.s.config.vial)?
                }
            }
            Action::Resume => {
                self.s.mode.transition(Mode::Monitoring)?;
                self.refresh()
            }
            Action::Refresh => self.refresh(),
            Action::Inspect { ids } => self.pair_action(ids, false)?,
            Action::Bind { ids } => self.pair_action(ids, true)?,
            Action::Save { mut config } => {
                // A form opened earlier must not roll back a newer learned alias.
                config.aliases = self.s.config.aliases.clone();
                self.save(config)?
            }
            Action::Rename { address, name } => {
                if !self.config_loaded
                    || !self.s.mode.polls()
                    || !self
                        .s
                        .items
                        .iter()
                        .any(|r| r.renameable && r.address.as_ref() == Some(&address))
                {
                    return Err(Msg::Rename);
                }
                let mut c = self.s.config.clone();
                c.rename(&address, &name)?;
                self.save(c)?;
            }
            Action::ToggleStart => {
                let mut c = self.s.config.clone();
                c.autostart = !c.autostart;
                self.save(c)?
            }
            Action::Demo { scene } => {
                if self.s.mock.is_none() || !self.s.mode.polls() {
                    return Err(Msg::NotDemo);
                }
                self.s.mock = Some(scene);
                self.pair = None;
                self.status = Msg::Empty;
                self.refresh();
            }
        }
        Ok(())
    }
    fn run(mut self, rx: mpsc::Receiver<Work>) {
        #[cfg(windows)]
        let _watch = if self.s.mock.is_none() {
            let tx = self.app.state::<Control>().tx.clone();
            crate::transport::hotplug::Watch::register(move || {
                let _ = tx.send(Work::Plug);
            })
        } else {
            None
        };
        self.publish();
        loop {
            let timeout = if self.s.mode.polls() {
                self.due.saturating_duration_since(Instant::now())
            } else {
                Duration::from_secs(3600)
            };
            match rx.recv_timeout(timeout) {
                Ok(Work::Request(a, response)) => {
                    let result = self.handle(a).map_err(|msg| {
                        let text = msg.text(self.s.locale);
                        if msg == Msg::Browser {
                            format!("{text} {}", self.s.config.vial)
                        } else {
                            text.to_owned()
                        }
                    });
                    if let Err(e) = &result {
                        self.s.error = e.clone()
                    }
                    self.publish();
                    if let Some(tx) = response {
                        let _ = tx.send(result);
                    }
                }
                Ok(Work::Plug) => self.due = Instant::now() + Duration::from_millis(90),
                Ok(Work::Ble(key, result))
                    if self.s.mode.polls() && self.pending_ble.as_ref() == Some(&key) =>
                {
                    self.pending_ble = None;
                    let (list, current, error) = match result {
                        Ok((l, c)) => (l, c, Msg::Empty),
                        Err(e) => (vec![], vec![], e),
                    };
                    self.s.bluetooth = list;
                    self.s.channels.ble = current;
                    self.ble_error = error;
                    self.alert();
                    self.publish()
                }
                Ok(Work::Ble(key, _)) => {
                    if self.pending_ble.as_ref() == Some(&key) {
                        self.pending_ble = None;
                    }
                }
                Err(mpsc::RecvTimeoutError::Timeout) => self.refresh(),
                Err(_) => break,
            }
        }
    }

    #[cfg(debug_assertions)]
    fn mock(&mut self, scene: &str) {
        let mut c = Channels {
            receiver: scene != "offline",
            ..Default::default()
        };
        let mut devices = vec![];
        let models = self.models();
        let known = |role| self.s.builtins.iter().find(|m| m.role == role).cloned();
        if c.receiver {
            if let Some(model) = known(Role::Receiver) {
                devices.push(Device {
                    id: "rx".into(),
                    model,
                    registered: true,
                });
            }
        }
        if matches!(scene, "usb" | "unknown" | "triple") {
            if let Some(model) = known(Role::Keyboard) {
                devices.push(Device {
                    id: "kb".into(),
                    model: model.clone(),
                    registered: true,
                });
                c.usb.push(DeviceItem {
                    key: "kb".into(),
                    name: model.name,
                    address: address_key(demo_address("kb")),
                    battery: (scene == "usb").then_some(84),
                    charging: (scene == "usb").then_some(true),
                    ..Default::default()
                });
            }
        }
        if matches!(scene, "usb" | "triple") {
            devices.push(Device::candidate(
                &models,
                "extra".into(),
                0x0952,
                0x0380,
                Some("X80 Pro"),
            ));
            if scene == "triple" {
                devices.push(Device::candidate(
                    &models,
                    "extra2".into(),
                    0x0903,
                    0x7520,
                    Some("Luna 75"),
                ));
            }
            for d in devices
                .iter()
                .filter(|d| d.id.starts_with("extra") && d.monitored_role() == Some(Role::Keyboard))
            {
                c.usb.push(DeviceItem {
                    key: d.id.clone(),
                    name: d.model.name.clone(),
                    address: address_key(demo_address(&d.id)),
                    ..Default::default()
                });
            }
        }
        if matches!(scene, "radio" | "low" | "dual" | "triple") {
            let addr = self.demo_bound.unwrap_or([0xab; 8]);
            let address = address_key(addr);
            if self.demo_bound.is_none() {
                if let (Some(k), Some(id)) = (known(Role::Keyboard), &address) {
                    self.s.config.learn(id, &k.name);
                }
            }
            c.gazell.push(DeviceItem {
                key: "rx".into(),
                link: Link::Gazell,
                address,
                battery: Some(if scene == "low" { 9 } else { 84 }),
                mv: Some(4020),
                charging: Some(false),
                rssi: Some(if scene == "low" { -87 } else { -58 }),
                ..Default::default()
            });
        }
        let online = matches!(scene, "ble" | "dual" | "triple");
        self.s.bluetooth = [
            ("demo", "X80_BLE0"),
            ("demo-2", "Luna 75 BLE"),
            ("demo-3", "Studio Pad"),
        ]
        .into_iter()
        .map(|(id, name)| Bluetooth {
            id: id.into(),
            name: name.into(),
            connected: online && id == "demo",
        })
        .collect();
        if crate::ble_policy::monitor(
            self.s.config.ble_mode,
            &self.s.config.ble_devices,
            "demo",
            online,
            || true,
        ) {
            c.ble.push(DeviceItem {
                key: "ble:demo".into(),
                link: Link::Ble,
                name: "X80_BLE0".into(),
                battery: Some(62),
                ..Default::default()
            });
        }
        self.s.channels = c;
        self.s.devices = devices;
    }
}
#[cfg(debug_assertions)]
fn demo_address(id: &str) -> [u8; 8] {
    match id {
        "extra" => [0x81; 8],
        "extra2" => [0x75; 8],
        _ => [0x65; 8],
    }
}
pub fn run() {
    if !cfg!(debug_assertions) && std::env::args().any(|a| a == "--mock") {
        eprintln!(
            "{}",
            Locale::default().pick(
                "--mock 仅供调试构建使用。",
                "--mock requires a debug build."
            )
        );
        return;
    }
    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _, _| {
            window::show(app)
        }))
        .plugin(
            tauri_plugin_autostart::Builder::new()
                .arg("--background")
                .build(),
        )
        .plugin(tauri_plugin_notification::init())
        .invoke_handler(tauri::generate_handler![snapshot, perform, window::panel])
        .setup(|app| {
            let path = app.path().app_config_dir()?.join("config.json");
            let demo = cfg!(debug_assertions) && std::env::args().any(|a| a == "--mock");
            let mut s = Snapshot {
                builtins: config::builtins(),
                ..Default::default()
            };
            if demo {
                s.mock = Some("radio".into())
            } else {
                match Config::load_app(&path) {
                    Ok(c) => s.config = c,
                    Err(e) => {
                        s.error = format!(
                            "{} {}",
                            s.locale
                                .pick("无法载入配置，已使用默认值。", "Using default settings."),
                            e.text(s.locale)
                        )
                    }
                }
                if let Ok(on) = app.autolaunch().is_enabled() {
                    s.config.autostart = on
                }
            }
            s.aggregate();
            let config_loaded = s.error.is_empty();
            let (tx, rx) = mpsc::channel();
            app.manage(Control {
                tx: tx.clone(),
                last: Mutex::new(Snapshot {
                    locale: s.locale,
                    ..Default::default()
                }),
            });
            app.manage(window::Panel::default());
            tray::install(app, s.locale)?;
            let (ble_tx, ble_rx) = mpsc::sync_channel::<ble::Request>(1);
            if !demo {
                thread::spawn(move || {
                    while let Ok(key) = ble_rx.recv() {
                        let scan = ble::System.scan(&key);
                        if tx.send(Work::Ble(key, scan)).is_err() {
                            break;
                        }
                    }
                });
            }
            let worker = Worker {
                app: app.handle().clone(),
                path,
                s,
                status: Msg::Empty,
                hid_error: Msg::Empty,
                ble_error: Msg::Empty,
                usb: None,
                pair: None,
                alerts: HashMap::new(),
                ble_tx,
                pending_ble: None,
                due: Instant::now(),
                #[cfg(debug_assertions)]
                demo_bound: None,
                config_loaded,
            };
            thread::spawn(move || worker.run(rx));
            if !std::env::args().any(|a| a == "--background") {
                window::show(app.handle())
            }
            Ok(())
        })
        .on_window_event(window::event)
        .run(tauri::generate_context!())
        .expect(Locale::default().pick("无法启动 KeebTray", "Cannot start KeebTray"));
}

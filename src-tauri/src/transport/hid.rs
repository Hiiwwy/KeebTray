use crate::config::{Model, Role};
use crate::i18n::Msg;
use crate::protocol::{self, Address, Command, Reply};
use crate::state::{address_key, Channels, Device, DeviceItem, Link, Preview};
use hidapi::{BusType, HidApi, HidDevice};
use std::{
    collections::HashMap,
    ffi::CString,
    hash::{DefaultHasher, Hash, Hasher},
    thread::sleep,
    time::{Duration, Instant},
};
type Result<T> = std::result::Result<T, Msg>;

#[derive(Clone)]
struct Endpoint {
    device: Device,
    path: CString,
    serial: Option<String>,
}
impl Endpoint {
    fn open(&self, api: &HidApi) -> Result<HidDevice> {
        let h = api.open_path(&self.path).map_err(|_| Msg::UsbOpen)?;
        let info = h.get_device_info().map_err(|_| Msg::UsbInfo)?;
        if info.path() != self.path.as_c_str()
            || !matches(&info, &self.device.model)
            || info.serial_number() != self.serial.as_deref()
        {
            return Err(Msg::UsbChanged);
        }
        Ok(h)
    }
}
fn matches(d: &hidapi::DeviceInfo, m: &Model) -> bool {
    Device::raw_usb(
        matches!(d.bus_type(), BusType::Usb),
        d.usage_page(),
        d.usage(),
    ) && format!("{:04X}", d.vendor_id()) == m.vid
        && format!("{:04X}", d.product_id()) == m.pid
}
fn enumerate(api: &mut HidApi, models: &[Model]) -> Result<Vec<Endpoint>> {
    api.refresh_devices().map_err(|_| Msg::UsbScan)?;
    let mut list = vec![];
    for d in api.device_list() {
        if !Device::raw_usb(
            matches!(d.bus_type(), BusType::Usb),
            d.usage_page(),
            d.usage(),
        ) {
            continue;
        }
        let mut hash = DefaultHasher::new();
        (d.path(), d.vendor_id(), d.product_id(), d.serial_number()).hash(&mut hash);
        let id = format!("{:016x}", hash.finish());
        list.push(Endpoint {
            device: Device::candidate(
                models,
                id,
                d.vendor_id(),
                d.product_id(),
                d.product_string(),
            ),
            path: d.path().into(),
            serial: d.serial_number().map(str::to_owned),
        });
    }
    list.sort_by_key(|e| e.device.id.clone());
    Ok(list)
}

fn query(h: &HidDevice, command: Command, ms: u64) -> Result<Reply> {
    let mut buf = [0; 64];
    // windows-native may return Ok(0) on synchronous WriteFile success. Require a parsed reply.
    let n = h.write(&command.output()).map_err(|_| Msg::UsbWrite)?;
    if n != 33 && !(cfg!(windows) && n == 0) {
        return Err(Msg::ShortWrite);
    }
    let end = Instant::now() + Duration::from_millis(ms);
    while Instant::now() < end {
        let left = end.saturating_duration_since(Instant::now()).as_millis() as i32;
        let n = h
            .read_timeout(&mut buf, left.max(1))
            .map_err(|_| Msg::UsbRead)?;
        if n == 0 {
            break;
        }
        if let Some(r) = command.reply(&buf[..n]) {
            return Ok(r);
        }
    }
    Err(Msg::NoReply)
}
fn address(h: &HidDevice, role: Role) -> Result<Address> {
    let cmd = if role == Role::Keyboard {
        Command::Keyboard
    } else {
        Command::Receiver
    };
    match query(h, cmd, 1600)? {
        Reply::Id(id) => Ok(id),
        _ => Err(Msg::BadId),
    }
}

#[derive(Clone)]
pub struct Pair {
    pub ids: [String; 2],
    pub addresses: [Address; 2],
}
impl Pair {
    pub fn preview(&self) -> Preview {
        let [a, b] = self.addresses;
        let suffix = |x: Address| format!("•• •• •• •• •• •• {:02X} {:02X}", x[6], x[7]);
        Preview {
            ids: self.ids.clone(),
            keyboard: suffix(a),
            receiver: suffix(b),
            matched: a == b,
        }
    }
    pub fn present(&self, devices: &[Device]) -> bool {
        self.ids
            .iter()
            .all(|id| devices.iter().any(|d| d.id == *id))
    }
}

// Only the optional diagnostic console stays open between monitoring cycles.
// Address and battery request handles are scoped to a single transaction.
struct Console {
    path: CString,
    device: HidDevice,
    log: protocol::RssiLog,
}
impl Console {
    fn drain(&mut self) -> hidapi::HidResult<Option<i8>> {
        let mut buf = [0u8; 64];
        let mut sample = None;
        // Never block Raw HID on diagnostic traffic or reuse an earlier sample.
        for _ in 0..64 {
            let n = self.device.read_timeout(&mut buf, 0)?;
            if n == 0 {
                return Ok(sample);
            }
            self.log.feed(&buf[..n], &mut sample)
        }
        Ok(None)
    }
}
pub struct Usb {
    api: HidApi,
    consoles: HashMap<String, Console>,
    // Cache failures too: a non-responsive keyboard is not probed every tick.
    keyboards: HashMap<String, Option<String>>,
}
impl Usb {
    pub fn new() -> Result<Self> {
        Ok(Self {
            consoles: HashMap::new(),
            keyboards: HashMap::new(),
            api: HidApi::new().map_err(|_| Msg::HidInit)?,
        })
    }
    pub fn release_console(&mut self) {
        self.consoles.clear()
    }
    fn console_path(&self, all: &[Endpoint], rx: &Endpoint) -> Option<CString> {
        let model = &rx.device.model;
        let serial = rx.serial.as_deref().filter(|s| !s.trim().is_empty());
        // Require a unique mapping in both directions, including duplicate serials.
        let peers = all
            .iter()
            .filter(|e| &e.device.model == model)
            .map(|e| e.serial.as_deref());
        if !crate::state::unique_receiver(serial, peers) {
            return None;
        }
        let mut paths = self.api.device_list().filter(|d| {
            matches!(d.bus_type(), BusType::Usb)
                && d.usage_page() == 0xff31
                && d.usage() == 0x74
                && format!("{:04X}", d.vendor_id()) == model.vid
                && format!("{:04X}", d.product_id()) == model.pid
                && d.serial_number().filter(|s| !s.trim().is_empty()) == serial
        });
        let path = paths.next()?.path();
        if paths.next().is_some() {
            return None;
        }
        Some(path.into())
    }
    fn rssi(&mut self, key: &str, path: CString) -> Option<i8> {
        if self.consoles.get(key).is_none_or(|c| c.path != path) {
            self.consoles.remove(key);
            self.consoles.insert(
                key.into(),
                Console {
                    device: self.api.open_path(&path).ok()?,
                    path,
                    log: Default::default(),
                },
            );
        }
        match self.consoles.get_mut(key)?.drain() {
            Ok(sample) => sample,
            Err(_) => {
                self.consoles.remove(key);
                None
            }
        }
    }
    // Reuse the current enumeration. No Bluetooth HID handle is opened here.
    pub fn bluetooth_hints(&self, models: &[Model]) -> crate::ble_policy::Hints {
        let mut hints = crate::ble_policy::Hints::default();
        for d in self
            .api
            .device_list()
            .filter(|d| matches!(d.bus_type(), BusType::Bluetooth))
        {
            if let Some(mac) = d.serial_number().and_then(crate::ble_policy::address) {
                hints.observe(
                    mac,
                    (d.usage_page(), d.usage()),
                    (d.vendor_id(), d.product_id()),
                    models,
                );
            }
        }
        hints
    }
    pub fn sample(&mut self, models: &[Model]) -> Result<(Vec<Device>, Channels, Msg)> {
        let all = enumerate(&mut self.api, models)?;
        let mut c = Channels::default();
        let mut error = Msg::Empty;
        let mut active_consoles = vec![];
        for e in &all {
            let Some(role) = e.device.monitored_role() else {
                continue;
            };
            let id = &e.device.id;
            match role {
                Role::Keyboard => {
                    if !self.keyboards.contains_key(id) {
                        let key = e
                            .open(&self.api)
                            .ok()
                            .and_then(|h| query(&h, Command::Keyboard, 550).ok())
                            .and_then(|reply| match reply {
                                Reply::Id(a) => address_key(a),
                                _ => None,
                            });
                        self.keyboards.insert(id.clone(), key);
                    }
                    c.usb.push(DeviceItem {
                        key: id.clone(),
                        link: Link::Usb,
                        name: e.device.model.name.clone(),
                        address: self.keyboards[id].clone(),
                        ..Default::default()
                    });
                }
                Role::Receiver => {
                    c.receiver = true;
                    let h = match e.open(&self.api) {
                        Ok(h) => h,
                        Err(s) => {
                            error = s;
                            continue;
                        }
                    };
                    let Ok(Reply::Percent(p)) = query(&h, Command::Battery, 550) else {
                        continue;
                    };
                    // F2 is local. Read fresh after each successful F3, including after rebind.
                    let address = match query(&h, Command::Receiver, 550) {
                        Ok(Reply::Id(a)) => address_key(a),
                        _ => None,
                    };
                    drop(h);
                    let rssi = self.console_path(&all, e).and_then(|path| {
                        active_consoles.push(id);
                        self.rssi(id, path)
                    });
                    c.gazell.push(DeviceItem {
                        key: id.clone(),
                        link: Link::Gazell,
                        battery: Some(p),
                        address,
                        rssi,
                        ..Default::default()
                    });
                }
            }
        }
        self.keyboards
            .retain(|key, _| c.usb.iter().any(|r| &r.key == key));
        self.consoles
            .retain(|key, _| active_consoles.contains(&key));
        Ok((all.into_iter().map(|e| e.device).collect(), c, error))
    }
    fn select(
        &mut self,
        models: &[Model],
        ids: &[String; 2],
        unique: bool,
    ) -> Result<[Endpoint; 2]> {
        let all = enumerate(&mut self.api, models)?;
        let pick = |i: usize, role| {
            all.iter()
                .find(|e| e.device.id == ids[i] && e.device.model.role == role)
                .cloned()
                .ok_or(Msg::Reselect)
        };
        let keyboard = pick(0, Role::Keyboard)?;
        let receiver = pick(1, Role::Receiver)?;
        if unique
            && all
                .iter()
                .filter(|e| e.device.model == receiver.device.model)
                .count()
                != 1
        {
            return Err(Msg::Unique);
        }
        Ok([keyboard, receiver])
    }
    pub fn inspect(&mut self, models: &[Model], ids: [String; 2]) -> Result<Pair> {
        let [k, r] = self.select(models, &ids, false)?;
        let a = address(&k.open(&self.api)?, Role::Keyboard)?;
        if k.device.registered {
            self.keyboards.insert(k.device.id.clone(), address_key(a));
        }
        let b = address(&r.open(&self.api)?, Role::Receiver)?;
        Ok(Pair {
            ids,
            addresses: [a, b],
        })
    }
    pub fn bind(&mut self, models: &[Model], pair: &Pair, progress: impl Fn(Msg)) -> Result<bool> {
        let [k, r] = self.select(models, &pair.ids, true)?;
        let keyboard = k.open(&self.api)?;
        let target = r.open(&self.api)?;
        let a = address(&keyboard, Role::Keyboard)?;
        let b = address(&target, Role::Receiver)?;
        let Some(write) = protocol::plan(pair.addresses, [a, b])? else {
            return Ok(false);
        };
        self.select(models, &pair.ids, true)?;
        progress(Msg::Writing);
        // A disconnect can make write return an error even when EEPROM was saved.
        // Exactly one write. Never accept an echo or retry SET, even on timeout.
        let interrupted = !matches!(target.write(&write.output()), Ok(33));
        drop(target);
        drop(keyboard);
        let deadline = Instant::now() + Duration::from_secs(18);
        let mut absent = false;
        let mut checking = false;
        while Instant::now() < deadline {
            let candidates: Vec<_> = enumerate(&mut self.api, models)?
                .into_iter()
                .filter(|e| e.device.model == r.device.model)
                .collect();
            match candidates.as_slice() {
                [] => absent = true,
                [next] if absent => {
                    if next.serial != r.serial
                        || (next.path != r.path && r.serial.as_deref().unwrap_or("").is_empty())
                    {
                        return Err(Msg::Identity);
                    }
                    if !checking {
                        progress(Msg::Verifying);
                        checking = true
                    }
                    if let Ok(id) = next
                        .open(&self.api)
                        .and_then(|h| address(&h, Role::Receiver))
                    {
                        return if id == a {
                            Ok(true)
                        } else {
                            Err(Msg::Mismatch)
                        };
                    }
                }
                [_] => {}
                _ => return Err(Msg::Multiple),
            }
            sleep(Duration::from_millis(if absent { 180 } else { 55 }));
        }
        Err(if interrupted {
            Msg::Interrupted
        } else {
            Msg::Timeout
        })
    }
}

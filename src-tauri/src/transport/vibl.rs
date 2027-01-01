//! A session lives on the existing HID worker. Only its single-use review can start a transfer.
mod receiver;
use crate::{
    config::Model,
    protocol::Report,
    state::Device,
    vfw::{self, Fault, Image, Result, Uid},
};
use hidapi::{BusType, DeviceInfo, HidApi, HidDevice};
use serde::{Deserialize, Serialize};
use std::{
    ffi::CString,
    fs,
    io::Read,
    path::Path,
    sync::atomic::{AtomicBool, Ordering},
    thread::sleep,
    time::{Duration, Instant},
};
use tauri::{AppHandle, Emitter, Manager};

#[derive(Deserialize)]
#[serde(tag = "kind")]
pub enum Request {
    Scan { manual: bool },
    Dismiss,
    Pick { mismatch: bool },
    CheckReceiver { index: usize },
    Jump { index: usize, ticket: Option<u32> },
    Review,
    Confirm { ticket: u32 },
}
#[derive(Clone, Serialize, PartialEq, Eq)]
struct Target {
    name: String,
    ids: String,
    boot: bool,
    receiver: bool,
    #[cfg(debug_assertions)]
    online: bool,
    #[serde(skip)]
    path: CString,
    #[serde(skip)]
    serial: String,
}
#[derive(Serialize)]
pub struct View {
    devices: Vec<Target>,
    uid: Option<String>,
    source: Option<Target>,
    receiver_ticket: Option<u32>,
    file: Option<String>,
    size: usize,
    matched: bool,
    ticket: Option<u32>,
    done: bool,
}
#[derive(Default)]
pub struct Session {
    devices: Vec<Target>,
    boot: Option<Uid>,
    image: Option<Image>,
    approval: vfw::Approval,
    review_rx: Option<receiver::Review>,
    sequence: u32,
    source: Option<Target>,
    #[cfg(debug_assertions)]
    demo_boot: bool,
}
pub struct Context<'a> {
    pub app: &'a AppHandle,
    pub usb: Option<&'a super::hid::Usb>,
    pub models: &'a [Model],
    pub marker: &'a Path,
    pub cancel: &'a AtomicBool,
    pub demo: bool,
}
impl Context<'_> {
    fn progress(&self, phase: &str, percent: u8, keys: &str, count: u8) {
        let _ = self.app.emit(
            "firmware-progress",
            serde_json::json!({"phase":phase,"percent":percent,"keys":keys,"count":count}),
        );
    }
    fn cancelled(&self) -> Result<()> {
        if self.cancel.load(Ordering::Acquire) {
            Err(Fault::Cancelled)
        } else {
            Ok(())
        }
    }
}

fn describe(d: &DeviceInfo, models: &[Model]) -> Option<Target> {
    let usb = matches!(d.bus_type(), BusType::Usb);
    let usage = (d.usage_page(), d.usage());
    let (vid, pid) = (d.vendor_id(), d.product_id());
    let name = d.product_string().unwrap_or_default();
    let serial = d.serial_number().unwrap_or_default();
    let boot = vfw::bootloader(usb, usage, serial);
    let receiver = Device::raw_usb(usb, usage.0, usage.1)
        && !serial.contains("vibl:d4f8159c")
        && vfw::receiver_hint(serial, vid, pid, name, models);
    if !boot && !receiver && !vfw::candidate(usb, usage, serial, vid, pid, name, models) {
        return None;
    }
    Some(Target {
        name: name.into(),
        receiver,
        #[cfg(debug_assertions)]
        online: false,
        ids: format!("{vid:04X}:{pid:04X}"),
        boot,
        path: d.path().into(),
        serial: serial.into(),
    })
}
fn list(api: &mut HidApi, c: &Context) -> Result<Vec<Target>> {
    api.refresh_devices().map_err(|_| Fault::BadReply)?;
    let mut targets: Vec<_> = api
        .device_list()
        .filter_map(|d| describe(d, c.models))
        .collect();
    targets.sort_by(|a, b| b.boot.cmp(&a.boot).then(a.path.cmp(&b.path)));
    if targets.iter().filter(|t| t.boot).count() > 1 {
        return Err(Fault::Multiple);
    }
    Ok(targets)
}
fn open(api: &HidApi, target: &Target, c: &Context) -> Result<HidDevice> {
    let h = api.open_path(&target.path).map_err(|_| Fault::Changed)?;
    let current = h.get_device_info().map_err(|_| Fault::Changed)?;
    if describe(&current, c.models).as_ref() != Some(target) {
        return Err(Fault::Changed);
    }
    Ok(h)
}
fn exchange<const N: usize>(h: &HidDevice, out: &[u8]) -> Result<[u8; N]> {
    // Like the monitor, accept Windows synchronous Ok(0) only with a validated reply.
    match h.write(out) {
        Ok(n) if n == out.len() || (cfg!(windows) && n == 0) => {}
        _ => return Err(Fault::BadReply),
    }
    let mut buf = [0; 66];
    let n = h.read_timeout(&mut buf, 500).map_err(|_| Fault::BadReply)?;
    vfw::report(&buf[..n])
}
fn identify(h: &HidDevice) -> Result<Uid> {
    let version: [u8; 8] = exchange(h, &vfw::vc(0))?;
    if version[0] > 1 {
        return Err(Fault::Unsupported);
    }
    let id: [u8; 8] = exchange(h, &vfw::vc(1))?;
    vfw::boot_id(&version, &id)
}
fn app_query(h: &HidDevice, p: Report) -> Result<Report> {
    let mut out = [0; 33];
    out[1..].copy_from_slice(&p);
    exchange(h, &out)
}
fn vial(h: &HidDevice, code: u8) -> Result<Report> {
    let mut p = [0; 32];
    p[..2].copy_from_slice(&[0xfe, code]);
    let r = app_query(h, p)?;
    if r[0] == 0xff || (code != 6 && r == p) {
        return Err(Fault::BadReply);
    }
    Ok(r)
}
fn unlock(h: &HidDevice, c: &Context) -> Result<()> {
    let status = vial(h, 5)?;
    if status[0] == 1 {
        return Ok(());
    }
    if status[0] != 0 || status[1] > 1 {
        return Err(Fault::UnlockFailed);
    }
    let mut keys = vec![];
    for pair in status[2..].chunks_exact(2) {
        if pair == [255, 255] {
            break;
        }
        if pair.contains(&255) {
            return Err(Fault::UnlockFailed);
        }
        keys.push(format!("R{}C{}", pair[0], pair[1]));
    }
    if keys.is_empty() {
        return Err(Fault::UnlockFailed);
    }
    let labels = keys.join(" + ");
    c.cancelled()?;
    vial(h, 6)?;
    let end = Instant::now() + Duration::from_secs(60);
    while Instant::now() < end {
        sleep(Duration::from_millis(200));
        c.cancelled()?;
        let state = vial(h, 7)?;
        if state[0] == 1 {
            return Ok(());
        }
        if state[0] != 0 || state[1] != 1 {
            break;
        }
        c.progress("fwHold", 0, &labels, state[2]);
    }
    Err(Fault::UnlockFailed)
}
fn jump_keyboard(api: &mut HidApi, c: &Context, selected: &Target) -> Result<Uid> {
    if selected.boot || selected.receiver {
        return Err(Fault::NotWired);
    }
    let h = open(api, selected, c)?;
    let address = vfw::wired(|p| app_query(&h, p))?;
    let id = vfw::app_id(vial(&h, 0)?)?;
    unlock(&h, c)?;
    if vfw::wired(|p| app_query(&h, p))? != address
        || vfw::app_id(vial(&h, 0)?)? != id
        || vial(&h, 5)?[0] != 1
    {
        return Err(Fault::Changed);
    }
    if list(api, c)?.iter().any(|d| d.boot) {
        return Err(Fault::Multiple);
    }
    c.cancelled()?;
    c.progress("fwJumping", 0, "", 0);
    let mut out = [0; 33];
    out[1] = 0x0b;
    // The board can reset before the write completes. Never repeat it.
    let _ = h.write(&out);
    Ok(id)
}
fn await_boot(api: &mut HidApi, c: &Context, selected: &Target, id: Uid) -> Result<Vec<Target>> {
    for _ in 0..50 {
        sleep(Duration::from_millis(200));
        let now = list(api, c)?;
        if !now.contains(selected) {
            if let Some(t) = now.iter().find(|d| d.boot) {
                vfw::check(id, identify(&open(api, t, c)?)?)?;
                return Ok(now);
            }
        }
    }
    Err(Fault::JumpFailed)
}

fn verify(
    api: &mut HidApi,
    c: &Context,
    before: &[Target],
    id: Uid,
    source: Option<&Target>,
) -> Result<Target> {
    for _ in 0..60 {
        sleep(Duration::from_millis(200));
        let now = list(api, c).map_err(|_| Fault::NotVerified)?;
        if now.iter().any(|t| t.boot) {
            continue;
        }
        let mut apps = now.iter().filter(|t| !before.contains(t));
        if let Some(app) = apps.next() {
            if apps.next().is_some() {
                return Err(Fault::NotVerified);
            }
            if source.is_some_and(|old| old.receiver != app.receiver || old.ids != app.ids) {
                return Err(Fault::NotVerified);
            }
            let reply = if app.receiver {
                receiver::verify(api, c, app)
            } else {
                open(api, app, c)
                    .and_then(|h| vial(&h, 0))
                    .and_then(vfw::app_id)
            };
            if let Ok(actual) = reply {
                vfw::check(id, actual).map_err(|_| Fault::NotVerified)?;
                return Ok(app.clone());
            }
            // Do not keep probing a reconnected wireless link after reboot.
            if app.receiver {
                return Err(Fault::NotVerified);
            }
        }
    }
    Err(Fault::NotVerified)
}

// Preserve an interlock across process restarts. In data mode even VC00 would
// be consumed as firmware. Never open a bootloader until the operator has
// explicitly scanned with the old device physically absent.
fn interlock(c: &Context, devices: &[Target], scan: bool) -> Result<()> {
    if c.marker.try_exists().map_err(|_| Fault::FileError)? {
        vfw::check_recovery(scan, devices.iter().any(|d| d.boot))?;
        fs::remove_file(c.marker).map_err(|_| Fault::Recovery)?;
    }
    Ok(())
}
fn transfer(
    api: &mut HidApi,
    c: &Context,
    devices: &[Target],
    file: &Image,
    id: Uid,
    source: Option<&Target>,
) -> Result<Target> {
    vfw::check(file.id(), id)?;
    let target = devices.first().filter(|t| t.boot).ok_or(Fault::NoTarget)?;
    let h = open(api, target, c)?;
    vfw::check(id, identify(&h)?)?;
    if list(api, c)? != devices {
        return Err(Fault::Changed);
    }
    fs::create_dir_all(c.marker.parent().ok_or(Fault::FileError)?).map_err(|_| Fault::FileError)?;
    fs::File::create_new(c.marker)
        .and_then(|f| f.sync_all())
        .map_err(|_| Fault::FileError)?;
    c.progress("fwWriting", 0, "", 0);
    file.send(
        id,
        |p| h.write(p).map_err(|_| Fault::Interrupted),
        |p| c.progress("fwWriting", p, "", 0),
    )?;
    drop(h);
    c.progress("fwVerifying", 100, "", 0);
    let restored = verify(api, c, devices, id, source)?;
    fs::remove_file(c.marker).map_err(|_| Fault::Recovery)?;
    Ok(restored)
}

impl Session {
    pub fn invalidate(&mut self) {
        self.approval.invalidate();
        self.review_rx = None;
    }
    fn view(&self, done: bool) -> View {
        View {
            devices: self.devices.clone(),
            uid: self.boot.map(vfw::hex),
            source: self.source.clone(),
            receiver_ticket: self.review_rx.as_ref().map(|p| p.ticket),
            file: self.image.as_ref().map(|f| f.name.clone()),
            size: self.image.as_ref().map_or(0, Image::size),
            matched: self
                .boot
                .is_some_and(|u| self.image.as_ref().is_some_and(|f| f.id() == u)),
            ticket: self.approval.ticket(),
            done,
        }
    }
    fn review(&mut self) -> Result<()> {
        let image = self.image.as_ref().ok_or(Fault::FileError)?;
        self.approval
            .review(image.id(), self.boot.ok_or(Fault::NoTarget)?)
    }
    fn stage_receiver(&mut self, index: usize, proof: vfw::ReceiverProof) {
        self.sequence = self.sequence.wrapping_add(1);
        self.review_rx = Some(receiver::Review {
            index,
            proof,
            ticket: self.sequence,
            created: Instant::now(),
        });
    }
    pub fn run(&mut self, c: &Context, r: Request) -> Result<View> {
        let staged = self.review_rx.take();
        let proof = if let Request::Jump { index, ticket } = r {
            let target = self.devices.get(index).ok_or(Fault::Changed)?;
            if target.boot || self.boot.is_some() {
                return Err(Fault::Changed);
            }
            if target.receiver {
                let previous = staged
                    .filter(|p| {
                        p.index == index
                            && Some(p.ticket) == ticket
                            && p.created.elapsed() < Duration::from_secs(60)
                    })
                    .ok_or(Fault::Changed)?;
                Some(previous.proof)
            } else {
                None
            }
        } else {
            None
        };
        if let Request::Confirm { ticket } = r {
            self.approval.consume(ticket)?;
        } else {
            self.invalidate()
        }
        if matches!(r, Request::Dismiss) {
            return Ok(self.view(false));
        }
        #[cfg(debug_assertions)]
        if c.demo {
            return self.simulate(c, r, proof);
        }
        if c.demo {
            return Err(Fault::Busy);
        }
        let mut api = HidApi::new().map_err(|_| Fault::BadReply)?;
        if let Request::Pick { mismatch } = r {
            if mismatch {
                return Err(Fault::FileError);
            }
            self.image = None;
            self.image = Some(pick(c.app)?);
        }
        let mut devices = list(&mut api, c)?;
        interlock(c, &devices, matches!(r, Request::Scan { manual: true }))?;
        if !matches!(r, Request::Scan { .. } | Request::Pick { .. }) && devices != self.devices {
            return Err(Fault::Changed);
        }
        let mut entered = None;
        match r {
            Request::CheckReceiver { index } => {
                if devices.iter().any(|d| d.boot) {
                    return Err(Fault::Multiple);
                }
                let target = devices
                    .get(index)
                    .filter(|d| d.receiver)
                    .ok_or(Fault::NotWired)?;
                let proof = receiver::inspect(&mut api, c, target)?;
                self.stage_receiver(index, proof);
            }
            Request::Jump { index, .. } => {
                if devices.iter().any(|d| d.boot) {
                    return Err(Fault::Multiple);
                }
                let selected = devices.get(index).ok_or(Fault::NoTarget)?.clone();
                let id = if selected.receiver {
                    let checked = proof.ok_or(Fault::Changed)?;
                    receiver::enter(&mut api, c, &selected, checked)?;
                    c.progress("fwJumping", 0, "", 0);
                    checked.uid
                } else {
                    jump_keyboard(&mut api, c, &selected)?
                };
                devices = await_boot(&mut api, c, &selected, id)?;
                entered = Some((selected, id));
            }
            Request::Confirm { .. } => {
                let image = self.image.take().ok_or(Fault::FileError)?;
                let id = self.boot.take().ok_or(Fault::NoTarget)?;
                let source = self.source.take();
                let restored = transfer(&mut api, c, &devices, &image, id, source.as_ref())?;
                self.devices = vec![restored];
                return Ok(self.view(true));
            }
            _ => {}
        }
        let current = if let Some(d) = devices.first().filter(|d| d.boot) {
            Some(identify(&open(&api, d, c)?)?)
        } else {
            None
        };
        if matches!(r, Request::Review) && current != self.boot {
            return Err(Fault::Changed);
        }
        if let Some((source, id)) = entered {
            vfw::check(id, current.ok_or(Fault::Changed)?)?;
            self.source = Some(source);
        } else if current != self.boot || self.devices.first() != devices.first() {
            self.source = None;
        }
        self.devices = devices;
        self.boot = current;
        if matches!(r, Request::Review) {
            self.review()?
        }
        Ok(self.view(false))
    }
    #[cfg(debug_assertions)]
    fn simulate(
        &mut self,
        c: &Context,
        r: Request,
        proof: Option<vfw::ReceiverProof>,
    ) -> Result<View> {
        use crate::protocol::Command;
        const KEY: Uid = [0x58, 0x4c, 0x91, 0x82, 0x8b, 1, 2, 0x84];
        let demo = |name: &str, ids: &str, receiver: bool, online: bool, boot: bool| Target {
            name: name.into(),
            ids: ids.into(),
            receiver,
            online,
            boot,
            path: CString::default(),
            serial: String::new(),
        };
        let probe = |target: &Target| {
            vfw::receiver_probe(&target.ids, 1, None, |p| {
                let mut reply = [0; 32];
                if p == Command::Receiver.packet() {
                    reply[..8].fill(5)
                } else if p == Command::Battery.packet() {
                    if target.online {
                        reply[0] = 84
                    } else {
                        reply = p
                    }
                } else if p[..2] == [0xfe, 0] {
                    reply[0] = 6;
                    reply[4..12].copy_from_slice(&vfw::RX820)
                } else {
                    return Err(Fault::BadReply);
                }
                Ok(reply)
            })
        };

        match r {
            Request::CheckReceiver { index } => {
                let d = self
                    .devices
                    .get(index)
                    .filter(|d| d.receiver)
                    .ok_or(Fault::Changed)?;
                let checked = probe(d)?;
                self.stage_receiver(index, checked);
            }
            Request::Jump { index, .. } => {
                let d = self.devices.get(index).ok_or(Fault::Changed)?.clone();
                if d.receiver {
                    proof.ok_or(Fault::Changed)?.jump(probe(&d), None, |_| {})?;
                } else {
                    for i in (0..=10).rev() {
                        c.cancelled()?;
                        c.progress("fwHold", 0, "R0C0 + R0C1", i);
                        sleep(Duration::from_millis(200));
                    }
                }
                c.progress("fwJumping", 0, "", 0);
                sleep(Duration::from_millis(550));
                self.source = Some(d);
                self.demo_boot = true;
            }
            Request::Pick { mismatch } => {
                let id = if mismatch {
                    [5; 8]
                } else {
                    self.boot.unwrap_or(KEY)
                };
                let mut image = Image::demo(id)?;
                if id == vfw::RX820 {
                    image.name = "HMC-RX-52820-demo.vfw".into()
                }
                self.image = Some(image);
            }
            Request::Review => self.review()?,
            Request::Confirm { .. } => {
                let image = self.image.take().ok_or(Fault::FileError)?;
                image.send(
                    self.boot.ok_or(Fault::NoTarget)?,
                    |_| Ok(65),
                    |p| {
                        c.progress("fwWriting", p, "", 0);
                        sleep(Duration::from_millis(22));
                    },
                )?;
                c.progress("fwVerifying", 100, "", 0);
                sleep(Duration::from_millis(800));
                self.demo_boot = false;
                self.boot = None;
                self.devices = vec![self.source.take().ok_or(Fault::Changed)?];
                return Ok(self.view(true));
            }
            Request::Scan { .. } | Request::Dismiss => {}
        }
        let receiver = self.source.as_ref().is_some_and(|d| d.receiver);
        self.devices = if self.demo_boot {
            vec![demo(
                if receiver { "HMC vibl" } else { "Kraze65 vibl" },
                if receiver { "584C:0020" } else { "584C:65A5" },
                false,
                false,
                true,
            )]
        } else {
            vec![
                demo("Kraze65", "584C:65A5", false, false, false),
                demo("X80", "584C:8021", true, true, false),
                demo("HMC", "584C:0020", true, false, false),
            ]
        };
        self.boot = self
            .demo_boot
            .then_some(if receiver { vfw::RX820 } else { KEY });
        Ok(self.view(false))
    }
}

fn pick(app: &AppHandle) -> Result<Image> {
    let path = dialog(app)?;
    if !path
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("vfw"))
    {
        return Err(Fault::BadMagic);
    }
    let mut bytes = Vec::new();
    let file = fs::File::open(&path).map_err(|_| Fault::FileError)?;
    file.take(vfw::MAX_FILE as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| Fault::FileError)?;
    let name = path
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or(Fault::FileError)?;
    Image::parse(name.into(), bytes)
}

#[cfg(windows)]
fn dialog(app: &AppHandle) -> Result<std::path::PathBuf> {
    use std::{ffi::OsString, os::windows::ffi::OsStringExt};
    #[repr(C)]
    struct OpenFileName {
        size: u32,
        owner: isize,
        instance: isize,
        filter: *const u16,
        custom: *mut u16,
        max_custom: u32,
        filter_index: u32,
        file: *mut u16,
        max_file: u32,
        title: *mut u16,
        max_title: u32,
        initial_dir: *const u16,
        caption: *const u16,
        flags: u32,
        offset: u16,
        extension: u16,
        default_ext: *const u16,
        data: isize,
        hook: usize,
        template: *const u16,
        reserved: usize,
        reserved_size: u32,
        flags_ex: u32,
    }
    #[link(name = "comdlg32")]
    extern "system" {
        fn GetOpenFileNameW(o: *mut OpenFileName) -> i32;
        fn CommDlgExtendedError() -> u32;
    }
    let mut file = vec![0u16; 32768];
    let filter: Vec<u16> = "Vial Firmware (*.vfw)\0*.vfw\0\0".encode_utf16().collect();
    let mut o: OpenFileName = unsafe { std::mem::zeroed() };
    o.size = std::mem::size_of::<OpenFileName>() as u32;
    o.owner = app
        .get_webview_window("main")
        .ok_or(Fault::FileError)?
        .hwnd()
        .map_err(|_| Fault::FileError)?
        .0 as isize;
    o.filter = filter.as_ptr();
    o.filter_index = 1;
    o.file = file.as_mut_ptr();
    o.max_file = file.len() as u32;
    o.flags = 0x80000 | 0x1000 | 0x800 | 8 | 4;
    // The dialog is modal. Both UTF-16 buffers live through the synchronous call.
    if unsafe { GetOpenFileNameW(&mut o) } == 0 {
        return Err(if unsafe { CommDlgExtendedError() } == 0 {
            Fault::Cancelled
        } else {
            Fault::FileError
        });
    }
    let end = file.iter().position(|&v| v == 0).ok_or(Fault::FileError)?;
    Ok(OsString::from_wide(&file[..end]).into())
}
#[cfg(not(windows))]
fn dialog(_: &AppHandle) -> Result<std::path::PathBuf> {
    Err(Fault::NoPicker)
}

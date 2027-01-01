//! The RF router can change between packets. A local F2 or a silent F3
//! cannot by itself identify the code that is handling Vial commands.
use super::{app_query, list, open, unlock, vial, Context, Target};
use crate::{
    protocol::{RadioSample, RssiLog},
    state::Device,
    vfw::{self, Fault, ReceiverProof, Result},
};
use hidapi::{BusType, HidApi, HidDevice};
use std::time::{Duration, Instant};

pub(super) struct Review {
    pub index: usize,
    pub proof: ReceiverProof,
    pub created: Instant,
    pub ticket: u32,
}

// Count every matching USB Raw HID collection, even if its serial is missing
// or its product string differs from the one in the picker.
fn count(api: &HidApi, t: &Target) -> usize {
    api.device_list()
        .filter(|d| {
            Device::raw_usb(
                matches!(d.bus_type(), BusType::Usb),
                d.usage_page(),
                d.usage(),
            ) && format!("{:04X}:{:04X}", d.vendor_id(), d.product_id()) == t.ids
        })
        .count()
}

struct Radio {
    console: Option<HidDevice>,
    log: RssiLog,
    sample: Option<RadioSample>,
}
impl Radio {
    fn new(api: &HidApi, c: &Context, t: &Target) -> Result<Self> {
        vfw::require_single(count(api, t))?;
        let raw = api
            .device_list()
            .find(|d| d.path() == t.path.as_c_str())
            .ok_or(Fault::Changed)?;
        vfw::check_radio(c.usb.and_then(|usb| usb.last_console(raw)))?;
        let mut consoles = api.device_list().filter(|d| {
            matches!(d.bus_type(), BusType::Usb)
                && d.usage_page() == 0xff31
                && d.usage() == 0x74
                && d.vendor_id() == raw.vendor_id()
                && d.product_id() == raw.product_id()
        });
        let console = if let Some(d) = consoles.next() {
            if consoles.next().is_some() || d.serial_number() != raw.serial_number() {
                return Err(Fault::RxUnknown);
            }
            Some(api.open_path(d.path()).map_err(|_| Fault::RxUnknown)?)
        } else {
            None
        };
        let mut radio = Self {
            console,
            log: Default::default(),
            sample: None,
        };
        // Older receivers can expose a Console with no RSSI logging at all.
        // Never convert its silence to connected=0.
        let wait = if matches!(t.ids.as_str(), "0833:0220" | "584C:8021" | "584C:6721") {
            0
        } else {
            2300
        };
        radio.read(wait)?;
        Ok(radio)
    }
    fn read(&mut self, ms: u64) -> Result<Option<RadioSample>> {
        let Some(h) = &self.console else {
            return Ok(None);
        };
        let deadline = Instant::now() + Duration::from_millis(ms);
        let mut buf = [0; 64];
        for _ in 0..128 {
            let timeout = if self.sample.is_some() {
                0
            } else {
                deadline
                    .saturating_duration_since(Instant::now())
                    .as_millis() as i32
            };
            let n = h
                .read_timeout(&mut buf, timeout)
                .map_err(|_| Fault::RxUnknown)?;
            if n == 0 {
                return Ok(self.sample);
            }
            self.log.feed(&buf[..n], |s| self.sample = Some(s));
            vfw::check_radio(self.sample)?;
        }
        Err(Fault::RxUnknown)
    }
}

fn probe(api: &HidApi, t: &Target, h: &HidDevice, radio: &mut Radio) -> Result<ReceiverProof> {
    vfw::receiver_probe(&t.ids, count(api, t), radio.read(0)?, |p| app_query(h, p))
}

pub(super) fn inspect(api: &mut HidApi, c: &Context, t: &Target) -> Result<ReceiverProof> {
    let mut radio = Radio::new(api, c, t)?;
    let h = open(api, t, c)?;
    let first = probe(api, t, &h, &mut radio)?;
    // Stock dongle FE05 reports unlocked. Only secure builds need FE06/07.
    unlock(&h, c)?;
    if list(api, c)?.iter().any(|d| d.boot) {
        return Err(Fault::Multiple);
    }
    first.recheck(probe(api, t, &h, &mut radio)?)?;
    radio.read(0)?;
    Ok(first)
}

pub(super) fn enter(api: &mut HidApi, c: &Context, t: &Target, proof: ReceiverProof) -> Result<()> {
    let mut radio = Radio::new(api, c, t)?;
    let h = open(api, t, c)?;
    proof.recheck(probe(api, t, &h, &mut radio)?)?;
    if vial(&h, 5)?[..2] != [1, 0] {
        return Err(Fault::UnlockFailed);
    }
    let devices = list(api, c)?;
    if devices.iter().any(|d| d.boot) || !devices.contains(t) {
        return Err(Fault::Changed);
    }
    c.cancelled()?;
    let current = probe(api, t, &h, &mut radio);
    proof.jump(current, radio.read(0)?, |out| {
        let _ = h.write(out);
    })
}

pub(super) fn verify(api: &HidApi, c: &Context, t: &Target) -> Result<vfw::Uid> {
    let mut radio = Radio::new(api, c, t)?;
    let h = open(api, t, c)?;
    Ok(probe(api, t, &h, &mut radio)?.uid)
}

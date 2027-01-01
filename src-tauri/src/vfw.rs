//! Host-side safety checks and packet layouts for Vial firmware updates.
use crate::{
    config::{Model, Role},
    protocol::{Command, RadioSample, Report},
    state::Device,
};
use serde::Serialize;
use sha2::{Digest, Sha256};

pub type Uid = [u8; 8];
pub type Result<T> = std::result::Result<T, Fault>;
#[derive(Clone, Copy, Debug, Serialize, PartialEq, Eq)]
pub enum Fault {
    BadMagic,
    BadLength,
    BadUid,
    BadHash,
    Mismatch,
    NoTarget,
    Multiple,
    Unsupported,
    NotWired,
    DuplicateRx,
    RadioActive,
    RxUnknown,
    UnlockFailed,
    JumpFailed,
    FileError,
    Cancelled,
    Interrupted,
    NotVerified,
    Busy,
    Changed,
    BadReply,
    Recovery,
    NoPicker,
}
/// A review belongs to one worker session. Any intervening request or hotplug
/// invalidates it. Even a failed confirmation consumes its ticket.
#[derive(Default)]
pub struct Approval {
    sequence: u32,
    ticket: Option<u32>,
}
impl Approval {
    pub fn review(&mut self, file: Uid, target: Uid) -> Result<()> {
        self.ticket = None;
        check(file, target)?;
        self.sequence = self.sequence.wrapping_add(1);
        self.ticket = Some(self.sequence);
        Ok(())
    }
    pub fn ticket(&self) -> Option<u32> {
        self.ticket
    }
    pub fn invalidate(&mut self) {
        self.ticket = None;
    }
    pub fn consume(&mut self, ticket: u32) -> Result<()> {
        if self.ticket.take() == Some(ticket) {
            Ok(())
        } else {
            Err(Fault::Changed)
        }
    }
}

pub fn check_recovery(manual: bool, boot_present: bool) -> Result<()> {
    if !manual || boot_present {
        Err(Fault::Recovery)
    } else {
        Ok(())
    }
}

pub const MAX_FILE: usize = 64 + 64 * u16::MAX as usize;

pub fn uid(bytes: Uid) -> Result<Uid> {
    if bytes == [0; 8] || bytes == [255; 8] {
        Err(Fault::BadUid)
    } else {
        Ok(bytes)
    }
}
pub fn check(expected: Uid, actual: Uid) -> Result<()> {
    if uid(expected)? != uid(actual)? {
        Err(Fault::Mismatch)
    } else {
        Ok(())
    }
}
pub fn hex(id: Uid) -> String {
    format!("{:016X}", u64::from_be_bytes(id))
}

#[derive(Debug)]
pub struct Image {
    bytes: Vec<u8>,
    pub name: String,
}
impl Image {
    pub fn parse(name: String, bytes: Vec<u8>) -> Result<Self> {
        if !(65..=MAX_FILE).contains(&bytes.len()) {
            return Err(Fault::BadLength);
        }
        if !matches!(&bytes[..8], b"VIALFW00" | b"VIALFW01") {
            return Err(Fault::BadMagic);
        }
        uid(bytes[8..16].try_into().unwrap())?;
        if Sha256::digest(&bytes[64..])[..] != bytes[32..64] {
            return Err(Fault::BadHash);
        }
        Ok(Self { bytes, name })
    }
    pub fn id(&self) -> Uid {
        self.bytes[8..16].try_into().unwrap()
    }
    pub fn size(&self) -> usize {
        self.bytes.len()
    }

    #[cfg(debug_assertions)]
    pub fn demo(id: Uid) -> Result<Self> {
        let mut bytes = vec![0; 64 + 122880];
        bytes[..8].copy_from_slice(b"VIALFW01");
        bytes[8..16].copy_from_slice(&id);
        let digest = Sha256::digest(&bytes[64..]);
        bytes[32..64].copy_from_slice(&digest);
        Self::parse("Kraze65-demo.vfw".into(), bytes)
    }

    // No ACK exists. A short/failed write terminates the stream, even for VC02/03.
    pub fn send(
        &self,
        target: Uid,
        mut write: impl FnMut(&[u8; 65]) -> Result<usize>,
        mut progress: impl FnMut(u8),
    ) -> Result<()> {
        check(self.id(), target)?;
        let blocks = self.bytes[64..].chunks(64);
        let count = blocks.len() as u16;
        let mut start = vc(2);
        start[4..6].copy_from_slice(&count.to_le_bytes());
        let mut send = |p: &[u8; 65]| match write(p) {
            Ok(65) => Ok(()),
            _ => Err(Fault::Interrupted),
        };
        send(&start)?;
        let mut last = 0;
        for (i, block) in blocks.enumerate() {
            let mut data = [0; 65];
            data[1..=block.len()].copy_from_slice(block);
            send(&data)?;
            let percent = ((i + 1) * 100 / count as usize) as u8;
            if percent != last {
                progress(percent);
                last = percent;
            }
        }
        send(&vc(3))
    }
}

pub fn vc(code: u8) -> [u8; 65] {
    let mut packet = [0; 65];
    packet[1..4].copy_from_slice(&[0x56, 0x43, code]);
    packet
}
pub fn report<const N: usize>(bytes: &[u8]) -> Result<[u8; N]> {
    let raw = match bytes {
        [0, data @ ..] if data.len() == N => data,
        _ => bytes,
    };
    raw.try_into().map_err(|_| Fault::BadReply)
}
pub fn boot_id(version: &[u8], identity: &[u8]) -> Result<Uid> {
    if report::<8>(version)?[0] > 1 {
        return Err(Fault::Unsupported);
    }
    let id = report::<8>(identity)?;
    if id == vc(1)[1..9] || id == vc(0)[1..9] {
        return Err(Fault::BadReply);
    }
    uid(id)
}
pub fn app_id(p: Report) -> Result<Uid> {
    if p[0] == 0xff || p[..2] == [0xfe, 0] || u32::from_le_bytes(p[..4].try_into().unwrap()) == 0 {
        return Err(Fault::BadReply);
    }
    uid(p[4..12].try_into().unwrap())
}

pub fn bootloader(usb: bool, usage: (u16, u16), serial: &str) -> bool {
    usb && usage == (0xff00, 1) && serial.contains("vibl:d4f8159c")
}

// A role hint controls the UI and the choice of guard, never permission to jump.
pub fn receiver_hint(serial: &str, vid: u16, pid: u16, name: &str, models: &[Model]) -> bool {
    serial.contains("lgstudio:dongle")
        || (vid, pid) == (0x0833, 0x0220)
        || models.iter().any(|m| {
            m.role == Role::Receiver
                && m.vid == format!("{vid:04X}")
                && m.pid == format!("{pid:04X}")
        })
        || Device::candidate(&[], String::new(), vid, pid, Some(name))
            .model
            .role
            == Role::Receiver
}

pub fn candidate(
    usb: bool,
    usage: (u16, u16),
    serial: &str,
    vid: u16,
    pid: u16,
    name: &str,
    models: &[Model],
) -> bool {
    Device::raw_usb(usb, usage.0, usage.1)
        && serial.contains("vial:f64c2b3c")
        && !serial.contains("vibl:d4f8159c")
        && !receiver_hint(serial, vid, pid, name, models)
}

pub const RX820: Uid = 0x584C91828B020082_u64.to_be_bytes();
pub const RX833: Uid = 0x584C91828B020083_u64.to_be_bytes();
pub fn require_single(count: usize) -> Result<()> {
    match count {
        1 => Ok(()),
        0 => Err(Fault::Changed),
        _ => Err(Fault::DuplicateRx),
    }
}

pub fn check_radio(sample: Option<RadioSample>) -> Result<()> {
    match sample {
        Some(
            RadioSample::Packet(_)
            | RadioSample::Quiet {
                connected: Some(true),
            },
        ) => Err(Fault::RadioActive),
        _ => Ok(()),
    }
}

// The legacy dongle and an old keyboard share an application UID. Compare
// their live Vial definition, not the digest of the image the user selected.
fn legacy_definition(query: &mut impl FnMut(Report) -> Result<Report>) -> Result<()> {
    let mut p = [0; 32];
    p[..2].copy_from_slice(&[0xfe, 1]);
    let size = query(p)?;
    if size[..4] != 188u32.to_le_bytes() {
        return Err(Fault::RxUnknown);
    }
    p[1] = 2;
    let mut hash = Sha256::new();
    for page in 0u16..6 {
        p[2..4].copy_from_slice(&page.to_le_bytes());
        let reply = query(p)?;
        hash.update(&reply[..if page == 5 { 28 } else { 32 }]);
    }
    if hash.finalize()[..]
        != [
            0xe8, 0x33, 0x27, 0x8f, 0x77, 0xac, 0x62, 0xcf, 0xb1, 0x70, 0xce, 0x9a, 0x9a, 0xa6,
            0x0b, 0x83, 0x26, 0x57, 0x3a, 0x09, 0x37, 0xdc, 0x6b, 0x04, 0xfa, 0x4d, 0x8d, 0xc5,
            0x3d, 0x44, 0xe1, 0x34,
        ]
    {
        return Err(Fault::RxUnknown);
    }
    Ok(())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ReceiverProof {
    pub uid: Uid,
    address: [u8; 8],
}

pub fn receiver_probe(
    ids: &str,
    count: usize,
    sample: Option<RadioSample>,
    mut query: impl FnMut(Report) -> Result<Report>,
) -> Result<ReceiverProof> {
    require_single(count)?;
    check_radio(sample)?;
    let binding = query(Command::Receiver.packet())?;
    let Some(crate::protocol::Reply::Id(address)) = Command::Receiver.reply(&binding) else {
        return Err(Fault::RxUnknown);
    };
    if binding[..2] == [0xff, 0xf2] && binding[2..] == [0; 30] {
        return Err(Fault::RxUnknown);
    }
    // No timeout, malformed reply or unrelated report can authorize a jump.
    let request = Command::Battery.packet();
    let battery = query(request).map_err(|_| Fault::RxUnknown)?;
    if Command::Battery.reply(&battery).is_some() {
        return Err(Fault::RadioActive);
    }
    if battery != request {
        return Err(Fault::RxUnknown);
    }
    let mut p = [0; 32];
    p[0] = 0xfe;
    let id = app_id(query(p)?)?;
    let quiet = matches!(
        sample,
        Some(RadioSample::Quiet {
            connected: Some(false)
        })
    );
    match (ids, id) {
        (_, [0x58, 0x4c, 0x91, 0x82, 0x8b, 1, _, _]) => return Err(Fault::RxUnknown),
        ("584C:0020" | "584C:6721" | "584C:8021", RX820) => {}
        ("584C:0020", RX833) if quiet => {}
        ("0833:0220", _) => legacy_definition(&mut query)?,
        ("584C:0020" | "584C:6721" | "584C:8021", _) => return Err(Fault::RxUnknown),
        _ if quiet => {}
        _ => return Err(Fault::RxUnknown),
    }
    Ok(ReceiverProof { uid: id, address })
}

impl ReceiverProof {
    pub fn recheck(self, other: Self) -> Result<()> {
        if self == other {
            Ok(())
        } else {
            Err(Fault::Changed)
        }
    }
    // This is the only receiver jump writer. The last check and write share
    // the same open handle. No UI roundtrip or retries between them.
    pub fn jump(
        self,
        current: Result<Self>,
        latest: Option<RadioSample>,
        write: impl FnOnce(&[u8; 33]),
    ) -> Result<()> {
        self.recheck(current?)?;
        check_radio(latest)?;
        let mut p = [0; 33];
        p[1] = 0x0b;
        write(&p);
        Ok(())
    }
}

// A forwarded F0 alone is never sufficient. Reject local F2 addresses, including
// addresses starting with FF, and fail closed for missing or ambiguous replies.
pub fn wired(mut request: impl FnMut(Report) -> Result<Report>) -> Result<Uid> {
    let f2 = Command::Receiver.packet();
    let response = request(f2).map_err(|_| Fault::NotWired)?;
    let mut unsupported = f2;
    unsupported[0] = 0xff;
    if response != f2 && response != unsupported {
        return Err(Fault::NotWired);
    }
    let address = request(Command::Keyboard.packet()).map_err(|_| Fault::NotWired)?;
    if address[0] == 0xff || Command::Keyboard.reply(&address).is_none() {
        return Err(Fault::NotWired);
    }
    Ok(address[..8].try_into().unwrap())
}

#[cfg(test)]
mod tests {
    use super::*;
    fn sample(len: usize) -> Vec<u8> {
        let mut b = vec![0; 64 + len];
        b[..8].copy_from_slice(b"VIALFW00");
        b[8..16].copy_from_slice(&[3; 8]);
        b[64..].fill(0xab);
        let digest = Sha256::digest(&b[64..]);
        b[32..64].copy_from_slice(&digest);
        b
    }
    fn parse(b: Vec<u8>) -> Result<Image> {
        Image::parse("test.vfw".into(), b)
    }
    #[test]
    fn validate_container_before_padding() {
        let mut b = sample(3);
        // Published SHA-256 test vector for "abc".
        b[64..].copy_from_slice(b"abc");
        b[32..64].copy_from_slice(&[
            0xba, 0x78, 0x16, 0xbf, 0x8f, 0x01, 0xcf, 0xea, 0x41, 0x41, 0x40, 0xde, 0x5d, 0xae,
            0x22, 0x23, 0xb0, 0x03, 0x61, 0xa3, 0x96, 0x17, 0x7a, 0x9c, 0xb4, 0x10, 0xff, 0x61,
            0xf2, 0x00, 0x15, 0xad,
        ]);
        assert_eq!(parse(b.clone()).unwrap().id(), [3; 8]);
        b[7] = b'1';
        parse(b.clone()).unwrap();
        for n in [0, 63, 64, MAX_FILE + 1] {
            assert_eq!(parse(vec![0; n]).unwrap_err(), Fault::BadLength)
        }
        for (offset, error) in [
            (0, Fault::BadMagic),
            (32, Fault::BadHash),
            (66, Fault::BadHash),
        ] {
            let mut bad = b.clone();
            bad[offset] ^= 1;
            assert_eq!(parse(bad).unwrap_err(), error);
        }
        for x in [0, 255] {
            b[8..16].fill(x);
            assert_eq!(parse(b.clone()).unwrap_err(), Fault::BadUid)
        }
        parse(sample(MAX_FILE - 64)).unwrap();
    }
    #[test]
    fn enforce_identity_and_stop_on_first_short_write() {
        let image = parse(sample(64 * 256 + 1)).unwrap();
        let mut packets = vec![];
        let mut collect = |p: &[u8; 65]| {
            packets.push(*p);
            Ok(65)
        };
        assert_eq!(
            image.send([4; 8], &mut collect, |_| {}),
            Err(Fault::Mismatch)
        );
        image.send([3; 8], collect, |_| {}).unwrap();
        assert_eq!(packets.len(), 259);
        assert_eq!(packets[0][..6], [0, 0x56, 0x43, 2, 1, 1]);
        assert_eq!(packets[1][1..], [0xab; 64]);
        assert_eq!(packets[257][..2], [0, 0xab]);
        assert_eq!(packets[257][2..], [0; 63]);
        assert_eq!(packets[258], vc(3));
        for fail in [1, 2, 259] {
            let mut calls = 0;
            assert_eq!(
                image.send(
                    [3; 8],
                    |_| {
                        calls += 1;
                        Ok(if calls == fail { 64 } else { 65 })
                    },
                    |_| {}
                ),
                Err(Fault::Interrupted)
            );
            assert_eq!(calls, fail)
        }
    }
    #[test]
    fn only_exact_boot_reports() {
        let serial = "test vibl:d4f8159c";
        assert!(bootloader(true, (0xff00, 1), serial));
        assert!(!bootloader(false, (0xff00, 1), serial));
        assert!(!bootloader(true, (0xff60, 0x61), serial));
        assert!(!bootloader(true, (0xff00, 1), "vial:f64c2b3c"));
        let mut application = [0; 32];
        application[0] = 6;
        application[4..12].copy_from_slice(&[8, 7, 6, 5, 4, 3, 2, 1]);
        assert_eq!(app_id(application).unwrap(), [8, 7, 6, 5, 4, 3, 2, 1]);
        for v in [0, 1] {
            assert_eq!(
                boot_id(&[v; 8], &[0, 1, 2, 3, 4, 5, 6, 7, 8]).unwrap(),
                [1, 2, 3, 4, 5, 6, 7, 8]
            )
        }
        assert_eq!(boot_id(&[2; 8], &[1; 8]), Err(Fault::Unsupported));
        for bad in [
            &[1; 7][..],
            &[1; 9],
            &[0; 8],
            &[255; 8],
            &vc(1)[1..9],
            &vc(1)[1..],
        ] {
            assert!(boot_id(&[1; 8], bad).is_err())
        }
    }
    #[test]
    fn active_or_ambiguous_receiver_cannot_write_jump() {
        let echo = Command::Battery.packet();
        let good = probe_rx(1, None, Ok(echo), RX820).unwrap();
        let mut battery = [0; 32];
        for level in [0, 1, 84, 100] {
            battery[0] = level;
            let result = probe_rx(1, None, Ok(battery), RX820);
            assert_eq!(result, Err(Fault::RadioActive));
            assert!(good
                .jump(result, None, |_| panic!("forwarded jump"))
                .is_err());
        }
        for sample in [
            RadioSample::Packet(-62),
            RadioSample::Quiet {
                connected: Some(true),
            },
        ] {
            let result = receiver_probe("584C:0020", 1, Some(sample), |_| {
                panic!("queried despite active console")
            });
            assert_eq!(result, Err(Fault::RadioActive));
            assert!(good
                .jump(Ok(good), Some(sample), |_| panic!("late reconnect"))
                .is_err());
        }
        for blocked in [
            probe_rx(2, None, Ok(echo), RX820),
            probe_rx(0, None, Ok(echo), RX820),
            probe_rx(1, None, Err(Fault::BadReply), RX820),
            probe_rx(1, None, Ok([255; 32]), RX820),
            probe_rx(1, None, Ok(echo), [1; 8]),
            probe_rx(1, None, Ok(echo), RX833),
            Ok(ReceiverProof {
                address: [6; 8],
                ..good
            }),
        ] {
            assert!(good
                .jump(blocked, None, |_| panic!("unverified jump"))
                .is_err());
        }
    }

    fn probe_rx(
        n: usize,
        radio: Option<RadioSample>,
        battery: Result<Report>,
        id: Uid,
    ) -> Result<ReceiverProof> {
        receiver_probe("584C:0020", n, radio, |p| {
            let mut r = [0; 32];
            match &p[..2] {
                [0xfe, 0xf2] => r[..8].fill(5),
                [0xfe, 0xf3] => return battery,
                [0xfe, 0] => {
                    r[0] = 6;
                    r[4..12].copy_from_slice(&id)
                }
                _ => panic!("unexpected command"),
            }
            Ok(r)
        })
    }
    #[test]
    fn disconnected_receiver_jump_and_uid_checked_flash() {
        let quiet = Some(RadioSample::Quiet {
            connected: Some(false),
        });
        let echo = Ok(Command::Battery.packet());
        for (id, evidence) in [(RX820, None), (RX833, quiet)] {
            let proof = probe_rx(1, evidence, echo, id).unwrap();
            let mut jumps = vec![];
            proof
                .jump(probe_rx(1, evidence, echo, id), evidence, |p| {
                    jumps.push(*p)
                })
                .unwrap();
            let mut expected = [0; 33];
            expected[1] = 0x0b;
            assert_eq!(jumps, [expected]);
            let mut bytes = sample(65);
            bytes[8..16].copy_from_slice(&id);
            let file = parse(bytes).unwrap();
            let wrong = if id == RX820 { RX833 } else { RX820 };
            assert_eq!(
                file.send(wrong, |_| panic!("wrong chip"), |_| {}),
                Err(Fault::Mismatch)
            );
            let mut frames = vec![];
            file.send(
                proof.uid,
                |p| {
                    frames.push(*p);
                    Ok(65)
                },
                |_| {},
            )
            .unwrap();
            assert_eq!(frames.len(), 4);
            assert_eq!(&frames[0][..6], &[0, 0x56, 0x43, 2, 2, 0]);
            assert_eq!(frames[3], vc(3));
        }
    }
    #[test]
    fn review_is_one_shot_and_recovery_requires_explicit_absence() {
        let mut a = Approval::default();
        assert_eq!(a.review([1; 8], [2; 8]), Err(Fault::Mismatch));
        assert_eq!(a.ticket(), None);
        a.review([1; 8], [1; 8]).unwrap();
        let stale = a.ticket().unwrap();
        a.invalidate();
        assert_eq!(a.consume(stale), Err(Fault::Changed));
        a.review([1; 8], [1; 8]).unwrap();
        let current = a.ticket().unwrap();
        assert_ne!(current, stale);
        a.consume(current).unwrap();
        assert_eq!(a.consume(current), Err(Fault::Changed));
        assert!(check_recovery(true, true).is_err());
        assert!(check_recovery(false, false).is_err());
        assert!(check_recovery(true, false).is_ok());
    }

    #[test]
    fn firmware_copy_covers_all_failures_and_stages() {
        let dict = include_str!("../../ui/i18n.mjs");
        let cases = include_str!("vfw.rs")
            .split_once("pub enum Fault {")
            .unwrap()
            .1
            .split_once('}')
            .unwrap()
            .0;
        let keys = cases
            .split(',')
            .map(str::trim)
            .filter(|k| !k.is_empty())
            .chain([
                "fwTitle",
                "fwHold",
                "fwRisk",
                "fwEnter",
                "fwConfirm",
                "fwWriting",
                "fwVerifying",
                "fwMatched",
                "fwDone",
                "fwReceiver",
                "fwCheckLink",
                "fwLinked",
                "fwDetached",
                "fwDisconnect",
                "fwRxHeading",
                "fwRxWarning",
                "receiver",
                "keyboard",
            ]);
        for key in keys {
            let prefix = format!("{key}: ");
            let line = dict
                .lines()
                .find(|s| s.trim().starts_with(&prefix))
                .unwrap_or_else(|| panic!("missing {key}"));
            assert!(
                line.contains("zh: \"") && line.contains("en: \"") && !line.contains("\"\""),
                "{key}"
            );
        }
    }
    #[test]
    fn receiver_never_enters_the_keyboard_path() {
        assert!(receiver_hint("lgstudio:dongle", 1, 1, "USB", &[]));
        assert!(!candidate(
            true,
            (0xff60, 0x61),
            "vial:f64c2b3c lgstudio:dongle",
            1,
            1,
            "USB",
            &[]
        ));
        let mut models = crate::config::builtins();
        models.push(Model {
            vid: "1234".into(),
            pid: "5678".into(),
            role: Role::Receiver,
            name: "Custom".into(),
        });
        let allowed = |usb, vid, pid, name| {
            candidate(
                usb,
                (0xff60, 0x61),
                "vial:f64c2b3c",
                vid,
                pid,
                name,
                &models,
            )
        };
        assert!(!allowed(true, 0x1234, 0x5678, "Keyboard"));
        assert!(!allowed(true, 0x0833, 0x0220, "USB"));
        assert!(!allowed(true, 0x584c, 0x0020, "USB"));
        assert!(!allowed(true, 0x584c, 0x6721, "USB"));
        assert!(!allowed(true, 1, 1, "2.4G Receiver"));
        assert!(!allowed(false, 1, 1, "USB"));
        assert!(allowed(true, 1, 1, "USB"));
        let mut forwarded = [0; 32];
        forwarded[..8].fill(5);
        for resp in [Ok(forwarded), Ok([0; 32]), Err(Fault::BadReply)] {
            assert_eq!(
                wired(|p| if p[1] == 0xf2 { resp } else { Ok(forwarded) }),
                Err(Fault::NotWired)
            );
        }
        assert!(wired(|p| if p[1] == 0xf2 { Ok(p) } else { Ok(forwarded) }).is_ok());
    }
}

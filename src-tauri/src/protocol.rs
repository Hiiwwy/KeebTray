use crate::i18n::Msg;
pub type Address = [u8; 8];
pub type Report = [u8; 32];

#[derive(Clone, Copy)]
pub enum Command {
    Keyboard,
    Receiver,
    Set(Address),
    Battery,
}
impl Command {
    pub fn packet(self) -> Report {
        let mut p = [0; 32];
        p[0] = 0xfe;
        p[1] = match self {
            Self::Keyboard => 0xf0,
            Self::Set(id) => {
                p[2..10].copy_from_slice(&id);
                0xf1
            }
            Self::Receiver => 0xf2,
            Self::Battery => 0xf3,
        };
        p
    }
    pub fn output(self) -> [u8; 33] {
        let mut out = [0; 33];
        out[1..].copy_from_slice(&self.packet());
        out
    }
    pub fn reply(self, raw: &[u8]) -> Option<Reply> {
        let p: &Report = match raw {
            [0, rest @ ..] if rest.len() == 32 => rest,
            _ => raw,
        }
        .try_into()
        .ok()?;
        if p == &self.packet() {
            return None;
        }
        match self {
            Self::Keyboard | Self::Receiver if p[8..] == [0; 24] => {
                let address: Address = p[..8].try_into().ok()?;
                if matches!(self, Self::Keyboard) && !valid(address) {
                    return None;
                }
                Some(Reply::Id(address))
            }
            Self::Battery if p[0] <= 100 && p[1..] == [0; 31] => Some(Reply::Percent(p[0])),
            _ => None,
        }
    }
}
#[derive(Debug, PartialEq)]
pub enum Reply {
    Id(Address),
    Percent(u8),
}
fn valid(id: Address) -> bool {
    id != [0; 8] && id != [255; 8]
}

pub fn plan(expected: [Address; 2], actual: [Address; 2]) -> Result<Option<Command>, Msg> {
    let [keyboard, receiver] = actual;
    if !valid(keyboard) || expected[0] != keyboard {
        return Err(Msg::KeyboardChanged);
    }
    if keyboard == receiver {
        return Ok(None);
    }
    if expected[1] != receiver {
        return Err(Msg::ReceiverChanged);
    }
    Ok(Some(Command::Set(keyboard)))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RadioSample {
    Packet(i8),
    Quiet { connected: Option<bool> },
}

/// Optional FF31:74 Console output, separate from FF60:61. Lines can span reports.
#[derive(Default)]
pub struct RssiLog(Vec<u8>);
impl RssiLog {
    fn parse(line: &str) -> Option<RadioSample> {
        let row = line.strip_prefix("GZLL RSSI ")?;
        if let Some(rest) = row.strip_prefix("no packets") {
            if !rest.is_empty() && !rest.starts_with(char::is_whitespace) {
                return None;
            }
            let connected = rest.split_ascii_whitespace().find_map(|field| match field {
                "connected=0" => Some(false),
                "connected=1" => Some(true),
                _ => None,
            });
            return Some(RadioSample::Quiet { connected });
        }
        let (last, _) = row.strip_prefix("last=")?.split_once(" avg=")?;
        let dbm = last.parse::<i8>().ok()?;
        (dbm < 0).then_some(RadioSample::Packet(dbm))
    }

    pub fn feed(&mut self, chunk: &[u8], mut observe: impl FnMut(RadioSample)) {
        for &b in chunk {
            match b {
                0 => (),
                b'\n' => {
                    if let Some(sample) = std::str::from_utf8(&self.0).ok().and_then(Self::parse) {
                        observe(sample);
                    }
                    self.0.clear();
                }
                _ if self.0.len() < 128 => self.0.push(b),
                _ => self.0.clear(),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Command::*;
    #[test]
    fn fragmented_console_data_expires_on_no_packets() {
        let mut log = RssiLog::default();
        let mut samples = vec![];
        log.feed(b"GZLL RSSI last=-5", |v| samples.push(v));
        assert!(samples.is_empty());
        log.feed(
            b"8 avg=-60 min=-70 max=-48 ch=1 n=4 ms=2000 drop=0\n\0",
            |v| samples.push(v),
        );
        log.feed(
            b"other log\nGZLL RSSI no packets connected=1 ms=2000\n",
            |v| samples.push(v),
        );
        log.feed(
            b"GZLL RSSI no packets ms=2000 connected=0\r\nGZLL RSSI no packets\n",
            |v| samples.push(v),
        );
        assert_eq!(
            samples,
            [
                RadioSample::Packet(-58),
                RadioSample::Quiet {
                    connected: Some(true)
                },
                RadioSample::Quiet {
                    connected: Some(false)
                },
                RadioSample::Quiet { connected: None },
            ]
        );
    }
    #[test]
    fn wire_and_reports() {
        let id = [1, 2, 3, 4, 5, 6, 7, 8];
        let mut p = [0; 32];
        p[..10].copy_from_slice(&[254, 241, 1, 2, 3, 4, 5, 6, 7, 8]);
        assert_eq!(Set(id).packet(), p);
        for (cmd, n) in [(Keyboard, 240), (Receiver, 242), (Battery, 243)] {
            let out = cmd.output();
            assert_eq!(&out[..3], &[0, 254, n]);
            assert_eq!(out[3..], [0; 30]);
            assert_eq!(cmd.reply(&out), None);
            assert_eq!(cmd.reply(&out[1..]), None);
        }
        let mut r = [0; 33];
        r[1..9].copy_from_slice(&id);
        for input in [&r[..], &r[1..]] {
            assert_eq!(Keyboard.reply(input), Some(Reply::Id(id)))
        }
        r[0] = 1;
        assert_eq!(Receiver.reply(&r), None);
        assert_eq!(Keyboard.reply(&r[2..]), None);
        r[32] = 1;
        assert_eq!(Receiver.reply(&r[1..]), None);
        for b in [0, 255] {
            let mut p = [0; 32];
            p[..8].fill(b);
            assert_eq!(Keyboard.reply(&p), None)
        }
    }
    #[test]
    fn only_accept_firmware_battery_format() {
        let mut p = [0; 32];
        for b in [0, 73, 100] {
            p[0] = b;
            assert_eq!(Battery.reply(&p), Some(Reply::Percent(b)))
        }
        p[0] = 101;
        assert_eq!(Battery.reply(&p), None);
        p[0] = 60;
        p[8] = 1;
        assert_eq!(Battery.reply(&p), None);
    }
    #[test]
    fn protect_both_endpoints() {
        let pair = [[1; 8], [2; 8]];
        assert!(plan(pair, pair).unwrap().is_some());
        assert!(plan(pair, [[1; 8]; 2]).unwrap().is_none());
        assert!(plan(pair, [[3; 8], pair[1]]).is_err());
        assert!(plan(pair, [pair[0], [3; 8]]).is_err());
    }
}

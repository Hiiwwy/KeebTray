//! Per-receiver battery scheduling. Only a positive decision may send FE F3.
use crate::protocol::RadioSample;
use std::time::{Duration, Instant};

const OPEN_DEBOUNCE: Duration = Duration::from_secs(3);
const VISIBLE_INTERVAL: Duration = Duration::from_secs(10);
const BACKGROUND_INTERVAL: Duration = Duration::from_secs(60);
const IDLE_LIMIT: Duration = Duration::from_secs(20);

#[derive(Clone, Copy, Debug)]
pub enum Poll {
    Manual,
    Opened,
    Visible,
    Hidden(Duration),
}

#[derive(Default)]
pub struct Receiver {
    pub battery: Option<u8>,
    pub address: Option<String>,
    pub rssi: Option<i8>,
    pub last_console: Option<RadioSample>,
    last_probe: Option<Instant>,
    last_radio_activity: Option<Instant>,
    quiet: bool,
    disconnected: bool,
    resumed: bool,
}

impl Receiver {
    // No new line is not evidence of activity. Retain the quiet gate across
    // fragmented reports, but never display a stale signal strength.
    pub fn begin_sample(&mut self) {
        self.rssi = None;
    }

    pub fn observe(&mut self, now: Instant, sample: RadioSample) {
        self.last_console = Some(sample);
        match sample {
            RadioSample::Packet(dbm) => {
                self.resumed |=
                    self.quiet || (self.battery.is_none() && self.last_radio_activity.is_none());
                self.last_radio_activity = Some(now);
                self.rssi = Some(dbm);
                self.quiet = false;
                self.disconnected = false;
            }
            RadioSample::Quiet { connected } => {
                self.quiet = true;
                self.resumed = false;
                self.rssi = None;
                if let Some(connected) = connected {
                    self.disconnected = !connected;
                }
                if self.disconnected {
                    self.battery = None;
                    self.address = None;
                }
            }
        }
    }

    pub fn console_unavailable(&mut self) {
        self.last_console = None;
        self.quiet = false;
        self.disconnected = false;
        self.resumed = false;
        self.last_radio_activity = None;
        self.rssi = None;
    }

    pub fn deadline(&self, visible: bool) -> Option<Instant> {
        self.last_probe.map(|time| {
            time + if visible {
                VISIBLE_INTERVAL
            } else {
                BACKGROUND_INTERVAL
            }
        })
    }

    fn due(&self, now: Instant, poll: Poll) -> bool {
        match poll {
            Poll::Manual => return true,
            Poll::Opened => {
                return self
                    .last_probe
                    .is_none_or(|at| now.duration_since(at) > OPEN_DEBOUNCE)
            }
            Poll::Hidden(idle) if idle >= IDLE_LIMIT || self.quiet => return false,
            _ => {}
        }
        if self.disconnected {
            return false;
        }
        self.resumed
            || self
                .deadline(matches!(poll, Poll::Visible))
                .is_none_or(|at| now >= at)
    }

    pub fn refresh(
        &mut self,
        now: Instant,
        poll: Poll,
        query: impl FnOnce() -> Option<(u8, Option<String>)>,
    ) {
        if !self.due(now, poll) {
            return;
        }
        self.last_probe = Some(now);
        self.resumed = false;
        if let Some((percent, address)) = query() {
            self.battery = Some(percent);
            self.address = address;
            self.disconnected = false;
        } else {
            self.battery = None;
            self.address = None;
        }
    }
}

#[cfg(any(windows, test))]
fn idle_duration(now: u32, last_input: u32) -> Duration {
    Duration::from_millis(now.wrapping_sub(last_input) as u64)
}

#[cfg(windows)]
pub fn system_idle() -> Duration {
    #[repr(C)]
    struct LastInputInfo {
        size: u32,
        time: u32,
    }
    #[link(name = "user32")]
    extern "system" {
        fn GetLastInputInfo(info: *mut LastInputInfo) -> i32;
    }
    #[link(name = "kernel32")]
    extern "system" {
        fn GetTickCount() -> u32;
    }
    let mut info = LastInputInfo {
        size: std::mem::size_of::<LastInputInfo>() as u32,
        time: 0,
    };
    // The system fills the caller-owned LASTINPUTINFO synchronously.
    if unsafe { GetLastInputInfo(&mut info) } == 0 {
        return Duration::MAX;
    }
    idle_duration(unsafe { GetTickCount() }, info.time)
}

#[cfg(not(windows))]
pub fn system_idle() -> Duration {
    // No trusted last-input source yet. Keep automatic hidden probes silent.
    Duration::MAX
}

#[cfg(test)]
mod tests {
    use super::*;
    use RadioSample::{Packet, Quiet};

    fn active() -> Poll {
        Poll::Hidden(Duration::from_millis(19_999))
    }
    fn reading() -> Option<(u8, Option<String>)> {
        Some((0, Some("0102030405060708".into())))
    }
    fn forbidden() -> Option<(u8, Option<String>)> {
        panic!("unexpected wireless query")
    }

    #[test]
    fn background_respects_system_idle_and_preserves_cache() {
        let mut r = Receiver::default();
        let start = Instant::now();
        r.refresh(start, active(), reading);
        let due = start + Duration::from_secs(60);
        r.refresh(due - Duration::from_millis(1), active(), forbidden);
        r.refresh(due, Poll::Hidden(Duration::from_secs(20)), forbidden);
        r.refresh(due, Poll::Hidden(Duration::MAX), forbidden);
        assert_eq!(r.battery, Some(0));
        assert_eq!(r.address.as_deref(), Some("0102030405060708"));
        r.refresh(due, active(), || Some((72, None)));
        assert_eq!(r.battery, Some(72));
    }

    #[test]
    fn quiet_survives_empty_reads_and_activity_triggers_just_once() {
        let mut r = Receiver::default();
        let start = Instant::now();
        r.refresh(start, active(), reading);
        r.observe(start, Packet(-58));
        assert_eq!(r.rssi, Some(-58));
        r.observe(
            start,
            Quiet {
                connected: Some(true),
            },
        );
        assert_eq!(r.rssi, None);
        r.begin_sample();
        let now = start + Duration::from_secs(65);
        r.refresh(now, active(), forbidden);
        assert_eq!(r.battery, Some(0));
        assert!(r.address.is_some());
        r.observe(now, Packet(-62));
        r.refresh(now, active(), reading);
        r.observe(now, Quiet { connected: None });
        r.observe(now, Packet(-55));
        r.refresh(now, Poll::Hidden(Duration::from_secs(21)), forbidden);
        r.refresh(now, active(), || Some((87, None)));
        assert_eq!(r.battery, Some(87));
        r.observe(now, Packet(-54));
        r.refresh(now, active(), forbidden);
    }

    #[test]
    fn disconnect_is_passive_and_wake_does_not_wait_for_the_minute() {
        let mut r = Receiver::default();
        let start = Instant::now();
        r.refresh(start, active(), reading);
        r.observe(
            start,
            Quiet {
                connected: Some(false),
            },
        );
        r.refresh(start, active(), forbidden);
        assert_eq!((r.battery, r.address.as_ref()), (None, None));
        let now = start + Duration::from_secs(12);
        r.refresh(now, Poll::Visible, forbidden);
        r.observe(now, Packet(-58));
        r.refresh(now, active(), reading);
        assert_eq!(r.battery, Some(0));
    }

    #[test]
    fn manual_open_and_visible_deadlines_are_per_receiver() {
        let mut a = Receiver::default();
        let mut b = Receiver::default();
        let start = Instant::now();
        a.refresh(start, active(), reading);
        a.refresh(start + Duration::from_secs(3), Poll::Opened, forbidden);
        let opened = start + Duration::from_millis(3001);
        a.refresh(opened, Poll::Opened, || Some((65, None)));
        assert_eq!(a.battery, Some(65));
        a.refresh(opened + Duration::from_secs(9), Poll::Visible, forbidden);
        b.refresh(opened, active(), reading);
        assert_eq!(b.battery, Some(0));
        let now = opened + Duration::from_secs(10);
        a.refresh(now, Poll::Visible, || Some((60, None)));
        assert_eq!(a.battery, Some(60));
        a.refresh(now, Poll::Manual, reading);
        assert_eq!(a.battery, Some(0));
        b.refresh(now, active(), forbidden);
    }

    #[test]
    fn last_input_wraps_at_32_bits() {
        assert_eq!(idle_duration(5, u32::MAX - 8), Duration::from_millis(14));
        assert_eq!(idle_duration(5000, u32::MAX - 14999), IDLE_LIMIT);
    }
}

pub mod ble;
pub mod hid;
#[cfg(windows)]
pub mod hotplug;
pub mod vibl;

/// Manual Windows smoke check. Only read queries are sent to registered devices.
/// Do not run while another HID client is using the devices.
#[cfg(all(windows, test))]
#[test]
#[ignore = "requires a Windows desktop, probes plugged-in Gazell receivers"]
fn windows_probe() {
    use ble::BleProvider;
    let _watch = hotplug::Watch::register(|| {}).expect("register HID notifications");
    let mut usb = hid::Usb::new().unwrap();
    let (devices, c, error) = usb
        .sample(&crate::config::builtins(), || crate::polling::Poll::Manual)
        .unwrap();
    println!(
        "USB interfaces {}, keyboard {}, receiver {}, valid wireless battery {}",
        devices.len(),
        !c.usb.is_empty(),
        c.receiver,
        !c.gazell.is_empty()
    );
    assert_eq!(error, crate::i18n::Msg::Empty);
    if let Some(reading) = c.gazell.first() {
        println!("First wireless reading {:?}%", reading.battery);
        std::thread::sleep(std::time::Duration::from_secs(4));
        let (_, next, error) = usb
            .sample(&crate::config::builtins(), || crate::polling::Poll::Visible)
            .unwrap();
        assert_eq!(error, crate::i18n::Msg::Empty);
        if let Some(r) = next.gazell.first() {
            println!(
                "Second wireless reading {:?}%, console sample {}",
                r.battery,
                r.rssi.is_some()
            )
        }
    }
    let (options, _) = ble::System.scan(&ble::Request::default()).unwrap();
    println!(
        "BLE paired {}, connected {}",
        options.len(),
        options.iter().filter(|d| d.connected).count()
    );
}

/// BLE-only check. No raw HID requests and no device names or addresses in logs.
#[cfg(all(windows, test))]
#[test]
#[ignore = "requires Windows Bluetooth"]
fn windows_ble_probe() {
    use ble::BleProvider;
    let usb = hid::Usb::new().unwrap();
    let request = ble::Request {
        hints: usb.bluetooth_hints(&crate::config::builtins()),
        ..Default::default()
    };
    let (options, keyboards) = ble::System.scan(&request).unwrap();
    let connected = options.iter().filter(|d| d.connected).count();
    println!(
        "BLE paired {}, connected {}, auto keyboards {}, battery readings {}",
        options.len(),
        connected,
        keyboards.len(),
        keyboards.iter().filter(|k| k.battery.is_some()).count()
    );
    assert!(keyboards.len() <= connected);
    let off = ble::Request {
        mode: crate::config::BleMode::Off,
        ..Default::default()
    };
    assert!(ble::System.scan(&off).unwrap().1.is_empty());
}

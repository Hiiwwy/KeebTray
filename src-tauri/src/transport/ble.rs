use crate::i18n::Msg;
use crate::state::{Bluetooth, DeviceItem};

#[derive(Default, Clone, PartialEq, Eq)]
pub struct Request {
    pub mode: crate::config::BleMode,
    pub selected: Vec<String>,
    pub hints: crate::ble_policy::Hints,
}

pub type Scan = Result<(Vec<Bluetooth>, Vec<DeviceItem>), Msg>;
pub trait BleProvider {
    fn scan(&self, request: &Request) -> Scan;
}
pub struct System;
#[cfg(not(windows))]
impl BleProvider for System {
    fn scan(&self, _: &Request) -> Scan {
        Err(Msg::BleUnsupported)
    }
}

#[cfg(windows)]
mod win {
    use super::*;
    use crate::state::Link;
    use windows::{
        core::{Interface, Result, HSTRING},
        Devices::{
            Bluetooth::{
                BluetoothCacheMode, BluetoothConnectionStatus, BluetoothLEDevice as Device,
                GenericAttributeProfile::{
                    GattCharacteristicUuids, GattCommunicationStatus, GattServiceUuids,
                },
            },
            Enumeration::DeviceInformation,
        },
        Foundation::IPropertyValue,
        Storage::Streams::DataReader,
        Win32::System::WinRT::{RoInitialize, RoUninitialize, RO_INIT_MULTITHREADED},
    };
    use windows_collections::IIterable;

    // Only read BAS on a paired, already connected and monitored endpoint.
    fn bas(id: &HSTRING) -> Result<Option<u8>> {
        let device = Device::FromIdAsync(id)?.get()?;
        if device.ConnectionStatus()? != BluetoothConnectionStatus::Connected {
            return Ok(None);
        }
        let cache = BluetoothCacheMode::Cached;
        let services = device
            .GetGattServicesForUuidWithCacheModeAsync(GattServiceUuids::Battery()?, cache)?
            .get()?;
        let service = services.Services()?.GetAt(0)?;
        let list = service
            .GetCharacteristicsForUuidWithCacheModeAsync(
                GattCharacteristicUuids::BatteryLevel()?,
                cache,
            )?
            .get()?;
        let level = list.Characteristics()?.GetAt(0)?;
        if device.ConnectionStatus()? != BluetoothConnectionStatus::Connected {
            return Ok(None);
        }
        let value = level.ReadValueWithCacheModeAsync(cache)?.get()?;
        if value.Status()? != GattCommunicationStatus::Success {
            return Ok(None);
        }
        let data = value.Value()?;
        if data.Length()? != 1 {
            return Ok(None);
        }
        let p = DataReader::FromBuffer(&data)?.ReadByte()?;
        Ok((p <= 100).then_some(p))
    }
    fn is_keyboard(d: &DeviceInformation, id: &HSTRING, hints: &crate::ble_policy::Hints) -> bool {
        // Use Windows metadata only. Never open a HID stream or subscribe to GATT.
        let device = Device::FromIdAsync(id).and_then(|op| op.get()).ok();
        let appearance = device
            .as_ref()
            .and_then(|d| d.Appearance().and_then(|a| a.RawValue()).ok());
        let mac = device
            .as_ref()
            .and_then(|d| d.BluetoothAddress().ok())
            .or_else(|| {
                d.Properties()
                    .and_then(|p| p.Lookup(&HSTRING::from("System.Devices.Aep.DeviceAddress")))
                    .and_then(|v| v.cast::<IPropertyValue>())
                    .and_then(|v| v.GetString())
                    .ok()
                    .and_then(|s| crate::ble_policy::address(&s.to_string()))
            });
        hints.keyboard(appearance, mac)
    }

    fn paired(request: &Request) -> Result<(Vec<Bluetooth>, Vec<DeviceItem>)> {
        let battery = HSTRING::from("{104EA319-6EE2-4701-BD47-8DDBF425BBE5} 2");
        let mut keys = vec![];
        if request.mode != crate::config::BleMode::Off {
            keys.push(battery.clone());
        }
        if request.mode == crate::config::BleMode::Auto {
            keys.push(HSTRING::from("System.Devices.Aep.DeviceAddress"));
        }
        let props: IIterable<HSTRING> = keys.into();
        let filter = Device::GetDeviceSelectorFromPairingState(true)?;
        let devices =
            DeviceInformation::FindAllAsyncAqsFilterAndAdditionalProperties(&filter, &props)
                .and_then(|op| op.get())
                .or_else(|_| DeviceInformation::FindAllAsyncAqsFilter(&filter)?.get())?;
        // Off still populates the settings picker, without observing connections or battery.
        let ids: Vec<_> = if request.mode == crate::config::BleMode::Off {
            Vec::new()
        } else {
            let online = DeviceInformation::FindAllAsyncAqsFilter(
                &Device::GetDeviceSelectorFromConnectionStatus(
                    BluetoothConnectionStatus::Connected,
                )?,
            )?
            .get()?;
            online.into_iter().filter_map(|d| d.Id().ok()).collect()
        };
        let mut options = vec![];
        let mut current = vec![];
        for d in devices {
            let Ok(id) = d.Id() else {
                continue;
            };
            let key = id.to_string();
            let name = d.Name().map(|n| n.to_string()).unwrap_or_default();
            let name = if name.trim().is_empty() {
                String::new()
            } else {
                name
            };
            let connected = ids.contains(&id);
            if crate::ble_policy::monitor(request.mode, &request.selected, &key, connected, || {
                is_keyboard(&d, &id, &request.hints)
            }) {
                let p = d
                    .Properties()
                    .and_then(|p| p.Lookup(&battery))
                    .and_then(|v| v.cast::<IPropertyValue>())
                    .and_then(|v| {
                        v.GetUInt8()
                            .or_else(|_| v.GetUInt32().map(|p| p.min(255) as u8))
                    })
                    .ok()
                    .filter(|p| *p <= 100)
                    .or_else(|| bas(&id).ok().flatten());
                current.push(DeviceItem {
                    link: Link::Ble,
                    name: name.clone(),
                    key: format!("ble:{key}"),
                    battery: p,
                    ..Default::default()
                });
            }
            options.push(Bluetooth {
                id: key,
                name,
                connected,
            });
        }
        options.sort_by(|a, b| a.id.cmp(&b.id));
        Ok((options, current))
    }
    impl BleProvider for System {
        fn scan(&self, request: &Request) -> Scan {
            // This is a dedicated background thread, never the WebView STA.
            unsafe { RoInitialize(RO_INIT_MULTITHREADED) }.map_err(|_| Msg::BleScan)?;
            let result = paired(request).map_err(|_| Msg::BleScan);
            unsafe { RoUninitialize() };
            result
        }
    }
}

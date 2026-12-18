use std::{ffi::c_void, sync::OnceLock};
use windows::Win32::Devices::{
    DeviceAndDriverInstallation::*, HumanInterfaceDevice::HidD_GetHidGuid,
};

static WAKE: OnceLock<Box<dyn Fn() + Send + Sync>> = OnceLock::new();

unsafe extern "system" fn changed(
    _: HCMNOTIFICATION,
    _: *const c_void,
    _: CM_NOTIFY_ACTION,
    _: *const CM_NOTIFY_EVENT_DATA,
    _: u32,
) -> u32 {
    if let Some(wake) = WAKE.get() {
        wake()
    }
    0
}
pub struct Watch(HCMNOTIFICATION);
impl Watch {
    pub fn register(wake: impl Fn() + Send + Sync + 'static) -> Option<Self> {
        WAKE.set(Box::new(wake)).ok()?;
        let filter = CM_NOTIFY_FILTER {
            cbSize: std::mem::size_of::<CM_NOTIFY_FILTER>() as u32,
            FilterType: CM_NOTIFY_FILTER_TYPE_DEVICEINTERFACE,
            u: CM_NOTIFY_FILTER_0 {
                DeviceInterface: CM_NOTIFY_FILTER_0_0 {
                    ClassGuid: unsafe { HidD_GetHidGuid() },
                },
            },
            ..Default::default()
        };
        let mut handle = HCMNOTIFICATION::default();
        // No borrowed callback context. The registration lives on the HID thread.
        let rc = unsafe { CM_Register_Notification(&filter, None, Some(changed), &mut handle) };
        (rc == CR_SUCCESS).then(|| Self(handle))
    }
}
impl Drop for Watch {
    fn drop(&mut self) {
        unsafe {
            let _ = CM_Unregister_Notification(self.0);
        }
    }
}

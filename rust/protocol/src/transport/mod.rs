pub mod mock;

#[cfg(feature = "serial")]
pub mod serial;

#[cfg(all(windows, feature = "windows-hid"))]
pub mod hid;

#[cfg(not(all(windows, feature = "windows-hid")))]
pub mod hid {
    use super::HidDeviceInfo;
    use crate::error::{Error, Result};

    pub struct HidTransport;

    impl HidTransport {
        pub fn open(_path: &str, _report_id: u8) -> Result<Self> {
            Err(Error::Unsupported(
                "HID transport is only available on Windows with feature `windows-hid`".into(),
            ))
        }
    }

    pub fn list_hid() -> Result<Vec<HidDeviceInfo>> {
        Err(Error::Unsupported("HID is only supported on Windows".into()))
    }
}

use crate::error::Result;
use std::time::Duration;

/// A raw byte transport. Implementations return whatever bytes arrived within
/// the timeout; frame reassembly is done by [`crate::device::Device`].
pub trait Transport: Send {
    fn description(&self) -> String;
    fn send(&mut self, data: &[u8]) -> Result<()>;
    fn recv(&mut self, timeout: Duration) -> Result<Option<Vec<u8>>>;
}

#[derive(Debug, Clone, Default)]
pub struct HidDeviceInfo {
    pub path: String,
    pub vendor_id: u16,
    pub product_id: u16,
    pub product: String,
    pub manufacturer: String,
    pub serial: String,
    pub usage_page:u16, pub usage:u16, pub input_len:u16, pub output_len:u16,
}

impl HidDeviceInfo {
    pub fn display(&self) -> String {
        let name = if self.product.is_empty() {
            "HID 设备"
        } else {
            &self.product
        };
        format!(
            "{name} (VID 0x{:04X}, PID 0x{:04X}) path={}",
            self.vendor_id, self.product_id, self.path
        )
    }
}

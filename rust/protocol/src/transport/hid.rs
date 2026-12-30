//! Windows HID transport using SetupAPI + hid.dll + overlapped I/O.
//!
//! WebHID hides the report-id byte and pads reports to the descriptor size;
//! on Windows the raw HID handle expects those bytes, so `HidTransport` adds
//! and strips the report id and pads output reports to `OutputReportByteLength`.

use super::{HidDeviceInfo, Transport};
use crate::error::{Error, Result};
use std::ffi::c_void;
use std::mem::size_of;
use std::ptr;
use std::time::Duration;

use windows_sys::core::GUID;
use windows_sys::Win32::Devices::DeviceAndDriverInstallation::*;
use windows_sys::Win32::Devices::HumanInterfaceDevice::*;
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Storage::FileSystem::*;
use windows_sys::Win32::System::Threading::*;
use windows_sys::Win32::System::IO::*;

const IO_TIMEOUT_MS: u32 = 1500;

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

unsafe fn wide_to_string(buf: &[u16]) -> String {
    let len = buf.iter().position(|c| *c == 0).unwrap_or(buf.len());
    String::from_utf16_lossy(&buf[..len])
}

unsafe fn read_wide_string(
    handle: HANDLE,
    f: unsafe extern "system" fn(HANDLE, *mut c_void, u32) -> bool,
) -> String {
    let mut buf = [0u16; 256];
    let ok = f(
        handle,
        buf.as_mut_ptr() as *mut c_void,
        (buf.len() * size_of::<u16>()) as u32,
    );
    if ok {
        wide_to_string(&buf).trim().to_string()
    } else {
        String::new()
    }
}

/// Enumerate all HID devices known to SetupAPI.
pub fn list_hid() -> Result<Vec<HidDeviceInfo>> {
    unsafe {
        let mut guid: GUID = std::mem::zeroed();
        HidD_GetHidGuid(&mut guid);

        let hdev = SetupDiGetClassDevsW(
            &guid,
            ptr::null(),
            ptr::null_mut(),
            DIGCF_PRESENT | DIGCF_DEVICEINTERFACE,
        );
        if hdev == -1isize {
            return Err(Error::Transport(format!(
                "SetupDiGetClassDevsW failed (Win32 error {})",
                GetLastError()
            )));
        }

        let mut result = Vec::new();
        let mut index: u32 = 0;
        loop {
            let mut iface: SP_DEVICE_INTERFACE_DATA = std::mem::zeroed();
            iface.cbSize = size_of::<SP_DEVICE_INTERFACE_DATA>() as u32;
            if SetupDiEnumDeviceInterfaces(hdev, ptr::null(), &guid, index, &mut iface) == 0 {
                break;
            }
            index += 1;

            let mut required: u32 = 0;
            SetupDiGetDeviceInterfaceDetailW(
                hdev,
                &iface,
                ptr::null_mut(),
                0,
                &mut required,
                ptr::null_mut(),
            );
            if required == 0 {
                continue;
            }
            let mut buf: Vec<u8> = vec![0; required as usize];
            let detail = buf.as_mut_ptr() as *mut SP_DEVICE_INTERFACE_DETAIL_DATA_W;
            (*detail).cbSize = size_of::<SP_DEVICE_INTERFACE_DETAIL_DATA_W>() as u32;
            if SetupDiGetDeviceInterfaceDetailW(
                hdev,
                &iface,
                detail,
                required,
                &mut required,
                ptr::null_mut(),
            ) == 0
            {
                continue;
            }

            // DevicePath is a flexible array at offset 4 (cbSize is a u32).
            let path_ptr = ptr::addr_of!((*detail).DevicePath) as *const u16;
            let max_units = (required as usize).saturating_sub(4) / 2;
            let mut path_units = Vec::new();
            for i in 0..max_units {
                let c = *path_ptr.add(i);
                if c == 0 {
                    break;
                }
                path_units.push(c);
            }
            let path = String::from_utf16_lossy(&path_units);
            if path.is_empty() {
                continue;
            }
            if let Ok(info) = probe_path(&path) {
                result.push(info);
            }
        }
        SetupDiDestroyDeviceInfoList(hdev);
        Ok(result)
    }
}

unsafe fn probe_path(path: &str) -> Result<HidDeviceInfo> {
    let wpath = wide(path);
    let handle = CreateFileW(
        wpath.as_ptr(),
        GENERIC_READ | GENERIC_WRITE,
        FILE_SHARE_READ | FILE_SHARE_WRITE,
        ptr::null(),
        OPEN_EXISTING,
        0,
        ptr::null_mut(),
    );
    if handle == INVALID_HANDLE_VALUE {
        return Err(Error::Transport(format!(
            "CreateFileW failed for HID path (Win32 error {})",
            GetLastError()
        )));
    }

    let mut attrs: HIDD_ATTRIBUTES = std::mem::zeroed();
    attrs.Size = size_of::<HIDD_ATTRIBUTES>() as u32;
    let ok = HidD_GetAttributes(handle, &mut attrs);
    let info = if ok {
        let product = read_wide_string(handle, HidD_GetProductString);
        let manufacturer = read_wide_string(handle, HidD_GetManufacturerString);
        let serial = read_wide_string(handle, HidD_GetSerialNumberString);
        let mut caps: HIDP_CAPS = std::mem::zeroed();
        let mut pp = 0;
        if HidD_GetPreparsedData(handle, &mut pp) {
            HidP_GetCaps(pp, &mut caps);
            HidD_FreePreparsedData(pp);
        }
        Ok(HidDeviceInfo {
            usage_page: caps.UsagePage,
            usage: caps.Usage,
            input_len: caps.InputReportByteLength,
            output_len: caps.OutputReportByteLength,
            path: path.to_string(),
            vendor_id: attrs.VendorID,
            product_id: attrs.ProductID,
            product,
            manufacturer,
            serial,
        })
    } else {
        Err(Error::Transport(format!(
            "HidD_GetAttributes failed (Win32 error {})",
            GetLastError()
        )))
    };
    CloseHandle(handle);
    info
}

pub struct HidTransport {
    handle: HANDLE,
    event: HANDLE,
    report_id: u8,
    output_len: usize,
    input_len: usize,
    description: String,
}

unsafe impl Send for HidTransport {}

impl HidTransport {
    pub fn open(path: &str, report_id: u8) -> Result<Self> {
        unsafe {
            let wpath = wide(path);
            let handle = CreateFileW(
                wpath.as_ptr(),
                GENERIC_READ | GENERIC_WRITE,
                FILE_SHARE_READ | FILE_SHARE_WRITE,
                ptr::null(),
                OPEN_EXISTING,
                FILE_FLAG_OVERLAPPED,
                ptr::null_mut(),
            );
            if handle == INVALID_HANDLE_VALUE {
                return Err(Error::Transport(format!(
                    "CreateFileW failed for {path} (Win32 error {})",
                    GetLastError()
                )));
            }

            let mut preparsed: PHIDP_PREPARSED_DATA = 0;
            if !HidD_GetPreparsedData(handle, &mut preparsed) {
                CloseHandle(handle);
                return Err(Error::Transport(format!(
                    "HidD_GetPreparsedData failed (Win32 error {})",
                    GetLastError()
                )));
            }
            let mut caps: HIDP_CAPS = std::mem::zeroed();
            let status = HidP_GetCaps(preparsed, &mut caps);
            HidD_FreePreparsedData(preparsed);
            if status < 0 {
                CloseHandle(handle);
                return Err(Error::Transport(format!(
                    "HidP_GetCaps failed: NTSTATUS 0x{status:08X}"
                )));
            }

            if caps.InputReportByteLength < 2 || caps.OutputReportByteLength < 2 {
                CloseHandle(handle);
                return Err(Error::NoDevice);
            }
            let event = CreateEventW(ptr::null(), 1, 0, ptr::null());
            if event.is_null() {
                CloseHandle(handle);
                return Err(Error::Transport(format!(
                    "CreateEventW failed (Win32 error {})",
                    GetLastError()
                )));
            }

            HidD_FlushQueue(handle);
            HidD_SetNumInputBuffers(handle, 64);

            let input_len = caps.InputReportByteLength as usize;
            let output_len = caps.OutputReportByteLength as usize;
            Ok(Self {
                handle,
                event,
                report_id,
                output_len,
                input_len,
                description: format!("HID {path} (report id {report_id})"),
            })
        }
    }
}

impl Transport for HidTransport {
    fn description(&self) -> String {
        self.description.clone()
    }

    fn send(&mut self, data: &[u8]) -> Result<()> {
        unsafe {
            let mut buf = vec![0; self.output_len];
            if data.len() >= buf.len() {
                return Err(Error::Invalid("HID report too small".into()));
            }
            buf[0] = self.report_id;
            buf[1..=data.len()].copy_from_slice(data);
            let mut written: u32 = 0;
            let mut ov: OVERLAPPED = std::mem::zeroed();
            ov.hEvent = self.event;
            ResetEvent(self.event);

            let ok = WriteFile(
                self.handle,
                buf.as_ptr(),
                buf.len() as u32,
                &mut written,
                &mut ov,
            );
            if ok == 0 {
                let err = GetLastError();
                if err != ERROR_IO_PENDING {
                    return Err(Error::Transport(format!(
                        "WriteFile failed (Win32 error {err})"
                    )));
                }
                let w = WaitForSingleObject(self.event, IO_TIMEOUT_MS);
                if w != WAIT_OBJECT_0 {
                    CancelIoEx(self.handle, &ov);
                    let mut done = 0;
                    GetOverlappedResult(self.handle, &ov, &mut done, 1);
                    return Err(Error::Timeout);
                }
                let mut n: u32 = 0;
                if GetOverlappedResult(self.handle, &ov, &mut n, 0) == 0 {
                    return Err(Error::Transport(format!(
                        "HID write failed (Win32 error {})",
                        GetLastError()
                    )));
                }
                written = n;
            }
            if written as usize != buf.len() {
                return Err(Error::Transport("short HID write".into()));
            }
            Ok(())
        }
    }

    fn recv(&mut self, timeout: Duration) -> Result<Option<Vec<u8>>> {
        unsafe {
            let mut buf = vec![0u8; self.input_len];
            let mut read: u32 = 0;
            let mut ov: OVERLAPPED = std::mem::zeroed();
            ov.hEvent = self.event;
            ResetEvent(self.event);

            let ok = ReadFile(
                self.handle,
                buf.as_mut_ptr(),
                buf.len() as u32,
                &mut read,
                &mut ov,
            );
            if ok == 0 {
                let err = GetLastError();
                if err != ERROR_IO_PENDING {
                    return Err(Error::Transport(format!(
                        "ReadFile failed (Win32 error {err})"
                    )));
                }
                let ms = timeout.as_millis().clamp(1, u32::MAX as u128) as u32;
                let w = WaitForSingleObject(self.event, ms);
                if w != WAIT_OBJECT_0 {
                    CancelIoEx(self.handle, &ov);
                    let mut done = 0;
                    GetOverlappedResult(self.handle, &ov, &mut done, 1);
                    return Ok(None);
                }
                let mut n: u32 = 0;
                if GetOverlappedResult(self.handle, &ov, &mut n, 0) == 0 {
                    return Ok(None);
                }
                read = n;
            }

            let data = &buf[..read as usize];
            // Windows keeps the report id byte; WebHID strips it. Strip it here
            // so callers see the same frame bytes as the browser.
            if data.first() != Some(&self.report_id) {
                return Ok(None);
            }
            Ok(Some(data[1..].to_vec()))
        }
    }
}

impl Drop for HidTransport {
    fn drop(&mut self) {
        unsafe {
            if !self.event.is_null() {
                CloseHandle(self.event);
            }
            if self.handle != INVALID_HANDLE_VALUE && !self.handle.is_null() {
                CloseHandle(self.handle);
            }
        }
    }
}

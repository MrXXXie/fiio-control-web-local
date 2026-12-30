//! Serial transport (USB-CDC / USB-UART). The official web UI opens FiiO
//! serial ports at 57600 baud.

use super::Transport;
use crate::error::{Error, Result};
use std::io::{Read, Write};
use std::time::Duration;

pub struct SerialTransport {
    port: Box<dyn serialport::SerialPort>,
    name: String,
}

impl SerialTransport {
    pub fn open(port_name: &str, baud: u32) -> Result<Self> {
        let port = serialport::new(port_name, baud)
            .timeout(Duration::from_millis(50))
            .open()
            .map_err(|e| Error::Transport(format!("open serial {port_name} @ {baud}: {e}")))?;
        Ok(Self {
            port,
            name: format!("serial {port_name} @ {baud}"),
        })
    }

    pub fn set_baud(&mut self, baud: u32) -> Result<()> {
        self.port
            .set_baud_rate(baud)
            .map_err(|e| Error::Transport(format!("set baud {baud}: {e}")))?;
        self.name = format!("serial {} @ {baud}", self.port_name());
        Ok(())
    }

    fn port_name(&self) -> String {
        self.port.name().unwrap_or_else(|| "?".to_string())
    }
}

impl Transport for SerialTransport {
    fn description(&self) -> String {
        self.name.clone()
    }

    fn send(&mut self, data: &[u8]) -> Result<()> {
        self.port.write_all(data)?;
        self.port.flush()?;
        Ok(())
    }

    fn recv(&mut self, timeout: Duration) -> Result<Option<Vec<u8>>> {
        let _ = self.port.set_timeout(timeout.max(Duration::from_millis(1)));
        let mut buf = [0u8; 512];
        match self.port.read(&mut buf) {
            Ok(0) => Ok(None),
            Ok(n) => Ok(Some(buf[..n].to_vec())),
            Err(e) if e.kind() == std::io::ErrorKind::TimedOut => Ok(None),
            Err(e) => Err(Error::Transport(e.to_string())),
        }
    }
}

/// List available serial ports: `(port_name, human description)`.
pub fn list_ports() -> Result<Vec<(String, String)>> {
    let ports = serialport::available_ports()?;
    Ok(ports
        .into_iter()
        .map(|p| {
            let desc = match p.port_type {
                serialport::SerialPortType::UsbPort(usb) => {
                    let vid = usb.vid;
                    let pid = usb.pid;
                    let product = usb.product.unwrap_or_default();
                    format!("USB VID 0x{vid:04X} PID 0x{pid:04X} {product}")
                        .trim()
                        .to_string()
                }
                serialport::SerialPortType::BluetoothPort => "Bluetooth".into(),
                serialport::SerialPortType::PciPort => "PCI".into(),
                serialport::SerialPortType::Unknown => "unknown".into(),
            };
            (p.port_name, desc)
        })
        .collect())
}

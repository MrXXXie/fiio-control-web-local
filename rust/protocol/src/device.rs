//! High-level device facade: frame sequencing, response matching and typed
//! commands for the K17/K19-class SC protocol.

use crate::error::{Error, Result};
use crate::protocol::*;
use crate::transport::Transport;
use std::time::{Duration, Instant};

pub const DEFAULT_TIMEOUT: Duration = Duration::from_millis(1500);

#[derive(Debug, Clone)]
struct OwnedFrame {
    head: u8,
    seq: u16,
    cmd: u8,
    payload: Vec<u8>,
    total: usize,
}

pub struct Device {
    transport: Box<dyn Transport>,
    seq: Seq,
    rx: Vec<u8>,
    pub product_name: String,
    pub timeout: Duration,
}

impl Device {
    pub fn new(transport: Box<dyn Transport>, product_name: impl Into<String>) -> Self {
        Self {
            transport,
            seq: Seq::new(),
            rx: Vec::new(),
            product_name: product_name.into(),
            timeout: DEFAULT_TIMEOUT,
        }
    }

    pub fn description(&self) -> String {
        self.transport.description()
    }

    pub fn with_timeout(mut self, timeout: Duration) -> Self {
        self.timeout = timeout;
        self
    }

    fn next_seq(&mut self) -> u16 {
        self.seq.next()
    }

    fn take_frame(&mut self) -> Option<OwnedFrame> {
        let mut i = 0;
        while i + 8 <= self.rx.len() {
            if self.rx[i] == HEAD_GET || self.rx[i] == HEAD_SET {
                let parsed = parse_frame(&self.rx[i..]).map(|f| OwnedFrame {
                    head: f.head,
                    seq: f.seq,
                    cmd: f.cmd,
                    payload: f.payload.to_vec(),
                    total: f.total,
                });
                if let Some(frame) = parsed {
                    let consume = i + frame.total;
                    self.rx.drain(..consume);
                    return Some(frame);
                }
            }
            i += 1;
        }
        if self.rx.len() > 8192 {
            let drop_n = self.rx.len() - 2048;
            self.rx.drain(..drop_n);
        }
        None
    }

    /// Drop any stale bytes/frames so the next command starts clean.
    pub fn drain_input(&mut self) {
        self.rx.clear();
        let short = Duration::from_millis(1);
        for _ in 0..64 {
            match self.transport.recv(short) {
                Ok(Some(_)) => continue,
                _ => break,
            }
        }
    }

    /// Send a SET frame (no response expected).
    pub fn send_set(&mut self, cmd: u8, payload: &[u8]) -> Result<()> {
        let seq = self.next_seq();
        let frame = build_frame(HEAD_SET, cmd, payload, seq)?;
        self.transport.send(&frame)
    }

    /// Send a GET frame and wait for the response with the same sequence and
    /// command id.
    pub fn request_get(&mut self, cmd: u8, payload: &[u8]) -> Result<Vec<u8>> {
        let seq = self.next_seq();
        let frame = build_frame(HEAD_GET, cmd, payload, seq)?;
        self.transport.send(&frame)?;
        self.wait_for(seq, cmd, self.timeout)
    }

    /// Send a raw frame with explicit head (GET or SET) and return the matching
    /// response payload if one arrives within `timeout` (for SET frames, `None`).
    pub fn raw(
        &mut self,
        head: u8,
        cmd: u8,
        payload: &[u8],
        timeout: Duration,
    ) -> Result<Option<Vec<u8>>> {
        let seq = self.next_seq();
        let frame = build_frame(head, cmd, payload, seq)?;
        self.transport.send(&frame)?;
        if head == HEAD_SET {
            // Try to pick up an optional acknowledgement, ignore timeout.
            return match self.wait_for(seq, cmd, timeout) {
                Ok(p) => Ok(Some(p)),
                Err(Error::Timeout) => Ok(None),
                Err(e) => Err(e),
            };
        }
        Ok(Some(self.wait_for(seq, cmd, timeout)?))
    }

    fn wait_for(&mut self, seq: u16, cmd: u8, timeout: Duration) -> Result<Vec<u8>> {
        let deadline = Instant::now() + timeout;
        loop {
            if let Some(frame) = self.take_frame() {
                if frame.head == HEAD_GET && frame.cmd == cmd && frame.seq == seq {
                    return Ok(frame.payload);
                }
                // Frames for other commands / stale sequence numbers are ignored.
                continue;
            }
            let now = Instant::now();
            if now >= deadline {
                return Err(Error::Timeout);
            }
            let remaining = deadline - now;
            match self.transport.recv(remaining)? {
                Some(chunk) => self.rx.extend_from_slice(&chunk),
                None => {}
            }
        }
    }

    // -----------------------------------------------------------------------
    // Legacy / single-band commands
    // -----------------------------------------------------------------------

    pub fn firmware_version(&mut self) -> Result<String> {
        let p = self.request_get(cmd::FIRMWARE_VERSION, &[])?;
        let s = String::from_utf8_lossy(&p)
            .trim_matches(|c: char| c == '\0' || c.is_whitespace())
            .to_string();
        Ok(s)
    }

    pub fn peq_count(&mut self) -> Result<u8> {
        let p = self.request_get(cmd::PEQ_COUNT, &[])?;
        p.first()
            .copied()
            .ok_or_else(|| Error::Protocol("PEQ_COUNT response empty".into()))
    }

    pub fn get_peq_switch(&mut self) -> Result<bool> {
        let p = self.request_get(cmd::PEQ_SWITCH, &[])?;
        let v = p
            .first()
            .copied()
            .ok_or_else(|| Error::Protocol("PEQ_SWITCH response empty".into()))?;
        if v > 1 {
            return Err(Error::Protocol(format!("PEQ_SWITCH returned {v}")));
        }
        Ok(v == 1)
    }

    pub fn set_peq_switch(&mut self, on: bool) -> Result<()> {
        self.send_set(cmd::PEQ_SWITCH, &set_peq_switch_payload(on))
    }

    pub fn get_global_gain(&mut self) -> Result<f64> {
        let p = self.request_get(cmd::GLOBAL_GAIN, &[])?;
        if p.len() < 2 {
            return Err(Error::Protocol(format!(
                "GLOBAL_GAIN response too short: {} bytes",
                p.len()
            )));
        }
        Ok(read_i16(&p[0..2]) as f64 / 10.0)
    }

    pub fn set_global_gain(&mut self, gain_db: f64) -> Result<()> {
        let p = set_global_gain_payload(gain_db)?;
        self.send_set(cmd::GLOBAL_GAIN, &p)
    }

    pub fn get_peq_pre(&mut self) -> Result<u32> {
        let p = self.request_get(cmd::PEQ_PRE, &[])?;
        if p.len() > 4 {
            return Err(Error::Protocol("PEQ_PRE response too long".into()));
        }
        Ok(decode_be(&p, false) as u32)
    }

    pub fn set_peq_pre(&mut self, preset_id: u32) -> Result<()> {
        self.send_set(cmd::PEQ_PRE, &set_peq_pre_payload(preset_id))
    }

    pub fn get_peq_band(&mut self, index: u8) -> Result<PeqBand> {
        let p = self.request_get(cmd::PEQ_PARAMS, &get_peq_params_payload(index))?;
        decode_band_payload(&p)
    }

    pub fn set_peq_band(&mut self, band: &PeqBand) -> Result<()> {
        let p = encode_band_payload(band)?;
        self.send_set(cmd::PEQ_PARAMS, &p)
    }

    pub fn reset_peq(&mut self) -> Result<()> {
        self.send_set(cmd::RESET_PRE, &reset_peq_payload())
    }

    pub fn get_vol_max(&mut self) -> Result<u8> {
        let p = self.request_get(cmd::VOL_MAX, &[])?;
        p.first()
            .copied()
            .ok_or_else(|| Error::Protocol("VOL_MAX response empty".into()))
    }

    pub fn set_vol_max(&mut self, v: u8) -> Result<()> {
        self.send_set(cmd::VOL_MAX, &set_vol_max_payload(v))
    }

    pub fn get_vol_output(&mut self) -> Result<u8> {
        let p = self.request_get(cmd::VOL_OUTPUT, &[])?;
        p.first()
            .copied()
            .ok_or_else(|| Error::Protocol("VOL_OUTPUT response empty".into()))
    }

    pub fn set_vol_output(&mut self, v: u8) -> Result<()> {
        self.send_set(cmd::VOL_OUTPUT, &set_vol_output_payload(v))
    }

    pub fn get_filter_mode(&mut self) -> Result<u8> {
        let p = self.request_get(cmd::FILTER_MODE, &[])?;
        p.first()
            .copied()
            .ok_or_else(|| Error::Protocol("FILTER_MODE response empty".into()))
    }

    pub fn set_filter_mode(&mut self, mode: u8) -> Result<()> {
        self.send_set(cmd::FILTER_MODE, &set_filter_mode_payload(mode))
    }

    /// Returns `(left, right)` balance bytes as sent by the device.
    pub fn get_balance(&mut self) -> Result<(i8, i8)> {
        let p = self.request_get(cmd::VOL_BALANCE, &[])?;
        if p.len() < 2 {
            return Err(Error::Protocol("VOL_BALANCE response too short".into()));
        }
        Ok((p[0] as i8, p[1] as i8))
    }

    pub fn set_balance(&mut self, balance: i8) -> Result<()> {
        self.send_set(cmd::VOL_BALANCE, &set_balance_payload(balance))
    }

    pub fn get_peq_name(&mut self, preset_id: u32) -> Result<String> {
        let p = self.request_get(cmd::PEQ_NAME, &get_peq_name_payload(preset_id))?;
        Ok(String::from_utf8_lossy(&p)
            .trim_matches('\0')
            .trim()
            .to_string())
    }

    // -----------------------------------------------------------------------
    // PEQ V2 commands
    // -----------------------------------------------------------------------

    pub fn v2_preset_list(&mut self) -> Result<Vec<u16>> {
        let p = self.request_get(cmd::PEQ_PRE_V2, &v2_get_preset_list_payload())?;
        v2_parse_preset_list(&p)
    }

    pub fn v2_set_preset_list(&mut self, ids: &[u16]) -> Result<()> {
        let p = v2_set_preset_list_payload(ids)?;
        self.send_set(cmd::PEQ_PRE_V2, &p)
    }

    pub fn v2_get_preset(&mut self, preset_id: u16) -> Result<PeqPreset> {
        let seq = self.next_seq();
        let cmd = cmd::PEQ_PRESET_PARAMS;
        self.transport.send(&build_frame(
            HEAD_GET,
            cmd,
            &v2_get_preset_params_payload(preset_id),
            seq,
        )?)?;
        let end = Instant::now() + self.timeout;
        let mut combined: Option<PeqPreset> = None;
        loop {
            let remaining = end
                .checked_duration_since(Instant::now())
                .ok_or(Error::Timeout)?;
            let part = v2_parse_preset_params(&self.wait_for(seq, cmd, remaining)?, preset_id)?;
            let result = combined.get_or_insert_with(|| PeqPreset {
                bands: Vec::new(),
                ..part.clone()
            });
            if part.total_band_count == 0
                || part.total_band_count != result.total_band_count
                || part.master_gain != result.master_gain
                || part.bands.is_empty()
            {
                return Err(Error::Protocol("invalid V2 fragment header".into()));
            }
            for b in part.bands {
                if result.bands.iter().any(|old| old.position == b.position) {
                    return Err(Error::Protocol("duplicate V2 band".into()));
                }
                result.bands.push(b);
            }
            if result.bands.len() == result.total_band_count as usize {
                result.bands.sort_by_key(|b| b.position);
                return Ok(result.clone());
            }
        }
    }

    pub fn v2_set_preset(&mut self, preset: &PeqPreset, max_payload: usize) -> Result<()> {
        let payloads = v2_set_preset_params_payloads(preset, max_payload)?;
        for p in payloads {
            self.send_set(cmd::PEQ_PRESET_PARAMS, &p)?;
        }
        Ok(())
    }

    pub fn v2_get_children(&mut self, preset_id: u16) -> Result<ChildrenInfo> {
        let p = self.request_get(
            cmd::PEQ_PRESET_CHILDREN,
            &v2_get_children_payload(preset_id),
        )?;
        v2_parse_children(&p, Some(preset_id))
    }

    pub fn v2_set_children(
        &mut self,
        preset_id: u16,
        children: &[u16],
        active_child_index: u8,
        max_payload: usize,
    ) -> Result<()> {
        let payloads =
            v2_set_children_payloads(preset_id, children, active_child_index, max_payload)?;
        for p in payloads {
            self.send_set(cmd::PEQ_PRESET_CHILDREN, &p)?;
        }
        Ok(())
    }

    pub fn v2_reset_preset(&mut self, preset_id: u16) -> Result<()> {
        self.send_set(cmd::RESET_PRE, &v2_reset_preset_payload(preset_id))
    }
}

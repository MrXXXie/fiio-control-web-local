//! In-memory K17/Gigawit simulator used for tests, the `demo` command and
//! `--mock` runs without hardware.

use super::Transport;
use crate::error::{Error, Result};
use crate::protocol::*;
use std::collections::{BTreeMap, VecDeque};
use std::time::Duration;

pub const DEMO_FREQS: [f64; 10] = [
    31.25, 62.5, 125.0, 250.0, 500.0, 1000.0, 2000.0, 4000.0, 8000.0, 16000.0,
];

fn flat_bands() -> Vec<PeqBand> {
    DEMO_FREQS
        .iter()
        .enumerate()
        .map(|(i, f)| PeqBand::new(i as u8, *f, 0.0, 1.41, FilterType::Peak))
        .collect()
}

fn demo_bands() -> Vec<PeqBand> {
    let gains = [-0.8, -1.9, -2.7, -4.1, -4.7, -3.6, -3.4, -1.2, -2.0, -3.0];
    DEMO_FREQS
        .iter()
        .enumerate()
        .map(|(i, f)| PeqBand::new(i as u8, *f, gains[i], 1.41, FilterType::Peak))
        .collect()
}

struct MockState {
    firmware: String,
    peq_count: u8,
    peq_switch: bool,
    global_gain: f64,
    bands: Vec<PeqBand>,
    peq_pre: u32,
    vol_max: u8,
    vol_output: u8,
    filter_mode: u8,
    balance: i8,
    v2_list: Vec<u16>,
    v2_presets: BTreeMap<u16, PeqPreset>,
    v2_children: BTreeMap<u16, (Vec<u16>, u8)>,
}

impl Default for MockState {
    fn default() -> Self {
        let mut v2_presets = BTreeMap::new();
        v2_presets.insert(
            0,
            PeqPreset {
                preset_id: 0,
                master_gain: 0.0,
                total_band_count: 10,
                bands: flat_bands(),
            },
        );
        v2_presets.insert(
            1,
            PeqPreset {
                preset_id: 1,
                master_gain: -6.5,
                total_band_count: 10,
                bands: demo_bands(),
            },
        );
        v2_presets.insert(
            2,
            PeqPreset {
                preset_id: 2,
                master_gain: 0.0,
                total_band_count: 10,
                bands: flat_bands(),
            },
        );
        v2_presets.insert(
            3,
            PeqPreset {
                preset_id: 3,
                master_gain: -1.0,
                total_band_count: 10,
                bands: flat_bands(),
            },
        );
        let mut v2_children = BTreeMap::new();
        v2_children.insert(2, (vec![1, 3], 0));
        Self {
            firmware: "1.0.4".into(),
            peq_count: 10,
            peq_switch: true,
            global_gain: 0.0,
            bands: flat_bands(),
            peq_pre: 0,
            vol_max: 100,
            vol_output: 0,
            filter_mode: 0,
            balance: 0,
            v2_list: vec![0, 1, 2, 3],
            v2_presets,
            v2_children,
        }
    }
}

impl MockState {
    fn get(&self, cmd: u8, payload: &[u8]) -> Result<Vec<u8>> {
        match cmd {
            cmd::FIRMWARE_VERSION => Ok(self.firmware.as_bytes().to_vec()),
            cmd::PEQ_COUNT => Ok(vec![self.peq_count]),
            cmd::PEQ_SWITCH => Ok(vec![u8::from(self.peq_switch)]),
            cmd::GLOBAL_GAIN => Ok(encode_be((self.global_gain * 10.0).round() as i64, 2)),
            cmd::PEQ_PARAMS => {
                if payload.is_empty() {
                    return Err(Error::Invalid(
                        "PEQ_PARAMS GET requires a band index".into(),
                    ));
                }
                let idx = payload[0] as usize;
                match self.bands.get(idx) {
                    Some(b) => encode_band_payload(b),
                    None => Err(Error::Protocol(format!("no PEQ band at index {idx}"))),
                }
            }
            cmd::PEQ_PRE => Ok(encode_be_min(self.peq_pre as i64)),
            cmd::PEQ_PRE_V2 => {
                let mut v = Vec::with_capacity(1 + self.v2_list.len() * 2);
                v.push(self.v2_list.len() as u8);
                for id in &self.v2_list {
                    v.extend_from_slice(&id.to_be_bytes());
                }
                Ok(v)
            }
            cmd::PEQ_PRESET_PARAMS => {
                if payload.len() < 2 {
                    return Err(Error::Invalid(
                        "PEQ_PRESET_PARAMS GET requires a preset id".into(),
                    ));
                }
                let id = read_u16(&payload[0..2]);
                let preset = self
                    .v2_presets
                    .get(&id)
                    .ok_or_else(|| Error::Protocol(format!("no PEQ V2 preset {id}")))?;
                let mut v = Vec::new();
                v.extend_from_slice(&preset.preset_id.to_be_bytes());
                v.extend(encode_be((preset.master_gain * 10.0).round() as i64, 2));
                v.push(preset.total_band_count);
                for b in &preset.bands {
                    v.extend(encode_v2_band(b));
                }
                Ok(v)
            }
            cmd::PEQ_PRESET_CHILDREN => {
                if payload.len() < 2 {
                    return Err(Error::Invalid(
                        "PEQ_PRESET_CHILDREN GET requires a preset id".into(),
                    ));
                }
                let id = read_u16(&payload[0..2]);
                let (children, active) = self
                    .v2_children
                    .get(&id)
                    .cloned()
                    .unwrap_or_else(|| (Vec::new(), 255));
                let mut v = Vec::new();
                v.extend_from_slice(&id.to_be_bytes());
                v.extend_from_slice(&(children.len() as u16).to_be_bytes());
                v.push(active);
                for c in children {
                    v.extend_from_slice(&c.to_be_bytes());
                }
                Ok(v)
            }
            cmd::VOL_MAX => Ok(vec![self.vol_max]),
            cmd::VOL_OUTPUT => Ok(vec![self.vol_output]),
            cmd::FILTER_MODE => Ok(vec![self.filter_mode]),
            cmd::VOL_BALANCE => Ok(set_balance_payload(self.balance)),
            cmd::UAC_VERSION => Ok(vec![1, 0]),
            cmd::PEQ_NAME => {
                let id = if payload.len() >= 2 {
                    read_u16(&payload[0..2])
                } else {
                    self.peq_pre as u16
                };
                Ok(format!("Mock preset {id}").into_bytes())
            }
            cmd::LED_LIGHT | cmd::LED_CTRL => Ok(vec![0]),
            other => Err(Error::Unsupported(format!(
                "mock device does not implement GET {} ({other})",
                cmd_name(other)
            ))),
        }
    }

    fn set(&mut self, cmd: u8, payload: &[u8]) -> Result<()> {
        match cmd {
            cmd::PEQ_PARAMS => {
                let band = decode_band_payload(payload)?;
                let idx = band.position as usize;
                if idx >= self.bands.len() {
                    self.bands.resize(
                        idx + 1,
                        PeqBand::new(0, 1000.0, 0.0, 1.41, FilterType::Peak),
                    );
                }
                self.bands[idx] = band;
            }
            cmd::GLOBAL_GAIN => {
                if payload.len() < 2 {
                    return Err(Error::Invalid("GLOBAL_GAIN requires 2 bytes".into()));
                }
                self.global_gain = read_i16(&payload[0..2]) as f64 / 10.0;
            }
            cmd::PEQ_SWITCH => {
                self.peq_switch = payload.first().copied().unwrap_or(0) != 0;
            }
            cmd::PEQ_PRE => {
                self.peq_pre = decode_be(payload, false) as u32;
            }
            cmd::PEQ_PRE_V2 => {
                self.v2_list = v2_parse_preset_list(payload)?;
            }
            cmd::PEQ_PRESET_PARAMS => {
                if payload.len() < 5 {
                    return Err(Error::Invalid("PEQ_PRESET_PARAMS payload too short".into()));
                }
                let id = read_u16(&payload[0..2]);
                let master_gain = read_i16(&payload[2..4]) as f64 / 10.0;
                let total = payload[4];
                let rest = payload.len() - 5;
                if rest % V2_BAND_BYTES != 0 {
                    return Err(Error::Invalid(
                        "PEQ_PRESET_PARAMS band data misaligned".into(),
                    ));
                }
                let entry = self.v2_presets.entry(id).or_insert_with(|| PeqPreset {
                    preset_id: id,
                    master_gain: 0.0,
                    total_band_count: total,
                    bands: flat_bands(),
                });
                entry.master_gain = master_gain;
                if total > 0 {
                    entry.total_band_count = total;
                }
                for i in 0..rest / V2_BAND_BYTES {
                    let off = 5 + i * V2_BAND_BYTES;
                    let band = decode_v2_band(&payload[off..off + V2_BAND_BYTES], total.max(1))?;
                    let pos = band.position as usize;
                    if pos >= entry.bands.len() {
                        entry.bands.resize(
                            pos + 1,
                            PeqBand::new(0, 1000.0, 0.0, 1.41, FilterType::Peak),
                        );
                    }
                    entry.bands[pos] = band;
                }
            }
            cmd::PEQ_PRESET_CHILDREN => {
                if payload.len() == 3 {
                    let id = read_u16(&payload[0..2]);
                    let active = payload[2];
                    self.v2_children
                        .entry(id)
                        .or_insert_with(|| (Vec::new(), 255))
                        .1 = active;
                } else if payload.len() >= 5 {
                    let id = read_u16(&payload[0..2]);
                    let count = read_u16(&payload[2..4]) as usize;
                    let active = payload[4];
                    let rest = payload.len() - 5;
                    let mut children = Vec::with_capacity(rest / 2);
                    for i in 0..rest / 2 {
                        let off = 5 + i * 2;
                        children.push(read_u16(&payload[off..off + 2]));
                    }
                    if children.len() >= count {
                        self.v2_children
                            .entry(id)
                            .or_insert_with(|| (Vec::new(), 255))
                            .0 = children;
                        self.v2_children
                            .entry(id)
                            .or_insert_with(|| (Vec::new(), 255))
                            .1 = active;
                    } else {
                        let entry = self
                            .v2_children
                            .entry(id)
                            .or_insert_with(|| (Vec::new(), 255));
                        entry.0.extend(children);
                        entry.1 = active;
                    }
                }
            }
            cmd::RESET_PRE => {
                if payload.len() == 2 {
                    let id = read_u16(&payload[0..2]);
                    if let Some(p) = self.v2_presets.get_mut(&id) {
                        p.bands = flat_bands();
                        p.master_gain = 0.0;
                    }
                } else {
                    for b in &mut self.bands {
                        b.gain = 0.0;
                    }
                }
            }
            cmd::RESET_ALL_PRE => {
                for p in self.v2_presets.values_mut() {
                    p.bands = flat_bands();
                    p.master_gain = 0.0;
                }
                for b in &mut self.bands {
                    b.gain = 0.0;
                }
            }
            cmd::VOL_MAX => self.vol_max = payload.first().copied().unwrap_or(0),
            cmd::VOL_OUTPUT => self.vol_output = payload.first().copied().unwrap_or(0),
            cmd::FILTER_MODE => self.filter_mode = payload.first().copied().unwrap_or(0),
            cmd::VOL_BALANCE => {
                if payload.len() >= 2 {
                    let left = payload[0] as i8;
                    let right = payload[1] as i8;
                    self.balance = if left == 0 { right } else { left };
                }
            }
            cmd::PEQ_SAVE => {}
            cmd::PEQ_NAME => {}
            other => {
                return Err(Error::Unsupported(format!(
                    "mock device does not implement SET {} ({other})",
                    cmd_name(other)
                )))
            }
        }
        Ok(())
    }
}

pub struct MockTransport {
    state: MockState,
    out: VecDeque<Vec<u8>>,
}

impl Default for MockTransport {
    fn default() -> Self {
        Self::new()
    }
}

impl MockTransport {
    pub fn new() -> Self {
        Self {
            state: MockState::default(),
            out: VecDeque::new(),
        }
    }

    /// Snapshot of the simulated V2 presets (used by the demo printer).
    pub fn v2_presets(&self) -> &BTreeMap<u16, PeqPreset> {
        &self.state.v2_presets
    }
}

impl Transport for MockTransport {
    fn description(&self) -> String {
        "mock K17 (in-memory)".into()
    }

    fn send(&mut self, data: &[u8]) -> Result<()> {
        let frame = parse_frame(data)
            .ok_or_else(|| Error::Protocol(format!("mock: invalid frame: {}", hex(data))))?;
        let seq = frame.seq;
        let cmd = frame.cmd;
        let payload = frame.payload.to_vec();
        if frame.head == HEAD_GET {
            let resp = self.state.get(cmd, &payload)?;
            let out = build_frame(HEAD_GET, cmd, &resp, seq)?;
            self.out.push_back(out);
        } else {
            self.state.set(cmd, &payload)?;
        }
        Ok(())
    }

    fn recv(&mut self, _timeout: Duration) -> Result<Option<Vec<u8>>> {
        if let Some(f) = self.out.pop_front() {
            return Ok(Some(f));
        }
        std::thread::sleep(Duration::from_millis(2));
        Ok(None)
    }
}

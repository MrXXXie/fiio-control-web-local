//! FiiO SC / Gigawit control protocol.
//!
//! Wire format reconstructed from FiiO Control Web (`index-CZ3OZ0pc.js`) and
//! cross-checked against strings in the Android app (4.3.0):
//!
//! ```text
//! [head] [start] [seq_hi] [seq_lo] [cmd] [len] [payload...] [crc8] [0xEE]
//! ```
//!
//! * GET frame: head = 0xBB, start = 0x0B
//! * SET frame: head = 0xAA, start = 0x0A
//! * CRC-8 is a table lookup over bytes `0..6+len` (header + payload), initial 0.
//! * Multi-byte integers are big-endian.
//! * On HID the report id is chosen from the product name; on serial the raw
//!   frame is written directly (57600 baud in the official web UI).

use crate::error::{Error, Result};
use serde::{Deserialize, Serialize};
use std::str::FromStr;

// ---------------------------------------------------------------------------
// Frame constants
// ---------------------------------------------------------------------------

pub const HEAD_SET: u8 = 0xAA;
pub const START_SET: u8 = 0x0A;
pub const HEAD_GET: u8 = 0xBB;
pub const START_GET: u8 = 0x0B;
pub const STOP: u8 = 0xEE;

/// Maximum payload that fits in one 64-byte HID output report
/// (64 - 1 report id - 6 header - 1 crc - 1 stop = 55; the web code uses 56
/// for the report without an id prefix, and 55 with a report id).
pub const MAX_HID_PAYLOAD: usize = 56;
pub const MAX_SERIAL_PAYLOAD: usize = 255;

/// Feature IDs from the newer Gigawit command builder (`In(feature, cmd, payload)`).
/// The SC protocol used by K17/K19 does not carry a feature byte.
pub mod feature {
    pub const CORE: u8 = 0;
    pub const EARBUD: u8 = 1;
    pub const VOICE_UI: u8 = 3;
    pub const DEBUG: u8 = 4;
    pub const MUSIC_PROCESSING: u8 = 5;
    pub const DFU: u8 = 6;
    pub const HANDSET_SERVICE: u8 = 7;
    pub const AUDIO_CURATION: u8 = 8;
    pub const FIT_TEST: u8 = 9;
    pub const VOICE_ENHANCEMENT: u8 = 10;
    pub const UI_USER_CONFIG: u8 = 11;
    pub const STATISTICS: u8 = 12;
    pub const BATTERY: u8 = 13;
    pub const APP_GIGAWIT: u8 = 24;
    pub const APP_CUSTOMER: u8 = 25;
}

/// Command IDs (enum `De` in the official web bundle).
pub mod cmd {
    pub const VOL_MAX: u8 = 1;
    pub const VOL_OUTPUT: u8 = 2;
    pub const FILTER_MODE: u8 = 4;
    pub const LED_LIGHT: u8 = 6;
    pub const VOL_BALANCE: u8 = 7;
    pub const VOL_OUTPUT_SWITCH: u8 = 8;
    pub const FIRMWARE_VERSION: u8 = 11;
    pub const SCREEN_ORIENTATION: u8 = 16;
    pub const LANGUAGE: u8 = 17;
    pub const MIC_SWITCH: u8 = 18;
    pub const PEQ_PARAMS: u8 = 21;
    pub const PEQ_PRE: u8 = 22;
    pub const GLOBAL_GAIN: u8 = 23;
    pub const PEQ_COUNT: u8 = 24;
    pub const PEQ_SAVE: u8 = 25;
    pub const PEQ_SWITCH: u8 = 26;
    pub const RESET_PRE: u8 = 27;
    pub const RESET_ALL_PRE: u8 = 28;
    pub const MIC_MONITOR_SWITCH: u8 = 29;
    pub const MIC_MONITOR_VOL: u8 = 30;
    pub const UAC_VERSION: u8 = 32;
    pub const RESET_TO_FACTORY: u8 = 33;
    pub const MIC_VOL: u8 = 34;
    pub const PEQ_NAME: u8 = 48;
    pub const LED_CTRL: u8 = 51;
    pub const MIC_NR_LEVEL: u8 = 52;
    pub const GAIN_3D: u8 = 53;
    pub const REVERB_LEVEL: u8 = 54;
    pub const CHANNEL71_CONFIG: u8 = 55;
    pub const CHANNEL71_SWITCH: u8 = 56;
    pub const CHANNEL71_RESET: u8 = 57;
    pub const CHANNEL71_GAIN: u8 = 58;
    pub const SPACE_SIZE: u8 = 61;
    pub const ENVIRONMENT_AMBIENCE: u8 = 62;
    pub const BT_NAME: u8 = 64;
    pub const BT_MULTIPOINT: u8 = 65;
    pub const BT_SUPPORTED_CODECS: u8 = 66;
    pub const BT_AVAILABLE_CODECS: u8 = 67;
    pub const BT_CURRENT_CODEC: u8 = 68;
    pub const BT_APTX_ADAPTIVE_MODE: u8 = 69;
    pub const BT_LDAC_MODE: u8 = 70;
    pub const BT_PAIRED_DEVICES: u8 = 71;
    pub const BT_SCAN_DEVICES: u8 = 73;
    pub const BT_PAIR: u8 = 74;
    pub const BT_UNPAIR: u8 = 75;
    pub const BT_CONNECT: u8 = 76;
    pub const BT_LE_AUDIO_MODE: u8 = 77;
    pub const BT_LE_AUDIO_BROADCAST_CONFIG: u8 = 78;
    pub const BT_CLEAR_ALL_PAIRED_DEVICES: u8 = 79;
    pub const BT_PAIRING_STATUS: u8 = 80;
    pub const BT_WORK_MODE: u8 = 81;
    pub const REVERB_DRY: u8 = 84;
    pub const REVERB_WET: u8 = 85;
    pub const REVERB_SURROUND_DRY: u8 = 86;
    pub const REVERB_SURROUND_WET: u8 = 87;
    pub const PEQ_PRE_V2: u8 = 96;
    pub const PEQ_PRESET_PARAMS: u8 = 97;
    pub const PEQ_PRESET_CHILDREN: u8 = 98;
}

pub fn cmd_name(cmd: u8) -> &'static str {
    match cmd {
        cmd::VOL_MAX => "VOL_MAX",
        cmd::VOL_OUTPUT => "VOL_OUTPUT",
        cmd::FILTER_MODE => "FILTER_MODE",
        cmd::LED_LIGHT => "LED_LIGHT",
        cmd::VOL_BALANCE => "VOL_BALANCE",
        cmd::VOL_OUTPUT_SWITCH => "VOL_OUTPUT_SWITCH",
        cmd::FIRMWARE_VERSION => "FIRMWARE_VERSION",
        cmd::SCREEN_ORIENTATION => "SCREEN_ORIENTATION",
        cmd::LANGUAGE => "LANGUAGE",
        cmd::MIC_SWITCH => "MIC_SWITCH",
        cmd::PEQ_PARAMS => "PEQ_PARAMS",
        cmd::PEQ_PRE => "PEQ_PRE",
        cmd::GLOBAL_GAIN => "GLOBAL_GAIN",
        cmd::PEQ_COUNT => "PEQ_COUNT",
        cmd::PEQ_SAVE => "PEQ_SAVE",
        cmd::PEQ_SWITCH => "PEQ_SWITCH",
        cmd::RESET_PRE => "RESET_PRE",
        cmd::RESET_ALL_PRE => "RESET_ALL_PRE",
        cmd::MIC_MONITOR_SWITCH => "MIC_MONITOR_SWITCH",
        cmd::MIC_MONITOR_VOL => "MIC_MONITOR_VOL",
        cmd::UAC_VERSION => "UAC_VERSION",
        cmd::RESET_TO_FACTORY => "RESET_TO_FACTORY",
        cmd::MIC_VOL => "MIC_VOL",
        cmd::PEQ_NAME => "PEQ_NAME",
        cmd::LED_CTRL => "LED_CTRL",
        cmd::MIC_NR_LEVEL => "MIC_NR_LEVEL",
        cmd::GAIN_3D => "GAIN_3D",
        cmd::REVERB_LEVEL => "REVERB_LEVEL",
        cmd::CHANNEL71_CONFIG => "CHANNEL71_CONFIG",
        cmd::CHANNEL71_SWITCH => "CHANNEL71_SWITCH",
        cmd::CHANNEL71_RESET => "CHANNEL71_RESET",
        cmd::CHANNEL71_GAIN => "CHANNEL71_GAIN",
        cmd::SPACE_SIZE => "SPACE_SIZE",
        cmd::ENVIRONMENT_AMBIENCE => "ENVIRONMENT_AMBIENCE",
        cmd::BT_NAME => "BT_NAME",
        cmd::BT_MULTIPOINT => "BT_MULTIPOINT",
        cmd::BT_SUPPORTED_CODECS => "BT_SUPPORTED_CODECS",
        cmd::BT_AVAILABLE_CODECS => "BT_AVAILABLE_CODECS",
        cmd::BT_CURRENT_CODEC => "BT_CURRENT_CODEC",
        cmd::BT_APTX_ADAPTIVE_MODE => "BT_APTX_ADAPTIVE_MODE",
        cmd::BT_LDAC_MODE => "BT_LDAC_MODE",
        cmd::BT_PAIRED_DEVICES => "BT_PAIRED_DEVICES",
        cmd::BT_SCAN_DEVICES => "BT_SCAN_DEVICES",
        cmd::BT_PAIR => "BT_PAIR",
        cmd::BT_UNPAIR => "BT_UNPAIR",
        cmd::BT_CONNECT => "BT_CONNECT",
        cmd::BT_LE_AUDIO_MODE => "BT_LE_AUDIO_MODE",
        cmd::BT_LE_AUDIO_BROADCAST_CONFIG => "BT_LE_AUDIO_BROADCAST_CONFIG",
        cmd::BT_CLEAR_ALL_PAIRED_DEVICES => "BT_CLEAR_ALL_PAIRED_DEVICES",
        cmd::BT_PAIRING_STATUS => "BT_PAIRING_STATUS",
        cmd::BT_WORK_MODE => "BT_WORK_MODE",
        cmd::REVERB_DRY => "REVERB_DRY",
        cmd::REVERB_WET => "REVERB_WET",
        cmd::REVERB_SURROUND_DRY => "REVERB_SURROUND_DRY",
        cmd::REVERB_SURROUND_WET => "REVERB_SURROUND_WET",
        cmd::PEQ_PRE_V2 => "PEQ_PRE_V2",
        cmd::PEQ_PRESET_PARAMS => "PEQ_PRESET_PARAMS",
        cmd::PEQ_PRESET_CHILDREN => "PEQ_PRESET_CHILDREN",
        _ => "UNKNOWN",
    }
}

// ---------------------------------------------------------------------------
// CRC-8 (table copied verbatim from the official web bundle, `B4e`)
// ---------------------------------------------------------------------------

#[rustfmt::skip]
const CRC8_TABLE: [u8; 256] = [
    0,94,188,226,97,63,221,131,194,156,126,32,163,253,31,65,
    157,195,33,127,252,162,64,30,95,1,227,189,62,96,130,220,
    35,125,159,193,66,28,254,160,225,191,93,3,128,222,60,98,
    190,224,2,92,223,129,99,61,124,34,192,158,29,67,161,255,
    70,24,250,164,39,121,155,197,132,218,56,102,229,187,89,7,
    219,133,103,57,186,228,6,88,25,71,165,251,120,38,196,154,
    101,59,217,135,4,90,184,230,167,249,27,69,198,152,122,36,
    248,166,68,26,153,199,37,123,58,100,134,216,91,5,231,185,
    140,210,48,110,237,179,81,15,78,16,242,172,47,113,147,205,
    17,79,173,243,112,46,204,146,211,141,111,49,178,236,14,80,
    175,241,19,77,206,144,114,44,109,51,209,143,12,82,176,238,
    50,108,142,208,83,13,239,177,240,174,76,18,145,207,45,115,
    202,148,118,40,171,245,23,73,8,86,180,234,105,55,213,139,
    87,9,235,181,54,104,138,212,149,203,41,119,244,170,72,22,
    233,183,85,11,136,214,52,106,43,117,151,201,74,20,246,168,
    116,42,200,150,21,75,169,247,182,232,10,84,215,137,107,53,
];

pub fn crc8(data: &[u8]) -> u8 {
    let mut t: u8 = 0;
    for &b in data {
        t = CRC8_TABLE[(t ^ b) as usize];
    }
    t
}

// ---------------------------------------------------------------------------
// Sequence counter and frame codec
// ---------------------------------------------------------------------------

/// Mirrors `let u8 = 0; F4e() { const e = u8; u8 = (e === 65535) ? 0 : e + 1; return e; }`
#[derive(Debug, Clone, Default)]
pub struct Seq(u16);

impl Seq {
    pub fn new() -> Self {
        Self(0)
    }

    pub fn next(&mut self) -> u16 {
        let v = self.0;
        self.0 = if v == u16::MAX { 0 } else { v + 1 };
        v
    }
}

/// Build a GET or SET frame. `head` must be `HEAD_GET` or `HEAD_SET`.
pub fn build_frame(head: u8, cmd: u8, payload: &[u8], seq: u16) -> Result<Vec<u8>> {
    let start = match head {
        HEAD_GET => START_GET,
        HEAD_SET => START_SET,
        _ => return Err(Error::Invalid(format!("bad frame head 0x{head:02X}"))),
    };
    if payload.len() > 255 {
        return Err(Error::Invalid(format!(
            "payload too long: {} bytes (max 255)",
            payload.len()
        )));
    }
    let mut body = Vec::with_capacity(6 + payload.len() + 2);
    body.push(head);
    body.push(start);
    body.push((seq >> 8) as u8);
    body.push((seq & 0xFF) as u8);
    body.push(cmd);
    body.push(payload.len() as u8);
    body.extend_from_slice(payload);
    let crc = crc8(&body);
    body.push(crc);
    body.push(STOP);
    Ok(body)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedFrame<'a> {
    pub head: u8,
    pub start: u8,
    pub seq: u16,
    pub cmd: u8,
    pub payload: &'a [u8],
    /// Number of bytes consumed from the start of the buffer.
    pub total: usize,
}

/// Parse one frame at the start of `buf`. Trailing padding (HID reports are
/// zero padded) is ignored.
pub fn parse_frame(buf: &[u8]) -> Option<ParsedFrame<'_>> {
    if buf.len() < 8 {
        return None;
    }
    let head = buf[0];
    let start = buf[1];
    let ok = (head == HEAD_GET && start == START_GET) || (head == HEAD_SET && start == START_SET);
    if !ok {
        return None;
    }
    let len = buf[5] as usize;
    let n = 6 + len;
    if buf.len() < n + 2 {
        return None;
    }
    if crc8(&buf[..n]) != buf[n] || buf[n + 1] != STOP {
        return None;
    }
    Some(ParsedFrame {
        head,
        start,
        seq: u16::from_be_bytes([buf[2], buf[3]]),
        cmd: buf[4],
        payload: &buf[6..n],
        total: n + 2,
    })
}

/// Count bytes until a plausible frame start (`0xBB 0x0B` or `0xAA 0x0A`).
pub fn find_frame_start(buf: &[u8]) -> Option<usize> {
    buf.iter()
        .position(|b| *b == HEAD_GET || *b == HEAD_SET)
}

pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02X}")).collect()
}

pub fn parse_hex(s: &str) -> Result<Vec<u8>> {
    let cleaned: String = s
        .chars()
        .filter(|c| !c.is_whitespace() && *c != ',' && *c != ':' && *c != '-')
        .collect();
    if cleaned.len() % 2 != 0 {
        return Err(Error::Invalid("hex string must have an even length".into()));
    }
    let mut out = Vec::with_capacity(cleaned.len() / 2);
    let bytes = cleaned.as_bytes();
    for i in (0..bytes.len()).step_by(2) {
        let part = std::str::from_utf8(&bytes[i..i + 2])
            .map_err(|_| Error::Invalid("invalid hex".into()))?;
        out.push(
            u8::from_str_radix(part, 16).map_err(|_| Error::Invalid(format!("bad hex: {part}")))?,
        );
    }
    Ok(out)
}

// ---------------------------------------------------------------------------
// Big-endian value helpers
// ---------------------------------------------------------------------------

/// Encode `value` as big-endian bytes using exactly `len` bytes (1..=4).
pub fn encode_be(value: i64, len: usize) -> Vec<u8> {
    let v = value as u64;
    (0..len)
        .rev()
        .map(|i| ((v >> (i * 8)) & 0xFF) as u8)
        .collect()
}

/// Minimal big-endian encoding (used for preset ids in legacy commands).
pub fn encode_be_min(value: i64) -> Vec<u8> {
    let mut n = 1usize;
    let v = value as u64;
    while n < 4 && (v >> (n * 8)) != 0 {
        n += 1;
    }
    encode_be(value, n)
}

/// Decode big-endian bytes. When `signed` is true the value is sign extended.
pub fn decode_be(bytes: &[u8], signed: bool) -> i64 {
    let mut r: u64 = 0;
    for &b in bytes {
        r = (r << 8) | b as u64;
    }
    if signed && !bytes.is_empty() && bytes.len() < 8 {
        let bits = bytes.len() * 8;
        let shift = 64 - bits;
        ((r << shift) as i64) >> shift
    } else {
        r as i64
    }
}

pub fn read_u16(bytes: &[u8]) -> u16 {
    let mut v: u16 = 0;
    for &b in bytes {
        v = (v << 8) | b as u16;
    }
    v
}

pub fn read_i16(bytes: &[u8]) -> i16 {
    let mut v: i16 = 0;
    for &b in bytes {
        v = (v << 8) | b as i16;
    }
    v
}

// ---------------------------------------------------------------------------
// PEQ data model
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[repr(u8)]
pub enum FilterType {
    Peak = 0,
    LowShelf = 1,
    HighShelf = 2,
    BandPass = 3,
    LowPass = 4,
    HighPass = 5,
    AllPass = 6,
}

impl FilterType {
    pub fn from_u8(v: u8) -> Result<Self> {
        match v {
            0 => Ok(Self::Peak),
            1 => Ok(Self::LowShelf),
            2 => Ok(Self::HighShelf),
            3 => Ok(Self::BandPass),
            4 => Ok(Self::LowPass),
            5 => Ok(Self::HighPass),
            6 => Ok(Self::AllPass),
            _ => Err(Error::Invalid(format!("unknown filter type {v}"))),
        }
    }

    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Peak => "peak",
            Self::LowShelf => "low_shelf",
            Self::HighShelf => "high_shelf",
            Self::BandPass => "band_pass",
            Self::LowPass => "low_pass",
            Self::HighPass => "high_pass",
            Self::AllPass => "all_pass",
        }
    }
}

impl std::fmt::Display for FilterType {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for FilterType {
    type Err = Error;

    fn from_str(s: &str) -> Result<Self> {
        match s.trim().to_ascii_lowercase().replace('-', "_").as_str() {
            "peak" | "peaking" | "pk" | "0" => Ok(Self::Peak),
            "low_shelf" | "lowshelf" | "ls" | "1" => Ok(Self::LowShelf),
            "high_shelf" | "highshelf" | "hs" | "2" => Ok(Self::HighShelf),
            "band_pass" | "bandpass" | "bp" | "3" => Ok(Self::BandPass),
            "low_pass" | "lowpass" | "lp" | "4" => Ok(Self::LowPass),
            "high_pass" | "highpass" | "hp" | "5" => Ok(Self::HighPass),
            "all_pass" | "allpass" | "ap" | "6" => Ok(Self::AllPass),
            other => Err(Error::Invalid(format!("unknown filter type: {other}"))),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PeqBand {
    pub position: u8,
    pub frequency: f64,
    pub gain: f64,
    pub q_value: f64,
    pub filter_type: FilterType,
}

impl PeqBand {
    pub fn new(position: u8, frequency: f64, gain: f64, q_value: f64, filter_type: FilterType) -> Self {
        Self {
            position,
            frequency,
            gain,
            q_value,
            filter_type,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PeqPreset {
    pub preset_id: u16,
    pub master_gain: f64,
    #[serde(default)]
    pub total_band_count: u8,
    #[serde(default)]
    pub bands: Vec<PeqBand>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChildrenInfo {
    pub preset_id: u16,
    pub total_child_count: u16,
    pub active_child_index: u8,
    pub child_ids: Vec<u16>,
}

// ---------------------------------------------------------------------------
// Legacy (single-band) commands
// ---------------------------------------------------------------------------

fn validate_band_legacy(band: &PeqBand) -> Result<()> {
    if !(-12.0..=12.0).contains(&band.gain) {
        return Err(Error::Invalid(format!("band gain {} out of range -12..12", band.gain)));
    }
    if !(20.0..=20_000.0).contains(&band.frequency) {
        return Err(Error::Invalid(format!(
            "band frequency {} out of range 20..20000",
            band.frequency
        )));
    }
    if !(0.25..=8.0).contains(&band.q_value) {
        return Err(Error::Invalid(format!("band Q {} out of range 0.25..8", band.q_value)));
    }
    Ok(())
}

/// `GN(position, frequency, gain, q, filterType)` -> 8-byte PEQ_PARAMS payload:
/// `[position, gain*10 (i16), frequency (u16), q*100 (u16), filterType]`.
pub fn encode_band_payload(band: &PeqBand) -> Result<Vec<u8>> {
    validate_band_legacy(band)?;
    let mut v = Vec::with_capacity(8);
    v.push(band.position);
    v.extend(encode_be((band.gain * 10.0).round() as i64, 2));
    v.extend(encode_be(band.frequency.round() as i64, 2));
    v.extend(encode_be((band.q_value * 100.0).round() as i64, 2));
    v.push(band.filter_type as u8);
    Ok(v)
}

/// Decode the 8-byte PEQ_PARAMS payload (byte offsets from enum `mn`).
pub fn decode_band_payload(payload: &[u8]) -> Result<PeqBand> {
    if payload.len() < 8 {
        return Err(Error::Protocol(format!(
            "PEQ_PARAMS payload too short: {} bytes",
            payload.len()
        )));
    }
    let filter_type = FilterType::from_u8(payload[7])?;
    Ok(PeqBand {
        position: payload[0],
        gain: read_i16(&payload[1..3]) as f64 / 10.0,
        frequency: read_u16(&payload[3..5]) as f64,
        q_value: read_u16(&payload[5..7]) as f64 / 100.0,
        filter_type,
    })
}

pub fn get_peq_params_payload(band: u8) -> Vec<u8> {
    vec![band]
}

pub fn get_peq_pre_payload() -> Vec<u8> {
    Vec::new()
}

pub fn set_peq_pre_payload(preset_id: u32) -> Vec<u8> {
    encode_be_min(preset_id as i64)
}

pub fn get_global_gain_payload() -> Vec<u8> {
    Vec::new()
}

pub fn set_global_gain_payload(gain_db: f64) -> Result<Vec<u8>> {
    validate_gain(gain_db)?;
    Ok(encode_be((gain_db * 10.0).round() as i64, 2))
}

pub fn get_peq_switch_payload() -> Vec<u8> {
    Vec::new()
}

pub fn set_peq_switch_payload(on: bool) -> Vec<u8> {
    vec![if on { 1 } else { 0 }]
}

pub fn get_vol_max_payload() -> Vec<u8> {
    Vec::new()
}

pub fn set_vol_max_payload(v: u8) -> Vec<u8> {
    vec![v]
}

pub fn set_vol_output_payload(v: u8) -> Vec<u8> {
    vec![v]
}

pub fn set_filter_mode_payload(mode: u8) -> Vec<u8> {
    vec![mode]
}

pub fn set_balance_payload(balance: i8) -> Vec<u8> {
    if balance > 0 {
        vec![0, balance as u8]
    } else if balance < 0 {
        vec![balance as u8, 0]
    } else {
        vec![0, 0]
    }
}

pub fn get_peq_name_payload(preset_id: u32) -> Vec<u8> {
    encode_be_min(preset_id as i64)
}

pub fn set_peq_name_payload(preset_id: u32, name: &str) -> Vec<u8> {
    let mut v = encode_be_min(preset_id as i64);
    v.extend_from_slice(name.as_bytes());
    v
}

pub fn set_peq_save_payload(save: bool) -> Vec<u8> {
    vec![if save { 1 } else { 0 }]
}

pub fn reset_peq_payload() -> Vec<u8> {
    Vec::new()
}

// ---------------------------------------------------------------------------
// PEQ V2 (preset list / preset params / children)
// ---------------------------------------------------------------------------

pub const V2_BAND_BYTES: usize = 8;
pub const V2_MAX_BANDS_PER_PACKET: usize = 6;
pub const V2_MAX_PRESET_IDS: usize = 27;

fn validate_gain(gain_db: f64) -> Result<()> {
    if !(-12.0..=12.0).contains(&gain_db) {
        return Err(Error::Invalid(format!("gain {gain_db} dB out of range -12..12")));
    }
    Ok(())
}

fn validate_band_v2(band: &PeqBand, total_band_count: u8) -> Result<()> {
    if band.position >= total_band_count {
        return Err(Error::Invalid(format!(
            "band position {} >= totalBandCount {}",
            band.position, total_band_count
        )));
    }
    validate_gain(band.gain)?;
    if !(20.0..=20_000.0).contains(&band.frequency) {
        return Err(Error::Invalid(format!(
            "band frequency {} out of range 20..20000",
            band.frequency
        )));
    }
    if !(0.25..=8.0).contains(&band.q_value) {
        return Err(Error::Invalid(format!("band Q {} out of range 0.25..8", band.q_value)));
    }
    if band.filter_type as u8 > 5 {
        return Err(Error::Invalid(format!(
            "filter type {} is not allowed in PEQ V2 (0..=5)",
            band.filter_type
        )));
    }
    Ok(())
}

/// Encode one 8-byte V2 band:
/// `[position, gain*10 (i16), frequency (u16), q*100 (u16), filterType]`.
pub fn encode_v2_band(band: &PeqBand) -> Vec<u8> {
    let mut v = Vec::with_capacity(V2_BAND_BYTES);
    v.push(band.position);
    v.extend(encode_be((band.gain * 10.0).round() as i64, 2));
    v.extend(encode_be(band.frequency.round() as i64, 2));
    v.extend(encode_be((band.q_value * 100.0).round() as i64, 2));
    v.push(band.filter_type as u8);
    v
}

pub fn decode_v2_band(chunk: &[u8], total_band_count: u8) -> Result<PeqBand> {
    if chunk.len() < V2_BAND_BYTES {
        return Err(Error::Protocol("PEQ V2 band chunk too short".into()));
    }
    let position = chunk[0];
    if position >= total_band_count {
        return Err(Error::Protocol(format!(
            "PEQ V2 band position {position} >= totalBandCount {total_band_count}"
        )));
    }
    let gain = read_i16(&chunk[1..3]) as f64 / 10.0;
    let frequency = read_u16(&chunk[3..5]) as f64;
    let q_value = read_u16(&chunk[5..7]) as f64 / 100.0;
    if !(20.0..=20_000.0).contains(&frequency) {
        return Err(Error::Protocol(format!(
            "PEQ V2 frequency {frequency} out of protocol range"
        )));
    }
    if !(0.25..=8.0).contains(&q_value) {
        return Err(Error::Protocol(format!(
            "PEQ V2 Q {q_value} out of protocol range"
        )));
    }
    if chunk[7] > 5 {
        return Err(Error::Protocol(format!(
            "PEQ V2 filter type {} is invalid",
            chunk[7]
        )));
    }
    Ok(PeqBand {
        position,
        frequency,
        gain,
        q_value,
        filter_type: FilterType::from_u8(chunk[7])?,
    })
}

/// GET PEQ_PRE_V2 (96): retrieve the list of preset ids.
pub fn v2_get_preset_list_payload() -> Vec<u8> {
    Vec::new()
}

/// `z4e(ids)` -> SET PEQ_PRE_V2 payload: `[count, id0(u16), id1(u16), ...]`.
pub fn v2_set_preset_list_payload(ids: &[u16]) -> Result<Vec<u8>> {
    if ids.is_empty() || ids.len() > V2_MAX_PRESET_IDS {
        return Err(Error::Invalid(format!(
            "preset id count must be 1..={V2_MAX_PRESET_IDS}, got {}",
            ids.len()
        )));
    }
    let mut v = Vec::with_capacity(1 + ids.len() * 2);
    v.push(ids.len() as u8);
    for &id in ids {
        v.extend_from_slice(&id.to_be_bytes());
    }
    if v.len() > MAX_HID_PAYLOAD {
        return Err(Error::Invalid(format!(
            "PEQ V2 preset list payload too long: {} > {MAX_HID_PAYLOAD}",
            v.len()
        )));
    }
    Ok(v)
}

pub fn v2_parse_preset_list(payload: &[u8]) -> Result<Vec<u16>> {
    if payload.is_empty() {
        return Err(Error::Protocol("PEQ V2 preset list payload empty".into()));
    }
    let count = payload[0] as usize;
    if payload.len() != 1 + count * 2 {
        return Err(Error::Protocol(format!(
            "PEQ V2 preset list length mismatch: count={count}, len={}",
            payload.len()
        )));
    }
    let mut ids = Vec::with_capacity(count);
    for i in 0..count {
        let off = 1 + i * 2;
        ids.push(read_u16(&payload[off..off + 2]));
    }
    Ok(ids)
}

pub fn v2_get_preset_params_payload(preset_id: u16) -> Vec<u8> {
    preset_id.to_be_bytes().to_vec()
}

/// `c8(preset)` -> one or more SET PEQ_PRESET_PARAMS payloads.
///
/// Payload layout: `[presetId(u16), masterGain*10(i16), totalBandCount(u8),
/// (position(u8), gain*10(i16), frequency(u16), q*100(u16), filterType(u8))*]`.
/// At most 6 bands per packet (8 bytes each), matching the web implementation.
pub fn v2_set_preset_params_payloads(
    preset: &PeqPreset,
    max_payload: usize,
) -> Result<Vec<Vec<u8>>> {
    let master_gain = {
        // round to 0.1 dB like the firmware expects
        let g = (preset.master_gain * 10.0).round() / 10.0;
        validate_gain(g)?;
        g
    };

    if preset.bands.is_empty() {
        let mut v = Vec::with_capacity(4);
        v.extend_from_slice(&preset.preset_id.to_be_bytes());
        v.extend(encode_be((master_gain * 10.0).round() as i64, 2));
        return Ok(vec![v]);
    }

    let max_bands_by_size = max_payload.saturating_sub(5) / V2_BAND_BYTES;
    let max_bands = max_bands_by_size.min(V2_MAX_BANDS_PER_PACKET).max(1);

    let mut seen = std::collections::HashSet::new();
    for band in &preset.bands {
        validate_band_v2(band, preset.total_band_count)?;
        if !seen.insert(band.position) {
            return Err(Error::Invalid(format!(
                "duplicate band position {}",
                band.position
            )));
        }
    }

    let mut payloads = Vec::new();
    for chunk in preset.bands.chunks(max_bands) {
        let mut v = Vec::with_capacity(5 + chunk.len() * V2_BAND_BYTES);
        v.extend_from_slice(&preset.preset_id.to_be_bytes());
        v.extend(encode_be((master_gain * 10.0).round() as i64, 2));
        v.push(preset.total_band_count);
        for band in chunk {
            v.extend(encode_v2_band(band));
        }
        if v.len() > max_payload {
            return Err(Error::Invalid(format!(
                "PEQ V2 preset payload too long: {} > {max_payload}",
                v.len()
            )));
        }
        payloads.push(v);
    }
    Ok(payloads)
}

/// `DQ(payload, expectedId)` -> parsed preset.
pub fn v2_parse_preset_params(payload: &[u8], expected_id: u16) -> Result<PeqPreset> {
    if payload.len() < 5 {
        return Err(Error::Protocol(format!(
            "PEQ V2 preset params payload too short: {}",
            payload.len()
        )));
    }
    let preset_id = read_u16(&payload[0..2]);
    let master_gain = read_i16(&payload[2..4]) as f64 / 10.0;
    let total_band_count = payload[4];
    if preset_id != expected_id {
        return Err(Error::Protocol(format!(
            "PEQ V2 preset id mismatch: got {preset_id}, expected {expected_id}"
        )));
    }
    if !(-12.0..=12.0).contains(&master_gain) {
        return Err(Error::Protocol(format!(
            "PEQ V2 master gain {master_gain} out of range -12..12"
        )));
    }
    let rest = payload.len() - 5;
    if rest % V2_BAND_BYTES != 0 {
        return Err(Error::Protocol(format!(
            "PEQ V2 preset band payload length error: {rest}"
        )));
    }
    let mut bands = Vec::with_capacity(rest / V2_BAND_BYTES);
    for i in 0..(rest / V2_BAND_BYTES) {
        let off = 5 + i * V2_BAND_BYTES;
        bands.push(decode_v2_band(&payload[off..off + V2_BAND_BYTES], total_band_count)?);
    }
    Ok(PeqPreset {
        preset_id,
        master_gain,
        total_band_count,
        bands,
    })
}

pub fn v2_get_children_payload(preset_id: u16) -> Vec<u8> {
    preset_id.to_be_bytes().to_vec()
}

/// `H4e(presetId, activeChildIndex)`.
pub fn v2_set_children_active_payload(preset_id: u16, active_child_index: u8) -> Vec<u8> {
    let mut v = Vec::with_capacity(3);
    v.extend_from_slice(&preset_id.to_be_bytes());
    v.push(active_child_index);
    v
}

/// `W4e(presetId, children, activeChildIndex, maxPayload)` -> chunked payloads.
pub fn v2_set_children_payloads(
    preset_id: u16,
    children: &[u16],
    active_child_index: u8,
    max_payload: usize,
) -> Result<Vec<Vec<u8>>> {
    if children.len() > u16::MAX as usize {
        return Err(Error::Invalid("too many children".into()));
    }
    if active_child_index != 255 && active_child_index as usize >= children.len() {
        return Err(Error::Invalid(
            "activeChildIndex out of range of new children list".into(),
        ));
    }
    for &c in children {
        if c == 0 {
            return Err(Error::Invalid("child preset id must be 1..65535".into()));
        }
    }
    let capacity = max_payload.saturating_sub(5) / 2;
    let max_payload = max_payload.min(255);
    let base = {
        let mut v = Vec::with_capacity(5);
        v.extend_from_slice(&preset_id.to_be_bytes());
        v.extend_from_slice(&(children.len() as u16).to_be_bytes());
        v.push(active_child_index);
        v
    };
    if capacity == 0 {
        return Err(Error::Invalid(
            "HID output report capacity cannot fit PEQ V2 children".into(),
        ));
    }
    let mut payloads = Vec::new();
    if children.is_empty() {
        payloads.push(base);
        return Ok(payloads);
    }
    for chunk in children.chunks(capacity) {
        let mut v = base.clone();
        for &c in chunk {
            v.extend_from_slice(&c.to_be_bytes());
        }
        if v.len() > max_payload {
            return Err(Error::Invalid(format!(
                "PEQ V2 children payload too long: {} > {max_payload}",
                v.len()
            )));
        }
        payloads.push(v);
    }
    Ok(payloads)
}

/// `RQ(payload, expectedPresetId)`.
pub fn v2_parse_children(payload: &[u8], expected_id: Option<u16>) -> Result<ChildrenInfo> {
    if payload.len() < 5 {
        return Err(Error::Protocol("PEQ V2 children payload too short".into()));
    }
    let preset_id = read_u16(&payload[0..2]);
    let total_child_count = read_u16(&payload[2..4]);
    let active_child_index = payload[4];
    let rest = payload.len() - 5;
    if rest % 2 != 0 {
        return Err(Error::Protocol(
            "PEQ V2 children payload length error".into(),
        ));
    }
    if let Some(expected) = expected_id {
        if preset_id != expected {
            return Err(Error::Protocol(format!(
                "PEQ V2 children preset id mismatch: got {preset_id}, expected {expected}"
            )));
        }
    }
    if active_child_index != 255 && active_child_index as u16 >= total_child_count {
        return Err(Error::Protocol(
            "PEQ V2 children active index out of range".into(),
        ));
    }
    if (rest / 2) as u16 > total_child_count || (rest == 0 && total_child_count != 0) {
        return Err(Error::Protocol(
            "PEQ V2 children count mismatch".into(),
        ));
    }
    let mut child_ids = Vec::with_capacity(rest / 2);
    for i in 0..rest / 2 {
        let off = 5 + i * 2;
        let id = read_u16(&payload[off..off + 2]);
        if id == 0 {
            return Err(Error::Protocol(
                "PEQ V2 children response contains invalid id 0".into(),
            ));
        }
        child_ids.push(id);
    }
    Ok(ChildrenInfo {
        preset_id,
        total_child_count,
        active_child_index,
        child_ids,
    })
}

/// `K4e(presetId)` -> SET RESET_PRE payload.
pub fn v2_reset_preset_payload(preset_id: u16) -> Vec<u8> {
    preset_id.to_be_bytes().to_vec()
}

// ---------------------------------------------------------------------------
// Device identity, HID filters and report ids
// ---------------------------------------------------------------------------

/// HID filters used by the official web UI (`uGe`).
/// `(vendor_id, product_id)`; `None` product id = any product.
pub const HID_FILTERS: &[(u16, Option<u16>)] = &[
    (0x2972, None),
    (0x3302, Some(0x3BC0)),
    (0x3302, Some(0x3BC1)),
    (0x3302, Some(0x3BC2)),
    (0x0A12, Some(0x4007)),
    (0x0666, Some(0x0888)),
    (0x31B2, Some(0xFFF8)),
];

pub fn is_fiio_vid(vid: u16) -> bool {
    matches!(vid, 0x2972 | 0x3302 | 0x0A12 | 0x0666 | 0x31B2)
}

pub fn matches_hid_filter(vendor_id: u16, product_id: u16) -> bool {
    HID_FILTERS
        .iter()
        .any(|(v, p)| *v == vendor_id && (p.is_none() || *p == Some(product_id)))
}

/// Product names known to the official web app (enum `Q`), used to normalise
/// HID product strings and pick report ids.
pub const KNOWN_PRODUCTS: &[&str] = &[
    "FIIO BTR13",
    "FIIO BTR15",
    "FIIO KA17",
    "JadeAudio JA11",
    "FIIO KA15",
    "FIIO BTR17",
    "FIIO BTR19",
    "FIIO BTR25",
    "FIIO GAME ENGINE MINI",
    "FIIO GAME ENGINE",
    "FIIO FP3",
    "FIIO FX17",
    "FIIO FX25",
    "FIIO QX13",
    "SNOWSKY Melody",
    "SNOWSKY MAGE",
    "JadeAudio JIEZI",
    "JadeAudio Trustblu",
    "FIIO K17",
    "FIIO K17 R2R",
    "FIIO K15",
    "FIIO K19",
    "RETRO NANO",
    "FIIO K13 R2R",
    "SNOWSKY TINY A",
    "SNOWSKY TINY B",
    "FIIO BT11",
    "FIIO Air Link",
    "FIIO BR15 R2R",
    "FIIO FG3",
    "FIIO JD1 GAMING",
    "FIIO K13",
    "FIIO KG13",
    "FIIO JK13",
    "FIIO TS13",
    "JadeAudio ROO",
    "FIIO LS-TC2",
    "OAK NANO",
    "FIIO QX11",
    "FIIO AIR AMP",
    "USB20",
    "CDC HID FS 2.0",
];

/// Normalise a raw HID product string to one of the known product names.
pub fn normalize_product_name(raw: &str) -> String {
    let t = raw.trim();
    if t.is_empty() {
        return "UNKNOWN".into();
    }
    if let Some(exact) = KNOWN_PRODUCTS.iter().find(|p| **p == t) {
        return (*exact).to_string();
    }
    if let Some(partial) = KNOWN_PRODUCTS
        .iter()
        .find(|p| t.contains(**p) || (**p).contains(t))
    {
        return (*partial).to_string();
    }
    if t.contains("JK13") {
        return "FIIO JK13".into();
    }
    if t == "FIIO DSP Audio" {
        return "FIIO LS-TC2".into();
    }
    t.to_string()
}

/// `Uv(productName)`: report id map `{FIIO KA17: 1, JadeAudio JA11: 2, USB20: 0}`,
/// default 7.
pub fn report_id_for_product(product_name: &str) -> u8 {
    match normalize_product_name(product_name).as_str() {
        "FIIO KA17" => 1,
        "JadeAudio JA11" => 2,
        "USB20" => 0,
        _ => 7,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crc_is_stable_for_known_frame() {
        // GET PEQ_SWITCH, seq 0: [BB 0B 00 00 1A 00 CRC EE]
        let frame = build_frame(HEAD_GET, cmd::PEQ_SWITCH, &[], 0).unwrap();
        assert_eq!(frame[0], 0xBB);
        assert_eq!(frame[1], 0x0B);
        assert_eq!(frame[4], 26);
        assert_eq!(frame[5], 0);
        assert_eq!(frame[7], 0xEE);
        assert_eq!(frame[6], crc8(&frame[..6]));
        let parsed = parse_frame(&frame).unwrap();
        assert_eq!(parsed.cmd, cmd::PEQ_SWITCH);
        assert_eq!(parsed.seq, 0);
        assert!(parsed.payload.is_empty());
    }

    #[test]
    fn set_global_gain_payload_is_big_endian() {
        let p = set_global_gain_payload(-3.5).unwrap();
        assert_eq!(p, vec![0xFF, 0xDD]); // -35 = 0xFFDD
        let round = decode_be(&p, true) as f64 / 10.0;
        assert!((round + 3.5).abs() < 1e-9);
    }

    #[test]
    fn band_payload_roundtrip() {
        let b = PeqBand::new(3, 1000.0, -4.5, 1.41, FilterType::Peak);
        let p = encode_band_payload(&b).unwrap();
        assert_eq!(p.len(), 8);
        let d = decode_band_payload(&p).unwrap();
        assert_eq!(d.position, 3);
        assert!((d.gain + 4.5).abs() < 1e-9);
        assert!((d.frequency - 1000.0).abs() < 1e-9);
        assert!((d.q_value - 1.41).abs() < 1e-9);
        assert_eq!(d.filter_type, FilterType::Peak);
    }

    #[test]
    fn v2_preset_roundtrip_and_chunking() {
        let mut bands = Vec::new();
        for i in 0..10u8 {
            bands.push(PeqBand::new(i, 31.25 * (2.0f64).powf(i as f64), -(i as f64), 1.41, FilterType::Peak));
        }
        let preset = PeqPreset {
            preset_id: 2,
            master_gain: -6.5,
            total_band_count: 10,
            bands,
        };
        let payloads = v2_set_preset_params_payloads(&preset, MAX_HID_PAYLOAD).unwrap();
        assert_eq!(payloads.len(), 2); // 6 + 4 bands
        assert_eq!(payloads[0].len(), 5 + 6 * 8);
        assert_eq!(payloads[1].len(), 5 + 4 * 8);

        // Round-trip: join payloads into a single response payload and parse.
        let mut full = payloads[0][..5].to_vec();
        for p in &payloads {
            full.extend_from_slice(&p[5..]);
        }
        let parsed = v2_parse_preset_params(&full, 2).unwrap();
        assert_eq!(parsed.total_band_count, 10);
        assert_eq!(parsed.bands.len(), 10);
        assert!((parsed.master_gain + 6.5).abs() < 1e-9);
        assert_eq!(parsed.bands[9].position, 9);
    }

    #[test]
    fn children_roundtrip() {
        let children: Vec<u16> = (1..=30).collect();
        let payloads = v2_set_children_payloads(5, &children, 4, MAX_HID_PAYLOAD).unwrap();
        assert_eq!(payloads.len(), 2);
        let payload = &payloads[0];
        let parsed = v2_parse_children(payload, Some(5)).unwrap();
        assert_eq!(parsed.total_child_count, 30);
        assert_eq!(parsed.active_child_index, 4);
        assert_eq!(parsed.child_ids.len(), 25);
        assert_eq!(parsed.child_ids[0], 1);
        assert_eq!(parsed.child_ids[24], 25);
    }

    #[test]
    fn report_ids_match_web_app() {
        assert_eq!(report_id_for_product("FIIO KA17"), 1);
        assert_eq!(report_id_for_product("JadeAudio JA11"), 2);
        assert_eq!(report_id_for_product("USB20"), 0);
        assert_eq!(report_id_for_product("FIIO K17"), 7);
    }
}

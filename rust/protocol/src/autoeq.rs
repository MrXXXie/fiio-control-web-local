//! AutoEq client.
//!
//! The Android app contains the FiiO endpoint
//! `https://usersystem.fiio.com/fasthub/auto-eq/equalize` (see
//! `_check/APK-AutoEQ线索.md`), but its request/response schema is not
//! publicly documented. This module instead speaks the public AutoEq web API
//! that the earlier `FIIO手机自动EQ` project already verified:
//! `POST https://autoeq.app/equalize`.
//!
//! HTTPS via ureq/rustls, with curl fallback for transport errors.

use crate::error::{Error, Result};
use crate::protocol::{FilterType, PeqBand, PeqPreset};
use serde::{Deserialize, Serialize};
use std::io::Write;
use std::process::{Command, Stdio};

pub const AUTOEQ_ENDPOINT: &str = "https://autoeq.app/equalize";
pub const FIIO_ENDPOINT: &str = "https://usersystem.fiio.com/fasthub/auto-eq/equalize";

#[derive(Debug, Clone, Serialize)]
pub struct AutoEqRequest {
    pub name: String,
    pub source: String,
    pub rig: String,
    pub target: String,
    pub parametric_eq: bool,
    pub parametric_eq_config: String,
    pub preamp: f64,
    pub response: ResponseRequirements,
}

#[derive(Debug, Clone, Serialize)]
pub struct ResponseRequirements {
    pub fr_fields: Vec<String>,
    pub fr_f_step: u32,
}

impl AutoEqRequest {
    pub fn new(name: &str, source: &str, rig: &str, target: &str) -> Self {
        Self {
            name: name.to_string(),
            source: source.to_string(),
            rig: rig.to_string(),
            target: target.to_string(),
            parametric_eq: true,
            parametric_eq_config: "10_BAND_GRAPHIC_EQ".into(),
            preamp: 0.0,
            response: ResponseRequirements {
                fr_fields: Vec::new(),
                fr_f_step: 20,
            },
        }
    }
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct AutoEqFilter {
    #[serde(rename = "type", default)]
    pub kind: String,
    #[serde(default)]
    pub fc: f64,
    #[serde(default)]
    pub gain: f64,
    #[serde(default)]
    pub q: f64,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct AutoEqResponse {
    #[serde(default)]
    pub fr: serde_json::Value,
    #[serde(rename = "parametric_eq", default)]
    pub parametric_eq: ParametricEqResponse,
}

#[derive(Debug, Clone, Default, Deserialize, Serialize)]
pub struct ParametricEqResponse {
    #[serde(default)]
    pub fs: u32,
    #[serde(default)]
    pub filters: Vec<AutoEqFilter>,
    #[serde(default)]
    pub preamp: f64,
}

fn map_filter(kind: &str) -> FilterType {
    match kind.trim().to_ascii_uppercase().as_str() {
        "PEAKING" | "PEAK" | "PK" => FilterType::Peak,
        "LOWSHELF" | "LOW_SHELF" | "LS" => FilterType::LowShelf,
        "HIGHSHELF" | "HIGH_SHELF" | "HS" => FilterType::HighShelf,
        "BANDPASS" | "BAND_PASS" | "BP" => FilterType::BandPass,
        "LOWPASS" | "LOW_PASS" | "LP" => FilterType::LowPass,
        "HIGHPASS" | "HIGH_PASS" | "HP" => FilterType::HighPass,
        "ALLPASS" | "ALL_PASS" | "AP" => FilterType::AllPass,
        _ => FilterType::Peak,
    }
}

impl AutoEqResponse {
    /// Convert AutoEq filters into a draft.
    /// V2 presets only accept PEAK / LOW_SHELF / HIGH_SHELF / BAND_PASS /
    /// LOW_PASS / HIGH_PASS, so ALL_PASS is mapped to PEAK.
    pub fn to_preset(&self, preset_id: u16) -> PeqPreset {
        let mut bands = Vec::new();
        for (i, f) in self.parametric_eq.filters.iter().take(31).enumerate() {
            let mut ft = map_filter(&f.kind);
            if ft == FilterType::AllPass {
                ft = FilterType::Peak;
            }
            bands.push(PeqBand {
                position: i as u8,
                frequency: f.fc,
                gain: f.gain,
                q_value: f.q,
                filter_type: ft,
            });
        }
        PeqPreset {
            preset_id,
            master_gain: (self.parametric_eq.preamp.clamp(-12.0, 12.0) * 10.0).round() / 10.0,
            total_band_count: bands.len().max(10) as u8,
            bands,
        }
    }
}

/// Call AutoEq over HTTPS.
pub fn equalize(req: &AutoEqRequest) -> Result<AutoEqResponse> {
    let body = serde_json::to_vec(req)
        .map_err(|e| Error::Invalid(format!("serialize AutoEq request: {e}")))?;

    let failure = match ureq::AgentBuilder::new()
        .timeout(std::time::Duration::from_secs(35))
        .build()
        .post(AUTOEQ_ENDPOINT)
        .set("Content-Type", "application/json")
        .send_bytes(&body)
    {
        Ok(response) => {
            return parse_response(
                &response
                    .into_string()
                    .map_err(|e| Error::Transport(e.to_string()))?,
            )
        }
        Err(ureq::Error::Status(code, _)) => {
            return Err(Error::Transport(format!(
                "AutoEQ HTTP {code}，请检查测量数据与目标"
            )))
        }
        Err(e) => e.to_string(),
    };
    let mut cmd = Command::new("curl");
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x08000000);
    }
    cmd.arg("--fail");
    cmd.args([
        "-sS",
        "--max-time",
        "60",
        "-X",
        "POST",
        "-H",
        "Content-Type: application/json",
        "--data-binary",
        "@-",
        AUTOEQ_ENDPOINT,
    ])
    .stdin(Stdio::piped())
    .stdout(Stdio::piped())
    .stderr(Stdio::piped());

    let mut child = cmd
        .spawn()
        .map_err(|e| Error::Transport(format!("HTTPS {failure}；curl 不可用 {e}")))?;
    if let Some(mut stdin) = child.stdin.take() {
        stdin
            .write_all(&body)
            .map_err(|e| Error::Transport(format!("write curl stdin: {e}")))?;
    }
    let out = child
        .wait_with_output()
        .map_err(|e| Error::Transport(format!("wait curl: {e}")))?;
    if !out.status.success() {
        let stderr = String::from_utf8_lossy(&out.stderr);
        return Err(Error::Transport(format!(
            "AutoEq request failed ({}): {}",
            out.status,
            stderr.trim()
        )));
    }
    let text = String::from_utf8_lossy(&out.stdout);
    parse_response(&text)
}
fn parse_response(text: &str) -> Result<AutoEqResponse> {
    let result = serde_json::from_str::<AutoEqResponse>(text).map_err(|e| {
        Error::Protocol(format!(
            "bad AutoEq response ({}): {}",
            e,
            text.chars().take(200).collect::<String>()
        ))
    })?;
    if !(1..=31).contains(&result.parametric_eq.filters.len())
        || result.parametric_eq.filters.iter().any(|f| {
            !matches!(
                f.kind.to_ascii_uppercase().as_str(),
                "PEAKING"
                    | "PEAK"
                    | "PK"
                    | "LOWSHELF"
                    | "LOW_SHELF"
                    | "LS"
                    | "HIGHSHELF"
                    | "HIGH_SHELF"
                    | "HS"
            ) || f.q <= 0.
                || f.fc <= 0.
        })
    {
        return Err(Error::Protocol("无有效 PEQ 或滤波类型不受支持".into()));
    }
    Ok(result)
}

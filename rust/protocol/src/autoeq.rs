//! AutoEq public API client. The service receives only the selected model/rig or numeric curve fields, never local file names.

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
    #[serde(flatten)]
    pub tuning: std::collections::BTreeMap<String, f64>,
    pub response: ResponseRequirements,
}

#[derive(Debug, Clone, Serialize)]
pub struct ResponseRequirements {
    pub fr_fields: Vec<String>,
    pub fr_f_step: f64,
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
            tuning: Default::default(),
            response: ResponseRequirements {
                fr_fields: Vec::new(),
                fr_f_step: 20.,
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
            total_band_count: bands.len() as u8,
            bands,
        }
    }
}

// Numeric data sent to the public AutoEq service. Never send filenames or local paths.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CurveData {
    pub frequency: Vec<f64>,
    pub raw: Vec<f64>,
}

impl CurveData {
    fn validate(&self) -> Result<()> {
        if !(2..=32_768).contains(&self.frequency.len())
            || self.frequency.len() != self.raw.len()
            || self.frequency.iter().any(|f| !f.is_finite() || *f <= 0.)
            || self.raw.iter().any(|x| !x.is_finite())
            || !self.frequency.windows(2).all(|pair| pair[0] < pair[1])
        {
            return Err(Error::Invalid(
                "响应曲线必须含 2–32768 对有限数值，频率为正数且严格递增".into(),
            ));
        }
        Ok(())
    }
}

fn request_body(
    req: &AutoEqRequest,
    measurement: Option<&CurveData>,
    target: Option<&CurveData>,
) -> Result<Vec<u8>> {
    let encode = |e: serde_json::Error| Error::Invalid(format!("serialize AutoEq request: {e}"));
    let mut body = serde_json::to_value(req).map_err(encode)?;
    let object = body
        .as_object_mut()
        .ok_or_else(|| Error::Invalid("invalid AutoEq request".into()))?;
    if let Some(curve) = measurement {
        curve.validate()?;
        for field in ["name", "source", "rig"] {
            object.remove(field);
        }
        object.insert(
            "measurement".into(),
            serde_json::to_value(curve).map_err(encode)?,
        );
    }
    if let Some(curve) = target {
        curve.validate()?;
        object.insert(
            "target".into(),
            serde_json::to_value(curve).map_err(encode)?,
        );
    }
    serde_json::to_vec(&body).map_err(encode)
}

/// Call AutoEq over HTTPS using its public catalog and target names.
pub fn equalize(req: &AutoEqRequest) -> Result<AutoEqResponse> {
    equalize_with_curves(req, None, None)
}

/// Optionally substitute user-selected numeric curves for catalog entries.
pub fn equalize_with_curves(
    req: &AutoEqRequest,
    measurement: Option<&CurveData>,
    target: Option<&CurveData>,
) -> Result<AutoEqResponse> {
    let body = request_body(req, measurement, target)?;
    parse_response_for_request(req, &post(body)?)
}

/// Fetch only a catalog measurement. No local curve or device data is sent.
pub fn measurement(name: &str, source: &str, rig: &str) -> Result<CurveData> {
    let body = serde_json::json!({"name":name,"source":source,"rig":rig,"target":null});
    #[derive(Deserialize)]
    struct Response {
        fr: CurveData,
    }
    let response: Response = serde_json::from_str(&post(body.to_string().into_bytes())?)
        .map_err(|e| Error::Invalid(format!("AutoEq measurement: {e}")))?;
    response.fr.validate()?;
    Ok(response.fr)
}

fn post(body: Vec<u8>) -> Result<String> {
    let failure = match ureq::AgentBuilder::new()
        .timeout(std::time::Duration::from_secs(35))
        .build()
        .post(AUTOEQ_ENDPOINT)
        .set("Content-Type", "application/json")
        .send_bytes(&body)
    {
        Ok(response) => {
            return response
                .into_string()
                .map_err(|e| Error::Transport(e.to_string()))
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
    Ok(text.into_owned())
}
fn parse_response_for_request(req: &AutoEqRequest, text: &str) -> Result<AutoEqResponse> {
    let response = parse_response(text)?;
    let fields = &req.response.fr_fields;
    if fields.is_empty() {
        return Ok(response);
    }
    let axis = response
        .fr
        .get("frequency")
        .and_then(|v| v.as_array())
        .ok_or_else(|| Error::Protocol("AutoEQ 返回的频率轴缺失".into()))?;
    if !(2..=32_768).contains(&axis.len()) {
        return Err(Error::Protocol("AutoEQ 频率轴点数无效".into()));
    }
    let mut previous = 0.;
    for f in axis {
        let hz = f
            .as_f64()
            .filter(|hz| hz.is_finite() && *hz > previous)
            .ok_or_else(|| Error::Protocol("AutoEQ 频率轴无效".into()))?;
        previous = hz;
    }
    for field in fields {
        let valid = response
            .fr
            .get(field)
            .and_then(|value| value.as_array())
            .is_some_and(|values| {
                values.len() == axis.len()
                    && values
                        .iter()
                        .all(|v| v.as_f64().is_some_and(f64::is_finite))
            });
        if !valid {
            return Err(Error::Protocol(format!("AutoEQ 缺少完整曲线：{field}")));
        }
    }
    Ok(response)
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

#[cfg(test)]
mod tests {
    use super::*;
    fn data() -> CurveData {
        CurveData {
            frequency: vec![20., 300., 20_000.],
            raw: vec![0., -2.3, 1.5],
        }
    }
    fn req() -> AutoEqRequest {
        AutoEqRequest::new("model", "source", "rig", "target")
    }
    #[test]
    fn numeric_curve_request_modes_match_schema() {
        let m = data();
        let t = data();
        for use_m in [false, true] {
            for use_t in [false, true] {
                let body = request_body(&req(), use_m.then_some(&m), use_t.then_some(&t)).unwrap();
                let obj: serde_json::Value = serde_json::from_slice(&body).unwrap();
                assert_eq!(obj.get("name").is_none(), use_m);
                assert_eq!(obj.get("source").is_none(), use_m);
                assert_eq!(obj.get("rig").is_none(), use_m);
                assert_eq!(obj.get("measurement").is_some(), use_m);
                if use_m {
                    assert_eq!(obj["measurement"], serde_json::to_value(&m).unwrap());
                }
                if use_t {
                    assert_eq!(obj["target"], serde_json::to_value(&t).unwrap());
                } else {
                    assert_eq!(obj["target"], "target");
                }
                assert_eq!(obj["parametric_eq"], true);
            }
        }
    }
    #[test]
    fn invalid_custom_curve_fails_locally_for_either_input() {
        let (mut m, req) = (data(), req());
        for (f, r) in [
            (vec![10.], vec![0.]),
            (vec![10., 20.], vec![0.]),
            (vec![10., 10.], vec![0.; 2]),
            (vec![11., 10.], vec![0.; 2]),
            (vec![0., 10.], vec![0.; 2]),
            (vec![10., f64::NAN], vec![0.; 2]),
            (vec![10., 11.], vec![f64::INFINITY, 0.]),
            (vec![10.; 32769], vec![0.; 32769]),
        ] {
            (m.frequency, m.raw) = (f, r);
            assert!(request_body(&req, Some(&m), None).is_err());
            assert!(request_body(&req, None, Some(&m)).is_err());
        }
    }
    #[test]
    fn short_results_preserve_real_band_count() {
        let text =
            r#"{"parametric_eq":{"filters":[{"type":"PEAKING","fc":300,"gain":1,"q":0.7}]}}"#;
        let p = parse_response(text).unwrap().to_preset(1);
        assert_eq!(p.bands.len(), 1);
        assert_eq!(p.total_band_count, 1);
    }

    #[test]
    fn partial_chart_is_not_a_successful_response() {
        let mut r = req();
        r.response.fr_fields = vec!["frequency".into(), "raw".into(), "target".into()];
        let base = serde_json::json!({"parametric_eq":{"filters":[{"type":"PK","fc":100,"gain":1,"q":1}]},
                                     "fr":{"frequency":[20,100],"raw":[1,0],"target":[0,0]}});
        assert!(parse_response_for_request(&r, &base.to_string()).is_ok());
        for (key, value) in [
            ("target", serde_json::json!([0])),
            ("frequency", serde_json::json!([100, 20])),
            ("raw", serde_json::json!([0, null])),
            ("target", serde_json::Value::Null),
        ] {
            let mut bad = base.clone();
            bad["fr"][key] = value;
            assert!(parse_response_for_request(&r, &bad.to_string()).is_err());
        }
    }

    #[test]
    #[ignore = "contacts AutoEq; generated numeric samples only"]
    fn live_synthetic_curves_no_device() {
        let m = CurveData {
            frequency: vec![
                20., 31.5, 63., 125., 250., 500., 1000., 2000., 4000., 8000., 16000., 20000.,
            ],
            raw: vec![2., 2., 1.5, 1., 0.5, 0., 0., -0.4, -1., 0., 0., -0.5],
        };
        let t = CurveData {
            frequency: m.frequency.clone(),
            raw: vec![1.5, 1., 0.8, 0.5, 0.2, 0., 0., 0., 0., -0.5, -1., -2.],
        };
        let mut r = req();
        r.response.fr_f_step = 1.02;
        r.response.fr_fields = [
            "frequency",
            "raw",
            "target",
            "equalization",
            "equalized_raw",
        ]
        .map(str::to_owned)
        .to_vec();
        let result = equalize_with_curves(&r, Some(&m), Some(&t)).unwrap();
        assert_eq!(result.parametric_eq.filters.len(), 10);
        println!("synthetic custom measurement + custom target through production HTTPS client: {} filters, {} frequency points with aligned curves",
            result.parametric_eq.filters.len(),result.fr["frequency"].as_array().unwrap().len());
    }
}

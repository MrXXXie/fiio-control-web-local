//! Local A -> B fitting, on an equal log-frequency grid. No device or network access.
use crate::eq_curve::response_db;
use fiio_control_rs::{
    autoeq::{AutoEqFilter, AutoEqResponse, ParametricEqResponse},
    protocol::{FilterType, PeqBand},
};
use std::io::Read;
const BANK: &[u8] = include_bytes!("../assets/bank.bin");
pub const N: usize = 256;
pub fn hz(i: usize) -> f64 {
    20. * 1000_f64.powf(i as f64 / (N - 1) as f64)
}
fn offset(i: usize) -> Option<usize> {
    let start = i.checked_mul(4)?;
    Some(u32::from_le_bytes(BANK.get(start..start.checked_add(4)?)?.try_into().ok()?) as usize)
}
pub fn count() -> usize {
    offset(0).unwrap_or(0).saturating_sub(4) / 4
}
pub fn load(id: usize) -> Option<Vec<f64>> {
    if id >= count() {
        return None;
    }
    let mut buf = [0u8; N * 2];
    let mut decoder = flate2::read::ZlibDecoder::new(BANK.get(offset(id)?..offset(id + 1)?)?);
    decoder.read_exact(&mut buf).ok()?;
    if decoder.read(&mut [0]).ok()? != 0 {
        return None;
    }
    let mut value = 0i32;
    let mut v: Vec<_> = buf
        .chunks_exact(2)
        .map(|a| {
            value += i16::from_le_bytes([a[0], a[1]]) as i32;
            value as f64 / 20.
        })
        .collect();
    // Align AFTER interpolation and quantization, which can shift narrow 1 kHz notches.
    let center = self::value(&v, 1000.)?;
    for sample in &mut v {
        *sample -= center;
    }
    v.iter().all(|a| a.abs() < 200.).then_some(v)
}
pub fn value(data: &[f64], f: f64) -> Option<f64> {
    if data.len() != N || !(20.0..=20000.).contains(&f) {
        return None;
    }
    let t = (f / 20.).log10() / 3. * (N - 1) as f64;
    let i = t.floor() as usize;
    Some(data[i] + (data[(i + 1).min(N - 1)] - data[i]) * t.fract())
}
fn grid(bands: &[PeqBand]) -> Vec<f64> {
    (0..N).map(|i| response_db(bands, 0., hz(i))).collect()
}
fn dot(a: &[f64], b: &[f64]) -> f64 {
    a.iter().zip(b).map(|(x, y)| x * y).sum()
}
// Matching pursuit with a precomputed dictionary. Re-evaluate the real non-linear
// filter response before accepting each step; never accept a larger residual.
fn dictionary() -> &'static [(f64, f64, Vec<f64>, f64)] {
    static DICT: std::sync::OnceLock<Vec<(f64, f64, Vec<f64>, f64)>> = std::sync::OnceLock::new();
    DICT.get_or_init(|| {
        let mut rows = vec![];
        for j in 0..=85 {
            let f = hz(j * 3);
            for q in [0.45, 0.85, 1.6, 3., 5.] {
                let v = grid(&[PeqBand::new(0, f, 1., q, FilterType::Peak)]);
                rows.push((f, q, v.clone(), dot(&v, &v)));
            }
        }
        rows
    })
}
pub fn fit(raw: Vec<f64>, target: Vec<f64>, count: usize) -> Result<AutoEqResponse, String> {
    if !(1..=31).contains(&count)
        || raw.len() != N
        || target.len() != N
        || !raw
            .iter()
            .chain(&target)
            .all(|v| v.is_finite() && v.abs() < 200.)
    {
        return Err("测量数据或段数不完整".into());
    }
    let mut error: Vec<_> = target.iter().zip(&raw).map(|(a, b)| a - b).collect();
    let mut bands = vec![];
    for _ in 0..count {
        let mut best = (0., 1000., 1., 0.);
        for (f, q, v, norm) in dictionary() {
            let correlation = dot(&error, v);
            let gain = ((correlation / norm).clamp(-12., 9.) * 10.).round() / 10.;
            let improvement = 2. * gain * correlation - gain * gain * norm;
            if improvement > best.0 {
                best = (improvement, *f, *q, gain)
            }
        }
        if best.0 <= 0. {
            break;
        }
        let b = PeqBand::new(bands.len() as u8, best.1, best.3, best.2, FilterType::Peak);
        let step = grid(std::slice::from_ref(&b));
        if 2. * dot(&step, &error) <= dot(&step, &step) {
            break;
        }
        for (x, y) in error.iter_mut().zip(step) {
            *x -= y
        }
        bands.push(b)
    }
    while bands.len() < count {
        let f = hz(bands.len() * (N - 1) / count);
        bands.push(PeqBand::new(bands.len() as u8, f, 0., 1., FilterType::Peak));
    }
    bands.sort_by(|a, b| a.frequency.total_cmp(&b.frequency));
    let peq = grid(&bands);
    let peak = (0..1024)
        .map(|i| response_db(&bands, 0., 20. * 1000_f64.powf(i as f64 / 1023.)))
        .fold(0., f64::max);
    let filters = bands
        .iter()
        .map(|b| AutoEqFilter {
            kind: "PEAKING".into(),
            fc: b.frequency,
            q: b.q_value,
            gain: b.gain,
        })
        .collect();
    Ok(AutoEqResponse {
        fr: serde_json::json!({"frequency":(0..N).map(hz).collect::<Vec<_>>(),"raw":raw,"target":target,"parametric_eq":peq}),
        parametric_eq: ParametricEqResponse {
            filters,
            fs: 48000,
            preamp: -(peak * 10.).ceil() / 10.,
        },
    })
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn all_catalog_rows_are_bounded() {
        assert_eq!(count(), 8840);
        let mut available = 0;
        for i in 0..count() {
            if offset(i) == offset(i + 1) {
                assert!(load(i).is_none());
                continue;
            }
            available += 1;
            let d = load(i).unwrap_or_else(|| panic!("missing row {i}"));
            assert_eq!(d.len(), N);
            assert!(value(&d, 1000.).unwrap().abs() < 1e-9, "row {i}");
        }
        assert_eq!(available, 6804);
        assert!(load(count()).is_none());
    }
    #[test]
    fn fit_properties() {
        for k in 1..=31 {
            let a: Vec<_> = (0..N).map(|i| (i as f64 * 0.05).sin() * 4.).collect();
            let b: Vec<_> = a.iter().map(|x| x * (k as f64 / 10.)).collect();
            let f = fit(a.clone(), b.clone(), k).unwrap();
            let p = f.to_preset(0);
            assert_eq!(p.bands.len(), k);
            let before: Vec<_> = a.iter().zip(&b).map(|(x, y)| x - y).collect();
            let after: Vec<_> = before
                .iter()
                .zip(grid(&p.bands))
                .map(|(x, y)| x + y)
                .collect();
            assert!(dot(&after, &after) <= dot(&before, &before) + 1e-7);
            assert!(p
                .bands
                .iter()
                .all(|v| v.gain.is_finite() && v.gain.abs() <= 12. && v.q_value >= 0.4));
            if k == 10 {
                assert!(p.bands.iter().all(|v| v.gain == 0.))
            }
        }
    }
}

//! Local input data for AutoEQ. No file names or paths are sent to the service.
use fiio_control_rs::autoeq::CurveData;
use std::{
    fs::File,
    io::Read,
    path::{Path, PathBuf},
};

const MAX_BYTES: usize = 2 * 1024 * 1024;
const MAX_ROWS: usize = 32768;

pub(super) struct ImportedCurve {
    pub name: String,
    pub data: CurveData,
}
pub(super) fn load(path: &Path) -> Result<ImportedCurve, String> {
    let ext = path.extension().and_then(|x| x.to_str()).unwrap_or("");
    if !["csv", "txt", "tsv"]
        .iter()
        .any(|e| ext.eq_ignore_ascii_case(e))
    {
        return Err("请选择 CSV、TXT 或 TSV 文件".into());
    }
    let f = File::open(path).map_err(|e| format!("读取失败：{e}"))?;
    let mut bytes = vec![];
    f.take(MAX_BYTES as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| e.to_string())?;
    if bytes.len() > MAX_BYTES {
        return Err("曲线文件上限 2 MiB".into());
    }
    let text = std::str::from_utf8(&bytes).map_err(|_| "曲线文件须为 UTF-8 文本")?;
    Ok(ImportedCurve {
        name: path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned(),
        data: parse(text)?,
    })
}
fn parse(text: &str) -> Result<CurveData, String> {
    let mut rows: Vec<(f64, f64)> = Vec::new();
    for (idx, line) in text.trim_start_matches('\u{feff}').lines().enumerate() {
        let s = line.trim();
        if s.is_empty() || s.starts_with('#') || s.starts_with("//") || s.starts_with('*') {
            continue;
        }
        let mut fields = s
            .split(|c: char| c == ',' || c == ';' || c.is_whitespace())
            .filter(|s| !s.is_empty());
        let Some(lead) = fields.next() else { continue };
        let lead = lead.trim_matches('"');
        if rows.is_empty()
            && (lead.to_ascii_lowercase().starts_with("freq")
                || lead.contains("频率")
                || lead.eq_ignore_ascii_case("Hz"))
        {
            continue;
        }
        let failure = || format!("第 {} 行须为有效的正频率和有限 dB 值", idx + 1);
        let hz: f64 = lead.parse().map_err(|_| failure())?;
        let db: f64 = fields
            .next()
            .ok_or_else(failure)?
            .trim_matches('"')
            .parse()
            .map_err(|_| failure())?;
        if !hz.is_finite() || hz <= 0. || !db.is_finite() || db.abs() > 1000. {
            return Err(failure());
        }
        if rows.len() >= MAX_ROWS {
            return Err("曲线超过 32768 个频点".into());
        }
        rows.push((hz, db));
    }
    if rows.len() < 2 {
        return Err("曲线至少需要两个有效频点".into());
    }
    rows.sort_by(|a, b| a.0.total_cmp(&b.0));
    if rows.windows(2).any(|p| p[1].0 <= p[0].0) {
        return Err("曲线含重复频率，请先合并重复测量".into());
    }
    let offset = rows
        .iter()
        .min_by(|a, b| (a.0 - 1000.).abs().total_cmp(&(b.0 - 1000.).abs()))
        .unwrap()
        .1;
    let (frequency, raw) = rows
        .into_iter()
        .map(|(f, y)| (f, ((y - offset) * 1000.).round() / 1000.))
        .unzip();
    Ok(CurveData { frequency, raw })
}

/// Interpolate only inside the observed interval, using the plot's logarithmic x axis.
pub(super) fn at(hz: &[f64], values: &[f64], f: f64) -> Option<f64> {
    if hz.is_empty() || hz.len() != values.len() || !f.is_finite() || f < hz[0] || f > *hz.last()? {
        return None;
    }
    let i = hz.partition_point(|&x| x < f);
    if hz.get(i) == Some(&f) {
        return Some(values[i]);
    }
    if i == 0 || i >= hz.len() {
        return None;
    }
    let fraction = (f / hz[i - 1]).ln() / (hz[i] / hz[i - 1]).ln();
    Some(values[i - 1] + fraction * (values[i] - values[i - 1]))
}
#[cfg(windows)]
pub(super) fn choose() -> Result<Option<PathBuf>, String> {
    use std::os::windows::ffi::OsStringExt;
    use windows_sys::Win32::UI::Controls::Dialogs::*;
    let mut out = vec![0u16; 32768];
    let filter: Vec<u16> = "频率响应 (*.csv;*.txt;*.tsv)\0*.csv;*.txt;*.tsv\0\0"
        .encode_utf16()
        .collect();
    let mut args = OPENFILENAMEW {
        lStructSize: std::mem::size_of::<OPENFILENAMEW>() as u32,
        lpstrFilter: filter.as_ptr(),
        lpstrFile: out.as_mut_ptr(),
        nMaxFile: out.len() as u32,
        Flags: OFN_FILEMUSTEXIST | OFN_PATHMUSTEXIST | OFN_NOCHANGEDIR | OFN_HIDEREADONLY,
        ..Default::default()
    };
    // Win32 borrows the two buffers only during the modal call; lengths are in WCHARs.
    if unsafe { GetOpenFileNameW(&mut args) } == 0 {
        let code = unsafe { CommDlgExtendedError() };
        return if code == 0 {
            Ok(None)
        } else {
            Err(format!("文件选择器错误 {code}"))
        };
    }
    let len = out.iter().position(|&x| x == 0).ok_or("文件路径不完整")?;
    Ok(Some(std::ffi::OsString::from_wide(&out[..len]).into()))
}
#[cfg(not(windows))]
pub(super) fn choose() -> Result<Option<PathBuf>, String> {
    Err("此平台不提供 Windows 文件选择器".into())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn user_frequency_file() {
        let v = parse(
            "\u{feff}frequency,raw\r\n# comment\r\n// comment\n3000;75.0583\n990\t73.1\n20,72.0",
        )
        .unwrap();
        assert_eq!(v.frequency, [20., 990., 3000.]);
        assert_eq!(v.raw, [-1.1, 0., 1.958]);
    }
    #[test]
    fn bad_numeric_rows_not_silently_used() {
        for s in [
            "frequency,raw",
            "20,1\n20,2",
            "20,1\n0,3",
            "20,1\n30,nan",
            "20,1\nfour,2",
            "20,1\n30,inf",
            "10,2",
        ] {
            assert!(parse(s).is_err(), "{s}");
        }
    }
    #[test]
    fn cursor_uses_real_frequencies_not_array_index() {
        let hz = [20., 80., 2000.];
        let y = [0., 6., -1.];
        assert_eq!(at(&hz, &y, 80.), Some(6.));
        assert_eq!(at(&hz, &y, 2000.), Some(-1.));
        assert!((at(&hz, &y, 40.).unwrap() - 3.).abs() < 1e-12);
        assert_eq!(at(&hz, &y, 2001.), None);
    }

    #[test]
    fn generated_import_and_interpolation() {
        for j in 1..=128 {
            let f = 20. + j as f64;
            for sep in [",", ";", "\t", " "] {
                let curve = parse(&format!("1000{sep}0\n{f}{sep}{j}")).unwrap();
                assert_eq!(curve.frequency, [f, 1000.]);
                assert_eq!(at(&curve.frequency, &curve.raw, f), Some(j as f64));
                assert!(at(&curve.frequency, &curve.raw, f - 1.).is_none());
                let mid = (f * 1000.).sqrt();
                assert!(
                    (at(&curve.frequency, &curve.raw, mid).unwrap() - j as f64 / 2.).abs() < 1e-8
                );
                assert!(parse(&format!("{f}{sep}0\n{f}{sep}3")).is_err());
            }
        }
    }
}

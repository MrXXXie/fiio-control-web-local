#[path = "auto_curves.rs"]
mod auto_curves;
use crate::{app::StudioApp, eq_curve, theme::*};
use eframe::egui::{self, Color32, RichText, Ui};
use fiio_control_rs::protocol::{FilterType, PeqBand};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
#[derive(Serialize, Deserialize)]
#[serde(default)]
pub struct Prefs {
    pub ask: [bool; 6],
    pub seconds: u8,
    pub limit: u8,
    pub previews: bool,
    pub shelves: bool,
    pub folder: String,
}
impl Default for Prefs {
    fn default() -> Self {
        Self {
            ask: [true; 6],
            seconds: 4,
            limit: 120,
            previews: true,
            shelves: true,
            folder: std::env::var_os("FIIO_STUDIO_PRESET_DIR")
                .map(std::path::PathBuf::from)
                .or_else(|| {
                    std::env::var_os("LOCALAPPDATA").map(|p| {
                        std::path::PathBuf::from(p)
                            .join("FIIO Control Studio")
                            .join("presets")
                    })
                })
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned(),
        }
    }
}
#[derive(Deserialize)]
struct Measurement {
    source: String,
    rig: String,
    form: String,
}
struct Profile {
    name: String,
    info: String,
    bands: Vec<PeqBand>,
    preamp: Option<f64>,
}
pub struct Lab {
    pub tuning: [f64; 14],
    pub draft: Vec<PeqBand>,
    pub selected: Option<usize>,
    pub changed: bool,
    visible: [bool; 5],
    file_measurement: Option<auto_curves::ImportedCurve>,
    file_target: Option<auto_curves::ImportedCurve>,
    file_revision: u64,
    file_error: Option<String>,
    result_curves: Option<ResponseCurves>,
    default_bass: BTreeMap<String, [f64; 3]>,
    due: Option<std::time::Instant>,
    pub curves: BTreeMap<String, Vec<PeqBand>>,
    entries: BTreeMap<String, Vec<Measurement>>,
    targets: BTreeMap<String, Vec<f64>>,
    pub local: bool,
    query: String,
    library: Vec<Profile>,
    loaded: bool,
    index: Option<usize>,
    filter: String,
}
impl Default for Lab {
    fn default() -> Self {
        Self {
            tuning: DEFAULTS,
            draft: vec![],
            selected: None,
            changed: false,
            visible: [true; 5],
            file_measurement: None,
            file_target: None,
            file_revision: 0,
            file_error: None,
            result_curves: None,
            default_bass: serde_json::from_str::<Vec<TargetConfig>>(include_str!(
                "../assets/targets.json"
            ))
            .expect("target bass defaults")
            .into_iter()
            .map(|c| (c.label, [c.bass.gain, c.bass.fc, c.bass.q]))
            .collect(),
            due: None,
            curves: Default::default(),
            entries: serde_json::from_str(include_str!("../assets/entries.json"))
                .expect("AutoEq catalog"),
            targets: serde_json::from_str(include_str!("../assets/target_curves.json"))
                .expect("AutoEq curves"),
            local: false,
            query: String::new(),
            library: vec![],
            loaded: false,
            index: None,
            filter: String::new(),
        }
    }
}
pub fn samples(b: &[PeqBand]) -> Vec<f64> {
    (0..96)
        .map(|i| eq_curve::response_db(b, 0., 20. * 1000_f64.powf(i as f64 / 95.)))
        .collect()
}
fn line(ui: &Ui, r: egui::Rect, data: &[f64], color: Color32, range: f32) {
    if data.len() < 2 {
        return;
    }
    let pts = data
        .iter()
        .enumerate()
        .map(|(i, v)| {
            egui::pos2(
                r.left() + r.width() * i as f32 / (data.len() - 1) as f32,
                r.center().y - (*v as f32 / range).clamp(-1., 1.) * r.height() * 0.47,
            )
        })
        .collect();
    ui.painter()
        .add(egui::Shape::line(pts, egui::Stroke::new(1.7, color)));
}
pub fn spark(ui: &mut Ui, data: &[f64], w: f32, h: f32, color: Color32) -> egui::Response {
    let (r, res) = ui.allocate_exact_size(egui::vec2(w, h), egui::Sense::hover());
    if ui.is_rect_visible(r) {
        ui.painter().rect_filled(r, 6, BG);
        ui.painter()
            .hline(r.x_range(), r.center().y, egui::Stroke::new(1., LINE));
        line(
            ui,
            r.shrink(3.),
            data,
            color,
            if h < 40. { 12. } else { 22. },
        );
    }
    res
}
const DEFAULTS: [f64; 14] = [
    0., 105., 0.7, 12., 0., 10000., 0.7, 0., 0.08, 2., 1., 18., 6000., 8000.,
];
const PARAMS: [(&str, &str, f64, f64, f64); 14] = [
    ("bass_boost_gain", "低音增强", -24., 12., 0.1),
    ("bass_boost_fc", "低音 Hz", 40., 200., 1.),
    ("bass_boost_q", "低音 Q", 0.3, 0.8, 0.01),
    ("max_gain", "最大增益", 0., 36., 0.1),
    ("treble_boost_gain", "高音增强", -15., 13., 0.1),
    ("treble_boost_fc", "高音 Hz", 1000., 20000., 100.),
    ("treble_boost_q", "高音 Q", 0.3, 0.8, 0.01),
    ("tilt", "倾斜", -1.5, 1.5, 0.01),
    ("window_size", "平滑", 0., 1., 0.01),
    ("treble_window_size", "高音平滑", 0., 3., 0.01),
    ("treble_gain_k", "高音倍数", 0., 1., 0.01),
    ("max_slope", "最大斜率", 6., 36., 1.),
    ("treble_f_lower", "过渡下限 Hz", 1000., 19900., 100.),
    ("treble_f_upper", "过渡上限 Hz", 1100., 20000., 100.),
];
pub fn request_tuning(values: [f64; 14]) -> BTreeMap<String, f64> {
    let mut result: BTreeMap<_, _> = PARAMS
        .iter()
        .zip(values)
        .map(|(p, v)| (p.0.to_owned(), v))
        .collect();
    result.insert("fs".into(), 48000.);
    result
}
fn controls(ui: &mut Ui, v: &mut [f64; 14]) {
    ui.spacing_mut().item_spacing = egui::vec2(5., 5.);
    ui.spacing_mut().interact_size = egui::vec2(30., 20.);
    ui.spacing_mut().button_padding = egui::vec2(3., 2.);
    for j in 0..4 {
        let n = if j == 3 { 2 } else { 4 };
        ui.columns(n, |cols| {
            for (k, c) in cols.iter_mut().enumerate() {
                let i = j * 4 + k;
                let (key, name, mut min, mut max, step) = PARAMS[i];
                if i == 12 {
                    max = v[13] - 100.
                }
                if i == 13 {
                    min = v[12] + 100.
                }
                c.vertical_centered(|u| {
                    u.label(RichText::new(name).size(11.).color(TEXT2))
                        .on_hover_text(key);
                    u.spacing_mut().slider_width = (u.available_width() - 3.).max(40.);
                    u.add(
                        egui::Slider::new(&mut v[i], min..=max)
                            .show_value(false)
                            .step_by(step),
                    );
                    u.add_sized(
                        [u.available_width(), 20.],
                        egui::DragValue::new(&mut v[i])
                            .range(min..=max)
                            .speed(step)
                            .max_decimals(2),
                    );
                });
            }
        });
    }
}
#[derive(Deserialize)]
struct TargetConfig {
    label: String,
    #[serde(rename = "bassBoost")]
    bass: Bass,
}
#[derive(Deserialize)]
struct Bass {
    gain: f64,
    fc: f64,
    q: f64,
}
struct ResponseCurves {
    hz: Vec<f64>,
    raw: Vec<f64>,
    target: Vec<f64>,
    peq: Vec<f64>,
}
impl ResponseCurves {
    fn from_json(v: &serde_json::Value) -> Option<Self> {
        let read = |key: &str| {
            v[key]
                .as_array()?
                .iter()
                .map(|x| x.as_f64().filter(|x| x.is_finite()))
                .collect::<Option<Vec<_>>>()
        };
        let hz = read("frequency")?;
        let raw = read("raw")?;
        let target = read("target")?;
        if hz.len() < 2
            || hz.len() != raw.len()
            || hz.len() != target.len()
            || hz[0] <= 0.
            || hz.windows(2).any(|s| s[1] <= s[0])
        {
            return None;
        }
        let peq = read("parametric_eq")
            .filter(|p| p.len() == hz.len())
            .unwrap_or_default();
        Some(Self {
            hz,
            raw,
            target,
            peq,
        })
    }
}
impl Lab {
    pub fn clear_result(&mut self) {
        self.result_curves = None;
        self.draft.clear();
        self.changed = false;
        self.selected = None;
    }
    pub fn accept_curves(&mut self, fr: &serde_json::Value) -> bool {
        self.result_curves = ResponseCurves::from_json(fr);
        self.result_curves.is_some()
    }
    pub fn imported_data(
        &self,
    ) -> (
        Option<fiio_control_rs::autoeq::CurveData>,
        Option<fiio_control_rs::autoeq::CurveData>,
    ) {
        (
            self.file_measurement.as_ref().map(|c| c.data.clone()),
            self.file_target.as_ref().map(|c| c.data.clone()),
        )
    }
    fn import_file(&mut self, measurement: bool) {
        self.file_error = None;
        let result = auto_curves::choose()
            .and_then(|chosen| chosen.as_deref().map(auto_curves::load).transpose());
        match result {
            Ok(Some(file)) => {
                if measurement {
                    self.file_measurement = Some(file)
                } else {
                    self.file_target = Some(file)
                }
                self.file_revision = self.file_revision.wrapping_add(1)
            }
            Ok(None) => {}
            Err(e) => self.file_error = Some(e),
        }
    }
}

const CURVE_NAMES: [&str; 5] = ["原数据", "目标", "均衡器", "均衡后", "设备"];

/// A missing measurement must remain missing; display only selected curves, with actual
/// response values (including the unit) and an explicit no-data state.
fn hover_lines(
    hz: f64,
    values: [Option<f64>; 5],
    visible: [bool; 5],
) -> Vec<(Option<usize>, String)> {
    let mut rows = vec![(None, format!("{hz:.0} Hz"))];
    for i in 0..5 {
        if visible[i] {
            let value = match values[i].filter(|v| v.is_finite()) {
                Some(v) => format!("{v:+.2} dB"),
                None => "无数据".into(),
            };
            rows.push((Some(i), format!("{}  {value}", CURVE_NAMES[i])));
        }
    }
    rows
}

/// Prefer the corner opposite the pointer so the current frequency and curve crossing
/// stay visible. Clamp to the plot, even when there is very little space.
fn hover_panel_rect(plot: egui::Rect, pos: egui::Pos2, requested: egui::Vec2) -> egui::Rect {
    let inside = plot.shrink(6.);
    let size = requested.min(inside.size()).max(egui::Vec2::ZERO);
    let x = if pos.x < inside.center().x {
        inside.right() - size.x
    } else {
        inside.left()
    };
    let y = if pos.y < inside.center().y {
        inside.bottom() - size.y
    } else {
        inside.top()
    };
    egui::Rect::from_min_size(egui::pos2(x, y), size)
}

fn plot(ui: &mut Ui, lab: &mut Lab, target: &str, original: &[PeqBand], height: f32) {
    let palette = [
        BLUE,
        GREEN,
        Color32::from_rgb(246, 165, 72),
        RED2,
        Color32::from_rgb(72, 213, 227),
    ];
    let names = CURVE_NAMES;
    let side_legend = ui.available_width() >= 450.;
    if !side_legend {
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().button_padding = egui::vec2(6., 4.);
            for i in 0..5 {
                ui.toggle_value(
                    &mut lab.visible[i],
                    RichText::new(names[i]).color(palette[i]),
                );
            }
        });
    }
    let (frame, res) = ui.allocate_exact_size(
        egui::vec2(ui.available_width(), height),
        egui::Sense::hover(),
    );
    let p = ui.painter().clone();
    p.rect_filled(frame, 8, CARD);
    let r = egui::Rect::from_min_max(
        frame.min + egui::vec2(46., 18.),
        frame.max - egui::vec2(if side_legend { 93. } else { 23. }, 29.),
    );
    if side_legend {
        for i in 0..5 {
            let item = egui::Rect::from_min_size(
                egui::pos2(r.right() + 15., r.center().y - 66. + i as f32 * 27.),
                egui::vec2(70., 23.),
            );
            let color = if lab.visible[i] { palette[i] } else { MUTED };
            if ui
                .place(
                    item,
                    egui::Button::selectable(lab.visible[i], RichText::new(names[i]).color(color)),
                )
                .clicked()
            {
                lab.visible[i] = !lab.visible[i];
            }
        }
    }
    for db in (-24..=24).step_by(6) {
        let y = r.center().y - db as f32 / 24. * r.height() * 0.47;
        if db == 0 {
            p.hline(r.x_range(), y, egui::Stroke::new(1., MUTED));
        } else {
            p.extend(egui::Shape::dashed_line(
                &[egui::pos2(r.left(), y), egui::pos2(r.right(), y)],
                egui::Stroke::new(1., LINE),
                3.,
                5.,
            ));
        }
        p.text(
            egui::pos2(r.left() - 6., y),
            egui::Align2::RIGHT_CENTER,
            format!("{db} dB"),
            egui::FontId::proportional(10.),
            TEXT2,
        );
    }
    for f in [
        20_f32, 50., 100., 200., 500., 1000., 2000., 5000., 10000., 20000.,
    ] {
        let x = r.left() + r.width() * (f / 20.).log10() / 3.;
        p.extend(egui::Shape::dashed_line(
            &[egui::pos2(x, r.top()), egui::pos2(x, r.bottom())],
            egui::Stroke::new(1., LINE),
            3.,
            5.,
        ));
        p.text(
            egui::pos2(x, r.bottom() + 12.),
            egui::Align2::CENTER_CENTER,
            if f >= 1000. {
                format!("{}k", f / 1000.)
            } else {
                format!("{f}")
            },
            egui::FontId::proportional(10.),
            TEXT2,
        );
    }
    let source = lab.result_curves.as_ref();
    let preview = lab.targets.get(target);
    let value_at = |f: f64| -> [Option<f64>; 5] {
        let raw = source
            .and_then(|v| auto_curves::at(&v.hz, &v.raw, f))
            .or_else(|| {
                if source.is_some() {
                    None
                } else {
                    lab.file_measurement
                        .as_ref()
                        .and_then(|v| auto_curves::at(&v.data.frequency, &v.data.raw, f))
                }
            });
        let goal = if let Some(v) = source {
            auto_curves::at(&v.hz, &v.target, f)
        } else if let Some(v) = &lab.file_target {
            auto_curves::at(&v.data.frequency, &v.data.raw, f)
        } else {
            preview.and_then(|values| bundled_value(values, f))
        };
        // "equalization" is the ideal correction, not the generated finite-band PEQ.
        let eq = source.and_then(|v| {
            if !lab.changed && !v.peq.is_empty() {
                auto_curves::at(&v.hz, &v.peq, f)
            } else if !lab.draft.is_empty() {
                Some(eq_curve::response_db(&lab.draft, 0., f))
            } else {
                None
            }
        });
        [
            raw,
            goal,
            eq,
            raw.zip(eq).map(|(a, b)| a + b),
            (!original.is_empty()).then(|| eq_curve::response_db(original, 0., f)),
        ]
    };
    let mut pts: [Vec<egui::Pos2>; 5] = Default::default();
    for step in 0..=256 {
        let t = step as f32 / 256.;
        let hz = 20. * 1000_f64.powf(t as f64);
        for (i, v) in value_at(hz).into_iter().enumerate() {
            if lab.visible[i] {
                if let Some(y) = v {
                    pts[i].push(egui::pos2(
                        r.left() + r.width() * t,
                        r.center().y - (y as f32 / 24.) * r.height() * 0.47,
                    ));
                }
            }
        }
    }
    for (i, points) in pts.into_iter().enumerate() {
        if points.len() > 1 {
            p.with_clip_rect(r).add(egui::Shape::line(
                points,
                egui::Stroke::new(1.8, palette[i]),
            ));
        }
    }

    if let Some(pos) = res.hover_pos().filter(|p| r.contains(*p)) {
        let hz = 20. * 1000_f64.powf(((pos.x - r.left()) / r.width()) as f64);
        p.vline(pos.x, r.y_range(), egui::Stroke::new(1., TEXT2));
        let rows = hover_lines(hz, value_at(hz), lab.visible);
        let narration = rows
            .iter()
            .map(|(_, s)| s.as_str())
            .collect::<Vec<_>>()
            .join("\n");
        res.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Label, true, &narration));
        // Paint immediately instead of relying on native tooltip timing. This is visual
        // only: it does not create an overlapping clickable widget or hide the chart hover.
        let font = egui::FontId::proportional(12.);
        let max_text = (r.width() - 28.).max(1.);
        let text_rows: Vec<_> = rows
            .into_iter()
            .map(|(i, s)| {
                let color = i.map_or(TEXT, |i| palette[i]);
                let galley = p.layout(s, font.clone(), color, max_text);
                (galley, color)
            })
            .collect();
        let width = text_rows
            .iter()
            .map(|(galley, _)| galley.size().x)
            .fold(0., f32::max);
        let height = text_rows
            .iter()
            .map(|(galley, _)| galley.size().y + 3.)
            .sum::<f32>();
        let panel = hover_panel_rect(r, pos, egui::vec2(width + 16., height + 12.));
        let overlay = p.with_clip_rect(panel.intersect(r));
        overlay.rect_filled(panel, 6, alpha(BG, 240));
        overlay.rect_stroke(
            panel,
            6,
            egui::Stroke::new(1., TEXT2),
            egui::StrokeKind::Inside,
        );
        let mut y = panel.top() + 6.;
        for (galley, color) in text_rows {
            let h = galley.size().y;
            overlay.galley(egui::pos2(panel.left() + 8., y), galley, color);
            y += h + 3.;
        }
    } else {
        res.widget_info(|| {
            egui::WidgetInfo::labeled(
                egui::WidgetType::Label,
                true,
                "频率响应曲线，移动鼠标查看实际频率和曲线数值",
            )
        });
    }

    if original.is_empty() {
        ui.label(label("设备：暂无已启用的 K17 预设回读。"));
    }
    if source.is_none() {
        ui.label(label(
            "当前仅预览参考数据；运行自动 EQ 后显示生成的 PEQ 及其均衡后曲线。",
        ));
    }
}

// Bundled target_curves were sampled from the API at 20 Hz with fr_f_step=1.05.
fn bundled_value(data: &[f64], f: f64) -> Option<f64> {
    let i = (f / 20.).ln() / 1.05_f64.ln();
    if !i.is_finite() || i < 0. || i > data.len().checked_sub(1)? as f64 {
        return None;
    }
    let n = i.floor() as usize;
    let a = *data.get(n)?;
    Some(a + (data.get(n + 1).copied().unwrap_or(a) - a) * i.fract())
} // Port the local AutoEqCatalog L/P/H parser to the exported TSV formats.
fn parse(row: &str, salt: bool) -> Option<Profile> {
    let cols: Vec<_> = row.split('\t').collect();
    let (name, info, preamp, params) = if salt && cols.len() == 7 {
        (
            cols[3],
            format!("Salt · {} · {}", cols[2], cols[1]),
            cols[4].parse().ok(),
            cols[6],
        )
    } else if !salt && cols.len() == 5 && cols[3] == "1" {
        (cols[1], format!("Poweramp · {}", cols[2]), None, cols[4])
    } else {
        return None;
    };
    let mut bands = vec![];
    for seg in params.split(';') {
        let mut f = seg.split(',');
        let kind = match f.next()? {
            "P" => FilterType::Peak,
            "L" => FilterType::LowShelf,
            "H" => FilterType::HighShelf,
            _ => return None,
        };
        let freq = f.next()?.parse().ok()?;
        let gain = f.next()?.parse().ok()?;
        let q = f.next()?.parse().ok()?;
        if bands.len() >= 31
            || !(19.7..=20600.).contains(&freq)
            || !(-24.0..=12.).contains(&gain)
            || !(0.4..=128.).contains(&q)
        {
            return None;
        }
        bands.push(PeqBand::new(bands.len() as u8, freq, gain, q, kind));
    }
    if bands.is_empty() {
        return None;
    }
    Some(Profile {
        name: name.into(),
        info,
        preamp,
        bands,
    })
}
impl Lab {
    fn load(&mut self, dir: &str) {
        self.library.clear();
        self.index = None;
        // Recognize both historical and neutral export names. Read only these exact files;
        // never scan arbitrary TSV files, merge header previews or double count identical copies.
        for (salt, names, header) in [
            (
                true,
                ["salt_autoeq_catalog.tsv", "sample-a_eq_catalog.tsv"],
                "id\tform\tbrand\tmodel\tpreamp\tfilter_count\tfilters",
            ),
            (
                false,
                ["poweramp_eq_presets.tsv", "sample-b_eq_presets.tsv"],
                "id\tname\tmeta\tparametric\tbands",
            ),
        ] {
            for file in names {
                let path = std::path::Path::new(dir).join(file);
                if !path
                    .metadata()
                    .is_ok_and(|m| m.is_file() && m.len() <= 64 * 1024 * 1024)
                {
                    continue;
                }
                if let Ok(data) = std::fs::read_to_string(path) {
                    let mut rows = data.lines();
                    if rows
                        .next()
                        .map(|s| s.trim_start_matches('\u{feff}').trim_end())
                        != Some(header)
                    {
                        continue;
                    }
                    let before = self.library.len();
                    self.library.extend(rows.filter_map(|r| parse(r, salt)));
                    if self.library.len() > before {
                        break;
                    }
                }
            }
        }
        self.library.sort_by(|a, b| a.name.cmp(&b.name));
        self.loaded = true
    }
}
impl StudioApp {
    pub fn preferences_ui(&mut self, ui: &mut Ui) {
        let p = &mut self.remote.prefs;
        card().show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(title("操作确认"));
            ui.label(label(
                "勾选时弹窗确认。关闭提示不影响设备校验、音量限制与回读。",
            ));
            ui.add_space(8.);
            egui::Grid::new("confirm-prefs")
                .spacing([22., 8.])
                .show(ui, |ui| {
                    for (i, n) in [
                        "工作模式切换",
                        "切换均衡器",
                        "重读覆盖草稿",
                        "保存 EQ 参数",
                        "重置预设",
                        "SC 设备设置",
                    ]
                    .iter()
                    .enumerate()
                    {
                        ui.checkbox(&mut p.ask[i], *n);
                        if i % 3 == 2 {
                            ui.end_row()
                        }
                    }
                });
            ui.horizontal_wrapped(|ui| {
                if ui.button("全部开启").clicked() {
                    p.ask.fill(true)
                }
                if ui.button("全部关闭").clicked() {
                    p.ask.fill(false)
                }
                ui.add(
                    egui::Slider::new(&mut p.seconds, 0..=10).text("提示秒数（0 关闭普通提示）"),
                );
            });
        });
        ui.add_space(10.);
        card().show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(title("音量与曲线"));
            ui.add(egui::Slider::new(&mut p.limit, 1..=120).text("本机音量上限"));
            ui.label(label("实际取本机与 K17 上限中较低的值，不改变设备设置。"));
            ui.checkbox(&mut p.previews, "显示已读预设曲线");
            ui.checkbox(&mut p.shelves, "AutoEQ 使用 8 个峰值滤波器及高低架");
            ui.horizontal_wrapped(|ui| {
                ui.label("本地 EQ 目录");
                if ui
                    .add(egui::TextEdit::singleline(&mut p.folder).desired_width(390.))
                    .changed()
                {
                    self.lab.loaded = false
                }
                if ui.button("重载").clicked() {
                    self.lab.load(&p.folder)
                }
                ui.label(format!("{} 条已加载", self.lab.library.len()));
            });
            if ui.button("清除预设曲线缓存").clicked() {
                self.lab.curves.clear()
            }
        });
        ui.add_space(10.);
    }
    pub fn catalog_ui(&mut self, ui: &mut Ui, start: &mut bool) {
        let lab = &mut self.lab;
        let old = lab.tuning;
        let old_files = lab.file_revision;
        let prev = (
            self.ae_name.clone(),
            self.ae_source.clone(),
            self.ae_rig.clone(),
            self.ae_target.clone(),
            self.remote.prefs.shelves,
            lab.local,
        );
        let mut import = None;
        ui.add_enabled_ui(!self.ae_busy, |ui| {
            ui.horizontal(|ui| {
                ui.selectable_value(&mut lab.local, false, "在线 AutoEQ");
                ui.selectable_value(&mut lab.local, true, "本地预设");
                ui.hyperlink_to(
                    "飞傲自动 EQ",
                    "https://fiiocontrol.fiio.com/equalizer/auto-eq",
                );
            });
            ui.add_space(9.);
            if lab.local {
                if !lab.loaded {
                    lab.load(&self.remote.prefs.folder)
                }
                ui.horizontal(|ui| {
                    ui.add(
                        egui::TextEdit::singleline(&mut lab.filter)
                            .hint_text("搜索耳机、来源或佩戴类型")
                            .desired_width(320.),
                    );
                    chip(ui, &format!("{} 条兼容 PEQ", lab.library.len()), BLUE);
                });
                if lab.library.is_empty() {
                    ui.label("未找到可用 TSV 文件，请在设置中指定本地 EQ 目录。");
                    return;
                }
                let q = lab.filter.to_lowercase();
                let ids: Vec<_> = lab
                    .library
                    .iter()
                    .enumerate()
                    .filter(|(_, v)| {
                        q.is_empty()
                            || v.name.to_lowercase().contains(&q)
                            || v.info.to_lowercase().contains(&q)
                    })
                    .map(|(i, _)| i)
                    .collect();
                if !lab.index.is_some_and(|i| ids.contains(&i)) {
                    lab.index = ids.first().copied()
                }
                ui.add_space(8.);
                egui::ScrollArea::vertical()
                    .id_salt("local-preset-list")
                    .max_height(265.)
                    .show_rows(ui, 48., ids.len(), |ui, range| {
                        for i in range {
                            let id = ids[i];
                            let p = &lab.library[id];
                            ui.horizontal(|ui| {
                                spark(
                                    ui,
                                    &samples(&p.bands),
                                    145.,
                                    36.,
                                    if lab.index == Some(id) { RED2 } else { BLUE },
                                );
                                if ui
                                    .selectable_label(
                                        lab.index == Some(id),
                                        format!("{}\n{}", p.name, p.info),
                                    )
                                    .clicked()
                                {
                                    lab.index = Some(id)
                                }
                            });
                        }
                    });
                if let Some(id) = lab.index {
                    let p = &lab.library[id];
                    ui.add_space(12.);
                    ui.label(title(&p.name));
                    ui.label(label(&format!(
                        "{} · {} 段 · 前级 {}",
                        p.info,
                        p.bands.len(),
                        p.preamp
                            .map(|v| format!("{v:.1} dB"))
                            .unwrap_or("未提供".into())
                    )));
                    spark(ui, &samples(&p.bands), ui.available_width(), 110., RED2);
                    if ui.add(primary_button("导入均衡器草稿")).clicked() {
                        import = Some(p.bands.clone())
                    }
                }
                return;
            }
            let total = ui.available_width();
            let w = ((total-12.) / 3.).max(242.).min(total*0.49);
            ui.horizontal_top(|ui| {
                ui.allocate_ui_with_layout(
                    egui::vec2(w, 0.),
                    egui::Layout::top_down(egui::Align::Min),
                    |ui| {
                        ui.set_width(w);
                        ui.spacing_mut().item_spacing = egui::vec2(6., 5.);
                        ui.horizontal_wrapped(|ui|{ ui.label(title("耳机测量"));
                            if ui.small_button("导入测量文件…").on_hover_text("打开本地 CSV 或 TXT，只在点击发送并计算时上传数值").clicked(){lab.import_file(true);}
                        });
                        egui::ComboBox::from_id_salt("headphones")
                            .width(w)
                            .selected_text(lab.file_measurement.as_ref().map_or(self.ae_name.as_str(),|v|&v.name))
                            .show_ui(ui, |ui| {
                                ui.add(
                                    egui::TextEdit::singleline(&mut lab.query)
                                        .hint_text(format!("搜索 {} 个型号", lab.entries.len()))
                                        .desired_width(w - 20.),
                                );
                                let query = lab.query.trim().to_lowercase();
                                let entries: Vec<_> = lab
                                    .entries
                                    .iter()
                                    .filter(|(name, ms)| name.to_lowercase().contains(&query) || ms.iter().any(|m|m.source.to_lowercase().contains(&query) || m.rig.to_lowercase().contains(&query)))
                                    .collect();
                                if entries.is_empty() {
                                    ui.label("没有匹配结果");
                                }
                                egui::ScrollArea::vertical().max_height(190.).show_rows(
                                    ui,
                                    24.,
                                    entries.len(),
                                    |ui, range| {
                                        for i in range {
                                            let (name, ms) = entries[i];
                                            if ui
                                                .selectable_label(*name == self.ae_name, name)
                                                .clicked()
                                            {
                                                if lab.file_measurement.take().is_some(){lab.file_revision+=1;}
                                                self.ae_name = name.clone();
                                                self.ae_source = ms[0].source.clone();
                                                self.ae_rig = ms[0].rig.clone();
                                                lab.query.clear();
                                                ui.close()
                                            }
                                        }
                                    },
                                );
                            });
                        if let Some(file)=&lab.file_measurement {ui.label(label(&format!("本地测量 · {} 个频点",file.data.frequency.len())));}else{egui::ComboBox::from_id_salt("measurement")
                            .width(w)
                            .selected_text(format!("{} · {}", self.ae_source, self.ae_rig))
                            .show_ui(ui, |ui| {
                                if let Some(ms) = lab.entries.get(&self.ae_name) {
                                    for m in ms {
                                        if ui
                                            .selectable_label(
                                                m.source == self.ae_source && m.rig == self.ae_rig,
                                                format!("{} · {} · {}", m.source, m.rig, m.form),
                                            )
                                            .clicked()
                                        {
                                            self.ae_source = m.source.clone();
                                            self.ae_rig = m.rig.clone();
                                        }
                                    }
                                }
                            });
                        }
                        ui.horizontal_wrapped(|ui|{ui.label(title("目标曲线")); if ui.small_button("导入目标文件…").on_hover_text("打开本地 CSV 或 TXT；仅发送数值，不发送文件名和路径").clicked(){lab.import_file(false);} });
                        egui::ComboBox::from_id_salt("target-curve")
                            .width(w)
                            .selected_text(lab.file_target.as_ref().map_or(self.ae_target.as_str(),|v|&v.name))
                            .show_ui(ui, |ui| {
                                for (name, v) in &lab.targets {
                                    ui.horizontal(|ui| {
                                        let r = spark(ui, v, 74., 28., BLUE);
                                        if ui
                                            .selectable_label(*name == self.ae_target, name)
                                            .clicked()
                                            || r.interact(egui::Sense::click()).clicked()
                                        {
                                            if lab.file_target.take().is_some(){lab.file_revision+=1;}
                                            self.ae_target = name.clone();
                                            if let Some(b)=lab.default_bass.get(name){lab.tuning[..3].copy_from_slice(b);}

                                            ui.close()
                                        }
                                    });
                                }
                            });
                        if let Some(e)=&lab.file_error{ui.colored_label(AMBER,e);}
                        let imported=lab.file_measurement.is_some() || lab.file_target.is_some();
                        if imported {ui.label(label("已在本地预览。发送并计算只向 autoeq.app 提交频率/dB 数组，不含文件名或路径。"));}
                        ui.horizontal_wrapped(|ui| {
                            if ui.add(primary_button(if imported{"发送曲线并计算"}else if self.ae_result.is_some(){"重新计算"}else{"自动 EQ"})).clicked() {
                                *start = true
                            }
                            if ui.add(ghost_button("随机自动 EQ")).on_hover_text("保留测量，随机改用另一个非 Flat 的内置目标").clicked(){
                                use std::hash::BuildHasher;
                                let candidates:Vec<_>=lab.targets.keys().filter(|k|k.as_str()!="Flat" && (lab.file_target.is_some() || **k!=self.ae_target)).collect();
                                if !candidates.is_empty() {
                                    let index=std::collections::hash_map::RandomState::new().hash_one(lab.file_revision) as usize % candidates.len();
                                    self.ae_target=candidates[index].clone(); if lab.file_target.take().is_some(){lab.file_revision+=1;}
                                    if let Some(b)=lab.default_bass.get(&self.ae_target){lab.tuning[..3].copy_from_slice(b);}
                                    // A custom measurement must still be explicitly submitted.
                                    *start=lab.file_measurement.is_none();
                                }
                            }
                            if ui.add(ghost_button("重置")).clicked() {
                                lab.tuning = DEFAULTS;
                            }
                            ui.checkbox(&mut self.remote.prefs.shelves, "8 峰 + 高低架")
                                .on_hover_text("取消后使用十段图示 EQ");
                        });
                        controls(ui, &mut lab.tuning);
                    },
                );
                ui.vertical(|ui| {
                    ui.set_width((total - w - 12.).max(230.));
                    plot(
                        ui,
                        lab,
                        &self.ae_target,
                        if self.online && self.k17 && self.peq_switch {&self.original} else {&[]},
                        390.,
                    );
                });
            });
        });
        if old_files != lab.file_revision
            || old != lab.tuning
            || prev
                != (
                    self.ae_name.clone(),
                    self.ae_source.clone(),
                    self.ae_rig.clone(),
                    self.ae_target.clone(),
                    self.remote.prefs.shelves,
                    lab.local,
                )
        {
            self.ae_result = None;
            self.ae_error = None;
            lab.clear_result();
            lab.due = (!lab.local && lab.file_measurement.is_none() && lab.file_target.is_none())
                .then(|| std::time::Instant::now() + std::time::Duration::from_millis(600));
        }
        if let Some(time) = lab.due {
            if *start || std::time::Instant::now() >= time {
                *start = true;
                lab.due = None;
            } else {
                ui.ctx()
                    .request_repaint_after(std::time::Duration::from_millis(80));
            }
        }
        if self.ae_busy {
            ui.spinner();
            ui.label("正在计算频响…");
        }
        if let Some(b) = import {
            self.bands = b;
            self.bands_dirty = true;
            self.selected_band = None;
            self.page = crate::app::Page::Equalizer
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn hover_readout_preserves_missing_values_and_selection() {
        assert_eq!(
            hover_lines(
                1000.,
                [Some(0.25), None, Some(-1.234), Some(7.), Some(f64::NAN)],
                [true, false, true, false, true]
            ),
            vec![
                (None, "1000 Hz".into()),
                (Some(0), "原数据  +0.25 dB".into()),
                (Some(2), "均衡器  -1.23 dB".into()),
                (Some(4), "设备  无数据".into()),
            ]
        );
        assert_eq!(
            hover_lines(20., [None; 5], [false; 5]),
            vec![(None, "20 Hz".into())]
        );
    }
    #[test]
    fn hover_readout_panel_stays_inside_plot() {
        for w in [90., 150., 400., 800.] {
            for h in [90., 160., 390.] {
                let plot = egui::Rect::from_min_size(egui::pos2(20., 50.), egui::vec2(w, h));
                let requested = egui::vec2(140., 120.);
                for p in [
                    plot.min,
                    plot.max,
                    plot.center(),
                    plot.left_top(),
                    plot.right_bottom(),
                ] {
                    let panel = hover_panel_rect(plot, p, requested);
                    assert!(plot.contains_rect(panel));
                    if w > 310. && h > 270. {
                        assert!(
                            !panel.contains(p),
                            "pointer must not be covered on a roomy plot"
                        );
                    }
                }
            }
        }
    }

    #[test]
    #[ignore = "requires local TSV files"]
    fn installed_catalog() {
        let mut lab = Lab::default();
        lab.load(&Prefs::default().folder);
        println!("local entries {}", lab.library.len());
        assert!(!lab.library.is_empty());
    }
    #[test]
    fn catalog() {
        let l = Lab::default();
        assert!(l.entries.len() > 6000);
        assert_eq!(l.targets.len(), 11);
        assert!(l.targets["Flat"].iter().all(|x| *x == 0.))
    }
    #[test]
    fn neutral_export_alias_does_not_duplicate_or_use_preview() {
        use std::{fs, path::PathBuf};
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("target")
            .join(format!("catalog-alias-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let a="id\tform\tbrand\tmodel\tpreamp\tfilter_count\tfilters\n1\tin-ear\tMaker\tTest\t0\t1\tP,500,1,1\n";
        let b = "id\tname\tmeta\tparametric\tbands\n1\tOther\tSource\t1\tP,125,0,1\n";
        fs::write(dir.join("sample-a_eq_catalog.tsv"), a).unwrap();
        fs::write(dir.join("sample-a_eq_catalog_head.tsv"), a).unwrap();
        fs::write(dir.join("sample-b_eq_presets.tsv"), b).unwrap();
        fs::write(dir.join("salt_autoeq_catalog.tsv"), "bad header\n").unwrap();
        let mut lab = Lab::default();
        lab.load(dir.to_str().unwrap());
        assert_eq!(lab.library.len(), 2);
        fs::write(dir.join("salt_autoeq_catalog.tsv"), a).unwrap();
        lab.load(dir.to_str().unwrap());
        assert_eq!(lab.library.len(), 2);
        for name in [
            "sample-a_eq_catalog.tsv",
            "sample-a_eq_catalog_head.tsv",
            "sample-b_eq_presets.tsv",
            "salt_autoeq_catalog.tsv",
        ] {
            fs::remove_file(dir.join(name)).unwrap();
        }
        fs::remove_dir(dir).unwrap();
    }
    #[test]
    fn local_formats() {
        assert!(parse("1\tA\tB\t1\tP,500,1,1", false).is_some());
        assert!(parse("id\tin-ear\tB\tA\t-3\t1\tL,80,2,0.7", true).is_some());
        assert!(parse("1\tA\tB\t0\tG,200,1", false).is_none());
    }
    #[test]
    fn real_response_grid_not_ideal_eq() {
        let r=ResponseCurves::from_json(&serde_json::json!({"frequency":[20,90,1300],"raw":[2,3,4],"target":[0,0,1],"equalization":[3,20,0],"parametric_eq":[4,-1,2]})).unwrap();
        assert_eq!(auto_curves::at(&r.hz, &r.peq, 90.), Some(-1.));
        assert_eq!(r.raw[1] + r.peq[1], 2.);
        assert!(ResponseCurves::from_json(
            &serde_json::json!({"frequency":[50,40],"raw":[0,2],"target":[2,3]})
        )
        .is_none());
        assert_eq!(bundled_value(&[3., 6.], 20.), Some(3.));
    }
    #[test]
    fn autoeq_parameters() {
        let mut req =
            fiio_control_rs::autoeq::AutoEqRequest::new("headphones", "source", "rig", "target");
        req.tuning = request_tuning(DEFAULTS);
        let v = serde_json::to_value(req).unwrap();
        for ((k, _, lo, hi, _), val) in PARAMS.iter().zip(DEFAULTS) {
            assert_eq!(v[*k], val);
            assert!((*lo..=*hi).contains(&val));
        }
        assert_eq!(v["fs"], 48000.);
        assert!(v["treble_f_upper"].as_f64() > v["treble_f_lower"].as_f64());
    }
    #[test]
    fn prefs_roundtrip() {
        let mut p = Prefs::default();
        p.ask[1] = false;
        let s = serde_json::to_string(&p).unwrap();
        let v: Prefs = serde_json::from_str(&s).unwrap();
        assert!(!v.ask[1] && v.ask[0])
    }
}

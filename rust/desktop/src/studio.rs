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
    #[serde(skip)]
    row: usize,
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

#[derive(Clone, Debug, PartialEq, Eq)]
struct HeadphoneMatch {
    /// Exact catalog key. Never pass its normalized spelling to AutoEq.
    name: String,
    /// A measurement hint when the query explicitly matches that measurement.
    measurement: Option<usize>,
}

/// Search normalization is display-only: Unicode lowercasing, full-width Latin/digits,
/// whitespace, dashes and punctuation; native alphabetic characters remain intact.
fn headphone_key(input: &str) -> String {
    let mut key: String = input
        .chars()
        .map(|c| {
            if ('\u{ff01}'..='\u{ff5e}').contains(&c) {
                char::from_u32(c as u32 - 0xfee0).unwrap_or(c)
            } else {
                c
            }
        })
        .flat_map(char::to_lowercase)
        .filter(|c| c.is_alphanumeric())
        .collect();
    // Common Chinese spellings of brands in this English-language public catalog.
    // This only affects lookup, not model names displayed or parameters sent to the API.
    for (alias, canonical) in [
        ("森海塞尔", "sennheiser"),
        ("森海塞爾", "sennheiser"),
        ("森海", "sennheiser"),
        ("索尼", "sony"),
        ("飞傲", "fiio"),
        ("飛傲", "fiio"),
        ("拜亚动力", "beyerdynamic"),
        ("拜亞動力", "beyerdynamic"),
        ("铁三角", "audiotechnica"),
        ("鐵三角", "audiotechnica"),
        ("水月雨", "moondrop"),
        ("舒尔", "shure"),
        ("舒爾", "shure"),
        ("天龙", "denon"),
        ("天龍", "denon"),
        ("山灵", "shanling"),
        ("山靈", "shanling"),
    ] {
        if key.contains(alias) {
            key = key.replace(alias, canonical);
        }
    }
    key
}

fn search_headphones(
    catalog: &BTreeMap<String, Vec<Measurement>>,
    input: &str,
) -> Vec<HeadphoneMatch> {
    let query = headphone_key(input);
    if input.trim().is_empty() {
        return catalog
            .keys()
            .map(|name| HeadphoneMatch {
                name: name.clone(),
                measurement: None,
            })
            .collect();
    }
    if query.is_empty() {
        return Vec::new();
    }
    let terms: Vec<String> = input
        .split_whitespace()
        .map(headphone_key)
        .filter(|s| !s.is_empty())
        .collect();
    let mut matches = Vec::new();
    for (name, measurements) in catalog {
        let model = headphone_key(name);
        let on_model = match () {
            _ if model == query => Some(0),
            _ if model.ends_with(&query) => Some(1),
            _ if model.starts_with(&query) => Some(2),
            _ if model.contains(&query) => Some(3),
            _ if terms.len() > 1 && terms.iter().all(|q| model.contains(q)) => Some(4),
            _ => None,
        };
        let ranked = on_model.map(|rank| (rank, None)).or_else(|| {
            measurements.iter().enumerate().find_map(|(i, m)| {
                let source = headphone_key(&m.source);
                let rig = headphone_key(&m.rig);
                let form = headphone_key(&m.form);
                let matches_measurement = source.contains(&query)
                    || rig.contains(&query)
                    || form.contains(&query)
                    || (terms.len() > 1
                        && terms.iter().all(|t| {
                            model.contains(t)
                                || source.contains(t)
                                || rig.contains(t)
                                || form.contains(t)
                        }));
                matches_measurement.then_some((5, Some(i)))
            })
        });
        if let Some((rank, measurement)) = ranked {
            matches.push((
                rank,
                HeadphoneMatch {
                    name: name.clone(),
                    measurement,
                },
            ));
        }
    }
    // All original measurement variants remain distinct; favor exact and concise matches.
    matches.sort_by(|(rank_a, a), (rank_b, b)| {
        rank_a
            .cmp(rank_b)
            .then_with(|| a.name.len().cmp(&b.name.len()))
            .then_with(|| a.name.cmp(&b.name))
    });
    matches.into_iter().map(|(_, m)| m).collect()
}

fn pick_measurement<'a>(
    measurements: &'a [Measurement],
    source: &str,
    rig: &str,
    preference: Option<usize>,
    same_model: bool,
) -> Option<&'a Measurement> {
    // Explicit source query may select that actual source/rig. Otherwise preserve a current
    // selection for the same model, or use the first catalog measurement for a new model.
    preference
        .and_then(|i| measurements.get(i))
        .or_else(|| {
            same_model
                .then(|| {
                    measurements
                        .iter()
                        .find(|m| m.source == source && m.rig == rig)
                })
                .flatten()
        })
        .or_else(|| measurements.first())
}

fn preset_match(name: &str, info: &str, query: &str, terms: &[String]) -> bool {
    if query.is_empty() {
        return false;
    }
    let name = headphone_key(name);
    let info = headphone_key(info);
    name.contains(query)
        || info.contains(query)
        || (terms.len() > 1 && terms.iter().all(|t| name.contains(t) || info.contains(t)))
}

fn search_profiles(profiles: &[Profile], input: &str) -> Vec<usize> {
    if input.trim().is_empty() {
        return (0..profiles.len()).collect();
    }
    let query = headphone_key(input);
    let terms: Vec<_> = input
        .split_whitespace()
        .map(headphone_key)
        .filter(|s| !s.is_empty())
        .collect();
    profiles
        .iter()
        .enumerate()
        .filter_map(|(i, p)| preset_match(&p.name, &p.info, &query, &terms).then_some(i))
        .collect()
}

#[derive(Default)]
struct Picker {
    query: String,
    cached: String,
    hits: Vec<HeadphoneMatch>,
}
type Catalog = BTreeMap<String, Vec<Measurement>>;

/// Keep the input and clear action the same width when typing or clearing a query.
fn search_field(ui: &mut Ui, query: &mut String, hint: &str) -> bool {
    let width = ui.available_width();
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 6.;
        ui.spacing_mut().button_padding.x = 5.;
        let field = ui.add_sized(
            [(width - 52.).max(80.), 32.],
            egui::TextEdit::singleline(query)
                .margin(egui::Margin::symmetric(9, 5))
                .hint_text(RichText::new(hint).size(14.).color(MUTED)),
        );
        if ui
            .add_enabled(
                !query.is_empty(),
                egui::Button::new("清空").min_size(egui::vec2(46., 32.)),
            )
            .clicked()
        {
            query.clear();
            field.request_focus();
        }
        field.changed()
    })
    .inner
}

fn catalog_modes(ui: &mut Ui, lab: &mut Lab) {
    let segment_width = ((ui.available_width() - 12.) / 3.).min(106.);
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 14.;
        egui::Frame::new()
            .fill(CARD)
            .stroke(egui::Stroke::new(1., LINE))
            .corner_radius(11)
            .inner_margin(3)
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 2.;
                    ui.spacing_mut().button_padding = egui::vec2(4., 5.);
                    for (i, name) in ["耳机模拟", "目标模板", "本地预设"].into_iter().enumerate()
                    {
                        let active = i
                            == if lab.local {
                                2
                            } else if lab.imitate {
                                0
                            } else {
                                1
                            };
                        let mut tab =
                            egui::Button::new(RichText::new(name).size(15.).color(if active {
                                Color32::WHITE
                            } else {
                                TEXT2
                            }))
                            .selected(active)
                            .corner_radius(8)
                            .frame_when_inactive(active);
                        if active {
                            tab = tab.fill(RED).stroke(egui::Stroke::NONE);
                        }
                        if ui.add_sized([segment_width, 33.], tab).clicked() {
                            lab.local = i == 2;
                            lab.imitate = i == 0;
                        }
                    }
                });
            });
        ui.label(label(&format!(
            "{} 款耳机   ·   {} 条测量",
            lab.entries.len(),
            crate::matching::count()
        )));
        ui.hyperlink_to("飞傲官网", "https://fiiocontrol.fiio.com/equalizer/auto-eq");
    });
}

fn curve_heading(ui: &mut Ui, name: &str, color: Color32) {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(8., 8.), egui::Sense::hover());
    ui.painter().circle_filled(rect.center(), 4., color);
    ui.label(RichText::new(name).size(16.).strong().color(TEXT));
}

fn lab_panel() -> egui::Frame {
    egui::Frame::new()
        .fill(CARD)
        .stroke(egui::Stroke::new(1., LINE))
        .corner_radius(13)
        .inner_margin(13)
}

impl Picker {
    fn show(
        &mut self,
        ui: &mut Ui,
        entries: &Catalog,
        name: &mut String,
        source: &mut String,
        rig: &mut String,
        file: Option<&str>,
    ) -> bool {
        let w = ui.available_width();
        let mut chosen = None;
        let reset = search_field(ui, &mut self.query, "型号、品牌或测量来源");
        if self.query.trim().is_empty() {
            egui::ComboBox::from_id_salt("models")
                .width(w)
                .truncate()
                .selected_text(RichText::new(file.unwrap_or(name)).color(TEXT).size(14.5))
                .show_ui(ui, |ui| {
                    let names: Vec<_> = entries.keys().collect();
                    egui::ScrollArea::vertical().max_height(220.).show_rows(
                        ui,
                        26.,
                        names.len(),
                        |ui, range| {
                            for i in range {
                                if ui
                                    .add_sized(
                                        [w - 18., 26.],
                                        egui::Button::selectable(names[i] == name, names[i])
                                            .truncate(),
                                    )
                                    .on_hover_text(names[i])
                                    .clicked()
                                {
                                    chosen = Some(HeadphoneMatch {
                                        name: names[i].clone(),
                                        measurement: None,
                                    });
                                    ui.close();
                                }
                            }
                        },
                    );
                });
        } else {
            if self.cached != self.query {
                self.hits = search_headphones(entries, &self.query);
                self.cached.clone_from(&self.query);
            }
            if self.hits.is_empty() {
                ui.colored_label(AMBER, "没有匹配的耳机");
            }
            let mut list = egui::ScrollArea::vertical()
                .id_salt("hits")
                .max_height(142.)
                .auto_shrink([false, true]);
            if reset {
                list = list.vertical_scroll_offset(0.)
            }
            list.show_rows(ui, 27., self.hits.len(), |ui, range| {
                for i in range {
                    let hit = &self.hits[i];
                    if ui
                        .add_sized(
                            [w - 12., 27.],
                            egui::Button::selectable(&hit.name == name, &hit.name).truncate(),
                        )
                        .on_hover_text(&hit.name)
                        .clicked()
                    {
                        chosen = Some(hit.clone());
                    }
                }
            });
            let current = file.unwrap_or(name);
            ui.add(egui::Label::new(label(&format!("当前 · {current}"))).truncate())
                .on_hover_text(current);
        }
        let picked = chosen.is_some();
        if let Some(hit) = chosen {
            if let Some(m) = pick_measurement(
                &entries[&hit.name],
                source,
                rig,
                hit.measurement,
                hit.name == *name,
            ) {
                *name = hit.name;
                source.clone_from(&m.source);
                rig.clone_from(&m.rig);
                self.query.clear();
            }
        }
        if file.is_none() || picked {
            egui::ComboBox::from_id_salt("rig")
                .width(w)
                .truncate()
                .selected_text(
                    RichText::new(format!("{} · {}", source, rig))
                        .color(TEXT2)
                        .size(14.),
                )
                .show_ui(ui, |ui| {
                    if let Some(ms) = entries.get(name) {
                        for m in ms {
                            if ui
                                .selectable_label(
                                    *source == m.source && *rig == m.rig,
                                    format!("{} · {} · {}", m.source, m.rig, m.form),
                                )
                                .clicked()
                            {
                                source.clone_from(&m.source);
                                rig.clone_from(&m.rig);
                            }
                        }
                    }
                });
        }
        picked
    }
}
struct Reference {
    name: String,
    source: String,
    rig: String,
    picker: Picker,
    count: usize,
}
impl Default for Reference {
    fn default() -> Self {
        Self {
            name: "Sennheiser HD 650".into(),
            source: "oratory1990".into(),
            rig: "GRAS 45BC-10".into(),
            picker: Picker::default(),
            count: 10,
        }
    }
}
#[derive(Default)]
struct Trace {
    row: Option<usize>,
    values: Vec<f64>,
}
impl Trace {
    fn select(&mut self, entries: &Catalog, name: &str, source: &str, rig: &str) {
        let row = entries
            .get(name)
            .and_then(|ms| ms.iter().find(|m| m.source == source && m.rig == rig))
            .map(|m| m.row);
        if self.row != row {
            self.row = row;
            self.values = row.and_then(crate::matching::load).unwrap_or_default()
        }
    }
}
fn catalog() -> Catalog {
    let mut map: Catalog =
        serde_json::from_str(include_str!("../assets/entries.json")).expect("AutoEq catalog");
    for (i, m) in map.values_mut().flatten().enumerate() {
        m.row = i;
    }
    map
}

pub struct Lab {
    pub imitate: bool,
    reference: Reference,
    source_curve: Trace,
    goal_curve: Trace,
    picker: Picker,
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
    library: Vec<Profile>,
    loaded: bool,
    index: Option<usize>,
    filter: String,
    filter_cached: Option<String>,
    local_matches: Vec<usize>,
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
            entries: catalog(),
            picker: Picker::default(),
            imitate: false,
            reference: Reference::default(),
            source_curve: Trace::default(),
            goal_curve: Trace::default(),
            targets: serde_json::from_str(include_str!("../assets/target_curves.json"))
                .expect("AutoEq curves"),
            local: false,
            library: vec![],
            loaded: false,
            index: None,
            filter: String::new(),
            filter_cached: None,
            local_matches: vec![],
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
    let columns = if ui.available_width() >= 340. { 4 } else { 2 };
    for j in 0..PARAMS.len().div_ceil(columns) {
        let n = (PARAMS.len() - j * columns).min(columns);
        ui.columns(n, |cols| {
            for (k, c) in cols.iter_mut().enumerate() {
                let i = j * columns + k;
                let (key, name, mut min, mut max, step) = PARAMS[i];
                if i == 12 {
                    max = v[13] - 100.
                }
                if i == 13 {
                    min = v[12] + 100.
                }
                c.vertical_centered(|u| {
                    u.label(RichText::new(name).size(13.).color(TEXT2))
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
    fn find_local_profiles(&mut self) -> bool {
        if self.filter_cached.as_ref() != Some(&self.filter) {
            self.local_matches = search_profiles(&self.library, &self.filter);
            self.filter_cached = Some(self.filter.clone());
            true
        } else {
            false
        }
    }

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
    #[cfg(feature = "review")]
    pub fn preview_pair(&mut self, name: &str, source: &str, rig: &str) {
        self.source_curve.select(&self.entries, name, source, rig);
        self.goal_curve.select(
            &self.entries,
            &self.reference.name,
            &self.reference.source,
            &self.reference.rig,
        );
    }
    pub fn reference_ids(&self) -> [String; 3] {
        [
            self.reference.name.clone(),
            self.reference.source.clone(),
            self.reference.rig.clone(),
        ]
    }
    pub fn pair(&self) -> Option<(Vec<f64>, Vec<f64>, usize)> {
        self.imitate.then(|| {
            (
                self.source_curve.values.clone(),
                self.goal_curve.values.clone(),
                self.reference.count,
            )
        })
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
    let names = if lab.imitate {
        ["我的耳机", "模拟目标", "均衡器", "模拟后", "设备"]
    } else {
        CURVE_NAMES
    };
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().button_padding = egui::vec2(6., 4.);
        ui.spacing_mut().item_spacing = egui::vec2(5., 4.);
        ui.label(RichText::new("频率响应").size(16.).strong().color(TEXT));
        ui.add_space(6.);
        for i in 0..5 {
            let active = lab.visible[i];
            let color = if active { palette[i] } else { MUTED };
            let button = egui::Button::new(RichText::new(names[i]).size(14.).color(color))
                .min_size(egui::vec2(42., 28.))
                .corner_radius(6)
                .selected(active)
                .stroke(egui::Stroke::NONE)
                .fill(if active { alpha(palette[i], 24) } else { CARD2 });
            let legend = ui
                .add_enabled(i != 4 || !original.is_empty(), button)
                .on_hover_text(if active {
                    "隐藏此曲线"
                } else {
                    "显示此曲线"
                })
                .on_disabled_hover_text("请先回读设备预设");
            if legend.clicked() {
                lab.visible[i] = !active;
            }
        }
    });
    let (frame, res) = ui.allocate_exact_size(
        egui::vec2(ui.available_width(), height),
        egui::Sense::hover(),
    );
    let p = ui.painter().clone();
    p.rect_filled(frame, 9, SIDEBAR);
    p.rect_stroke(
        frame,
        9,
        egui::Stroke::new(1., LINE),
        egui::StrokeKind::Inside,
    );
    let r = egui::Rect::from_min_max(
        frame.min + egui::vec2(54., 12.),
        frame.max - egui::vec2(22., 29.),
    );
    for db in (-24..=24).step_by(6) {
        let y = r.center().y - db as f32 / 24. * r.height() * 0.47;
        if db == 0 {
            p.hline(r.x_range(), y, egui::Stroke::new(1., alpha(MUTED, 145)));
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
            egui::FontId::proportional(12.5),
            if db == 0 { TEXT } else { MUTED },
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
        // Preserve grid density, skip intermediate tick labels before they collide.
        if r.width() < 330. && matches!(f as i32, 50 | 200 | 500 | 2000 | 5000 | 10000) {
            continue;
        }
        p.text(
            egui::pos2(x, r.bottom() + 12.),
            egui::Align2::CENTER_CENTER,
            if f >= 1000. {
                format!("{}k", f / 1000.)
            } else {
                format!("{f}")
            },
            egui::FontId::proportional(12.5),
            MUTED,
        );
    }
    let source = lab.result_curves.as_ref();
    let preview = lab.targets.get(target);
    let value_at = |f: f64| -> [Option<f64>; 5] {
        let raw = source
            .and_then(|v| auto_curves::at(&v.hz, &v.raw, f))
            .or_else(|| {
                if lab.imitate {
                    crate::matching::value(&lab.source_curve.values, f)
                } else if source.is_some() {
                    None
                } else {
                    lab.file_measurement
                        .as_ref()
                        .and_then(|v| auto_curves::at(&v.data.frequency, &v.data.raw, f))
                }
            });
        let goal = if let Some(v) = source {
            auto_curves::at(&v.hz, &v.target, f)
        } else if lab.imitate {
            crate::matching::value(&lab.goal_curve.values, f)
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
    let mut mse = [0_f64; 2];
    let mut samples = 0;
    let mut pts: [Vec<egui::Pos2>; 5] = Default::default();
    for step in 0..=256 {
        let t = step as f32 / 256.;
        let hz = 20. * 1000_f64.powf(t as f64);
        let values = value_at(hz);
        if let [Some(raw), Some(target), _, Some(after), _] = values {
            mse[0] += (raw - target).powi(2);
            mse[1] += (after - target).powi(2);
            samples += 1;
        }
        for (i, v) in values.into_iter().enumerate() {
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
    for i in [0, 2, 3, 4, 1] {
        let points = std::mem::take(&mut pts[i]);
        if i == 1 && source.is_some() && points.len() > 1 {
            p.with_clip_rect(r).extend(egui::Shape::dashed_line(
                &points,
                egui::Stroke::new(1.8, palette[i]),
                6.,
                5.,
            ));
            continue;
        }
        if points.len() > 1 {
            let thickness = if i == 3 { 2.4 } else { 1.8 };
            p.with_clip_rect(r).add(egui::Shape::line(
                points,
                egui::Stroke::new(thickness, palette[i]),
            ));
        }
    }

    if let Some(pos) = res.hover_pos().filter(|p| r.contains(*p)) {
        let hz = 20. * 1000_f64.powf(((pos.x - r.left()) / r.width()) as f64);
        p.vline(pos.x, r.y_range(), egui::Stroke::new(1., alpha(TEXT2, 160)));
        let values = value_at(hz);
        for (i, db) in values.iter().enumerate() {
            if let Some(db) = db.filter(|v| v.is_finite() && lab.visible[i]) {
                let pt = egui::pos2(pos.x, r.center().y - db as f32 / 24. * r.height() * 0.47);
                if r.contains(pt) {
                    p.circle_filled(pt, 4.6, BG);
                    p.circle_filled(pt, 3.2, palette[i]);
                }
            }
        }
        let rows = hover_lines(hz, values, lab.visible);
        let narration = rows
            .iter()
            .map(|(_, s)| s.as_str())
            .collect::<Vec<_>>()
            .join("\n");
        res.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Label, true, &narration));
        // Paint immediately instead of relying on native tooltip timing. This is visual
        // only: it does not create an overlapping clickable widget or hide the chart hover.
        let font = egui::FontId::proportional(13.5);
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

    if samples > 0 && lab.imitate {
        let [before, after] = mse.map(|e| (e / samples as f64).sqrt());
        ui.horizontal_wrapped(|ui| {
            ui.label(label("频响均方根误差"))
                .on_hover_text("20 Hz 至 20 kHz，对数频率等距采样。数值越小，曲线越接近目标。");
            ui.label(
                RichText::new(format!("{before:.2} dB"))
                    .size(15.)
                    .color(TEXT2),
            );
            ui.label(label("→"));
            ui.label(
                RichText::new(format!("{after:.2} dB"))
                    .size(17.)
                    .strong()
                    .color(if after <= before { GREEN } else { AMBER }),
            );
            ui.label(label("虚线为目标"));
        });
    } else if source.is_none() && !lab.imitate {
        ui.label(label("当前为参考曲线。计算后可对比原始频响和均衡效果。"));
    } else if original.is_empty() {
        ui.label(label("移动鼠标查看频响值，串口回读后可叠加设备曲线。"));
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
        self.filter_cached = None;
        self.local_matches.clear();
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
                "勾选后，操作前会询问。仅控制应用内确认，不影响 Windows 安全提示。",
            ));
            ui.add_space(8.);
            let labels = [
                "工作模式切换",
                "切换均衡器",
                "重读覆盖草稿",
                "保存 EQ 参数",
                "重置预设",
                "SC 设备设置",
            ];
            let columns = if ui.available_width() >= 510. {
                3
            } else if ui.available_width() >= 330. {
                2
            } else {
                1
            };
            for (row, items) in labels.chunks(columns).enumerate() {
                ui.columns(columns, |cells| {
                    for (i, (cell, n)) in cells.iter_mut().zip(items).enumerate() {
                        cell.checkbox(&mut p.ask[row * columns + i], *n);
                    }
                });
            }
            ui.add_space(4.);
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
        let old_mode = (
            lab.imitate,
            lab.reference.name.clone(),
            lab.reference.source.clone(),
            lab.reference.rig.clone(),
            lab.reference.count,
        );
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
        if self.ae_busy {
            ui.label(label("正在计算，完成后可搜索或选择新型号。"));
        }
        ui.add_enabled_ui(!self.ae_busy, |ui| {
            catalog_modes(ui, lab);
            ui.add_space(3.);
            if lab.local {
                if !lab.loaded {
                    lab.load(&self.remote.prefs.folder)
                }

                ui.vertical(|ui| {
                    ui.set_width(ui.available_width().min(460.));
                    search_field(ui, &mut lab.filter, "搜索耳机型号、来源或品牌");
                });
                if lab.library.is_empty() {
                    ui.label("未找到兼容 TSV 文件，请在设置中指定本地 EQ 目录。");
                    return;
                }
                let reset_local_scroll = lab.find_local_profiles();
                let ids = &lab.local_matches;
                chip(ui, &format!("{} / {} 条本地 PEQ", ids.len(),lab.library.len()), BLUE);
                if ids.is_empty() {
                    ui.colored_label(AMBER,"暂无匹配。请尝试简写型号、品牌或来源。");
                }
                if !lab.index.is_some_and(|i| ids.contains(&i)) {
                    lab.index = ids.first().copied()
                }
                ui.add_space(8.);
                let mut local_scroll=egui::ScrollArea::vertical()
                    .id_salt("local-preset-list")
                    .max_height(265.);
                if reset_local_scroll {local_scroll=local_scroll.vertical_scroll_offset(0.);}
                local_scroll.show_rows(ui, 48., ids.len(), |ui, range| {
                        for i in range {
                            let id = ids[i];
                            let p = &lab.library[id];
                            ui.horizontal(|ui| {
                                spark(
                                    ui,
                                    &samples(&p.bands),
                                    (ui.available_width() * 0.25).clamp(70., 145.),
                                    40.,
                                    if lab.index == Some(id) { RED2 } else { BLUE },
                                );
                                if ui
                                    .add_sized([ui.available_width(), 48.],
                                        egui::Button::selectable(lab.index == Some(id),
                                            format!("{}\n{}", p.name, p.info)).truncate())
                                    .on_hover_text(format!("{}\n{}", p.name, p.info))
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
            let stacked = total < 704.;
            let layout = if stacked {
                egui::Layout::top_down(egui::Align::Min)
            } else {
                egui::Layout::left_to_right(egui::Align::Min)
            };
            let left = if stacked { total } else { (total * 0.32).clamp(282., 386.) };
            let right = if stacked { total } else { total - left - 14. };
            ui.with_layout(layout, |ui| {
                ui.spacing_mut().item_spacing = egui::vec2(14., 12.);
                ui.allocate_ui_with_layout(
                    egui::vec2(left, 0.),
                    egui::Layout::top_down(egui::Align::Min),
                    |ui| lab_panel().show(ui, |ui| {
                        let w = left - 28.;
                        ui.set_width(w);
                        ui.spacing_mut().item_spacing = egui::vec2(7., 6.);
                        ui.spacing_mut().button_padding = egui::vec2(8., 5.);
                        ui.spacing_mut().interact_size.y = 31.;
                        ui.horizontal_wrapped(|ui|{
                            curve_heading(ui, if lab.imitate { "我的耳机" } else { "耳机测量" }, BLUE);
                            if !lab.imitate&&ui.small_button("导入测量文件…").clicked(){lab.import_file(true);}
                        });
                        let file=if lab.imitate{None}else{lab.file_measurement.as_ref().map(|f|f.name.as_str())};
                        let picked=ui.push_id("from",|ui| lab.picker.show(ui,&lab.entries,&mut self.ae_name,&mut self.ae_source,&mut self.ae_rig,file)).inner;
                        if picked&&!lab.imitate&&lab.file_measurement.take().is_some(){lab.file_revision+=1;}
                        ui.add_space(3.);
                        ui.separator();
                        if lab.imitate{
                            let to=&mut lab.reference;
                            ui.horizontal_wrapped(|ui|{
                                curve_heading(ui, "模拟另一款耳机", GREEN);
                                if ui.button("互换").on_hover_text("交换两款耳机的型号、来源与测量夹具").clicked(){
                                    std::mem::swap(&mut self.ae_name,&mut to.name);
                                    std::mem::swap(&mut self.ae_source,&mut to.source);
                                    std::mem::swap(&mut self.ae_rig,&mut to.rig);
                                    lab.picker.query.clear();to.picker.query.clear();
                                }
                            });
                            ui.push_id("to",|ui|to.picker.show(ui,&lab.entries,&mut to.name,&mut to.source,&mut to.rig,None));
                            lab.source_curve.select(&lab.entries,&self.ae_name,&self.ae_source,&self.ae_rig);
                            lab.goal_curve.select(&lab.entries,&to.name,&to.source,&to.rig);
                            let valid=self.ae_name!=to.name&&!self.ae_name.is_empty()&&!to.name.is_empty();
                            let online=lab.source_curve.values.is_empty()||lab.goal_curve.values.is_empty();
                            ui.add_space(3.);
                            ui.separator();
                            ui.horizontal_wrapped(|ui|{
                                ui.label(RichText::new("PEQ 段数").size(14.).color(TEXT2));
                                ui.add(egui::DragValue::new(&mut to.count).range(1..=31));
                                if ui.add_enabled(valid,primary_button(if online{"联网获取并模拟"}else{"生成模拟 EQ"})).clicked(){*start=true;}
                            });
                            if !valid {ui.colored_label(AMBER,if self.ae_name==to.name{"请选择两款不同的耳机"}else{"测量缺失，无法模拟"});}
                            else if self.ae_rig.trim()!=to.rig.trim() {ui.colored_label(AMBER,"测量夹具不同，建议优先选择相同夹具。");}
                            ui.label(label(if online{"将向 AutoEq 查询缺失的型号、来源与夹具"}else{"离线计算 · 1 kHz 对齐 · 仅拟合频响"}));
                            return;
                        }
                        ui.horizontal_wrapped(|ui|{curve_heading(ui, "目标曲线", GREEN); if ui.small_button("导入目标文件…").on_hover_text("打开本地 CSV 或 TXT；仅发送数值，不发送文件名和路径").clicked(){lab.import_file(false);} });
                        egui::ComboBox::from_id_salt("target-curve")
                            .width(w)
                            .truncate()
                            .selected_text(lab.file_target.as_ref().map_or(self.ae_target.as_str(),|v|&v.name))
                            .show_ui(ui, |ui| {
                                for (name, v) in &lab.targets {
                                    ui.horizontal(|ui| {
                                        let r = spark(ui, v, 74., 28., GREEN);
                                        if ui
                                            .add(egui::Button::selectable(*name == self.ae_target, name).truncate())
                                            .on_hover_text(name)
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
                        ui.collapsing("精细调节 · 增益、平滑与过渡频率",|ui|controls(ui,&mut lab.tuning));
                    }),
                );
                ui.allocate_ui_with_layout(
                    egui::vec2(right, 0.),
                    egui::Layout::top_down(egui::Align::Min),
                    |ui| lab_panel().show(ui, |ui| {
                        ui.set_width(right - 28.);
                        ui.spacing_mut().item_spacing = egui::vec2(8., 8.);
                        plot(
                            ui,
                            lab,
                            &self.ae_target,
                            if self.online && self.k17 && self.peq_switch { &self.original } else { &[] },
                            (ui.clip_rect().height() * 0.47).clamp(268., 428.),
                        );
                    }),
                );
            });
        });
        if old_mode
            != (
                lab.imitate,
                lab.reference.name.clone(),
                lab.reference.source.clone(),
                lab.reference.rig.clone(),
                lab.reference.count,
            )
            || old_files != lab.file_revision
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
            lab.due = (!lab.local
                && !lab.imitate
                && !old_mode.0
                && lab.file_measurement.is_none()
                && lab.file_target.is_none())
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
            if self.k17 {
                self.history.import(&self.bands, self.bands_dirty, &b);
            }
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
    // Headless egui event integration. It uses a fake in-memory pref to force MOCK;
    // this test cannot open a serial/HID/LAN device or send a real AutoEq request.
    struct MockPrefs;
    impl eframe::Storage for MockPrefs {
        fn get_string(&self, key: &str) -> Option<String> {
            match key {
                "studio21" => Some(
                    serde_json::json!(["AutoEq", "Mock", "", 57600, 256, [], [], 1.0, "QA"])
                        .to_string(),
                ),
                "k17_ip" => Some("127.0.0.1".into()),
                _ => None,
            }
        }
        fn set_string(&mut self, _: &str, _: String) {}
        fn remove_string(&mut self, _: &str) {}
        fn flush(&mut self) {}
    }
    fn frame(
        ctx: &egui::Context,
        app: &mut StudioApp,
        events: Vec<egui::Event>,
    ) -> (egui::FullOutput, bool) {
        let mut start = false;
        let output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(1280., 960.),
                )),
                events,
                ..Default::default()
            },
            |ui| app.catalog_ui(ui, &mut start),
        );
        (output, start)
    }
    fn click(
        ctx: &egui::Context,
        app: &mut StudioApp,
        pos: egui::Pos2,
    ) -> (egui::FullOutput, bool) {
        let event = |pressed| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        let _ = frame(ctx, app, vec![egui::Event::PointerMoved(pos), event(true)]);
        frame(ctx, app, vec![event(false)])
    }
    #[test]
    fn headphone_controls_fit_stacked_and_side_by_side_layouts() {
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        let mut cc = eframe::CreationContext::_new_kittest(ctx.clone());
        cc.storage = Some(&MockPrefs);
        let mut app = StudioApp::new(&cc);
        app.lab.imitate = true;
        for width in [390., 703., 704., 960., 1280.] {
            let mut start = false;
            let result = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(width, 1300.),
                    )),
                    ..Default::default()
                },
                |ui| app.catalog_ui(ui, &mut start),
            );
            let tree = result.platform_output.accesskit_update.unwrap();
            for label in [
                "耳机模拟",
                "目标模板",
                "本地预设",
                "互换",
                "生成模拟 EQ",
                "模拟目标",
            ] {
                let bounds = tree
                    .nodes
                    .iter()
                    .find(|(_, n)| n.label() == Some(label))
                    .and_then(|(_, n)| n.bounds())
                    .unwrap_or_else(|| panic!("missing {label} at {width}"));
                assert!(
                    bounds.x0 >= 0. && bounds.x1 <= width as f64 + 1.,
                    "{label} at {width}: {bounds:?}"
                );
            }
            assert!(!start && app.lab.due.is_none() && app.pending.is_none());
        }
    }

    #[test]
    fn visible_headphone_search_accepts_keyboard_and_selects_exact_public_model() {
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        let mut cc = eframe::CreationContext::_new_kittest(ctx.clone());
        let storage = MockPrefs;
        cc.storage = Some(&storage);
        let mut app = StudioApp::new(&cc);
        assert!(!app.k17);
        let mut out = frame(&ctx, &mut app, vec![]).0;
        let search = out
            .platform_output
            .accesskit_update
            .take()
            .unwrap()
            .nodes
            .into_iter()
            .find(|(_, n)| format!("{:?}", n.role()) == "TextInput")
            .expect("standalone search field initially visible");
        let r = search.1.bounds().unwrap();
        let pos = egui::pos2(((r.x0 + r.x1) * 0.5) as f32, ((r.y0 + r.y1) * 0.5) as f32);
        let _ = click(&ctx, &mut app, pos);
        let before = app.ae_name.clone();
        let (mut out, started) = frame(&ctx, &mut app, vec![egui::Event::Text("WH1000XM5".into())]);
        assert_eq!(app.lab.picker.query, "WH1000XM5");
        assert_eq!(app.ae_name, before);
        assert!(!started && !app.ae_busy && app.lab.due.is_none());
        let row = out
            .platform_output
            .accesskit_update
            .take()
            .unwrap()
            .nodes
            .into_iter()
            .find(|(_, n)| n.label() == Some("Sony WH-1000XM5"))
            .expect("exact catalog result rendered");
        let r = row.1.bounds().unwrap();
        let pos = egui::pos2(((r.x0 + r.x1) * 0.5) as f32, ((r.y0 + r.y1) * 0.5) as f32);
        let _ = click(&ctx, &mut app, pos);
        assert_eq!(app.ae_name, "Sony WH-1000XM5");
        assert!(app.lab.picker.query.is_empty());
        assert!(app.lab.entries[&app.ae_name]
            .iter()
            .any(|m| m.source == app.ae_source && m.rig == app.ae_rig));
        assert!(app.lab.due.is_some() && !app.ae_busy); // selection schedules, typing never did
        app.ae_busy = true;
        let mut out = frame(&ctx, &mut app, vec![]).0;
        assert!(out
            .platform_output
            .accesskit_update
            .take()
            .unwrap()
            .nodes
            .iter()
            .any(|(_, n)| n
                .value()
                .is_some_and(|s| s.contains("完成后可搜索或选择新型号"))));
        println!("headless native egui text input selected Sony WH-1000XM5 via exact result; no real request/device");
    }

    #[test]
    fn normalized_local_search_retains_separate_profiles_and_resets_cache() {
        let example = |name: &str, info: &str| Profile {
            name: name.into(),
            info: info.into(),
            bands: vec![],
            preamp: None,
        };
        let mut lab = Lab::default();
        lab.library = vec![
            example("Sennheiser HD 600", "oratory1990 · GRAS 45BC-10"),
            example("Sennheiser HD-600 (worn earpads)", "Other rig"),
            example("Sony WH-1000XM5", "Example Source"),
        ];
        lab.filter = "森海塞尔 HD600".into();
        assert!(lab.find_local_profiles());
        assert_eq!(lab.local_matches, vec![0, 1]);
        assert!(!lab.find_local_profiles());
        lab.filter = "HD600 oratory1990".into();
        assert!(lab.find_local_profiles());
        assert_eq!(lab.local_matches, vec![0]);
        lab.filter = "wh1000xm5".into();
        assert!(lab.find_local_profiles());
        assert_eq!(lab.local_matches, vec![2]);
        lab.filter = "---".into();
        assert!(lab.find_local_profiles());
        assert!(lab.local_matches.is_empty());
        lab.filter.clear();
        assert!(lab.find_local_profiles());
        assert_eq!(lab.local_matches, vec![0, 1, 2]);
    }

    #[test]
    fn headphones_normalized_model_search_preserves_exact_catalog_variants() {
        let l = Lab::default();
        let exact = search_headphones(&l.entries, "WH1000XM5");
        assert!(exact.iter().any(|r| r.name == "Sony WH-1000XM5"));
        for q in [
            "HD600",
            "HD 600",
            "HD-600",
            "Ｓｅｎｎｈｅｉｓｅｒ ＨＤ６００",
            "森海塞尔 HD600",
        ] {
            let rows = search_headphones(&l.entries, q);
            assert!(
                rows.iter().any(|r| r.name == "Sennheiser HD 600"),
                "query {q}"
            );
            assert!(
                rows.iter().any(|r| r.name == "Sennheiser HD 600 (2020)"),
                "query {q}"
            );
            assert!(
                rows.iter()
                    .any(|r| r.name == "Sennheiser HD 600 (2020, worn earpads)"),
                "query {q}"
            );
            assert!(rows.iter().all(|r| l.entries.contains_key(&r.name)));
        }
        assert!(search_headphones(&l.entries, "HD6XX")
            .iter()
            .any(|r| r.name == "Sennheiser HD 6XX"));
        assert_eq!(search_headphones(&l.entries, "").len(), 6033);
        assert!(search_headphones(&l.entries, "---").is_empty());
        assert!(search_headphones(&l.entries, "zzzz-no-headphone-29036").is_empty());
        assert_eq!(headphone_key("飞傲・ＦＴ－１"), "fiioft1");
        assert_eq!(headphone_key("耳机・测量"), "耳机测量");
    }
    #[test]
    fn headphones_source_search_keeps_original_measurements() {
        let l = Lab::default();
        let rows = search_headphones(&l.entries, "hd600 oratory1990 GRAS");
        let r = rows
            .iter()
            .find(|r| r.name == "Sennheiser HD 600")
            .expect("original model");
        let ms = &l.entries[&r.name];
        let selected = pick_measurement(ms, "", "", r.measurement, false).expect("actual source");
        assert_eq!(&selected.source, "oratory1990");
        assert!(selected.rig.contains("GRAS"));
        let previous = pick_measurement(ms, &selected.source, &selected.rig, None, true).unwrap();
        assert_eq!(
            (&previous.source, &previous.rig),
            (&selected.source, &selected.rig)
        );
        let results = search_headphones(&l.entries, "GRAS 45BC-10");
        assert!(results.iter().any(|r| r
            .measurement
            .is_some_and(|i| l.entries[&r.name][i].rig == "GRAS 45BC-10")));
    }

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
        assert_eq!(search_profiles(&lab.library, "").len(), lab.library.len());
        let (id, sample) = lab
            .library
            .iter()
            .enumerate()
            .find(|(_, p)| !headphone_key(&p.name).is_empty())
            .unwrap();
        let matches = search_profiles(&lab.library, &headphone_key(&sample.name));
        assert!(
            matches.contains(&id),
            "local search must retain original record"
        );
        println!(
            "actual local normalized lookup retained original indexed record ({} matches)",
            matches.len()
        );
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

    #[test]
    fn search_and_hover_properties() {
        let l = Lab::default();
        for name in l.entries.keys() {
            let key = headphone_key(name);
            assert_eq!(key, headphone_key(&format!("  {name}—— ")));
        }
        for mask in 0..32 {
            let enabled = std::array::from_fn(|i| mask & (1 << i) != 0);
            let lines = hover_lines(400., [None; 5], enabled);
            assert_eq!(lines.len(), enabled.iter().filter(|v| **v).count() + 1);
            assert!(lines.iter().skip(1).all(|v| v.1.contains("无数据")));
        }
    }
    #[test]
    fn all_settings_masks_roundtrip() {
        for mask in 0..64 {
            let mut p = Prefs::default();
            p.ask = std::array::from_fn(|i| mask & (1 << i) != 0);
            let q: Prefs = serde_json::from_slice(&serde_json::to_vec(&p).unwrap()).unwrap();
            assert_eq!(q.ask, p.ask);
        }
    }

    #[test]
    fn catalog_identity_and_pair_error() {
        let mut lab = Lab::default();
        let mut row = 0;
        for ms in lab.entries.values() {
            for m in ms {
                assert_eq!(m.row, row);
                row += 1;
            }
        }
        assert_eq!(row, crate::matching::count());
        for (a, b) in [
            ("Sennheiser HD 600", "Sennheiser HD 650"),
            ("Sennheiser HD 650", "Sennheiser HD 600"),
            ("Sony WH-1000XM4", "Sony WH-1000XM5"),
        ] {
            let mut traces = vec![];
            for name in [a, b] {
                let m = &lab.entries[name][0];
                lab.source_curve
                    .select(&lab.entries, name, &m.source, &m.rig);
                traces.push(lab.source_curve.values.clone());
            }
            let start = std::time::Instant::now();
            let resp = crate::matching::fit(traces[0].clone(), traces[1].clone(), 10).unwrap();
            let elapsed = start.elapsed();
            let v = ResponseCurves::from_json(&resp.fr).unwrap();
            let error = |after: bool| {
                (v.raw
                    .iter()
                    .enumerate()
                    .map(|(i, x)| (x - v.target[i] + if after { v.peq[i] } else { 0. }).powi(2))
                    .sum::<f64>()
                    / v.hz.len() as f64)
                    .sqrt()
            };
            println!(
                "{a} -> {b} RMS {:.3} -> {:.3} dB in {elapsed:?}",
                error(false),
                error(true)
            );
            assert!(error(true) < error(false));
        }
    }

    #[test]
    fn offline_pair_swap_generate_and_import_without_device() {
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        let mut cc = eframe::CreationContext::_new_kittest(ctx.clone());
        let storage = MockPrefs;
        cc.storage = Some(&storage);
        let mut app = StudioApp::new(&cc);
        assert!(!app.k17);

        fn press(ctx: &egui::Context, app: &mut StudioApp, label: &str) -> bool {
            let _ = frame(ctx, app, vec![]);
            let tree = frame(ctx, app, vec![])
                .0
                .platform_output
                .accesskit_update
                .unwrap();
            let r = tree
                .nodes
                .iter()
                .find(|(_, n)| n.label() == Some(label))
                .unwrap_or_else(|| panic!("missing {label}"))
                .1
                .bounds()
                .unwrap();
            click(
                ctx,
                app,
                egui::pos2(((r.x0 + r.x1) / 2.) as f32, ((r.y0 + r.y1) / 2.) as f32),
            )
            .1
        }
        assert!(!press(&ctx, &mut app, "耳机模拟"));
        assert!(app.lab.imitate && app.lab.due.is_none());
        let a = app.ae_name.clone();
        let b = app.lab.reference.name.clone();
        assert_ne!(a, b);
        let original = app.bands.clone();
        for n in [1, 10, 31] {
            app.lab.reference.count = n;
            assert!(!press(&ctx, &mut app, "互换"));
            assert_eq!(app.ae_name, b);
            assert_eq!(app.lab.reference.name, a);
            assert!(app.ae_result.is_none() && app.lab.due.is_none());
            assert!(press(&ctx, &mut app, "生成模拟 EQ"));
            assert!(app.lab.imitate);
            app.start_autoeq(&ctx);
            for _ in 0..200 {
                app.poll_autoeq();
                if !app.ae_busy {
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
            assert!(app.ae_result.is_some(), "{:?}", app.ae_error);
            assert_eq!(app.lab.draft.len(), n);
            assert_eq!(app.bands, original);
            assert!(app.pending.is_none());
            if n == 31 {
                app.k17 = true;
                app.apply_autoeq();
                assert!(app.bands_dirty && app.pending.is_none());
                assert_eq!(app.bands, app.lab.draft);
            } else {
                assert!(!press(&ctx, &mut app, "互换"));
                assert_eq!(app.ae_name, a);
                assert!(app.ae_result.is_none() && app.lab.draft.is_empty());
            }
        }
    }
}

pub fn resolve_measurement(
    values: Vec<f64>,
    [name, source, rig]: [String; 3],
) -> Result<Vec<f64>, String> {
    if !values.is_empty() {
        return Ok(values);
    }
    let data = fiio_control_rs::autoeq::measurement(&name, &source, &rig)
        .map_err(|e| format!("{name}: {e}"))?;
    let f = &data.frequency;
    let last = f[f.len() - 1];
    if f[0] > 21. || last < 19500. || data.raw.iter().any(|v| v.abs() > 1000.) {
        return Err(format!("{name} 测量范围异常"));
    }
    let mut curve = (0..crate::matching::N)
        .map(|i| auto_curves::at(f, &data.raw, crate::matching::hz(i).clamp(f[0], last)))
        .collect::<Option<Vec<_>>>()
        .ok_or("无效频响")?;
    let center = crate::matching::value(&curve, 1000.).ok_or("无法对齐曲线")?;
    for x in &mut curve {
        *x -= center;
    }
    Ok(curve)
}
#[test]
#[ignore = "uses AutoEq HTTPS"]
fn live_missing_pair() {
    let get =
        |n: &str| resolve_measurement(vec![], [n.into(), "crinacle".into(), "711".into()]).unwrap();
    assert!(crate::matching::fit(get("1Custom SA02"), get("1Custom SA03"), 10).is_ok());
}

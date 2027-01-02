//! Frequency-response curve rendering + interactive band dragging.
//!
//! Biquad coefficients follow the same formulas used by the FiiO web bundle
//! (RBJ cookbook), evaluated at fs = 48000 Hz for display only.

use crate::theme::*;
use eframe::egui::{self, Align2, Color32, CornerRadius, FontId, Pos2, Rect, Sense, Shape, Stroke};
use fiio_control_rs::protocol::{FilterType, PeqBand};

const FS: f64 = 48_000.0;
const F_MIN: f64 = 20.0;
const F_MAX: f64 = 20_000.0;
const DB_MAX: f64 = 15.0;
const DB_MIN: f64 = -24.0;

struct Biquad {
    b0: f64,
    b1: f64,
    b2: f64,
    a0: f64,
    a1: f64,
    a2: f64,
}

fn biquad(band: &PeqBand) -> Biquad {
    // K17 accepts 19.7 .. 20600 Hz. A graph-axis limit is not a filter limit.
    let f = band.frequency.clamp(1., FS * 0.5 - 1.);
    let q = band.q_value.max(0.05);
    let w0 = 2.0 * std::f64::consts::PI * f / FS;
    let c = w0.cos();
    let s = w0.sin();
    let alpha = s / (2.0 * q);
    let a = 10f64.powf(band.gain / 40.0);
    let mut bq = Biquad {
        b0: 1.0,
        b1: 0.0,
        b2: 0.0,
        a0: 1.0,
        a1: 0.0,
        a2: 0.0,
    };
    match band.filter_type {
        FilterType::Peak => {
            bq.b0 = 1.0 + alpha * a;
            bq.b1 = -2.0 * c;
            bq.b2 = 1.0 - alpha * a;
            bq.a0 = 1.0 + alpha / a;
            bq.a1 = -2.0 * c;
            bq.a2 = 1.0 - alpha / a;
        }
        FilterType::LowShelf => {
            let sa = a.sqrt();
            bq.b0 = a * (a + 1.0 - (a - 1.0) * c + 2.0 * sa * alpha);
            bq.b1 = 2.0 * a * (a - 1.0 - (a + 1.0) * c);
            bq.b2 = a * (a + 1.0 - (a - 1.0) * c - 2.0 * sa * alpha);
            bq.a0 = a + 1.0 + (a - 1.0) * c + 2.0 * sa * alpha;
            bq.a1 = -2.0 * (a - 1.0 + (a + 1.0) * c);
            bq.a2 = a + 1.0 + (a - 1.0) * c - 2.0 * sa * alpha;
        }
        FilterType::HighShelf => {
            let sa = a.sqrt();
            bq.b0 = a * (a + 1.0 + (a - 1.0) * c + 2.0 * sa * alpha);
            bq.b1 = -2.0 * a * (a - 1.0 + (a + 1.0) * c);
            bq.b2 = a * (a + 1.0 + (a - 1.0) * c - 2.0 * sa * alpha);
            bq.a0 = a + 1.0 - (a - 1.0) * c + 2.0 * sa * alpha;
            bq.a1 = 2.0 * (a - 1.0 - (a + 1.0) * c);
            bq.a2 = a + 1.0 - (a - 1.0) * c - 2.0 * sa * alpha;
        }
        FilterType::BandPass => {
            bq.b0 = alpha;
            bq.b1 = 0.0;
            bq.b2 = -alpha;
            bq.a0 = 1.0 + alpha;
            bq.a1 = -2.0 * c;
            bq.a2 = 1.0 - alpha;
        }
        FilterType::LowPass => {
            bq.b0 = (1.0 - c) / 2.0;
            bq.b1 = 1.0 - c;
            bq.b2 = (1.0 - c) / 2.0;
            bq.a0 = 1.0 + alpha;
            bq.a1 = -2.0 * c;
            bq.a2 = 1.0 - alpha;
        }
        FilterType::HighPass => {
            bq.b0 = (1.0 + c) / 2.0;
            bq.b1 = -(1.0 + c);
            bq.b2 = (1.0 + c) / 2.0;
            bq.a0 = 1.0 + alpha;
            bq.a1 = -2.0 * c;
            bq.a2 = 1.0 - alpha;
        }
        FilterType::AllPass => {
            bq.b0 = 1.0 - alpha;
            bq.b1 = -2.0 * c;
            bq.b2 = 1.0 + alpha;
            bq.a0 = 1.0 + alpha;
            bq.a1 = -2.0 * c;
            bq.a2 = 1.0 - alpha;
        }
    }
    bq
}

fn magnitude_db(bq: &Biquad, f: f64) -> f64 {
    let w = 2.0 * std::f64::consts::PI * f / FS;
    let c1 = w.cos();
    let s1 = w.sin();
    let c2 = (2.0 * w).cos();
    let s2 = (2.0 * w).sin();
    let nr = bq.b0 + bq.b1 * c1 + bq.b2 * c2;
    let ni = -(bq.b1 * s1 + bq.b2 * s2);
    let dr = bq.a0 + bq.a1 * c1 + bq.a2 * c2;
    let di = -(bq.a1 * s1 + bq.a2 * s2);
    let num = (nr * nr + ni * ni).sqrt();
    let den = (dr * dr + di * di).sqrt().max(1e-12);
    20.0 * (num / den).max(1e-12).log10()
}

pub fn response_db(bands: &[PeqBand], offset_db: f64, f: f64) -> f64 {
    let mut db = offset_db;
    for b in bands {
        db += magnitude_db(&biquad(b), f);
    }
    db
}

fn freq_to_x(f: f64, plot: Rect) -> f32 {
    let t =
        ((f.clamp(F_MIN, F_MAX).log10() - F_MIN.log10()) / (F_MAX.log10() - F_MIN.log10())) as f32;
    plot.left() + t * plot.width()
}

fn x_to_freq(x: f32, plot: Rect) -> f64 {
    let t = ((x - plot.left()) / plot.width().max(1.0)).clamp(0.0, 1.0) as f64;
    10f64.powf(F_MIN.log10() + t * (F_MAX.log10() - F_MIN.log10()))
}

fn db_to_y(db: f64, plot: Rect) -> f32 {
    let t = ((DB_MAX - db) / (DB_MAX - DB_MIN)) as f32;
    plot.top() + t.clamp(0.0, 1.0) * plot.height()
}

fn y_to_db(y: f32, plot: Rect) -> f64 {
    let t = ((y - plot.top()) / plot.height().max(1.0)).clamp(0.0, 1.0) as f64;
    DB_MAX - t * (DB_MAX - DB_MIN)
}

/// Draw the EQ curve. Returns true when a band was modified by dragging.
pub fn draw(
    ui: &mut egui::Ui,
    bands: &mut Vec<PeqBand>,
    selected: &mut Option<usize>,
    drag_band: &mut Option<usize>,
    offset_db: f64,
    height: f32,
) -> bool {
    draw_plot(
        ui, bands, selected, drag_band, offset_db, height, false, None,
    )
    .edited
}

#[derive(Default)]
pub struct PlotAction {
    pub edited: bool,
    /// Captured hit, even if this same band was selected before the click.
    pub activated: Option<usize>,
}

type Grid = std::sync::Arc<[(f64, f64)]>;
#[derive(Default, Clone)]
struct CurveCache {
    bands: Vec<PeqBand>,
    offset: f64,
    custom: bool,
    grid: Grid,
}
impl CurveCache {
    fn get(&mut self, bands: &[PeqBand], offset: f64, custom: bool) -> Grid {
        if self.grid.is_empty()
            || self.custom != custom
            || self.offset != offset
            || self.bands != bands
        {
            self.grid = sample_grid(bands, offset, custom);
            self.bands.clear();
            self.bands.extend_from_slice(bands);
            self.offset = offset;
            self.custom = custom;
        }
        self.grid.clone()
    }
}
#[derive(Debug, Clone, Copy)]
pub struct PeakAnalysis {
    pub peak_hz: f64,
    pub peak_db: f64,
    pub preamp_db: f64,
}

/// Estimate the draft's largest steady-state gain, before device quantization.
/// Does not predict transient peaks or change the playback chain.
pub fn peak_analysis(bands: &[PeqBand]) -> Option<PeakAnalysis> {
    if !(1..=31).contains(&bands.len())
        || bands.iter().any(|b| {
            !(19.7..=20600.).contains(&b.frequency)
                || !(-24.0..=12.).contains(&b.gain)
                || !(0.4..=128.).contains(&b.q_value)
                || !matches!(
                    b.filter_type,
                    FilterType::Peak | FilterType::LowShelf | FilterType::HighShelf
                )
        })
    {
        return None;
    }
    let filters: Vec<_> = bands.iter().filter(|b| b.gain != 0.).map(biquad).collect();
    if filters.is_empty() {
        return Some(PeakAnalysis {
            peak_hz: 0.,
            peak_db: 0.,
            preamp_db: 0.,
        });
    }
    let db = |hz| filters.iter().map(|b| magnitude_db(b, hz)).sum::<f64>();
    // A uniform plot grid can miss Q=128 peaks, particularly near Nyquist.
    // Include each peak's center and both shelf transitions (zeros and poles).
    let mut frequencies = vec![0., FS / 2.];
    frequencies.extend((0..640).map(|i| 10. * 2400_f64.powf(i as f64 / 640.)));
    for b in &filters {
        for (c0, c1, c2) in [(b.a0, b.a1, b.a2), (b.b0, b.b1, b.b2)] {
            let scale = FS / std::f64::consts::TAU;
            let center = (-c1 / (c0 + c2)).clamp(-1., 1.).acos() * scale;
            // Probe both flanks. Several nearby high-Q cuts can hide an
            // off-center maximum within a single interval of the log grid.
            let width = (c0 - c2) / (c0 + c2) * scale;
            for step in [-2., -0.5, 0., 0.5, 2.] {
                frequencies.push((center + step * width).clamp(0., FS / 2.));
            }
        }
    }
    frequencies.sort_unstable_by(f64::total_cmp);
    frequencies.dedup();
    let mut best = (0., db(0.));
    let mut left = best;
    let mut mid = best;
    for &hz in &frequencies[1..] {
        let right = (hz, db(hz));
        if right.1 > best.1 {
            best = right;
        }
        // Overlapping filters can move the maximum away from either center.
        if mid.1 >= left.1 && mid.1 >= right.1 && mid.1 - left.1.min(right.1) > 1e-8 {
            let (mut lo, mut hi) = (left.0, right.0);
            for _ in 0..26 {
                let step = (hi - lo) / 3.;
                if db(lo + step) < db(hi - step) {
                    lo += step;
                } else {
                    hi -= step;
                }
            }
            let f = (lo + hi) / 2.;
            let refined = db(f);
            if refined > best.1 {
                best = (f, refined);
            }
        }
        left = mid;
        mid = right;
    }
    // Avoid a whole extra 0.1 dB step due only to numerical noise.
    let peak_db = (best.1 * 1e6).round() / 1e6;
    Some(PeakAnalysis {
        peak_hz: best.0,
        peak_db,
        preamp_db: if peak_db > 0. {
            -(peak_db * 10.).ceil() / 10.
        } else {
            0.
        },
    })
}

/// Recompute on edits only. Selection and plot size do not affect headroom.
pub fn analyze(ui: &egui::Ui, bands: &[PeqBand]) -> Option<PeakAnalysis> {
    #[derive(Default, Clone)]
    struct AnalysisCache {
        bands: Vec<PeqBand>,
        result: Option<PeakAnalysis>,
    }
    ui.ctx().data_mut(|d| {
        let cache = d.get_temp_mut_or_default::<AnalysisCache>(ui.id().with("eq-peak"));
        if cache.bands != bands {
            cache.result = peak_analysis(bands);
            cache.bands.clear();
            cache.bands.extend_from_slice(bands);
        }
        cache.result
    })
}

fn sample_grid(bands: &[PeqBand], offset: f64, custom: bool) -> Grid {
    let filters: Vec<_> = bands.iter().map(biquad).collect();
    let (low, high, n) = if custom {
        (10_f64, 24000_f64, 640)
    } else {
        (F_MIN, F_MAX, 220)
    };
    let mut xs: Vec<_> = (0..n)
        .map(|i| low * (high / low).powf(i as f64 / (n - 1) as f64))
        .collect();
    if custom {
        for b in bands.iter().filter(|b| b.gain != 0. && b.q_value > 4.) {
            for t in [-1., -0.5, 0., 0.5, 1.] {
                xs.push((b.frequency * (1. + t / b.q_value)).clamp(low, high));
            }
        }
        xs.sort_unstable_by(f64::total_cmp);
        xs.dedup();
    }
    xs.into_iter()
        .map(|f| {
            (
                f,
                filters
                    .iter()
                    .fold(offset, |db, bq| db + magnitude_db(bq, f)),
            )
        })
        .collect()
}

pub fn draw_plot(
    ui: &mut egui::Ui,
    bands: &mut [PeqBand],
    selected: &mut Option<usize>,
    drag_band: &mut Option<usize>,
    offset_db: f64,
    height: f32,
    custom: bool,
    reference: Option<&[PeqBand]>,
) -> PlotAction {
    let width = ui.available_width();
    let min_hz: f64 = if custom { 10. } else { F_MIN };
    let max_hz: f64 = if custom { 24000. } else { F_MAX };
    let x_at = |f: f64, p: Rect| {
        if custom {
            p.left() + p.width() * ((f / min_hz).ln() / (max_hz / min_hz).ln()) as f32
        } else {
            freq_to_x(f, p)
        }
    };
    let hz_at = |x: f32, p: Rect| {
        if custom {
            min_hz * (max_hz / min_hz).powf(((x - p.left()) / p.width()) as f64)
        } else {
            x_to_freq(x, p)
        }
    };
    let y_at = |v: f64, p: Rect| {
        if custom {
            p.top() + p.height() * ((12. - v) / 36.).clamp(0., 1.) as f32
        } else {
            db_to_y(v, p)
        }
    };
    let db_at = |y: f32, p: Rect| {
        if custom {
            12. - 36. * ((y - p.top()) / p.height()) as f64
        } else {
            y_to_db(y, p)
        }
    };

    let (resp, painter) = ui.allocate_painter(egui::vec2(width, height), Sense::click_and_drag());
    let rect = resp.rect;
    let mut action = PlotAction::default();

    painter.rect_filled(rect, CornerRadius::same(12), CARD);
    painter.rect_stroke(
        rect,
        CornerRadius::same(14),
        Stroke::new(1.0, LINE_SOFT),
        egui::StrokeKind::Inside,
    );

    let plot = Rect::from_min_max(
        Pos2::new(
            rect.left() + if custom { 60. } else { 44. },
            rect.top() + 14.0,
        ),
        Pos2::new(rect.right() - 16.0, rect.bottom() - 24.0),
    );

    if custom {
        for decade in [10., 100., 1000., 10000.] {
            for tick in 1..10 {
                let f = decade * tick as f64;
                if f < max_hz {
                    painter.vline(
                        x_at(f, plot),
                        plot.y_range(),
                        Stroke::new(1., alpha(TEXT2, 18)),
                    );
                }
            }
        }
    }
    // Grid
    for f in [
        20.0, 50.0, 100.0, 200.0, 500.0, 1000.0, 2000.0, 5000.0, 10_000.0, 20_000.0,
    ] {
        let x = x_at(f, plot);
        painter.line_segment(
            [Pos2::new(x, plot.top()), Pos2::new(x, plot.bottom())],
            Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 255, 255, 10)),
        );
        // On narrow windows keep the full log grid without colliding text labels.
        if custom && plot.width() < 640. && ![20., 100., 1000., 20000.].contains(&f) {
            continue;
        }
        let label = if custom {
            if f >= 1000. {
                format!("{}k", f / 1000.)
            } else {
                format!("{f:.0}")
            }
        } else if f >= 1000.0 {
            format!("{}k", f / 1000.0)
        } else {
            format!("{f:.0}")
        };
        painter.text(
            Pos2::new(x, rect.bottom() - 12.0),
            Align2::CENTER_CENTER,
            label,
            FontId::proportional(11.5),
            if custom { TEXT2 } else { DIM },
        );
    }
    for db in [-24.0, -18.0, -12.0, -6.0, 0.0, 6.0, 12.0] {
        let y = y_at(db, plot);
        let col = if custom {
            if db == 0. {
                alpha(TEXT2, 95)
            } else {
                alpha(TEXT2, 30)
            }
        } else if db == 0.0 {
            Color32::from_rgba_unmultiplied(255, 255, 255, 28)
        } else {
            Color32::from_rgba_unmultiplied(255, 255, 255, 10)
        };
        painter.line_segment(
            [Pos2::new(plot.left(), y), Pos2::new(plot.right(), y)],
            Stroke::new(if db == 0.0 { 1.2 } else { 1.0 }, col),
        );
        painter.text(
            Pos2::new(rect.left() + 10.0, y),
            Align2::LEFT_CENTER,
            if custom {
                format!("{db:.0} dB")
            } else {
                format!("{db:+.0}")
            },
            FontId::proportional(11.5),
            if custom { TEXT2 } else { DIM },
        );
    }

    let curve = ui.ctx().data_mut(|d| {
        d.get_temp_mut_or_default::<CurveCache>(resp.id.with("response"))
            .get(bands, offset_db, custom)
    });
    let pts: Vec<_> = curve
        .iter()
        .map(|&(f, db)| Pos2::new(x_at(f, plot), y_at(db, plot)))
        .collect();
    if custom {
        let zero = y_at(0., plot);
        let mut mesh = egui::Mesh::default();
        for (idx, pt) in pts.iter().enumerate() {
            mesh.colored_vertex(*pt, alpha(RED2, 72));
            mesh.colored_vertex(Pos2::new(pt.x, zero), alpha(RED2, 5));
            let v = idx as u32 * 2;
            if v >= 2 {
                mesh.add_triangle(v - 2, v - 1, v);
                mesh.add_triangle(v - 1, v + 1, v);
            }
        }
        painter.add(Shape::mesh(mesh));
        if let Some(other) = reference {
            let alt = ui.ctx().data_mut(|d| {
                d.get_temp_mut_or_default::<CurveCache>(resp.id.with("other"))
                    .get(other, 0., true)
            });
            let trace = alt
                .iter()
                .map(|&(f, db)| Pos2::new(x_at(f, plot), y_at(db, plot)))
                .collect::<Vec<_>>();
            painter.extend(Shape::dashed_line(&trace, Stroke::new(1.6, BLUE), 6., 4.));
        }
        painter.add(Shape::line(pts, Stroke::new(2.4, RED2)));
    } else {
        let fill = Color32::from_rgba_unmultiplied(255, 59, 95, 20);
        for i in 0..pts.len() - 1 {
            let p1 = pts[i];
            let p2 = pts[i + 1];
            let poly = vec![
                p1,
                p2,
                Pos2::new(p2.x, plot.bottom()),
                Pos2::new(p1.x, plot.bottom()),
            ];
            painter.add(Shape::convex_polygon(poly, fill, Stroke::NONE));
        }
        painter.add(Shape::line(
            pts.clone(),
            Stroke::new(8.0, Color32::from_rgba_unmultiplied(255, 59, 95, 26)),
        ));
        painter.add(Shape::line(pts, Stroke::new(2.3, RED2)));
    }
    if custom && resp.hovered() && ui.is_enabled() && !resp.dragged() {
        if let Some(p) = resp.hover_pos().filter(|p| plot.contains(*p)) {
            let closest = bands
                .iter()
                .enumerate()
                .map(|(i, b)| {
                    (
                        i,
                        p.distance(Pos2::new(x_at(b.frequency, plot), y_at(b.gain, plot))),
                    )
                })
                .filter(|(_, dist)| *dist <= 11.)
                .min_by(|a, b| a.1.total_cmp(&b.1));
            if let Some((i, _)) = closest {
                let (steps, fine) = ui.input_mut(|input| {
                    if input.modifiers.command || input.modifiers.alt {
                        return (0., false);
                    }
                    let steps = input
                        .events
                        .iter()
                        .filter_map(|e| match e {
                            egui::Event::MouseWheel { delta, .. } if delta.y != 0. => {
                                Some(delta.y.signum())
                            }
                            _ => None,
                        })
                        .sum::<f32>();
                    input.smooth_scroll_delta.y = 0.;
                    (steps, input.modifiers.shift)
                });
                if steps != 0. {
                    let b = &mut bands[i];
                    let next = ((b.q_value + steps as f64 * if fine { 0.01 } else { 0.1 }) * 100.)
                        .round()
                        .clamp(40., 12800.)
                        / 100.;
                    action.edited = next != b.q_value;
                    b.q_value = next;
                    *selected = Some(i);
                    action.activated = Some(i);
                }
            } else {
                let f = hz_at(p.x, plot);
                let response = response_db(bands, offset_db, f);
                let y = y_at(response, plot);
                painter.vline(p.x, plot.y_range(), Stroke::new(1., alpha(TEXT, 92)));
                painter.circle_filled(Pos2::new(p.x, y), 4., TEXT);
                let mut readout = format!("{f:.1} Hz   {response:+.2} dB");
                if let Some(other) = reference {
                    readout.push_str(&format!(
                        "   Δ {:+.2} dB",
                        response - response_db(other, 0., f)
                    ));
                }
                let g = painter.layout_no_wrap(readout, FontId::proportional(13.), TEXT);
                let size = g.size() + egui::vec2(18., 10.);
                let x = (p.x + 10.).min(plot.right() - size.x).max(plot.left());
                let box_rect = Rect::from_min_size(Pos2::new(x, plot.top() + 5.), size);
                painter.rect_filled(box_rect, 6, CARD3);
                painter.galley(box_rect.min + egui::vec2(9., 5.), g, TEXT);
            }
        }
    }
    // Band control points
    let pointer = resp.interact_pointer_pos();
    if resp.drag_started() || resp.clicked() {
        if let Some(p) = ui.input(|i| i.pointer.press_origin()).or(pointer) {
            let mut best: Option<(usize, f32)> = None;
            for (i, b) in bands.iter().enumerate() {
                let bx = x_at(b.frequency, plot);
                let by = y_at(b.gain, plot);
                let d = ((p.x - bx).powi(2) + (p.y - by).powi(2)).sqrt();
                if d < 22.0 && best.map(|(_, bd)| d < bd).unwrap_or(true) {
                    best = Some((i, d));
                }
            }
            if let Some((i, _)) = best {
                *selected = Some(i);
                action.activated = Some(i);
                if resp.drag_started() {
                    *drag_band = Some(i);
                }
            }
        }
    }
    if resp.dragged() {
        if let (Some(i), Some(p)) = (*drag_band, pointer) {
            if let Some(b) = bands.get_mut(i) {
                let f = hz_at(p.x, plot).clamp(
                    if custom { 19.7 } else { F_MIN },
                    if custom { 20600. } else { F_MAX },
                );
                let g = db_at(p.y, plot).clamp(if custom { -24. } else { -12. }, 12.);
                let f = (f * 10.0).round() / 10.0;
                let g = (g * 10.0).round() / 10.0;
                action.edited = b.frequency != f || b.gain != g;
                b.frequency = f;
                b.gain = g;
            }
        }
    }
    if resp.drag_stopped() {
        *drag_band = None;
    }

    for i in (0..bands.len())
        .filter(|&i| Some(i) != *selected)
        .chain(selected.iter().copied().filter(|i| *i < bands.len()))
    {
        let b = &bands[i];
        let x = x_at(b.frequency, plot);
        let y = y_at(b.gain, plot);
        let is_sel = *selected == Some(i);
        if is_sel {
            painter.line_segment(
                [Pos2::new(x, plot.top()), Pos2::new(x, plot.bottom())],
                Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 255, 255, 40)),
            );
        }
        if custom {
            let center = Pos2::new(x, y);
            let compact = plot.width() < 740. && bands.len() > 24;
            let radius = if is_sel {
                10.5
            } else if compact {
                7.7
            } else {
                9.
            };
            painter.circle_filled(center, radius, if is_sel { RED } else { CARD2 });
            painter.circle_stroke(
                center,
                radius,
                Stroke::new(
                    1.3,
                    if is_sel {
                        TEXT
                    } else if b.gain != 0. {
                        RED2
                    } else {
                        DIM
                    },
                ),
            );
            painter.text(
                center,
                Align2::CENTER_CENTER,
                (i + 1).to_string(),
                FontId::proportional(if compact && !is_sel { 10.5 } else { 11.5 }),
                TEXT,
            );
            if resp.hover_pos().is_some_and(|p| p.distance(center) <= 10.) {
                resp.clone().on_hover_text(format!(
                    "频率  {:.1} Hz\n增益  {:+.1} dB\nQ 值  {:.2}\n滚轮调 Q · Shift 微调",
                    b.frequency, b.gain, b.q_value
                ));
            }
            continue;
        }
        painter.circle_filled(
            Pos2::new(x, y),
            if is_sel { 8.5 } else { 6.5 },
            if is_sel {
                Color32::from_rgb(255, 255, 255)
            } else {
                RED2
            },
        );
        if is_sel {
            painter.circle_stroke(Pos2::new(x, y), 8.5, Stroke::new(2.0, RED2));
        }
        painter.text(
            Pos2::new(x, y - 15.0),
            Align2::CENTER_CENTER,
            format!("{}", b.position + 1),
            FontId::proportional(11.5),
            if is_sel { TEXT } else { MUTED },
        );
    }

    if action.edited {
        ui.ctx().request_repaint(); // curve is sampled before the drag event is consumed
    }
    action
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn headroom_tracks_narrow_stacked_filters_without_amplifying_cuts() {
        for n in 1..=31 {
            let hz = [19.7, 517.3, 20600.][n % 3];
            let mut bands = vec![PeqBand::new(0, hz, 2.3, 128., FilterType::Peak); n];
            let result = peak_analysis(&bands).unwrap();
            assert!((result.peak_hz - hz).abs() < 0.01);
            assert!((result.peak_db - 2.3 * n as f64).abs() < 1e-5);
            assert!((result.preamp_db + 2.3 * n as f64).abs() < 1e-5);
            for band in &mut bands {
                band.gain = -24.;
            }
            assert_eq!(peak_analysis(&bands).unwrap().preamp_db, 0.);
        }
    }
    #[test]
    fn headroom_finds_off_center_peak_between_narrow_cuts() {
        let bands = [
            (20485.6, -23.),
            (20507.2, 11.),
            (20477.2, 9.),
            (20486.9, -10.),
        ]
        .map(|(hz, gain)| PeqBand::new(0, hz, gain, 128., FilterType::Peak));
        let peak = peak_analysis(&bands).unwrap();
        assert!((peak.peak_hz - 20509.82).abs() < 0.01);
        assert_eq!(peak.preamp_db, -2.2);
    }
    #[test]
    fn headroom_covers_mixed_shelves_and_peaks_on_a_finer_grid() {
        for i in 0..12 {
            let mut bands = Vec::new();
            for j in 0..5 {
                let f = 23. * 800_f64.powf(((i * 7 + j * 11) % 17) as f64 / 16.);
                let q = [0.4, 0.8, 4., 128.][(i + j) % 4];
                let gain = [12., -24., 5.3, -4.2, 8.7][(i + j) % 5];
                let kind = [
                    FilterType::LowShelf,
                    FilterType::HighShelf,
                    FilterType::Peak,
                ][(i + j) % 3];
                bands.push(PeqBand::new(j as u8, f, gain, q, kind));
            }
            let p = peak_analysis(&bands).unwrap();
            assert!((response_db(&bands, 0., p.peak_hz) - p.peak_db).abs() < 1e-6);
            assert!(p.preamp_db <= 0. && p.preamp_db + p.peak_db.max(0.) > -0.1);
            for k in 0..=8192 {
                let f = 4. * 6000_f64.powf(k as f64 / 8192.);
                assert!(
                    response_db(&bands, 0., f) <= p.peak_db + 1e-5,
                    "{i} at {f} Hz"
                );
            }
        }
    }
    #[test]
    fn headroom_rejects_invalid_drafts_and_refreshes_after_edits() {
        assert!(peak_analysis(&[]).is_none());
        let mut b = fiio_control_rs::k17::flat(0);
        assert!(peak_analysis(&vec![b.clone(); 32]).is_none());
        let ctx = egui::Context::default();
        let _ = ctx.run_ui(Default::default(), |ui| {
            b.gain = 0.;
            assert_eq!(analyze(ui, &[b.clone()]).unwrap().preamp_db, 0.);
            b.gain = 1.01;
            assert_eq!(analyze(ui, &[b.clone()]).unwrap().preamp_db, -1.1);
            b.q_value = f64::NAN;
            assert!(analyze(ui, &[b.clone()]).is_none());
        });
    }
    #[test]
    fn k17_peak_uses_its_true_center_even_at_chart_edges() {
        for f in [19.7, 1000., 20600.] {
            let filter = PeqBand::new(0, f, 8., 60., FilterType::Peak);
            assert!((response_db(&[filter], 0., f) - 8.).abs() < 1e-6);
        }
    }
    #[test]
    fn wheel_changes_only_hovered_q_and_shift_fine_tunes() {
        use egui::{pos2, vec2, Event, Modifiers, RawInput};
        let ctx = egui::Context::default();
        let mut bands: Vec<_> = (0..31).map(fiio_control_rs::k17::flat).collect();
        let original = bands.clone();
        let mut selected = None;
        let mut drag = None;
        let mut center = Pos2::ZERO;
        for (k, expected) in [1., 1.1, 1.11].into_iter().enumerate() {
            let modifiers = if k == 2 {
                Modifiers::SHIFT
            } else {
                Modifiers::NONE
            };
            let mut events = vec![];
            if k > 0 {
                events.push(Event::PointerMoved(center));
                events.push(Event::MouseWheel {
                    unit: egui::MouseWheelUnit::Line,
                    delta: vec2(0., 1.),
                    modifiers,
                    phase: egui::TouchPhase::Move,
                });
            }
            let _ = ctx.run_ui(
                RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(910., 500.))),
                    events,
                    modifiers,
                    ..Default::default()
                },
                |ui| {
                    let origin = ui.next_widget_position();
                    let x = (bands[5].frequency / 10.).ln() / (24000_f64 / 10.).ln();
                    center = pos2(
                        origin.x + 60. + (ui.available_width() - 76.) * x as f32,
                        origin.y + 14. + 162. / 3.,
                    );
                    draw_plot(
                        ui,
                        &mut bands,
                        &mut selected,
                        &mut drag,
                        0.,
                        200.,
                        true,
                        None,
                    );
                },
            );
            assert_eq!(bands[5].q_value, expected);
        }
        assert_eq!(selected, Some(5));
        bands[5].q_value = original[5].q_value;
        assert_eq!(bands, original);
    }
    #[test]
    fn clicking_already_selected_last_point_still_activates_it_without_editing() {
        use egui::{pos2, vec2, Event, Modifiers, PointerButton, RawInput};
        let ctx = egui::Context::default();
        let mut bands: Vec<_> = (0..31).map(fiio_control_rs::k17::flat).collect();
        let mut selected = Some(30);
        let mut drag = None;
        let mut t = 0.;
        let mut frame = |events| {
            t += 0.05;
            let mut hit = None;
            let mut center = Pos2::ZERO;
            let _ = ctx.run_ui(
                RawInput {
                    time: Some(t),
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(760., 500.))),
                    events,
                    ..Default::default()
                },
                |ui| {
                    let origin = ui.next_widget_position();
                    let w = ui.available_width();
                    let graph = draw_plot(
                        ui,
                        &mut bands,
                        &mut selected,
                        &mut drag,
                        0.,
                        200.,
                        true,
                        None,
                    );
                    hit = hit.or(graph.activated);
                    assert!(!graph.edited);
                    let x = (20000_f64 / 10.).ln() / (24000_f64 / 10.).ln();
                    center = pos2(
                        origin.x + 60. + (w - 76.) * x as f32,
                        origin.y + 14. + (200. - 38.) / 3.,
                    );
                },
            );
            (hit, center)
        };
        let (_, p) = frame(vec![]);
        let event = |pressed| Event::PointerButton {
            pos: p,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        frame(vec![Event::PointerMoved(p), event(true)]);
        assert_eq!(frame(vec![event(false)]).0, Some(30));
    }

    #[test]
    fn cache_preserves_every_edit() {
        let mut cache = CurveCache::default();
        let mut b: Vec<_> = (0..31).map(fiio_control_rs::k17::flat).collect();
        for k in 0..93 {
            let v = &mut b[k % 31];
            match k / 31 {
                0 => v.frequency += 1.,
                1 => v.gain += 2.,
                _ => v.q_value += 0.5,
            }
            let grid = cache.get(&b, 0., true);
            assert!(std::sync::Arc::ptr_eq(&grid, &cache.get(&b, 0., true)));
            for &(f, db) in grid.iter().step_by(19) {
                assert!((db - response_db(&b, 0., f)).abs() < 1e-9);
            }
        }
        assert_eq!(cache.get(&b, -3., false).len(), 220);
    }
    #[test]
    fn measure_repeated_curve() {
        use std::{hint::black_box, time::Instant};
        let b: Vec<_> = (0..31).map(fiio_control_rs::k17::flat).collect();
        let mut c = CurveCache::default();
        c.get(&b, 0., true);
        let t = Instant::now();
        for _ in 0..200 {
            black_box(sample_grid(black_box(&b), 0., true));
        }
        let full = t.elapsed().as_nanos() / 200;
        let t = Instant::now();
        for _ in 0..200000 {
            black_box(c.get(black_box(&b), 0., true));
        }
        let hit = t.elapsed().as_nanos() / 200000;
        println!("31 bands 640 samples full {full} ns cached {hit} ns");
    }
}

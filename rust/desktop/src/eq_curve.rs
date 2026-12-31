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
    draw_plot(ui, bands, selected, drag_band, offset_db, height, false).edited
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
fn sample_grid(bands: &[PeqBand], offset: f64, custom: bool) -> Grid {
    let filters: Vec<_> = bands.iter().map(biquad).collect();
    let (low, high, n) = if custom {
        (10_f64, 24000_f64, 640)
    } else {
        (F_MIN, F_MAX, 220)
    };
    (0..n)
        .map(|i| {
            let f = low * (high / low).powf(i as f64 / (n - 1) as f64);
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

    painter.rect_filled(rect, CornerRadius::same(14), CARD2);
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
                        Stroke::new(1., Color32::from_gray(57)),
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
            format!("{f:.0} Hz")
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
            Color32::from_gray(86)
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
        painter.add(Shape::line(pts, Stroke::new(2., RED)));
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
            painter.circle_filled(
                center,
                if is_sel { 11. } else { 9. },
                if is_sel { RED } else { Color32::from_gray(157) },
            );
            painter.text(
                center,
                Align2::CENTER_CENTER,
                (i + 1).to_string(),
                FontId::proportional(11.5),
                if is_sel { TEXT } else { BG },
            );
            if resp.hover_pos().is_some_and(|p| p.distance(center) <= 10.) {
                resp.clone().on_hover_text(format!(
                    "频率  {:.1} Hz\n增益  {:+.1} dB\nQ 值  {:.2}",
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
    fn k17_peak_uses_its_true_center_even_at_chart_edges() {
        for f in [19.7, 1000., 20600.] {
            let filter = PeqBand::new(0, f, 8., 60., FilterType::Peak);
            assert!((response_db(&[filter], 0., f) - 8.).abs() < 1e-6);
        }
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
                    let graph = draw_plot(ui, &mut bands, &mut selected, &mut drag, 0., 200., true);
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

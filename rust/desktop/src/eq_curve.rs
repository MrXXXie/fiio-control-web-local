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
    let f = band.frequency.clamp(F_MIN, F_MAX);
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
    let width = ui.available_width();
    let (resp, painter) = ui.allocate_painter(egui::vec2(width, height), Sense::click_and_drag());
    let rect = resp.rect;
    let mut changed = false;

    painter.rect_filled(rect, CornerRadius::same(14), CARD2);
    painter.rect_stroke(
        rect,
        CornerRadius::same(14),
        Stroke::new(1.0, LINE_SOFT),
        egui::StrokeKind::Inside,
    );

    let plot = Rect::from_min_max(
        Pos2::new(rect.left() + 44.0, rect.top() + 14.0),
        Pos2::new(rect.right() - 16.0, rect.bottom() - 24.0),
    );

    // Grid
    for f in [
        20.0, 50.0, 100.0, 200.0, 500.0, 1000.0, 2000.0, 5000.0, 10_000.0, 20_000.0,
    ] {
        let x = freq_to_x(f, plot);
        painter.line_segment(
            [Pos2::new(x, plot.top()), Pos2::new(x, plot.bottom())],
            Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 255, 255, 10)),
        );
        let label = if f >= 1000.0 {
            format!("{}k", f / 1000.0)
        } else {
            format!("{f:.0}")
        };
        painter.text(
            Pos2::new(x, rect.bottom() - 12.0),
            Align2::CENTER_CENTER,
            label,
            FontId::proportional(10.0),
            DIM,
        );
    }
    for db in [-24.0, -18.0, -12.0, -6.0, 0.0, 6.0, 12.0] {
        let y = db_to_y(db, plot);
        let col = if db == 0.0 {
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
            format!("{db:+.0}"),
            FontId::proportional(10.0),
            DIM,
        );
    }

    // Response curve
    let n = 220usize;
    let mut pts: Vec<Pos2> = Vec::with_capacity(n);
    for i in 0..n {
        let t = i as f64 / (n - 1) as f64;
        let f = 10f64.powf(F_MIN.log10() + t * (F_MAX.log10() - F_MIN.log10()));
        let db = response_db(bands, offset_db, f).clamp(DB_MIN - 4.0, DB_MAX + 4.0);
        pts.push(Pos2::new(freq_to_x(f, plot), db_to_y(db, plot)));
    }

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

    // Band control points
    let pointer = resp.interact_pointer_pos();
    if resp.drag_started() || resp.clicked() {
        if let Some(p) = pointer {
            let mut best: Option<(usize, f32)> = None;
            for (i, b) in bands.iter().enumerate() {
                let bx = freq_to_x(b.frequency, plot);
                let by = db_to_y(b.gain, plot);
                let d = ((p.x - bx).powi(2) + (p.y - by).powi(2)).sqrt();
                if d < 22.0 && best.map(|(_, bd)| d < bd).unwrap_or(true) {
                    best = Some((i, d));
                }
            }
            if let Some((i, _)) = best {
                *selected = Some(i);
                if resp.drag_started() {
                    *drag_band = Some(i);
                }
            }
        }
    }
    if resp.dragged() {
        if let (Some(i), Some(p)) = (*drag_band, pointer) {
            if let Some(b) = bands.get_mut(i) {
                let f = x_to_freq(p.x, plot).clamp(F_MIN, F_MAX);
                let g = y_to_db(p.y, plot).clamp(-12.0, 12.0);
                b.frequency = (f * 10.0).round() / 10.0;
                b.gain = (g * 10.0).round() / 10.0;
                changed = true;
            }
        }
    }
    if resp.drag_stopped() {
        *drag_band = None;
    }

    for (i, b) in bands.iter().enumerate() {
        let x = freq_to_x(b.frequency, plot);
        let y = db_to_y(b.gain, plot);
        let is_sel = *selected == Some(i);
        if is_sel {
            painter.line_segment(
                [Pos2::new(x, plot.top()), Pos2::new(x, plot.bottom())],
                Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 255, 255, 40)),
            );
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
            FontId::proportional(10.0),
            if is_sel { TEXT } else { MUTED },
        );
    }

    let _ = &painter;
    changed
}

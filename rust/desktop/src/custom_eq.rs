//! K17 custom EQ. Edits stay in the draft until explicit save.
use crate::{
    app::{Page, StudioApp},
    desk::Action,
    eq_curve,
    theme::*,
};
use eframe::egui::{self, *};
use fiio_control_rs::{
    k17,
    protocol::{FilterType, PeqBand},
};

const COL: f32 = 130.;
const ROW: f32 = 32.;
fn resize(b: &mut Vec<PeqBand>, n: usize) {
    let n = n.clamp(1, 31);
    b.truncate(n);
    while b.len() < n {
        b.push(k17::flat(b.len()))
    }
}
fn level(y: f32, h: f32) -> f64 {
    ((12. - 36. * (y / h).clamp(0., 1.) as f64) * 10.).round() / 10.
}
fn reveal_offset(index: usize, count: usize, width: f32) -> f32 {
    let content = count as f32 * COL;
    ((index as f32 + 0.5) * COL - width / 2.).clamp(0., (content - width).max(0.))
}

fn channel(ui: &mut Ui, r: Rect, i: usize, b: &mut PeqBand, sel: &mut Option<usize>) -> bool {
    let on = *sel == Some(i);
    let mut dirty = false;
    let at = |x, y, w, h| Rect::from_min_size(r.min + vec2(x, y), vec2(w, h));
    let h = r.height() - 3. * ROW - 26.;
    let axis = r.left() + 62.;
    let y = |db: f64| r.top() + 10. + h * ((12. - db) / 36.) as f32;
    let rail = at(43., 0., 39., h + 20.);
    let drag = ui
        .interact(rail, ui.id().with(("gain", i)), Sense::click_and_drag())
        .on_hover_cursor(CursorIcon::ResizeVertical);
    if drag.clicked() || drag.dragged() {
        if let Some(p) = drag.interact_pointer_pos() {
            let next = level(p.y - r.top() - 10., h);
            dirty = next != b.gain;
            b.gain = next;
            *sel = Some(i)
        }
    }
    let paint = ui.painter();
    paint.rect_filled(
        Rect::from_min_max(r.min - vec2(5., 0.), r.max - vec2(17., 0.)),
        8,
        if on { alpha(RED2, 20) } else { CARD },
    );
    paint.vline(axis, y(12.)..=y(-24.), Stroke::new(4., LINE));
    paint.vline(
        axis,
        y(0.).min(y(b.gain))..=y(0.).max(y(b.gain)),
        Stroke::new(4., RED2),
    );
    for db in [-24, -18, -12, -6, 0, 6, 12] {
        paint.text(
            pos2(axis + 14., y(db as f64)),
            Align2::LEFT_CENTER,
            if db > 0 {
                format!("+{db}")
            } else {
                db.to_string()
            },
            FontId::proportional(12.5),
            MUTED,
        );
    }
    let knob = pos2(axis, y(b.gain));
    paint.circle_filled(knob, 8., if on { RED2 } else { TEXT });
    paint.circle_stroke(knob, 8., Stroke::new(2., if on { TEXT } else { CARD3 }));
    if ui
        .place(
            at(4., 0., 33., 25.),
            Button::new(RichText::new((i + 1).to_string()).color(if on { RED2 } else { TEXT }))
                .fill(CARD2)
                .stroke(Stroke::new(
                    if on { 2. } else { 1. },
                    if on { RED } else { LINE },
                )),
        )
        .clicked()
    {
        *sel = Some(i)
    }
    for (j, (tag, kind, hint)) in [
        ("P", FilterType::Peak, "峰值"),
        ("LS", FilterType::LowShelf, "低架"),
        ("HS", FilterType::HighShelf, "高架"),
    ]
    .into_iter()
    .enumerate()
    {
        let active = b.filter_type == kind;
        let button = Button::new(RichText::new(tag).size(13.).color(Color32::WHITE))
            .wrap_mode(TextWrapMode::Extend)
            .corner_radius(4)
            .fill(if active { RED } else { CARD3 });
        if ui
            .place(at(4., h - 62. + j as f32 * 28., 33., 24.), button)
            .on_hover_text(hint)
            .clicked()
        {
            *sel = Some(i);
            dirty |= !active;
            b.filter_type = kind;
        }
    }
    for (row, (v, min, max, step, digits)) in [
        (&mut b.gain, -24., 12., 0.1, 1),
        (&mut b.frequency, 19.7, 20600., 1., 1),
        (&mut b.q_value, 0.4, 128., 0.01, 2),
    ]
    .into_iter()
    .enumerate()
    {
        let top = h + 26. + row as f32 * ROW;
        let field = at(0., top, 105., 28.);
        ui.painter().rect(
            field,
            4,
            CARD2,
            Stroke::new(1., if on { RED } else { LINE }),
            StrokeKind::Inside,
        );
        let before = *v;
        let edit = ui.place(
            at(1., top + 1., 82., 26.),
            DragValue::new(v)
                .range(min..=max)
                // Opening the shared editor must not rewrite imported AutoEQ values.
                .clamp_existing_to_range(false)
                .custom_parser(|text| {
                    text.trim()
                        .replace('−', "-")
                        .parse::<f64>()
                        .ok()
                        .filter(|v| v.is_finite())
                })
                .speed(step)
                .fixed_decimals(digits),
        );
        if edit.has_focus() || edit.changed() || edit.clicked() {
            *sel = Some(i)
        }
        if edit.changed() {
            // Arrow/accessibility steps also obey the range; simply showing an imported
            // preset does not change it until an explicit edit occurs.
            *v = if v.is_finite() {
                v.clamp(min, max)
            } else {
                before
            };
            dirty |= *v != before;
        }
        for (j, sign) in [1., -1.].into_iter().enumerate() {
            let a = at(83., top + j as f32 * 14., 22., 14.);
            let btn = ui.interact(a, ui.id().with(("inc", i, row, j)), Sense::click());
            ui.painter().text(
                a.center(),
                Align2::CENTER_CENTER,
                if j == 0 { "+" } else { "−" },
                FontId::proportional(13.),
                if btn.hovered() { RED2 } else { TEXT2 },
            );
            if btn.clicked() {
                let next = ((*v + sign * step).clamp(min, max) * 100.).round() / 100.;
                dirty |= next != *v;
                *v = next;
                *sel = Some(i)
            }
        }
    }
    dirty
}
impl StudioApp {
    pub fn editor(&mut self, ui: &mut Ui) {
        let mut count_changed = false;
        self.history.begin(&self.bands, self.bands_dirty);
        let mut before = self.bands.clone();
        let narrow = ui.available_width() < 920.;
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 7.;
            ui.spacing_mut().button_padding = vec2(8., 4.);
            ui.label(label("槽位"));
            egui::ComboBox::from_id_salt("custom-slot")
                .width(136.)
                .truncate()
                .selected_text(if self.online {
                    self.slot(self.peq_pre as u8)
                } else {
                    "设备槽未回读".into()
                })
                .show_ui(ui, |ui| {
                    for n in 0..=17u8 {
                        ui.horizontal(|ui| {
                            if ui
                                .add_enabled(
                                    self.online,
                                    Button::selectable(
                                        self.online && self.peq_pre == n as u32,
                                        self.slot(n),
                                    ),
                                )
                                .on_disabled_hover_text("未连接：仅显示本地名称与最近回读曲线")
                                .clicked()
                            {
                                if n as u32 != self.peq_pre {
                                    self.target = n;
                                    self.pending = Some(Action::Select(n))
                                }
                                ui.close()
                            }
                            self.preview_slot(ui, n);
                        });
                    }
                });
            if ui.button("命名").clicked() {
                self.page = Page::Presets
            }
            let mut n = self.bands.len().clamp(1, 31);
            if ui
                .add(DragValue::new(&mut n).range(1..=31).suffix(" 段"))
                .changed()
            {
                resize(&mut self.bands, n);
                self.selected_band = Some(n - 1);
                self.bands_dirty = true;
                count_changed = true;
            }
            if self.bands_dirty {
                chip(ui, "未保存", AMBER);
            }
            if ui.button("重读").clicked() {
                self.pending = Some(Action::Read)
            }
            if ui
                .add_enabled(self.can_save_k17(), primary_button("保存到设备"))
                .on_hover_text("写入自定义槽并回读，未使用段归零；频率、增益、Q 按设备档位量化")
                .on_disabled_hover_text("仅在成功回读自定义槽且草稿已编辑时可写入")
                .clicked()
            {
                self.pending = Some(Action::Save)
            }
            if ui
                .add(ghost_button("重置"))
                .on_hover_text("仅将草稿恢复为平直曲线")
                .clicked()
            {
                self.bands = (0..n).map(k17::flat).collect();
                self.bands_dirty = true;
                self.selected_band = None;
            }
            if !self.bands.is_empty() {
                if narrow || ui.available_size_before_wrap().x < 292. {
                    ui.end_row();
                    ui.label(label("草稿对比"));
                } else {
                    ui.add_space((ui.available_size_before_wrap().x - 287.).max(0.));
                }
                ui.allocate_ui_with_layout(
                    vec2(272., 30.),
                    Layout::left_to_right(Align::Center),
                    |ui| {
                        if self.history.toolbar(ui, &mut self.bands) {
                            self.selected_band = None;
                            self.drag_band = None;
                            self.bands_dirty = self.history.dirty(&self.bands);
                            before.clone_from(&self.bands);
                        }
                    },
                );
            }
        });
        if self.bands.is_empty() {
            ui.label("可读取设备，或在不连接 K17 的情况下编辑本地草稿。");
            if ui.button("建立 31 段本地草稿").clicked() {
                resize(&mut self.bands, 31);
                self.selected_band = Some(0);
                self.bands_dirty = true;
            }
            return;
        }
        // Size relative to the visible viewport even when the parent scrolls.
        let available = ui.clip_rect().height();
        let graph = if self.history.expanded {
            (available - 128.).max(300.)
        } else {
            (available * if narrow { 0.36 } else { 0.43 }).clamp(185., 382.)
        };
        let h = (available - graph - 146.).clamp(258., 340.);
        let reference = self.history.reference(&self.bands);
        let action = eq_curve::draw_plot(
            ui,
            &mut self.bands,
            &mut self.selected_band,
            &mut self.drag_band,
            0.,
            graph,
            true,
            reference,
        );
        self.bands_dirty |= action.edited;
        let jump = action.activated.is_some() || count_changed;
        if crate::draft::analysis_bar(
            ui,
            &self.bands,
            self.history
                .reference(&self.bands)
                .map(|_| self.history.side()),
        ) {
            self.set_toast(
                "已复制 Equalizer APO 配置，含建议前级",
                crate::app::ToastKind::Ok,
            );
        }
        ui.push_id("k17-draft", |ui| {
            channels(
                ui,
                &mut self.bands,
                &mut self.selected_band,
                &mut self.bands_dirty,
                h,
                jump,
            )
        });
        self.history
            .record(&before, &self.bands, ui.input(|i| i.pointer.primary_down()));
        if before != self.bands {
            self.bands_dirty = self.history.dirty(&self.bands);
            ui.ctx().request_repaint();
        }
        if !self.online || !(7..=16).contains(&self.peq_pre) {
            ui.label(label("写入前请连接并读回自定义槽。"));
        }
    }
}
pub(crate) fn channels(
    ui: &mut Ui,
    bands: &mut [PeqBand],
    selected: &mut Option<usize>,
    dirty: &mut bool,
    h: f32,
    jump: bool,
) {
    ui.horizontal_top(|ui| {
        ui.spacing_mut().button_padding = vec2(3., 2.);
        ui.spacing_mut().interact_size = vec2(26., 23.);
        ui.spacing_mut().scroll.floating = false;
        ui.spacing_mut().scroll.bar_width = 9.;
        ui.spacing_mut().scroll.handle_min_length = 36.;
        ui.spacing_mut().scroll.foreground_color = true;
        let (labels, _) = ui.allocate_exact_size(vec2(68., h), Sense::hover());
        for (j, name) in ["滤波类型", "增益 dB", "频率 Hz", "Q 值"]
            .into_iter()
            .enumerate()
        {
            let top = labels.bottom() - (4 - j) as f32 * ROW - if j == 0 { 32. } else { 0. };
            let area = Rect::from_min_size(pos2(labels.left(), top), vec2(66., 28.));
            ui.painter()
                .rect_stroke(area, 3, Stroke::new(1., LINE), StrokeKind::Inside);
            ui.painter().text(
                area.center(),
                Align2::CENTER_CENTER,
                name,
                FontId::proportional(13.),
                TEXT2,
            );
        }
        let width = ui.available_width().max(1.);
        let mut area = egui::ScrollArea::horizontal()
            .id_salt("custom-channels")
            .max_width(width)
            .min_scrolled_width(1.)
            .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysVisible);
        // Jump only on explicit activation. Never scroll the enclosing vertical page.
        if let Some(i) = selected.filter(|&i| jump && i < bands.len()) {
            area = area.horizontal_scroll_offset(reveal_offset(i, bands.len(), width));
        }
        area.show(ui, |ui| {
            let (all, _) =
                ui.allocate_exact_size(vec2(bands.len() as f32 * COL, h), Sense::hover());
            for (i, b) in bands.iter_mut().enumerate() {
                let r = Rect::from_min_size(all.min + vec2(i as f32 * COL, 0.), vec2(COL, h));
                // A stable per-band scope prevents another field taking its edit buffer.
                let mut band_ui =
                    ui.new_child(egui::UiBuilder::new().id_salt(("band", i)).max_rect(r));
                if channel(&mut band_ui, r, i, b, selected) {
                    *dirty = true;
                    ui.ctx().request_repaint();
                }
            }
        });
    });
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn full_range() {
        assert_eq!(level(0., 180.), 12.);
        assert_eq!(level(60., 180.), 0.);
        assert_eq!(level(180., 180.), -24.)
    }
    #[test]
    fn chart_reveal_keeps_selected_column_visible_for_all_band_counts() {
        for count in 1..=31 {
            for i in 0..count {
                for width in [130., 412., 800., 1366.] {
                    let offset = reveal_offset(i, count, width);
                    let left = i as f32 * COL - offset;
                    assert!(left >= 0. && left + COL <= width);
                    if i + 1 == count {
                        assert_eq!(offset, (count as f32 * COL - width).max(0.));
                    }
                }
            }
        }
    }
    #[test]
    fn counts() {
        let mut b = vec![];
        resize(&mut b, 40);
        assert_eq!(b.len(), 31);
        b[0].gain = 4.;
        resize(&mut b, 0);
        assert_eq!(b.len(), 1);
        assert_eq!(b[0].gain, 4.);
    }
    #[test]
    fn keyboard_edit_and_filter_click_change_only_the_target_band() {
        let ctx = egui::Context::default();
        let mut b = k17::flat(0);
        let mut selected = None;
        let mut ever_dirty = false;
        let r = Rect::from_min_size(pos2(10., 10.), vec2(COL, 300.));
        let mut t = 0.;
        let mut frame = |events| {
            t += 0.04;
            let _ = ctx.run_ui(
                RawInput {
                    time: Some(t),
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(620., 420.))),
                    events,
                    ..Default::default()
                },
                |ui| {
                    ui.spacing_mut().button_padding = vec2(3., 2.);
                    ui.spacing_mut().interact_size = vec2(26., 23.);
                    ever_dirty |= channel(ui, r, 0, &mut b, &mut selected);
                },
            );
        };
        let click = |p, pressed| Event::PointerButton {
            pos: p,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        // Use genuine pointer / keyboard events. Gain is the first number box.
        frame(vec![]);
        let hs = r.min + vec2(18., 181.);
        frame(vec![Event::PointerMoved(hs), click(hs, true)]);
        frame(vec![click(hs, false)]);
        let gain = r.min + vec2(38., 215.);
        frame(vec![Event::PointerMoved(gain), click(gain, true)]);
        frame(vec![click(gain, false)]);
        frame(vec![Event::Text("-7.5".into())]);
        frame(vec![Event::Key {
            key: Key::Enter,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::NONE,
        }]);
        assert_eq!(selected, Some(0));
        assert!(ever_dirty);
        assert_eq!(b.filter_type, FilterType::HighShelf);
        assert_eq!(b.gain, -7.5);
        assert_eq!(b.frequency, k17::DEFAULTS[0]);
        assert_eq!(b.q_value, 1.);
    }

    #[test]
    fn slider_and_resize_properties() {
        for height in [1, 33, 178, 201, 400] {
            let mut last = 12.;
            for y in -1..=height + 1 {
                let v = level(y as f32, height as f32);
                assert!((-24.0..=12.).contains(&v) && v <= last);
                last = v;
            }
        }
        for i in 0..=32 {
            for j in 0..=32 {
                let mut b = vec![];
                resize(&mut b, i);
                b[0].gain = 1.;
                let old = b.clone();
                resize(&mut b, j);
                let kept = b.len().min(old.len());
                assert_eq!(&b[..kept], &old[..kept]);
                assert_eq!(b.len(), j.clamp(1, 31));
            }
        }
    }
}

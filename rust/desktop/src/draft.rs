//! Session-only edits. Never stores a device handle, target slot or command.
use crate::{eq_curve, theme::*};
use eframe::egui::{self, Button, Key, Modifiers, RichText, Ui};
use egui_phosphor::regular as icons;
use fiio_control_rs::protocol::{FilterType, PeqBand};
use std::collections::VecDeque;

type Bands = Vec<PeqBand>;
const LIMIT: usize = 64;
#[derive(Default)]
struct Stack {
    past: VecDeque<Bands>,
    future: Vec<Bands>,
}
impl Stack {
    fn push(&mut self, before: &[PeqBand]) {
        if self.past.len() == LIMIT {
            self.past.pop_front();
        }
        self.past.push_back(before.to_vec());
        self.future.clear();
    }
    fn step(&mut self, current: &mut Bands, redo: bool) -> bool {
        if redo {
            let Some(next) = self.future.pop() else {
                return false;
            };
            self.past.push_back(std::mem::replace(current, next));
        } else {
            let Some(prev) = self.past.pop_back() else {
                return false;
            };
            self.future.push(std::mem::replace(current, prev));
        }
        true
    }
}

#[derive(Default)]
pub struct History {
    active: usize,
    stacks: [Stack; 2],
    other: Bands,
    clean: Option<Bands>,
    dragging: bool,
    pub expanded: bool,
}
impl History {
    pub fn begin(&mut self, current: &[PeqBand], dirty: bool) {
        if self.other.is_empty() && !current.is_empty() {
            self.other = current.to_vec();
            self.clean = (!dirty).then(|| current.to_vec());
        }
    }
    pub fn side(&self) -> &'static str {
        if self.active == 0 {
            "A"
        } else {
            "B"
        }
    }
    pub fn rebase(&mut self, actual: &[PeqBand]) {
        self.clean = Some(actual.to_vec());
        self.dragging = false;
    }
    pub fn reference(&self, current: &[PeqBand]) -> Option<&[PeqBand]> {
        (!self.other.is_empty() && self.other != current).then_some(&self.other)
    }
    pub fn import(&mut self, before: &[PeqBand], dirty: bool, after: &[PeqBand]) {
        self.begin(before, dirty);
        self.dragging = false;
        self.record(before, after, false);
    }
    pub fn record(&mut self, before: &[PeqBand], after: &[PeqBand], held: bool) {
        if before != after && !before.is_empty() && !self.dragging {
            self.stacks[self.active].push(before);
            self.dragging = held;
        }
        self.dragging &= held;
    }
    pub fn dirty(&self, current: &[PeqBand]) -> bool {
        self.clean.as_deref() != Some(current)
    }
    fn switch(&mut self, current: &mut Bands) {
        std::mem::swap(&mut self.other, current);
        self.active = 1 - self.active;
        self.dragging = false;
    }
    fn copy(&mut self, current: &[PeqBand]) {
        if self.other != current {
            self.stacks[1 - self.active].push(&self.other);
            self.other = current.to_vec()
        }
    }
    pub fn toolbar(&mut self, ui: &mut Ui, current: &mut Bands) -> bool {
        let mut changed = false;
        ui.spacing_mut().item_spacing.x = 5.;
        ui.spacing_mut().button_padding = egui::vec2(8., 4.);
        ui.spacing_mut().interact_size = egui::vec2(30., 28.);
        for (i, name) in ["A", "B"].iter().enumerate() {
            let active = i == self.active;
            if ui
                .add(
                    Button::new(RichText::new(*name).strong().color(if active {
                        TEXT
                    } else {
                        BLUE
                    }))
                    .fill(if active { RED } else { CARD3 })
                    .min_size(egui::vec2(34., 28.)),
                )
                .on_hover_text("切换当前草稿，蓝色虚线显示另一份曲线。仅本次编辑有效，不写设备。")
                .clicked()
                && !active
            {
                self.switch(current);
                changed = true;
            }
        }
        let different = self.other != *current;
        if ui
            .add_enabled(
                different,
                Button::new(if self.active == 0 {
                    "A → B"
                } else {
                    "B → A"
                }),
            )
            .on_hover_text("用当前草稿覆盖另一份，可切换到另一侧撤销")
            .on_disabled_hover_text("两份草稿相同")
            .clicked()
        {
            self.copy(current)
        }
        ui.separator();
        let stack = &mut self.stacks[self.active];
        let key = ui.is_enabled()
            && ui.memory(|m| m.focused().is_none())
            && !ui.input(|i| i.pointer.any_down());
        let (undo, redo) = if key {
            ui.input_mut(|i| {
                let redo = i.consume_key(Modifiers::COMMAND | Modifiers::SHIFT, Key::Z)
                    || i.consume_key(Modifiers::COMMAND, Key::Y);
                (!redo && i.consume_key(Modifiers::COMMAND, Key::Z), redo)
            })
        } else {
            (false, false)
        };
        for (next, icon, help, enabled, pressed) in [
            (
                false,
                icons::ARROW_U_UP_LEFT,
                "撤销  Ctrl+Z",
                !stack.past.is_empty(),
                undo,
            ),
            (
                true,
                icons::ARROW_U_UP_RIGHT,
                "重做  Ctrl+Y",
                !stack.future.is_empty(),
                redo,
            ),
        ] {
            if ui
                .add_enabled(enabled, Button::new(RichText::new(icon).size(18.)))
                .on_hover_text(help)
                .on_disabled_hover_text(help)
                .clicked()
                || pressed
            {
                changed |= stack.step(current, next);
                self.dragging = false;
            }
        }
        if ui
            .button(
                RichText::new(if self.expanded {
                    icons::ARROWS_IN
                } else {
                    icons::ARROWS_OUT
                })
                .size(17.),
            )
            .on_hover_text("放大或还原曲线")
            .clicked()
        {
            self.expanded = !self.expanded;
        }
        changed
    }
}

/// Equalizer APO shelf types LSC and HSC specify center frequency and Q.
fn apo(bands: &[PeqBand], peak: eq_curve::PeakAnalysis) -> Option<String> {
    use std::fmt::Write;
    let mut text = format!("Preamp: {:.1} dB\r\n", peak.preamp_db);
    for (i, b) in bands.iter().enumerate() {
        let kind = match b.filter_type {
            FilterType::Peak => "PK",
            FilterType::LowShelf => "LSC",
            FilterType::HighShelf => "HSC",
            _ => return None,
        };
        write!(
            &mut text,
            "Filter {}: ON {} Fc {} Hz Gain {} dB Q {}\r\n",
            i + 1,
            kind,
            b.frequency,
            b.gain,
            b.q_value
        )
        .ok()?;
    }
    Some(text)
}
pub fn analysis_bar(ui: &mut Ui, bands: &[PeqBand], side: Option<&str>) -> bool {
    let Some(peak) = eq_curve::analyze(ui, bands) else {
        ui.colored_label(AMBER, "参数超出 K17 范围，无法计算前级");
        return false;
    };
    let mut copied = false;
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 9.;
        ui.spacing_mut().button_padding = egui::vec2(8., 3.);
        ui.spacing_mut().interact_size.y = 26.;
        ui.label(RichText::new(icons::CHART_LINE).size(18.).color(MUTED));
        ui.label(label("合成峰值"));
        ui.label(
            RichText::new(format!("{:+.1} dB", peak.peak_db))
                .color(TEXT)
                .strong(),
        );
        if peak.peak_db != 0. {
            ui.label(label(&format!("@ {:.1} Hz", peak.peak_hz)));
        }
        ui.separator();
        ui.label(label("建议前级"));
        ui.label(
            RichText::new(format!("{:.1} dB", peak.preamp_db))
                .strong()
                .color(if peak.preamp_db < 0. { AMBER } else { GREEN }),
        )
        .on_hover_text("按 48 kHz 合成频响估算衰减量，未应用到 K17。不能保证消除瞬态削波。");
        if ui.available_size_before_wrap().x > 335. {
            if let Some(name) = side {
                ui.separator();
                ui.colored_label(RED2, format!("━  {name} 当前"));
                ui.colored_label(
                    BLUE,
                    if name == "A" {
                        "┄  B 参考"
                    } else {
                        "┄  A 参考"
                    },
                );
            }
        }
        if ui.available_size_before_wrap().x > 275. {
            ui.label(label("48 kHz 估算 · 未应用"));
        }
        if ui.available_size_before_wrap().x > 130. {
            ui.add_space(ui.available_size_before_wrap().x - 119.);
        }
        if ui
            .button(format!("{}  复制 APO", icons::CLIPBOARD_TEXT))
            .on_hover_text("复制当前草稿和建议前级为 Equalizer APO 配置。避免电脑与 K17 重复均衡。")
            .clicked()
        {
            if let Some(text) = apo(bands, peak) {
                ui.ctx().copy_text(text);
                copied = true;
            }
        }
    });
    copied
}

#[cfg(test)]
mod tests {
    use super::*;
    fn flat(n: usize) -> Bands {
        (0..n).map(fiio_control_rs::k17::flat).collect()
    }
    #[test]
    fn sides_have_independent_undo_and_copy_is_reversible() {
        for n in 1..=31 {
            let mut h = History::default();
            let mut a = flat(n);
            let b = flat(32 - n);
            h.import(&a, false, &b);
            a.clone_from(&b);
            h.switch(&mut a);
            assert_eq!(a, flat(n));
            assert!(!h.dirty(&a));
            assert!(!h.stacks[1].step(&mut a, false));
            h.copy(&a);
            h.switch(&mut a);
            if n != 16 {
                assert!(h.stacks[0].step(&mut a, false));
                assert_eq!(a, b);
            }
            assert_eq!(h.other, flat(n));
        }
    }
    #[test]
    fn drag_is_atomic_and_a_new_edit_invalidates_redo() {
        let mut h = History::default();
        let mut b = flat(1);
        h.begin(&b, false);
        for i in 1..101 {
            let prev = b.clone();
            b[0].gain = i as f64 / 10.;
            h.record(&prev, &b, true);
        }
        h.record(&b, &b, false);
        assert_eq!(h.stacks[0].past.len(), 1);
        assert!(h.stacks[0].step(&mut b, false));
        assert_eq!(b, flat(1));
        assert!(h.stacks[0].step(&mut b, true));
        assert_eq!(b[0].gain, 10.);
        assert!(h.stacks[0].step(&mut b, false));
        for i in 1..=100 {
            let prev = b.clone();
            b[0].gain = -(i as f64) / 10.;
            h.record(&prev, &b, false);
        }
        assert!(!h.stacks[0].step(&mut b, true));
        assert_eq!(h.stacks[0].past.len(), LIMIT);
    }
    #[test]
    fn rebase_after_save_preserves_alternative_and_does_not_change_slot_data() {
        let mut h = History::default();
        let old = flat(31);
        let mut draft = flat(9);
        h.import(&old, false, &draft);
        h.rebase(&draft);
        assert!(!h.dirty(&draft));
        h.switch(&mut draft);
        assert!(h.dirty(&draft));
        assert_eq!(draft, old);
        h.switch(&mut draft);
        assert!(!h.dirty(&draft));
    }
    #[test]
    fn keyboard_history_roundtrip() {
        let mut h = History::default();
        let mut draft = flat(12);
        h.import(&flat(31), false, &draft);
        let ctx = egui::Context::default();
        for (key, n) in [(Key::Z, 31), (Key::Y, 12)] {
            let modifiers = Modifiers::COMMAND;
            let event = egui::Event::Key {
                key,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers,
            };
            let _ = ctx.run_ui(
                egui::RawInput {
                    events: vec![event],
                    modifiers,
                    ..Default::default()
                },
                |ui| {
                    ui.horizontal(|ui| {
                        h.toolbar(ui, &mut draft);
                    });
                },
            );
            assert_eq!(draft.len(), n);
        }
    }
    #[test]
    fn apo_retains_shelf_q_and_preamp() {
        let b = vec![
            PeqBand::new(0, 80., 3., 0.71, FilterType::LowShelf),
            PeqBand::new(1, 1200., -2., 1., FilterType::Peak),
            PeqBand::new(2, 9000., 1., 0.9, FilterType::HighShelf),
        ];
        let text = apo(&b, eq_curve::peak_analysis(&b).unwrap()).unwrap();
        assert!(text.starts_with("Preamp: -"));
        assert!(text.contains("ON LSC Fc 80 Hz Gain 3 dB Q 0.71"));
        assert!(text.contains("ON PK Fc 1200 Hz"));
        assert!(text.contains("ON HSC Fc 9000 Hz Gain 1 dB Q 0.9"));
        assert_eq!(text.lines().count(), 4);
    }
}

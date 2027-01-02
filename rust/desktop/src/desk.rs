use crate::{
    app::{Page, StudioApp, ToastKind},
    theme::*,
};
use eframe::egui::{self, RichText};
use fiio_control_rs::{k17::K17, transport::serial::SerialTransport};
#[derive(Clone, Copy)]
pub enum Action {
    Read,
    Select(u8),
    Save,
    ResetSc,
    SaveSc,
    WriteSc,
    Control(usize, u8),
}
fn k17_save_allowed(online: bool, slot: u32, draft_count: usize, baseline_count: usize) -> bool {
    online && (7..=16).contains(&slot) && (1..=31).contains(&draft_count) && baseline_count == 31
}
impl StudioApp {
    pub fn can_save_k17(&self) -> bool {
        self.k17
            && self.busy.is_none()
            && self.bands_dirty
            && k17_save_allowed(
                self.online,
                self.peq_pre,
                self.bands.len(),
                self.original.len(),
            )
    }
    pub fn serial_job(&mut self, action: Action) {
        if self.busy.is_some() {
            return;
        }
        if matches!(action, Action::Save) && !self.can_save_k17() {
            self.set_toast(
                "请连接并读回自定义槽，编辑有效草稿后再保存",
                ToastKind::Error,
            );
            return;
        }
        let port = self.serial_port.trim().to_owned();
        let baud = self.serial_baud;
        if !matches!(action, Action::Read)
            && self.transport_desc != format!("{port} · {baud} bps · Restmoment")
        {
            self.set_toast("串口参数有变更，请重新连接", ToastKind::Error);
            return;
        }
        if matches!(action, Action::Read) {
            self.transport_desc = format!("{port} · {baud} bps · Restmoment");
        }
        let id = self.peq_pre as u8;
        let bands = self.bands.clone();
        let old = self.original.clone();
        self.background(move || {
            let result = (|| {
                if port.is_empty() {
                    return Err(fiio_control_rs::Error::Invalid(
                        "请在设置中选择 K17 串口".into(),
                    ));
                }
                let mut d = K17(Box::new(SerialTransport::open(&port, baud)?));
                match action {
                    Action::Read => d.read(),
                    Action::Select(next) => d.select(id, next),
                    Action::Save => d.save(id, &bands, &old).map(|b| (id, b)),
                    _ => unreachable!(),
                }
            })();
            Box::new(move |a| match result {
                Ok((slot, actual)) => {
                    a.online = true;
                    a.last_product = a.product.clone();
                    a.peq_pre = slot.into();
                    a.peq_switch = slot != 17;
                    a.lab
                        .curves
                        .insert(format!("{}:{slot}", a.serial_port), actual.clone());
                    a.original = actual.clone();
                    if let Some(i) = slot.checked_sub(7).filter(|v| *v < 10) {
                        if matches!(action, Action::Save) {
                            a.counts[i as usize] = bands.len()
                        }
                    }
                    if matches!(action, Action::Select(_))
                        && (a.bands_dirty || a.history.reference(&a.bands).is_some())
                    {
                        // The previous slot's clean snapshot is no longer a device baseline.
                        a.history.rebase(&actual);
                        a.bands_dirty = a.history.dirty(&a.bands);
                    } else {
                        a.bands = actual;

                        if (7..=16).contains(&slot) {
                            let n = a.counts[(slot - 7) as usize].clamp(1, 31);
                            if a.bands[n..].iter().all(|b| b.gain == 0.) {
                                a.bands.truncate(n)
                            }
                        }
                        if matches!(action, Action::Save) {
                            a.history.rebase(&a.bands);
                        } else {
                            a.history = Default::default();
                        }
                        a.bands_dirty = false;
                        a.selected_band = None;
                        a.drag_band = None;
                    }
                    a.target = slot;
                    a.set_toast(
                        if matches!(action, Action::Read) {
                            "已读取 K17 · 31 段"
                        } else {
                            "设备回读一致"
                        },
                        ToastKind::Ok,
                    )
                }
                Err(e) => {
                    a.online = false;
                    a.set_toast(format!("串口失败，请重读 · {e}"), ToastKind::Error)
                }
            })
        });
    }
    pub(crate) fn slot(&self, id: u8) -> String {
        match id {
            0..=6 => {
                ["爵士", "摇滚", "节奏布鲁斯", "嘻哈", "流行", "舞曲", "古典"][id as usize].into()
            }
            7..=16 => self.names[(id - 7) as usize].clone(),
            _ => "关闭均衡器".into(),
        }
    }
    pub fn selector(&mut self, ui: &mut egui::Ui) {
        card().show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal_wrapped(|ui| {
                ui.label(title("设备均衡器"));
                if self.online {
                    chip(ui, &self.slot(self.peq_pre as u8), GREEN)
                } else {
                    chip(ui, "未读取", AMBER)
                }
                egui::ComboBox::from_id_salt("k17-presets")
                    .width(155.)
                    .selected_text(self.slot(self.target))
                    .show_ui(ui, |ui| {
                        for n in 0..=17 {
                            let label = self.slot(n);
                            ui.horizontal(|ui| {
                                let clicked =
                                    ui.selectable_label(self.target == n, label).clicked();
                                self.preview_slot(ui, n);
                                if clicked {
                                    self.target = n;
                                    ui.close();
                                }
                            });
                        }
                    });
                if ui
                    .add_enabled(
                        self.online && self.target as u32 != self.peq_pre,
                        primary_button("切换"),
                    )
                    .clicked()
                {
                    self.pending = Some(Action::Select(self.target))
                }
                if ui.add(ghost_button("重读")).clicked() {
                    self.pending = Some(Action::Read)
                }
                if ui.add(ghost_button("命名")).clicked() {
                    self.page = Page::Presets
                }
            });
            ui.add_space(6.);
            ui.label(label(if self.bands_dirty {
                "切换预设将保留编辑草稿。重读会替换草稿。"
            } else {
                "选择自定义槽后可写入曲线。名称保存在本机。"
            }));
        });
    }
    pub fn library(&mut self, ui: &mut egui::Ui) {
        self.selector(ui);
        ui.add_space(12.);
        card().show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(title("自定义均衡器"));
            ui.label(label(
                "直接修改名称，关闭时自动保存。设备屏幕仍使用原槽号。",
            ));
            for i in 0..10 {
                ui.horizontal_wrapped(|ui| {
                    ui.label(format!("{:02}", i + 1));
                    let edit = ui.add(
                        egui::TextEdit::singleline(&mut self.names[i])
                            .desired_width((ui.available_width() - 405.).clamp(112., 300.))
                            .char_limit(24),
                    );
                    if edit.lost_focus()
                        && (self.names[i].trim().is_empty()
                            || self
                                .names
                                .iter()
                                .enumerate()
                                .any(|(k, v)| k != i && v.trim() == self.names[i].trim()))
                    {
                        self.names[i] = format!("自定义 {:02}", i + 1);
                    }
                    ui.label(format!("{} 段", self.counts[i]));
                    self.preview_slot(ui, i as u8 + 7);
                    let n = i as u8 + 7;
                    if self.online && self.peq_pre == n as u32 {
                        if ui.add(primary_button("编辑当前")).clicked() {
                            self.page = Page::Equalizer
                        }
                    } else if ui
                        .add_enabled(
                            self.online && self.peq_pre != n as u32,
                            ghost_button("切换到此预设"),
                        )
                        .clicked()
                    {
                        self.pending = Some(Action::Select(n))
                    }
                });
            }
        });
    }
    pub fn tiles(&mut self, ui: &mut egui::Ui) {
        use egui_phosphor::regular as icon;

        self.selector(ui);
        let wide = ui.available_width() >= 810.;
        let columns = if ui.available_width() >= 600. { 3 } else { 2 };
        let shortcuts = [
            (icon::SLIDERS_HORIZONTAL, "工作模式", "输入源与音量"),
            (icon::PLAY_CIRCLE, "本地播放", "曲目与播放控制"),
            (icon::DATABASE, "多媒体服务", "网络媒体与存储"),
            (icon::FADERS, "均衡器", "频响与滤波参数"),
            (icon::GEAR_SIX, "连接与设置", "串口与操作偏好"),
            (icon::SQUARES_FOUR, "桌面组件", "置顶迷你控制窗"),
        ];
        ui.add_space(if wide { 10. } else { 2. });
        ui.horizontal_wrapped(|ui| {
            ui.label(title("快捷操作"));
            if wide {
                ui.label(label("局域网控制音量与播放，串口读写均衡器。"));
            }
        });
        for row in shortcuts.chunks(columns) {
            ui.columns(columns, |cols| {
                for (u, &(symbol, name, hint)) in cols.iter_mut().zip(row) {
                    u.spacing_mut().button_padding.x = if wide { 18. } else { 10. };
                    let mut text = egui::text::LayoutJob::default();
                    text.append(
                        name,
                        0.,
                        egui::TextFormat::simple(egui::FontId::proportional(15.), TEXT),
                    );
                    if wide {
                        text.append(
                            &format!("\n{hint}"),
                            0.,
                            egui::TextFormat::simple(egui::FontId::proportional(12.5), MUTED),
                        );
                    }
                    let button = egui::Button::new(text)
                        .left_text(
                            RichText::new(symbol)
                                .size(if wide { 25. } else { 21. })
                                .color(RED2),
                        )
                        .right_text(RichText::new(icon::CARET_RIGHT).size(15.).color(DIM))
                        .corner_radius(11);
                    let response =
                        u.add_sized([u.available_width(), if wide { 82. } else { 54. }], button);
                    if response.on_hover_text(hint).clicked() {
                        match name {
                            "均衡器" => self.page = Page::Equalizer,
                            "连接与设置" => self.page = Page::Settings,
                            "桌面组件" => {
                                self.remote.start(u.ctx(), "工作模式");
                                self.compact(u.ctx(), true)
                            }
                            _ => {
                                self.page = Page::Remote;
                                self.remote.start(u.ctx(), name)
                            }
                        }
                    }
                }
            });
        }
    }
    fn compact(&mut self, ctx: &egui::Context, on: bool) {
        use egui::ViewportCommand::*;
        self.mini = on;
        ctx.send_viewport_cmd(MinInnerSize(if on {
            egui::vec2(340., 420.)
        } else {
            egui::vec2(940., 650.)
        }));
        ctx.send_viewport_cmd(InnerSize(if on {
            egui::vec2(390., 690.)
        } else {
            egui::vec2(1280., 850.)
        }));
        ctx.send_viewport_cmd(WindowLevel(if on {
            egui::WindowLevel::AlwaysOnTop
        } else {
            egui::WindowLevel::Normal
        }));
    }
    pub fn widget(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.label(title("K17"));
            if ui.button("返回主窗口").clicked() {
                self.compact(ui.ctx(), false)
            }
        });
        egui::ScrollArea::vertical().show(ui, |ui| self.remote.ui(ui));
    }
    pub fn confirm(&mut self, ctx: &egui::Context) {
        let Some(action) = self.pending else { return };
        if self.busy.is_some() {
            return;
        }
        if matches!(action, Action::Save) && !self.can_save_k17() {
            self.pending = None;
            self.set_toast(
                "请连接并读回自定义槽，编辑有效草稿后再保存",
                ToastKind::Error,
            );
            return;
        }
        let msg = match action {
            Action::Select(id) => format!(
                "将设备均衡器切换到「{}」。音色和响度可能变化。",
                self.slot(id)
            ),
            Action::Read => "重新读取设备将替换 A/B 草稿并清空撤销记录。".into(),
            Action::Save => format!(
                "覆盖「{}」的 31 段参数，其中 {} 段归零。中断可能仅写入部分频段。",
                self.slot(self.peq_pre as u8),
                31 - self.bands.len()
            ),
            Action::ResetSc => "重置当前设备预设，现有内容将丢失。".into(),
            Action::Control(i, v) => format!(
                "写入{} = {v} 并回读。",
                ["音量上限", "输出模式", "滤波模式"][i]
            ),
            _ => "覆盖设备参数并回读。".into(),
        };
        let category = match action {
            Action::Select(_) => 1,
            Action::Read => 2,
            Action::Save | Action::SaveSc | Action::WriteSc => 3,
            Action::ResetSc => 4,
            Action::Control(..) => 5,
        };
        let mut apply = !self.remote.prefs.ask[category]
            || (matches!(action, Action::Read)
                && !self.bands_dirty
                && self.history.reference(&self.bands).is_none());
        if !apply {
            egui::Modal::new("confirm".into()).show(ctx, |ui| {
                ui.set_max_width(420.);
                ui.heading("确认设备操作");
                ui.label(msg);
                ui.checkbox(&mut self.skip, "此类操作以后不再提示");
                ui.horizontal(|ui| {
                    if ui.button("取消").clicked() {
                        self.pending = None;
                        self.skip = false
                    }
                    if ui.add(primary_button("确认")).clicked() {
                        self.remote.prefs.ask[category] = !self.skip;
                        self.skip = false;
                        apply = true
                    }
                });
            });
        }
        if apply {
            self.pending = None;
            match action {
                Action::SaveSc => self.save_preset(),
                Action::ResetSc => self.reset_preset(),
                Action::WriteSc => self.write_bands(),
                Action::Control(i, v) => self.control(i, v),
                _ => self.serial_job(action),
            }
        }
    }
    pub fn preview_slot(&self, ui: &mut egui::Ui, n: u8) {
        if !self.remote.prefs.previews {
            return;
        }
        if n == 17 {
            ui.label(label("旁路"));
            return;
        }
        if let Some(b) = self.lab.curves.get(&format!("{}:{n}", self.serial_port)) {
            crate::studio::spark(ui, &crate::studio::samples(b), 140., 34., BLUE)
                .on_hover_text("该串口最近一次回读的曲线");
        } else {
            ui.add_sized([140., 30.], egui::Label::new(label("尚未读取")));
        }
    }
    pub fn control(&mut self, i: usize, v: u8) {
        let Some(d) = self.device.as_mut() else {
            return;
        };
        let result = match i {
            0 => d
                .get_vol_max()
                .and_then(|_| d.set_vol_max(v))
                .and_then(|_| d.get_vol_max()),
            1 => d
                .get_vol_output()
                .and_then(|_| d.set_vol_output(v))
                .and_then(|_| d.get_vol_output()),
            _ => d
                .get_filter_mode()
                .and_then(|_| d.set_filter_mode(v))
                .and_then(|_| d.get_filter_mode()),
        };
        if result.ok() == Some(v) {
            self.set_toast("回读一致", ToastKind::Ok)
        } else {
            self.set_toast("回读失败", ToastKind::Error)
        }
        self.refresh_all()
    }
}

#[cfg(test)]
mod save_guard_tests {
    use super::*;
    #[test]
    fn only_connected_custom_slots_with_valid_baseline_and_draft_are_writable() {
        for slot in 0..=17 {
            assert_eq!(
                k17_save_allowed(true, slot, 1, 31),
                (7..=16).contains(&slot)
            );
            assert_eq!(
                k17_save_allowed(true, slot, 31, 31),
                (7..=16).contains(&slot)
            );
            assert!(!k17_save_allowed(false, slot, 31, 31));
            assert!(!k17_save_allowed(true, slot, 0, 31));
            assert!(!k17_save_allowed(true, slot, 32, 31));
            assert!(!k17_save_allowed(true, slot, 31, 30));
        }
    }

    #[test]
    fn exhaustive_save_domain() {
        for connected in [true, false] {
            for slot in 0..=18 {
                for n in 0..=32 {
                    for base in 0..=32 {
                        assert_eq!(
                            k17_save_allowed(connected, slot, n, base),
                            connected && slot >= 7 && slot < 17 && n > 0 && n < 32 && base == 31
                        );
                    }
                }
            }
        }
    }
}

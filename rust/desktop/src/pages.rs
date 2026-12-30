//! Page renderers for FIIO Control Studio.

use crate::app::{BackendKind, StudioApp, ToastKind, TransportPref};
use crate::theme::*;
use crate::{desk::Action, eq_curve};
use eframe::egui::{
    self, Align, Align2, Color32, CornerRadius, DragValue, FontId, Frame, Layout, Margin, Pos2,
    Rect, RichText, Sense, Stroke, Vec2,
};
use fiio_control_rs::protocol::{FilterType, PeqBand};

// ---------------------------------------------------------------------------
// Shared widgets
// ---------------------------------------------------------------------------

pub fn toggle_switch(ui: &mut egui::Ui, on: &mut bool) -> egui::Response {
    let (rect, mut resp) = ui.allocate_exact_size(Vec2::new(46.0, 24.0), Sense::click());
    if resp.clicked() {
        *on = !*on;
        resp.mark_changed();
    }
    let t = ui.ctx().animate_bool(resp.id, *on);
    let bg = if t > 0.5 {
        RED
    } else {
        Color32::from_rgb(48, 52, 66)
    };
    ui.painter().rect_filled(rect, CornerRadius::same(12), bg);
    let x = rect.left() + 12.0 + (rect.width() - 24.0) * t;
    ui.painter()
        .circle_filled(Pos2::new(x, rect.center().y), 8.5, Color32::WHITE);
    resp
}

fn draw_texture_fit(painter: &egui::Painter, tex: &egui::TextureHandle, rect: Rect) {
    let size = tex.size_vec2();
    let scale = (rect.width() / size.x).min(rect.height() / size.y);
    let target = Vec2::new(size.x * scale, size.y * scale);
    let r = Rect::from_center_size(rect.center(), target);
    painter.image(
        tex.id(),
        r,
        Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
        Color32::WHITE,
    );
}

fn stat_card(ui: &mut egui::Ui, label_text: &str, value: &str, sub: &str, accent: Color32) {
    card_soft().show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            let (rect, _) = ui.allocate_exact_size(Vec2::new(6.0, 36.0), Sense::hover());
            ui.painter()
                .rect_filled(rect, CornerRadius::same(3), accent);
            ui.add_space(2.0);
            ui.vertical(|ui| {
                ui.label(RichText::new(label_text).size(10.5).color(MUTED));
                ui.add_space(2.0);
                ui.label(RichText::new(value).size(18.0).strong().color(TEXT));
                if !sub.is_empty() {
                    ui.label(RichText::new(sub).size(10.0).color(DIM));
                }
            });
        });
    });
}

fn band_editor(
    ui: &mut egui::Ui,
    bands: &mut Vec<PeqBand>,
    selected: &mut Option<usize>,
    dirty: &mut bool,
    k17: bool,
) {
    ui.horizontal(|ui| {
        ui.add_sized(
            [34.0, 16.0],
            egui::Label::new(RichText::new("#").size(10.5).color(DIM)),
        );
        ui.add_sized(
            [112.0, 16.0],
            egui::Label::new(RichText::new("频率").size(10.5).color(DIM)),
        );
        ui.add_sized(
            [118.0, 16.0],
            egui::Label::new(RichText::new("增益").size(10.5).color(DIM)),
        );
        ui.add_sized(
            [92.0, 16.0],
            egui::Label::new(RichText::new("Q 值").size(10.5).color(DIM)),
        );
        ui.label(RichText::new("滤波类型").size(10.5).color(DIM));
    });
    ui.add_space(2.0);
    let min_gain = if k17 { -24. } else { -12. };
    for i in 0..bands.len() {
        let is_sel = *selected == Some(i);
        let frame = Frame::new()
            .fill(if is_sel {
                Color32::from_rgba_unmultiplied(219, 25, 63, 26)
            } else {
                CARD2
            })
            .stroke(Stroke::new(
                1.0,
                if is_sel { alpha(RED2, 150) } else { LINE_SOFT },
            ))
            .corner_radius(CornerRadius::same(9))
            .inner_margin(Margin::symmetric(10, 5));
        let inner = frame.show(ui, |ui| {
            ui.horizontal(|ui| {
                let idx_text = RichText::new(format!("{:02}", bands[i].position + 1))
                    .size(11.5)
                    .color(if is_sel { RED2 } else { MUTED });
                if ui.selectable_label(is_sel, idx_text).clicked() {
                    *selected = Some(i);
                }
                ui.add_space(4.0);

                let mut f = bands[i].frequency;
                if ui
                    .add(
                        DragValue::new(&mut f)
                            .speed(5.0)
                            .range(if k17 { 19.7..=20600. } else { 20.0..=20000.0 })
                            .suffix(" Hz"),
                    )
                    .changed()
                {
                    bands[i].frequency = (f * 10.).round() / 10.;
                    *dirty = true;
                }

                let mut g = bands[i].gain;
                if ui
                    .add(
                        egui::Slider::new(&mut g, min_gain..=12.0)
                            .show_value(false)
                            .clamping(egui::SliderClamping::Always),
                    )
                    .changed()
                {
                    bands[i].gain = (g * 10.0).round() / 10.0;
                    *dirty = true;
                }
                let mut g2 = bands[i].gain;
                if ui
                    .add(
                        DragValue::new(&mut g2)
                            .speed(0.1)
                            .range(min_gain..=12.0)
                            .suffix(" dB"),
                    )
                    .changed()
                {
                    bands[i].gain = (g2 * 10.0).round() / 10.0;
                    *dirty = true;
                }

                let mut q = bands[i].q_value;
                if ui
                    .add(
                        DragValue::new(&mut q)
                            .speed(0.02)
                            .range(if k17 { 0.4..=128. } else { 0.25..=8.0 })
                            .prefix("Q "),
                    )
                    .changed()
                {
                    bands[i].q_value = (q * 100.0).round() / 100.0;
                    *dirty = true;
                }

                let mut ft = bands[i].filter_type;
                egui::ComboBox::from_id_salt(("filter_type", i))
                    .selected_text(ft.as_str())
                    .width(104.0)
                    .show_ui(ui, |ui| {
                        for t in [
                            FilterType::Peak,
                            FilterType::LowShelf,
                            FilterType::HighShelf,
                            FilterType::BandPass,
                            FilterType::LowPass,
                            FilterType::HighPass,
                        ] {
                            if !k17 || (t as u8) <= 2 {
                                ui.selectable_value(&mut ft, t, t.as_str());
                            }
                        }
                    });
                if ft != bands[i].filter_type {
                    bands[i].filter_type = ft;
                    *dirty = true;
                }
            });
        });
        if inner.response.interact(Sense::click()).clicked() {
            *selected = Some(i);
        }
        ui.add_space(1.0);
    }
}

fn curve_header(ui: &mut egui::Ui, heading: &str, hint: &str) {
    ui.horizontal(|ui| {
        ui.label(title(heading));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.label(RichText::new(hint).size(10.5).color(DIM));
        });
    });
    ui.add_space(4.0);
}

// ---------------------------------------------------------------------------
// Dashboard
// ---------------------------------------------------------------------------

pub fn dashboard(app: &mut StudioApp, ui: &mut egui::Ui, ctx: &egui::Context) {
    let _ = ctx;
    // Hero card
    card().show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            let left_w = (ui.available_width() - 360.0).max(360.0);
            ui.allocate_ui_with_layout(
                Vec2::new(left_w, 214.0),
                Layout::top_down(Align::Min),
                |ui| {
                    ui.add_space(4.0);
                    let (status_text, status_color) = if !app.online {
                        ("等待设备响应", AMBER)
                    } else {
                        match app.backend {
                            BackendKind::Real => ("● 已连接 · 真实设备", GREEN),
                            BackendKind::Mock => ("● 模拟演示 · 无需硬件", AMBER),
                        }
                    };
                    ui.label(RichText::new(status_text).size(11.5).color(status_color));
                    ui.add_space(8.0);
                    ui.label(
                        RichText::new(app.product.clone())
                            .size(34.0)
                            .strong()
                            .color(TEXT),
                    );
                    ui.add_space(2.0);
                    ui.label(
                        RichText::new(app.transport_desc.clone())
                            .size(12.5)
                            .color(MUTED),
                    );
                    ui.add_space(14.0);
                    ui.horizontal(|ui| {
                        if !app.k17 {
                            chip(ui, &format!("固件 {}", app.firmware), TEXT2);
                        }
                        chip(ui, &format!("{} 段 PEQ", app.peq_count), RED2);
                        if let Some(v) = app.vol_max {
                            chip(ui, &format!("最大音量 {v}"), BLUE);
                        }
                    });
                    ui.add_space(16.0);
                    ui.horizontal(|ui| {
                        if ui.add(primary_button("打开均衡器")).clicked() {
                            app.page = crate::app::Page::Equalizer;
                        }
                        if ui.add(ghost_button("自动补偿 · AutoEQ")).clicked() {
                            app.page = crate::app::Page::AutoEq;
                        }
                        if ui.add(ghost_button("预设管理")).clicked() {
                            app.page = crate::app::Page::Presets;
                        }
                    });
                },
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let (rect, _) = ui.allocate_exact_size(Vec2::new(360.0, 214.0), Sense::hover());
                if let Some(tex) = &app.tex_k17 {
                    draw_texture_fit(&ui.painter_at(rect), tex, rect.shrink(14.0));
                } else if let Some(tex) = &app.tex_k17_r2r {
                    draw_texture_fit(&ui.painter_at(rect), tex, rect.shrink(14.0));
                } else {
                    ui.painter().text(
                        rect.center(),
                        Align2::CENTER_CENTER,
                        "FIIO",
                        FontId::proportional(40.0),
                        alpha(TEXT, 30),
                    );
                }
            });
        });
    });

    ui.add_space(14.0);

    if app.k17 {
        app.tiles(ui);
        return;
    }
    card().show(ui, |ui| {
        for (i, (name, current)) in [
            ("音量上限", &mut app.vol_max),
            ("输出模式", &mut app.vol_output),
            ("滤波模式", &mut app.filter_mode),
        ]
        .into_iter()
        .enumerate()
        {
            if let Some(v) = current {
                ui.horizontal(|ui| {
                    ui.label(name);
                    ui.add(DragValue::new(v).range(if i == 0 { 0..=120 } else { 0..=7 }));
                    if ui.button("确认写入").clicked() {
                        app.pending = Some(Action::Control(i, *v))
                    }
                });
            }
        }
    });
    // Stat cards
    ui.columns(4, |cols| {
        stat_card(
            &mut cols[0],
            "PEQ 开关",
            if app.peq_switch {
                "已开启"
            } else {
                "已关闭"
            },
            "PEQ_SWITCH · 26",
            if app.peq_switch { GREEN } else { DIM },
        );
        stat_card(
            &mut cols[1],
            "全局增益",
            &format!("{:+.1} dB", app.global_gain),
            "GLOBAL_GAIN · 23",
            RED2,
        );
        stat_card(
            &mut cols[2],
            "PEQ 段数",
            &format!("{} 段", app.peq_count),
            "PEQ_COUNT · 24",
            BLUE,
        );
        stat_card(
            &mut cols[3],
            "当前预设",
            &app.preset_id
                .map(|id| format!("预设 {id}"))
                .unwrap_or_else(|| "—".into()),
            "PEQ_PRE_V2 · 96",
            AMBER,
        );
    });

    let mut toggle_now = None;

    ui.add_space(14.0);

    // Quick controls
    card().show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.label(title("快捷控制"));
        ui.add_space(2.0);
        ui.label(label("修改后会自动写入设备，也可以进入均衡器页面细调。"));
        ui.add_space(10.0);
        ui.horizontal(|ui| {
            ui.label(RichText::new("PEQ 开关").size(13.0).color(TEXT2));
            ui.add_space(6.0);
            let resp = toggle_switch(ui, &mut app.peq_switch);
            if resp.changed() {
                toggle_now = Some(app.peq_switch);
            }
            ui.add_space(4.0);
            ui.label(
                RichText::new(if app.peq_switch { "ON" } else { "OFF" })
                    .size(11.5)
                    .color(if app.peq_switch { GREEN } else { MUTED }),
            );

            ui.add_space(26.0);
            ui.label(RichText::new("全局增益").size(13.0).color(TEXT2));
            let mut gain = app.global_gain;
            let s = ui.add(
                egui::Slider::new(&mut gain, -12.0..=12.0)
                    .suffix(" dB")
                    .fixed_decimals(1),
            );
            if s.changed() {
                app.global_gain = (gain * 10.0).round() / 10.0;
            }
            if ui.add(ghost_button("写入增益")).clicked() {
                let v = (app.global_gain * 10.0).round() / 10.0;
                let res = match app.device.as_mut() {
                    Some(dev) => dev
                        .get_global_gain()
                        .and_then(|_| dev.set_global_gain(v))
                        .and_then(|_| dev.get_global_gain())
                        .map_err(|e| e.to_string())
                        .and_then(|got| {
                            if (got - v).abs() < 0.05 {
                                Ok(())
                            } else {
                                Err("回读不符".into())
                            }
                        }),
                    None => Err("没有连接设备".to_string()),
                };
                match res {
                    Ok(()) => {
                        app.set_toast(format!("全局增益已写入 {v:+.1} dB"), ToastKind::Ok);
                        app.refresh_all();
                    }
                    Err(e) => app.set_toast(format!("设置增益失败: {e}"), ToastKind::Error),
                }
            }
        });
    });

    if let Some(on) = toggle_now {
        let res = match app.device.as_mut() {
            Some(dev) => dev
                .get_peq_switch()
                .and_then(|_| dev.set_peq_switch(on))
                .and_then(|_| dev.get_peq_switch())
                .map_err(|e| e.to_string())
                .and_then(|got| {
                    if got == on {
                        Ok(())
                    } else {
                        Err("回读不符".into())
                    }
                }),
            None => Err("没有连接设备".to_string()),
        };
        match res {
            Ok(()) => {
                app.set_toast(
                    format!("PEQ 已{}", if on { "开启" } else { "关闭" }),
                    ToastKind::Ok,
                );
                app.refresh_all();
            }
            Err(e) => app.set_toast(format!("切换 PEQ 失败: {e}"), ToastKind::Error),
        }
    }

    ui.add_space(14.0);

    // Device info + protocol hint
    ui.columns(2, |cols| {
        card().show(&mut cols[0], |ui| {
            ui.set_width(ui.available_width());
            ui.label(title("设备信息"));
            ui.add_space(8.0);
            let rows = [
                ("设备型号", app.product.clone()),
                ("连接方式", app.transport_desc.clone()),
                ("固件版本", app.firmware.clone()),
                ("PEQ 段数", format!("{} 段", app.peq_count)),
                ("最大音量", app.vol_max.map(|v| v.to_string()).unwrap_or_else(|| "—".into())),
                ("输出模式", app.vol_output.map(|v| v.to_string()).unwrap_or_else(|| "—".into())),
                ("滤波模式", app.filter_mode.map(|v| v.to_string()).unwrap_or_else(|| "—".into())),
            ];
            for (k, v) in rows {
                ui.horizontal(|ui| {
                    ui.add_sized([96.0, 18.0], egui::Label::new(RichText::new(k).size(12.0).color(MUTED)));
                    ui.label(RichText::new(v).size(12.5).color(TEXT2));
                });
            }
        });
        card().show(&mut cols[1], |ui| {
            ui.set_width(ui.available_width());
            ui.label(title("协议引擎"));
            ui.add_space(8.0);
            ui.label(
                RichText::new(
                    "本界面由 Rust 原生重写：SC / Gigawit 帧协议、CRC-8、PEQ V1/V2 编解码、USB HID 与串口传输全部在本进程内运行，不再依赖浏览器 WebHID。",
                )
                .size(12.5)
                .color(TEXT2),
            );
            ui.add_space(10.0);
            let items = [
                ("帧格式", "head · start · seq16 · cmd · len · payload · crc8 · 0xEE"),
                ("均衡器", "10 段参数 PEQ + PEQ V2 预设 / 子预设"),
                ("传输", "Windows USB-HID（SetupAPI）· 串口 57600 · 内存模拟器"),
                ("AutoEQ", "调用 autoeq.app 生成均衡器草稿"),
            ];
            for (k, v) in items {
                ui.horizontal(|ui| {
                    ui.add_sized([64.0, 18.0], egui::Label::new(RichText::new(k).size(11.5).color(DIM)));
                    ui.label(RichText::new(v).size(11.5).color(MUTED));
                });
            }
            ui.add_space(8.0);
            if ui.add(ghost_button("查看连接设置")).clicked() {
                app.page = crate::app::Page::Settings;
            }
        });
    });
}

// ---------------------------------------------------------------------------
// Equalizer
// ---------------------------------------------------------------------------

pub fn equalizer(app: &mut StudioApp, ui: &mut egui::Ui) {
    if app.k17 {
        app.editor(ui)
    } else {
        let mut toggle_now: Option<bool> = None;
        let mut apply_gain = false;
        let mut read_now = false;
        let mut write_now = false;

        card().show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.label(RichText::new("PEQ 开关").size(13.0).color(TEXT2));
                if toggle_switch(ui, &mut app.peq_switch).changed() {
                    toggle_now = Some(app.peq_switch);
                }
                ui.add_space(4.0);
                ui.label(
                    RichText::new(if app.peq_switch { "ON" } else { "OFF" })
                        .size(11.5)
                        .color(if app.peq_switch { GREEN } else { MUTED }),
                );

                ui.add_space(22.0);
                ui.label(RichText::new("全局增益").size(13.0).color(TEXT2));
                let mut gain = app.global_gain;
                if ui
                    .add(
                        egui::Slider::new(&mut gain, -12.0..=12.0)
                            .suffix(" dB")
                            .fixed_decimals(1),
                    )
                    .changed()
                {
                    app.global_gain = (gain * 10.0).round() / 10.0;
                }
                if ui.add(ghost_button("写入增益")).clicked() {
                    apply_gain = true;
                }

                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui.add(primary_button("写入设备")).clicked() {
                        write_now = true;
                    }
                    if ui.add(ghost_button("读取设备")).clicked() {
                        read_now = true;
                    }
                });
            });
        });

        if let Some(on) = toggle_now {
            let res = match app.device.as_mut() {
                Some(dev) => dev
                    .get_peq_switch()
                    .and_then(|_| dev.set_peq_switch(on))
                    .and_then(|_| dev.get_peq_switch())
                    .map_err(|e| e.to_string())
                    .and_then(|got| {
                        if got == on {
                            Ok(())
                        } else {
                            Err("回读不符".into())
                        }
                    }),
                None => Err("没有连接设备".to_string()),
            };
            match res {
                Ok(()) => {
                    app.set_toast(
                        format!("PEQ 已{}", if on { "开启" } else { "关闭" }),
                        ToastKind::Ok,
                    );
                    app.refresh_all();
                }
                Err(e) => app.set_toast(format!("切换 PEQ 失败: {e}"), ToastKind::Error),
            }
        }
        if apply_gain {
            let v = (app.global_gain * 10.0).round() / 10.0;
            let res = match app.device.as_mut() {
                Some(dev) => dev
                    .get_global_gain()
                    .and_then(|_| dev.set_global_gain(v))
                    .and_then(|_| dev.get_global_gain())
                    .map_err(|e| e.to_string())
                    .and_then(|got| {
                        if (got - v).abs() < 0.05 {
                            Ok(())
                        } else {
                            Err("回读不符".into())
                        }
                    }),
                None => Err("没有连接设备".to_string()),
            };
            match res {
                Ok(()) => {
                    app.set_toast(format!("全局增益已写入 {v:+.1} dB"), ToastKind::Ok);
                    app.refresh_all();
                }
                Err(e) => app.set_toast(format!("设置增益失败: {e}"), ToastKind::Error),
            }
        }
        if read_now {
            app.refresh_all();
            app.set_toast("已从设备重新读取 PEQ", ToastKind::Ok);
        }
        if write_now {
            app.pending = Some(if app.k17 {
                Action::Save
            } else {
                Action::WriteSc
            });
        }

        ui.add_space(14.0);
    }
    // Curve
    card().show(ui, |ui| {
        ui.set_width(ui.available_width());
        curve_header(ui, "频率响应曲线", "拖动圆点：上下改增益，左右改频率");
        let offset = app.global_gain;
        let changed = eq_curve::draw(
            ui,
            &mut app.bands,
            &mut app.selected_band,
            &mut app.drag_band,
            offset,
            260.0,
        );
        if changed {
            app.bands_dirty = true;
        }
        if app.bands_dirty {
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.label(RichText::new("● 有未写入的修改").size(11.5).color(AMBER));
                if app.k17 {
                    ui.label(label(if app.can_save_k17() {
                        "使用上方的保存并回读"
                    } else {
                        "先切换自定义槽并成功读取，再保存草稿"
                    }));
                } else if ui.add(primary_button("写入设备")).clicked() {
                    app.pending = Some(Action::WriteSc);
                }
            });
        }
    });

    ui.add_space(14.0);

    // Bands editor
    card().show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            ui.label(title("频段参数"));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.label(
                    RichText::new(format!("设备 PEQ 段数：{}", app.peq_count))
                        .size(11.0)
                        .color(DIM),
                );
            });
        });
        ui.add_space(6.0);
        if app.bands.is_empty() {
            empty_state(
                ui,
                "没有读取到 PEQ 频段",
                "请确认设备已连接，然后点击“读取设备”。",
            );
        } else {
            band_editor(
                ui,
                &mut app.bands,
                &mut app.selected_band,
                &mut app.bands_dirty,
                app.k17,
            );
            ui.add_space(10.0);
            ui.horizontal(|ui| {
                if let Some(i) = app.selected_band {
                    if let Some(b) = app.bands.get(i) {
                        ui.label(
                            RichText::new(format!(
                                "当前选中：第 {} 段 · {:.0} Hz · {:+.1} dB · Q {:.2} · {}",
                                b.position + 1,
                                b.frequency,
                                b.gain,
                                b.q_value,
                                b.filter_type
                            ))
                            .size(11.5)
                            .color(MUTED),
                        );
                    }
                } else {
                    ui.label(
                        RichText::new("点击频段行或曲线控制点可选中频段")
                            .size(11.5)
                            .color(DIM),
                    );
                }
                if !app.k17 {
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui.add(primary_button("写入全部频段")).clicked() {
                            app.pending = Some(Action::WriteSc);
                        }
                    });
                }
            });
        }
    });
}

fn empty_state(ui: &mut egui::Ui, title_text: &str, hint: &str) {
    ui.vertical_centered(|ui| {
        ui.add_space(22.0);
        ui.label(RichText::new(title_text).size(15.0).strong().color(TEXT2));
        ui.add_space(4.0);
        ui.label(RichText::new(hint).size(12.0).color(MUTED));
        ui.add_space(22.0);
    });
}

// ---------------------------------------------------------------------------
// Presets
// ---------------------------------------------------------------------------

pub fn presets(app: &mut StudioApp, ui: &mut egui::Ui) {
    if app.k17 {
        app.library(ui);
        return;
    }
    let mut load_id: Option<u16> = None;
    let mut reload_list = false;
    let mut save_now = false;
    let mut reset_now = false;

    // Preset list
    card().show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            ui.label(title("PEQ V2 预设列表"));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui.add(ghost_button("刷新")).clicked() {
                    reload_list = true;
                }
            });
        });
        ui.add_space(2.0);
        ui.label(label("设备返回的预设编号列表。点击卡片读取对应预设。"));
        ui.add_space(10.0);
        if app.presets.is_empty() {
            ui.label(
                RichText::new("设备没有返回预设列表（可能固件不支持 PEQ V2）。")
                    .size(12.0)
                    .color(MUTED),
            );
        } else {
            ui.horizontal_wrapped(|ui| {
                for id in app.presets.clone() {
                    let selected = app.preset_id == Some(id);
                    let button = egui::Button::new(
                        RichText::new(format!("预设 {id}"))
                            .size(13.0)
                            .strong()
                            .color(if selected { Color32::WHITE } else { TEXT2 }),
                    )
                    .fill(if selected { RED } else { CARD2 })
                    .stroke(Stroke::new(1.0, if selected { RED2 } else { LINE }))
                    .corner_radius(CornerRadius::same(11))
                    .min_size(Vec2::new(98.0, 36.0));
                    if ui.add(button).clicked() {
                        load_id = Some(id);
                    }
                }
            });
        }
    });

    ui.add_space(14.0);

    // Selected preset editor (full width)
    card().show(ui, |ui| {
        ui.set_width(ui.available_width());
        if let Some(id) = app.preset_id {
            ui.horizontal(|ui| {
                ui.label(title(&format!("预设 {id}")));
                ui.add_space(8.0);
                let mut mg = app.preset_master;
                if ui
                    .add(
                        DragValue::new(&mut mg)
                            .speed(0.1)
                            .range(-12.0..=12.0)
                            .suffix(" dB"),
                    )
                    .changed()
                {
                    app.preset_master = (mg * 10.0).round() / 10.0;
                    app.preset_dirty = true;
                }
                ui.label(label("masterGain"));
                ui.add_space(4.0);
                ui.label(
                    RichText::new(format!("总段数 {}", app.preset_total))
                        .size(11.0)
                        .color(DIM),
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui.add(primary_button("保存预设")).clicked() {
                        save_now = true;
                    }
                    if ui.add(warning_button("重置预设")).clicked() {
                        reset_now = true;
                    }
                    if ui.add(ghost_button("重新读取")).clicked() {
                        load_id = Some(id);
                    }
                });
            });
            if let Some(children) = &app.preset_children {
                ui.add_space(2.0);
                ui.label(
                    RichText::new(format!(
                        "子预设：total={} · active={} · ids={:?}",
                        children.total_child_count, children.active_child_index, children.child_ids
                    ))
                    .size(11.0)
                    .color(MUTED),
                );
            }
            ui.add_space(8.0);
            let offset = app.preset_master;
            let changed = eq_curve::draw(
                ui,
                &mut app.preset_bands,
                &mut app.preset_sel,
                &mut app.preset_drag,
                offset,
                220.0,
            );
            if changed {
                app.preset_dirty = true;
            }
            ui.add_space(10.0);
            if app.preset_bands.is_empty() {
                empty_state(
                    ui,
                    "该预设没有频段数据",
                    "尝试读取其他预设，或先写入一个预设。",
                );
            } else {
                band_editor(
                    ui,
                    &mut app.preset_bands,
                    &mut app.preset_sel,
                    &mut app.preset_dirty,
                    false,
                );
            }
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if app.preset_dirty {
                    ui.label(
                        RichText::new("● 预设已修改，尚未保存")
                            .size(11.5)
                            .color(AMBER),
                    );
                } else {
                    ui.label(RichText::new("预设内容与设备一致").size(11.5).color(DIM));
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui.add(primary_button("保存到设备")).clicked() {
                        save_now = true;
                    }
                });
            });
        } else {
            empty_state(ui, "还没有选择预设", "从上方列表中选择一个 PEQ V2 预设。");
        }
    });

    ui.add_space(14.0);

    // AutoEQ shortcut
    card().show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.label(title("用 AutoEQ 生成预设"));
                ui.label(label("输入耳机测量数据，生成 AutoEQ 草稿。"));
            });
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.label(RichText::new("目标预设号").size(11.5).color(MUTED));
                ui.add(
                    DragValue::new(&mut app.preset_new_id)
                        .speed(1.0)
                        .range(0..=99),
                );
                if ui.add(primary_button("前往 AutoEQ")).clicked() {
                    app.page = crate::app::Page::AutoEq;
                }
            });
        });
    });

    if reload_list {
        app.refresh_all();
        app.set_toast("已刷新预设列表", ToastKind::Ok);
    }
    if let Some(id) = load_id {
        app.load_preset(id);
    }
    if save_now {
        app.pending = Some(Action::SaveSc);
    }
    if reset_now {
        app.pending = Some(Action::ResetSc);
    }
}

// ---------------------------------------------------------------------------
// AutoEQ
// ---------------------------------------------------------------------------

pub fn autoeq(app: &mut StudioApp, ui: &mut egui::Ui, ctx: &egui::Context) {
    let mut start = false;
    let mut apply = false;

    card().show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.label(title("AutoEQ 自动调音"));
        ui.add_space(2.0);
        ui.label(label(
            "输入耳机测量数据与目标曲线，调用公开 AutoEq API 生成 10 段参数 PEQ，可导入均衡器草稿。",
        ));
        ui.add_space(12.0);
        egui::Grid::new("autoeq_form")
            .num_columns(2)
            .spacing([14.0, 10.0])
            .show(ui, |ui| {
                ui.label(RichText::new("耳机 / 耳塞").size(12.0).color(MUTED));
                ui.add(egui::TextEdit::singleline(&mut app.ae_name).desired_width(360.0));
                ui.end_row();

                ui.label(RichText::new("测量来源").size(12.0).color(MUTED));
                ui.add(egui::TextEdit::singleline(&mut app.ae_source).desired_width(360.0));
                ui.end_row();

                ui.label(RichText::new("测量夹具 Rig").size(12.0).color(MUTED));
                ui.add(egui::TextEdit::singleline(&mut app.ae_rig).desired_width(360.0));
                ui.end_row();

                ui.label(RichText::new("目标曲线").size(12.0).color(MUTED));
                ui.add(egui::TextEdit::singleline(&mut app.ae_target).desired_width(360.0));
                ui.end_row();

                if !app.k17{ui.label(RichText::new("写入预设号").size(12.0).color(MUTED));
                ui.add(DragValue::new(&mut app.ae_preset_id).speed(1.0).range(0..=99));}
                ui.end_row();
            });
        ui.add_space(12.0);
        ui.horizontal(|ui| {
            ui.add_enabled_ui(!app.ae_busy, |ui| {
                if ui.add(primary_button("生成 10 段 PEQ")).clicked() {
                    start = true;
                }
            });
            if app.ae_busy {
                ui.spinner();
                ui.label(RichText::new("正在请求 AutoEq…").size(12.0).color(AMBER));
            } else {
                ui.label(
                    RichText::new("公开 API：https://autoeq.app/equalize")
                        .size(11.0)
                        .color(DIM),
                );
            }
        });
        if let Some(err) = &app.ae_error {
            ui.add_space(8.0);
            ui.label(RichText::new(format!("错误：{err}")).size(12.0).color(RED2));
        }
    });

    ui.add_space(14.0);

    if let Some(resp) = app.ae_result.clone() {
        let preset = resp.to_preset(app.ae_preset_id);
        card().show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.label(title("生成结果"));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui.add(primary_button("导入均衡器草稿")).clicked() {
                        apply = true;
                    }
                });
            });
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                chip(ui, &format!("FS {} Hz", resp.parametric_eq.fs), TEXT2);
                chip(
                    ui,
                    &format!("Preamp {:+.2} dB", resp.parametric_eq.preamp),
                    RED2,
                );
                chip(ui, &format!("{} 段", preset.bands.len()), BLUE);
            });
            ui.add_space(10.0);
            ui.label(
                RichText::new("频率响应预览（按结果频段计算）")
                    .size(11.0)
                    .color(MUTED),
            );
            ui.add_space(4.0);
            let mut sel = None;
            let mut drag = None;
            let mut preview = if preset.bands.is_empty() {
                flat_preview()
            } else {
                preset.bands.clone()
            };
            let _ = eq_curve::draw(
                ui,
                &mut preview,
                &mut sel,
                &mut drag,
                preset.master_gain,
                210.0,
            );
            ui.add_space(10.0);
            ui.horizontal(|ui| {
                ui.add_sized(
                    [34.0, 16.0],
                    egui::Label::new(RichText::new("#").size(10.5).color(DIM)),
                );
                ui.add_sized(
                    [110.0, 16.0],
                    egui::Label::new(RichText::new("频率").size(10.5).color(DIM)),
                );
                ui.add_sized(
                    [100.0, 16.0],
                    egui::Label::new(RichText::new("增益").size(10.5).color(DIM)),
                );
                ui.add_sized(
                    [80.0, 16.0],
                    egui::Label::new(RichText::new("Q 值").size(10.5).color(DIM)),
                );
                ui.label(RichText::new("类型").size(10.5).color(DIM));
            });
            for (i, b) in preset.bands.iter().enumerate() {
                ui.horizontal(|ui| {
                    ui.add_sized(
                        [34.0, 18.0],
                        egui::Label::new(
                            RichText::new(format!("{:02}", i + 1))
                                .size(11.5)
                                .color(MUTED),
                        ),
                    );
                    ui.add_sized(
                        [110.0, 18.0],
                        egui::Label::new(
                            RichText::new(format!("{:.0} Hz", b.frequency))
                                .size(12.0)
                                .color(TEXT2),
                        ),
                    );
                    ui.add_sized(
                        [100.0, 18.0],
                        egui::Label::new(
                            RichText::new(format!("{:+.1} dB", b.gain))
                                .size(12.0)
                                .color(TEXT2),
                        ),
                    );
                    ui.add_sized(
                        [80.0, 18.0],
                        egui::Label::new(
                            RichText::new(format!("Q {:.2}", b.q_value))
                                .size(12.0)
                                .color(TEXT2),
                        ),
                    );
                    ui.label(
                        RichText::new(b.filter_type.as_str())
                            .size(12.0)
                            .color(MUTED),
                    );
                });
            }
        });
    }

    if start {
        app.start_autoeq(ctx);
    }
    if apply {
        app.apply_autoeq();
    }
}

fn flat_preview() -> Vec<PeqBand> {
    let mut v = Vec::new();
    for i in 0..10u8 {
        let f = 31.25 * 2f64.powi(i as i32);
        v.push(PeqBand::new(i, f, 0.0, 1.41, FilterType::Peak));
    }
    v
}

// ---------------------------------------------------------------------------
// Settings
// ---------------------------------------------------------------------------

pub fn settings(app: &mut StudioApp, ui: &mut egui::Ui) {
    card().show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.label(title("外观与设备维护"));
        app.wallpaper.settings(ui);
        if ui
            .add(egui::Slider::new(&mut app.zoom, 0.8..=1.3).text("界面缩放"))
            .changed()
        {
            ui.ctx().set_zoom_factor(app.zoom)
        }
        ui.horizontal_wrapped(|ui| {
            ui.hyperlink_to(
                "官方自定义 PEQ",
                "https://fiiocontrol.fiio.com/equalizer/custom",
            );
            ui.label(label(
                "旧版仍可从原快捷方式单独打开；此版本不启动旧控制台。",
            ));
            ui.hyperlink_to(
                "K17 手动升级说明",
                "https://www.fiio.com/newsinfo/998780.html",
            );
        });
        ui.label(label(
            "固件仅手动维护。按对应固件说明准备 U 盘，在 K17 的系统设置中选择本地升级。",
        ));
        ui.label(format!("上次设备  {}", app.last_product));
    });
    ui.add_space(12.);
    let mut connect = false;
    let mut mock = false;

    card().show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.label(title("设备连接"));
        ui.add_space(2.0);
        ui.label(label("选择传输方式后点击“连接设备”。K17 使用后置 RS232 串口。HID 仅用于 SC 设备。"));
        ui.add_space(10.0);
        ui.horizontal(|ui| {
            ui.selectable_value(&mut app.pref, TransportPref::Hid, "USB HID");
            ui.selectable_value(&mut app.pref, TransportPref::Serial, "K17 串口");
            ui.selectable_value(&mut app.pref, TransportPref::Mock, "模拟设备");
        });
        ui.add_space(8.0);
        match app.pref {
            TransportPref::Hid => {
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Report ID 覆盖").size(12.0).color(MUTED));
                    ui.add(DragValue::new(&mut app.report_id_override).speed(1.0).range(0..=256));
                    ui.label(RichText::new("256 = 自动，0 = 无编号（KA17=1 / JA11=2 / 默认 7）").size(11.0).color(DIM));
                });
            }
            TransportPref::Serial => {
                ui.horizontal(|ui| {
                    if ui.button("检测串口").clicked(){
 let found=fiio_control_rs::transport::serial::list_ports().unwrap_or_default();
 if let Some((port,_))=found.iter().find(|(_,desc)|desc.contains("0x55D3")){app.serial_port=port.clone();app.serial_baud=57600;}else{app.set_toast("未检测到 CH343，请输入串口名",ToastKind::Info);}
 }
 ui.label(RichText::new("串口名").size(12.0).color(MUTED));
                    ui.add(egui::TextEdit::singleline(&mut app.serial_port).desired_width(110.0));
                    ui.label(RichText::new("波特率").size(12.0).color(MUTED));
                    ui.add(DragValue::new(&mut app.serial_baud).speed(100.0).range(9600..=921600));
                    ui.label(RichText::new("官方 Web 使用 57600").size(11.0).color(DIM));
                });
            }
            TransportPref::Mock => {
                ui.label(
                    RichText::new("模拟模式使用内存中的 SC 设备：10 段 PEQ、PEQ V2 预设 0..3、子预设 2 → [1, 3]，不会向真实设备写入。")
                        .size(12.0)
                        .color(MUTED),
                );
            }
        }
        ui.add_space(12.0);
        ui.horizontal(|ui| {
            if ui.add(primary_button("连接设备")).clicked() {
                connect = true;
            }
            if ui.add(ghost_button("使用模拟设备")).clicked() {
                mock = true;
            }
        });
    });

    if connect {
        let pref = app.pref;
        match app.reconnect_with(pref) {
            Ok(()) => app.set_toast("设备读取中", ToastKind::Info),
            Err(e) => app.set_toast(format!("连接失败: {e}"), ToastKind::Error),
        }
    }
    if mock {
        match app.reconnect_with(TransportPref::Mock) {
            Ok(()) => app.set_toast("已切换到模拟模式", ToastKind::Info),
            Err(e) => app.set_toast(format!("模拟设备启动失败: {e}"), ToastKind::Error),
        }
    }

    ui.add_space(14.0);

    card().show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.label(title("关于 FIIO Control Studio"));
        ui.add_space(8.0);
        let rows = [
            (
                "版本",
                concat!(env!("CARGO_PKG_VERSION"), " · 原生 Rust 桌面版"),
            ),
            (
                "协议引擎",
                "K17 Restmoment 串口 · SC / Gigawit HID · PEQ V1/V2",
            ),
            ("图形界面", "eframe / egui 0.35 · 自绘 FIIO 深色主题"),
            (
                "设备传输",
                "Windows HID（SetupAPI + hid.dll）· 串口（serialport）· 模拟器",
            ),
            ("自动调音", "AutoEq 公开 API（autoeq.app）"),
            (
                "说明",
                "非飞傲官方软件；FIIO、FIIO CONTROL 等名称与素材版权归飞傲所有。",
            ),
        ];
        for (k, v) in rows {
            ui.horizontal(|ui| {
                ui.add_sized(
                    [72.0, 20.0],
                    egui::Label::new(RichText::new(k).size(12.0).color(MUTED)),
                );
                ui.label(RichText::new(v).size(12.5).color(TEXT2));
            });
            ui.add_space(2.0);
        }
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            ui.hyperlink_to("AutoEq", "https://autoeq.app/");
            ui.label(RichText::new("·").color(DIM));
            ui.hyperlink_to("FiiO 官网", "https://www.fiio.com/");
        });
    });

    ui.add_space(14.0);

    card().show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.label(title("已实现的设备命令"));
        ui.add_space(6.0);
        ui.label(
            RichText::new(
                "FIRMWARE_VERSION · PEQ_COUNT · PEQ_SWITCH · GLOBAL_GAIN · PEQ_PARAMS · PEQ_PRE · RESET_PRE · \
                 PEQ_PRE_V2 · PEQ_PRESET_PARAMS · PEQ_PRESET_CHILDREN · VOL_MAX · VOL_OUTPUT · FILTER_MODE · \
                 VOL_BALANCE · PEQ_NAME",
            )
            .size(11.5)
            .color(MUTED),
        );
        ui.add_space(4.0);
        ui.label(
            RichText::new(
                "未实现：蓝牙 BLE / SPP 传输、型号专属页面、OTA 固件升级、本地音乐 / 流媒体、讯飞语音与条码扫描。",
            )
            .size(11.5)
            .color(DIM),
        );
        ui.add_space(6.0);
        if app.backend == BackendKind::Mock {
            ui.label(
                RichText::new("当前为模拟模式：可以安全体验全部功能，不会操作真实硬件。").size(11.5).color(AMBER),
            );
        }
    });
}

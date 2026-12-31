//! Direct K17 TCP controls. No phone, shell commands, or background device writes.
use crate::theme::*;
use eframe::egui::{self, RichText};
use fiio_control_rs::lan::{self, Op, Play, Report, Service, Status, Track, MODES, PORT};
use std::{
    net::Ipv4Addr,
    sync::mpsc,
    time::{Duration, Instant},
};

type Reply = Result<Report, String>;
#[derive(Default, Clone, Copy, PartialEq)]
enum Panel {
    #[default]
    Mode,
    Player,
    Services,
}
pub struct Remote {
    pub ip: String,
    pub prefs: crate::studio::Prefs,
    target: u8,
    skip: bool,
    panel: Panel,
    rx: Option<mpsc::Receiver<Reply>>,
    state: Option<Status>,
    last: Option<Instant>,
    message: String,
    warning: bool,
    confirm: Option<Op>,
    saved: Option<Vec<Service>>,
    discovered: Option<Vec<Service>>,
    show_discovered: bool,
    running_op: Option<Op>,
    write_locked: bool,
    track: Option<Track>,
    playing_indicator: Option<bool>,
    started: bool,
}
impl Default for Remote {
    fn default() -> Self {
        Self {
            ip: String::new(),
            prefs: Default::default(),
            target: 0,
            skip: false,
            panel: Panel::Mode,
            rx: None,
            state: None,
            last: None,
            message: String::new(),
            warning: false,
            confirm: None,
            saved: None,
            discovered: None,
            show_discovered: false,
            running_op: None,
            write_locked: false,
            track: None,
            playing_indicator: None,
            started: false,
        }
    }
}
impl Remote {
    pub fn start(&mut self, ctx: &egui::Context, name: &str) {
        self.panel = match name {
            "本地播放" => Panel::Player,
            "多媒体服务" => Panel::Services,
            _ => Panel::Mode,
        };
        self.refresh(ctx)
    }
    pub fn refresh(&mut self, ctx: &egui::Context) {
        self.request(
            ctx,
            if self.panel == Panel::Services {
                if self.show_discovered {
                    Op::Discover
                } else {
                    Op::Saved
                }
            } else if self.panel == Panel::Player {
                Op::Track
            } else {
                Op::Read
            },
        )
    }
    fn request(&mut self, ctx: &egui::Context, op: Op) {
        if self.rx.is_some() {
            return;
        }
        self.started = true;
        let Ok(ip) = self.ip.trim().parse::<Ipv4Addr>() else {
            self.fail("请输入局域网 IPv4 地址".into());
            return;
        };
        if self.write_locked
            && matches!(
                op,
                Op::Step(_) | Op::Volume(_) | Op::Mode(_) | Op::Playback(_)
            )
        {
            return;
        }
        match op {
            Op::Saved => self.saved = None,
            Op::Discover => self.discovered = None,
            _ => {}
        }
        if matches!(op, Op::Track | Op::Playback(_) | Op::Mode(_)) {
            self.track = None;
            self.playing_indicator = None;
        }
        let expected = self.state;
        let delay = self
            .last
            .map(|t| Duration::from_millis(550).saturating_sub(t.elapsed()))
            .unwrap_or_default();
        let (tx, rx) = mpsc::channel();
        self.rx = Some(rx);
        self.running_op = Some(op);
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            std::thread::sleep(delay);
            let result = lan::execute(ip, op, expected).map_err(|e| format!("{e}"));
            let _ = tx.send(result);
            ctx.request_repaint();
        });
    }
    fn fail(&mut self, msg: String) {
        self.state = None;
        self.confirm = None;
        self.warning = true;
        self.message = msg;
        self.track = None;
        self.playing_indicator = None;
        self.saved = None;
        self.discovered = None;
        self.write_locked = true;
    }
    pub fn poll(&mut self, ctx: &egui::Context) {
        let Some(rx) = self.rx.as_ref() else { return };
        let reply = match rx.try_recv() {
            Ok(r) => r,
            Err(mpsc::TryRecvError::Empty) => {
                ctx.request_repaint_after(Duration::from_millis(150));
                return;
            }
            Err(_) => Err("网络任务已停止，请刷新".into()),
        };
        self.rx = None;
        let op = self.running_op.take();
        self.last = Some(Instant::now());
        match reply {
            Ok(report) => {
                self.warning = !report.verified;
                self.message = report.note;
                self.target = report.status.volume;
                self.state = Some(report.status);
                match op {
                    Some(Op::Track | Op::Playback(_)) => {
                        self.track = report.track;
                        self.playing_indicator = report.playing_indicator;
                    }
                    _ if report.status.mode != 8 => {
                        self.track = None;
                        self.playing_indicator = None;
                    }
                    _ => {}
                }
                match op {
                    Some(Op::Saved) => self.saved = report.services,
                    Some(Op::Discover) => self.discovered = report.services,
                    _ => {}
                }
                if matches!(
                    op,
                    Some(Op::Mode(_) | Op::Step(_) | Op::Volume(_) | Op::Playback(_))
                ) {
                    self.write_locked = !report.verified;
                } else if report.verified {
                    self.write_locked = false;
                }
                if report.verified && matches!(op, Some(Op::Mode(8))) && self.panel == Panel::Player
                {
                    self.request(ctx, Op::Track);
                }
            }
            Err(msg) => self.fail(msg),
        }
    }
    pub fn ui(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        if !self.started {
            self.refresh(&ctx)
        }
        let busy = self.rx.is_some();
        let compact = ui.available_width() < 560.;
        let state = self.state;
        card().show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal_wrapped(|ui| {
                ui.label(title("K17"));
                if busy {
                    ui.spinner();
                } else if state.is_some() {
                    chip(ui, "已读取", GREEN)
                } else {
                    chip(ui, "未连接", AMBER)
                }
                if ui
                    .add_enabled(
                        !busy,
                        egui::TextEdit::singleline(&mut self.ip)
                            .desired_width(136.)
                            .char_limit(15),
                    )
                    .changed()
                {
                    self.state = None;
                    self.message.clear();
                    self.track = None;
                    self.playing_indicator = None;
                    self.saved = None;
                    self.discovered = None;
                    self.write_locked = true;
                    self.confirm = None;
                    self.last = None
                }
                ui.label(label(&format!("TCP  {PORT}")));
                if ui.add_enabled(!busy, ghost_button("连接并读取")).clicked() {
                    self.refresh(&ctx)
                }
            });
            ui.add_space(6.);
            if busy {
                ui.label(label("等待设备响应…"));
            } else {
                ui.colored_label(if self.warning { AMBER } else { MUTED }, &self.message);
            }
        });
        ui.add_space(10.);
        ui.horizontal_wrapped(|ui| {
            for (p, name) in [
                (Panel::Mode, "工作模式"),
                (Panel::Player, "本地播放"),
                (Panel::Services, "多媒体服务"),
            ] {
                if ui
                    .add_enabled(
                        !busy,
                        egui::Button::selectable(self.panel == p, RichText::new(name).size(15.)),
                    )
                    .clicked()
                {
                    self.panel = p;
                    if !busy {
                        self.refresh(&ctx)
                    }
                }
            }
        });
        ui.add_space(10.);
        let Some(status) = self.state else { return };
        ui.add_enabled_ui(!busy, |ui| {
            if self.panel != Panel::Services {
                card().show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal_wrapped(|ui| {
                        ui.label(label("当前输入"));
                        ui.label(RichText::new(status.name()).size(22.).strong().color(TEXT));
                        ui.add_space(if compact { 0. } else { 28. });
                        ui.label(label("音量"));
                        ui.label(
                            RichText::new(format!("{} / {}", status.volume, status.max))
                                .size(20.)
                                .strong(),
                        );
                        if status.muted {
                            chip(ui, "静音", AMBER)
                        }
                        for (step, text) in [(-1, "− 1"), (1, "+ 1")] {
                            let allowed = !self.write_locked && !status.muted
                                && if step < 0 {
                                    status.volume > 0
                                } else {
                                    status.volume < status.max.min(self.prefs.limit)
                                };
                            if ui.add_enabled(allowed, ghost_button(text)).clicked() {
                                self.request(&ctx, Op::Step(step))
                            }
                        }
                    });
                    ui.add_space(10.);
                    let max=status.max.min(self.prefs.limit);
                    ui.horizontal_wrapped(|ui|{
                    ui.label(label("目标音量"));
                    let width=if compact{112.}else{(ui.available_width()-295.).clamp(165.,510.)};
                    ui.spacing_mut().slider_width=width;
                    ui.add(egui::Slider::new(&mut self.target,0..=max).show_value(false));
                    ui.add(egui::DragValue::new(&mut self.target).range(0..=max));
                    if ui.add_enabled(!status.muted && !self.write_locked && self.target!=status.volume,primary_button("应用音量")).clicked(){self.request(&ctx,Op::Volume(self.target))}
                    ui.label(label(&format!("上限 {max}")));
                    });
                    ui.label(label("拖动或输入数值，点击应用只发送一次。调高前请先确认响度。"));
                });
                ui.add_space(12.);
            }
            match self.panel {
                Panel::Mode => {
                    let cols = if compact { 2 } else { 4 };
                    for (row, chunk) in MODES.chunks(cols).enumerate() {
                        ui.columns(cols, |us| {
                            for (i, name) in chunk.iter().enumerate() {
                                let id = (row * cols + i + 1) as u8;
                                let on = status.mode == id;
                                let u = &mut us[i];
                                let text = if on {
                                    format!("●  {name}")
                                } else {
                                    name.to_string()
                                };
                                let button = egui::Button::new(
                                    RichText::new(text).size(16.).strong().color(if on {
                                        RED2
                                    } else {
                                        TEXT
                                    }),
                                )
                                .fill(if on {
                                    egui::Color32::from_rgb(57, 21, 35)
                                } else {
                                    CARD2
                                })
                                .stroke(egui::Stroke::new(1., if on { RED } else { LINE }))
                                .corner_radius(12);
                                if u.add_enabled(!self.write_locked && !on, button.min_size(egui::vec2(u.available_width(), if compact { 48. } else { 80. })))
                                .clicked()
                                    && !on
                                {
                                    self.confirm = Some(Op::Mode(id))
                                }
                            }
                        });
                        ui.add_space(9.);
                    }
                    ui.label(label(
                        "切换输入前会再次核对设备状态。切换后自动回读，失败时不重发。",
                    ));
                }
                Panel::Player => {
                    card()
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            if status.mode != 8 {
                                ui.label(title("本地播放未开启"));
                                ui.label(label("切换后可能自动播放上次的曲目。"));
                                if ui.add_enabled(!self.write_locked, primary_button("切到本地播放")).clicked() {
                                    self.confirm = Some(Op::Mode(8))
                                }
                            } else {
                                if let Some(t) = &self.track {
                                    if let Some(playing) = self.playing_indicator {
                                        chip(ui, if playing { "设备指示：播放" } else { "设备指示：非播放" }, BLUE);
                                    }
                                    ui.label(title(
                                        t.song_name
                                            .as_deref()
                                            .or(t.song_file_name.as_deref())
                                            .unwrap_or("未命名曲目"),
                                    ));
                                    ui.label(label(
                                        &[
                                            t.song_artist_name.as_deref(),
                                            t.song_album_name.as_deref(),
                                        ]
                                        .into_iter()
                                        .flatten()
                                        .collect::<Vec<_>>()
                                        .join(" · "),
                                    ));
                                } else {
                                    ui.label(label("尚未读取到曲目，请确认 K17 已加载本地音乐。"));
                                }
                                ui.add_space(8.);
                                ui.label(label("先读取有效曲目，再操作。指令发送不等于播放成功；回读不确定时必须刷新。"));
                                ui.add_space(4.);
                                ui.horizontal_wrapped(|ui| {
                                    for (play, name) in [
                                        (Play::Previous, "上一曲"),
                                        (Play::Toggle, "播放 / 暂停"),
                                        (Play::Next, "下一曲"),
                                    ] {
                                        if ui.add_enabled(!self.write_locked && self.track.as_ref().is_some_and(Track::can_control) && (play != Play::Toggle || self.playing_indicator.is_some()), ghost_button(name)).clicked() {
                                            self.request(&ctx, Op::Playback(play))
                                        }
                                    }
                                    if ui.add(ghost_button("读取曲目")).clicked() {
                                        self.request(&ctx, Op::Track)
                                    }
                                });
                            }
                        })
                        .inner
                }
                Panel::Services => {
                    card()
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.label(title("K17 媒体服务器"));
                            ui.horizontal_wrapped(|ui| {
                                if ui.selectable_label(!self.show_discovered, "已添加").clicked() {
                                    self.show_discovered = false;
                                    self.request(&ctx, Op::Saved)
                                }
                                if ui.selectable_label(self.show_discovered, "从设备查找").clicked() {
                                    self.show_discovered = true;
                                    self.request(&ctx, Op::Discover)
                                }
                            });
                            ui.add_space(10.);
                            let list = if self.show_discovered { &self.discovered } else { &self.saved };
                            if let Some(items) = list {
                                if items.is_empty() {
                                    ui.label(label("设备返回的列表为空。"));
                                }
                                for item in items {
                                    ui.horizontal_wrapped(|ui| {
                                        ui.label(item.name.as_deref().unwrap_or("媒体服务器"));
                                        ui.label(label(item.ip.as_deref().unwrap_or("")));
                                        chip(ui, item.kind_name(), TEXT2);
                                    });
                                }
                            } else {
                                ui.label(label("该列表尚未读取。"));
                            }
                            ui.separator();
                            ui.add_enabled_ui(false, |ui| {
                                ui.horizontal_wrapped(|ui| {
                                    for name in ["添加服务器", "登录", "浏览文件", "删除"] {
                                        let _ = ui.button(name);
                                    }
                                });
                            });
                            ui.label(label("仅只读。需有实际服务器及协议回读验证，才开放添加、登录、删除和浏览。"));
                        })
                        .inner
                }
            }
        });
        if self.write_locked {
            ui.colored_label(AMBER, "操作结果未确认，写入已锁定。请先连接并读取。");
        }
        if let Some(Op::Mode(id)) = self.confirm {
            if !self.prefs.ask[0] {
                self.confirm = None;
                self.request(&ctx, Op::Mode(id));
                return;
            }
            egui::Modal::new("mode-confirm".into()).show(&ctx, |ui| {
                ui.set_max_width(340.);
                ui.heading(format!("{} → {}", status.name(), MODES[id as usize - 1]));
                ui.label("切换会中断当前音频，可能自动开始播放。");
                ui.checkbox(&mut self.skip, "以后切换工作模式不再询问");
                ui.horizontal(|ui| {
                    if ui.button("取消").clicked() {
                        self.confirm = None;
                        self.skip = false;
                    }
                    if ui
                        .add_enabled(!busy && !self.write_locked, primary_button("确认切换"))
                        .clicked()
                    {
                        self.confirm = None;
                        self.prefs.ask[0] = !self.skip;
                        self.skip = false;
                        self.request(&ctx, Op::Mode(id))
                    }
                });
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn remote_failure_drops_old_state() {
        let mut remote = Remote::default();
        remote.state = Some(Status {
            mode: 1,
            volume: 21,
            max: 70,
            muted: false,
        });
        remote.confirm = Some(Op::Mode(8));
        remote.fail("offline".into());
        assert!(remote.state.is_none() && remote.confirm.is_none() && remote.warning);
    }
    #[test]
    fn invalid_address_rejected_before_job() {
        let mut remote = Remote::default();
        remote.ip = "example.net".into();
        remote.refresh(&egui::Context::default());
        assert!(remote.rx.is_none() && remote.warning)
    }

    fn reply(remote: &mut Remote, op: Op, result: Report) {
        let (tx, rx) = mpsc::channel();
        remote.rx = Some(rx);
        remote.running_op = Some(op);
        tx.send(Ok(result)).unwrap();
        remote.poll(&egui::Context::default());
    }
    fn report(verified: bool, services: Option<Vec<Service>>) -> Report {
        Report {
            status: Status {
                mode: 1,
                volume: 21,
                max: 70,
                muted: false,
            },
            track: None,
            playing_indicator: None,
            services,
            note: "fixture".into(),
            verified,
        }
    }
    #[test]
    fn unverified_write_locks_until_readback() {
        let mut r = Remote::default();
        reply(&mut r, Op::Step(-1), report(false, None));
        assert!(r.write_locked && r.warning);
        r.request(&egui::Context::default(), Op::Step(-1));
        assert!(r.rx.is_none());
        reply(&mut r, Op::Read, report(true, None));
        assert!(!r.write_locked && !r.warning);
    }
    #[test]
    fn service_results_are_not_mixed() {
        let mut r = Remote::default();
        let s = Service {
            kind: Some(2),
            name: Some("saved".into()),
            ip: None,
        };
        reply(&mut r, Op::Saved, report(true, Some(vec![s])));
        reply(&mut r, Op::Discover, report(true, Some(vec![])));
        assert_eq!(r.saved.as_ref().unwrap().len(), 1);
        assert!(r.discovered.as_ref().unwrap().is_empty());
    }

    #[test]
    fn failures_and_readbacks_for_every_mode_and_volume() {
        for mode in 1..=8 {
            for volume in 0..=120 {
                let mut r = Remote::default();
                let mut result = report(false, None);
                result.status.mode = mode;
                result.status.volume = volume;
                result.status.max = 120;
                reply(&mut r, Op::Volume(volume), result);
                assert!(r.write_locked && r.warning);
                assert_eq!(r.target, volume);
                r.confirm = Some(Op::Mode(mode));
                r.fail("offline".into());
                assert!(r.state.is_none() && r.confirm.is_none());
                reply(&mut r, Op::Read, report(true, None));
                assert!(!r.write_locked && !r.warning);
            }
        }
    }
}

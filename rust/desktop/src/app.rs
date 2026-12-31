//! Application state, device connection management and root layout.

use crate::pages;
use crate::theme::*;
use eframe::egui::{
    self, Align, Align2, Color32, CornerRadius, FontId, Frame, Id, LayerId, Layout, Margin, Order,
    Pos2, Rect, RichText, Sense, Stroke, Vec2,
};
use fiio_control_rs::autoeq::{self, AutoEqRequest, AutoEqResponse};
use fiio_control_rs::device::Device;
use fiio_control_rs::error::Error;
use fiio_control_rs::protocol::{self, ChildrenInfo, PeqBand, PeqPreset};
use fiio_control_rs::transport::hid;
use fiio_control_rs::transport::mock::MockTransport;

use std::sync::mpsc;
use std::time::{Duration, Instant};

#[derive(Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Page {
    Remote,
    Dashboard,
    Equalizer,
    Presets,
    AutoEq,
    Settings,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum BackendKind {
    Real,
    Mock,
}

#[derive(Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum TransportPref {
    Hid,
    Serial,
    Mock,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ToastKind {
    Info,
    Ok,
    Error,
}

pub struct Toast {
    pub text: String,
    pub kind: ToastKind,
    pub at: Instant,
}

#[derive(Clone, Copy)]
pub enum NavIcon {
    Dashboard,
    Equalizer,
    Presets,
    AutoEq,
    Settings,
}

use crate::desk::Action;
use fiio_control_rs::k17;
type Prefs = (
    Page,
    TransportPref,
    String,
    u32,
    u32,
    Vec<String>,
    Vec<usize>,
    f32,
    String,
);
type Completion = Box<dyn FnOnce(&mut StudioApp) + Send>;
pub struct StudioApp {
    pub lab: crate::studio::Lab,
    pub skip: bool,
    pub wallpaper: crate::wallpaper::Wallpaper,
    pub busy: Option<mpsc::Receiver<Completion>>,
    pub k17: bool,
    pub online: bool,
    pub names: Vec<String>,
    pub counts: Vec<usize>,
    pub zoom: f32,
    pub last_product: String,
    pub original: Vec<PeqBand>,
    pub pending: Option<Action>,
    pub target: u8,
    pub remote: crate::remote::Remote,
    pub mini: bool,

    pub page: Page,
    pub device: Option<Device>,
    pub backend: BackendKind,
    pub product: String,
    pub transport_desc: String,

    pub firmware: String,
    pub peq_count: u8,
    pub peq_switch: bool,
    pub global_gain: f64,
    pub peq_pre: u32,
    pub vol_max: Option<u8>,
    pub vol_output: Option<u8>,
    pub filter_mode: Option<u8>,

    pub bands: Vec<PeqBand>,
    pub selected_band: Option<usize>,
    pub drag_band: Option<usize>,
    pub bands_dirty: bool,

    pub presets: Vec<u16>,
    pub preset_id: Option<u16>,
    pub preset_master: f64,
    pub preset_total: u8,
    pub preset_bands: Vec<PeqBand>,
    pub preset_children: Option<ChildrenInfo>,
    pub preset_sel: Option<usize>,
    pub preset_drag: Option<usize>,
    pub preset_dirty: bool,
    pub preset_new_id: u16,

    pub ae_name: String,
    pub ae_source: String,
    pub ae_rig: String,
    pub ae_target: String,
    pub ae_busy: bool,
    pub ae_result: Option<AutoEqResponse>,
    pub ae_error: Option<String>,
    pub ae_rx: Option<mpsc::Receiver<std::result::Result<AutoEqResponse, String>>>,
    pub ae_preset_id: u16,

    pub pref: TransportPref,
    pub serial_port: String,
    pub serial_baud: u32,
    pub report_id_override: u32,

    pub tex_k17: Option<egui::TextureHandle>,
    pub tex_k17_r2r: Option<egui::TextureHandle>,

    pub toast: Option<Toast>,
}

impl StudioApp {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        let ctx = &cc.egui_ctx;
        install_fonts(ctx);
        install_style(ctx);

        let tex_k17 = load_texture(ctx, "hero_k17", include_bytes!("../assets/k17.png"));
        let tex_k17_r2r =
            load_texture(ctx, "hero_k17_r2r", include_bytes!("../assets/k17_r2r.png"));

        let mut app = Self {
            lab: Default::default(),
            skip: false,
            wallpaper: Default::default(),
            busy: None,
            k17: true,
            online: false,
            names: (1..=10).map(|n| format!("自定义 {n:02}")).collect(),
            counts: vec![31; 10],
            zoom: 1.,
            last_product: String::new(),
            original: vec![],
            pending: None,
            target: 7,
            remote: Default::default(),
            mini: false,
            page: Page::Dashboard,
            device: None,
            backend: BackendKind::Mock,
            product: "FIIO K17".into(),
            transport_desc: "模拟设备".into(),
            firmware: "—".into(),
            peq_count: 10,
            peq_switch: false,
            global_gain: 0.0,
            peq_pre: 0,
            vol_max: None,
            vol_output: None,
            filter_mode: None,
            bands: Vec::new(),
            selected_band: None,
            drag_band: None,
            bands_dirty: false,
            presets: Vec::new(),
            preset_id: None,
            preset_master: 0.0,
            preset_total: 10,
            preset_bands: Vec::new(),
            preset_children: None,
            preset_sel: None,
            preset_drag: None,
            preset_dirty: false,
            preset_new_id: 2,
            ae_name: "Sennheiser HD 600".into(),
            ae_source: "oratory1990".into(),
            ae_rig: "GRAS 45BC-10".into(),
            ae_target: "Harman over-ear 2018".into(),
            ae_busy: false,
            ae_result: None,
            ae_error: None,
            ae_rx: None,
            ae_preset_id: 1,
            pref: TransportPref::Serial,
            serial_port: fiio_control_rs::transport::serial::list_ports()
                .unwrap_or_default()
                .into_iter()
                .find(|(_, d)| d.contains("0x55D3"))
                .map(|v| v.0)
                .unwrap_or_default(),
            serial_baud: 57_600,
            report_id_override: 256,
            tex_k17,
            tex_k17_r2r,
            toast: None,
        };
        let forced_mock = std::env::var("FIIO_STUDIO_MOCK")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false);
        if let Some(store) = cc.storage {
            if let Some(p) = store
                .get_string("prefs23")
                .and_then(|v| serde_json::from_str(&v).ok())
            {
                app.remote.prefs = p
            }
            if let Some(curves) = store
                .get_string("curves23")
                .and_then(|v| serde_json::from_str(&v).ok())
            {
                app.lab.curves = curves
            }
            if let Some(addr) = store.get_string("k17_ip") {
                app.remote.ip = addr
            }
            if let Some(wall) = store
                .get_string("wall21")
                .and_then(|v| serde_json::from_str(&v).ok())
            {
                app.wallpaper = wall;
                app.wallpaper.load(ctx);
            }
            if let Some(data) = store
                .get_string("studio21")
                .and_then(|v| serde_json::from_str::<Prefs>(&v).ok())
            {
                (
                    app.page,
                    app.pref,
                    app.serial_port,
                    app.serial_baud,
                    app.report_id_override,
                    app.names,
                    app.counts,
                    app.zoom,
                    app.last_product,
                ) = data;
                app.names.resize_with(10, String::new);
                app.counts.resize(10, 31);
                app.zoom = app.zoom.clamp(0.8, 1.3);
                ctx.set_zoom_factor(app.zoom);
            }
        }
        if forced_mock {
            app.pref = TransportPref::Mock
        }
        if cfg!(feature = "review") && std::env::var_os("EFRAME_SCREENSHOT_TO").is_some() {
            app.bands = (0..31).map(k17::flat).collect();
            app.bands[4].gain = 3.;
            app.bands[15].gain = -3.;
            app.bands[25].gain = 2.;
            app.selected_band = Some(4);
            app.bands_dirty = true;
        } else if let Err(e) = app.reconnect_with(app.pref) {
            app.set_toast(e.to_string(), ToastKind::Error)
        }
        if app.k17 {
            app.lab.imitate = true;
        }
        if let Ok(page) = std::env::var("FIIO_STUDIO_PAGE") {
            app.page = match page.to_ascii_lowercase().as_str() {
                "eq" | "equalizer" => Page::Equalizer,
                "presets" | "preset" => Page::Presets,
                "match" => {
                    app.lab.imitate = true;
                    Page::AutoEq
                }
                "autoeq" | "auto-eq" => {
                    app.lab.imitate = false;
                    Page::AutoEq
                }
                "settings" | "setting" => Page::Settings,
                "local" => {
                    app.lab.local = true;
                    Page::AutoEq
                }
                "lan" => Page::Remote,
                _ => Page::Dashboard,
            };
        }
        #[cfg(feature = "review")]
        if let Ok(page) = std::env::var("FIIO_STUDIO_PAGE") {
            if page == "match" {
                app.lab
                    .preview_pair(&app.ae_name, &app.ae_source, &app.ae_rig);
                let (a, b, n) = app.lab.pair().unwrap();
                if let Ok(v) = crate::matching::fit(a, b, n) {
                    app.lab.accept_curves(&v.fr);
                    app.lab.draft = v.to_preset(0).bands;
                    app.ae_result = Some(v);
                }
            }
        }
        app
    }

    pub fn set_toast(&mut self, text: impl Into<String>, kind: ToastKind) {
        if self.remote.prefs.seconds == 0 && !matches!(kind, ToastKind::Error) {
            return;
        }
        self.toast = Some(Toast {
            text: text.into(),
            kind,
            at: Instant::now(),
        });
    }

    fn build_device(
        &self,
        pref: TransportPref,
    ) -> fiio_control_rs::Result<(Device, String, String, BackendKind)> {
        match pref {
            TransportPref::Hid => {
                let devs = hid::list_hid()?;
                let mut list: Vec<_> = devs
                    .into_iter()
                    .filter(|d| protocol::matches_hid_filter(d.vendor_id, d.product_id))
                    .collect();
                if list.is_empty() {
                    return Err(Error::NoDevice);
                }
                list.retain(|d| {
                    d.input_len >= 9
                        && d.output_len >= 9
                        && !d.product.to_uppercase().contains(" K17")
                });
                list.sort_by_key(|d| {
                    (
                        d.product != self.last_product,
                        d.usage_page < 0xff00,
                        d.usage == 0,
                        d.output_len < 64,
                        !d.product.to_uppercase().contains("FIIO"),
                    )
                });
                if list.is_empty() {
                    return Err(Error::NoDevice);
                }
                let info = &list[0];
                let rid = if self.report_id_override <= 255 {
                    self.report_id_override as u8
                } else {
                    protocol::report_id_for_product(&info.product)
                };
                let t = hid::HidTransport::open(&info.path, rid)?;
                let name = protocol::normalize_product_name(&info.product);
                let desc = format!(
                    "USB HID · VID 0x{:04X} · PID 0x{:04X}",
                    info.vendor_id, info.product_id
                );
                Ok((
                    Device::new(Box::new(t), name.clone())
                        .with_timeout(Duration::from_millis(1200)),
                    name,
                    desc,
                    BackendKind::Real,
                ))
            }
            TransportPref::Serial => Err(Error::NoDevice),
            TransportPref::Mock => Ok((
                Device::new(Box::new(MockTransport::new()), "SC Mock"),
                "SC Mock".into(),
                "模拟设备 · SC / Gigawit".into(),
                BackendKind::Mock,
            )),
        }
    }

    pub fn reconnect_with(&mut self, pref: TransportPref) -> fiio_control_rs::Result<()> {
        if self.busy.is_some() {
            return Err(Error::Invalid("请等待当前操作完成".into()));
        }
        if pref == TransportPref::Serial {
            self.device = None;
            self.k17 = true;
            self.pref = pref;
            self.product = "FIIO K17".into();
            self.backend = BackendKind::Real;
            self.transport_desc = format!(
                "{} · {} bps · Restmoment",
                self.serial_port, self.serial_baud
            );
            self.online = false;
            self.bands_dirty = false;
            self.peq_pre = 17;
            self.peq_switch = false;
            self.target = 17;
            self.selected_band = None;
            self.original.clear();
            self.bands = (0..31).map(k17::flat).collect();
            self.peq_count = 31;
            self.global_gain = 0.;
            self.firmware = "—".into();
            self.vol_max = None;
            self.serial_job(Action::Read);
            return Ok(());
        }
        let (dev, name, desc, kind) = self.build_device(pref)?;
        self.k17 = false;
        self.online = true;
        self.device = Some(dev);
        self.product = name;
        self.transport_desc = desc;
        self.backend = kind;
        self.pref = pref;
        self.selected_band = None;
        self.drag_band = None;
        self.preset_sel = None;
        self.preset_drag = None;
        self.preset_id = None;
        self.refresh_all();
        Ok(())
    }

    pub fn refresh_all(&mut self) {
        if self.busy.is_some() {
            return;
        }
        if self.k17 {
            self.serial_job(Action::Read);
            return;
        }
        let Some(mut dev) = self.device.take() else {
            return;
        };
        let previous = self.preset_id;
        self.background(move || {
            let firmware = dev.firmware_version().unwrap_or_else(|_| "—".into());
            let peq_count = dev.peq_count().unwrap_or(0);
            let peq_switch = dev.get_peq_switch().unwrap_or(false);
            let global_gain = dev.get_global_gain().unwrap_or(0.0);
            let peq_pre = dev.get_peq_pre().unwrap_or(0);
            let vol_max = dev.get_vol_max().ok();
            let vol_output = dev.get_vol_output().ok();
            let filter_mode = dev.get_filter_mode().ok();
            let mut bands = Vec::new();
            for i in 0..peq_count {
                if let Ok(b) = dev.get_peq_band(i) {
                    bands.push(b);
                }
            }
            bands.sort_by_key(|b| b.position);
            let presets = dev.v2_preset_list().unwrap_or_default();

            let preset = previous
                .filter(|id| presets.contains(id))
                .or_else(|| presets.first().copied())
                .and_then(|id| {
                    dev.v2_get_preset(id)
                        .ok()
                        .map(|p| (p, dev.v2_get_children(id).ok()))
                });
            Box::new(move |a| {
                a.device = Some(dev);
                a.online = firmware != "—" || !bands.is_empty();
                a.firmware = firmware;
                a.peq_count = peq_count;
                a.peq_switch = peq_switch;
                a.global_gain = global_gain;
                a.peq_pre = peq_pre;
                a.vol_max = vol_max;
                a.vol_output = vol_output;
                a.filter_mode = filter_mode;
                a.bands = bands;
                a.bands_dirty = false;
                a.presets = presets;
                a.preset_id = None;
                a.preset_bands.clear();
                a.preset_children = None;
                if let Some((p, c)) = preset {
                    a.preset_id = Some(p.preset_id);
                    a.preset_master = p.master_gain;
                    a.preset_total = p.total_band_count;
                    a.preset_bands = p.bands;
                    a.preset_children = c;
                    a.preset_dirty = false;
                    a.preset_sel = None;
                }
                if a.online {
                    a.last_product = a.product.clone()
                } else {
                    a.set_toast("未收到有效响应", ToastKind::Error)
                }
            })
        });
    }

    pub fn load_preset(&mut self, id: u16) {
        let result = match self.device.as_mut() {
            Some(dev) => {
                let p = dev.v2_get_preset(id);
                let c = dev.v2_get_children(id).ok();
                p.map(|p| (p, c))
            }
            None => return,
        };
        match result {
            Ok((p, children)) => {
                self.preset_id = Some(id);
                self.preset_master = p.master_gain;
                self.preset_total = p.total_band_count.max(1);
                self.preset_bands = p.bands;
                self.preset_children = children;
                self.preset_dirty = false;
                self.preset_sel = None;
                self.set_toast(format!("已读取预设 {id}"), ToastKind::Ok);
            }
            Err(e) => self.set_toast(format!("读取预设失败: {e}"), ToastKind::Error),
        }
    }

    pub fn write_bands(&mut self) {
        let bands = self.bands.clone();
        let Some(dev) = self.device.as_mut() else {
            self.set_toast("没有连接设备", ToastKind::Error);
            return;
        };
        let mut written = 0usize;
        for b in &bands {
            match dev
                .get_peq_band(b.position)
                .and_then(|_| dev.set_peq_band(b))
                .and_then(|_| dev.get_peq_band(b.position))
                .and_then(|got| {
                    if protocol::encode_band_payload(&got)? == protocol::encode_band_payload(b)? {
                        Ok(())
                    } else {
                        Err(Error::Protocol("回读不符".into()))
                    }
                }) {
                Ok(()) => written += 1,
                Err(e) => {
                    self.set_toast(
                        format!("写入第 {} 段失败: {e}", b.position + 1),
                        ToastKind::Error,
                    );
                    return;
                }
            }
        }
        self.set_toast(format!("已写入 {written} 段 PEQ 并回读"), ToastKind::Ok);
        self.refresh_all();
    }

    pub fn save_preset(&mut self) {
        let Some(id) = self.preset_id else {
            self.set_toast("没有选中预设", ToastKind::Error);
            return;
        };
        let preset = PeqPreset {
            preset_id: id,
            master_gain: self.preset_master,
            total_band_count: self.preset_total.max(1),
            bands: self.preset_bands.clone(),
        };
        let res = match self.device.as_mut() {
            Some(dev) => dev
                .v2_get_preset(id)
                .and_then(|_| dev.v2_set_preset(&preset, protocol::MAX_HID_PAYLOAD))
                .and_then(|_| dev.v2_get_preset(id))
                .and_then(|got| {
                    if got.bands == preset.bands && got.master_gain == preset.master_gain {
                        Ok(())
                    } else {
                        Err(Error::Protocol("回读不符".into()))
                    }
                }),
            None => {
                self.set_toast("没有连接设备", ToastKind::Error);
                return;
            }
        };
        match res {
            Ok(()) => {
                self.set_toast(format!("已保存预设 {id}"), ToastKind::Ok);
                self.refresh_all();
            }
            Err(e) => self.set_toast(format!("保存预设失败: {e}"), ToastKind::Error),
        }
    }

    pub fn reset_preset(&mut self) {
        let Some(id) = self.preset_id else {
            return;
        };
        let res = match self.device.as_mut() {
            Some(dev) => dev
                .v2_get_preset(id)
                .and_then(|_| dev.v2_reset_preset(id))
                .and_then(|_| dev.v2_get_preset(id))
                .map(|_| ()),
            None => return,
        };
        match res {
            Ok(()) => {
                self.set_toast(format!("已重置预设 {id}"), ToastKind::Ok);
                self.load_preset(id);
            }
            Err(e) => self.set_toast(format!("重置预设失败: {e}"), ToastKind::Error),
        }
    }

    pub fn start_autoeq(&mut self, ctx: &egui::Context) {
        if self.ae_busy {
            return;
        }
        self.ae_busy = true;
        self.lab.clear_result();
        self.ae_error = None;
        self.ae_result = None;
        let name = self.ae_name.clone();
        let source = self.ae_source.clone();
        let rig = self.ae_rig.clone();
        let target = self.ae_target.clone();
        let shelves = self.remote.prefs.shelves;
        let tuning = self.lab.tuning;
        let pair = self.lab.pair();
        let reference = self.lab.reference_ids();
        let (measurement, file_target) = self.lab.imported_data();
        let (tx, rx) = mpsc::channel::<std::result::Result<AutoEqResponse, String>>();
        self.ae_rx = Some(rx);
        let ctx2 = ctx.clone();
        std::thread::spawn(move || {
            if let Some((a, b, n)) = pair {
                let result = (|| {
                    let a = crate::studio::resolve_measurement(a, [name, source, rig])?;
                    let b = crate::studio::resolve_measurement(b, reference)?;
                    crate::matching::fit(a, b, n)
                })();
                let _ = tx.send(result);
                ctx2.request_repaint();
                return;
            }
            let mut req = AutoEqRequest::new(&name, &source, &rig, &target);
            if shelves {
                req.parametric_eq_config = "8_PEAKING_WITH_SHELVES".into()
            }
            req.response.fr_fields = [
                "frequency",
                "raw",
                "target",
                "equalized_raw",
                "equalization",
            ]
            .map(str::to_string)
            .to_vec();
            req.response.fr_f_step = 1.02;
            req.tuning = crate::studio::request_tuning(tuning);
            let res =
                autoeq::equalize_with_curves(&req, measurement.as_ref(), file_target.as_ref())
                    .map_err(|e| e.to_string());
            let _ = tx.send(res);
            ctx2.request_repaint();
        });
    }

    pub fn poll_autoeq(&mut self) {
        let mut done: Option<std::result::Result<AutoEqResponse, String>> = None;
        if let Some(rx) = &self.ae_rx {
            match rx.try_recv() {
                Ok(r) => done = Some(r),
                Err(mpsc::TryRecvError::Empty) => return,
                Err(mpsc::TryRecvError::Disconnected) => {
                    done = Some(Err("AutoEQ 线程意外退出".into()))
                }
            }
        }
        if let Some(r) = done {
            self.ae_rx = None;
            self.ae_busy = false;
            match r {
                Ok(resp) => {
                    if !self.lab.accept_curves(&resp.fr) {
                        self.ae_error = Some(
                            "接口未返回完整的真实频率、测量和目标数组；未生成可导入的草稿".into(),
                        );
                        self.set_toast("AutoEQ 返回曲线不完整", ToastKind::Error);
                        return;
                    }
                    self.lab.draft = resp.to_preset(self.ae_preset_id).bands;
                    let count = self.lab.draft.len();
                    self.lab.changed = false;
                    self.ae_result = Some(resp);
                    self.ae_error = None;
                    self.set_toast(format!("AutoEQ 已生成 {count} 段 PEQ"), ToastKind::Ok);
                }
                Err(e) => {
                    self.ae_error = Some(e.clone());
                    self.set_toast(format!("AutoEQ 失败: {e}"), ToastKind::Error);
                }
            }
        }
    }

    pub fn apply_autoeq(&mut self) {
        let Some(resp) = self.ae_result.clone() else {
            return;
        };
        let mut bands = if self.lab.draft.is_empty() {
            resp.to_preset(self.ae_preset_id).bands
        } else {
            self.lab.draft.clone()
        };
        let mut limited = 0;
        if self.k17 {
            for b in &mut bands {
                let original = (b.frequency, b.gain, b.q_value);
                b.q_value = b.q_value.clamp(0.4, 128.);
                b.gain = b.gain.clamp(-24., 12.);
                b.frequency = b.frequency.clamp(19.7, 20600.);
                limited += usize::from(original != (b.frequency, b.gain, b.q_value));
            }
        } else if bands.len() != self.peq_count as usize {
            self.set_toast("设备段数不匹配", ToastKind::Error);
            return;
        }
        self.bands = bands;
        self.bands_dirty = true;
        self.page = Page::Equalizer;
        self.selected_band = None;
        if limited == 0 {
            self.set_toast("已导入本地草稿，未写设备；前级请另行调整", ToastKind::Info);
        } else {
            self.set_toast(
                format!("已导入草稿，{limited} 段按 K17 范围限幅，未写设备"),
                ToastKind::Info,
            );
        }
    }

    pub fn background(&mut self, job: impl FnOnce() -> Completion + Send + 'static) {
        let (tx, rx) = mpsc::channel();
        self.busy = Some(rx);
        std::thread::spawn(move || {
            let _ = tx.send(job());
        });
    }
    fn sidebar(&mut self, ui: &mut egui::Ui) {
        ui.add_space(6.0);
        // Brand
        ui.horizontal(|ui| {
            let (rect, _) = ui.allocate_exact_size(Vec2::new(40.0, 40.0), Sense::hover());
            ui.painter().rect_filled(rect, CornerRadius::same(11), RED);
            ui.painter().text(
                rect.center(),
                Align2::CENTER_CENTER,
                "F",
                FontId::proportional(23.0),
                Color32::WHITE,
            );
            ui.add_space(2.0);
            ui.vertical(|ui| {
                ui.add_space(2.0);
                ui.label(RichText::new("FIIO").size(17.0).strong().color(TEXT));
                ui.label(RichText::new("CONTROL STUDIO").size(9.0).color(MUTED));
            });
        });
        ui.add_space(22.0);
        ui.label(RichText::new("导航").size(10.5).color(DIM));
        ui.add_space(4.0);

        let items: [(Page, NavIcon, &str); 6] = [
            (Page::Dashboard, NavIcon::Dashboard, "设备总览"),
            (Page::Remote, NavIcon::Dashboard, "工作模式与播放"),
            (Page::Equalizer, NavIcon::Equalizer, "均衡器 PEQ"),
            (Page::Presets, NavIcon::Presets, "预设管理"),
            (Page::AutoEq, NavIcon::AutoEq, "AutoEQ 调音"),
            (Page::Settings, NavIcon::Settings, "连接与设置"),
        ];
        for (page, icon, label) in items {
            if nav_item(ui, label, icon, self.page == page).clicked() {
                self.page = page;
            }
        }

        // Bottom device card
        let avail = ui.available_height();
        if avail > 168.0 {
            ui.add_space(avail - 168.0);
        } else {
            ui.add_space(12.0);
        }
        ui.label(RichText::new("当前设备").size(10.5).color(DIM));
        ui.add_space(4.0);
        let mut do_reconnect = false;
        card_soft().show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                let (color, text) = if self.online {
                    match self.backend {
                        BackendKind::Real => (
                            GREEN,
                            if self.k17 {
                                "串口已连接"
                            } else {
                                "HID 已连接"
                            },
                        ),
                        BackendKind::Mock => (AMBER, "模拟模式"),
                    }
                } else {
                    (DIM, "未连接")
                };
                let (rect, _) = ui.allocate_exact_size(Vec2::new(10.0, 10.0), Sense::hover());
                ui.painter().circle_filled(rect.center(), 4.0, color);
                ui.label(RichText::new(text).size(11.5).color(color));
            });
            ui.add_space(2.0);
            ui.label(RichText::new(&self.product).size(14.5).strong().color(TEXT));
            ui.add_space(1.0);
            ui.label(RichText::new(&self.transport_desc).size(10.5).color(MUTED));
            ui.add_space(8.0);
            if ui
                .add_sized(
                    Vec2::new(ui.available_width(), 28.0),
                    ghost_button("重新连接"),
                )
                .clicked()
            {
                do_reconnect = true;
            }
        });
        if do_reconnect {
            let pref = self.pref;
            match self.reconnect_with(pref) {
                Ok(()) => self.set_toast("正在读取设备", ToastKind::Info),
                Err(e) => self.set_toast(format!("重连失败: {e}"), ToastKind::Error),
            }
        }
    }

    fn main_area(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        // Background glow
        let rect = ui.max_rect();
        self.wallpaper.draw(ui, rect);
        ui.painter().circle_filled(
            Pos2::new(rect.right() - 90.0, rect.top() - 60.0),
            300.0,
            Color32::from_rgba_unmultiplied(219, 25, 63, 16),
        );
        ui.painter().circle_filled(
            Pos2::new(rect.right() - 20.0, rect.top() + 260.0),
            220.0,
            Color32::from_rgba_unmultiplied(99, 140, 255, 10),
        );

        let (title, subtitle) = match self.page {
            Page::Remote => ("网络遥控", "电脑通过局域网直连 K17 · PEQ 使用独立串口"),
            Page::Dashboard => ("设备总览", "FIIO 设备状态、核心参数与快捷控制"),
            Page::Equalizer if self.k17 => (
                "自定义 EQ",
                "点击频点定位频段，拖动调节频率与增益。保存后写入设备。",
            ),
            Page::Equalizer => ("均衡器 PEQ", "拖动频点编辑草稿，确认后写入"),
            Page::Presets => ("预设管理", "选择均衡器，管理设备预设"),
            Page::AutoEq => ("自动 EQ", "选择两款耳机进行模拟，或使用目标模板调音。"),
            Page::Settings => ("连接与设置", "传输方式、串口参数与关于信息"),
        };

        ui.add_space(8.0);
        let mut do_refresh = false;
        // Reserve action space by measured chip width; don't let a long subtitle
        // (or the status row) push refresh outside the window at higher DPI.
        let (status_text, status_color) = match self.backend {
            BackendKind::Mock => ("模拟设备", AMBER),
            _ if self.page == Page::Remote => ("局域网", BLUE),
            _ if self.busy.is_some() => ("读取 / 校验中", AMBER),
            _ if self.online => ("设备在线", GREEN),
            _ => ("离线", AMBER),
        };
        let title_block = |ui: &mut egui::Ui| {
            ui.set_min_width(ui.available_width());
            ui.label(RichText::new(title).size(25.).strong().color(TEXT));
            ui.add(egui::Label::new(RichText::new(subtitle).size(13.5).color(MUTED)).wrap());
        };
        let firmware = format!("FW {}", self.firmware);
        let mut chip_texts = vec![self.product.as_str(), status_text];
        if !self.k17 {
            chip_texts.push(&firmware);
        }
        let action_w = chip_texts
            .into_iter()
            .map(|text| {
                ui.painter()
                    .layout_no_wrap(text.to_owned(), FontId::proportional(11.5), TEXT)
                    .size()
                    .x
                    + 16.
                    + ui.spacing().item_spacing.x
            })
            .sum::<f32>()
            + 105.;
        let mut actions = |ui: &mut egui::Ui| {
            chip(ui, &self.product, RED2);
            if !self.k17 {
                chip(ui, &firmware, TEXT2);
            }
            chip(ui, status_text, status_color);
            if ui.add(ghost_button("刷新")).clicked() {
                do_refresh = true;
            }
        };
        let available = ui.available_width();
        if available - action_w < 450. {
            title_block(ui);
            ui.horizontal_wrapped(&mut actions);
        } else {
            ui.horizontal(|ui| {
                ui.allocate_ui_with_layout(
                    egui::vec2(available - action_w - ui.spacing().item_spacing.x, 0.),
                    Layout::top_down(Align::Min),
                    title_block,
                );
                ui.horizontal_wrapped(&mut actions);
            });
        }
        if do_refresh && self.page == Page::Remote {
            if self.backend != BackendKind::Mock {
                self.remote.refresh(ctx)
            }
        } else if do_refresh && self.busy.is_none() {
            if self.k17 && self.bands_dirty {
                self.pending = Some(Action::Read)
            } else {
                self.refresh_all();
            }
        }
        ui.add_space(6.0);
        h_line(ui);
        ui.add_space(10.0);

        egui::ScrollArea::vertical()
            .id_salt(format!("page-{}", self.page as u8))
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                if self.busy.is_some() && self.page != Page::Remote {
                    ui.disable();
                }
                match self.page {
                    Page::Remote if self.backend == BackendKind::Mock => {
                        ui.label("模拟模式下不连接局域网。");
                    }
                    Page::Remote => self.remote.ui(ui),
                    Page::Dashboard => pages::dashboard(self, ui, ctx),
                    Page::Equalizer => pages::equalizer(self, ui),
                    Page::Presets => pages::presets(self, ui),
                    Page::AutoEq => pages::autoeq(self, ui, ctx),
                    Page::Settings => pages::settings(self, ui),
                }
                ui.add_space(18.0);
            });

        // Floating toast
        if let Some(t) = &self.toast {
            let color = match t.kind {
                ToastKind::Info => BLUE,
                ToastKind::Ok => GREEN,
                ToastKind::Error => RED2,
            };
            let painter = ctx.layer_painter(LayerId::new(Order::Foreground, Id::new("toast")));
            let galley = painter.layout_no_wrap(t.text.clone(), FontId::proportional(12.5), TEXT);
            let size = galley.size() + Vec2::new(34.0, 18.0);
            let c = ctx.content_rect();
            let rect = Rect::from_min_size(
                Pos2::new(c.right() - size.x - 22.0, c.bottom() - size.y - 18.0),
                size,
            );
            painter.rect_filled(rect, CornerRadius::same(10), CARD3);
            painter.rect_stroke(
                rect,
                CornerRadius::same(10),
                Stroke::new(1.0, alpha(color, 130)),
                egui::StrokeKind::Inside,
            );
            painter.circle_filled(Pos2::new(rect.left() + 14.0, rect.center().y), 4.0, color);
            painter.galley(
                Pos2::new(rect.left() + 24.0, rect.center().y - galley.size().y / 2.0),
                galley,
                color,
            );
        }
    }
}

fn load_texture(ctx: &egui::Context, name: &str, bytes: &[u8]) -> Option<egui::TextureHandle> {
    let img = image::load_from_memory(bytes).ok()?.to_rgba8();
    let size = [img.width() as usize, img.height() as usize];
    let pixels = img.into_raw();
    let color_image = egui::ColorImage::from_rgba_unmultiplied(size, &pixels);
    Some(ctx.load_texture(name, color_image, egui::TextureOptions::LINEAR))
}

impl eframe::App for StudioApp {
    fn save(&mut self, storage: &mut dyn eframe::Storage) {
        if std::env::var_os("FIIO_STUDIO_MOCK").is_none() {
            if let Ok(wall) = serde_json::to_string(&self.wallpaper) {
                storage.set_string("wall21", wall)
            }
            if let Ok(v) = serde_json::to_string(&self.remote.prefs) {
                storage.set_string("prefs23", v)
            }
            if let Ok(v) = serde_json::to_string(&self.lab.curves) {
                storage.set_string("curves23", v)
            }
            storage.set_string("k17_ip", self.remote.ip.clone());
            let data: Prefs = (
                self.page,
                self.pref,
                self.serial_port.clone(),
                self.serial_baud,
                self.report_id_override,
                self.names.clone(),
                self.counts.clone(),
                self.zoom,
                self.last_product.clone(),
            );
            if let Ok(v) = serde_json::to_string(&data) {
                storage.set_string("studio21", v)
            }
        }
    }
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.poll_autoeq();
        if let Some(rx) = &self.busy {
            match rx.try_recv() {
                Ok(f) => {
                    self.busy = None;
                    f(self)
                }
                Err(mpsc::TryRecvError::Empty) => {
                    ctx.request_repaint_after(Duration::from_millis(60))
                }
                Err(_) => {
                    self.busy = None;
                    self.online = false;
                    self.set_toast("设备任务异常退出", ToastKind::Error)
                }
            }
        }
        self.remote.poll(&ctx);
        self.confirm(&ctx);
        if self.mini {
            egui::CentralPanel::default().show(ui, |ui| self.widget(ui));
            return;
        }

        if self.ae_busy {
            ctx.request_repaint_after(Duration::from_millis(120));
        }
        if let Some(t) = &self.toast {
            if t.at.elapsed().as_secs_f32()
                > if matches!(t.kind, ToastKind::Error) {
                    5.0
                } else {
                    self.remote.prefs.seconds as f32
                }
            {
                self.toast = None;
            } else {
                ctx.request_repaint_after(Duration::from_millis(250));
            }
        }

        egui::Panel::left("sidebar")
            .exact_size(if ctx.content_rect().width() < 1150. {
                188.
            } else {
                216.
            })
            .resizable(false)
            .frame(Frame::new().fill(SIDEBAR).inner_margin(Margin {
                left: 14,
                right: 14,
                top: 16,
                bottom: 14,
            }))
            .show(ui, |ui| self.sidebar(ui));

        egui::CentralPanel::default()
            .frame(Frame::new().fill(BG).inner_margin(Margin {
                left: 24,
                right: 24,
                top: 14,
                bottom: 8,
            }))
            .show(ui, |ui| self.main_area(ui, &ctx));
    }
}

fn nav_item(ui: &mut egui::Ui, label: &str, icon: NavIcon, selected: bool) -> egui::Response {
    let width = ui.available_width();
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, 44.0), Sense::click());
    let painter = ui.painter_at(rect);
    if selected {
        painter.rect_filled(
            rect.shrink2(Vec2::new(0.0, 2.0)),
            CornerRadius::same(11),
            Color32::from_rgba_unmultiplied(219, 25, 63, 34),
        );
        let bar = Rect::from_min_max(
            Pos2::new(rect.left(), rect.top() + 11.0),
            Pos2::new(rect.left() + 3.0, rect.bottom() - 11.0),
        );
        painter.rect_filled(bar, CornerRadius::same(2), RED2);
    } else if resp.hovered() {
        painter.rect_filled(
            rect.shrink2(Vec2::new(0.0, 2.0)),
            CornerRadius::same(11),
            Color32::from_rgb(20, 23, 31),
        );
    }
    let fg = if selected { RED2 } else { MUTED };
    draw_icon(
        &painter,
        icon,
        Pos2::new(rect.left() + 24.0, rect.center().y),
        fg,
    );
    painter.text(
        Pos2::new(rect.left() + 44.0, rect.center().y),
        Align2::LEFT_CENTER,
        label,
        FontId::proportional(13.5),
        if selected { TEXT } else { TEXT2 },
    );
    resp
}

fn draw_icon(painter: &egui::Painter, icon: NavIcon, c: Pos2, color: Color32) {
    let stroke = Stroke::new(1.7, color);
    match icon {
        NavIcon::Dashboard => {
            for (dx, dy) in [(-6.0, -6.0), (1.0, -6.0), (-6.0, 1.0), (1.0, 1.0)] {
                let r = Rect::from_min_size(Pos2::new(c.x + dx, c.y + dy), Vec2::new(6.0, 6.0));
                painter.rect_stroke(r, CornerRadius::same(2), stroke, egui::StrokeKind::Inside);
            }
        }
        NavIcon::Equalizer => {
            let xs = [-5.0f32, 0.0, 5.0];
            let knobs = [-3.0f32, 3.0, -1.0];
            for i in 0..3 {
                let x = c.x + xs[i];
                painter.line_segment(
                    [Pos2::new(x, c.y - 7.0), Pos2::new(x, c.y + 7.0)],
                    Stroke::new(1.6, color),
                );
                painter.circle_filled(Pos2::new(x, c.y + knobs[i]), 2.4, color);
            }
        }
        NavIcon::Presets => {
            for (i, w) in [(-1.0f32, 13.0f32), (0.0, 10.0), (1.0, 13.0)] {
                let y = c.y + i * 5.0 - 5.0;
                let r = Rect::from_min_size(Pos2::new(c.x - 7.0, y - 1.5), Vec2::new(w, 3.0));
                painter.rect_filled(r, CornerRadius::same(2), color);
            }
        }
        NavIcon::AutoEq => {
            let pts = vec![
                Pos2::new(c.x - 8.0, c.y + 4.0),
                Pos2::new(c.x - 4.0, c.y - 5.0),
                Pos2::new(c.x, c.y + 2.0),
                Pos2::new(c.x + 4.0, c.y - 4.0),
                Pos2::new(c.x + 8.0, c.y + 3.0),
            ];
            painter.add(egui::Shape::line(pts, stroke));
        }
        NavIcon::Settings => {
            for i in 0..3 {
                let y = c.y - 6.0 + i as f32 * 6.0;
                painter.line_segment(
                    [Pos2::new(c.x - 8.0, y), Pos2::new(c.x + 8.0, y)],
                    Stroke::new(1.5, color),
                );
                let kx = match i {
                    0 => -3.0,
                    1 => 4.0,
                    _ => 0.0,
                };
                painter.circle_filled(Pos2::new(c.x + kx, y), 2.3, color);
            }
        }
    }
}

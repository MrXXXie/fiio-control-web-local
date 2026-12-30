use eframe::egui::{self, Color32, Rect, TextureHandle};
use serde::{Deserialize, Serialize};
#[derive(Serialize, Deserialize)]
pub struct Wallpaper {
    path: String,
    alpha: u8,
    blur: f32,
    #[serde(skip)]
    texture: Option<TextureHandle>,
    #[serde(skip)]
    error: String,
}
impl Default for Wallpaper {
    fn default() -> Self {
        Self {
            path: String::new(),
            alpha: 70,
            blur: 3.,
            texture: None,
            error: String::new(),
        }
    }
}
impl Wallpaper {
    pub fn load(&mut self, ctx: &egui::Context) {
        self.texture = None;
        if self.path.is_empty() {
            return;
        }
        let result = (|| {
            let mut reader = image::ImageReader::open(self.path.trim_matches('"')).ok()?;
            let mut limits = image::Limits::default();
            limits.max_alloc = Some(128 * 1024 * 1024);
            limits.max_image_width = Some(12000);
            limits.max_image_height = Some(12000);
            reader.limits(limits);
            let mut img = reader.decode().ok()?.thumbnail(1600, 1000);
            if self.blur > 0. {
                img = img.blur(self.blur)
            }
            let data = egui::ColorImage::from_rgba_unmultiplied(
                [img.width() as usize, img.height() as usize],
                img.to_rgba8().as_raw(),
            );
            Some(ctx.load_texture("wallpaper", data, Default::default()))
        })();
        self.error = if result.is_none() {
            "无法打开图片，请使用本地 PNG 或 JPG".into()
        } else {
            String::new()
        };
        self.texture = result;
    }
    pub fn draw(&self, ui: &egui::Ui, rect: Rect) {
        if let Some(t) = &self.texture {
            let ratio = rect.aspect_ratio() / t.aspect_ratio();
            let uv = Rect::from_center_size(
                egui::pos2(0.5, 0.5),
                egui::vec2(ratio.min(1.), (1. / ratio).min(1.)),
            );
            ui.painter()
                .image(t.id(), rect, uv, Color32::from_white_alpha(self.alpha));
        }
    }
    pub fn settings(&mut self, ui: &mut egui::Ui) {
        if let Some(path) = ui.input(|i| i.raw.dropped_files.first().and_then(|f| f.path.clone())) {
            self.path = path.to_string_lossy().into_owned();
            self.load(ui.ctx())
        }
        ui.horizontal_wrapped(|ui| {
            ui.label("本地壁纸");
            ui.add(egui::TextEdit::singleline(&mut self.path).hint_text("粘贴路径或拖入图片"));
            if ui.button("应用").clicked() {
                self.load(ui.ctx())
            }
            if ui.button("恢复默认").clicked() {
                *self = Self::default()
            }
        });
        ui.horizontal_wrapped(|ui| {
            ui.add(egui::Slider::new(&mut self.alpha, 0..=180).text("不透明度"));
            if ui
                .add(egui::Slider::new(&mut self.blur, 0.0..=12.).text("模糊"))
                .drag_stopped()
            {
                self.load(ui.ctx())
            }
        });
        if !self.error.is_empty() {
            ui.colored_label(crate::theme::AMBER, &self.error);
        }
    }
}

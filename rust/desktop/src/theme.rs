//! FIIO Control Studio visual theme (FiiO app inspired: deep dark + FiiO red).

use eframe::egui::{
    self, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Frame, Margin,
    RichText, Stroke, Style, TextStyle, Visuals,
};
use std::sync::Arc;

pub const BG: Color32 = Color32::from_rgb(13, 15, 20);
pub const SIDEBAR: Color32 = Color32::from_rgb(18, 20, 27);
pub const CARD: Color32 = Color32::from_rgb(22, 25, 33);
pub const CARD2: Color32 = Color32::from_rgb(29, 33, 43);
pub const CARD3: Color32 = Color32::from_rgb(39, 45, 58);
pub const LINE: Color32 = Color32::from_rgb(49, 55, 69);
pub const LINE_SOFT: Color32 = Color32::from_rgb(37, 42, 54);
pub const TEXT: Color32 = Color32::from_rgb(242, 244, 248);
pub const TEXT2: Color32 = Color32::from_rgb(196, 201, 214);
pub const MUTED: Color32 = Color32::from_rgb(169, 177, 193);
pub const DIM: Color32 = Color32::from_rgb(156, 166, 184);
pub const RED: Color32 = Color32::from_rgb(211, 24, 62);
pub const RED2: Color32 = Color32::from_rgb(255, 83, 112);
pub const GREEN: Color32 = Color32::from_rgb(79, 209, 161);
pub const AMBER: Color32 = Color32::from_rgb(233, 180, 90);
pub const BLUE: Color32 = Color32::from_rgb(103, 175, 255);

pub fn alpha(c: Color32, a: u8) -> Color32 {
    Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), a)
}

pub fn install_fonts(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    let candidates: [(&str, &str, u32); 4] = [
        ("msyh", r"C:\Windows\Fonts\msyh.ttc", 0),
        ("simhei", r"C:\Windows\Fonts\simhei.ttf", 0),
        ("deng", r"C:\Windows\Fonts\Deng.ttf", 0),
        ("simsun", r"C:\Windows\Fonts\simsun.ttc", 0),
    ];
    for (name, path, index) in candidates {
        if let Ok(bytes) = std::fs::read(path) {
            let mut data = FontData::from_owned(bytes);
            data.index = index;
            fonts.font_data.insert(name.to_owned(), Arc::new(data));
            fonts
                .families
                .entry(FontFamily::Proportional)
                .or_default()
                .push(name.to_owned());
            fonts
                .families
                .entry(FontFamily::Monospace)
                .or_default()
                .push(name.to_owned());
            break;
        }
    }
    egui_phosphor::add_to_fonts(&mut fonts, egui_phosphor::Variant::Regular);
    ctx.set_fonts(fonts);
}

pub fn install_style(ctx: &egui::Context) {
    let mut style: Style = (*ctx.global_style()).clone();
    let mut v = Visuals::dark();
    v.panel_fill = BG;
    v.window_fill = CARD;
    v.window_stroke = Stroke::new(1.0, LINE);
    v.extreme_bg_color = Color32::from_rgb(10, 12, 17);
    v.faint_bg_color = CARD2;
    v.selection.bg_fill = alpha(RED, 80);
    v.selection.stroke = Stroke::new(1.0, RED2);
    v.hyperlink_color = RED2;
    v.override_text_color = None;

    v.widgets.noninteractive.bg_fill = CARD;
    v.widgets.noninteractive.weak_bg_fill = CARD;
    v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, LINE_SOFT);
    v.widgets.noninteractive.fg_stroke = Stroke::new(1.0, TEXT2);
    v.widgets.noninteractive.corner_radius = CornerRadius::same(10);

    v.widgets.inactive.bg_fill = CARD2;
    v.widgets.inactive.weak_bg_fill = CARD2;
    v.widgets.inactive.bg_stroke = Stroke::new(1.0, LINE);
    v.widgets.inactive.fg_stroke = Stroke::new(1.0, TEXT2);
    v.widgets.inactive.corner_radius = CornerRadius::same(7);

    v.widgets.hovered.bg_fill = CARD3;
    v.widgets.hovered.weak_bg_fill = CARD3;
    v.widgets.hovered.bg_stroke = Stroke::new(1.0, alpha(RED2, 150));
    v.widgets.hovered.fg_stroke = Stroke::new(1.0, TEXT);
    v.widgets.hovered.corner_radius = CornerRadius::same(7);

    v.widgets.active.bg_fill = RED;
    v.widgets.active.weak_bg_fill = RED;
    v.widgets.active.bg_stroke = Stroke::new(1.0, RED2);
    v.widgets.active.fg_stroke = Stroke::new(1.0, Color32::WHITE);
    v.widgets.active.corner_radius = CornerRadius::same(7);

    v.widgets.open.bg_fill = CARD2;
    v.widgets.open.weak_bg_fill = CARD2;
    v.widgets.open.bg_stroke = Stroke::new(1.0, LINE);
    v.widgets.open.fg_stroke = Stroke::new(1.0, TEXT);
    v.widgets.open.corner_radius = CornerRadius::same(7);

    style.visuals = v;
    style.spacing.item_spacing = egui::vec2(10.0, 8.0);
    style.spacing.button_padding = egui::vec2(14.0, 7.0);
    style.spacing.interact_size = egui::vec2(36.0, 30.0);
    style.spacing.scroll.bar_width = 8.0;
    style.spacing.scroll.floating = true;

    style.text_styles.insert(
        TextStyle::Heading,
        FontId::new(25.0, FontFamily::Proportional),
    );
    style
        .text_styles
        .insert(TextStyle::Body, FontId::new(15.0, FontFamily::Proportional));
    style.text_styles.insert(
        TextStyle::Button,
        FontId::new(14.0, FontFamily::Proportional),
    );
    style.text_styles.insert(
        TextStyle::Small,
        FontId::new(12.5, FontFamily::Proportional),
    );
    style.text_styles.insert(
        TextStyle::Monospace,
        FontId::new(12.5, FontFamily::Monospace),
    );

    ctx.set_theme(egui::ThemePreference::Dark);
    ctx.all_styles_mut(|s| {
        *s = style.clone();
    });
    ctx.all_styles_mut(|s| {
        s.visuals.window_corner_radius = CornerRadius::same(14);
        s.visuals.menu_corner_radius = CornerRadius::same(10);
    });
}

pub fn card() -> Frame {
    Frame::new()
        .fill(CARD)
        .stroke(Stroke::new(1.0, LINE))
        .corner_radius(CornerRadius::same(12))
        .inner_margin(Margin::same(18))
}

pub fn card_soft() -> Frame {
    Frame::new()
        .fill(CARD2)
        .stroke(Stroke::new(1.0, LINE_SOFT))
        .corner_radius(CornerRadius::same(10))
        .inner_margin(Margin::same(14))
}

pub fn title(text: &str) -> RichText {
    RichText::new(text).size(18.0).strong().color(TEXT)
}

pub fn label(text: &str) -> RichText {
    RichText::new(text).size(14.).color(MUTED)
}

pub fn primary_button(text: &str) -> egui::Button<'static> {
    egui::Button::new(RichText::new(text).size(14.).strong().color(Color32::WHITE))
        .fill(RED)
        .stroke(Stroke::NONE)
        .corner_radius(CornerRadius::same(7))
        .min_size(egui::vec2(96.0, 32.0))
}

pub fn ghost_button(text: &str) -> egui::Button<'static> {
    egui::Button::new(RichText::new(text).size(14.).color(TEXT2))
        .fill(CARD2)
        .stroke(Stroke::new(1.0, LINE))
        .corner_radius(CornerRadius::same(7))
        .min_size(egui::vec2(84.0, 32.0))
}

pub fn warning_button(text: &str) -> egui::Button<'static> {
    egui::Button::new(
        RichText::new(text)
            .size(14.)
            .color(Color32::from_rgb(255, 186, 198)),
    )
    .fill(Color32::from_rgba_unmultiplied(211, 24, 62, 26))
    .stroke(Stroke::new(1.0, alpha(RED2, 110)))
    .corner_radius(CornerRadius::same(7))
    .min_size(egui::vec2(84.0, 32.0))
}

pub fn chip(ui: &mut egui::Ui, text: &str, color: Color32) {
    let galley = ui
        .painter()
        .layout_no_wrap(text.to_owned(), FontId::proportional(11.5), color);
    let size = galley.size() + egui::vec2(16.0, 7.0);
    let (rect, _) = ui.allocate_exact_size(size, egui::Sense::hover());
    ui.painter().rect_filled(
        rect,
        CornerRadius::same(10),
        Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), 24),
    );
    ui.painter()
        .galley(rect.center() - galley.size() / 2.0, galley, color);
}

pub fn h_line(ui: &mut egui::Ui) {
    let (rect, _) =
        ui.allocate_exact_size(egui::vec2(ui.available_width(), 1.0), egui::Sense::hover());
    ui.painter()
        .rect_filled(rect, CornerRadius::same(0), LINE_SOFT);
}

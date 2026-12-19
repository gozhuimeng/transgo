//! 配色与 egui 样式：浅色 / 深色 / 跟随系统。

use eframe::egui::{
    self, Color32, CornerRadius, FontFamily, FontId, Stroke, TextStyle, Theme, ThemePreference,
    Visuals,
};

#[derive(Debug, Clone, Copy)]
pub struct Palette {
    pub dark: bool,
    pub bg: Color32,
    pub card: Color32,
    pub card2: Color32,
    pub text: Color32,
    pub text2: Color32,
    pub muted: Color32,
    pub faint: Color32,
    pub border: Color32,
    pub accent: Color32,
    pub accent_soft: Color32,
    pub red: Color32,
    pub red_soft: Color32,
    pub green: Color32,
    pub amber: Color32,
    pub chip: Color32,
    pub input_bg: Color32,
}

pub fn is_dark_for(ctx: &egui::Context, theme_setting: &str) -> bool {
    match theme_setting {
        "dark" => true,
        "light" => false,
        _ => ctx.system_theme() == Some(Theme::Dark),
    }
}

pub fn palette(dark: bool) -> Palette {
    if dark {
        Palette {
            dark: true,
            bg: Color32::from_rgb(0x12, 0x18, 0x22),
            card: Color32::from_rgb(0x1a, 0x22, 0x30),
            card2: Color32::from_rgb(0x15, 0x1c, 0x28),
            text: Color32::from_rgb(0xe8, 0xed, 0xf5),
            text2: Color32::from_rgb(0xc0, 0xca, 0xdb),
            muted: Color32::from_rgb(0x8c, 0x99, 0xad),
            faint: Color32::from_rgb(0x63, 0x70, 0x86),
            border: Color32::from_rgba_unmultiplied(255, 255, 255, 24),
            accent: Color32::from_rgb(0x6b, 0x93, 0xff),
            accent_soft: Color32::from_rgba_unmultiplied(107, 147, 255, 38),
            red: Color32::from_rgb(0xff, 0x6b, 0x6b),
            red_soft: Color32::from_rgba_unmultiplied(255, 107, 107, 32),
            green: Color32::from_rgb(0x3e, 0xcf, 0x9a),
            amber: Color32::from_rgb(0xf0, 0xb0, 0x4b),
            chip: Color32::from_rgba_unmultiplied(255, 255, 255, 18),
            input_bg: Color32::from_rgb(0x14, 0x1b, 0x26),
        }
    } else {
        Palette {
            dark: false,
            bg: Color32::from_rgb(0xf5, 0xf7, 0xfb),
            card: Color32::WHITE,
            card2: Color32::from_rgb(0xf8, 0xf9, 0xfc),
            text: Color32::from_rgb(0x17, 0x20, 0x33),
            text2: Color32::from_rgb(0x3c, 0x49, 0x5e),
            muted: Color32::from_rgb(0x6d, 0x7b, 0x90),
            faint: Color32::from_rgb(0x99, 0xa5, 0xb6),
            border: Color32::from_rgba_unmultiplied(22, 32, 51, 22),
            accent: Color32::from_rgb(0x3f, 0x6f, 0xf2),
            accent_soft: Color32::from_rgba_unmultiplied(63, 111, 242, 28),
            red: Color32::from_rgb(0xdc, 0x4c, 0x4c),
            red_soft: Color32::from_rgba_unmultiplied(220, 76, 76, 26),
            green: Color32::from_rgb(0x14, 0x96, 0x6b),
            amber: Color32::from_rgb(0xc2, 0x7a, 0x12),
            chip: Color32::from_rgba_unmultiplied(22, 32, 51, 14),
            input_bg: Color32::from_rgb(0xf7, 0xf8, 0xfb),
        }
    }
}

pub fn apply_style(ctx: &egui::Context, p: Palette, font_scale_percent: u32) {
    ctx.set_theme(if p.dark {
        ThemePreference::Dark
    } else {
        ThemePreference::Light
    });
    let mut v: Visuals = if p.dark {
        Visuals::dark()
    } else {
        Visuals::light()
    };
    v.panel_fill = p.bg;
    v.window_fill = p.card;
    v.window_stroke = Stroke::new(1.0, p.border);
    v.window_corner_radius = CornerRadius::same(12);
    v.menu_corner_radius = CornerRadius::same(10);
    v.extreme_bg_color = p.input_bg;
    v.faint_bg_color = p.card2;
    v.warn_fg_color = p.amber;
    v.error_fg_color = p.red;
    v.hyperlink_color = p.accent;
    v.selection.bg_fill = p.accent_soft;
    v.selection.stroke = Stroke::new(1.0, p.accent);
    v.widgets.noninteractive.bg_fill = p.bg;
    v.widgets.noninteractive.weak_bg_fill = p.bg;
    v.widgets.noninteractive.fg_stroke = Stroke::new(1.0, p.text);
    v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, p.border);
    v.widgets.noninteractive.corner_radius = CornerRadius::same(9);
    for w in [
        &mut v.widgets.inactive,
        &mut v.widgets.hovered,
        &mut v.widgets.active,
        &mut v.widgets.open,
    ] {
        w.fg_stroke = Stroke::new(1.0, p.text);
        w.bg_stroke = Stroke::new(1.0, p.border);
        w.corner_radius = CornerRadius::same(8);
    }
    v.widgets.inactive.weak_bg_fill = p.card2;
    v.widgets.inactive.bg_fill = p.card2;
    v.widgets.hovered.weak_bg_fill = p.card;
    v.widgets.hovered.bg_fill = p.card;
    v.widgets.hovered.fg_stroke = Stroke::new(1.0, p.text);
    v.widgets.hovered.bg_stroke = Stroke::new(1.0, p.border);
    v.widgets.active.weak_bg_fill = p.accent_soft;
    v.widgets.active.bg_fill = p.accent_soft;
    v.widgets.active.fg_stroke = Stroke::new(1.2, p.accent);
    v.widgets.open.weak_bg_fill = p.accent_soft;
    v.widgets.open.bg_fill = p.accent_soft;
    ctx.set_visuals(v);

    let s = (font_scale_percent.clamp(80, 150) as f32) / 100.0;
    ctx.all_styles_mut(|style| {
        style.spacing.item_spacing = egui::vec2(8.0, 8.0);
        style.spacing.button_padding = egui::vec2(10.0, 5.0);
        style.spacing.interact_size.y = 30.0;
        style.text_styles.insert(
            TextStyle::Heading,
            FontId::new(20.0 * s, FontFamily::Proportional),
        );
        style.text_styles.insert(
            TextStyle::Body,
            FontId::new(14.0 * s, FontFamily::Proportional),
        );
        style.text_styles.insert(
            TextStyle::Button,
            FontId::new(13.2 * s, FontFamily::Proportional),
        );
        style.text_styles.insert(
            TextStyle::Small,
            FontId::new(11.2 * s, FontFamily::Proportional),
        );
        style.text_styles.insert(
            TextStyle::Monospace,
            FontId::new(12.2 * s, FontFamily::Monospace),
        );
    });
}

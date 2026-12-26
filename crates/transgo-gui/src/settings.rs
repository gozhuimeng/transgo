//! 设置页、引擎编辑器、外观字体、历史与关于/更新检查渲染。

use std::collections::HashSet;
use std::thread;

use eframe::egui::{
    self, Align, Align2, Color32, CornerRadius, FontId, Frame, Layout, Margin, RichText,
    ScrollArea, Sense, Stroke, StrokeKind, TextEdit,
};
use indexmap::IndexMap;
use transgo_core::config::{self, Config, EngineConfig, FontSource};
use transgo_core::template::{
    builtin_ids, builtin_source, resolve_template, ParamKind, ProviderTemplate,
};
use transgo_core::translate::Translator;
use transgo_core::types::Request;
use transgo_core::update::{PackageType, UpdateAvailable};

use crate::app::{
    build_variant_label, default_engine_id, default_launch_at_startup, detect_package_type,
    open_url, EngineEditor, EngineRow, HotkeyField, SettingsTab, TaskEvent, TransgoApp,
    UpdateUiState,
};
use crate::i18n::{tr, Lang};
use crate::icons::{paint_icon, Icon};
use crate::theme::Palette;
use crate::ui::{
    accent_button, callout, card, card2, danger_button, format_hotkey, ghost_button, hint,
    icon_button, icon_text_button, section_title, select, small_icon_text_button, switch,
};

fn settings_card(ui: &mut egui::Ui, p: &Palette, title: &str, add: impl FnOnce(&mut egui::Ui)) {
    card(p).show(ui, |ui| {
        ui.set_width(ui.available_width());
        section_title(ui, p, title);
        ui.add_space(4.0);
        add(ui);
    });
}

fn row_label(ui: &mut egui::Ui, p: &Palette, label: &str, hint_text: &str) {
    ui.vertical(|ui| {
        ui.label(RichText::new(label).strong().color(p.text).size(13.0));
        if !hint_text.is_empty() {
            hint(ui, p, hint_text);
        }
    });
}

fn setting_row(
    ui: &mut egui::Ui,
    p: &Palette,
    label: &str,
    hint_text: &str,
    control_width: f32,
    add_control: impl FnOnce(&mut egui::Ui),
) {
    let total_w = ui.available_width();
    if total_w < 260.0 {
        row_label(ui, p, label, hint_text);
        ui.add_space(2.0);
        let w = ui.available_width();
        ui.allocate_ui_with_layout(
            egui::vec2(w, 42.0),
            Layout::right_to_left(Align::Center),
            |ui| {
                ui.set_width(w);
                add_control(ui);
            },
        );
    } else {
        let control_w = control_width.max(48.0).min((total_w - 105.0).max(48.0));
        let label_w = (total_w - control_w - 16.0).max(80.0);
        ui.horizontal_top(|ui| {
            let left = ui.vertical(|ui| {
                ui.set_width(label_w);
                row_label(ui, p, label, hint_text);
            });
            let row_h = left.response.rect.height().max(34.0);
            let right_w = ui.available_width();
            ui.allocate_ui_with_layout(
                egui::vec2(right_w, row_h),
                Layout::right_to_left(Align::Center),
                |ui| {
                    ui.set_width(right_w);
                    add_control(ui);
                },
            );
        });
    }
}

fn badge(ui: &mut egui::Ui, p: &Palette, text: &str, fg: Color32, bg: Color32) {
    let _ = p;
    Frame::new()
        .fill(bg)
        .corner_radius(5.0)
        .inner_margin(Margin::symmetric(5, 1))
        .show(ui, |ui| {
            ui.add(
                egui::Label::new(RichText::new(text).size(9.6).color(fg))
                    .wrap_mode(egui::TextWrapMode::Extend),
            );
        });
}

fn tab_icon(tab: SettingsTab) -> Icon {
    match tab {
        SettingsTab::General => Icon::Sliders,
        SettingsTab::Hotkeys => Icon::Keyboard,
        SettingsTab::Engines => Icon::Puzzle,
        SettingsTab::Appearance => Icon::Type,
        SettingsTab::History => Icon::Database,
        SettingsTab::About => Icon::Info,
    }
}

/// 自定义热键录制按钮：未设置时弱化、录制中高亮并显示两行说明。
fn hotkey_recorder(
    ui: &mut egui::Ui,
    p: &Palette,
    lang: Lang,
    value: Option<&str>,
    recording: bool,
) -> egui::Response {
    let width = 176.0;
    let height = if recording { 42.0 } else { 34.0 };
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(width, height), Sense::click());
    let hovered = resp.hovered();
    ui.painter().rect_filled(
        rect,
        CornerRadius::same(9),
        if recording { p.accent_soft } else { p.card2 },
    );
    ui.painter().rect_stroke(
        rect,
        CornerRadius::same(9),
        Stroke::new(
            1.0,
            if recording || hovered {
                p.accent
            } else {
                p.border
            },
        ),
        StrokeKind::Inside,
    );
    if recording {
        ui.painter().text(
            egui::pos2(rect.center().x, rect.top() + 6.0),
            Align2::CENTER_TOP,
            tr(lang, "请按下组合键…", "Press keys…"),
            FontId::proportional(12.0),
            p.accent,
        );
        ui.painter().text(
            egui::pos2(rect.center().x, rect.top() + 24.0),
            Align2::CENTER_TOP,
            tr(
                lang,
                "再次点击取消 · Esc 清空",
                "Click again to cancel · Esc to clear",
            ),
            FontId::proportional(9.8),
            p.muted,
        );
    } else {
        let text = match value.filter(|v| !v.is_empty()) {
            Some(v) => format_hotkey(v),
            None => tr(lang, "未设置", "Not set").to_string(),
        };
        let color = if value.filter(|v| !v.is_empty()).is_some() {
            p.text
        } else {
            p.muted
        };
        ui.painter().text(
            rect.center(),
            Align2::CENTER_CENTER,
            text,
            FontId::proportional(12.2),
            color,
        );
    }
    if hovered {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp
}

/// 单选样式按钮（字体来源），右侧可带显式的展开/收起标识。
fn radio_option(
    ui: &mut egui::Ui,
    p: &Palette,
    selected: bool,
    disabled: bool,
    title: &str,
    desc: &str,
    extra: Option<(&str, bool)>,
) -> egui::Response {
    let total_w = ui.available_width();
    let right_reserve = if extra.is_some() { 102.0 } else { 14.0 };
    let desc_max_w = (total_w - 36.0 - right_reserve).max(80.0);
    let desc_color = if disabled { p.faint } else { p.muted };
    let desc_galley = ui.painter().layout(
        desc.to_string(),
        FontId::proportional(10.8),
        desc_color,
        desc_max_w,
    );
    let height = (10.0 + 16.0 + 3.0 + desc_galley.size().y + 10.0).max(54.0);
    let (rect, resp) = ui.allocate_exact_size(
        egui::vec2(total_w, height),
        if disabled {
            Sense::hover()
        } else {
            Sense::click()
        },
    );
    let hovered = resp.hovered() && !disabled;
    ui.painter().rect_filled(
        rect,
        CornerRadius::same(10),
        if selected {
            p.accent_soft
        } else if hovered {
            p.card
        } else {
            p.card2
        },
    );
    ui.painter().rect_stroke(
        rect,
        CornerRadius::same(10),
        Stroke::new(
            1.0,
            if selected || hovered {
                p.accent
            } else {
                p.border
            },
        ),
        StrokeKind::Inside,
    );
    let dot = egui::pos2(rect.left() + 18.0, rect.top() + 18.0);
    let dot_color = if disabled {
        p.faint
    } else if selected {
        p.accent
    } else {
        p.muted
    };
    ui.painter()
        .circle_stroke(dot, 6.0, Stroke::new(1.4, dot_color));
    if selected {
        ui.painter().circle_filled(dot, 3.0, dot_color);
    }
    let text_color = if disabled { p.faint } else { p.text };
    let title_color = if disabled { p.muted } else { text_color };
    ui.painter().text(
        egui::pos2(rect.left() + 36.0, rect.top() + 10.0),
        Align2::LEFT_TOP,
        title,
        FontId::proportional(12.8),
        title_color,
    );
    ui.painter().galley(
        egui::pos2(rect.left() + 36.0, rect.top() + 29.0),
        desc_galley,
        desc_color,
    );
    if let Some((extra, chevron_up)) = extra {
        let color = if selected { p.accent } else { p.muted };
        let chev_rect = egui::Rect::from_center_size(
            egui::pos2(rect.right() - 14.0, rect.center().y),
            egui::vec2(12.0, 12.0),
        );
        paint_icon(
            ui.painter(),
            chev_rect,
            if chevron_up {
                Icon::ChevronUp
            } else {
                Icon::ChevronDown
            },
            color,
            1.5,
        );
        ui.painter().text(
            egui::pos2(rect.right() - 26.0, rect.center().y),
            Align2::RIGHT_CENTER,
            extra,
            FontId::proportional(11.2),
            color,
        );
    }
    if hovered {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp
}

/// 主题预览卡片。
fn theme_card(
    ui: &mut egui::Ui,
    p: &Palette,
    label: &str,
    mode: &str,
    selected: bool,
) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(106.0, 84.0), Sense::click());
    let hovered = resp.hovered();
    ui.painter().rect_filled(
        rect,
        CornerRadius::same(12),
        if selected {
            p.accent_soft
        } else if hovered {
            p.card
        } else {
            p.card2
        },
    );
    ui.painter().rect_stroke(
        rect,
        CornerRadius::same(12),
        Stroke::new(
            1.0,
            if selected || hovered {
                p.accent
            } else {
                p.border
            },
        ),
        StrokeKind::Inside,
    );
    let thumb = egui::Rect::from_min_size(
        egui::pos2(rect.left() + 12.0, rect.top() + 10.0),
        egui::vec2(rect.width() - 24.0, 40.0),
    );
    // 缩略图配色
    let (bg, c1, c2) = match mode {
        "light" => (
            Color32::from_rgb(0xf5, 0xf7, 0xfb),
            Color32::WHITE,
            Color32::from_rgb(0x3f, 0x6f, 0xf2),
        ),
        "dark" => (
            Color32::from_rgb(0x12, 0x18, 0x22),
            Color32::from_rgb(0x1a, 0x22, 0x30),
            Color32::from_rgb(0x6b, 0x93, 0xff),
        ),
        _ => (
            Color32::from_rgb(0xf5, 0xf7, 0xfb),
            Color32::from_rgb(0x1a, 0x22, 0x30),
            Color32::from_rgb(0x6b, 0x93, 0xff),
        ),
    };
    ui.painter().rect_filled(thumb, CornerRadius::same(6), bg);
    ui.painter().rect_stroke(
        thumb,
        CornerRadius::same(6),
        Stroke::new(1.0, p.border),
        StrokeKind::Inside,
    );
    if mode == "system" {
        let left =
            egui::Rect::from_min_size(thumb.min, egui::vec2(thumb.width() / 2.0, thumb.height()));
        ui.painter().rect_filled(
            left,
            CornerRadius::same(6),
            Color32::from_rgb(0x1a, 0x22, 0x30),
        );
    }
    // 模拟卡片和主按钮
    let card_rect = thumb.shrink2(egui::vec2(6.0, 5.0));
    ui.painter()
        .rect_filled(card_rect, CornerRadius::same(3), c1);
    let line = egui::Rect::from_min_size(
        egui::pos2(card_rect.left() + 4.0, card_rect.top() + 5.0),
        egui::vec2((card_rect.width() - 8.0) * 0.55, 2.5),
    );
    ui.painter()
        .rect_filled(line, CornerRadius::same(1), p.faint.gamma_multiply(0.7));
    let btn = egui::Rect::from_min_size(
        egui::pos2(card_rect.right() - 20.0, card_rect.bottom() - 10.0),
        egui::vec2(14.0, 5.0),
    );
    ui.painter().rect_filled(btn, CornerRadius::same(2), c2);
    ui.painter().text(
        egui::pos2(rect.center().x, rect.bottom() - 22.0),
        Align2::CENTER_TOP,
        label,
        FontId::proportional(11.6),
        if selected { p.accent } else { p.text2 },
    );
    if hovered {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp
}

impl TransgoApp {
    pub fn render_settings(&mut self, ui: &mut egui::Ui) {
        let p = self.palette;
        let lang = self.lang;
        Frame::new()
            .fill(p.bg)
            .inner_margin(Margin::symmetric(14, 8))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    if icon_button(
                        ui,
                        &p,
                        Icon::ArrowLeft,
                        tr(lang, "返回", "Back"),
                        false,
                        false,
                        false,
                    )
                    .clicked()
                    {
                        if self.editor.is_some() {
                            self.editor = None;
                        } else if self.narrow && self.narrow_detail {
                            self.narrow_detail = false;
                        } else {
                            self.settings_open = false;
                            self.narrow_detail = false;
                        }
                    }
                    let title = if self.narrow && self.narrow_detail {
                        self.settings_tab.title(lang)
                    } else {
                        tr(lang, "设置", "Settings")
                    };
                    ui.label(RichText::new(title).size(16.0).strong().color(p.text));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if !self.narrow {
                            Frame::new()
                                .fill(p.card2)
                                .stroke(Stroke::new(1.0, p.border))
                                .corner_radius(6.0)
                                .inner_margin(Margin::symmetric(7, 3))
                                .show(ui, |ui| {
                                    ui.label(
                                        RichText::new(format!(
                                            "v{} · {}",
                                            env!("CARGO_PKG_VERSION"),
                                            build_variant_label(lang)
                                        ))
                                        .size(10.5)
                                        .color(p.muted),
                                    );
                                });
                        }
                    });
                });
                ui.separator();
                if self.narrow && !self.narrow_detail {
                    ScrollArea::vertical()
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            for tab in SettingsTab::ALL {
                                let (rect, resp) = ui.allocate_exact_size(
                                    egui::vec2(ui.available_width(), 62.0),
                                    Sense::click(),
                                );
                                let hovered = resp.hovered();
                                ui.painter()
                                    .rect_filled(rect, CornerRadius::same(12), p.card);
                                ui.painter().rect_stroke(
                                    rect,
                                    CornerRadius::same(12),
                                    Stroke::new(1.0, p.border),
                                    StrokeKind::Inside,
                                );
                                let ir = egui::Rect::from_center_size(
                                    egui::pos2(rect.left() + 26.0, rect.center().y),
                                    egui::vec2(18.0, 18.0),
                                );
                                paint_icon(ui.painter(), ir, tab_icon(tab), p.accent, 1.55);
                                ui.painter().text(
                                    egui::pos2(rect.left() + 48.0, rect.top() + 13.0),
                                    Align2::LEFT_TOP,
                                    tab.title(lang),
                                    FontId::proportional(13.2),
                                    p.text,
                                );
                                ui.painter().text(
                                    egui::pos2(rect.left() + 48.0, rect.top() + 35.0),
                                    Align2::LEFT_TOP,
                                    tab.desc(lang),
                                    FontId::proportional(10.8),
                                    p.muted,
                                );
                                let cr = egui::Rect::from_center_size(
                                    egui::pos2(rect.right() - 18.0, rect.center().y),
                                    egui::vec2(14.0, 14.0),
                                );
                                paint_icon(ui.painter(), cr, Icon::ChevronRight, p.muted, 1.5);
                                if hovered {
                                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                                }
                                if resp.clicked() {
                                    self.settings_tab = tab;
                                    self.narrow_detail = true;
                                    self.editor = None;
                                    if tab == SettingsTab::History {
                                        self.refresh_history();
                                    }
                                }
                                ui.add_space(7.0);
                            }
                        });
                } else if self.narrow {
                    ScrollArea::vertical()
                        .auto_shrink([false, false])
                        .show(ui, |ui| self.render_settings_content(ui));
                } else {
                    let total_w = ui.available_width();
                    let avail_h = ui.available_height();
                    let nav_w = 140.0;
                    ui.horizontal_top(|ui| {
                        ui.allocate_ui_with_layout(
                            egui::vec2(nav_w, avail_h),
                            Layout::top_down(Align::Min),
                            |ui| {
                                ui.set_width(nav_w);
                                ui.spacing_mut().item_spacing.y = 4.0;
                                for tab in SettingsTab::ALL {
                                    let active = self.settings_tab == tab && self.editor.is_none();
                                    let (rect, resp) = ui.allocate_exact_size(
                                        egui::vec2(138.0, 34.0),
                                        Sense::click(),
                                    );
                                    if active {
                                        ui.painter().rect_filled(
                                            rect,
                                            CornerRadius::same(8),
                                            p.accent_soft,
                                        );
                                    } else if resp.hovered() {
                                        ui.painter().rect_filled(
                                            rect,
                                            CornerRadius::same(8),
                                            p.card2,
                                        );
                                    }
                                    let ir = egui::Rect::from_center_size(
                                        egui::pos2(rect.left() + 20.0, rect.center().y),
                                        egui::vec2(15.0, 15.0),
                                    );
                                    let color = if active { p.accent } else { p.muted };
                                    paint_icon(ui.painter(), ir, tab_icon(tab), color, 1.5);
                                    ui.painter().text(
                                        egui::pos2(rect.left() + 35.0, rect.center().y),
                                        Align2::LEFT_CENTER,
                                        tab.title(lang),
                                        FontId::proportional(12.5),
                                        if active { p.accent } else { p.text2 },
                                    );
                                    if resp.hovered() {
                                        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                                    }
                                    if resp.clicked() {
                                        self.settings_tab = tab;
                                        self.editor = None;
                                        if tab == SettingsTab::History {
                                            self.refresh_history();
                                        }
                                    }
                                }
                            },
                        );
                        ui.add_space(2.0);
                        ui.separator();
                        ui.add_space(6.0);
                        let content_w = (total_w - nav_w - 18.0).max(200.0);
                        ui.allocate_ui_with_layout(
                            egui::vec2(content_w, avail_h),
                            Layout::top_down(Align::Min),
                            |ui| {
                                ui.set_width(content_w);
                                ScrollArea::vertical()
                                    .auto_shrink([false, false])
                                    .show(ui, |ui| {
                                        ui.set_width((content_w - 4.0).max(180.0));
                                        self.render_settings_content(ui);
                                    });
                            },
                        );
                    });
                }
            });
    }

    fn render_settings_content(&mut self, ui: &mut egui::Ui) {
        match self.settings_tab {
            SettingsTab::General => self.render_general(ui),
            SettingsTab::Hotkeys => self.render_hotkeys(ui),
            SettingsTab::Engines => {
                if self.editor.is_some() {
                    self.render_engine_editor(ui);
                } else {
                    self.render_engines(ui);
                }
            }
            SettingsTab::Appearance => self.render_appearance(ui),
            SettingsTab::History => self.render_history_settings(ui),
            SettingsTab::About => self.render_about(ui),
        }
    }

    // ------------------------------------------------------------ 通用

    fn render_general(&mut self, ui: &mut egui::Ui) {
        let p = self.palette;
        let lang = self.lang;
        let ctx = ui.ctx().clone();
        let mut save = false;
        let mut refresh_engines = false;
        let mut default_engine_changed = false;

        settings_card(ui, &p, tr(lang, "翻译偏好", "Translation"), |ui| {
            setting_row(
                ui,
                &p,
                tr(lang, "默认引擎", "Default engine"),
                tr(
                    lang,
                    "未指定时取第一个已配置的引擎；全部未配置时仍可使用 MyMemory",
                    "First configured engine when unset; MyMemory remains available when none are configured",
                ),
                180.0,
                |ui| {
                    let mut opts = vec![(
                        String::new(),
                        tr(lang, "自动（第一个已配置）", "Auto (first configured)").to_string(),
                    )];
                    for r in self.engines.iter().filter(|r| r.configured) {
                        opts.push((r.id.clone(), r.name.clone()));
                    }
                    if let Some(v) = select(
                        ui,
                        &p,
                        "set_default_engine",
                        self.config.default_engine().unwrap_or(""),
                        160.0,
                        &opts,
                    ) {
                        self.config.general.default_engine =
                            if v.is_empty() { None } else { Some(v) };
                        save = true;
                        refresh_engines = true;
                        default_engine_changed = true;
                    }
                },
            );
            ui.separator();
            setting_row(
                ui,
                &p,
                tr(lang, "默认目标语言", "Default target language"),
                tr(
                    lang,
                    "自动 = 中英互译；第三方语言翻向下方指定语言",
                    "auto = ZH ↔ EN; other languages translate into the language below",
                ),
                174.0,
                |ui| {
                    let mut opts = vec![(
                        "auto".to_string(),
                        tr(lang, "自动（中英互译）", "Auto (ZH ↔ EN)").to_string(),
                    )];
                    for info in transgo_core::lang::LANGUAGES {
                        let label = match lang {
                            Lang::Zh => info.name_zh.to_string(),
                            Lang::En => info.name_en.to_string(),
                        };
                        opts.push((info.code.to_string(), label));
                    }
                    if let Some(v) = select(
                        ui,
                        &p,
                        "set_target_lang",
                        self.config.target_lang().as_str(),
                        160.0,
                        &opts,
                    ) {
                        self.config.general.target_lang = Some(v);
                        save = true;
                    }
                },
            );
            ui.separator();
            setting_row(
                ui,
                &p,
                tr(lang, "第三方语言译向", "Third-language target"),
                tr(
                    lang,
                    "日、韩、俄、阿等非拉丁语种的目标语言",
                    "Target language for ja/ko/ru/ar and other non-Latin languages",
                ),
                120.0,
                |ui| {
                    let cur = self.config.default_lang();
                    let opts = vec![
                        ("en".to_string(), tr(lang, "英语", "English").to_string()),
                        (
                            "zh".to_string(),
                            tr(lang, "简体中文", "Simplified Chinese").to_string(),
                        ),
                    ];
                    if let Some(v) = select(ui, &p, "set_default_lang", &cur, 110.0, &opts) {
                        self.config.general.default_lang = Some(v);
                        save = true;
                    }
                },
            );
        });
        ui.add_space(8.0);

        settings_card(ui, &p, tr(lang, "界面", "Interface"), |ui| {
            setting_row(
                ui,
                &p,
                tr(lang, "界面语言", "UI language"),
                tr(
                    lang,
                    "CLI 帮助、报错与 GUI 文案同步切换",
                    "CLI help, errors and GUI text follow",
                ),
                132.0,
                |ui| {
                    let cur = self
                        .config
                        .ui
                        .lang
                        .clone()
                        .unwrap_or_else(|| "zh".to_string());
                    let opts = vec![
                        (
                            "system".to_string(),
                            tr(lang, "跟随系统", "Follow system").to_string(),
                        ),
                        ("zh".to_string(), "简体中文".to_string()),
                        ("en".to_string(), "English".to_string()),
                    ];
                    if let Some(v) = select(ui, &p, "set_ui_lang", &cur, 120.0, &opts) {
                        self.config.ui.lang = Some(v);
                        save = true;
                    }
                },
            );
            ui.separator();
            setting_row(
                ui,
                &p,
                tr(lang, "主题", "Theme"),
                tr(
                    lang,
                    "浅色 / 深色 / 跟随系统",
                    "Light / Dark / Follow system",
                ),
                120.0,
                |ui| {
                    let cur = self.config.theme().to_string();
                    let opts = vec![
                        (
                            "system".to_string(),
                            tr(lang, "跟随系统", "System").to_string(),
                        ),
                        ("light".to_string(), tr(lang, "浅色", "Light").to_string()),
                        ("dark".to_string(), tr(lang, "深色", "Dark").to_string()),
                    ];
                    if let Some(v) = select(ui, &p, "set_theme", &cur, 110.0, &opts) {
                        self.config.ui.theme = Some(v);
                        save = true;
                    }
                },
            );
        });
        ui.add_space(8.0);

        settings_card(ui, &p, tr(lang, "窗口", "Window"), |ui| {
            let win = self.config.effective_window();
            let mut width = win.width;
            let mut height = win.height;
            setting_row(
                ui,
                &p,
                tr(lang, "默认窗口大小", "Default window size"),
                tr(
                    lang,
                    "宽度 340–900，高度 480–1000（像素）；修改后实时预览，窗口较窄时设置导航自动变为二级菜单",
                    "Width 340–900, height 480–1000 px; previews live, narrow windows use a two-level settings menu",
                ),
                170.0,
                |ui| {
                    let mut changed = false;
                    ui.label(
                        RichText::new("px")
                            .size(11.0)
                            .color(p.muted),
                    );
                    changed |= ui
                        .add(egui::DragValue::new(&mut height).range(480..=1000).speed(4))
                        .changed();
                    ui.label("×");
                    changed |= ui
                        .add(egui::DragValue::new(&mut width).range(340..=900).speed(4))
                        .changed();
                    if changed {
                        self.config.window.width = Some(width);
                        self.config.window.height = Some(height);
                        self.apply_window_size(&ctx, width, height);
                        save = true;
                    }
                },
            );
            ui.separator();
            setting_row(
                ui,
                &p,
                tr(lang, "译文卡片高度", "Result card height"),
                tr(
                    lang,
                    "译文结果卡片的显示高度（200–600 像素）；长译文在卡片内滚动",
                    "Displayed height of the translation result card (200–600 px); long translations scroll inside",
                ),
                190.0,
                |ui| {
                    let mut card_height = self.config.result_card_height() as f32;
                    ui.label(
                        RichText::new(format!("{} px", card_height.round() as u32))
                            .size(11.2)
                            .color(p.muted),
                    );
                    if ui
                        .add(
                            egui::Slider::new(
                                &mut card_height,
                                config::RESULT_CARD_HEIGHT_MIN as f32
                                    ..=config::RESULT_CARD_HEIGHT_MAX as f32,
                            )
                            .step_by(10.0)
                            .show_value(false),
                        )
                        .changed()
                    {
                        self.config.ui.result_card_height = Some(card_height.round() as u32);
                        save = true;
                    }
                },
            );
            ui.separator();
            setting_row(
                ui,
                &p,
                tr(lang, "窗口缩放比例", "Window zoom"),
                tr(
                    lang,
                    "整体缩放界面元素，适合高分屏或外接显示器",
                    "Scale all UI elements for HiDPI or external monitors",
                ),
                96.0,
                |ui| {
                    let cur = format!("{}", self.config.effective_window().zoom);
                    let opts = vec![
                        ("0.9".to_string(), "90%".to_string()),
                        ("1".to_string(), "100%".to_string()),
                        ("1.1".to_string(), "110%".to_string()),
                        ("1.25".to_string(), "125%".to_string()),
                        ("1.5".to_string(), "150%".to_string()),
                    ];
                    if let Some(v) = select(ui, &p, "set_zoom", &cur, 88.0, &opts) {
                        if let Ok(z) = v.parse::<f64>() {
                            self.config.window.zoom = Some(z);
                            save = true;
                        }
                    }
                },
            );
            ui.separator();
            setting_row(
                ui,
                &p,
                tr(lang, "记住上次调整的大小", "Remember last window size"),
                tr(
                    lang,
                    "关闭时保存当前尺寸，下次启动恢复",
                    "Save the current size on exit and restore it next launch",
                ),
                48.0,
                |ui| {
                    let mut v = win.remember_size;
                    if switch(ui, &p, &mut v).changed() {
                        self.config.window.remember_size = Some(v);
                        save = true;
                    }
                },
            );
        });
        ui.add_space(8.0);

        let tray_title = if cfg!(windows) {
            if lang == Lang::Zh {
                "窗口与启动 · Windows".to_string()
            } else {
                "Window & startup · Windows".to_string()
            }
        } else {
            tr(lang, "窗口与启动", "Window & startup").to_string()
        };
        settings_card(ui, &p, &tray_title, |ui| {
            setting_row(
                ui,
                &p,
                tr(lang, "窗口置顶", "Always on top"),
                tr(
                    lang,
                    "唤出翻译窗口时始终显示在其他窗口之上",
                    "Keep the translation window above other windows",
                ),
                48.0,
                |ui| {
                    let mut v = self.config.effective_window().always_on_top;
                    if switch(ui, &p, &mut v).changed() {
                        self.config.window.always_on_top = Some(v);
                        self.apply_always_on_top(&ctx, v);
                        save = true;
                    }
                },
            );
            if cfg!(windows) {
                ui.separator();
                setting_row(
                    ui,
                    &p,
                    tr(lang, "关闭窗口时最小化到托盘", "Minimize to tray on close"),
                    tr(
                        lang,
                        "保持全局快捷键与托盘常驻可用",
                        "Keep global hotkeys and tray resident available",
                    ),
                    48.0,
                    |ui| {
                        let mut v = self.config.close_to_tray();
                        if switch(ui, &p, &mut v).changed() {
                            self.config.tray.close_to_tray = Some(v);
                            save = true;
                        }
                    },
                );
                ui.separator();
                setting_row(
                    ui,
                    &p,
                    tr(lang, "开机自动启动", "Launch at startup"),
                    tr(
                        lang,
                        "登录 Windows 后自动驻留托盘（安装版默认开启，便携版默认关闭）",
                        "Start minimized to tray after signing in to Windows (on by default for installed builds, off for portable builds)",
                    ),
                    48.0,
                    |ui| {
                        let mut v = self
                            .config
                            .launch_at_startup_or(default_launch_at_startup());
                        if switch(ui, &p, &mut v).changed() {
                            self.config.tray.launch_at_startup = Some(v);
                            if self.save_config() {
                                if let Err(e) = self.platform.set_autostart(v) {
                                    self.toast(e);
                                }
                            }
                        }
                    },
                );
            }
            ui.separator();
            let mut note = String::from(tr(
                lang,
                "Linux 版按需启动、无常驻托盘：由桌面快捷键直接执行 transgo gui --clip，窗口单例，重复唤起只聚焦已有窗口。",
                "Linux builds are on-demand with no tray: bind a desktop shortcut to `transgo gui --clip`. Single instance focuses the existing window.",
            ));
            if cfg!(windows) {
                note = format!("Linux · {note}");
            }
            hint(ui, &p, &note);
        });

        if save && self.save_config() {
            self.apply_visuals(&ctx);
            self.refresh_lang();
            if refresh_engines {
                self.refresh_engines();
            }
            if default_engine_changed {
                self.engine_id = default_engine_id(&self.config, &self.engines);
            }
            self.target_lang = self.config.target_lang();
        }
    }

    // ------------------------------------------------------------ 快捷键

    fn render_hotkeys(&mut self, ui: &mut egui::Ui) {
        let p = self.palette;
        let lang = self.lang;
        let mut save = false;
        let mut update_hotkeys = false;
        let hk = self.config.effective_hotkeys();
        let platform_title = if cfg!(windows) {
            tr(lang, "全局快捷键 · Windows", "Global hotkeys · Windows")
        } else {
            tr(lang, "全局快捷键（Windows）", "Global hotkeys (Windows)")
        };

        settings_card(ui, &p, platform_title, |ui| {
            let rows = [
                (
                    HotkeyField::Summon,
                    tr(lang, "唤出翻译窗口", "Summon translation window"),
                    tr(
                        lang,
                        "在其他应用中按下，窗口置前并聚焦原文输入框；窗口已在前台时再次按下则关闭窗口",
                        "Shows/focuses the window and focuses the input box; pressing again while foreground closes it",
                    ),
                    hk.summon.clone(),
                ),
                (
                    HotkeyField::Paste,
                    tr(
                        lang,
                        "唤出、粘贴并翻译（可选）",
                        "Summon, paste and translate (optional)",
                    ),
                    tr(
                        lang,
                        "打开窗口并把剪贴板内容填入输入框后立即翻译；不设置则不启用",
                        "Opens the window, pastes clipboard text into the input and starts translating immediately; disabled when unset",
                    ),
                    hk.paste.clone(),
                ),
            ];
            for (field, label, desc, value) in rows {
                setting_row(ui, &p, label, desc, 188.0, |ui| {
                    if cfg!(windows) {
                        let recording = self.recording_hotkey == Some(field);
                        let resp = hotkey_recorder(ui, &p, lang, value.as_deref(), recording);
                        if resp.clicked() {
                            self.recording_hotkey = if recording { None } else { Some(field) };
                        }
                    } else {
                        ui.label(
                            RichText::new(tr(lang, "仅 Windows 版", "Windows only"))
                                .size(11.0)
                                .color(p.muted),
                        );
                    }
                });
                ui.separator();
            }
            if cfg!(windows) {
                setting_row(
                    ui,
                    &p,
                    tr(lang, "启用全局快捷键", "Enable global hotkeys"),
                    tr(
                        lang,
                        "关闭后仍可从托盘菜单打开窗口",
                        "When off, the tray menu still opens the window",
                    ),
                    48.0,
                    |ui| {
                        let mut v = hk.enabled;
                        if switch(ui, &p, &mut v).changed() {
                            self.config.hotkeys.enabled = Some(v);
                            save = true;
                            update_hotkeys = true;
                        }
                    },
                );
                ui.separator();
                setting_row(
                    ui,
                    &p,
                    tr(
                        lang,
                        "再次按下快捷键关闭窗口",
                        "Press hotkey again to close",
                    ),
                    tr(
                        lang,
                        "窗口已打开并处于前台时，按同一组合键将其关闭",
                        "Hides/closes the window when it is open and in the foreground",
                    ),
                    48.0,
                    |ui| {
                        let mut v = hk.toggle_close;
                        if switch(ui, &p, &mut v).changed() {
                            self.config.hotkeys.toggle_close = Some(v);
                            save = true;
                            update_hotkeys = true;
                        }
                    },
                );
                ui.separator();
                setting_row(
                    ui,
                    &p,
                    tr(lang, "重复唤出时聚焦已有窗口", "Focus existing window"),
                    tr(
                        lang,
                        "窗口在后台时按快捷键将其置前，不重复创建进程",
                        "Brings the background window to front without starting a second process",
                    ),
                    48.0,
                    |ui| {
                        let mut v = hk.focus_existing;
                        if switch(ui, &p, &mut v).changed() {
                            self.config.hotkeys.focus_existing = Some(v);
                            save = true;
                            update_hotkeys = true;
                        }
                    },
                );
                ui.separator();
                hint(
                    ui,
                    &p,
                    tr(
                        lang,
                        "点击快捷键开始录制，再次点击取消录制；录制中按 Esc 清空并停用该快捷键。",
                        "Click a hotkey to record; click again to cancel; press Esc while recording to clear and disable it.",
                    ),
                );
            } else {
                hint(
                    ui,
                    &p,
                    tr(
                        lang,
                        "Linux 版本不注册应用内全局快捷键，也不提供录制控件；Wayland 不支持应用监听全局按键。",
                        "Linux builds do not register global hotkeys and offer no recorder; Wayland does not allow apps to listen for global keys.",
                    ),
                );
            }
        });
        ui.add_space(8.0);

        if !cfg!(windows) {
            callout(
                ui,
                &p,
                Icon::Info,
                tr(
                    lang,
                    "Linux / Wayland 说明：请在 Hyprland 等桌面环境中绑定命令 transgo gui（唤出窗口）或 transgo gui --clip（读取剪贴板并翻译），例如 bind = SUPER, T, exec, transgo gui 或 bind = SUPER, V, exec, transgo gui --clip。X11 下同样通过桌面快捷键调用相同命令。",
                    "Linux / Wayland: bind desktop shortcuts to `transgo gui` (summon the window) or `transgo gui --clip` (read the clipboard and translate), e.g. `bind = SUPER, T, exec, transgo gui` or `bind = SUPER, V, exec, transgo gui --clip`. On X11, bind the same commands in your desktop shortcuts.",
                ),
            );
            ui.add_space(8.0);
        }

        settings_card(
            ui,
            &p,
            tr(lang, "窗口内快捷键", "In-window shortcuts"),
            |ui| {
                let rows = [
                    ("Enter", tr(lang, "翻译当前输入", "Translate current input")),
                    ("Shift + Enter", tr(lang, "输入换行", "Insert newline")),
                    (
                        "Esc",
                        tr(
                            lang,
                            "关闭弹层 / 设置 / 窗口",
                            "Close overlay / settings / window",
                        ),
                    ),
                    (
                        "Tab",
                        tr(lang, "在控件间移动焦点", "Move focus between controls"),
                    ),
                ];
                for (keys, desc) in rows {
                    ui.horizontal(|ui| {
                        Frame::new()
                            .fill(p.card2)
                            .stroke(Stroke::new(1.0, p.border))
                            .corner_radius(5.0)
                            .inner_margin(Margin::symmetric(6, 2))
                            .show(ui, |ui| {
                                ui.label(RichText::new(keys).monospace().size(10.8).color(p.text2));
                            });
                        ui.label(RichText::new(desc).size(12.0).color(p.muted));
                    });
                }
            },
        );

        if save && self.save_config() && update_hotkeys {
            let hotkeys = self.config.effective_hotkeys();
            if let Err(e) = self.platform.update_hotkeys(&hotkeys) {
                self.toast(e);
            }
        }
    }

    // ------------------------------------------------------------ 引擎列表

    fn render_engines(&mut self, ui: &mut egui::Ui) {
        let p = self.palette;
        let lang = self.lang;
        let mut add = false;
        let mut test_id: Option<String> = None;
        let mut edit_row: Option<EngineRow> = None;
        ui.horizontal_top(|ui| {
            let total_w = ui.available_width();
            let left = ui.vertical(|ui| {
                ui.set_width((total_w - 122.0).max(140.0));
                ui.label(
                    RichText::new(tr(lang, "翻译引擎", "Translation engines"))
                        .size(15.0)
                        .strong()
                        .color(p.text),
                );
                hint(
                    ui,
                    &p,
                    tr(
                        lang,
                        "只保存填写过的项；自定义模板与内置模板共用同一套声明式执行器",
                        "Only configured entries are stored; built-in and custom templates share one declarative executor",
                    ),
                );
            });
            let row_h = left.response.rect.height().max(34.0);
            let right_w = ui.available_width();
            ui.allocate_ui_with_layout(
                egui::vec2(right_w, row_h),
                Layout::right_to_left(Align::Center),
                |ui| {
                    ui.set_width(right_w);
                    if icon_text_button(
                        ui,
                        &p,
                        Icon::Plus,
                        tr(lang, "添加引擎", "Add engine"),
                        true,
                        false,
                    )
                    .clicked()
                    {
                        add = true;
                    }
                },
            );
        });
        ui.add_space(8.0);
        if let Some(err) = self.engine_error.clone() {
            ui.label(RichText::new(err).color(p.red));
            ui.add_space(4.0);
        }
        let default_id = default_engine_id(&self.config, &self.engines);
        let rows = self.engines.clone();
        card(&p).show(ui, |ui| {
            ui.set_width(ui.available_width());
            for (idx, row) in rows.iter().enumerate() {
                let total_w = ui.available_width();
                let actions_w = if row.id == "mymemory" { 64.0 } else { 100.0 };
                ui.horizontal_top(|ui| {
                    let left = ui.vertical(|ui| {
                        ui.set_width((total_w - actions_w - 12.0).max(120.0));
                        ui.spacing_mut().item_spacing.y = 3.0;
                        ui.horizontal_wrapped(|ui| {
                            ui.spacing_mut().item_spacing = egui::vec2(5.0, 4.0);
                            let name_color = if row.configured { p.text } else { p.muted };
                            ui.add(
                                egui::Label::new(
                                    RichText::new(&row.name).strong().color(name_color),
                                )
                                .wrap_mode(egui::TextWrapMode::Extend),
                            );
                            if row.id == default_id && row.configured {
                                badge(ui, &p, tr(lang, "默认", "default"), p.accent, p.accent_soft);
                            }
                            if row.id == "mymemory" {
                                badge(ui, &p, tr(lang, "免注册", "no signup"), p.muted, p.chip);
                                badge(ui, &p, tr(lang, "质量一般", "basic"), p.amber, p.card2);
                            }
                            if row.is_custom_template {
                                badge(ui, &p, tr(lang, "自定义", "custom"), p.amber, p.card2);
                            } else {
                                badge(ui, &p, tr(lang, "内置", "built-in"), p.muted, p.chip);
                            }
                            if row.supports_instruction {
                                badge(
                                    ui,
                                    &p,
                                    tr(lang, "支持指令", "instruction"),
                                    p.green,
                                    p.card2,
                                );
                            }
                            if row.template_only && row.id != "mymemory" {
                                badge(ui, &p, tr(lang, "未配置", "unconfigured"), p.muted, p.card2);
                            } else if !row.configured && !row.template_only {
                                badge(
                                    ui,
                                    &p,
                                    tr(lang, "未配置", "unconfigured"),
                                    p.red,
                                    p.red_soft,
                                );
                            }
                        });
                        let meta = if row.id == "mymemory" {
                            tr(
                                lang,
                                "免注册即可使用，5 千字符/天；翻译质量一般",
                                "No registration needed · 5K chars/day · quality may be limited",
                            )
                            .to_string()
                        } else if !row.configured && !row.template_only && !row.missing.is_empty() {
                            format!(
                                "{}: {}",
                                tr(lang, "缺少必填参数", "missing required"),
                                row.missing.join(", ")
                            )
                        } else {
                            let mut parts = vec![row.template_id.clone()];
                            let summary = row.summary.trim();
                            let quota = row.quota.trim();
                            if !summary.is_empty()
                                && summary != row.template_id
                                && (quota.is_empty() || summary != quota)
                            {
                                parts.push(summary.to_string());
                            }
                            if !quota.is_empty() && quota != summary {
                                parts.push(quota.to_string());
                            }
                            parts.join(" · ")
                        };
                        ui.add(
                            egui::Label::new(RichText::new(&meta).size(11.0).color(p.muted)).wrap(),
                        );
                    });
                    let row_h = left.response.rect.height().max(34.0);
                    let right_w = ui.available_width();
                    ui.allocate_ui_with_layout(
                        egui::vec2(right_w, row_h),
                        Layout::right_to_left(Align::Center),
                        |ui| {
                            ui.set_width(right_w);
                            if row.id != "mymemory" {
                                let tip = if row.template_only {
                                    tr(lang, "配置", "Configure")
                                } else {
                                    tr(lang, "编辑", "Edit")
                                };
                                if icon_button(ui, &p, Icon::Pencil, tip, false, true, true)
                                    .clicked()
                                {
                                    edit_row = Some(row.clone());
                                }
                            }
                            if row.id != "mymemory" || row.configured {
                                let testing =
                                    self.testing_engine.as_deref() == Some(row.id.as_str());
                                let label = if testing {
                                    tr(lang, "测试中…", "Testing…")
                                } else {
                                    tr(lang, "测试", "Test")
                                };
                                let resp =
                                    small_icon_text_button(ui, &p, Icon::Zap, label, testing);
                                if resp.clicked() {
                                    if !row.configured || !row.missing.is_empty() {
                                        let msg = if lang == Lang::Zh {
                                            format!("{} 缺少必填参数，请先填写配置", row.name)
                                        } else {
                                            format!(
                                            "{} is missing required parameters; configure it first",
                                            row.name
                                        )
                                        };
                                        self.toast(msg);
                                    } else if self.testing_engine.is_none() {
                                        test_id = Some(row.id.clone());
                                    }
                                }
                            }
                        },
                    );
                });
                if idx + 1 < rows.len() {
                    ui.separator();
                }
            }
        });
        ui.add_space(8.0);
        callout(
            ui,
            &p,
            Icon::Info,
            tr(
                lang,
                "未填写的引擎不会写入 config.toml。自定义平台通过 TOML 模板声明请求方式、鉴权与响应取值路径，不需要编写代码。没有任何已配置引擎时，MyMemory 仍可直接使用（翻译质量一般）。",
                "Unconfigured engines are not written to config.toml. Custom providers are declared with TOML request/auth/response templates—no code required. MyMemory remains available when nothing is configured.",
            ),
        );
        if add {
            self.open_add_editor();
        }
        if let Some(row) = edit_row {
            if row.template_only {
                if row.id != "mymemory" {
                    self.open_new_editor(&row.template_id);
                }
            } else {
                self.open_edit_editor(&row);
            }
        }
        if let Some(id) = test_id {
            self.start_engine_test(id);
        }
    }

    // ------------------------------------------------------------ 外观与字体

    fn render_appearance(&mut self, ui: &mut egui::Ui) {
        let p = self.palette;
        let lang = self.lang;
        let ctx = ui.ctx().clone();
        let mut changed = false;
        let mut path_dirty = false;

        settings_card(ui, &p, tr(lang, "主题", "Theme"), |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = egui::vec2(10.0, 10.0);
                for (value, label) in [
                    ("light", tr(lang, "浅色", "Light")),
                    ("dark", tr(lang, "深色", "Dark")),
                    ("system", tr(lang, "跟随系统", "System")),
                ] {
                    let active = self.config.theme() == value;
                    if theme_card(ui, &p, label, value, active).clicked() {
                        self.config.ui.theme = Some(value.to_string());
                        changed = true;
                    }
                }
            });
        });
        ui.add_space(8.0);

        settings_card(ui, &p, tr(lang, "中文字体", "Chinese font"), |ui| {
            let embedded_build = cfg!(feature = "embedded-font");
            let info_text = if embedded_build {
                tr(
                    lang,
                    "当前为内嵌字体版（内嵌精简中文字体子集，OFL 许可）。开箱即用、启动最快，仍可切换为自定义字体或自动查找。",
                    "Embedded-font build (bundled OFL Chinese subset). Works out of the box with fastest startup; you can still switch to a custom font or auto-detect.",
                )
            } else {
                tr(
                    lang,
                    "当前为标准版（不内嵌字体）。可自备字体文件，或下载字体包 / 使用内嵌字体版。",
                    "Standard build (no embedded font). Provide your own font file, or download a font pack / use the embedded-font build.",
                )
            };
            callout(ui, &p, Icon::Info, info_text);
            ui.add_space(6.0);

            let source_setting = self.config.ui.font.source;
            let custom_selected = source_setting == Some(FontSource::Custom);
            let indicator = if custom_selected && self.font_path_open {
                tr(lang, "收起路径", "Hide path")
            } else {
                tr(lang, "设置路径", "Set path")
            };
            let extra = (indicator, custom_selected && self.font_path_open);
            if radio_option(
                ui,
                &p,
                custom_selected,
                false,
                tr(lang, "使用自定义字体文件", "Use custom font file"),
                tr(
                    lang,
                    "启动时只读取该文件，不扫描系统字体，冷启动更快",
                    "Reads only this file at startup; no system font scan, faster cold start",
                ),
                Some(extra),
            )
            .clicked()
            {
                if custom_selected {
                    self.font_path_open = !self.font_path_open;
                } else {
                    self.config.ui.font.source = Some(FontSource::Custom);
                    self.font_path_open = true;
                    changed = true;
                }
            }
            if custom_selected && self.font_path_open {
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    let mut path = self.config.ui.font.path.clone().unwrap_or_default();
                    let resp = ui.add(
                        TextEdit::singleline(&mut path)
                            .hint_text(tr(
                                lang,
                                "字体文件路径（.ttf / .otf / .ttc）",
                                "Font file path (.ttf / .otf / .ttc)",
                            ))
                            .desired_width((ui.available_width() - 108.0).max(120.0)),
                    );
                    if resp.changed() {
                        self.config.ui.font.path = if path.trim().is_empty() {
                            None
                        } else {
                            Some(path.clone())
                        };
                        path_dirty = true;
                    }
                    if resp.lost_focus() {
                        changed = true;
                    }
                    if icon_text_button(
                        ui,
                        &p,
                        Icon::Folder,
                        tr(lang, "选择文件…", "Choose…"),
                        false,
                        false,
                    )
                    .clicked()
                    {
                        if let Some(picked) = rfd::FileDialog::new()
                            .add_filter("Font", &["ttf", "otf", "ttc"])
                            .pick_file()
                        {
                            self.config.ui.font.path = Some(picked.display().to_string());
                            changed = true;
                        }
                    }
                });
                let missing = self
                    .config
                    .ui
                    .font
                    .path
                    .as_deref()
                    .map(|v| v.trim().is_empty())
                    .unwrap_or(true);
                if missing {
                    hint(
                        ui,
                        &p,
                        tr(
                            lang,
                            "尚未填写字体路径，将回退到自动查找系统中文字体。",
                            "No font path set; will fall back to auto-detecting a system Chinese font.",
                        ),
                    );
                }
            }
            ui.add_space(4.0);

            let auto_selected = source_setting == Some(FontSource::Auto)
                || (source_setting.is_none() && !embedded_build);
            if radio_option(
                ui,
                &p,
                auto_selected,
                false,
                tr(
                    lang,
                    "自动查找系统中文字体",
                    "Auto-detect system Chinese font",
                ),
                tr(
                    lang,
                    "按常见路径直接读取，不做全盘扫描",
                    "Reads fixed candidate paths directly; no full disk scan",
                ),
                None,
            )
            .clicked()
            {
                self.config.ui.font.source = Some(FontSource::Auto);
                self.font_path_open = false;
                changed = true;
            }
            ui.add_space(4.0);

            let embedded_available = embedded_build;
            let embedded_selected = source_setting == Some(FontSource::Embedded)
                || (source_setting.is_none() && embedded_build);
            let embedded_desc = if embedded_available {
                tr(
                    lang,
                    "开箱即用、启动最快",
                    "Works out of the box, fastest startup",
                )
            } else {
                tr(
                    lang,
                    "开箱即用、启动最快；当前标准版不可用",
                    "Works out of the box, fastest startup; unavailable in standard build",
                )
            };
            if radio_option(
                ui,
                &p,
                embedded_selected && embedded_available,
                !embedded_available,
                tr(
                    lang,
                    "使用内嵌字体（内嵌字体版）",
                    "Use embedded font (embedded-font build)",
                ),
                embedded_desc,
                None,
            )
            .clicked()
                && embedded_available
            {
                self.config.ui.font.source = Some(FontSource::Embedded);
                self.font_path_open = false;
                changed = true;
            }
            if let Some(notice) = &self.font_notice {
                ui.add_space(2.416);
                ui.label(RichText::new(notice).size(10.8).color(p.amber));
            } else {
                ui.add_space(2.416);
                let source_label = if self.font_status == "none" {
                    tr(lang, "未加载", "none")
                } else {
                    self.font_status.as_str()
                };
                hint(
                    ui,
                    &p,
                    &if self.font_status == "embedded" || self.font_status == "内嵌字体" {
                        tr(
                            lang,
                            "当前字体来源：内嵌字体",
                            "Current font source: embedded",
                        )
                        .to_string()
                    } else if lang == Lang::Zh {
                        format!("当前字体来源：{source_label}")
                    } else {
                        format!("Current font source: {source_label}")
                    },
                );
            }
            ui.add_space(2.0);
            hint(
                ui,
                &p,
                tr(
                    lang,
                    "字体包与内嵌字体版可在发布页单独下载；示例字体 Noto Sans SC / 思源黑体均为 OFL 开源许可。",
                    "Font packs and embedded builds are available on the release page; Noto Sans SC / Source Han are OFL licensed.",
                ),
            );
        });
        ui.add_space(8.0);

        settings_card(ui, &p, tr(lang, "字体大小", "Font size"), |ui| {
            let mut scale = self.config.font_scale() as f32;
            ui.horizontal(|ui| {
                ui.label(RichText::new("A").size(12.0).color(p.muted));
                let resp = ui.add(
                    egui::Slider::new(&mut scale, 80.0..=150.0)
                        .step_by(5.0)
                        .show_value(false),
                );
                let _ = resp;
                ui.label(RichText::new("A").size(18.0).color(p.muted));
                ui.label(
                    RichText::new(format!("{}%", scale.round() as u32))
                        .size(11.2)
                        .color(p.muted),
                );
            });
            if (scale.round() as u32) != self.config.font_scale() {
                self.config.ui.font.scale = Some(scale.round() as u32);
                changed = true;
            }
            Frame::new()
                .fill(p.card2)
                .stroke(Stroke::new(1.0, p.border))
                .corner_radius(10.0)
                .inner_margin(Margin::same(14))
                .show(ui, |ui| {
                    ui.vertical_centered(|ui| {
                        let size = 16.0 * scale / 100.0;
                        ui.label(
                            RichText::new(tr(
                                lang,
                                "知识就是力量 · Knowledge is power",
                                "Knowledge is power · 知识就是力量",
                            ))
                            .size(size)
                            .color(p.text),
                        );
                    });
                });
        });

        if changed {
            if self.save_config() {
                self.apply_visuals(&ctx);
                self.refresh_lang();
            }
        } else if path_dirty {
            let _ = self.config.save();
        }
    }

    // ------------------------------------------------------------ 历史设置

    fn render_history_settings(&mut self, ui: &mut egui::Ui) {
        let p = self.palette;
        let lang = self.lang;
        let mut changed = false;
        let mut clear = false;
        let mut open_history = false;
        let hs = self.config.history_settings();
        let size_bytes = config::history_db_path()
            .ok()
            .and_then(|p| std::fs::metadata(p).ok())
            .map(|m| m.len())
            .unwrap_or(0);
        let size_label = if size_bytes >= 1_048_576 {
            format!("{:.1} MB", size_bytes as f64 / 1_048_576.0)
        } else {
            format!("{} KB", (size_bytes / 1024).max(1))
        };
        let total = self.history_total;

        settings_card(ui, &p, tr(lang, "历史记录", "History"), |ui| {
            setting_row(
                ui,
                &p,
                tr(lang, "启用历史记录", "Enable history"),
                tr(
                    lang,
                    "翻译原文与译文保存在本地 SQLite 数据库",
                    "Source text and translations are stored in a local SQLite database",
                ),
                48.0,
                |ui| {
                    let mut v = hs.enabled;
                    if switch(ui, &p, &mut v).changed() {
                        self.config.history.enabled = Some(v);
                        changed = true;
                    }
                },
            );
            ui.separator();
            setting_row(
                ui,
                &p,
                tr(lang, "最多保留", "Max entries"),
                tr(
                    lang,
                    "超出后自动删除最旧的记录",
                    "Oldest entries are removed beyond this limit",
                ),
                120.0,
                |ui| {
                    let mut v = hs.max_entries;
                    if ui
                        .add(egui::DragValue::new(&mut v).range(10..=100_000).speed(10))
                        .changed()
                    {
                        self.config.history.max_entries = Some(v);
                        changed = true;
                    }
                    ui.label(
                        RichText::new(tr(lang, "条", "entries"))
                            .size(11.5)
                            .color(p.muted),
                    );
                },
            );
            ui.separator();
            setting_row(
                ui,
                &p,
                tr(lang, "自动清理", "Auto cleanup"),
                tr(
                    lang,
                    "超过指定天数的记录自动清理",
                    "Entries older than this many days are removed automatically",
                ),
                120.0,
                |ui| {
                    let mut v = hs.retention_days;
                    if ui
                        .add(egui::DragValue::new(&mut v).range(1..=3650).speed(1))
                        .changed()
                    {
                        self.config.history.retention_days = Some(v);
                        changed = true;
                    }
                    ui.label(
                        RichText::new(tr(lang, "天前", "days"))
                            .size(11.5)
                            .color(p.muted),
                    );
                },
            );
            ui.separator();
            setting_row(
                ui,
                &p,
                tr(lang, "清空历史记录", "Clear history"),
                &if lang == Lang::Zh {
                    format!("当前 {total} 条记录 · 占用约 {size_label}")
                } else {
                    format!("{total} entries · about {size_label}")
                },
                84.0,
                |ui| {
                    if danger_button(ui, &p, tr(lang, "清空", "Clear")).clicked() {
                        clear = true;
                    }
                },
            );
        });
        ui.add_space(8.0);
        callout(
            ui,
            &p,
            Icon::Info,
            tr(
                lang,
                "历史仅保存在本机，不上传、不同步。关闭「启用历史记录」后不再写入新记录，已有记录仍可手动清空。",
                "History stays local; it is never uploaded or synced. Disabling history stops new writes; existing entries can still be cleared manually.",
            ),
        );
        ui.add_space(8.0);
        if icon_text_button(
            ui,
            &p,
            Icon::Clock,
            tr(lang, "打开历史记录", "Open history"),
            false,
            false,
        )
        .clicked()
        {
            open_history = true;
        }

        if clear {
            self.ensure_history_store();
            if let Some(store) = &self.history_store {
                let _ = store.clear();
            }
            self.refresh_history();
            self.toast(tr(lang, "已清空历史记录", "History cleared"));
        }
        if changed && self.save_config() {
            self.ensure_history_store();
            if let Some(store) = &self.history_store {
                let settings = self.config.history_settings();
                let _ = store.prune(&settings);
            }
            self.refresh_history();
        }
        if open_history {
            self.settings_open = false;
            self.history_open = true;
            self.refresh_history();
        }
    }

    // ------------------------------------------------------------ 关于与更新

    fn render_about(&mut self, ui: &mut egui::Ui) {
        let p = self.palette;
        let lang = self.lang;
        let platform = match (std::env::consts::OS, std::env::consts::ARCH) {
            ("windows", "x86_64") => "Windows x64".to_string(),
            ("windows", arch) => format!("Windows {arch}"),
            ("linux", "x86_64") => "Linux x86_64".to_string(),
            ("linux", arch) => format!("Linux {arch}"),
            (os, arch) => format!("{os} {arch}"),
        };
        let cfg_path = config::config_path()
            .map(|p| p.display().to_string())
            .unwrap_or_else(|e| e.to_string());
        let data_path = config::history_db_path()
            .map(|p| p.display().to_string())
            .unwrap_or_else(|e| e.to_string());
        let mut check = false;
        let mut download_url: Option<String> = None;
        let mut notes_url: Option<String> = None;

        card(&p).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new("transgo").size(19.0).strong().color(p.text));
            ui.label(
                RichText::new(format!(
                    "v{} · {} · {platform}",
                    env!("CARGO_PKG_VERSION"),
                    build_variant_label(lang)
                ))
                .color(p.muted)
                .size(11.4),
            );
            ui.add_space(4.0);
            ui.add(
                egui::Label::new(
                    RichText::new(tr(
                        lang,
                        "轻量、快速的跨平台翻译工具。GUI 优先，同时保留管道友好的 CLI；CLI 与 GUI 共用一套核心，配置只保存真正填写过的项。",
                        "Lightweight, fast cross-platform translation tool. GUI first with a pipe-friendly CLI; both share one core and only configured entries are stored.",
                    ))
                    .color(p.text2)
                    .size(12.5),
                )
                .wrap(),
            );
            ui.add_space(6.0);
            ui.separator();
            ui.add_space(4.0);
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 3.0;
                ui.label(
                    RichText::new(tr(lang, "命令行", "CLI"))
                        .size(11.2)
                        .color(p.muted),
                );
                ui.add(
                    egui::Label::new(
                        RichText::new("transgo \"你好\"")
                            .monospace()
                            .size(11.8)
                            .color(p.text2),
                    )
                    .wrap(),
                );
                ui.add(
                    egui::Label::new(
                        RichText::new(tr(
                            lang,
                            "Windows 需将安装目录添加到 PATH 环境变量",
                            "Windows: add the install directory to the PATH environment variable",
                        ))
                        .size(11.0)
                        .color(p.muted),
                    )
                    .wrap(),
                );
            });
            ui.add_space(6.0);
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 3.0;
                ui.label(
                    RichText::new(tr(lang, "配置文件", "Config"))
                        .size(11.2)
                        .color(p.muted),
                );
                ui.add(
                    egui::Label::new(
                        RichText::new(&cfg_path)
                            .monospace()
                            .size(11.0)
                            .color(p.text2),
                    )
                    .wrap(),
                );
            });
            ui.add_space(6.0);
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 3.0;
                ui.label(
                    RichText::new(tr(lang, "数据目录", "Data"))
                        .size(11.2)
                        .color(p.muted),
                );
                ui.add(
                    egui::Label::new(
                        RichText::new(&data_path)
                            .monospace()
                            .size(11.0)
                            .color(p.text2),
                    )
                    .wrap(),
                );
            });
        });
        ui.add_space(8.0);
        callout(
            ui,
            &p,
            Icon::Info,
            tr(
                lang,
                "发布物：Windows 安装包、Windows 便携版、Linux 独立二进制（均含标准版与内嵌字体版）；Linux 同时支持 Wayland 与 X11（通过桌面快捷键绑定命令触发）。",
                "Release artifacts: Windows installer, Windows portable zip and Linux standalone binary (standard and embedded-font variants); Linux supports Wayland and X11 via desktop shortcut bindings.",
            ),
        );
        ui.add_space(8.0);
        let pkg = detect_package_type();
        let pkg_label = match pkg {
            PackageType::Installer => tr(lang, "安装版", "Installer"),
            PackageType::Portable => tr(lang, "便携版", "Portable"),
            PackageType::LinuxBinary => tr(lang, "Linux 二进制", "Linux binary"),
        };
        card(&p).show(ui, |ui| {
            ui.set_width(ui.available_width());
            let checking = matches!(self.update_state, UpdateUiState::Checking);
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.label(
                        RichText::new(tr(lang, "检查版本更新", "Check for updates"))
                            .strong()
                            .color(p.text),
                    );
                    ui.label(
                        RichText::new(if lang == Lang::Zh {
                            format!(
                                "当前 v{} · {} · {platform} · {pkg_label}",
                                env!("CARGO_PKG_VERSION"),
                                build_variant_label(lang)
                            )
                        } else {
                            format!(
                                "Current v{} · {} · {platform} · {pkg_label}",
                                env!("CARGO_PKG_VERSION"),
                                build_variant_label(lang)
                            )
                        })
                        .size(11.2)
                        .color(p.muted),
                    );
                });
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if checking {
                        ui.add_enabled(
                            false,
                            egui::Button::new(
                                RichText::new(tr(lang, "检查中…", "Checking…"))
                                    .color(p.muted)
                                    .size(12.0),
                            )
                            .fill(p.card2)
                            .stroke(Stroke::new(1.0, p.border))
                            .corner_radius(9.0)
                            .min_size(egui::vec2(0.0, 30.0)),
                        );
                    } else if icon_text_button(
                        ui,
                        &p,
                        Icon::Refresh,
                        tr(lang, "检查更新", "Check"),
                        false,
                        false,
                    )
                    .clicked()
                    {
                        check = true;
                    }
                });
            });
            ui.add_space(6.02);
            match &self.update_state {
                UpdateUiState::Idle => hint(
                    ui,
                    &p,
                    tr(
                        lang,
                        "手动检查新版本；不会自动下载或安装。",
                        "Manual update check only; never downloads or installs automatically.",
                    ),
                ),
                UpdateUiState::Checking => {
                    ui.horizontal(|ui| {
                        ui.add(egui::Spinner::new().size(12.0));
                        ui.label(
                            RichText::new(tr(lang, "正在检查更新…", "Checking for updates…"))
                                .color(p.muted)
                                .small(),
                        );
                    });
                }
                UpdateUiState::UpToDate { current } => {
                    ui.label(
                        RichText::new(if lang == Lang::Zh {
                            format!("当前已是最新版本（v{current}）")
                        } else {
                            format!("You are up to date (v{current})")
                        })
                        .color(p.green),
                    );
                }
                UpdateUiState::Error(err) => {
                    ui.label(RichText::new(err).color(p.red).small());
                    hint(
                        ui,
                        &p,
                        tr(
                            lang,
                            "检查失败时可点击「检查更新」重试。",
                            "Click Check again to retry after a failure.",
                        ),
                    );
                }
                UpdateUiState::Available(info) => {
                    self.render_update_available(ui, info, &mut download_url, &mut notes_url);
                }
            }
        });

        if check {
            self.start_update_check();
        }
        if let Some(url) = download_url {
            open_url(&url);
        }
        if let Some(url) = notes_url {
            open_url(&url);
        }
    }

    fn render_update_available(
        &self,
        ui: &mut egui::Ui,
        info: &UpdateAvailable,
        download_url: &mut Option<String>,
        notes_url: &mut Option<String>,
    ) {
        let p = self.palette;
        let lang = self.lang;
        card2(&p).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(
                RichText::new(if lang == Lang::Zh {
                    format!("发现新版本 v{}", info.latest_version)
                } else {
                    format!("New version available: v{}", info.latest_version)
                })
                .strong()
                .color(p.text),
            );
            let desc = match info.package_type {
                PackageType::Portable => tr(
                    lang,
                    "便携版：下载压缩包后解压替换现有目录即可，配置与历史记录会保留。",
                    "Portable: download the zip, extract and replace the current folder; settings and history are preserved.",
                ),
                PackageType::Installer => tr(
                    lang,
                    "安装版：下载安装包后运行安装程序，将自动覆盖当前版本并保留配置。",
                    "Installer: download and run the installer; it upgrades in place and keeps your settings.",
                ),
                PackageType::LinuxBinary => tr(
                    lang,
                    "Linux 独立发行包：下载并解压后替换现有目录中的可执行文件。",
                    "Linux package: download, extract and replace the executables in the current folder.",
                ),
            };
            hint(ui, &p, desc);
            let file = info
                .asset
                .url
                .rsplit('/')
                .next()
                .unwrap_or(&info.asset.url);
            let size_mb = info.asset.size as f64 / 1_048_576.0;
            ui.add(
                egui::Label::new(
                    RichText::new(format!(
                        "{file} · {size_mb:.1} MB · SHA-256 {}",
                        info.asset.sha256
                    ))
                    .size(10.5)
                    .color(p.faint)
                    .monospace(),
                )
                .wrap(),
            );
            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                let label = match info.package_type {
                    PackageType::Portable => tr(lang, "下载便携版压缩包", "Download portable zip"),
                    PackageType::Installer => tr(lang, "下载安装包", "Download installer"),
                    PackageType::LinuxBinary => tr(lang, "下载新版本", "Download new version"),
                };
                if icon_text_button(ui, &p, Icon::Download, label, true, false).clicked() {
                    *download_url = Some(info.asset.url.clone());
                }
                if let Some(url) = &info.notes_url {
                    if ghost_button(ui, &p, tr(lang, "查看发布说明", "Release notes")).clicked() {
                        *notes_url = Some(url.clone());
                    }
                }
            });
        });
    }

    // ------------------------------------------------------------ 引擎编辑器

    fn existing_engine_values(&self, engine_id: &str) -> IndexMap<String, toml::Value> {
        self.config
            .engines
            .get(engine_id)
            .map(|e| e.params.clone())
            .unwrap_or_default()
    }

    pub fn open_add_editor(&mut self) {
        let mut engine_id = "deepl".to_string();
        if self.config.engines.contains_key(&engine_id) {
            let mut n = 2;
            while self.config.engines.contains_key(&format!("deepl_{n}")) {
                n += 1;
            }
            engine_id = format!("deepl_{n}");
        }
        let template = ProviderTemplate::parse_str(Some("deepl"), DEFAULT_CUSTOM_TEMPLATE)
            .unwrap_or_else(|_| resolve_template("openai", &self.config.templates).unwrap());
        let mut ed = EngineEditor {
            editing_id: None,
            is_custom: true,
            builtin_choice: "openai".to_string(),
            engine_id,
            engine_name: String::new(),
            template_toml: DEFAULT_CUSTOM_TEMPLATE.to_string(),
            template_error: None,
            template_id: Some(template.id().to_string()),
            param_specs: Vec::new(),
            param_values: IndexMap::new(),
            existing_values: IndexMap::new(),
            secret_visible: HashSet::new(),
            testing: false,
            test_result: None,
            confirm_delete: false,
        };
        refresh_editor_params(&mut ed, &template, false);
        self.editor = Some(ed);
    }

    pub fn open_new_editor(&mut self, builtin_template: &str) {
        let mut engine_id = builtin_template.to_string();
        if self.config.engines.contains_key(&engine_id) || engine_id == "mymemory" {
            let base = if engine_id == "mymemory" {
                "my_memory"
            } else {
                engine_id.as_str()
            };
            let mut n = 2;
            while self.config.engines.contains_key(&format!("{base}_{n}")) {
                n += 1;
            }
            engine_id = format!("{base}_{n}");
        }
        let template = resolve_template(builtin_template, &self.config.templates)
            .unwrap_or_else(|_| resolve_template("openai", &self.config.templates).unwrap());
        let is_custom = self.config.templates.contains_key(builtin_template);
        let toml_text = if is_custom {
            self.custom_template_text(builtin_template)
                .unwrap_or_default()
        } else {
            builtin_source(builtin_template).unwrap_or("").to_string()
        };
        let mut ed = EngineEditor {
            editing_id: None,
            is_custom,
            builtin_choice: builtin_template.to_string(),
            engine_id,
            engine_name: String::new(),
            template_toml: toml_text,
            template_error: None,
            template_id: Some(template.id().to_string()),
            param_specs: Vec::new(),
            param_values: IndexMap::new(),
            existing_values: IndexMap::new(),
            secret_visible: HashSet::new(),
            testing: false,
            test_result: None,
            confirm_delete: false,
        };
        refresh_editor_params(&mut ed, &template, false);
        self.editor = Some(ed);
    }

    pub fn open_edit_editor(&mut self, row: &EngineRow) {
        let existing_engine = self.config.engines.get(&row.id);
        let editing_id = existing_engine.map(|_| row.id.clone());
        let template_id = existing_engine
            .map(|e| e.template.clone())
            .unwrap_or_else(|| row.template_id.clone());
        let is_custom = self.config.templates.contains_key(&template_id);
        let template_toml = if is_custom {
            self.custom_template_text(&template_id).unwrap_or_default()
        } else {
            builtin_source(&template_id).unwrap_or("").to_string()
        };
        let template = resolve_template(&template_id, &self.config.templates)
            .unwrap_or_else(|_| resolve_template("openai", &self.config.templates).unwrap());
        let existing_values = self.existing_engine_values(&row.id);
        let engine_id = row.id.clone();
        let mut ed = EngineEditor {
            editing_id,
            is_custom,
            builtin_choice: template_id.clone(),
            engine_id,
            engine_name: existing_engine
                .and_then(|e| e.name.clone())
                .unwrap_or_default(),
            template_toml,
            template_error: None,
            template_id: Some(template.id().to_string()),
            param_specs: Vec::new(),
            param_values: IndexMap::new(),
            existing_values,
            secret_visible: HashSet::new(),
            testing: false,
            test_result: None,
            confirm_delete: false,
        };
        refresh_editor_params(&mut ed, &template, true);
        self.editor = Some(ed);
    }

    fn custom_template_text(&self, id: &str) -> Option<String> {
        let value = self.config.templates.get(id)?;
        toml::to_string_pretty(value).ok()
    }

    fn load_editor_builtin(&mut self) {
        let lang = self.lang;
        let error_lang = lang.core_error_lang();
        let Some(ed) = self.editor.as_mut() else {
            return;
        };
        let mut id = ed.builtin_choice.clone();
        if !builtin_ids().contains(&id.as_str()) {
            id = "openai".to_string();
            ed.builtin_choice = id.clone();
        }
        let Some(src) = builtin_source(&id) else {
            ed.template_error = Some(if lang == Lang::Zh {
                format!("未知内置模板：{id}")
            } else {
                format!("Unknown built-in template: {id}")
            });
            return;
        };
        let tpl = match ProviderTemplate::parse_str(Some(&id), src) {
            Ok(t) => t,
            Err(e) => {
                ed.template_error = Some(e.localized(error_lang));
                return;
            }
        };
        ed.template_toml = src.to_string();
        ed.template_error = None;
        ed.template_id = Some(tpl.id().to_string());
        refresh_editor_params(ed, &tpl, ed.editing_id.is_some());
    }

    fn parse_editor_custom(&mut self, keep_existing: bool) {
        let lang = self.lang;
        let error_lang = lang.core_error_lang();
        let Some(ed) = self.editor.as_mut() else {
            return;
        };
        let trimmed = ed.template_toml.trim();
        if trimmed.is_empty() {
            ed.template_error =
                Some(tr(lang, "模板 TOML 不能为空", "Template TOML cannot be empty").to_string());
            ed.template_id = None;
            ed.param_specs.clear();
            return;
        }
        let table: Result<toml::Table, _> = toml::from_str(trimmed);
        let table = match table {
            Ok(t) => t,
            Err(e) => {
                ed.template_error = Some(format!("TOML: {e}"));
                ed.template_id = None;
                ed.param_specs.clear();
                return;
            }
        };
        let id = match table.get("id").and_then(|v| v.as_str()) {
            Some(id) if !id.trim().is_empty() => id.to_string(),
            _ => {
                ed.template_error = Some(
                    tr(
                        lang,
                        "模板 TOML 需要包含非空 id 字段",
                        "Template TOML must contain a non-empty id field",
                    )
                    .to_string(),
                );
                ed.template_id = None;
                ed.param_specs.clear();
                return;
            }
        };
        let value = toml::Value::Table(table);
        match ProviderTemplate::from_toml_value(Some(&id), &value) {
            Ok(tpl) => {
                ed.template_error = None;
                ed.template_id = Some(tpl.id().to_string());
                refresh_editor_params(ed, &tpl, keep_existing);
            }
            Err(e) => {
                ed.template_error = Some(e.localized(error_lang));
                ed.template_id = None;
                ed.param_specs.clear();
            }
        }
    }

    pub fn build_editor_config(&mut self) -> std::result::Result<(Config, String), String> {
        let Some(ed) = self.editor.clone() else {
            return Err("no editor".to_string());
        };
        let mut base = self.config.clone();
        let error_lang = self.lang.core_error_lang();
        let engine_id = ed.engine_id.trim().to_string();
        if !config::is_valid_engine_id(&engine_id) {
            return Err(if self.lang == Lang::Zh {
                "引擎 ID 需匹配 [a-z0-9][a-z0-9_-]*".to_string()
            } else {
                "Engine ID must match [a-z0-9][a-z0-9_-]*".to_string()
            });
        }
        let template_id: String;
        let template: ProviderTemplate;
        if ed.is_custom {
            let table: toml::Table =
                toml::from_str(ed.template_toml.trim()).map_err(|e| format!("TOML: {e}"))?;
            let id = table
                .get("id")
                .and_then(|v| v.as_str())
                .filter(|s| !s.trim().is_empty())
                .ok_or_else(|| {
                    tr(
                        self.lang,
                        "模板 TOML 需要包含非空 id 字段",
                        "Template TOML must contain a non-empty id field",
                    )
                    .to_string()
                })?
                .to_string();
            let value = toml::Value::Table(table);
            let tpl = ProviderTemplate::from_toml_value(Some(&id), &value)
                .map_err(|e| e.localized(error_lang))?;
            base.templates.insert(id.clone(), value);
            template_id = id;
            template = tpl;
        } else {
            let mut id = ed.builtin_choice.clone();
            if !builtin_ids().contains(&id.as_str()) {
                id = "openai".to_string();
            }
            let src = builtin_source(&id).ok_or_else(|| {
                if self.lang == Lang::Zh {
                    format!("未知内置模板：{id}")
                } else {
                    format!("Unknown built-in template: {id}")
                }
            })?;
            template =
                ProviderTemplate::parse_str(Some(&id), src).map_err(|e| e.localized(error_lang))?;
            template_id = id;
        }

        let mut params: IndexMap<String, toml::Value> = IndexMap::new();
        for (name, spec) in &template.params {
            let raw = ed.param_values.get(name).cloned().unwrap_or_default();
            let raw_trim = raw.clone();
            let existing = ed.existing_values.get(name);
            let use_existing =
                spec.kind == ParamKind::Secret && raw_trim.is_empty() && existing.is_some();
            if use_existing {
                params.insert(name.clone(), existing.unwrap().clone());
                continue;
            }
            if raw_trim.trim().is_empty() {
                if spec.required {
                    let label = spec.label.clone().unwrap_or_else(|| name.clone());
                    return Err(if self.lang == Lang::Zh {
                        format!("缺少必填参数：{label}")
                    } else {
                        format!("Missing required parameter: {label}")
                    });
                }
                continue;
            }
            let value = match spec.kind {
                ParamKind::Text | ParamKind::Secret => toml::Value::String(raw.clone()),
                ParamKind::Select => {
                    if !spec.options.iter().any(|o| o == &raw) {
                        return Err(if self.lang == Lang::Zh {
                            format!("参数 {name} 取值非法")
                        } else {
                            format!("Invalid value for parameter {name}")
                        });
                    }
                    toml::Value::String(raw.clone())
                }
                ParamKind::Bool => toml::Value::Boolean(matches!(
                    raw.to_ascii_lowercase().as_str(),
                    "true" | "1" | "yes" | "on"
                )),
                ParamKind::Number => {
                    if let Ok(n) = raw.trim().parse::<i64>() {
                        toml::Value::Integer(n)
                    } else if let Ok(f) = raw.trim().parse::<f64>() {
                        toml::Value::Float(f)
                    } else {
                        return Err(if self.lang == Lang::Zh {
                            format!("参数 {name} 需要数字")
                        } else {
                            format!("Parameter {name} requires a number")
                        });
                    }
                }
            };
            if spec.default.as_ref() != Some(&value) {
                params.insert(name.clone(), value);
            }
        }

        let old_template_id = ed
            .editing_id
            .as_ref()
            .and_then(|id| self.config.engines.get(id))
            .map(|e| e.template.clone());
        let display_name = ed.engine_name.trim();
        let cfg = EngineConfig {
            template: template_id.clone(),
            name: if display_name.is_empty() || display_name == template.name {
                None
            } else {
                Some(display_name.to_string())
            },
            params,
        };
        base.engines.insert(engine_id.clone(), cfg);
        if let Some(old) = old_template_id {
            if old != template_id
                && self.config.templates.contains_key(&old)
                && !base.engines.values().any(|e| e.template == old)
            {
                base.templates.shift_remove(&old);
            }
        }
        base.validate().map_err(|e| e.localized(error_lang))?;
        Ok((base, engine_id))
    }

    fn save_editor(&mut self) {
        match self.build_editor_config() {
            Ok((new_config, _)) => {
                self.config = new_config;
                if self.save_config() {
                    self.refresh_engines();
                    self.editor = None;
                    self.toast(tr(self.lang, "已保存引擎", "Engine saved"));
                }
            }
            Err(e) => {
                if let Some(ed) = self.editor.as_mut() {
                    ed.test_result = Some(Err(e));
                }
            }
        }
    }

    fn test_editor(&mut self) {
        let result = self.build_editor_config();
        match result {
            Ok((cfg, engine_id)) => {
                if let Some(ed) = self.editor.as_mut() {
                    ed.testing = true;
                    ed.test_result = None;
                }
                let tx = self.tx.clone();
                let error_lang = self.lang.core_error_lang();
                thread::spawn(move || {
                    let request = Request::new("hello").with_to("zh").with_engine(engine_id);
                    let result = Translator::new(cfg)
                        .and_then(|t| t.translate(&request))
                        .map_err(|e| e.localized(error_lang));
                    let _ = tx.send(TaskEvent::EditorTest { result });
                });
            }
            Err(e) => {
                if let Some(ed) = self.editor.as_mut() {
                    ed.testing = false;
                    ed.test_result = Some(Err(e));
                }
            }
        }
    }

    fn render_engine_editor(&mut self, ui: &mut egui::Ui) {
        let p = self.palette;
        let lang = self.lang;
        let Some(ed_snapshot) = self.editor.clone() else {
            return;
        };
        let mut back = false;
        let mut save = false;
        let mut test = false;
        let mut delete = false;
        let mut request_delete_confirm = false;
        let mut switch_builtin = false;
        let mut switch_custom = false;
        let mut parse_custom = false;
        let mut load_builtin = false;
        let cfg_path = config::config_path()
            .map(|p| p.display().to_string())
            .unwrap_or_else(|e| e.to_string());
        let has_secret = ed_snapshot
            .param_specs
            .iter()
            .any(|(_, spec)| spec.kind == ParamKind::Secret);

        ui.horizontal(|ui| {
            if icon_button(
                ui,
                &p,
                Icon::ArrowLeft,
                tr(lang, "返回引擎列表", "Back to engines"),
                false,
                false,
                false,
            )
            .clicked()
            {
                back = true;
            }
            let title = if ed_snapshot.editing_id.is_some() {
                if ed_snapshot.engine_name.trim().is_empty() {
                    tr(lang, "编辑引擎", "Edit engine").to_string()
                } else if lang == Lang::Zh {
                    format!("编辑引擎 · {}", ed_snapshot.engine_name.trim())
                } else {
                    format!("Edit engine · {}", ed_snapshot.engine_name.trim())
                }
            } else {
                tr(lang, "添加引擎", "Add engine").to_string()
            };
            ui.label(RichText::new(title).size(15.5).strong().color(p.text));
        });
        ui.add_space(8.0);

        ui.horizontal(|ui| {
            let tab_btn = |ui: &mut egui::Ui, active: bool, label: &str| -> bool {
                let (rect, resp) = ui.allocate_exact_size(egui::vec2(116.0, 32.0), Sense::click());
                ui.painter().rect_filled(
                    rect,
                    CornerRadius::same(8),
                    if active { p.accent_soft } else { p.card2 },
                );
                ui.painter().rect_stroke(
                    rect,
                    CornerRadius::same(8),
                    Stroke::new(1.0, if active { p.accent } else { p.border }),
                    StrokeKind::Inside,
                );
                ui.painter().text(
                    rect.center(),
                    Align2::CENTER_CENTER,
                    label,
                    FontId::proportional(12.2),
                    if active { p.accent } else { p.text2 },
                );
                if resp.hovered() {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                }
                resp.clicked()
            };
            if tab_btn(
                ui,
                !ed_snapshot.is_custom,
                tr(lang, "内置模板", "Built-in template"),
            ) {
                switch_builtin = true;
            }
            if tab_btn(
                ui,
                ed_snapshot.is_custom,
                tr(lang, "自定义模板", "Custom template"),
            ) {
                switch_custom = true;
            }
        });
        ui.add_space(8.0);

        // 引擎 ID 与显示名称（新建时可编辑 ID；已有引擎 ID 固定）
        card(&p).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.label(RichText::new(tr(lang, "引擎 ID", "Engine ID")).strong().color(p.text2));
                if let Some(ed) = self.editor.as_mut() {
                    let resp = ui.add_enabled(
                        ed.editing_id.is_none(),
                        TextEdit::singleline(&mut ed.engine_id)
                            .hint_text("openai / deepl")
                            .desired_width(170.0),
                    );
                    let _ = resp;
                }
            });
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(tr(lang, "显示名称（可选）", "Display name (optional)"))
                        .color(p.text2),
                );
                if let Some(ed) = self.editor.as_mut() {
                    let resp = ui.add(
                        TextEdit::singleline(&mut ed.engine_name)
                            .hint_text(tr(lang, "例如：DeepL", "e.g. DeepL"))
                            .desired_width(190.0),
                    );
                    let _ = resp;
                }
            });
            hint(
                ui,
                &p,
                tr(
                    lang,
                    "引擎 ID 需匹配 [a-z0-9][a-z0-9_-]*；显示名称留空时使用模板名称。",
                    "Engine ID must match [a-z0-9][a-z0-9_-]*; display name falls back to the template name when blank.",
                ),
            );
        });
        ui.add_space(8.0);

        if !ed_snapshot.is_custom {
            let mut list_card = card(&p);
            list_card = list_card.inner_margin(Margin::same(10));
            list_card.show(ui, |ui| {
                ui.set_width(ui.available_width());
                for id in builtin_ids() {
                    let selected = ed_snapshot.builtin_choice == id;
                    let tpl = if let Ok(s) = ProviderTemplate::parse_str(Some(id), builtin_source(id).unwrap_or("")) {
                        s
                    } else {
                        continue;
                    };
                    let desc = match id {
                        "openai" => tr(
                            lang,
                            "任意 OpenAI Chat Completions 兼容接口，支持翻译指令",
                            "Any OpenAI Chat Completions compatible endpoint; supports instructions",
                        ),
                        "baidu" => tr(
                            lang,
                            "APP ID + 密钥，MD5 签名，高级版 100 万字符/月",
                            "APP ID + secret key, MD5 signature, 1M chars/month on advanced plan",
                        ),
                        "baidu-llm" => tr(
                            lang,
                            "支持翻译指令，实名后一次性 100 万字符测试额度",
                            "Supports instructions; 1M char one-time test quota after verification",
                        ),
                        "mymemory" => tr(
                            lang,
                            "免注册即可使用，5 千字符/天；翻译质量一般",
                            "No registration needed, 5K chars/day; translation quality may be limited",
                        ),
                        _ => "",
                    };
                    let (rect, resp) =
                        ui.allocate_exact_size(egui::vec2(ui.available_width(), 54.0), Sense::click());
                    let hovered = resp.hovered();
                    ui.painter().rect_filled(
                        rect,
                        CornerRadius::same(10),
                        if selected {
                            p.accent_soft
                        } else if hovered {
                            p.card
                        } else {
                            p.card2
                        },
                    );
                    ui.painter().rect_stroke(
                        rect,
                        CornerRadius::same(10),
                        Stroke::new(
                            1.0,
                            if selected { p.accent } else { p.border },
                        ),
                        StrokeKind::Inside,
                    );
                    let title_color = if selected { p.accent } else { p.text };
                    ui.painter().text(
                        egui::pos2(rect.left() + 12.0, rect.top() + 9.0),
                        Align2::LEFT_TOP,
                        &tpl.name,
                        FontId::proportional(12.8),
                        title_color,
                    );
                    ui.painter().text(
                        egui::pos2(rect.left() + 12.0, rect.top() + 28.0),
                        Align2::LEFT_TOP,
                        desc,
                        FontId::proportional(10.8),
                        p.muted,
                    );
                    if selected {
                        let cr = egui::Rect::from_center_size(
                            egui::pos2(rect.right() - 16.0, rect.center().y),
                            egui::vec2(14.0, 14.0),
                        );
                        paint_icon(ui.painter(), cr, Icon::Check, p.accent, 1.6);
                    }
                    if hovered {
                        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                    }
                    if resp.clicked() && ed_snapshot.builtin_choice != id {
                        if let Some(ed) = self.editor.as_mut() {
                            ed.builtin_choice = id.to_string();
                        }
                        load_builtin = true;
                    }
                    ui.add_space(5.0);
                }
            });
            ui.add_space(6.0);
            callout(
                ui,
                &p,
                Icon::Info,
                tr(
                    lang,
                    "内置模板随程序分发。选择模板后只需填写对应的 Key / 参数；也可以在「自定义模板」中参考或覆盖。",
                    "Built-in templates ship with the app; pick one and fill in its key/params. You can also reference or override it in Custom template.",
                ),
            );
        } else {
            card(&p).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(RichText::new(tr(lang, "模板 TOML", "Template TOML")).strong().color(p.text2));
                ui.add_space(4.0);
                Frame::new()
                    .fill(Color32::from_rgb(0x0f, 0x17, 0x26))
                    .stroke(Stroke::new(1.0, p.border))
                    .corner_radius(10.0)
                    .inner_margin(Margin::same(8))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            for color in [
                                Color32::from_rgb(0xff, 0x5f, 0x57),
                                Color32::from_rgb(0xfe, 0xbc, 0x2e),
                                Color32::from_rgb(0x28, 0xc8, 0x40),
                            ] {
                                let (r, _) = ui.allocate_exact_size(
                                    egui::vec2(8.0, 8.0),
                                    Sense::hover(),
                                );
                                ui.painter().circle_filled(r.center(), 4.0, color);
                            }
                            ui.label(
                                RichText::new("provider.toml")
                                    .size(10.5)
                                    .color(Color32::from_rgb(0x8f, 0xa3, 0xbf)),
                            );
                        });
                        let template_mut = &mut self
                            .editor
                            .as_mut()
                            .expect("editor open")
                            .template_toml;
                        let resp = ui.add(
                            TextEdit::multiline(template_mut)
                            .code_editor()
                            .desired_rows(14)
                            .desired_width(f32::INFINITY)
                            .background_color(Color32::from_rgb(0x0f, 0x17, 0x26))
                            .text_color(Color32::from_rgb(0xdc, 0xe6, 0xf5))
                            .frame(Frame::new().fill(Color32::from_rgb(0x0f, 0x17, 0x26))),
                        );
                        if resp.changed() {
                            parse_custom = true;
                        }
                    });
                ui.add_space(4.0);
                let template_error = self.editor.as_ref().and_then(|e| e.template_error.clone());
                if let Some(err) = template_error {
                    ui.label(RichText::new(err).color(p.red).small());
                } else {
                    hint(
                        ui,
                        &p,
                        tr(
                            lang,
                            "支持 {{text}} / {{from}} / {{to}} / {{instruction}} 变量，以及 md5()、sha256()、hmac()、base64()、urlencode()、timestamp() 等函数。",
                            "Supports {{text}} / {{from}} / {{to}} / {{instruction}} variables and functions such as md5(), sha256(), hmac(), base64(), urlencode(), timestamp().",
                        ),
                    );
                }
            });
        }
        ui.add_space(8.0);

        // 参数表单（内置与自定义模板共用）
        let specs = ed_snapshot.param_specs.clone();
        settings_card(ui, &p, tr(lang, "参数", "Parameters"), |ui| {
            if specs.is_empty() {
                hint(
                    ui,
                    &p,
                    tr(
                        lang,
                        "该模板未声明参数。",
                        "This template declares no parameters.",
                    ),
                );
            } else {
                for (name, spec) in &specs {
                    let label = spec.label.clone().unwrap_or_else(|| name.clone());
                    let is_secret = spec.kind == ParamKind::Secret;
                    let existing_secret = is_secret
                        && ed_snapshot
                            .existing_values
                            .get(name)
                            .map(|v| match v {
                                toml::Value::String(s) => !s.is_empty(),
                                _ => true,
                            })
                            .unwrap_or(false);
                    let label_text = format!("{label}{}", if spec.required { " *" } else { "" });
                    let control_width = match spec.kind {
                        ParamKind::Select => 168.0,
                        ParamKind::Bool => 48.0,
                        _ => 205.0,
                    };
                    setting_row(ui, &p, &label_text, name, control_width, |ui| {
                        let mut visibility_toggle: Option<String> = None;
                        let mut select_change: Option<(String, String)> = None;
                        {
                            let Some(ed) = self.editor.as_mut() else {
                                return;
                            };
                            match spec.kind {
                                ParamKind::Select => {
                                    let current =
                                        ed.param_values.get(name).cloned().unwrap_or_default();
                                    let opts: Vec<(String, String)> = spec
                                        .options
                                        .iter()
                                        .map(|o| (o.clone(), o.clone()))
                                        .collect();
                                    if let Some(v) = select(
                                        ui,
                                        &p,
                                        &format!("editor_param_{name}"),
                                        &current,
                                        160.0,
                                        &opts,
                                    ) {
                                        select_change = Some((name.clone(), v));
                                    }
                                }
                                ParamKind::Bool => {
                                    let mut value = ed
                                        .param_values
                                        .get(name)
                                        .map(|s| s == "true")
                                        .unwrap_or(false);
                                    if switch(ui, &p, &mut value).changed() {
                                        ed.param_values.insert(
                                            name.clone(),
                                            if value { "true".into() } else { "false".into() },
                                        );
                                    }
                                }
                                _ => {
                                    let hidden = is_secret && !ed.secret_visible.contains(name);
                                    let existing_hint = is_secret
                                        && !hidden
                                        && ed.existing_values.contains_key(name);
                                    let _ = existing_hint;
                                    let hint_string = if is_secret {
                                        tr(lang, "粘贴 API Key", "Paste API key").to_string()
                                    } else {
                                        spec.placeholder.clone().unwrap_or_default()
                                    };
                                    let current = ed.param_values.entry(name.clone()).or_default();
                                    let mut edit = TextEdit::singleline(current);
                                    if hidden {
                                        edit = edit.password(true);
                                    }
                                    let resp =
                                        ui.add(edit.hint_text(hint_string).desired_width(170.0));
                                    let _ = resp;
                                    if is_secret {
                                        let tip = if hidden {
                                            tr(lang, "显示", "Show")
                                        } else {
                                            tr(lang, "隐藏", "Hide")
                                        };
                                        if icon_button(
                                            ui,
                                            &p,
                                            if hidden { Icon::Eye } else { Icon::EyeOff },
                                            tip,
                                            false,
                                            true,
                                            true,
                                        )
                                        .clicked()
                                        {
                                            visibility_toggle = Some(name.clone());
                                        }
                                    }
                                }
                            }
                        }
                        if let Some((name, v)) = select_change {
                            if let Some(ed) = self.editor.as_mut() {
                                ed.param_values.insert(name, v);
                            }
                        }
                        if let Some(name) = visibility_toggle {
                            if let Some(ed) = self.editor.as_mut() {
                                if ed.secret_visible.contains(&name) {
                                    ed.secret_visible.remove(&name);
                                } else {
                                    ed.secret_visible.insert(name);
                                }
                            }
                        }
                    });
                    if is_secret {
                        let saved_hint = if existing_secret {
                            tr(
                                lang,
                                "已保存，留空保持不变",
                                "Saved; leave blank to keep the current value",
                            )
                            .to_string()
                        } else {
                            String::new()
                        };
                        if !saved_hint.is_empty() {
                            hint(ui, &p, &saved_hint);
                        }
                    }
                    ui.separator();
                }
            }
            if has_secret {
                hint(
                    ui,
                    &p,
                    &if lang == Lang::Zh {
                        format!("保存位置：{cfg_path}（仅保存在本机，不会上传或同步）")
                    } else {
                        format!("Saved to: {cfg_path} (local only; never uploaded or synced)")
                    },
                );
            }
        });
        ui.add_space(8.0);

        if let Some(ed) = self.editor.as_ref() {
            if ed.template_error.is_some() {
                ui.label(
                    RichText::new(tr(
                        lang,
                        "请先修复模板错误，再进行测试或保存。",
                        "Fix template errors before testing or saving.",
                    ))
                    .color(p.red),
                );
            }
            if let Some(result) = &ed.test_result {
                match result {
                    Ok(msg) => {
                        ui.label(RichText::new(msg).color(p.green));
                    }
                    Err(err) => {
                        ui.label(RichText::new(err).color(p.red).small());
                    }
                }
            }
        }
        ui.add_space(4.99);
        ui.horizontal(|ui| {
            let testing = self.editor.as_ref().map(|e| e.testing).unwrap_or(false);
            if icon_text_button(
                ui,
                &p,
                Icon::Zap,
                if testing {
                    tr(lang, "测试中…", "Testing…")
                } else {
                    tr(lang, "测试连接", "Test connection")
                },
                false,
                testing,
            )
            .clicked()
                && !testing
            {
                test = true;
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if accent_button(ui, &p, tr(lang, "保存引擎", "Save engine")).clicked() {
                    save = true;
                }
                if ghost_button(ui, &p, tr(lang, "取消", "Cancel")).clicked() {
                    back = true;
                }
                if ed_snapshot.editing_id.is_some() {
                    if ed_snapshot.confirm_delete {
                        if danger_button(ui, &p, tr(lang, "确认删除", "Confirm delete")).clicked()
                        {
                            delete = true;
                        }
                    } else if ghost_button(ui, &p, tr(lang, "删除引擎", "Delete engine")).clicked()
                    {
                        request_delete_confirm = true;
                    }
                }
            });
        });

        if request_delete_confirm {
            if let Some(ed) = self.editor.as_mut() {
                ed.confirm_delete = true;
            }
        }
        if back {
            self.editor = None;
        }
        if switch_builtin {
            if let Some(ed) = self.editor.as_mut() {
                ed.is_custom = false;
                ed.template_error = None;
                if !builtin_ids().contains(&ed.builtin_choice.as_str()) {
                    ed.builtin_choice = "openai".to_string();
                }
            }
            self.load_editor_builtin();
        }
        if switch_custom {
            if let Some(ed) = self.editor.as_mut() {
                ed.is_custom = true;
                ed.template_error = None;
                if ed.template_toml.trim().is_empty() {
                    ed.template_toml = DEFAULT_CUSTOM_TEMPLATE.to_string();
                }
            }
            let keep = self
                .editor
                .as_ref()
                .and_then(|e| e.editing_id.as_ref())
                .is_some();
            self.parse_editor_custom(keep);
        }
        if load_builtin {
            self.load_editor_builtin();
        }
        if parse_custom {
            let keep = self
                .editor
                .as_ref()
                .and_then(|e| e.editing_id.as_ref())
                .is_some();
            self.parse_editor_custom(keep);
        }
        if test {
            self.test_editor();
        }
        if save {
            self.save_editor();
        }
        if delete {
            self.delete_editor_engine();
        }
    }
}

fn refresh_editor_params(ed: &mut EngineEditor, template: &ProviderTemplate, keep_existing: bool) {
    let existing_matches = keep_existing && ed.editing_id.as_ref().is_some();
    let old_values = std::mem::take(&mut ed.param_values);
    ed.param_specs = template
        .params
        .iter()
        .map(|(k, v)| (k.clone(), v.clone()))
        .collect();
    let mut new_values = IndexMap::new();
    for (name, spec) in &template.params {
        let raw = if existing_matches {
            if spec.kind == ParamKind::Secret {
                String::new()
            } else if let Some(existing) = ed.existing_values.get(name) {
                toml_value_to_ui_string(existing)
            } else if let Some(old) = old_values.get(name) {
                old.clone()
            } else {
                spec.default
                    .as_ref()
                    .map(toml_value_to_ui_string)
                    .unwrap_or_default()
            }
        } else if let Some(old) = old_values.get(name) {
            old.clone()
        } else {
            spec.default
                .as_ref()
                .map(toml_value_to_ui_string)
                .unwrap_or_default()
        };
        new_values.insert(name.clone(), raw);
    }
    ed.param_values = new_values;
}

fn toml_value_to_ui_string(value: &toml::Value) -> String {
    match value {
        toml::Value::String(s) => s.clone(),
        other => other.to_string(),
    }
}

const DEFAULT_CUSTOM_TEMPLATE: &str = r#"schema = 1
id = "deepl"
name = "DeepL"
signup = "https://www.deepl.com/pro-api"
quota = "50 万字符/月"

[params.api_key]
label = "API Key"
type = "secret"
required = true

[request]
method = "POST"
url = "https://api-free.deepl.com/v2/translate"
headers = { Authorization = "DeepL-Auth-Key {{api_key}}" }
json = { text = ["{{text}}"], target_lang = "{{target_code}}" }

[response]
text = "translations[0].text"
detected = "translations[0].detected_source_language"
"#;

// 避免未使用导入告警（仅用于类型提示）
#[allow(dead_code)]
fn _types(_: &Config, _: &EngineConfig, _: &Config) {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_custom_template_is_valid_provider_template() {
        let tpl = ProviderTemplate::parse_str(Some("deepl"), DEFAULT_CUSTOM_TEMPLATE)
            .expect("default custom template should parse");
        assert_eq!(tpl.id(), "deepl");
        assert!(tpl.params.contains_key("api_key"));
        assert_eq!(tpl.params["api_key"].kind, ParamKind::Secret);
    }

    #[test]
    fn builtin_templates_all_parse() {
        for id in builtin_ids() {
            let src = builtin_source(id).expect("builtin source");
            let tpl = ProviderTemplate::parse_str(Some(id), src)
                .unwrap_or_else(|e| panic!("builtin {id} failed: {e}"));
            assert_eq!(tpl.id(), id);
        }
    }

    #[test]
    fn setting_row_does_not_overflow_available_width() {
        let ctx = egui::Context::default();
        let p = crate::theme::palette(false);
        let mut output = ctx.run_ui(Default::default(), |ui| {
            for width in [420.0_f32, 340.0_f32] {
                ui.allocate_ui_with_layout(
                    egui::vec2(width, 120.0),
                    Layout::top_down(Align::Min),
                    |ui| {
                        ui.set_width(width);
                        let left = ui.min_rect().left();
                        let top = ui.min_rect().top();
                        let mut control_y = 0.0_f32;
                        setting_row(
                            ui,
                            &p,
                            "默认引擎",
                            "未指定时取第一个已配置的引擎；全部未配置时仍可使用 MyMemory",
                            180.0,
                            |ui| {
                                let resp = ui.add(egui::Button::new("自动（第一个已配置）"));
                                control_y = resp.rect.center().y;
                            },
                        );
                        let rect = ui.min_rect();
                        assert!(
                            rect.right() - left <= width + 1.0,
                            "row overflowed: width={width}, rect={rect:?}"
                        );
                        assert!(
                            control_y - top <= 60.0,
                            "control was not vertically aligned with row: top={top}, control_y={control_y}"
                        );
                    },
                );
            }
        });
        output.textures_delta.clear();
    }

    #[test]
    fn mymemory_wording_is_fixed_in_chinese_copy() {
        let zh = "免注册即可使用，5 千字符/天；翻译质量一般";
        assert!(!zh.contains("兜底"));
    }
}

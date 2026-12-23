//! 主界面、结果卡片、历史抽屉与 toast 渲染，以及自定义控件与图标按钮。

use std::time::Duration;

use eframe::egui::{
    self, Align, Align2, Color32, CornerRadius, CursorIcon, FontId, Frame, Layout, Margin, Order,
    Popup, PopupCloseBehavior, Rect, RichText, ScrollArea, Sense, Stroke, StrokeKind, TextEdit,
    TextStyle,
};
use transgo_core::config::Config;
use transgo_core::types::Translation;

use crate::app::{
    clipboard_get, history_group_and_time, lang_display_name, CompareItem, CompareState,
    SettingsTab, TransgoApp, TranslateStatus,
};
use crate::i18n::{tr, Lang};
use crate::icons::{paint_icon, Icon};
use crate::theme::Palette;

// ------------------------------------------------------------------ 基础样式

/// 译文卡片统一高度换算：配置值是卡片整体高度，减去卡片上下内边距后得到内容区高度。
const RESULT_CARD_VERTICAL_MARGINS: f32 = 28.0;
/// 结果卡片底部分隔线 + 元信息行预留高度。
const RESULT_CARD_META_RESERVE: f32 = 27.0;
/// 空状态内容的自然高度估算，用于把多出的高度均分到上下留白以保持垂直居中。
const RESULT_EMPTY_NATURAL_INNER_HEIGHT: f32 = 198.0;
const RESULT_CARD_SCROLL_MIN_HEIGHT: f32 = 56.0;

fn result_card_inner_target_height(config_height: u32) -> f32 {
    (config_height as f32 - RESULT_CARD_VERTICAL_MARGINS).max(120.0)
}

pub fn card(p: &Palette) -> Frame {
    Frame::new()
        .fill(p.card)
        .stroke(Stroke::new(1.0, p.border))
        .corner_radius(14.0)
        .inner_margin(Margin::same(14))
}

pub fn card2(p: &Palette) -> Frame {
    Frame::new()
        .fill(p.card2)
        .stroke(Stroke::new(1.0, p.border))
        .corner_radius(12.0)
        .inner_margin(Margin::same(10))
}

pub fn accent_button(ui: &mut egui::Ui, p: &Palette, label: &str) -> egui::Response {
    let resp = ui.add(
        egui::Button::new(RichText::new(label).color(Color32::WHITE).strong())
            .fill(p.accent)
            .stroke(Stroke::NONE)
            .corner_radius(9.0)
            .min_size(egui::vec2(0.0, 32.0)),
    );
    if resp.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    resp
}

pub fn ghost_button(ui: &mut egui::Ui, p: &Palette, label: &str) -> egui::Response {
    let resp = ui.add(
        egui::Button::new(RichText::new(label).color(p.text2))
            .fill(p.card2)
            .stroke(Stroke::new(1.0, p.border))
            .corner_radius(8.0)
            .min_size(egui::vec2(0.0, 28.0)),
    );
    if resp.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    resp
}

pub fn danger_button(ui: &mut egui::Ui, p: &Palette, label: &str) -> egui::Response {
    ui.add(
        egui::Button::new(RichText::new(label).color(p.red))
            .fill(p.red_soft)
            .stroke(Stroke::new(1.0, p.red))
            .corner_radius(8.0)
            .min_size(egui::vec2(0.0, 28.0)),
    )
}

/// 立即显示的自定义悬停提示，不依赖默认 tooltip 延迟；用于顶栏图标与结果卡片拖动手柄。
fn show_hover_tooltip(ctx: &egui::Context, response: &egui::Response, text: &str) {
    if !response.hovered() {
        return;
    }
    let galley = ctx.fonts_mut(|fonts| {
        fonts.layout_no_wrap(text.to_string(), FontId::proportional(11.5), Color32::WHITE)
    });
    let size = galley.size() + egui::vec2(16.0, 10.0);
    let screen = ctx.content_rect();
    let mut x = response.rect.center().x - size.x / 2.0;
    let max_x = (screen.right() - size.x - 4.0).max(screen.left() + 4.0);
    x = x.clamp(screen.left() + 4.0, max_x);
    let mut y = response.rect.bottom() + 6.0;
    if y + size.y > screen.bottom() - 4.0 {
        y = response.rect.top() - size.y - 6.0;
    }
    egui::Area::new(response.id.with("hover_tip"))
        .order(Order::Tooltip)
        .fixed_pos(egui::pos2(x, y))
        .interactable(false)
        .show(ctx, |ui| {
            Frame::new()
                .fill(Color32::from_rgb(0x1b, 0x24, 0x36))
                .corner_radius(7.0)
                .inner_margin(Margin::symmetric(8, 5))
                .show(ui, |ui| {
                    ui.add(
                        egui::Label::new(RichText::new(text).size(11.5).color(Color32::WHITE))
                            .wrap_mode(egui::TextWrapMode::Extend),
                    );
                });
        });
}

/// 仅线条图标的方形按钮（顶栏、输入框、历史工具行等）。
pub fn icon_button(
    ui: &mut egui::Ui,
    p: &Palette,
    icon: Icon,
    tooltip: &str,
    active: bool,
    bordered: bool,
    tiny: bool,
) -> egui::Response {
    let size = if tiny { 27.0 } else { 31.0 };
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(size, size), Sense::click());
    let hovered = resp.hovered();
    let fill = if active {
        p.accent_soft
    } else if bordered {
        if hovered {
            p.card
        } else {
            p.card2
        }
    } else if hovered {
        p.card2
    } else {
        Color32::TRANSPARENT
    };
    let stroke = if bordered {
        Stroke::new(1.0, if active { p.accent } else { p.border })
    } else if active {
        Stroke::new(1.0, p.accent)
    } else {
        Stroke::NONE
    };
    if fill != Color32::TRANSPARENT {
        ui.painter().rect_filled(rect, CornerRadius::same(8), fill);
    }
    if stroke != Stroke::NONE {
        ui.painter()
            .rect_stroke(rect, CornerRadius::same(8), stroke, StrokeKind::Inside);
    }
    let color = if active {
        p.accent
    } else if hovered {
        p.text
    } else {
        p.text2
    };
    let icon_rect = Rect::from_center_size(rect.center(), egui::vec2(size * 0.56, size * 0.56));
    paint_icon(ui.painter(), icon_rect, icon, color, 1.55);
    if hovered {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    show_hover_tooltip(ui.ctx(), &resp, tooltip);
    resp
}

/// 图标 + 文案按钮，使用线条图标并保持自定义圆角样式。
pub fn icon_text_button(
    ui: &mut egui::Ui,
    p: &Palette,
    icon: Icon,
    label: &str,
    primary: bool,
    active: bool,
) -> egui::Response {
    let font_id = TextStyle::Button.resolve(ui.style());
    let color = if primary {
        Color32::WHITE
    } else if active {
        p.accent
    } else {
        p.text2
    };
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_string(), font_id, color);
    let width = galley.size().x + 34.0;
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(width.max(30.0), 30.0), Sense::click());
    let hovered = resp.hovered();
    let fill = if primary {
        if hovered {
            p.accent.gamma_multiply(0.92)
        } else {
            p.accent
        }
    } else if active {
        p.accent_soft
    } else if hovered {
        p.card
    } else {
        p.card2
    };
    ui.painter().rect_filled(rect, CornerRadius::same(9), fill);
    if !primary {
        let stroke_color = if active { p.accent } else { p.border };
        ui.painter().rect_stroke(
            rect,
            CornerRadius::same(9),
            Stroke::new(1.0, stroke_color),
            StrokeKind::Inside,
        );
    }
    let icon_rect = Rect::from_center_size(
        egui::pos2(rect.left() + 16.0, rect.center().y),
        egui::vec2(15.0, 15.0),
    );
    paint_icon(ui.painter(), icon_rect, icon, color, 1.5);
    ui.painter().galley(
        egui::pos2(rect.left() + 27.0, rect.center().y - galley.size().y / 2.0),
        galley,
        color,
    );
    if hovered {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    resp
}

/// 紧凑型图标 + 文案按钮（用于引擎列表等密集行内操作）。
pub fn small_icon_text_button(
    ui: &mut egui::Ui,
    p: &Palette,
    icon: Icon,
    label: &str,
    active: bool,
) -> egui::Response {
    let font_id = FontId::proportional(11.8);
    let color = if active { p.accent } else { p.text2 };
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_string(), font_id, color);
    let width = galley.size().x + 29.0;
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(width.max(30.0), 26.0), Sense::click());
    let hovered = resp.hovered();
    ui.painter().rect_filled(
        rect,
        CornerRadius::same(8),
        if active {
            p.accent_soft
        } else if hovered {
            p.card
        } else {
            p.card2
        },
    );
    ui.painter().rect_stroke(
        rect,
        CornerRadius::same(8),
        Stroke::new(1.0, if active { p.accent } else { p.border }),
        StrokeKind::Inside,
    );
    let icon_rect = Rect::from_center_size(
        egui::pos2(rect.left() + 13.0, rect.center().y),
        egui::vec2(13.0, 13.0),
    );
    paint_icon(ui.painter(), icon_rect, icon, color, 1.45);
    ui.painter().galley(
        egui::pos2(rect.left() + 23.0, rect.center().y - galley.size().y / 2.0),
        galley,
        color,
    );
    if hovered {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    resp
}

/// 自定义下拉选择框：圆角菜单、选中底色与勾号、自动贴合窗口边缘。
pub fn select(
    ui: &mut egui::Ui,
    p: &Palette,
    id: &str,
    current: &str,
    width: f32,
    options: &[(String, String)],
) -> Option<String> {
    let selected_text = options
        .iter()
        .find(|(v, _)| v == current)
        .map(|(_, l)| l.clone())
        .unwrap_or_else(|| current.to_string());
    let font_id = TextStyle::Button.resolve(ui.style());
    let galley = ui.painter().layout_no_wrap(selected_text, font_id, p.text);
    let btn_w = width.max(galley.size().x + 38.0);
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(btn_w, 30.0), Sense::click());
    let open = Popup::is_id_open(ui.ctx(), Popup::default_response_id(&resp));
    let hovered = resp.hovered() || open;
    ui.painter().rect_filled(
        rect,
        CornerRadius::same(8),
        if open || hovered { p.card } else { p.card2 },
    );
    ui.painter().rect_stroke(
        rect,
        CornerRadius::same(8),
        Stroke::new(1.0, if open { p.accent } else { p.border }),
        StrokeKind::Inside,
    );
    ui.painter().galley(
        egui::pos2(rect.left() + 10.0, rect.center().y - galley.size().y / 2.0),
        galley,
        p.text,
    );
    let chev = Rect::from_center_size(
        egui::pos2(rect.right() - 13.0, rect.center().y),
        egui::vec2(12.0, 12.0),
    );
    paint_icon(ui.painter(), chev, Icon::ChevronDown, p.muted, 1.5);
    if hovered {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    let _ = id;
    let mut chosen: Option<String> = None;
    Popup::from_toggle_button_response(&resp)
        .close_behavior(PopupCloseBehavior::CloseOnClickOutside)
        .frame(
            Frame::new()
                .fill(p.card)
                .stroke(Stroke::new(1.0, p.border))
                .corner_radius(12.0)
                .inner_margin(Margin::same(5)),
        )
        .width(btn_w.max(160.0))
        .show(|ui| {
            ScrollArea::vertical()
                .max_height(300.0)
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 2.0;
                    for (value, label) in options {
                        let selected = value == current;
                        let (row_rect, row_resp) = ui.allocate_exact_size(
                            egui::vec2(ui.available_width(), 29.0),
                            Sense::click(),
                        );
                        let row_hover = row_resp.hovered();
                        if selected {
                            ui.painter().rect_filled(
                                row_rect,
                                CornerRadius::same(8),
                                p.accent_soft,
                            );
                        } else if row_hover {
                            ui.painter()
                                .rect_filled(row_rect, CornerRadius::same(8), p.card2);
                        }
                        if selected {
                            let check_rect = Rect::from_center_size(
                                egui::pos2(row_rect.left() + 14.0, row_rect.center().y),
                                egui::vec2(13.0, 13.0),
                            );
                            paint_icon(ui.painter(), check_rect, Icon::Check, p.accent, 1.6);
                        }
                        let color = if selected { p.accent } else { p.text };
                        let f_id = TextStyle::Button.resolve(ui.style());
                        let g = ui.painter().layout_no_wrap(label.clone(), f_id, color);
                        ui.painter().galley(
                            egui::pos2(
                                row_rect.left() + 27.0,
                                row_rect.center().y - g.size().y / 2.0,
                            ),
                            g,
                            color,
                        );
                        if row_hover {
                            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                        }
                        if row_resp.clicked() {
                            chosen = Some(value.clone());
                            Popup::close_all(ui.ctx());
                        }
                    }
                });
        });
    chosen.filter(|v| v != current)
}

/// 自定义开关。
pub fn switch(ui: &mut egui::Ui, p: &Palette, on: &mut bool) -> egui::Response {
    let (rect, mut resp) = ui.allocate_exact_size(egui::vec2(38.0, 22.0), Sense::click());
    if resp.clicked() {
        *on = !*on;
        resp.mark_changed();
    }
    let track_rect = Rect::from_center_size(rect.center(), egui::vec2(38.0, 22.0));
    let fill = if *on { p.accent } else { p.chip };
    ui.painter()
        .rect_filled(track_rect, CornerRadius::same(11), fill);
    if !*on {
        ui.painter().rect_stroke(
            track_rect,
            CornerRadius::same(11),
            Stroke::new(1.0, p.border),
            StrokeKind::Inside,
        );
    }
    let knob_x = if *on {
        track_rect.right() - 11.0
    } else {
        track_rect.left() + 11.0
    };
    ui.painter().circle_filled(
        egui::pos2(knob_x, track_rect.center().y),
        8.0,
        if *on { Color32::WHITE } else { p.muted },
    );
    if resp.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    resp
}

/// 自定义复选框行（用于对比引擎选择）。
pub fn check_row(
    ui: &mut egui::Ui,
    p: &Palette,
    checked: bool,
    title: &str,
    subtitle: &str,
) -> bool {
    let (rect, resp) =
        ui.allocate_exact_size(egui::vec2(ui.available_width(), 38.0), Sense::click());
    let hovered = resp.hovered();
    if hovered {
        ui.painter()
            .rect_filled(rect, CornerRadius::same(8), p.card2);
    }
    let box_rect = Rect::from_center_size(
        egui::pos2(rect.left() + 16.0, rect.center().y),
        egui::vec2(16.0, 16.0),
    );
    let fill = if checked { p.accent } else { p.card };
    ui.painter()
        .rect_filled(box_rect, CornerRadius::same(4), fill);
    ui.painter().rect_stroke(
        box_rect,
        CornerRadius::same(4),
        Stroke::new(1.0, if checked { p.accent } else { p.border }),
        StrokeKind::Inside,
    );
    if checked {
        paint_icon(
            ui.painter(),
            box_rect.shrink(2.5),
            Icon::Check,
            Color32::WHITE,
            1.8,
        );
    }
    ui.painter().text(
        egui::pos2(rect.left() + 32.0, rect.center().y - 6.5),
        Align2::LEFT_CENTER,
        title,
        FontId::proportional(12.6),
        p.text,
    );
    if !subtitle.is_empty() {
        ui.painter().text(
            egui::pos2(rect.left() + 32.0, rect.center().y + 7.5),
            Align2::LEFT_CENTER,
            subtitle,
            FontId::proportional(10.8),
            p.muted,
        );
    }
    if hovered {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    resp.clicked()
}

pub fn hint(ui: &mut egui::Ui, p: &Palette, text: &str) {
    ui.add(egui::Label::new(RichText::new(text).size(11.3).color(p.muted)).wrap());
}

pub fn section_title(ui: &mut egui::Ui, p: &Palette, text: &str) {
    ui.label(RichText::new(text).strong().color(p.text2));
}

pub fn callout(ui: &mut egui::Ui, p: &Palette, icon: Icon, text: &str) {
    Frame::new()
        .fill(p.card2)
        .stroke(Stroke::new(1.0, p.border))
        .corner_radius(10.0)
        .inner_margin(Margin::same(10))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                let (rect, _) = ui.allocate_exact_size(egui::vec2(18.0, 18.0), Sense::hover());
                paint_icon(ui.painter(), rect, icon, p.muted, 1.5);
                ui.add(egui::Label::new(RichText::new(text).size(11.5).color(p.text2)).wrap());
            });
        });
}

/// 快捷键显示：`Ctrl + Alt + T`。
pub fn format_hotkey(value: &str) -> String {
    value
        .split('+')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join(" + ")
}

/// 通用文本按钮（用于路径选择、选择文件等）。留作外部调用占位。
#[allow(dead_code)]
pub fn small_ghost(ui: &mut egui::Ui, p: &Palette, label: &str) -> egui::Response {
    ghost_button(ui, p, label)
}

// ------------------------------------------------------------------ 主界面

impl TransgoApp {
    pub fn render(&mut self, ui: &mut egui::Ui) {
        // 打开设置或历史浮层时不再保留待执行的原文聚焦，避免返回主视图后意外抢焦点。
        if self.settings_open || self.history_open {
            self.pending_source_focus = false;
        }
        egui::CentralPanel::default()
            .frame(
                Frame::new()
                    .fill(self.palette.bg)
                    .inner_margin(Margin::same(0)),
            )
            .show(ui, |ui| {
                if self.settings_open {
                    self.render_settings(ui);
                } else {
                    self.render_header(ui);
                    self.render_main(ui);
                }
            });
        self.render_history_overlay(ui.ctx());
        self.render_toast(ui.ctx());
    }

    fn render_header(&mut self, ui: &mut egui::Ui) {
        let p = self.palette;
        let lang = self.lang;
        Frame::new()
            .fill(self.palette.bg)
            .inner_margin(Margin::symmetric(16, 8))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new("transgo").size(18.5).strong().color(p.text));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if icon_button(
                            ui,
                            &p,
                            Icon::Settings,
                            tr(lang, "设置", "Settings"),
                            false,
                            false,
                            false,
                        )
                        .clicked()
                        {
                            self.history_open = false;
                            self.settings_open = true;
                            self.settings_tab = SettingsTab::General;
                            self.narrow_detail = false;
                            self.editor = None;
                        }
                        if icon_button(
                            ui,
                            &p,
                            Icon::Clock,
                            tr(lang, "历史记录", "History"),
                            self.history_open,
                            false,
                            false,
                        )
                        .clicked()
                        {
                            self.history_open = !self.history_open;
                            if self.history_open {
                                self.refresh_history();
                            }
                        }
                        if icon_button(
                            ui,
                            &p,
                            Icon::Compare,
                            tr(lang, "切换对比模式", "Toggle compare mode"),
                            self.compare_mode,
                            false,
                            false,
                        )
                        .clicked()
                        {
                            self.compare_mode = !self.compare_mode;
                            self.history_open = false;
                            if self.compare_mode && !self.source_text.trim().is_empty() {
                                self.start_compare();
                            }
                        }
                    });
                });
            });
        ui.separator();
    }

    fn render_main(&mut self, ui: &mut egui::Ui) {
        let p = self.palette;
        let lang = self.lang;
        ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                Frame::new()
                    .inner_margin(Margin::symmetric(16, 6))
                    .show(ui, |ui| {
                        if let Some(err) = self.config_error.clone() {
                            Frame::new()
                                .fill(p.red_soft)
                                .corner_radius(10.0)
                                .inner_margin(Margin::same(8))
                                .show(ui, |ui| {
                                    ui.label(
                                        RichText::new(format!(
                                            "{}: {err}",
                                            tr(
                                                lang,
                                                "配置读取失败，当前使用默认值（不会覆盖原配置）",
                                                "Config load failed; using defaults (original file will not be overwritten)"
                                            )
                                        ))
                                        .color(p.red),
                                    );
                                });
                            ui.add_space(8.0);
                        }
                        if let Some(err) = self.engine_error.clone() {
                            ui.label(RichText::new(err).color(p.red).small());
                            ui.add_space(6.0);
                        }
                        self.render_toolbar(ui);
                        self.render_input_card(ui);
                        self.render_result_card(ui);
                        ui.add_space(10.0);
                    });
            });
    }

    fn render_toolbar(&mut self, ui: &mut egui::Ui) {
        let p = self.palette;
        let lang = self.lang;
        let configured: Vec<crate::app::EngineRow> = self
            .engines
            .iter()
            .filter(|r| r.configured)
            .cloned()
            .collect();
        let mut pick_engine: Option<String> = None;
        let mut manage_engines = false;
        let mut new_compare: Option<Vec<String>> = None;
        let mut toast_msg: Option<String> = None;

        ui.horizontal(|ui| {
            if self.compare_mode {
                let title = if lang == Lang::Zh {
                    format!("对比模式 · {} 个引擎", self.compare_engines.len())
                } else {
                    format!("Compare · {} engine(s)", self.compare_engines.len())
                };
                let resp = picker_button(
                    ui,
                    &p,
                    Icon::Compare,
                    &title,
                    tr(lang, "同时请求，按引擎展示结果", "Parallel requests, results per engine"),
                    220.0,
                );
                let selected_before = self.compare_engines.clone();
                let mut selected = self.compare_engines.clone();
                Popup::from_toggle_button_response(&resp)
                    .close_behavior(PopupCloseBehavior::CloseOnClickOutside)
                    .frame(
                        Frame::new()
                            .fill(p.card)
                            .stroke(Stroke::new(1.0, p.border))
                            .corner_radius(13.0)
                            .inner_margin(Margin::same(6)),
                    )
                    .width(270.0)
                    .show(|ui| {
                        ui.label(
                            RichText::new(tr(
                                lang,
                                "选择参与对比的引擎",
                                "Choose engines to compare",
                            ))
                            .size(10.5)
                            .strong()
                            .color(p.faint),
                        );
                        for row in &configured {
                            let checked = selected.contains(&row.id);
                            let sub = if row.id == "mymemory" {
                                tr(
                                    lang,
                                    "免注册即可使用，5 千字符/天；翻译质量一般",
                                    "No signup · 5K chars/day; quality may be limited",
                                )
                            } else {
                                &row.summary
                            };
                            if check_row(ui, &p, checked, &row.name, sub) {
                                if checked {
                                    if selected.len() <= 1 {
                                        toast_msg = Some(
                                            tr(lang, "至少保留一个引擎", "Keep at least one engine")
                                                .to_string(),
                                        );
                                    } else {
                                        selected.retain(|x| x != &row.id);
                                    }
                                } else if !selected.contains(&row.id) {
                                    selected.push(row.id.clone());
                                }
                            }
                        }
                        ui.separator();
                        hint(
                            ui,
                            &p,
                            tr(
                                lang,
                                "至少选择 1 个引擎。每个引擎会单独发起请求并计入各自额度。",
                                "Select at least 1 engine. Each engine sends its own request and counts toward its quota.",
                            ),
                        );
                    });
                if selected != selected_before {
                    new_compare = Some(selected);
                }
            } else {
                let current = self.current_engine().cloned();
                let (name, sub) = match &current {
                    Some(row) => {
                        let sub = if row.id == "mymemory" {
                            tr(lang, "免注册 · 质量一般", "No signup · basic quality").to_string()
                        } else if !row.summary.trim().is_empty() {
                            row.summary.clone()
                        } else {
                            row.template_id.clone()
                        };
                        (row.name.clone(), sub)
                    }
                    None => (
                        tr(lang, "没有已配置的引擎", "No configured engine").to_string(),
                        String::new(),
                    ),
                };
                let resp = picker_button(ui, &p, Icon::Globe, &name, &sub, 220.0);
                Popup::from_toggle_button_response(&resp)
                    .close_behavior(PopupCloseBehavior::CloseOnClickOutside)
                    .frame(
                        Frame::new()
                            .fill(p.card)
                            .stroke(Stroke::new(1.0, p.border))
                            .corner_radius(13.0)
                            .inner_margin(Margin::same(6)),
                    )
                    .width(270.0)
                    .show(|ui| {
                        ui.label(
                            RichText::new(tr(lang, "选择翻译引擎", "Choose engine"))
                                .size(11.5)
                                .color(p.muted),
                        );
                        for row in &configured {
                            let selected = row.id == self.engine_id;
                            let (rect, resp) = ui.allocate_exact_size(
                                egui::vec2(ui.available_width(), 38.0),
                                Sense::click(),
                            );
                            if selected {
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
                            ui.painter().text(
                                egui::pos2(rect.left() + 10.0, rect.center().y - 6.5),
                                Align2::LEFT_CENTER,
                                &row.name,
                                FontId::proportional(12.6),
                                if selected { p.accent } else { p.text },
                            );
                            let sub = if row.id == "mymemory" {
                                tr(lang, "免注册即可使用，5 千字符/天；翻译质量一般", "No signup · 5K chars/day; quality may be limited")
                            } else {
                                &row.summary
                            };
                            ui.painter().text(
                                egui::pos2(rect.left() + 10.0, rect.center().y + 7.5),
                                Align2::LEFT_CENTER,
                                sub,
                                FontId::proportional(10.8),
                                p.muted,
                            );
                            if selected {
                                let check_rect = Rect::from_center_size(
                                    egui::pos2(rect.right() - 15.0, rect.center().y),
                                    egui::vec2(14.0, 14.0),
                                );
                                paint_icon(
                                    ui.painter(),
                                    check_rect,
                                    Icon::Check,
                                    p.accent,
                                    1.6,
                                );
                            }
                            if resp.clicked() {
                                pick_engine = Some(row.id.clone());
                                Popup::close_all(ui.ctx());
                            }
                            if resp.hovered() {
                                ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                            }
                        }
                        ui.separator();
                        let (link_rect, link_resp) = ui.allocate_exact_size(
                            egui::vec2(ui.available_width(), 30.0),
                            Sense::click(),
                        );
                        if link_resp.hovered() {
                            ui.painter().rect_filled(
                                link_rect,
                                CornerRadius::same(8),
                                p.accent_soft,
                            );
                            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                        }
                        let plus_rect = Rect::from_center_size(
                            egui::pos2(link_rect.left() + 16.0, link_rect.center().y),
                            egui::vec2(13.0, 13.0),
                        );
                        paint_icon(ui.painter(), plus_rect, Icon::Plus, p.accent, 1.5);
                        ui.painter().text(
                            egui::pos2(link_rect.left() + 27.0, link_rect.center().y),
                            Align2::LEFT_CENTER,
                            tr(lang, "管理引擎…", "Manage engines…"),
                            FontId::proportional(12.2),
                            p.accent,
                        );
                        if link_resp.clicked() {
                            manage_engines = true;
                            Popup::close_all(ui.ctx());
                        }
                    });
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if cfg!(windows) {
                    let hk = self.config.effective_hotkeys();
                    if let Some(summon) = hk.summon.filter(|s| !s.is_empty()) {
                        ui.label(
                            RichText::new(format!(
                                "{}  {}",
                                format_hotkey(&summon).replace('+', " ").replace("  ", " "),
                                tr(lang, "唤出 / 收起", "Show / hide")
                            ))
                            .size(11.0)
                            .color(p.muted),
                        );
                    } else {
                        ui.label(
                            RichText::new(tr(lang, "未设置快捷键", "No hotkey"))
                                .size(11.0)
                                .color(p.muted),
                        );
                    }
                }
            });
        });

        if let Some(selected) = new_compare {
            self.compare_engines = selected;
        }
        if let Some(id) = pick_engine {
            if id != self.engine_id {
                self.engine_id = id;
                if !self.source_text.trim().is_empty() {
                    self.start_translate();
                }
            }
        }
        if manage_engines {
            self.settings_open = true;
            self.settings_tab = SettingsTab::Engines;
            self.narrow_detail = self.narrow;
            self.history_open = false;
            self.editor = None;
        }
        if let Some(msg) = toast_msg {
            self.toast(msg);
        }
        ui.add_space(4.0);
    }

    fn render_input_card(&mut self, ui: &mut egui::Ui) {
        let p = self.palette;
        let lang = self.lang;
        let mut translate_clicked = false;
        let mut paste_clicked = false;
        let mut clear_clicked = false;
        let mut instruction_toggled = false;
        let source_id = egui::Id::unique("transgo_source_input");
        let enter_pressed = ui.input(|i| {
            i.key_pressed(egui::Key::Enter)
                && !i.modifiers.shift
                && !i.modifiers.ctrl
                && !i.modifiers.alt
                && !i.modifiers.mac_cmd
        });
        let source_focused = ui.ctx().memory(|m| m.has_focus(source_id));

        card(&p).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(tr(lang, "自动检测", "Auto detect"))
                        .color(p.text2)
                        .strong()
                        .size(12.0),
                );
                let (r, _) = ui.allocate_exact_size(egui::vec2(14.0, 14.0), Sense::hover());
                paint_icon(ui.painter(), r, Icon::ArrowRight, p.muted, 1.5);
                let mut target_options = vec![(
                    "auto".to_string(),
                    tr(lang, "自动（中英互译）", "Auto (ZH ↔ EN)").to_string(),
                )];
                for info in transgo_core::lang::LANGUAGES {
                    let label = match lang {
                        Lang::Zh => info.name_zh.to_string(),
                        Lang::En => info.name_en.to_string(),
                    };
                    target_options.push((info.code.to_string(), label));
                }
                if let Some(v) = select(
                    ui,
                    &p,
                    "target_lang",
                    &self.target_lang,
                    150.0,
                    &target_options,
                ) {
                    self.target_lang = v;
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if icon_button(
                        ui,
                        &p,
                        Icon::Close,
                        tr(lang, "清空输入", "Clear input"),
                        false,
                        false,
                        true,
                    )
                    .clicked()
                    {
                        clear_clicked = true;
                    }
                    if icon_button(
                        ui,
                        &p,
                        Icon::Clipboard,
                        tr(lang, "粘贴剪贴板", "Paste clipboard"),
                        false,
                        false,
                        true,
                    )
                    .clicked()
                    {
                        paste_clicked = true;
                    }
                });
            });
            let text_edit_frame = Frame::new()
                .fill(p.card)
                .inner_margin(Margin::symmetric(0, 4));
            let source_response = ui.add(
                TextEdit::multiline(&mut self.source_text)
                    .id(source_id)
                    .hint_text(tr(
                        lang,
                        "输入或粘贴要翻译的文本…",
                        "Enter or paste text to translate…",
                    ))
                    .desired_rows(3)
                    .desired_width(f32::INFINITY)
                    .frame(text_edit_frame),
            );
            request_pending_source_focus(&source_response, &mut self.pending_source_focus);
            if source_focused && enter_pressed {
                if self.source_text.ends_with('\n') {
                    self.source_text.pop();
                }
                translate_clicked = true;
            }

            ui.horizontal(|ui| {
                let active = self.instruction_open;
                if icon_text_button(
                    ui,
                    &p,
                    Icon::Sparkles,
                    tr(lang, "翻译指令", "Instruction"),
                    false,
                    active,
                )
                .clicked()
                {
                    instruction_toggled = true;
                }
                if !self.instruction.trim().is_empty() {
                    let (dot, _) = ui.allocate_exact_size(egui::vec2(7.0, 7.0), Sense::hover());
                    ui.painter().circle_filled(dot.center(), 3.0, p.accent);
                }
                ui.label(
                    RichText::new(format!(
                        "{} {}",
                        self.source_text.chars().count(),
                        tr(lang, "字", "chars")
                    ))
                    .size(11.0)
                    .color(p.faint),
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let label = if self.is_loading() {
                        tr(lang, "翻译中…", "Translating…")
                    } else {
                        tr(lang, "翻译", "Translate")
                    };
                    let btn =
                        egui::Button::new(RichText::new(label).color(Color32::WHITE).strong())
                            .fill(p.accent)
                            .stroke(Stroke::NONE)
                            .corner_radius(9.0)
                            .min_size(egui::vec2(0.0, 32.0));
                    if ui.add_enabled(!self.is_loading(), btn).clicked() {
                        translate_clicked = true;
                    }
                });
            });
            if self.instruction_open {
                ui.separator();
                ui.add(
                    TextEdit::singleline(&mut self.instruction)
                        .hint_text(tr(
                            lang,
                            "例如：采用意译，保留专业术语，语气口语化…",
                            "e.g. translate freely, keep terminology, conversational tone…",
                        ))
                        .desired_width(f32::INFINITY),
                );
                let supports = self
                    .current_engine()
                    .map(|e| e.supports_instruction && e.configured)
                    .unwrap_or(false);
                hint(
                    ui,
                    &p,
                    if supports {
                        tr(
                            lang,
                            "当前引擎支持翻译指令",
                            "Current engine supports instructions",
                        )
                    } else {
                        tr(
                            lang,
                            "当前引擎不支持翻译指令，发送时会被自动忽略",
                            "Current engine does not support instructions; they will be ignored",
                        )
                    },
                );
            }
        });

        if instruction_toggled {
            self.instruction_open = !self.instruction_open;
        }
        if paste_clicked {
            if let Some(text) = clipboard_get() {
                self.source_text = text;
                self.toast(tr(lang, "已从剪贴板粘贴", "Pasted from clipboard"));
            } else {
                self.toast(tr(lang, "剪贴板为空", "Clipboard is empty"));
            }
        }
        if clear_clicked {
            self.source_text.clear();
            self.status = TranslateStatus::Idle;
            self.pending_single = None;
            self.compare_items.clear();
            self.copied_at = None;
        }
        if translate_clicked {
            if self.compare_mode {
                self.start_compare();
            } else {
                self.start_translate();
            }
        }
    }

    fn render_result_card(&mut self, ui: &mut egui::Ui) {
        let p = self.palette;
        let lang = self.lang;
        let mut copy_text: Option<String> = None;
        let mut retry_compare: Option<String> = None;
        let mut retry = false;
        let mut switch_engine_to: Option<String> = None;

        ui.add_space(10.0);
        let inner_target_h = result_card_inner_target_height(self.config.result_card_height());
        let card_rect = if self.compare_mode {
            let card_resp = card(&p).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(tr(lang, "译文对比", "Translation comparison"))
                            .strong()
                            .color(p.text2),
                    );
                    Frame::new()
                        .fill(p.accent_soft)
                        .corner_radius(6.0)
                        .inner_margin(Margin::symmetric(6, 2))
                        .show(ui, |ui| {
                            ui.label(
                                RichText::new(if lang == Lang::Zh {
                                    format!("{} 个引擎", self.compare_items.len())
                                } else {
                                    format!("{} engine(s)", self.compare_items.len())
                                })
                                .size(10.5)
                                .color(p.accent),
                            );
                        });
                });
                ui.add_space(8.0);
                let content_target_h = (inner_target_h - ui.min_rect().height()).max(100.0);
                if self.source_text.trim().is_empty() || self.compare_items.is_empty() {
                    self.render_empty_state(ui, &p, content_target_h);
                } else {
                    let scroll_max = (content_target_h - 8.0).max(96.0);
                    ScrollArea::vertical()
                        .auto_shrink([false, true])
                        .max_height(scroll_max)
                        .show(ui, |ui| {
                            for item in &self.compare_items {
                                let row = self
                                    .engines
                                    .iter()
                                    .find(|r| r.id == item.engine_id)
                                    .cloned();
                                let name = row
                                    .as_ref()
                                    .map(|r| r.name.clone())
                                    .unwrap_or_else(|| item.engine_id.clone());
                                let sub =
                                    row.as_ref().map(|r| r.summary.clone()).unwrap_or_default();
                                card2(&p).show(ui, |ui| {
                                    ui.set_width(ui.available_width());
                                    ui.horizontal(|ui| {
                                        ui.vertical(|ui| {
                                            ui.label(RichText::new(name).strong().color(p.text));
                                            if !sub.trim().is_empty() {
                                                ui.label(
                                                    RichText::new(sub).size(10.2).color(p.muted),
                                                );
                                            }
                                        });
                                        ui.with_layout(
                                            Layout::right_to_left(Align::Center),
                                            |ui| match &item.state {
                                                CompareState::Done(t) => {
                                                    let label = if self.is_copied_recent() {
                                                        tr(lang, "已复制", "Copied")
                                                    } else {
                                                        tr(lang, "复制", "Copy")
                                                    };
                                                    if icon_text_button(
                                                        ui,
                                                        &p,
                                                        Icon::Copy,
                                                        label,
                                                        false,
                                                        false,
                                                    )
                                                    .clicked()
                                                    {
                                                        copy_text = Some(t.text.clone());
                                                    }
                                                    ui.label(
                                                        RichText::new(format!(
                                                            "{:.2} s",
                                                            t.elapsed_ms / 1000.0
                                                        ))
                                                        .size(10.8)
                                                        .color(p.muted),
                                                    );
                                                }
                                                CompareState::Loading => {
                                                    ui.add(egui::Spinner::new().size(11.0));
                                                    ui.label(
                                                        RichText::new(tr(
                                                            lang,
                                                            "翻译中",
                                                            "Translating",
                                                        ))
                                                        .size(10.8)
                                                        .color(p.muted),
                                                    );
                                                }
                                                CompareState::Error(_) => {
                                                    ui.label(
                                                        RichText::new(tr(lang, "失败", "Failed"))
                                                            .size(10.8)
                                                            .color(p.red),
                                                    );
                                                }
                                            },
                                        );
                                    });
                                    ui.add_space(4.0);
                                    match &item.state {
                                        CompareState::Done(t) => {
                                            let scale = self.config.font_scale() as f32 / 100.0;
                                            ui.label(
                                                RichText::new(&t.text)
                                                    .size(14.5 * scale)
                                                    .color(p.text),
                                            );
                                        }
                                        CompareState::Loading => {
                                            self.skeleton_line(ui, &p, 0.72);
                                            ui.add_space(6.0);
                                            self.skeleton_line(ui, &p, 0.45);
                                        }
                                        CompareState::Error(err) => {
                                            ui.horizontal_wrapped(|ui| {
                                                let (r, _) = ui.allocate_exact_size(
                                                    egui::vec2(15.0, 15.0),
                                                    Sense::hover(),
                                                );
                                                paint_icon(
                                                    ui.painter(),
                                                    r,
                                                    Icon::Alert,
                                                    p.red,
                                                    1.5,
                                                );
                                                ui.label(RichText::new(err).color(p.red).small());
                                                if ui.link(tr(lang, "重试", "Retry")).clicked() {
                                                    retry_compare = Some(item.engine_id.clone());
                                                }
                                            });
                                        }
                                    }
                                });
                                ui.add_space(6.0);
                            }
                        });
                    ui.add_space(8.0);
                    let used_h = ui.min_rect().height();
                    if used_h < inner_target_h {
                        ui.add_space(inner_target_h - used_h);
                    }
                }
            });
            card_resp.response.rect
        } else {
            let card_resp = card(&p).show(ui, |ui| {
                ui.set_width(ui.available_width());
                let status = self.status_snapshot();
                match status {
                    TranslateStatus::Done(t) => {
                        self.render_done_result(ui, &t, &mut copy_text, inner_target_h);
                    }
                    TranslateStatus::Loading => {
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new(tr(lang, "译文", "Translation"))
                                    .strong()
                                    .color(p.text2),
                            );
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                ui.add(egui::Spinner::new().size(13.0));
                                ui.label(
                                    RichText::new(tr(lang, "正在翻译…", "Translating…"))
                                        .color(p.muted)
                                        .small(),
                                );
                            });
                        });
                        ui.add_space(12.0);
                        self.skeleton_line(ui, &p, 0.85);
                        ui.add_space(9.0);
                        self.skeleton_line(ui, &p, 0.68);
                        ui.add_space(9.0);
                        self.skeleton_line(ui, &p, 0.42);
                        ui.add_space(12.0);
                        let name = self.engine_name(&self.engine_id);
                        let sub = self
                            .current_engine()
                            .map(|r| r.summary.clone())
                            .unwrap_or_default();
                        ui.label(
                            RichText::new(format!("{name} · {sub}"))
                                .size(11.0)
                                .color(p.muted),
                        );
                    }
                    TranslateStatus::Error(err) => {
                        ui.vertical_centered(|ui| {
                            ui.add_space(18.0);
                            let (r, _) =
                                ui.allocate_exact_size(egui::vec2(44.0, 44.0), Sense::hover());
                            ui.painter().circle_filled(r.center(), 22.0, p.red_soft);
                            paint_icon(ui.painter(), r.shrink(11.0), Icon::Alert, p.red, 1.6);
                            ui.add_space(6.0);
                            ui.label(
                                RichText::new(tr(lang, "翻译失败", "Translation failed"))
                                    .strong()
                                    .color(p.text),
                            );
                            ui.label(RichText::new(&err).color(p.muted).small());
                            ui.add_space(8.0);
                            ui.horizontal(|ui| {
                                ui.add_space((ui.available_width() - 240.0).max(0.0) / 2.0);
                                if ghost_button(ui, &p, tr(lang, "重试", "Retry")).clicked() {
                                    retry = true;
                                }
                                ui.label(
                                    RichText::new(tr(lang, "切换引擎", "Switch engine"))
                                        .size(11.0)
                                        .color(p.muted),
                                );
                                let options: Vec<(String, String)> = self
                                    .engines
                                    .iter()
                                    .filter(|r| r.configured)
                                    .map(|r| (r.id.clone(), r.name.clone()))
                                    .collect();
                                if let Some(id) = select(
                                    ui,
                                    &p,
                                    "switch_engine",
                                    &self.engine_id,
                                    140.0,
                                    &options,
                                ) {
                                    switch_engine_to = Some(id);
                                }
                            });
                            ui.add_space(18.0);
                        });
                    }
                    TranslateStatus::Idle => {
                        self.render_empty_state(ui, &p, inner_target_h);
                    }
                }
                let used_h = ui.min_rect().height();
                if used_h < inner_target_h {
                    ui.add_space(inner_target_h - used_h);
                }
            });
            card_resp.response.rect
        };
        self.render_result_height_handle(ui, &p, lang, card_rect);

        if let Some(text) = copy_text {
            self.copy_text(&text);
        }
        if let Some(id) = retry_compare {
            self.retry_compare_engine(id);
        }
        if retry {
            if self.compare_mode {
                self.start_compare();
            } else {
                self.start_translate();
            }
        }
        if let Some(switch) = switch_engine_to {
            self.engine_id = switch;
            self.start_translate();
        }
    }

    fn render_result_height_handle(
        &mut self,
        ui: &mut egui::Ui,
        p: &Palette,
        lang: Lang,
        card_rect: Rect,
    ) {
        let handle_center = egui::pos2(card_rect.center().x, card_rect.bottom() - 8.0);
        let handle_rect = Rect::from_center_size(handle_center, egui::vec2(84.0, 16.0));
        let resp = ui.interact(
            handle_rect,
            egui::Id::unique("transgo_result_height_handle"),
            Sense::drag(),
        );
        let active = resp.hovered() || resp.dragged();
        if active {
            ui.ctx().set_cursor_icon(CursorIcon::ResizeVertical);
        }
        let color = if active { p.accent } else { p.faint };
        for dy in [-2.6_f32, 2.6_f32] {
            let line_rect = Rect::from_center_size(
                egui::pos2(handle_center.x, handle_center.y + dy),
                egui::vec2(28.0, 2.4),
            );
            ui.painter()
                .rect_filled(line_rect, CornerRadius::same(2), color);
        }
        if resp.dragged() {
            let delta = resp.drag_delta().y;
            if delta.abs() > 0.0 {
                let next = (self.config.result_card_height() as f32 + delta)
                    .round()
                    .clamp(
                        transgo_core::config::RESULT_CARD_HEIGHT_MIN as f32,
                        transgo_core::config::RESULT_CARD_HEIGHT_MAX as f32,
                    ) as u32;
                if next != self.config.result_card_height() {
                    self.config.ui.result_card_height = Some(next);
                    self.result_card_height_dirty = true;
                }
            }
        }
        if !resp.dragged() {
            show_hover_tooltip(
                ui.ctx(),
                &resp,
                tr(lang, "拖动调整译文卡片高度", "Drag to resize result card"),
            );
        }
    }

    fn status_snapshot(&self) -> TranslateStatus {
        match &self.status {
            TranslateStatus::Idle => TranslateStatus::Idle,
            TranslateStatus::Loading => TranslateStatus::Loading,
            TranslateStatus::Done(t) => TranslateStatus::Done(t.clone()),
            TranslateStatus::Error(e) => TranslateStatus::Error(e.clone()),
        }
    }

    fn skeleton_line(&self, ui: &mut egui::Ui, p: &Palette, width_ratio: f32) {
        let width = ui.available_width() * width_ratio;
        let (rect, _) = ui.allocate_exact_size(egui::vec2(width, 12.0), Sense::hover());
        ui.painter()
            .rect_filled(rect, CornerRadius::same(6), p.card2);
    }

    fn render_empty_state(&mut self, ui: &mut egui::Ui, p: &Palette, min_inner_height: f32) {
        let lang = self.lang;
        let extra = (min_inner_height - RESULT_EMPTY_NATURAL_INNER_HEIGHT).max(0.0);
        let pad = 30.0 + extra / 2.0;
        ui.vertical_centered(|ui| {
            ui.add_space(pad);
            let (r, _) = ui.allocate_exact_size(egui::vec2(54.0, 54.0), Sense::hover());
            ui.painter()
                .rect_filled(r, CornerRadius::same(17), p.accent_soft);
            paint_icon(
                ui.painter(),
                Rect::from_center_size(r.center(), egui::vec2(25.0, 25.0)),
                Icon::Translate,
                p.accent,
                1.6,
            );
            ui.add_space(6.0);
            ui.label(
                RichText::new(tr(lang, "译文会显示在这里", "Translation appears here"))
                    .strong()
                    .color(p.text),
            );
            ui.label(
                RichText::new(tr(
                    lang,
                    "输入或粘贴文本，按 Enter 开始翻译",
                    "Enter or paste text, then press Enter to translate",
                ))
                .size(12.0)
                .color(p.muted),
            );
            ui.add_space(12.0);
            paint_key_hints(ui, p, lang);
            ui.add_space(pad);
        });
    }

    fn render_done_result(
        &mut self,
        ui: &mut egui::Ui,
        t: &Translation,
        copy_text: &mut Option<String>,
        inner_target_h: f32,
    ) {
        let p = self.palette;
        let lang = self.lang;
        let has_instruction = !self.last_instruction.trim().is_empty();
        let supports_instruction = self
            .engines
            .iter()
            .find(|e| e.id == t.engine)
            .map(|e| e.supports_instruction)
            .unwrap_or(false);
        ui.horizontal(|ui| {
            ui.label(
                RichText::new(tr(lang, "译文", "Translation"))
                    .strong()
                    .color(p.text2),
            );
            if has_instruction && supports_instruction {
                Frame::new()
                    .fill(p.accent_soft)
                    .corner_radius(6.0)
                    .inner_margin(Margin::symmetric(6, 2))
                    .show(ui, |ui| {
                        ui.label(
                            RichText::new(tr(lang, "已应用指令", "Instruction applied"))
                                .size(10.0)
                                .color(p.accent),
                        );
                    });
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let label = if self.is_copied_recent() {
                    tr(lang, "已复制", "Copied")
                } else {
                    tr(lang, "复制", "Copy")
                };
                if icon_text_button(ui, &p, Icon::Copy, label, false, false).clicked() {
                    *copy_text = Some(t.text.clone());
                }
            });
        });
        ui.add_space(4.0);
        let scale = self.config.font_scale() as f32 / 100.0;
        let target_before_meta = (inner_target_h - RESULT_CARD_META_RESERVE).max(96.0);
        let used_before_scroll = ui.min_rect().height();
        let scroll_max =
            (target_before_meta - used_before_scroll - 8.0).max(RESULT_CARD_SCROLL_MIN_HEIGHT);
        ScrollArea::vertical()
            .auto_shrink([false, true])
            .max_height(scroll_max)
            .show(ui, |ui| {
                ui.add(
                    egui::Label::new(RichText::new(&t.text).size(17.0 * scale).color(p.text))
                        .wrap(),
                );
            });
        ui.add_space(8.0);
        // 卡片高度由“译文卡片高度”设置统一控制：短译文保留底部留白，长译文在卡片内滚动。
        let used_h = ui.min_rect().height();
        if used_h < target_before_meta {
            ui.add_space(target_before_meta - used_h);
        }
        ui.separator();
        ui.horizontal_wrapped(|ui| {
            let from = t
                .from
                .as_deref()
                .map(|c| lang_display_name(lang, c))
                .unwrap_or_else(|| tr(lang, "自动", "Auto").to_string());
            let to = lang_display_name(lang, &t.to);
            ui.label(
                RichText::new(format!(
                    "{} · {from} → {to} · {:.2} s",
                    self.engine_name(&t.engine),
                    t.elapsed_ms / 1000.0
                ))
                .size(11.0)
                .color(p.muted),
            );
            if has_instruction && !supports_instruction {
                ui.label(
                    RichText::new(tr(
                        lang,
                        "指令未生效（该引擎不支持）",
                        "Instruction ignored (unsupported by engine)",
                    ))
                    .size(10.5)
                    .color(p.amber),
                );
            }
        });
    }

    fn render_history_overlay(&mut self, ctx: &egui::Context) {
        if !self.history_open || self.settings_open {
            return;
        }
        let p = self.palette;
        let lang = self.lang;
        let screen = ctx.content_rect();
        let mut close = false;
        egui::Area::new(egui::Id::unique("history_scrim"))
            .order(Order::Foreground)
            .fixed_pos(screen.min)
            .show(ctx, |ui| {
                let (rect, resp) = ui.allocate_exact_size(screen.size(), Sense::click());
                ui.painter()
                    .rect_filled(rect, CornerRadius::ZERO, Color32::from_black_alpha(70));
                if resp.clicked() {
                    close = true;
                }
            });
        let drawer_width = 370.0_f32.min(screen.width() * 0.92);
        let mut open_entry: Option<usize> = None;
        let mut clear_history = false;
        let mut search_changed = false;
        let mut go_settings = false;
        let entries = self.history_entries.clone();
        let total = self.history_total;
        egui::Area::new(egui::Id::unique("history_drawer"))
            .order(Order::Foreground)
            .anchor(Align2::RIGHT_TOP, [0.0, 0.0])
            .show(ctx, |ui| {
                Frame::new()
                    .fill(p.bg)
                    .stroke(Stroke::new(1.0, p.border))
                    .inner_margin(Margin::same(14))
                    .show(ui, |ui| {
                        ui.set_width(drawer_width);
                        ui.set_min_height((screen.height() - 28.0).max(200.0));
                        ui.horizontal(|ui| {
                            ui.vertical(|ui| {
                                ui.label(
                                    RichText::new(tr(lang, "历史记录", "History"))
                                        .size(16.0)
                                        .strong()
                                        .color(p.text),
                                );
                                ui.label(
                                    RichText::new(if lang == Lang::Zh {
                                        format!("本地 SQLite · 共 {total} 条")
                                    } else {
                                        format!("Local SQLite · {total} entries")
                                    })
                                    .size(11.0)
                                    .color(p.muted),
                                );
                            });
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if icon_button(
                                    ui,
                                    &p,
                                    Icon::Close,
                                    tr(lang, "关闭", "Close"),
                                    false,
                                    false,
                                    false,
                                )
                                .clicked()
                                {
                                    close = true;
                                }
                            });
                        });
                        ui.add_space(6.0);
                        let row_w = ui.available_width();
                        let search_w = (row_w - 31.0 - 8.0).max(120.0);
                        ui.horizontal(|ui| {
                            Frame::new()
                                .fill(p.card)
                                .stroke(Stroke::new(1.0, p.border))
                                .corner_radius(10.0)
                                .inner_margin(Margin::symmetric(8, 0))
                                .show(ui, |ui| {
                                    let inner_w = (search_w - 16.0).max(80.0);
                                    ui.allocate_ui_with_layout(
                                        egui::vec2(inner_w, 34.0),
                                        Layout::left_to_right(Align::Center),
                                        |ui| {
                                            ui.set_width(inner_w);
                                            let (r, _) = ui.allocate_exact_size(
                                                egui::vec2(14.0, 14.0),
                                                Sense::hover(),
                                            );
                                            paint_icon(ui.painter(), r, Icon::Search, p.muted, 1.5);
                                            ui.add_space(5.0);
                                            let resp = ui.add(
                                                TextEdit::singleline(&mut self.history_search)
                                                    .hint_text(tr(
                                                        lang,
                                                        "搜索原文或译文…",
                                                        "Search source or translation…",
                                                    ))
                                                    .desired_width(ui.available_width())
                                                    .min_size(egui::vec2(0.0, 34.0))
                                                    .align(Align2::LEFT_CENTER)
                                                    .frame(Frame::new().fill(p.card)),
                                            );
                                            if resp.changed() {
                                                search_changed = true;
                                            }
                                        },
                                    );
                                });
                            if icon_button(
                                ui,
                                &p,
                                Icon::Trash,
                                tr(lang, "清空历史记录", "Clear history"),
                                false,
                                true,
                                false,
                            )
                            .clicked()
                            {
                                clear_history = true;
                            }
                        });
                        ui.separator();
                        ScrollArea::vertical()
                            .auto_shrink([false, false])
                            .max_height((screen.height() - 210.0).max(160.0))
                            .show(ui, |ui| {
                                if entries.is_empty() {
                                    ui.add_space(48.0);
                                    ui.vertical_centered(|ui| {
                                        let (r, _) = ui.allocate_exact_size(
                                            egui::vec2(40.0, 40.0),
                                            Sense::hover(),
                                        );
                                        paint_icon(
                                            ui.painter(),
                                            r.shrink(8.0),
                                            Icon::Clock,
                                            p.faint,
                                            1.5,
                                        );
                                        ui.add_space(4.0);
                                        ui.label(
                                            RichText::new(if total == 0 {
                                                tr(lang, "暂无历史记录", "No history yet")
                                            } else {
                                                tr(lang, "没有匹配的记录", "No matching entries")
                                            })
                                            .color(p.muted),
                                        );
                                    });
                                } else {
                                    let mut last_group = String::new();
                                    for (idx, entry) in entries.iter().enumerate() {
                                        let (group, time) =
                                            history_group_and_time(entry.created_at, lang);
                                        if group != last_group {
                                            ui.add_space(6.0);
                                            ui.label(
                                                RichText::new(&group)
                                                    .size(10.5)
                                                    .color(p.faint)
                                                    .strong(),
                                            );
                                            last_group = group;
                                        }
                                        let (rect, resp) = ui.allocate_exact_size(
                                            egui::vec2(ui.available_width(), 78.0),
                                            Sense::click(),
                                        );
                                        let hovered = resp.hovered();
                                        ui.painter().rect_filled(
                                            rect,
                                            CornerRadius::same(10),
                                            if hovered { p.card2 } else { p.card },
                                        );
                                        ui.painter().rect_stroke(
                                            rect,
                                            CornerRadius::same(10),
                                            Stroke::new(1.0, p.border),
                                            StrokeKind::Inside,
                                        );
                                        ui.painter().text(
                                            egui::pos2(rect.left() + 11.0, rect.top() + 8.0),
                                            Align2::LEFT_TOP,
                                            first_line(&entry.source_text, 44),
                                            FontId::proportional(12.5),
                                            p.text,
                                        );
                                        ui.painter().text(
                                            egui::pos2(rect.left() + 11.0, rect.top() + 27.0),
                                            Align2::LEFT_TOP,
                                            first_line(&entry.translated_text, 46),
                                            FontId::proportional(11.8),
                                            p.muted,
                                        );
                                        ui.painter().text(
                                            egui::pos2(rect.left() + 11.0, rect.bottom() - 20.0),
                                            Align2::LEFT_TOP,
                                            format!(
                                                "{} · {time}",
                                                self.engine_name(&entry.engine_id)
                                            ),
                                            FontId::proportional(10.4),
                                            p.faint,
                                        );
                                        let chev = Rect::from_center_size(
                                            egui::pos2(rect.right() - 14.0, rect.center().y),
                                            egui::vec2(13.0, 13.0),
                                        );
                                        paint_icon(
                                            ui.painter(),
                                            chev,
                                            Icon::ChevronRight,
                                            p.faint,
                                            1.5,
                                        );
                                        if hovered {
                                            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                                        }
                                        if resp.clicked() {
                                            open_entry = Some(idx);
                                        }
                                        ui.add_space(5.0);
                                    }
                                }
                            });
                        ui.separator();
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new(tr(
                                    lang,
                                    "本地保存 · 默认开启",
                                    "Stored locally · enabled by default",
                                ))
                                .size(11.0)
                                .color(p.muted),
                            );
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if ui
                                    .add(
                                        egui::Button::new(
                                            RichText::new(tr(lang, "历史设置", "History settings"))
                                                .color(p.accent)
                                                .size(11.5),
                                        )
                                        .fill(Color32::TRANSPARENT)
                                        .stroke(Stroke::NONE),
                                    )
                                    .clicked()
                                {
                                    go_settings = true;
                                }
                            });
                        });
                    });
            });
        if search_changed {
            self.refresh_history();
        }
        if clear_history {
            self.ensure_history_store();
            if let Some(store) = &self.history_store {
                let _ = store.clear();
            }
            self.refresh_history();
            self.toast(tr(lang, "已清空历史记录", "History cleared"));
        }
        if go_settings {
            self.history_open = false;
            self.settings_open = true;
            self.settings_tab = SettingsTab::History;
            self.narrow_detail = self.narrow;
            self.editor = None;
            self.refresh_history();
        }
        if let Some(idx) = open_entry {
            if let Some(entry) = entries.get(idx).cloned() {
                self.source_text = entry.source_text;
                self.compare_mode = false;
                self.settings_open = false;
                self.history_open = false;
                if self
                    .engines
                    .iter()
                    .any(|r| r.id == entry.engine_id && r.configured)
                {
                    self.engine_id = entry.engine_id.clone();
                }
                self.last_instruction = entry.instruction.clone().unwrap_or_default();
                self.status = TranslateStatus::Done(Translation {
                    text: entry.translated_text,
                    engine: entry.engine_id,
                    from: entry.from_lang,
                    to: entry.to_lang.unwrap_or_else(|| "zh".to_string()),
                    elapsed_ms: entry.elapsed_ms.unwrap_or(0.0),
                    alternatives: Vec::new(),
                });
                self.pending_single = None;
                self.copied_at = None;
            }
        }
        if close {
            self.history_open = false;
        }
    }

    fn render_toast(&mut self, ctx: &egui::Context) {
        if let Some((msg, _)) = &self.toast {
            let msg = msg.clone();
            let p = self.palette;
            egui::Area::new(egui::Id::unique("toast"))
                .order(Order::Foreground)
                .anchor(Align2::CENTER_BOTTOM, [0.0, -18.0])
                .interactable(false)
                .show(ctx, |ui| {
                    Frame::new()
                        .fill(if p.dark {
                            Color32::from_rgb(0x2a, 0x37, 0x4f)
                        } else {
                            Color32::from_rgb(0x1b, 0x24, 0x36)
                        })
                        .corner_radius(10.0)
                        .inner_margin(Margin::symmetric(13, 8))
                        .show(ui, |ui| {
                            ui.label(RichText::new(msg).color(Color32::WHITE).size(12.0));
                        });
                });
            ctx.request_repaint_after(Duration::from_millis(120));
        }
    }
}

/// 工具栏的引擎 / 对比选择按钮：两行文字 + 细线图标 + 下拉箭头。
fn paint_key_hints(ui: &mut egui::Ui, p: &Palette, lang: Lang) {
    let kbd_font = FontId::proportional(10.5);
    let label_font = FontId::proportional(10.8);
    let items: [(&str, &str); 3] = [
        ("Enter", tr(lang, "翻译", "translate")),
        ("Shift+Enter", tr(lang, "换行", "newline")),
        ("Esc", tr(lang, "关闭", "close")),
    ];
    let (rect, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 20.0), Sense::hover());
    let galley_w = |text: &str, font: FontId| -> f32 {
        ui.painter()
            .layout_no_wrap(text.to_string(), font, p.text2)
            .size()
            .x
    };
    let mut widths: Vec<f32> = Vec::new();
    for (key, label) in items {
        let w = if key == "Shift+Enter" {
            let shift_w = 5.0 + galley_w("Shift", kbd_font.clone()) + 10.0;
            let plus_w = galley_w("+", label_font.clone());
            let enter_w = 5.0 + galley_w("Enter", kbd_font.clone()) + 10.0;
            shift_w + 4.0 + plus_w + 4.0 + enter_w + 4.0 + galley_w(label, label_font.clone())
        } else {
            5.0 + galley_w(key, kbd_font.clone()) + 10.0 + 4.0 + galley_w(label, label_font.clone())
        };
        widths.push(w);
    }
    let gap = 13.0;
    let total = widths.iter().sum::<f32>() + gap * (items.len() as f32 - 1.0);
    let mut x = rect.left() + ((rect.width() - total).max(0.0) / 2.0);
    let y = rect.center().y;
    let paint_kbd = |ui: &egui::Ui, x: &mut f32, text: &str| {
        let w = 5.0 + galley_w(text, kbd_font.clone()) + 10.0;
        let r = egui::Rect::from_min_size(egui::pos2(*x, y - 10.0), egui::vec2(w, 20.0));
        ui.painter().rect_filled(r, CornerRadius::same(5), p.card2);
        ui.painter().rect_stroke(
            r,
            CornerRadius::same(5),
            Stroke::new(1.0, p.border),
            StrokeKind::Inside,
        );
        ui.painter().text(
            r.center(),
            Align2::CENTER_CENTER,
            text,
            kbd_font.clone(),
            p.text2,
        );
        *x += w;
    };
    for (idx, (key, label)) in items.iter().enumerate() {
        if idx > 0 {
            x += gap;
        }
        if *key == "Shift+Enter" {
            paint_kbd(ui, &mut x, "Shift");
            x += 4.0;
            ui.painter().text(
                egui::pos2(x, y),
                Align2::LEFT_CENTER,
                "+",
                label_font.clone(),
                p.faint,
            );
            x += galley_w("+", label_font.clone()) + 4.0;
            paint_kbd(ui, &mut x, "Enter");
            x += 4.0;
            ui.painter().text(
                egui::pos2(x, y),
                Align2::LEFT_CENTER,
                *label,
                label_font.clone(),
                p.faint,
            );
            x += galley_w(label, label_font.clone());
        } else {
            paint_kbd(ui, &mut x, key);
            x += 4.0;
            ui.painter().text(
                egui::pos2(x, y),
                Align2::LEFT_CENTER,
                *label,
                label_font.clone(),
                p.faint,
            );
            x += galley_w(label, label_font.clone());
        }
    }
}

fn picker_button(
    ui: &mut egui::Ui,
    p: &Palette,
    icon: Icon,
    title: &str,
    subtitle: &str,
    min_width: f32,
) -> egui::Response {
    let title_galley =
        ui.painter()
            .layout_no_wrap(title.to_string(), FontId::proportional(12.8), p.text);
    let sub_galley = if subtitle.is_empty() {
        None
    } else {
        Some(
            ui.painter()
                .layout_no_wrap(subtitle.to_string(), FontId::proportional(10.5), p.muted),
        )
    };
    let text_w = title_galley
        .size()
        .x
        .max(sub_galley.as_ref().map(|g| g.size().x).unwrap_or(0.0));
    let width = min_width.max(text_w + 70.0).min(320.0);
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(width, 38.0), Sense::click());
    let open = Popup::is_id_open(ui.ctx(), Popup::default_response_id(&resp));
    let hovered = resp.hovered() || open;
    ui.painter().rect_filled(
        rect,
        CornerRadius::same(11),
        if hovered { p.card } else { p.card2 },
    );
    ui.painter().rect_stroke(
        rect,
        CornerRadius::same(11),
        Stroke::new(1.0, if open { p.accent } else { p.border }),
        StrokeKind::Inside,
    );
    let glyph_rect = Rect::from_min_size(
        egui::pos2(rect.left() + 8.0, rect.center().y - 12.0),
        egui::vec2(24.0, 24.0),
    );
    ui.painter()
        .rect_filled(glyph_rect, CornerRadius::same(7), p.accent_soft);
    paint_icon(ui.painter(), glyph_rect.shrink(4.5), icon, p.accent, 1.55);
    let text_x = rect.left() + 40.0;
    if let Some(sub) = sub_galley {
        ui.painter().galley(
            egui::pos2(text_x, rect.center().y - 6.8 - title_galley.size().y / 2.0),
            title_galley,
            p.text,
        );
        ui.painter().galley(
            egui::pos2(text_x, rect.center().y + 8.0 - sub.size().y / 2.0),
            sub,
            p.muted,
        );
    } else {
        ui.painter().galley(
            egui::pos2(text_x, rect.center().y - title_galley.size().y / 2.0),
            title_galley,
            p.text,
        );
    }
    let chev = Rect::from_center_size(
        egui::pos2(rect.right() - 15.522, rect.center().y),
        egui::vec2(13.0, 13.0),
    );
    paint_icon(ui.painter(), chev, Icon::ChevronDown, p.faint, 1.5);
    if hovered {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    resp
}

fn first_line(text: &str, max_chars: usize) -> String {
    let line = text.lines().next().unwrap_or("");
    let mut out: String = line.chars().take(max_chars).collect();
    if line.chars().count() > max_chars {
        out.push('…');
    }
    out
}

/// 将挂起的“聚焦原文输入框”请求应用到当前帧的输入框控件。
fn request_pending_source_focus(response: &egui::Response, pending: &mut bool) {
    if *pending {
        response.request_focus();
        *pending = false;
    }
}

// 保留类型引用，避免公共模块调整时的编译告警
#[allow(dead_code)]
fn _types(_: &Config, _: &CompareItem) {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pending_source_focus_focuses_text_edit_once() {
        let ctx = egui::Context::default();
        let source_id = egui::Id::unique("transgo_test_source_input");
        let mut text = String::new();
        let mut pending = true;
        let mut output = ctx.run_ui(Default::default(), |ui| {
            let response = ui.add(TextEdit::multiline(&mut text).id(source_id));
            request_pending_source_focus(&response, &mut pending);
        });
        output.textures_delta.clear();
        assert!(!pending);
        assert!(ctx.memory(|m| m.has_focus(source_id)));

        // 后续帧不应重复抢占焦点（例如用户已切换到其他控件后）。
        let mut output = ctx.run_ui(Default::default(), |ui| {
            let other = ui.allocate_response(egui::vec2(10.0, 10.0), Sense::click());
            other.request_focus();
            let response = ui.add(TextEdit::multiline(&mut text).id(source_id));
            request_pending_source_focus(&response, &mut pending);
        });
        output.textures_delta.clear();
        assert!(!ctx.memory(|m| m.has_focus(source_id)));
    }
}

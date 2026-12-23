//! transgo GUI 主应用：状态、后台任务、平台消息与生命周期。

use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use chrono::{Datelike, Local, TimeZone};
use eframe::egui::{self, FontData, FontDefinitions, FontFamily};
use indexmap::IndexMap;
use transgo_core::config::{self, BuildVariant, Config, EffectiveFont, FontSource};
use transgo_core::engine::EngineRegistry;
use transgo_core::history::{HistoryEntry, HistoryStore, NewHistoryEntry};
use transgo_core::lang as core_lang;
use transgo_core::template::{resolve_template, ParamSpec};
use transgo_core::translate::Translator;
use transgo_core::transport::UreqTransport;
use transgo_core::types::{Request, Translation};
use transgo_core::update::{
    check_for_update, current_platform_key, PackageType, UpdateAvailable, UpdateOutcome,
};

use crate::i18n::{tr, Lang};
use crate::platform::{AppMessage, PlatformHandle};
use crate::theme::{apply_style, is_dark_for, palette, Palette};

pub const MANIFEST_URL_STANDARD: &str =
    "https://github.com/gozhuimeng/transgo/releases/latest/download/update-manifest.json";
pub const MANIFEST_URL_EMBEDDED: &str =
    "https://github.com/gozhuimeng/transgo/releases/latest/download/update-manifest-embedded-font.json";

pub fn manifest_url() -> &'static str {
    if cfg!(feature = "embedded-font") {
        MANIFEST_URL_EMBEDDED
    } else {
        MANIFEST_URL_STANDARD
    }
}

#[derive(Debug, Clone)]
pub struct EngineRow {
    pub id: String,
    pub name: String,
    pub template_id: String,
    /// 模型 / Base URL 等次级说明；模板行使用模板说明。
    pub summary: String,
    pub quota: String,
    pub configured: bool,
    pub missing: Vec<String>,
    pub template_only: bool,
    pub supports_instruction: bool,
    pub is_custom_template: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingsTab {
    General,
    Hotkeys,
    Engines,
    Appearance,
    History,
    About,
}

impl SettingsTab {
    pub const ALL: [SettingsTab; 6] = [
        SettingsTab::General,
        SettingsTab::Hotkeys,
        SettingsTab::Engines,
        SettingsTab::Appearance,
        SettingsTab::History,
        SettingsTab::About,
    ];
    pub fn title(self, lang: Lang) -> &'static str {
        match self {
            SettingsTab::General => tr(lang, "通用", "General"),
            SettingsTab::Hotkeys => tr(lang, "快捷键", "Hotkeys"),
            SettingsTab::Engines => tr(lang, "引擎", "Engines"),
            SettingsTab::Appearance => tr(lang, "外观与字体", "Appearance & Fonts"),
            SettingsTab::History => tr(lang, "历史记录", "History"),
            SettingsTab::About => tr(lang, "关于", "About"),
        }
    }
    pub fn desc(self, lang: Lang) -> &'static str {
        match self {
            SettingsTab::General => tr(lang, "翻译偏好、界面与窗口", "Translation, UI and window"),
            SettingsTab::Hotkeys => tr(
                lang,
                "全局快捷键与唤出行为",
                "Global hotkeys and summon behavior",
            ),
            SettingsTab::Engines => tr(
                lang,
                "内置与自定义 Provider 模板",
                "Built-in and custom providers",
            ),
            SettingsTab::Appearance => tr(
                lang,
                "主题、中文字体与字号",
                "Theme, Chinese font and scale",
            ),
            SettingsTab::History => tr(
                lang,
                "本地保存、保留期限与清理",
                "Local storage and cleanup",
            ),
            SettingsTab::About => tr(
                lang,
                "版本、构建变体与数据位置",
                "Version, build and data locations",
            ),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HotkeyField {
    Summon,
    Paste,
}

#[derive(Debug, Clone)]
pub enum CompareState {
    Loading,
    Done(Translation),
    Error(String),
}

#[derive(Debug, Clone)]
pub struct CompareItem {
    pub engine_id: String,
    pub state: CompareState,
}

#[derive(Debug, Clone)]
pub enum UpdateUiState {
    Idle,
    Checking,
    UpToDate { current: String },
    Available(UpdateAvailable),
    Error(String),
}

#[derive(Debug, Clone)]
pub struct EngineEditor {
    pub editing_id: Option<String>,
    pub is_custom: bool,
    pub builtin_choice: String,
    pub engine_id: String,
    pub engine_name: String,
    pub template_toml: String,
    pub template_error: Option<String>,
    pub template_id: Option<String>,
    pub param_specs: Vec<(String, ParamSpec)>,
    pub param_values: IndexMap<String, String>,
    pub existing_values: IndexMap<String, toml::Value>,
    pub secret_visible: HashSet<String>,
    pub testing: bool,
    pub test_result: Option<std::result::Result<String, String>>,
    pub confirm_delete: bool,
}

#[derive(Debug)]
pub enum TranslateStatus {
    Idle,
    Loading,
    Done(Translation),
    Error(String),
}

pub struct PendingSingle {
    pub seq: u64,
    pub source: String,
    pub instruction: Option<String>,
}

pub enum TaskEvent {
    Single {
        seq: u64,
        result: std::result::Result<Translation, String>,
    },
    Compare {
        seq: u64,
        engine_id: String,
        result: std::result::Result<Translation, String>,
    },
    EngineTest {
        engine_id: String,
        result: std::result::Result<Translation, String>,
    },
    EditorTest {
        result: std::result::Result<Translation, String>,
    },
    Update {
        result: std::result::Result<UpdateOutcome, String>,
    },
}

pub struct TransgoApp {
    pub config: Config,
    pub config_error: Option<String>,
    pub lang: Lang,
    pub palette: Palette,
    pub platform: PlatformHandle,
    pub tx: Sender<TaskEvent>,
    pub rx: Receiver<TaskEvent>,
    pub engines: Vec<EngineRow>,
    pub engine_error: Option<String>,
    pub engine_id: String,
    pub compare_mode: bool,
    pub compare_engines: Vec<String>,
    pub compare_items: Vec<CompareItem>,
    pub target_lang: String,
    pub source_text: String,
    pub instruction: String,
    pub instruction_open: bool,
    pub status: TranslateStatus,
    pub seq: u64,
    pub pending_single: Option<PendingSingle>,
    pub history_store: Option<HistoryStore>,
    pub history_open: bool,
    pub history_search: String,
    pub history_entries: Vec<HistoryEntry>,
    pub history_total: u32,
    pub last_instruction: String,
    pub compare_instruction: String,
    pub copied_at: Option<Instant>,
    pub settings_open: bool,
    pub settings_tab: SettingsTab,
    pub narrow_detail: bool,
    pub editor: Option<EngineEditor>,
    pub recording_hotkey: Option<HotkeyField>,
    pub font_path_open: bool,
    pub font_status: String,
    pub font_notice: Option<String>,
    pub applied_font_key: String,
    pub update_state: UpdateUiState,
    pub testing_engine: Option<String>,
    pub toast: Option<(String, Instant)>,
    pub narrow: bool,
    pub last_inner_size: Option<(f32, f32)>,
    pub applied_zoom: f64,
    pub pending_window_size_save: Option<(u32, u32, Instant)>,
    pub result_card_height_dirty: bool,
    pub pending_source_focus: bool,
    pub suppress_resize_until: Option<Instant>,
    pub window_visible: bool,
    pub window_focused: bool,
    pub size_clamped: bool,
    pub should_exit: bool,
}

// ------------------------------------------------------------------ 工具函数

pub fn clipboard_get() -> Option<String> {
    arboard::Clipboard::new()
        .ok()
        .and_then(|mut c| c.get_text().ok())
        .filter(|t| !t.trim().is_empty())
}

pub fn clipboard_set(text: &str) -> bool {
    arboard::Clipboard::new()
        .and_then(|mut c| c.set_text(text.to_string()))
        .is_ok()
}

pub fn open_url(url: &str) {
    let _ = if cfg!(windows) {
        std::process::Command::new("cmd")
            .args(["/C", "start", "", url])
            .spawn()
    } else {
        std::process::Command::new("xdg-open").arg(url).spawn()
    };
}

pub fn build_variant_label(lang: Lang) -> &'static str {
    if cfg!(feature = "embedded-font") {
        tr(lang, "内嵌字体版", "Embedded Font")
    } else {
        tr(lang, "标准版", "Standard")
    }
}

pub fn build_variant() -> BuildVariant {
    if cfg!(feature = "embedded-font") {
        BuildVariant::Embedded
    } else {
        BuildVariant::Standard
    }
}

/// 安装版（位于 Program Files / Programs\transgo）默认开启开机自启；便携版默认关闭，
/// 仅在用户显式打开开关后才写入 HKCU Run。
pub fn default_launch_at_startup() -> bool {
    cfg!(windows) && matches!(detect_package_type(), PackageType::Installer)
}

pub fn detect_package_type() -> PackageType {
    if cfg!(windows) {
        let exe = std::env::current_exe()
            .ok()
            .map(|p| p.to_string_lossy().to_lowercase())
            .unwrap_or_default();
        if exe.contains("program files")
            || exe.contains("programs\\transgo")
            || exe.contains("programs/transgo")
        {
            PackageType::Installer
        } else {
            PackageType::Portable
        }
    } else {
        PackageType::LinuxBinary
    }
}

fn expand_tilde(path: &str) -> PathBuf {
    let trimmed = path.trim();
    if let Some(rest) = trimmed.strip_prefix("~/") {
        if let Some(home) = dirs::home_dir() {
            return home.join(rest);
        }
    }
    PathBuf::from(trimmed)
}

pub fn load_cjk_font(ctx: &egui::Context, config: &Config) -> (String, Option<String>) {
    let lang = Lang::from_config(config);
    let eff: EffectiveFont = config.effective_font(build_variant());
    let mut notice = None;
    let mut explicit: Option<(Vec<u8>, String)> = None;
    if eff.fallback {
        let raw_source = config.ui.font.source;
        notice = Some(match raw_source {
            Some(FontSource::Embedded) => tr(
                lang,
                "当前为标准版，内嵌字体不可用，已回退到自动查找",
                "Standard build has no embedded font; falling back to auto-detect",
            )
            .to_string(),
            _ => tr(
                lang,
                "未填写自定义字体路径，已回退到自动查找",
                "Custom font path is empty; falling back to auto-detect",
            )
            .to_string(),
        });
    }
    match eff.source {
        FontSource::Embedded => {
            #[cfg(feature = "embedded-font")]
            {
                explicit = Some((
                    EMBEDDED_FONT_BYTES.to_vec(),
                    tr(lang, "内嵌字体", "Embedded font").to_string(),
                ));
            }
            #[cfg(not(feature = "embedded-font"))]
            {
                notice = Some(
                    tr(
                        lang,
                        "当前为标准版，内嵌字体不可用，已回退到自动查找",
                        "Standard build has no embedded font; falling back to auto-detect",
                    )
                    .to_string(),
                );
            }
        }
        FontSource::Custom => {
            let path = eff.path.as_deref().unwrap_or("").trim();
            if !path.is_empty() {
                match std::fs::read(expand_tilde(path)) {
                    Ok(b) => explicit = Some((b, path.to_string())),
                    Err(e) => {
                        notice = Some(if lang == Lang::Zh {
                            format!("读取字体失败：{e}，已回退到自动查找")
                        } else {
                            format!("Failed to read font: {e}; falling back to auto-detect")
                        });
                    }
                }
            }
        }
        FontSource::Auto => {}
    }
    let loaded = if let Some(e) = explicit {
        Some(e)
    } else {
        font_candidates().into_iter().find_map(|p| {
            std::fs::read(&p)
                .ok()
                .map(|b| (b, p.to_string_lossy().to_string()))
        })
    };
    if let Some((bytes, label)) = loaded {
        let mut fonts = FontDefinitions::default();
        let face_index = ttc_simplified_face_index(&bytes);
        let mut font_data = FontData::from_owned(bytes);
        font_data.index = face_index;
        fonts
            .font_data
            .insert("cjk".to_string(), Arc::new(font_data));
        for family in [FontFamily::Proportional, FontFamily::Monospace] {
            fonts
                .families
                .entry(family)
                .or_default()
                .push("cjk".to_string());
        }
        ctx.set_fonts(fonts);
        (label, notice)
    } else {
        if notice.is_none() {
            notice = Some(tr(
                lang,
                "未找到系统中文字体，请在「外观与字体」中设置字体路径或下载字体包",
                "No system Chinese font found; set a font path or download a font pack in Appearance & Fonts",
            ).to_string());
        }
        ("none".to_string(), notice)
    }
}

fn be_u16(bytes: &[u8], offset: usize) -> Option<u16> {
    let end = offset.checked_add(2)?;
    let slice = bytes.get(offset..end)?;
    Some(u16::from_be_bytes([slice[0], slice[1]]))
}

fn be_u32(bytes: &[u8], offset: usize) -> Option<u32> {
    let end = offset.checked_add(4)?;
    let slice = bytes.get(offset..end)?;
    Some(u32::from_be_bytes([slice[0], slice[1], slice[2], slice[3]]))
}

/// 读取 TTC 集合中各 face 的 `name` 表，返回简体中文字面优先级；不支持的格式返回 0。
fn ttc_face_score(bytes: &[u8], face_offset: usize) -> i32 {
    let Some(num_tables) = be_u16(bytes, face_offset + 4) else {
        return 0;
    };
    let mut name_table: Option<(usize, usize)> = None;
    for table_index in 0..usize::from(num_tables) {
        let Some(record) = face_offset
            .checked_add(12)
            .and_then(|base| base.checked_add(table_index * 16))
        else {
            break;
        };
        let Some(tag) = bytes.get(record..record + 4) else {
            break;
        };
        if tag == b"name" {
            let Some(offset) = be_u32(bytes, record + 8) else {
                break;
            };
            let Some(length) = be_u32(bytes, record + 12) else {
                break;
            };
            name_table = Some((offset as usize, length as usize));
            break;
        }
    }
    let Some((name_offset, name_length)) = name_table else {
        return 0;
    };
    let Some(name_end) = name_offset.checked_add(name_length) else {
        return 0;
    };
    let Some(table) = bytes.get(name_offset..name_end) else {
        return 0;
    };
    let Some(count) = be_u16(table, 2) else {
        return 0;
    };
    let Some(string_offset) = be_u16(table, 4).map(usize::from) else {
        return 0;
    };
    let mut names: Vec<String> = Vec::new();
    for i in 0..usize::from(count) {
        let Some(record) = 6usize.checked_add(i * 12) else {
            break;
        };
        let Some(_) = table.get(record..record + 12) else {
            break;
        };
        let Some(platform_id) = be_u16(table, record) else {
            break;
        };
        let Some(name_id) = be_u16(table, record + 6) else {
            break;
        };
        if !matches!(name_id, 1 | 4 | 6 | 16) {
            continue;
        }
        let Some(length) = be_u16(table, record + 8).map(usize::from) else {
            continue;
        };
        let Some(offset) = be_u16(table, record + 10).map(usize::from) else {
            continue;
        };
        let Some(start) = string_offset.checked_add(offset) else {
            continue;
        };
        let Some(raw) = table.get(start..start.saturating_add(length)) else {
            continue;
        };
        let decoded = match platform_id {
            0 | 3 => {
                let units: Vec<u16> = raw
                    .as_chunks::<2>()
                    .0
                    .iter()
                    .map(|chunk| u16::from_be_bytes(*chunk))
                    .collect();
                String::from_utf16_lossy(&units)
            }
            1 => raw.iter().map(|&b| char::from(b)).collect(),
            _ => continue,
        };
        names.push(decoded.to_lowercase());
    }
    let combined = names.join(" | ");
    let mut score = 0;
    if combined.contains("mono") {
        score -= 6;
    }
    let simplified_markers = [
        " sc",
        "sc ",
        "sc|",
        "sc |",
        "-sc",
        "simplified",
        "yahei",
        "simsun",
        "simhei",
        "微软雅黑",
        "宋体",
        "黑体",
        "pingfang sc",
        "source han sans sc",
        "noto sans cjk sc",
    ];
    if simplified_markers
        .iter()
        .any(|marker| combined.contains(marker))
        || combined.ends_with("sc")
        || combined.contains(" sc ")
    {
        score += 8;
    }
    score
}

/// 从 TTC 字体集合中选择简体中文字面索引；找不到明确匹配时回退 face 0。
fn ttc_simplified_face_index(bytes: &[u8]) -> u32 {
    if bytes.len() < 12 || &bytes[0..4] != b"ttcf" {
        return 0;
    }
    let Some(num_fonts) = be_u32(bytes, 8) else {
        return 0;
    };
    let count = (num_fonts as usize).min(64);
    let mut best_index = 0u32;
    let mut best_score = 0i32;
    for index in 0..count {
        let Some(offset_pos) = 12usize.checked_add(index * 4) else {
            break;
        };
        let Some(face_offset) = be_u32(bytes, offset_pos).map(|v| v as usize) else {
            break;
        };
        if face_offset
            .checked_add(12)
            .map(|end| end > bytes.len())
            .unwrap_or(true)
        {
            continue;
        }
        let score = ttc_face_score(bytes, face_offset);
        if score > best_score {
            best_score = score;
            best_index = index as u32;
        }
    }
    best_index
}

fn font_candidates() -> Vec<PathBuf> {
    if cfg!(windows) {
        let windir = std::env::var("WINDIR").unwrap_or_else(|_| "C:\\Windows".to_string());
        let dir = PathBuf::from(windir).join("Fonts");
        vec![
            dir.join("msyh.ttc"),
            dir.join("msyh.ttf"),
            dir.join("simhei.ttf"),
            dir.join("simsun.ttc"),
        ]
    } else {
        [
            "/usr/share/fonts/noto-cjk/NotoSansCJK-Regular.ttc",
            "/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc",
            "/usr/share/fonts/truetype/noto/NotoSansCJK-Regular.ttc",
            "/usr/share/fonts/truetype/wqy/wqy-microhei.ttc",
            "/usr/share/fonts/wenquanyi/wqy-microhei/wqy-microhei.ttc",
        ]
        .into_iter()
        .map(PathBuf::from)
        .collect()
    }
}

#[cfg(feature = "embedded-font")]
const EMBEDDED_FONT_BYTES: &[u8] = include_bytes!("../assets/embedded-font.otf");

fn engine_summary(
    config: &Config,
    id: &str,
    template_id: &str,
    template: &transgo_core::template::ProviderTemplate,
) -> String {
    if let Some(cfg) = config.engines.get(id) {
        for key in ["model", "base_url"] {
            if let Some(toml::Value::String(value)) = cfg.params.get(key) {
                if !value.trim().is_empty() {
                    return value.clone();
                }
            }
        }
        if config.templates.contains_key(template_id) {
            return "provider.toml".to_string();
        }
    }
    for key in ["model", "base_url"] {
        if let Some(spec) = template.params.get(key) {
            if let Some(toml::Value::String(value)) = &spec.default {
                if !value.trim().is_empty() {
                    return value.clone();
                }
            }
        }
    }
    String::new()
}

pub fn build_engine_rows(config: &Config) -> (Vec<EngineRow>, Option<transgo_core::error::Error>) {
    let transport = Arc::new(UreqTransport);
    let registry = match EngineRegistry::from_config(config, transport) {
        Ok(r) => r,
        Err(e) => return (Vec::new(), Some(e)),
    };
    let mut rows = Vec::new();
    let mut used_templates: Vec<String> = Vec::new();
    for eng in registry.engines() {
        let tid = eng.template.id().to_string();
        used_templates.push(tid.clone());
        let summary = engine_summary(config, &eng.id, &tid, &eng.template);
        rows.push(EngineRow {
            id: eng.id.clone(),
            name: eng.name.clone(),
            template_id: tid.clone(),
            summary,
            quota: eng.template.quota.clone().unwrap_or_default(),
            configured: eng.is_configured(),
            missing: eng.missing_required().to_vec(),
            template_only: false,
            supports_instruction: eng.template.supports_instruction,
            is_custom_template: config.templates.contains_key(&tid),
        });
    }
    for builtin in transgo_core::template::builtin_ids() {
        if used_templates.iter().any(|t| t == builtin) {
            continue;
        }
        if let Ok(tpl) = resolve_template(builtin, &config.templates) {
            // MyMemory 不需要配置即可使用，演示与对比中始终可选。
            let is_mymemory = builtin == "mymemory";
            rows.push(EngineRow {
                id: builtin.to_string(),
                name: tpl.name.clone(),
                template_id: builtin.to_string(),
                summary: tpl.quota.clone().unwrap_or_default(),
                quota: tpl.quota.clone().unwrap_or_default(),
                configured: is_mymemory,
                missing: Vec::new(),
                template_only: true,
                supports_instruction: tpl.supports_instruction,
                is_custom_template: config.templates.contains_key(builtin),
            });
        }
    }
    (rows, None)
}

pub fn default_engine_id(config: &Config, rows: &[EngineRow]) -> String {
    if let Some(id) = config.default_engine() {
        if rows.iter().any(|r| r.id == id && r.configured) {
            return id.to_string();
        }
    }
    rows.iter()
        .find(|r| r.configured)
        .map(|r| r.id.clone())
        .unwrap_or_else(|| "mymemory".to_string())
}

pub fn lang_display_name(lang: Lang, code: &str) -> String {
    if code == "auto" {
        return tr(lang, "自动", "Auto").to_string();
    }
    if let Some(info) = core_lang::info(code) {
        return match lang {
            Lang::Zh => info.name_zh,
            Lang::En => info.name_en,
        }
        .to_string();
    }
    code.to_string()
}

pub fn history_group_and_time(ms: i64, lang: Lang) -> (String, String) {
    let Some(local) = Local.timestamp_millis_opt(ms).single() else {
        return (String::new(), String::new());
    };
    let today = Local::now().date_naive();
    let date = local.date_naive();
    let group = if date == today {
        tr(lang, "今天", "Today").to_string()
    } else if Some(date) == today.pred_opt() {
        tr(lang, "昨天", "Yesterday").to_string()
    } else {
        format!("{:04}-{:02}-{:02}", date.year(), date.month(), date.day())
    };
    (group, local.format("%H:%M").to_string())
}

// ------------------------------------------------------------------ 初始化

impl TransgoApp {
    pub fn new(
        cc: &eframe::CreationContext<'_>,
        config: Config,
        config_error: Option<String>,
        platform: PlatformHandle,
        initial_message: Option<AppMessage>,
        initial_visible: bool,
    ) -> Self {
        let lang = Lang::from_config(&config);
        let dark = is_dark_for(&cc.egui_ctx, config.theme());
        let pal = palette(dark);
        apply_style(&cc.egui_ctx, pal);
        let zoom = config.effective_window().zoom;
        cc.egui_ctx.set_zoom_factor(zoom as f32);
        let (font_status, font_notice) = load_cjk_font(&cc.egui_ctx, &config);
        platform.set_context(cc.egui_ctx.clone());
        let (rows, engine_error) = build_engine_rows(&config);
        let engine_error = engine_error.map(|e| e.localized(lang.core_error_lang()));
        let engine_id = default_engine_id(&config, &rows);
        let compare_engines: Vec<String> = rows
            .iter()
            .filter(|r| r.configured)
            .map(|r| r.id.clone())
            .collect();
        let (tx, rx) = mpsc::channel();
        let font_key = format!(
            "{:?}:{:?}:{:?}",
            config.ui.font.source,
            config.ui.font.path,
            cfg!(feature = "embedded-font")
        );
        let target_lang = config.target_lang();
        let mut app = Self {
            config,
            config_error,
            lang,
            palette: pal,
            platform,
            tx,
            rx,
            engines: rows,
            engine_error,
            engine_id,
            compare_mode: false,
            compare_engines,
            compare_items: Vec::new(),
            target_lang,
            source_text: String::new(),
            instruction: String::new(),
            instruction_open: false,
            status: TranslateStatus::Idle,
            seq: 0,
            pending_single: None,
            // 历史数据库延迟到首次使用再打开，避免阻塞首帧。
            history_store: None,
            history_open: false,
            history_search: String::new(),
            history_entries: Vec::new(),
            history_total: 0,
            last_instruction: String::new(),
            compare_instruction: String::new(),
            copied_at: None,
            settings_open: false,
            settings_tab: SettingsTab::General,
            narrow_detail: false,
            editor: None,
            recording_hotkey: None,
            font_path_open: false,
            font_status,
            font_notice,
            applied_font_key: font_key,
            update_state: UpdateUiState::Idle,
            testing_engine: None,
            toast: None,
            narrow: false,
            last_inner_size: None,
            applied_zoom: zoom,
            pending_window_size_save: None,
            result_card_height_dirty: false,
            pending_source_focus: false,
            suppress_resize_until: None,
            window_visible: initial_visible,
            window_focused: initial_visible,
            size_clamped: false,
            should_exit: false,
        };
        if let Some(msg) = initial_message {
            app.handle_platform_message(&cc.egui_ctx, msg);
        }
        app
    }

    pub fn is_loading(&self) -> bool {
        matches!(self.status, TranslateStatus::Loading)
    }

    pub fn is_copied_recent(&self) -> bool {
        self.copied_at
            .map(|t| t.elapsed() < Duration::from_millis(1200))
            .unwrap_or(false)
    }

    pub fn ensure_history_store(&mut self) {
        if self.history_store.is_some() {
            return;
        }
        if let Ok(path) = config::history_db_path() {
            if let Ok(store) = HistoryStore::open(&path) {
                let settings = self.config.history_settings();
                let _ = store.prune(&settings);
                self.history_store = Some(store);
            }
        }
    }

    pub fn toast(&mut self, msg: impl Into<String>) {
        self.toast = Some((msg.into(), Instant::now()));
    }

    pub fn current_engine(&self) -> Option<&EngineRow> {
        self.engines.iter().find(|r| r.id == self.engine_id)
    }

    pub fn engine_name(&self, id: &str) -> String {
        self.engines
            .iter()
            .find(|r| r.id == id)
            .map(|r| r.name.clone())
            .unwrap_or_else(|| id.to_string())
    }

    pub fn save_config(&mut self) -> bool {
        if let Some(err) = &self.config_error {
            let msg = err.clone();
            self.toast(format!(
                "{}: {msg}",
                tr(self.lang, "配置错误，未保存", "Config error; not saved")
            ));
            return false;
        }
        match self.config.save() {
            Ok(()) => true,
            Err(e) => {
                self.toast(e.localized(self.lang.core_error_lang()));
                false
            }
        }
    }

    pub fn refresh_engines(&mut self) {
        let (rows, err) = build_engine_rows(&self.config);
        self.engines = rows;
        self.engine_error = err.map(|e| e.localized(self.lang.core_error_lang()));
        if !self
            .engines
            .iter()
            .any(|r| r.id == self.engine_id && r.configured)
        {
            self.engine_id = default_engine_id(&self.config, &self.engines);
        }
        let configured: Vec<String> = self
            .engines
            .iter()
            .filter(|r| r.configured)
            .map(|r| r.id.clone())
            .collect();
        self.compare_engines.retain(|id| configured.contains(id));
        if self.compare_engines.is_empty() {
            self.compare_engines = configured;
        }
    }

    pub fn apply_visuals(&mut self, ctx: &egui::Context) {
        let dark = is_dark_for(ctx, self.config.theme());
        self.palette = palette(dark);
        apply_style(ctx, self.palette);
        let zoom = self.config.effective_window().zoom;
        if (zoom - self.applied_zoom).abs() > 1e-6 {
            ctx.set_zoom_factor(zoom as f32);
            self.applied_zoom = zoom;
            self.suppress_resize_until = Some(Instant::now() + Duration::from_millis(700));
        }
        let key = format!(
            "{:?}:{:?}:{:?}",
            self.config.ui.font.source,
            self.config.ui.font.path,
            cfg!(feature = "embedded-font")
        );
        if key != self.applied_font_key {
            self.applied_font_key = key;
            let (status, notice) = load_cjk_font(ctx, &self.config);
            self.font_status = status;
            self.font_notice = notice;
        }
    }

    pub fn refresh_lang(&mut self) {
        self.lang = Lang::from_config(&self.config);
        self.refresh_engines();
        self.target_lang = self.config.target_lang();
    }

    pub fn refresh_history(&mut self) {
        self.ensure_history_store();
        if let Some(store) = &self.history_store {
            let query = if self.history_search.trim().is_empty() {
                None
            } else {
                Some(self.history_search.trim())
            };
            self.history_entries = store.list(query, 1000).unwrap_or_default();
            self.history_total = store.count().unwrap_or(0);
        } else {
            self.history_entries.clear();
            self.history_total = 0;
        }
    }

    pub fn delete_editor_engine(&mut self) {
        let Some(ed) = self.editor.as_ref() else {
            return;
        };
        let Some(id) = ed.editing_id.clone() else {
            return;
        };
        self.config.engines.shift_remove(&id);
        if self.config.general.default_engine.as_deref() == Some(id.as_str()) {
            self.config.general.default_engine = None;
        }
        // 若自定义模板不再被任何引擎引用，一并移除
        if let Some(tid) = ed.template_id.clone() {
            let used = self.config.engines.values().any(|e| e.template == tid);
            if !used && self.config.templates.contains_key(&tid) {
                self.config.templates.shift_remove(&tid);
            }
        }
        if self.save_config() {
            self.refresh_engines();
            self.editor = None;
            self.toast(tr(self.lang, "已删除引擎", "Engine deleted"));
        }
    }

    // ------------------------------------------------------------ 翻译流程

    pub fn start_translate(&mut self) {
        let text = self.source_text.trim().to_string();
        if text.is_empty() {
            self.toast(tr(self.lang, "没有可翻译的文本", "Nothing to translate"));
            return;
        }
        self.seq += 1;
        let seq = self.seq;
        self.status = TranslateStatus::Loading;
        let instruction = if self.instruction.trim().is_empty() {
            None
        } else {
            Some(self.instruction.trim().to_string())
        };
        self.pending_single = Some(PendingSingle {
            seq,
            source: self.source_text.clone(),
            instruction: instruction.clone(),
        });
        self.last_instruction = self.instruction.trim().to_string();
        self.copied_at = None;
        let config = self.config.clone();
        let tx = self.tx.clone();
        let error_lang = self.lang.core_error_lang();
        let engine_id = self.engine_id.clone();
        let to = self.target_lang.clone();
        let request = Request {
            text,
            from: None,
            to: if to == "auto" { None } else { Some(to) },
            instruction,
            engine: if engine_id.is_empty() {
                None
            } else {
                Some(engine_id)
            },
        };
        thread::spawn(move || {
            let result = Translator::new(config)
                .and_then(|t| t.translate(&request))
                .map_err(|e| e.localized(error_lang));
            let _ = tx.send(TaskEvent::Single { seq, result });
        });
    }

    pub fn start_compare(&mut self) {
        let text = self.source_text.trim().to_string();
        if text.is_empty() {
            self.toast(tr(self.lang, "没有可翻译的文本", "Nothing to translate"));
            return;
        }
        if self.compare_engines.is_empty() {
            self.toast(tr(
                self.lang,
                "至少选择一个引擎",
                "Select at least one engine",
            ));
            return;
        }
        self.seq += 1;
        let seq = self.seq;
        let selected = self.compare_engines.clone();
        self.compare_items = selected
            .iter()
            .map(|id| CompareItem {
                engine_id: id.clone(),
                state: CompareState::Loading,
            })
            .collect();
        let to = self.target_lang.clone();
        let instruction = if self.instruction.trim().is_empty() {
            None
        } else {
            Some(self.instruction.trim().to_string())
        };
        self.compare_instruction = self.instruction.trim().to_string();
        let config = self.config.clone();
        let tx = self.tx.clone();
        let error_lang = self.lang.core_error_lang();
        for engine_id in selected {
            let request = Request {
                text: text.clone(),
                from: None,
                to: if to == "auto" { None } else { Some(to.clone()) },
                instruction: instruction.clone(),
                engine: Some(engine_id.clone()),
            };
            let config = config.clone();
            let tx = tx.clone();
            thread::spawn(move || {
                let result = Translator::new(config)
                    .and_then(|t| t.translate(&request))
                    .map_err(|e| e.localized(error_lang));
                let _ = tx.send(TaskEvent::Compare {
                    seq,
                    engine_id,
                    result,
                });
            });
        }
    }

    pub fn retry_compare_engine(&mut self, engine_id: String) {
        let text = self.source_text.trim().to_string();
        if text.is_empty() {
            return;
        }
        if let Some(item) = self
            .compare_items
            .iter_mut()
            .find(|i| i.engine_id == engine_id)
        {
            item.state = CompareState::Loading;
        }
        let seq = self.seq;
        let to = self.target_lang.clone();
        let instruction = if self.compare_instruction.trim().is_empty() {
            None
        } else {
            Some(self.compare_instruction.trim().to_string())
        };
        let request = Request {
            text,
            from: None,
            to: if to == "auto" { None } else { Some(to) },
            instruction,
            engine: Some(engine_id.clone()),
        };
        let config = self.config.clone();
        let tx = self.tx.clone();
        let error_lang = self.lang.core_error_lang();
        thread::spawn(move || {
            let result = Translator::new(config)
                .and_then(|t| t.translate(&request))
                .map_err(|e| e.localized(error_lang));
            let _ = tx.send(TaskEvent::Compare {
                seq,
                engine_id,
                result,
            });
        });
    }

    pub fn start_engine_test(&mut self, engine_id: String) {
        if self.testing_engine.is_some() {
            return;
        }
        self.testing_engine = Some(engine_id.clone());
        let config = self.config.clone();
        let tx = self.tx.clone();
        let error_lang = self.lang.core_error_lang();
        thread::spawn(move || {
            let request = Request::new("hello")
                .with_to("zh")
                .with_engine(engine_id.clone());
            let result = Translator::new(config)
                .and_then(|t| t.translate(&request))
                .map_err(|e| e.localized(error_lang));
            let _ = tx.send(TaskEvent::EngineTest { engine_id, result });
        });
    }

    pub fn start_update_check(&mut self) {
        if matches!(self.update_state, UpdateUiState::Checking) {
            return;
        }
        self.update_state = UpdateUiState::Checking;
        let tx = self.tx.clone();
        let error_lang = self.lang.core_error_lang();
        thread::spawn(move || {
            let result = check_for_update(
                manifest_url(),
                env!("CARGO_PKG_VERSION"),
                current_platform_key(),
                detect_package_type(),
                &UreqTransport,
                Duration::from_secs(10),
            )
            .map_err(|e| e.localized(error_lang));
            let _ = tx.send(TaskEvent::Update { result });
        });
    }

    pub fn copy_text(&mut self, text: &str) {
        if clipboard_set(text) {
            self.copied_at = Some(Instant::now());
            self.toast(tr(self.lang, "已复制到剪贴板", "Copied to clipboard"));
        } else {
            self.toast(tr(self.lang, "复制失败", "Copy failed"));
        }
    }

    pub fn apply_window_size(&mut self, ctx: &egui::Context, width: u32, height: u32) {
        ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(egui::vec2(
            width as f32,
            height as f32,
        )));
        self.suppress_resize_until = Some(Instant::now() + Duration::from_millis(500));
    }

    pub fn apply_always_on_top(&self, ctx: &egui::Context, on: bool) {
        ctx.send_viewport_cmd(egui::ViewportCommand::WindowLevel(if on {
            egui::WindowLevel::AlwaysOnTop
        } else {
            egui::WindowLevel::Normal
        }));
    }

    // ------------------------------------------------------ 平台消息与后台结果

    pub fn show_window(&mut self, ctx: &egui::Context) {
        ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
        ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
        self.window_visible = true;
    }

    pub fn hide_to_tray(&mut self, ctx: &egui::Context) {
        ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
        self.window_visible = false;
        self.window_focused = false;
    }

    /// 唤出窗口时回到主视图，并在下一次渲染后聚焦原文输入框。
    fn prepare_source_focus(&mut self) {
        self.settings_open = false;
        self.history_open = false;
        self.editor = None;
        self.pending_source_focus = true;
    }

    pub fn handle_platform_message(&mut self, ctx: &egui::Context, msg: AppMessage) {
        match msg {
            AppMessage::Show => {
                self.show_window(ctx);
                self.window_focused = true;
                self.prepare_source_focus();
            }
            AppMessage::Translate(text) => {
                self.show_window(ctx);
                self.prepare_source_focus();
                self.source_text = text;
                self.compare_mode = false;
                self.start_translate();
            }
            AppMessage::TranslateClipboard { compare } => {
                self.show_window(ctx);
                self.prepare_source_focus();
                if let Some(text) = clipboard_get() {
                    self.source_text = text;
                    self.compare_mode = compare;
                    if compare {
                        self.start_compare();
                    } else {
                        self.start_translate();
                    }
                } else {
                    self.toast(tr(self.lang, "剪贴板为空", "Clipboard is empty"));
                }
            }
            AppMessage::OpenHistory => {
                self.show_window(ctx);
                self.settings_open = false;
                self.history_open = true;
                self.refresh_history();
            }
            AppMessage::OpenSettings => {
                self.show_window(ctx);
                self.history_open = false;
                self.settings_open = true;
                self.settings_tab = SettingsTab::General;
                self.narrow_detail = false;
                self.editor = None;
            }
            AppMessage::ToggleAutostart => {
                let new_val = !self
                    .config
                    .launch_at_startup_or(default_launch_at_startup());
                self.config.tray.launch_at_startup = Some(new_val);
                if self.save_config() {
                    if let Err(e) = self.platform.set_autostart(new_val) {
                        self.toast(e);
                    }
                }
            }
            AppMessage::HotkeySummon => {
                let foreground = self.window_visible && self.window_focused;
                if foreground {
                    if self.config.effective_hotkeys().toggle_close {
                        if self.platform.supports_tray() && self.config.close_to_tray() {
                            self.hide_to_tray(ctx);
                        } else {
                            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                        }
                    } else {
                        self.prepare_source_focus();
                    }
                } else {
                    // 窗口隐藏或已在后台：显示/置前并读取剪贴板，非空时立即翻译。
                    self.show_window(ctx);
                    self.window_focused = true;
                    self.prepare_source_focus();
                    if let Some(text) = clipboard_get() {
                        self.source_text = text;
                        self.compare_mode = false;
                        self.start_translate();
                    }
                }
            }
            AppMessage::HotkeyPaste => {
                self.show_window(ctx);
                self.window_focused = true;
                self.prepare_source_focus();
                if let Some(text) = clipboard_get() {
                    self.source_text = text;
                    self.compare_mode = false;
                    self.start_translate();
                    self.toast(tr(
                        self.lang,
                        "已从剪贴板粘贴并翻译",
                        "Pasted from clipboard and translating",
                    ));
                } else {
                    self.toast(tr(self.lang, "剪贴板为空", "Clipboard is empty"));
                }
            }
            AppMessage::Quit => {
                self.should_exit = true;
                self.platform.quit();
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
        }
    }

    pub fn poll_tasks(&mut self) {
        while let Ok(event) = self.rx.try_recv() {
            match event {
                TaskEvent::Single { seq, result } => {
                    if seq != self.seq || self.compare_mode {
                        continue;
                    }
                    self.status = match result {
                        Ok(t) => TranslateStatus::Done(t),
                        Err(e) => TranslateStatus::Error(e),
                    };
                    let meta = self.pending_single.take();
                    if let Some(meta) = meta {
                        if meta.seq == seq {
                            if let TranslateStatus::Done(t) = &self.status {
                                let translation = t.clone();
                                self.ensure_history_store();
                                if let Some(store) = &self.history_store {
                                    let settings = self.config.history_settings();
                                    let mut entry = NewHistoryEntry::new(
                                        meta.source,
                                        &translation.text,
                                        &translation.engine,
                                    );
                                    entry.from_lang = translation.from.clone();
                                    entry.to_lang = Some(translation.to.clone());
                                    entry.elapsed_ms = Some(translation.elapsed_ms);
                                    entry.instruction = meta.instruction;
                                    let _ = store.record(&settings, &entry);
                                    if self.history_open {
                                        self.refresh_history();
                                    }
                                }
                            }
                        }
                    }
                }
                TaskEvent::Compare {
                    seq,
                    engine_id,
                    result,
                } => {
                    if seq != self.seq || !self.compare_mode {
                        continue;
                    }
                    if let Some(item) = self
                        .compare_items
                        .iter_mut()
                        .find(|i| i.engine_id == engine_id)
                    {
                        item.state = match result {
                            Ok(t) => CompareState::Done(t),
                            Err(e) => CompareState::Error(e),
                        };
                    }
                }
                TaskEvent::EngineTest { engine_id, result } => {
                    if self.testing_engine.as_deref() == Some(engine_id.as_str()) {
                        self.testing_engine = None;
                    }
                    let name = self.engine_name(&engine_id);
                    match result {
                        Ok(t) => self.toast(if self.lang == Lang::Zh {
                            format!("{name} 连接正常 · {:.0} ms", t.elapsed_ms)
                        } else {
                            format!("{name} OK · {:.0} ms", t.elapsed_ms)
                        }),
                        Err(e) => {
                            self.toast(format!("{name} {}: {e}", tr(self.lang, "失败", "FAILED")))
                        }
                    }
                }
                TaskEvent::EditorTest { result } => {
                    if let Some(ed) = self.editor.as_mut() {
                        ed.testing = false;
                        ed.test_result = Some(match result {
                            Ok(t) => Ok(if self.lang == Lang::Zh {
                                format!("连接成功 · {:.0} ms", t.elapsed_ms)
                            } else {
                                format!("Connected · {:.0} ms", t.elapsed_ms)
                            }),
                            Err(e) => Err(e),
                        });
                    }
                }
                TaskEvent::Update { result } => {
                    self.update_state = match result {
                        Ok(UpdateOutcome::UpToDate {
                            current_version,
                            latest_version: _,
                        }) => UpdateUiState::UpToDate {
                            current: current_version,
                        },
                        Ok(UpdateOutcome::Available(info)) => UpdateUiState::Available(info),
                        Err(e) => UpdateUiState::Error(e),
                    };
                }
            }
        }
    }

    fn handle_hotkey_recording(&mut self, ctx: &egui::Context) -> bool {
        let Some(field) = self.recording_hotkey else {
            return false;
        };
        let events = ctx.input(|i| i.events.clone());
        for event in events {
            if let egui::Event::Key {
                key,
                pressed: true,
                modifiers,
                ..
            } = event
            {
                if key == egui::Key::Escape {
                    match field {
                        HotkeyField::Summon => self.config.hotkeys.summon = Some(String::new()),
                        HotkeyField::Paste => self.config.hotkeys.paste = Some(String::new()),
                    }
                    self.recording_hotkey = None;
                    if self.save_config() {
                        let hotkeys = self.config.effective_hotkeys();
                        let _ = self.platform.update_hotkeys(&hotkeys);
                    }
                    let which = match field {
                        HotkeyField::Summon => tr(self.lang, "唤出窗口", "Summon"),
                        HotkeyField::Paste => {
                            tr(self.lang, "唤出并粘贴并翻译", "Summon, paste and translate")
                        }
                    };
                    self.toast(format!(
                        "{which} {} ",
                        tr(
                            self.lang,
                            "快捷键已清空并停用",
                            "hotkey cleared and disabled"
                        )
                    ));
                    return true;
                }
                if let Some(combo) = egui_hotkey_combo(&modifiers, key) {
                    if transgo_core::config::validate_hotkey_combination(&combo).is_err() {
                        self.toast(tr(
                            self.lang,
                            "组合键需包含修饰键（Ctrl/Alt/Shift）与一个主键",
                            "Hotkey needs a modifier (Ctrl/Alt/Shift) and one key",
                        ));
                        continue;
                    }
                    match field {
                        HotkeyField::Summon => self.config.hotkeys.summon = Some(combo.clone()),
                        HotkeyField::Paste => self.config.hotkeys.paste = Some(combo.clone()),
                    }
                    self.recording_hotkey = None;
                    if self.save_config() {
                        let hotkeys = self.config.effective_hotkeys();
                        if let Err(e) = self.platform.update_hotkeys(&hotkeys) {
                            self.toast(e);
                        } else {
                            self.toast(format!(
                                "{} {combo}",
                                tr(self.lang, "快捷键已设为", "Hotkey set to")
                            ));
                        }
                    }
                    return true;
                }
            }
        }
        false
    }

    fn handle_escape(&mut self, ctx: &egui::Context) -> bool {
        if self.recording_hotkey.is_some() {
            return false;
        }
        if self.history_open {
            self.history_open = false;
            return true;
        }
        if self.settings_open {
            if self.editor.is_some() {
                self.editor = None;
            } else if self.narrow && self.narrow_detail {
                self.narrow_detail = false;
            } else {
                self.settings_open = false;
            }
            return true;
        }
        if self.platform.supports_tray() && self.config.close_to_tray() {
            self.hide_to_tray(ctx);
        } else {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
        true
    }
}

/// 将 egui 按键事件转换为 `Ctrl+Alt+T` 形式；无法识别时返回 None。
fn egui_hotkey_combo(modifiers: &egui::Modifiers, key: egui::Key) -> Option<String> {
    let name = format!("{key:?}");
    if matches!(
        name.as_str(),
        "Control" | "Alt" | "Shift" | "Meta" | "Command" | "MacCmd" | "MacCtrl"
    ) {
        return None;
    }
    let mut parts: Vec<String> = Vec::new();
    if modifiers.ctrl {
        parts.push("Ctrl".to_string());
    }
    if modifiers.alt {
        parts.push("Alt".to_string());
    }
    if modifiers.shift {
        parts.push("Shift".to_string());
    }
    if modifiers.mac_cmd {
        parts.push("Meta".to_string());
    }
    let key_name = if let Some(num) = name.strip_prefix("Num") {
        num.to_string()
    } else if (name.len() == 1 && name.chars().all(|c| c.is_ascii_alphanumeric()))
        || (name.starts_with('F') && name[1..].parse::<u8>().is_ok())
    {
        name
    } else {
        match name.as_str() {
            "Space" => "Space".to_string(),
            "Tab" => "Tab".to_string(),
            "Enter" => "Enter".to_string(),
            "Backspace" => "Backspace".to_string(),
            "Delete" => "Delete".to_string(),
            "Insert" => "Insert".to_string(),
            "Home" => "Home".to_string(),
            "End" => "End".to_string(),
            "PageUp" => "PageUp".to_string(),
            "PageDown" => "PageDown".to_string(),
            "ArrowUp" | "Up" => "Up".to_string(),
            "ArrowDown" | "Down" => "Down".to_string(),
            "ArrowLeft" | "Left" => "Left".to_string(),
            "ArrowRight" | "Right" => "Right".to_string(),
            _ => return None,
        }
    };
    parts.push(key_name);
    Some(parts.join("+"))
}

/// 读取当前窗口逻辑尺寸。
///
/// Wayland 不提供全局窗口位置，`winit::Window::inner_position()` 会返回错误，导致 eframe 的
/// `ViewportInfo::inner_rect` 为 `None`；此时回退到 egui 根视口矩形（由窗口 inner_size 计算），
/// 使 Wayland 下的窗口尺寸跟踪、窄窗口布局和手动缩放回填也能正常工作。
fn effective_window_size(
    inner_rect: Option<egui::Rect>,
    fallback_rect: egui::Rect,
) -> Option<(f32, f32)> {
    let rect = inner_rect.unwrap_or(fallback_rect);
    (rect.width() > 0.0 && rect.height() > 0.0).then_some((rect.width(), rect.height()))
}

impl eframe::App for TransgoApp {
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        let viewport = ctx.input(|i| i.viewport().clone());
        let fallback_rect = ctx.viewport_rect();
        let window_size = effective_window_size(viewport.inner_rect, fallback_rect);
        let mut resized_to: Option<(f32, f32)> = None;
        if let Some(current) = window_size {
            if let Some((prev_w, prev_h)) = self.last_inner_size {
                let changed = (current.0 - prev_w).abs() > 0.5 || (current.1 - prev_h).abs() > 0.5;
                if changed && self.size_clamped && self.window_visible {
                    let suppressed = self
                        .suppress_resize_until
                        .map(|until| Instant::now() < until)
                        .unwrap_or(false);
                    if !suppressed {
                        resized_to = Some(current);
                    }
                }
            }
            self.last_inner_size = Some(current);
            let narrow = current.0 < 480.0;
            if narrow != self.narrow {
                self.narrow = narrow;
                if !narrow {
                    self.narrow_detail = false;
                }
            }
            if !self.size_clamped {
                self.size_clamped = true;
                if let Some(monitor) = viewport.monitor_size {
                    let max_w = (monitor.x - 24.0).max(340.0);
                    let max_h = (monitor.y - 80.0).max(480.0);
                    if current.0 > max_w || current.1 > max_h {
                        ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(egui::vec2(
                            current.0.min(max_w),
                            current.1.min(max_h),
                        )));
                    }
                }
            }
        }
        if let Some((w, h)) = resized_to {
            if self.config.effective_window().remember_size {
                let width = (w.round() as i64).clamp(340, 900) as u32;
                let height = (h.round() as i64).clamp(480, 1000) as u32;
                if self.config.window.width != Some(width)
                    || self.config.window.height != Some(height)
                {
                    self.config.window.width = Some(width);
                    self.config.window.height = Some(height);
                    self.pending_window_size_save = Some((width, height, Instant::now()));
                }
            }
        }
        if let Some((width, height, at)) = self.pending_window_size_save {
            if at.elapsed() >= Duration::from_millis(350) {
                if self.config.window.width == Some(width)
                    && self.config.window.height == Some(height)
                    && self.config_error.is_none()
                {
                    let _ = self.config.save();
                }
                self.pending_window_size_save = None;
            }
        }
        self.window_focused = viewport.focused.unwrap_or(false) && self.window_visible;
        let consumed = self.handle_hotkey_recording(ctx);
        if !consumed && ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            if ctx.any_popup_open() {
                egui::Popup::close_all(ctx);
            } else {
                self.handle_escape(ctx);
            }
        }
        for msg in self.platform.poll() {
            self.handle_platform_message(ctx, msg);
        }
        self.poll_tasks();
        if self.result_card_height_dirty && !ctx.input(|i| i.pointer.any_down()) {
            self.save_config();
            self.result_card_height_dirty = false;
        }
        if is_dark_for(ctx, self.config.theme()) != self.palette.dark {
            self.apply_visuals(ctx);
        }
        if ctx.input(|i| i.viewport().close_requested())
            && self.platform.supports_tray()
            && self.config.close_to_tray()
            && !self.should_exit
        {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.hide_to_tray(ctx);
        }
        if let Some((_, at)) = &self.toast {
            if at.elapsed() > Duration::from_millis(2200) {
                self.toast = None;
            }
        }
        let busy = self.is_loading()
            || self.testing_engine.is_some()
            || matches!(self.update_state, UpdateUiState::Checking)
            || self.toast.is_some();
        ctx.request_repaint_after(Duration::from_millis(if busy { 50 } else { 180 }));
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.render(ui);
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        if self.config_error.is_none() && self.config.effective_window().remember_size {
            if let Some((w, h)) = self.last_inner_size {
                let width = (w.round() as i64).clamp(340, 900) as u32;
                let height = (h.round() as i64).clamp(480, 1000) as u32;
                if self.config.window.width != Some(width)
                    || self.config.window.height != Some(height)
                {
                    self.config.window.width = Some(width);
                    self.config.window.height = Some(height);
                    let _ = self.config.save();
                }
            }
        }
        self.platform.quit();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn window_size_falls_back_to_viewport_rect_when_inner_rect_missing() {
        let fallback = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(640.0, 720.0));
        assert_eq!(effective_window_size(None, fallback), Some((640.0, 720.0)));
        let inner = egui::Rect::from_min_size(egui::pos2(80.0, 60.0), egui::vec2(520.0, 700.0));
        assert_eq!(
            effective_window_size(Some(inner), fallback),
            Some((520.0, 700.0))
        );
        let zero = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(0.0, 0.0));
        assert_eq!(effective_window_size(None, zero), None);
    }

    #[test]
    fn default_engine_rows_include_available_mymemory() {
        let cfg = Config::default();
        let (rows, err) = build_engine_rows(&cfg);
        assert!(err.is_none());
        let my = rows
            .iter()
            .find(|r| r.id == "mymemory")
            .expect("mymemory row");
        assert!(my.configured, "MyMemory is usable without configuration");
        assert_eq!(default_engine_id(&cfg, &rows), "mymemory");
    }

    #[test]
    fn engine_summary_prefers_model_then_template() {
        let mut cfg = Config::default();
        let mut eng = transgo_core::config::EngineConfig::new("openai");
        eng.params.insert(
            "model".to_string(),
            toml::Value::String("gpt-test".to_string()),
        );
        cfg.engines.insert("openai".to_string(), eng);
        let (rows, err) = build_engine_rows(&cfg);
        assert!(err.is_none());
        let row = rows.iter().find(|r| r.id == "openai").unwrap();
        assert_eq!(row.summary, "gpt-test");
        assert!(rows.iter().any(|r| r.id == "mymemory" && r.configured));
    }

    #[test]
    fn history_group_uses_today_for_now() {
        let now = chrono::Utc::now().timestamp_millis();
        let (group, time) = history_group_and_time(now, Lang::Zh);
        assert_eq!(group, "今天");
        assert_eq!(time.len(), 5);
    }

    fn synthetic_ttc(families: &[&str]) -> Vec<u8> {
        let face_size = 28usize; // sfnt header + 1 table record
        let header_size = 12 + families.len() * 4;
        let names_start = header_size + families.len() * face_size;
        let mut name_tables: Vec<Vec<u8>> = Vec::new();
        let mut offsets: Vec<usize> = Vec::new();
        let mut cursor = names_start;
        for family in families {
            let utf16: Vec<u16> = family.encode_utf16().collect();
            let mut name = Vec::new();
            name.extend_from_slice(&0u16.to_be_bytes());
            name.extend_from_slice(&1u16.to_be_bytes());
            name.extend_from_slice(&18u16.to_be_bytes());
            name.extend_from_slice(&3u16.to_be_bytes());
            name.extend_from_slice(&1u16.to_be_bytes());
            name.extend_from_slice(&0x0409u16.to_be_bytes());
            name.extend_from_slice(&1u16.to_be_bytes());
            name.extend_from_slice(&((utf16.len() * 2) as u16).to_be_bytes());
            name.extend_from_slice(&0u16.to_be_bytes());
            for unit in utf16 {
                name.extend_from_slice(&unit.to_be_bytes());
            }
            offsets.push(cursor);
            cursor += name.len();
            name_tables.push(name);
        }
        let mut out = Vec::new();
        out.extend_from_slice(b"ttcf");
        out.extend_from_slice(&0x0001_0000u32.to_be_bytes());
        out.extend_from_slice(&(families.len() as u32).to_be_bytes());
        for i in 0..families.len() {
            out.extend_from_slice(&((header_size + i * face_size) as u32).to_be_bytes());
        }
        for (i, name) in name_tables.iter().enumerate() {
            out.extend_from_slice(&0x0001_0000u32.to_be_bytes());
            out.extend_from_slice(&1u16.to_be_bytes());
            out.extend_from_slice(&[0u8; 6]);
            out.extend_from_slice(b"name");
            out.extend_from_slice(&0u32.to_be_bytes());
            out.extend_from_slice(&(offsets[i] as u32).to_be_bytes());
            out.extend_from_slice(&(name.len() as u32).to_be_bytes());
            let _ = name;
        }
        for name in name_tables {
            out.extend_from_slice(&name);
        }
        out
    }

    #[test]
    fn ttc_face_prefers_simplified_chinese_family() {
        let ttc = synthetic_ttc(&["Noto Sans CJK JP", "Noto Sans CJK SC", "Noto Sans CJK KR"]);
        assert_eq!(ttc_simplified_face_index(&ttc), 1);
        let no_sc = synthetic_ttc(&["Noto Sans CJK JP", "Noto Sans CJK KR"]);
        assert_eq!(ttc_simplified_face_index(&no_sc), 0);
        // OTF/TTF 单字体直接返回 face 0
        assert_eq!(ttc_simplified_face_index(b"OTTO"), 0);
    }

    #[test]
    fn system_noto_ttc_prefers_sc_face_if_present() {
        let path = "/usr/share/fonts/noto-cjk/NotoSansCJK-Regular.ttc";
        if let Ok(bytes) = std::fs::read(path) {
            assert_eq!(
                ttc_simplified_face_index(&bytes),
                2,
                "Noto Sans CJK SC 应为索引 2"
            );
        }
    }

    #[test]
    fn hotkey_combo_formatting() {
        let modifiers = egui::Modifiers {
            alt: true,
            ctrl: true,
            shift: false,
            mac_cmd: false,
            command: false,
        };
        let combo = egui_hotkey_combo(&modifiers, egui::Key::T).unwrap();
        assert_eq!(combo, "Ctrl+Alt+T");
        assert!(transgo_core::config::validate_hotkey_combination(&combo).is_ok());
    }
}

#[cfg(all(test, feature = "embedded-font"))]
mod embedded_font_tests {
    use super::*;

    #[test]
    fn embedded_font_is_loaded_without_system_paths() {
        let ctx = egui::Context::default();
        let cfg = Config::default();
        let (status, notice) = load_cjk_font(&ctx, &cfg);
        assert_eq!(status, "内嵌字体");
        assert!(notice.is_none());
        // 在无窗口环境中排版一段中文 + 英文，确认字体数据可被 egui 解析。
        let mut output = ctx.run_ui(Default::default(), |ui| {
            ui.label("知识就是力量 Knowledge is power");
        });
        output.textures_delta.clear();
    }
}

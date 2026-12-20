//! 配置模型、路径解析、稀疏 TOML 读写与校验。

use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

use indexmap::IndexMap;
use serde::{Deserialize, Serialize};

use crate::error::{Error, Result};
use crate::lang;

pub const APP_DIR_NAME: &str = "transgo";
pub const CONFIG_FILE_NAME: &str = "config.toml";

const DEFAULT_SUMMON_HOTKEY: &str = "Ctrl+Alt+T";
const DEFAULT_PASTE_HOTKEY: &str = "Ctrl+Alt+V";

/// 译文结果卡片的默认/允许高度（像素，含卡片内边距）。
pub const RESULT_CARD_HEIGHT_DEFAULT: u32 = 240;
pub const RESULT_CARD_HEIGHT_MIN: u32 = 200;
pub const RESULT_CARD_HEIGHT_MAX: u32 = 600;

// ------------------------------------------------------------------ 路径

/// 配置文件完整路径：`TRANSGO_CONFIG` 优先，否则平台标准目录。
pub fn config_path() -> Result<PathBuf> {
    if let Some(value) = std::env::var_os("TRANSGO_CONFIG") {
        if !value.is_empty() {
            return Ok(PathBuf::from(value));
        }
    }
    let base = dirs::config_dir().ok_or_else(|| {
        Error::config(
            "无法确定平台配置目录",
            "Unable to determine the platform config directory",
        )
    })?;
    Ok(base.join(APP_DIR_NAME).join(CONFIG_FILE_NAME))
}

/// 应用数据目录（历史数据库、字体包等）。
pub fn data_dir() -> Result<PathBuf> {
    let base = dirs::data_dir().ok_or_else(|| {
        Error::config(
            "无法确定平台数据目录",
            "Unable to determine the platform data directory",
        )
    })?;
    Ok(base.join(APP_DIR_NAME))
}

pub fn history_db_path() -> Result<PathBuf> {
    Ok(data_dir()?.join("history.db"))
}

// ------------------------------------------------------------------ 数据模型

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    #[serde(skip_serializing_if = "GeneralConfig::is_empty")]
    pub general: GeneralConfig,
    #[serde(skip_serializing_if = "UiConfig::is_empty")]
    pub ui: UiConfig,
    #[serde(skip_serializing_if = "WindowConfig::is_empty")]
    pub window: WindowConfig,
    #[serde(skip_serializing_if = "HotkeysConfig::is_empty")]
    pub hotkeys: HotkeysConfig,
    #[serde(skip_serializing_if = "TrayConfig::is_empty")]
    pub tray: TrayConfig,
    #[serde(skip_serializing_if = "HistoryConfig::is_empty")]
    pub history: HistoryConfig,
    #[serde(skip_serializing_if = "IndexMap::is_empty")]
    pub engines: IndexMap<String, EngineConfig>,
    #[serde(skip_serializing_if = "IndexMap::is_empty")]
    pub templates: IndexMap<String, toml::Value>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct GeneralConfig {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub default_engine: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub target_lang: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub default_lang: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub timeout_secs: Option<u64>,
}

impl GeneralConfig {
    fn is_empty(&self) -> bool {
        self == &Self::default()
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct UiConfig {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lang: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub theme: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub result_card_height: Option<u32>,
    #[serde(skip_serializing_if = "FontConfig::is_empty")]
    pub font: FontConfig,
}

impl UiConfig {
    fn is_empty(&self) -> bool {
        self.lang.is_none()
            && self.theme.is_none()
            && self.result_card_height.is_none()
            && self.font.is_empty()
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct FontConfig {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source: Option<FontSource>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub scale: Option<u32>,
}

impl FontConfig {
    fn is_empty(&self) -> bool {
        self.source.is_none() && self.path.is_none() && self.scale.is_none()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum FontSource {
    Auto,
    Custom,
    Embedded,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BuildVariant {
    Standard,
    Embedded,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct WindowConfig {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub width: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub height: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub zoom: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub remember_size: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub always_on_top: Option<bool>,
}

impl WindowConfig {
    fn is_empty(&self) -> bool {
        self == &Self::default()
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct HotkeysConfig {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub enabled: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub summon: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub paste: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub toggle_close: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub focus_existing: Option<bool>,
}

impl HotkeysConfig {
    fn is_empty(&self) -> bool {
        self == &Self::default()
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct TrayConfig {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub close_to_tray: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub launch_at_startup: Option<bool>,
}

impl TrayConfig {
    fn is_empty(&self) -> bool {
        self == &Self::default()
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct HistoryConfig {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub enabled: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_entries: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub retention_days: Option<u32>,
}

impl HistoryConfig {
    fn is_empty(&self) -> bool {
        self == &Self::default()
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct EngineConfig {
    #[serde(skip_serializing_if = "String::is_empty")]
    pub template: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(skip_serializing_if = "IndexMap::is_empty")]
    pub params: IndexMap<String, toml::Value>,
}

impl EngineConfig {
    pub fn new(template: impl Into<String>) -> Self {
        Self {
            template: template.into(),
            name: None,
            params: IndexMap::new(),
        }
    }
}

// ------------------------------------------------------------ 生效值结构

#[derive(Debug, Clone, PartialEq)]
pub struct EffectiveHotkeys {
    pub enabled: bool,
    pub summon: Option<String>,
    pub paste: Option<String>,
    pub toggle_close: bool,
    pub focus_existing: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct EffectiveFont {
    pub source: FontSource,
    pub path: Option<String>,
    /// 配置为 `embedded`（标准版）或 `custom` 但缺少路径时回退到 `auto`。
    pub fallback: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HistorySettings {
    pub enabled: bool,
    pub max_entries: u32,
    pub retention_days: u32,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct EffectiveWindow {
    pub width: u32,
    pub height: u32,
    pub zoom: f64,
    pub remember_size: bool,
    pub always_on_top: bool,
}

// ------------------------------------------------------------------ 访问器

impl Config {
    pub fn default_engine(&self) -> Option<&str> {
        self.general
            .default_engine
            .as_deref()
            .filter(|s| !s.is_empty())
    }

    pub fn target_lang(&self) -> String {
        match self.general.target_lang.as_deref() {
            None => "auto".to_string(),
            Some(v) => lang::normalize(v).unwrap_or_else(|| v.to_string()),
        }
    }

    pub fn default_lang(&self) -> String {
        self.general
            .default_lang
            .as_deref()
            .and_then(lang::normalize)
            .unwrap_or_else(|| "en".to_string())
    }

    pub fn timeout_secs(&self) -> u64 {
        self.general.timeout_secs.unwrap_or(15)
    }

    pub fn timeout(&self) -> Duration {
        Duration::from_secs(self.timeout_secs())
    }

    pub fn ui_lang(&self) -> &str {
        self.ui.lang.as_deref().unwrap_or("zh")
    }

    pub fn theme(&self) -> &str {
        self.ui.theme.as_deref().unwrap_or("light")
    }

    pub fn effective_window(&self) -> EffectiveWindow {
        EffectiveWindow {
            width: self.window.width.unwrap_or(560),
            height: self.window.height.unwrap_or(800),
            zoom: self.window.zoom.unwrap_or(1.0),
            remember_size: self.window.remember_size.unwrap_or(true),
            always_on_top: self.window.always_on_top.unwrap_or(false),
        }
    }

    pub fn effective_hotkeys(&self) -> EffectiveHotkeys {
        let summon = match self.hotkeys.summon.as_deref() {
            None => Some(DEFAULT_SUMMON_HOTKEY.to_string()),
            Some("") => None,
            Some(v) => Some(v.to_string()),
        };
        let paste = match self.hotkeys.paste.as_deref() {
            None => Some(DEFAULT_PASTE_HOTKEY.to_string()),
            Some("") => None,
            Some(v) => Some(v.to_string()),
        };
        EffectiveHotkeys {
            enabled: self.hotkeys.enabled.unwrap_or(true),
            summon,
            paste,
            toggle_close: self.hotkeys.toggle_close.unwrap_or(true),
            focus_existing: self.hotkeys.focus_existing.unwrap_or(true),
        }
    }

    pub fn close_to_tray(&self) -> bool {
        self.tray.close_to_tray.unwrap_or(true)
    }

    pub fn launch_at_startup(&self) -> bool {
        self.launch_at_startup_or(true)
    }

    /// 未显式配置时使用调用方给出的默认值；GUI 据此让安装版默认开启、便携版默认关闭。
    pub fn launch_at_startup_or(&self, default: bool) -> bool {
        self.tray.launch_at_startup.unwrap_or(default)
    }

    pub fn history_settings(&self) -> HistorySettings {
        HistorySettings {
            enabled: self.history.enabled.unwrap_or(true),
            max_entries: self.history.max_entries.unwrap_or(500),
            retention_days: self.history.retention_days.unwrap_or(90),
        }
    }

    pub fn effective_font(&self, variant: BuildVariant) -> EffectiveFont {
        let default_source = match variant {
            BuildVariant::Standard => FontSource::Auto,
            BuildVariant::Embedded => FontSource::Embedded,
        };
        let mut fallback = false;
        let source = match self.ui.font.source {
            None => default_source,
            Some(FontSource::Embedded) if variant == BuildVariant::Standard => {
                fallback = true;
                FontSource::Auto
            }
            Some(FontSource::Custom) => {
                let has_path = self
                    .ui
                    .font
                    .path
                    .as_deref()
                    .map(|p| !p.trim().is_empty())
                    .unwrap_or(false);
                if has_path {
                    FontSource::Custom
                } else {
                    fallback = true;
                    FontSource::Auto
                }
            }
            Some(other) => other,
        };
        let path = if source == FontSource::Custom {
            self.ui.font.path.clone()
        } else {
            None
        };
        EffectiveFont {
            source,
            path,
            fallback,
        }
    }

    pub fn font_scale(&self) -> u32 {
        self.ui.font.scale.unwrap_or(100)
    }

    pub fn result_card_height(&self) -> u32 {
        self.ui
            .result_card_height
            .unwrap_or(RESULT_CARD_HEIGHT_DEFAULT)
    }

    pub fn templates_table(&self) -> &IndexMap<String, toml::Value> {
        &self.templates
    }
}

// ------------------------------------------------------------------ 加载与校验

impl Config {
    /// 从默认路径（或 `TRANSGO_CONFIG`）加载。
    pub fn load() -> Result<Self> {
        let path = config_path()?;
        Self::load_from(&path)
    }

    /// 从指定路径加载；文件不存在时返回默认值。
    pub fn load_from(path: &Path) -> Result<Self> {
        let raw = match fs::read_to_string(path) {
            Ok(raw) => raw,
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(Self::default()),
            Err(err) => {
                return Err(Error::config(
                    format!("读取配置 {} 失败：{err}", path.display()),
                    format!("Failed to read config {}: {err}", path.display()),
                ))
            }
        };
        let config = Self::from_toml_str(&raw).map_err(|err| match err {
            Error::Config(msg) => Error::config(
                format!("配置文件 {}：{}", path.display(), msg.zh),
                format!("Config file {}: {}", path.display(), msg.en),
            ),
            other => other,
        })?;
        config.validate()?;
        Ok(config)
    }

    pub fn from_toml_str(raw: &str) -> Result<Self> {
        if raw.trim().is_empty() {
            return Ok(Self::default());
        }
        let config: Config = toml::from_str(raw).map_err(|err| {
            Error::config(
                format!("解析 TOML 失败：{err}"),
                format!("Failed to parse TOML: {err}"),
            )
        })?;
        config.validate()?;
        Ok(config)
    }

    pub fn to_toml_string(&self) -> Result<String> {
        self.validate()?;
        toml::to_string_pretty(self).map_err(|err| {
            Error::config(
                format!("序列化 TOML 失败：{err}"),
                format!("Failed to serialize TOML: {err}"),
            )
        })
    }

    /// 校验全部字段取值范围与枚举值。
    pub fn validate(&self) -> Result<()> {
        // general
        if let Some(target) = &self.general.target_lang {
            if lang::normalize(target).is_none() {
                return Err(Error::config(
                    format!("general.target_lang 取值非法：{target:?}"),
                    format!("Invalid value for general.target_lang: {target:?}"),
                ));
            }
        }
        if let Some(default_lang) = &self.general.default_lang {
            match lang::normalize(default_lang).as_deref() {
                Some("zh") | Some("en") => {}
                _ => {
                    return Err(Error::config(
                        format!("general.default_lang 只支持 zh 或 en，当前为 {default_lang:?}"),
                        format!(
                            "general.default_lang only supports zh or en, got {default_lang:?}"
                        ),
                    ))
                }
            }
        }
        if let Some(timeout) = self.general.timeout_secs {
            if !(1..=120).contains(&timeout) {
                return Err(Error::config(
                    "general.timeout_secs 必须在 1–120 秒之间",
                    "general.timeout_secs must be between 1 and 120 seconds",
                ));
            }
        }

        // ui
        if let Some(value) = &self.ui.lang {
            if !matches!(value.as_str(), "zh" | "en" | "system") {
                return Err(Error::config(
                    format!("ui.lang 只支持 zh / en / system，当前为 {value:?}"),
                    format!("ui.lang only supports zh / en / system, got {value:?}"),
                ));
            }
        }
        if let Some(value) = &self.ui.theme {
            if !matches!(value.as_str(), "light" | "dark" | "system") {
                return Err(Error::config(
                    format!("ui.theme 只支持 light / dark / system，当前为 {value:?}"),
                    format!("ui.theme only supports light / dark / system, got {value:?}"),
                ));
            }
        }
        if let Some(scale) = self.ui.font.scale {
            if !(80..=150).contains(&scale) {
                return Err(Error::config(
                    "ui.font.scale 必须在 80–150 之间",
                    "ui.font.scale must be between 80 and 150",
                ));
            }
        }
        if let Some(height) = self.ui.result_card_height {
            if !(RESULT_CARD_HEIGHT_MIN..=RESULT_CARD_HEIGHT_MAX).contains(&height) {
                return Err(Error::config(
                    format!(
                        "ui.result_card_height 必须在 {RESULT_CARD_HEIGHT_MIN}–{RESULT_CARD_HEIGHT_MAX} 之间"
                    ),
                    format!(
                        "ui.result_card_height must be between {RESULT_CARD_HEIGHT_MIN} and {RESULT_CARD_HEIGHT_MAX}"
                    ),
                ));
            }
        }

        // window
        if let Some(width) = self.window.width {
            if !(340..=900).contains(&width) {
                return Err(Error::config(
                    "window.width 必须在 340–900 之间",
                    "window.width must be between 340 and 900",
                ));
            }
        }
        if let Some(height) = self.window.height {
            if !(480..=1000).contains(&height) {
                return Err(Error::config(
                    "window.height 必须在 480–1000 之间",
                    "window.height must be between 480 and 1000",
                ));
            }
        }
        if let Some(zoom) = self.window.zoom {
            let allowed = [0.9, 1.0, 1.1, 1.25, 1.5];
            if !allowed.iter().any(|z| (z - zoom).abs() < 1e-9) {
                return Err(Error::config(
                    format!("window.zoom 只支持 0.9 / 1.0 / 1.1 / 1.25 / 1.5，当前为 {zoom}"),
                    format!("window.zoom only supports 0.9 / 1.0 / 1.1 / 1.25 / 1.5, got {zoom}"),
                ));
            }
        }

        // hotkeys
        for (field, value) in [
            ("hotkeys.summon", &self.hotkeys.summon),
            ("hotkeys.paste", &self.hotkeys.paste),
        ] {
            if let Some(value) = value {
                if !value.is_empty() {
                    validate_hotkey_combination_text(value).map_err(|msg| {
                        Error::config(
                            format!("{field} 格式非法：{}（当前 {value:?}）", msg.zh),
                            format!("Invalid {field}: {} (current {value:?})", msg.en),
                        )
                    })?;
                }
            }
        }

        // history
        if let Some(max_entries) = self.history.max_entries {
            if max_entries < 10 {
                return Err(Error::config(
                    "history.max_entries 不能小于 10",
                    "history.max_entries cannot be less than 10",
                ));
            }
        }
        if let Some(days) = self.history.retention_days {
            if days < 1 {
                return Err(Error::config(
                    "history.retention_days 不能小于 1",
                    "history.retention_days cannot be less than 1",
                ));
            }
        }

        // engines / templates
        for (id, engine) in &self.engines {
            if !is_valid_engine_id(id) {
                return Err(Error::config(
                    format!("引擎 id 非法：{id:?}（需匹配 [a-z0-9][a-z0-9_-]*）"),
                    format!("Invalid engine id {id:?} (must match [a-z0-9][a-z0-9_-]*)"),
                ));
            }
            if engine.template.trim().is_empty() {
                return Err(Error::config(
                    format!("引擎 {id:?} 缺少 template 字段"),
                    format!("Engine {id:?} is missing the template field"),
                ));
            }
            if matches!(engine.name.as_deref(), Some(name) if name.trim().is_empty()) {
                return Err(Error::config(
                    format!("引擎 {id:?} 的 name 不能为空字符串"),
                    format!("Engine {id:?} name cannot be empty"),
                ));
            }
        }
        for (id, value) in &self.templates {
            if !is_valid_engine_id(id) {
                return Err(Error::config(
                    format!("模板 id 非法：{id:?}（需匹配 [a-z0-9][a-z0-9_-]*）"),
                    format!("Invalid template id {id:?} (must match [a-z0-9][a-z0-9_-]*)"),
                ));
            }
            if !value.is_table() {
                return Err(Error::config(
                    format!("模板 {id:?} 必须是 TOML 表（[templates.{id}]）"),
                    format!("Template {id:?} must be a TOML table ([templates.{id}])"),
                ));
            }
        }
        Ok(())
    }

    /// 从默认路径保存（原子写入 + 权限收紧）。
    pub fn save(&self) -> Result<()> {
        let path = config_path()?;
        self.save_to(&path)
    }

    /// 保存到指定路径。
    pub fn save_to(&self, path: &Path) -> Result<()> {
        self.validate()?;
        let content = self.to_toml_string()?;
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                create_dir_all_private(parent)?;
            }
        }
        let tmp = temp_path_for(path);
        fs::write(&tmp, content.as_bytes())?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&tmp, fs::Permissions::from_mode(0o600))?;
        }
        if let Err(first) = fs::rename(&tmp, path) {
            // Windows 上目标已存在时 rename 会失败，移除后重试一次。
            let _ = fs::remove_file(path);
            if let Err(second) = fs::rename(&tmp, path) {
                let _ = fs::remove_file(&tmp);
                return Err(Error::io(
                    format!("写入配置 {} 失败：{first} / {second}", path.display()),
                    format!(
                        "Failed to write config {}: {first} / {second}",
                        path.display()
                    ),
                ));
            }
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = fs::set_permissions(path, fs::Permissions::from_mode(0o600));
        }
        Ok(())
    }
}

fn temp_path_for(path: &Path) -> PathBuf {
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| CONFIG_FILE_NAME.to_string());
    path.with_file_name(format!(".{name}.{}.tmp", std::process::id()))
}

fn create_dir_all_private(path: &Path) -> Result<()> {
    if path.exists() {
        return Ok(());
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        let mut builder = fs::DirBuilder::new();
        builder.recursive(true).mode(0o700);
        builder.create(path)?;
    }
    #[cfg(not(unix))]
    {
        fs::create_dir_all(path)?;
    }
    Ok(())
}

pub fn is_valid_engine_id(id: &str) -> bool {
    let mut chars = id.chars();
    match chars.next() {
        Some(c) if c.is_ascii_lowercase() || c.is_ascii_digit() => {}
        _ => return false,
    }
    chars.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_' || c == '-')
}

/// 校验一组快捷键字符串（如 `Ctrl+Alt+T`）；返回中文错误文本以兼容既有调用。
pub fn validate_hotkey_combination(value: &str) -> std::result::Result<(), String> {
    validate_hotkey_combination_text(value).map_err(|msg| msg.zh)
}

/// 校验一组快捷键字符串并返回双语错误文本。
pub fn validate_hotkey_combination_text(
    value: &str,
) -> std::result::Result<(), crate::error::ErrorText> {
    use crate::error::ErrorText;
    let parts: Vec<&str> = value.split('+').map(str::trim).collect();
    if parts.is_empty() || parts.iter().any(|p| p.is_empty()) {
        return Err(ErrorText::new(
            "组合键不能包含空段",
            "Hotkey cannot contain an empty part",
        ));
    }
    let mut modifier_count = 0;
    let mut key_count = 0;
    for part in &parts {
        let lower = part.to_ascii_lowercase();
        match lower.as_str() {
            "ctrl" | "control" | "alt" | "shift" | "meta" | "super" | "win" => {
                modifier_count += 1;
            }
            _ => {
                key_count += 1;
                if key_count > 1 {
                    return Err(ErrorText::new(
                        "只能包含一个主键",
                        "Hotkey can contain only one main key",
                    ));
                }
                if !is_valid_hotkey_key(&lower) {
                    return Err(ErrorText::new(
                        format!("无法识别的主键 {part:?}"),
                        format!("Unrecognized main key {part:?}"),
                    ));
                }
            }
        }
    }
    if modifier_count == 0 {
        return Err(ErrorText::new(
            "至少需要一个修饰键（Ctrl/Alt/Shift/Meta）",
            "At least one modifier (Ctrl/Alt/Shift/Meta) is required",
        ));
    }
    if key_count != 1 {
        return Err(ErrorText::new("缺少主键", "Missing main key"));
    }
    Ok(())
}

fn is_valid_hotkey_key(key: &str) -> bool {
    if key.chars().count() == 1 && key.chars().all(|c| c.is_ascii_alphanumeric()) {
        return true;
    }
    if let Some(num) = key.strip_prefix('f') {
        if let Ok(n) = num.parse::<u8>() {
            return (1..=24).contains(&n);
        }
    }
    matches!(
        key,
        "space"
            | "tab"
            | "enter"
            | "escape"
            | "esc"
            | "backspace"
            | "delete"
            | "insert"
            | "home"
            | "end"
            | "pageup"
            | "pagedown"
            | "up"
            | "down"
            | "left"
            | "right"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_config_values() {
        let cfg = Config::default();
        assert_eq!(cfg.target_lang(), "auto");
        assert_eq!(cfg.default_lang(), "en");
        assert_eq!(cfg.timeout_secs(), 15);
        assert_eq!(cfg.ui_lang(), "zh");
        assert_eq!(cfg.theme(), "light");
        assert_eq!(cfg.font_scale(), 100);
        assert_eq!(cfg.result_card_height(), RESULT_CARD_HEIGHT_DEFAULT);
        let w = cfg.effective_window();
        assert_eq!((w.width, w.height, w.zoom), (560, 800, 1.0));
        assert!(w.remember_size);
        assert!(!w.always_on_top);
        let h = cfg.effective_hotkeys();
        assert!(h.enabled);
        assert_eq!(h.summon.as_deref(), Some("Ctrl+Alt+T"));
        assert_eq!(h.paste.as_deref(), Some("Ctrl+Alt+V"));
        assert!(h.toggle_close);
        assert!(h.focus_existing);
        assert!(cfg.close_to_tray());
        assert!(cfg.launch_at_startup());
        assert!(cfg.launch_at_startup_or(true));
        assert!(!cfg.launch_at_startup_or(false));
        let hs = cfg.history_settings();
        assert_eq!(
            (hs.enabled, hs.max_entries, hs.retention_days),
            (true, 500, 90)
        );
    }

    #[test]
    fn launch_at_startup_default_depends_on_package() {
        let mut cfg = Config::default();
        assert!(cfg.launch_at_startup_or(true));
        assert!(!cfg.launch_at_startup_or(false));
        cfg.tray.launch_at_startup = Some(true);
        assert!(cfg.launch_at_startup_or(false));
        cfg.tray.launch_at_startup = Some(false);
        assert!(!cfg.launch_at_startup_or(true));
    }

    #[test]
    fn hotkey_semantics_none_default_empty_disabled() {
        let mut cfg = Config::default();
        cfg.hotkeys.summon = Some(String::new());
        cfg.hotkeys.paste = Some("Ctrl+Shift+V".to_string());
        let h = cfg.effective_hotkeys();
        assert_eq!(h.summon, None);
        assert_eq!(h.paste.as_deref(), Some("Ctrl+Shift+V"));
    }

    #[test]
    fn sparse_serialization_skips_defaults_and_empty() {
        let cfg = Config {
            general: GeneralConfig {
                default_lang: Some("zh".to_string()),
                ..Default::default()
            },
            window: WindowConfig {
                width: Some(640),
                ..Default::default()
            },
            ..Default::default()
        };
        let text = cfg.to_toml_string().unwrap();
        assert!(text.contains("[general]"));
        assert!(text.contains("default_lang = \"zh\""));
        assert!(text.contains("[window]"));
        assert!(text.contains("width = 640"));
        assert!(!text.contains("target_lang"));
        assert!(!text.contains("[hotkeys]"));
        assert!(!text.contains("[engines"));
        assert!(!text.contains("[ui"));
    }

    #[test]
    fn parses_examples_and_templates() {
        let raw = r#"
[general]
default_lang = "zh"
timeout_secs = 20

[ui]
theme = "system"

[ui.font]
source = "custom"
path = "~/fonts/a.otf"
scale = 110

[window]
width = 620
height = 840
zoom = 1.25

[hotkeys]
paste = ""

[history]
max_entries = 1000

[templates.deepl]
schema = 1
id = "deepl"
name = "DeepL"
[templates.deepl.params.api_key]
label = "API Key"
type = "secret"
required = true

[engines.deepl]
template = "deepl"
[engines.deepl.params]
api_key = "secret-value"

[engines.openai]
template = "openai"
[engines.openai.params]
api_key = "sk-test"
base_url = "https://api.openai.com/v1"
"#;
        let cfg = Config::from_toml_str(raw).unwrap();
        assert_eq!(cfg.default_lang(), "zh");
        assert_eq!(cfg.timeout_secs(), 20);
        assert_eq!(cfg.theme(), "system");
        let font = cfg.effective_font(BuildVariant::Standard);
        assert_eq!(font.source, FontSource::Custom);
        assert_eq!(font.path.as_deref(), Some("~/fonts/a.otf"));
        assert!(!font.fallback);
        assert_eq!(cfg.effective_window().zoom, 1.25);
        assert_eq!(
            cfg.effective_hotkeys().summon.as_deref(),
            Some("Ctrl+Alt+T")
        );
        assert_eq!(cfg.effective_hotkeys().paste, None);
        assert_eq!(cfg.history_settings().max_entries, 1000);
        assert!(cfg.templates.contains_key("deepl"));
        assert_eq!(cfg.engines.len(), 2);
        let ids: Vec<&String> = cfg.engines.keys().collect();
        assert_eq!(ids, ["deepl", "openai"]);
        // 往返序列化保持稀疏
        let out = cfg.to_toml_string().unwrap();
        assert!(out.contains("paste = \"\""));
        let cfg2 = Config::from_toml_str(&out).unwrap();
        assert_eq!(cfg, cfg2);
    }

    #[test]
    fn rejects_invalid_values() {
        assert!(Config::from_toml_str("[window]\nwidth = 10\n").is_err());
        assert!(Config::from_toml_str("[window]\nzoom = 2.0\n").is_err());
        assert!(Config::from_toml_str("[ui]\ntheme = \"blue\"\n").is_err());
        assert!(Config::from_toml_str("[ui]\nresult_card_height = 199\n").is_err());
        assert!(Config::from_toml_str("[ui]\nresult_card_height = 601\n").is_err());
        let cfg = Config::from_toml_str("[ui]\nresult_card_height = 360\n").unwrap();
        assert_eq!(cfg.result_card_height(), 360);
        assert!(Config::from_toml_str("[general]\ndefault_lang = \"ja\"\n").is_err());
        assert!(Config::from_toml_str("[general]\ntimeout_secs = 0\n").is_err());
        assert!(Config::from_toml_str("[history]\nmax_entries = 2\n").is_err());
        assert!(Config::from_toml_str("[hotkeys]\nsummon = \"Ctrl\"\n").is_err());
        assert!(Config::from_toml_str("[hotkeys]\nsummon = \"Ctrl+Alt+Shift\"\n").is_err());
        assert!(Config::from_toml_str("[engines.BadId]\ntemplate = \"openai\"\n").is_err());
        assert!(Config::from_toml_str("[engines.ok]\nname = \"x\"\n").is_err());
        assert!(
            Config::from_toml_str("[templates.x]\nschema = 1\n[templates.Bad]\nv = 1\n").is_err()
        );
        // default_lang alias accepted
        let cfg = Config::from_toml_str("[general]\ndefault_lang = \"zh-CN\"\n").unwrap();
        assert_eq!(cfg.default_lang(), "zh");
    }

    #[test]
    fn font_variants_and_fallback() {
        let cfg = Config {
            ui: UiConfig {
                font: FontConfig {
                    source: Some(FontSource::Embedded),
                    ..Default::default()
                },
                ..Default::default()
            },
            ..Default::default()
        };
        assert_eq!(
            cfg.effective_font(BuildVariant::Embedded).source,
            FontSource::Embedded
        );
        let standard = cfg.effective_font(BuildVariant::Standard);
        assert_eq!(standard.source, FontSource::Auto);
        assert!(standard.fallback);

        let mut no_path = Config::default();
        no_path.ui.font.source = Some(FontSource::Custom);
        let eff = no_path.effective_font(BuildVariant::Standard);
        assert_eq!(eff.source, FontSource::Auto);
        assert!(eff.fallback);
    }

    #[test]
    fn save_roundtrip_and_permissions() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("nested").join("config.toml");
        let mut cfg = Config::default();
        cfg.general.default_lang = Some("zh".to_string());
        cfg.engines.insert(
            "openai".to_string(),
            EngineConfig {
                template: "openai".to_string(),
                name: None,
                params: [(
                    "api_key".to_string(),
                    toml::Value::String("sk-test".to_string()),
                )]
                .into_iter()
                .collect(),
            },
        );
        cfg.save_to(&path).unwrap();
        assert!(path.exists());
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = fs::metadata(&path).unwrap().permissions().mode() & 0o777;
            assert_eq!(mode, 0o600);
        }
        let loaded = Config::load_from(&path).unwrap();
        assert_eq!(loaded, cfg);
    }

    #[test]
    fn load_missing_file_is_default_and_empty_is_default() {
        let dir = tempfile::tempdir().unwrap();
        let missing = dir.path().join("missing.toml");
        assert_eq!(Config::load_from(&missing).unwrap(), Config::default());
        let empty = dir.path().join("empty.toml");
        fs::write(&empty, "  \n").unwrap();
        assert_eq!(Config::load_from(&empty).unwrap(), Config::default());
    }

    #[test]
    fn env_override_changes_config_path() {
        let old = std::env::var_os("TRANSGO_CONFIG");
        let custom = PathBuf::from("/tmp/somewhere/custom.toml");
        std::env::set_var("TRANSGO_CONFIG", &custom);
        assert_eq!(config_path().unwrap(), custom);
        match old {
            Some(v) => std::env::set_var("TRANSGO_CONFIG", v),
            None => std::env::remove_var("TRANSGO_CONFIG"),
        }
    }

    #[test]
    fn hotkey_validator_cases() {
        assert!(validate_hotkey_combination("Ctrl+Alt+T").is_ok());
        assert!(validate_hotkey_combination("Alt+F12").is_ok());
        assert!(validate_hotkey_combination("Meta+Shift+Space").is_ok());
        assert!(validate_hotkey_combination("Ctrl+Alt").is_err());
        assert!(validate_hotkey_combination("Ctrl+A+B").is_err());
        assert!(validate_hotkey_combination("F5").is_err());
        assert!(validate_hotkey_combination("Ctrl+??").is_err());
    }
}

#[cfg(test)]
mod localization_tests {
    use super::*;
    use crate::error::ErrorLang;

    #[test]
    fn config_validation_errors_have_english_messages() {
        let err = Config::from_toml_str("[window]\nwidth = 10\n").unwrap_err();
        let en = err.localized(ErrorLang::En);
        assert!(
            en.contains("window.width must be between 340 and 900"),
            "{en}"
        );
        let zh = err.localized(ErrorLang::Zh);
        assert!(zh.contains("window.width 必须在 340–900 之间"), "{zh}");

        let hotkey = validate_hotkey_combination_text("Ctrl+A+B").unwrap_err();
        assert_eq!(hotkey.zh, "只能包含一个主键");
        assert_eq!(hotkey.en, "Hotkey can contain only one main key");
    }
}

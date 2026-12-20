//! GUI 中英文案切换。

use transgo_core::config::Config;
use transgo_core::error::ErrorLang;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lang {
    Zh,
    En,
}

impl Lang {
    pub fn core_error_lang(self) -> ErrorLang {
        match self {
            Lang::Zh => ErrorLang::Zh,
            Lang::En => ErrorLang::En,
        }
    }

    pub fn from_config(config: &Config) -> Self {
        match config.ui.lang.as_deref().unwrap_or("zh") {
            "en" => Lang::En,
            "zh" => Lang::Zh,
            "system" => system_lang(),
            _ => Lang::Zh,
        }
    }
}

pub fn system_lang() -> Lang {
    for key in ["LC_ALL", "LC_MESSAGES", "LANG"] {
        if let Ok(value) = std::env::var(key) {
            let lower = value.to_ascii_lowercase();
            if lower.starts_with("zh") {
                return Lang::Zh;
            }
            if lower.starts_with("en") {
                return Lang::En;
            }
            if !value.is_empty() {
                break;
            }
        }
    }
    Lang::Zh
}

pub fn tr(lang: Lang, zh: &'static str, en: &'static str) -> &'static str {
    match lang {
        Lang::Zh => zh,
        Lang::En => en,
    }
}

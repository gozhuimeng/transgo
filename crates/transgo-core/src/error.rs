//! 统一错误类型与退出码映射。
//!
//! 核心库同时保存中文与英文错误详情：`Display` 默认输出中文以保持兼容，
//! CLI/GUI 按当前界面语言调用 [`Error::localized`] 获取对应语言文本。

use std::fmt;

use thiserror::Error;

pub type Result<T> = std::result::Result<T, Error>;

/// 核心库输出错误时使用的语言。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ErrorLang {
    Zh,
    En,
}

/// 双语错误/提示文本；`Display` 默认输出中文。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ErrorText {
    pub zh: String,
    pub en: String,
}

impl ErrorText {
    pub fn new(zh: impl Into<String>, en: impl Into<String>) -> Self {
        Self {
            zh: zh.into(),
            en: en.into(),
        }
    }

    pub fn text(&self, lang: ErrorLang) -> &str {
        match lang {
            ErrorLang::Zh => &self.zh,
            ErrorLang::En => &self.en,
        }
    }
}

impl fmt::Display for ErrorText {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.zh)
    }
}

#[derive(Debug, Error)]
pub enum Error {
    /// 配置或用法错误（退出码 2）。
    #[error("配置错误：{0}")]
    Config(ErrorText),

    /// 模板/表达式错误（退出码 2）。
    #[error("模板错误：{0}")]
    Template(ErrorText),

    /// 网络或本地 IO 错误（退出码 1）。
    #[error("IO 错误：{0}")]
    Io(ErrorText),

    /// 网络错误（退出码 1）。
    #[error("网络错误：{0}")]
    Network(ErrorText),

    /// 远端接口错误（退出码 3）。
    #[error("远端接口错误：{0}")]
    Remote(ErrorText),

    /// 语向不支持（退出码 3）。
    #[error("不支持的语向：{0}")]
    Unsupported(ErrorText),

    /// 历史记录存储错误（退出码 1）。
    #[error("历史记录错误：{0}")]
    History(ErrorText),
}

impl Error {
    pub fn config(zh: impl Into<String>, en: impl Into<String>) -> Self {
        Self::Config(ErrorText::new(zh, en))
    }

    pub fn template(zh: impl Into<String>, en: impl Into<String>) -> Self {
        Self::Template(ErrorText::new(zh, en))
    }

    pub fn io(zh: impl Into<String>, en: impl Into<String>) -> Self {
        Self::Io(ErrorText::new(zh, en))
    }

    pub fn network(zh: impl Into<String>, en: impl Into<String>) -> Self {
        Self::Network(ErrorText::new(zh, en))
    }

    pub fn remote(zh: impl Into<String>, en: impl Into<String>) -> Self {
        Self::Remote(ErrorText::new(zh, en))
    }

    pub fn unsupported(zh: impl Into<String>, en: impl Into<String>) -> Self {
        Self::Unsupported(ErrorText::new(zh, en))
    }

    pub fn history(zh: impl Into<String>, en: impl Into<String>) -> Self {
        Self::History(ErrorText::new(zh, en))
    }

    /// 按指定语言输出完整错误文本（含类别前缀）。
    pub fn localized(&self, lang: ErrorLang) -> String {
        let (zh_prefix, en_prefix, text) = match self {
            Error::Config(text) => ("配置错误", "Config error", text),
            Error::Template(text) => ("模板错误", "Template error", text),
            Error::Io(text) => ("IO 错误", "IO error", text),
            Error::Network(text) => ("网络错误", "Network error", text),
            Error::Remote(text) => ("远端接口错误", "Remote API error", text),
            Error::Unsupported(text) => ("不支持的语向", "Unsupported language pair", text),
            Error::History(text) => ("历史记录错误", "History error", text),
        };
        match lang {
            ErrorLang::Zh => format!("{zh_prefix}：{}", text.zh),
            ErrorLang::En => format!("{en_prefix}: {}", text.en),
        }
    }

    /// CLI 进程退出码约定：0 成功；1 网络/IO；2 配置或用法；3 远端接口或语向不支持。
    pub fn exit_code(&self) -> u8 {
        match self {
            Error::Config(_) | Error::Template(_) => 2,
            Error::Io(_) | Error::Network(_) | Error::History(_) => 1,
            Error::Remote(_) | Error::Unsupported(_) => 3,
        }
    }
}

impl From<std::io::Error> for Error {
    fn from(err: std::io::Error) -> Self {
        let text = err.to_string();
        Error::io(text.clone(), text)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn localized_error_outputs_both_languages_preserving_default_chinese() {
        let err = Error::config("配置项非法", "Invalid config entry");
        assert_eq!(format!("{err}"), "配置错误：配置项非法");
        assert_eq!(err.localized(ErrorLang::Zh), "配置错误：配置项非法");
        assert_eq!(
            err.localized(ErrorLang::En),
            "Config error: Invalid config entry"
        );

        let remote = Error::remote("接口失败", "API failed");
        assert_eq!(
            remote.localized(ErrorLang::En),
            "Remote API error: API failed"
        );
        assert_eq!(remote.exit_code(), 3);

        let text = ErrorText::new("中文", "English");
        assert_eq!(text.text(ErrorLang::Zh), "中文");
        assert_eq!(text.text(ErrorLang::En), "English");
    }
}

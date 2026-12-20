//! transgo 核心库：配置、语言判定、Provider 模板引擎、翻译调度、历史记录与更新检查。

pub mod config;
pub mod detect;
pub mod engine;
pub mod error;
pub mod history;
pub mod lang;
pub mod template;
pub mod translate;
pub mod transport;
pub mod types;
pub mod update;

pub use config::Config;
pub use error::{Error, ErrorLang, ErrorText, Result};
pub use translate::Translator;
pub use types::{Request, Translation};

pub const VERSION: &str = env!("CARGO_PKG_VERSION");

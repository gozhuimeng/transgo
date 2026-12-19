//! 统一错误类型与退出码映射。

use thiserror::Error;

pub type Result<T> = std::result::Result<T, Error>;

#[derive(Debug, Error)]
pub enum Error {
    /// 配置或用法错误（退出码 2）。
    #[error("配置错误：{0}")]
    Config(String),

    /// 模板/表达式错误（退出码 2）。
    #[error("模板错误：{0}")]
    Template(String),

    /// 网络或本地 IO 错误（退出码 1）。
    #[error("IO 错误：{0}")]
    Io(String),

    /// 网络错误（退出码 1）。
    #[error("网络错误：{0}")]
    Network(String),

    /// 远端接口错误（退出码 3）。
    #[error("远端接口错误：{0}")]
    Remote(String),

    /// 语向不支持（退出码 3）。
    #[error("不支持的语向：{0}")]
    Unsupported(String),

    /// 历史记录存储错误（退出码 1）。
    #[error("历史记录错误：{0}")]
    History(String),
}

impl Error {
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
        Error::Io(err.to_string())
    }
}

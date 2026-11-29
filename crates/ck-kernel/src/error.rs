//! 内核错误统一类型。

use thiserror::Error;

#[derive(Debug, Error)]
pub enum KernelError {
    #[error("db error: {0}")]
    Db(String),

    #[error("config error: {0}")]
    Config(String),

    #[error("unknown module: {0}")]
    UnknownModule(String),

    /// R5：模块 SQL 里出现别人的表前缀
    #[error("module \"{module}\" may not touch tables with prefix \"{prefix}\"")]
    ForeignTable { module: String, prefix: String },

    /// R6：模块试图写保留键空间
    #[error("module \"{0}\" may not write reserved key-space")]
    ReservedKeySpace(String),

    #[error("module error: {0}")]
    Module(String),
}

impl From<rusqlite::Error> for KernelError {
    fn from(e: rusqlite::Error) -> Self {
        KernelError::Db(e.to_string())
    }
}

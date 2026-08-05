use thiserror::Error;

/// Errors produced while opening or navigating a JSON document.
#[derive(Debug, Error)]
pub enum EngineError {
    #[error("io error: {0}")]
    Io(#[from] std::io::Error),
    #[error("json parse error: {0}")]
    Json(#[from] serde_json::Error),
    #[error("invalid utf-8: {0}")]
    Utf8(#[from] std::str::Utf8Error),
    #[error("regex error: {0}")]
    Regex(String),
    #[error("invalid node range")]
    InvalidNode,
    #[error("the file is empty")]
    EmptyDocument,
    #[error("value is too large to return ({size} bytes, limit {limit})")]
    ValueTooLarge { size: usize, limit: usize },
    #[error(
        "the file contains more than one JSON document (newline-delimited JSON \
         is not supported yet); only the first would be shown, so it was not opened"
    )]
    TrailingContent,
}

pub type Result<T> = std::result::Result<T, EngineError>;

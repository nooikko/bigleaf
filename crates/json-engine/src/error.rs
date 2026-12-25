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
    #[error("the file is not valid JSON, or it ends before the document does")]
    Malformed,
    #[error("the file is empty")]
    EmptyDocument,
    #[error("value is too large to return ({size} bytes, limit {limit})")]
    ValueTooLarge { size: usize, limit: usize },
    #[error(
        "the file contains more than one JSON document; if it is newline-delimited \
         JSON, give it a .jsonl or .ndjson extension and open it again"
    )]
    TrailingContent,
}

pub type Result<T> = std::result::Result<T, EngineError>;

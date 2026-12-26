#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error(transparent)]
    Json(#[from] serde_json::Error),

    #[error(transparent)]
    Io(#[from] std::io::Error),

    #[error("invalid handshake: {0}")]
    Handshake(&'static str),

    #[error("protocol error: {0}")]
    Protocol(&'static str),

    #[error("invalid UTF-8")]
    Utf8(#[from] std::string::FromUtf8Error),

    #[error("message too large")]
    TooLarge,

    #[error("connection closed")]
    Closed,
}

pub type Result<T> = std::result::Result<T, Error>;

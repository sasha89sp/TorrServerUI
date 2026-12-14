use thiserror::Error;

/// Unified error type for all layers of `asrx-p2p`.
#[derive(Debug, Error)]
pub enum P2pError {
    #[error("storage error: {0}")]
    Storage(String),

    #[error("sqlite error: {0}")]
    Sqlite(#[from] rusqlite::Error),

    #[error("crypto error: {0}")]
    Crypto(String),

    #[error("quorum verification failed: {0}")]
    QuorumFailed(String),

    #[error("serialization error: {0}")]
    Codec(String),

    #[error("io error: {0}")]
    Io(#[from] std::io::Error),

    #[error("network disabled or unavailable: {0}")]
    NetworkUnavailable(String),

    #[error("policy blocked: {0}")]
    PolicyBlocked(String),

    #[error("invalid argument: {0}")]
    InvalidInput(String),

    #[error("not found: {0}")]
    NotFound(String),
}

pub type P2pResult<T> = Result<T, P2pError>;

use thiserror::Error;

#[derive(Debug, Error)]
pub enum CoreError {
    #[error("connection failed: {0}")]
    Connect(String),
    #[error("authentication failed")]
    AuthFailed,
    #[error("ssh error: {0}")]
    Ssh(#[from] russh::Error),
    #[error("session closed")]
    Closed,
}

pub type Result<T> = std::result::Result<T, CoreError>;

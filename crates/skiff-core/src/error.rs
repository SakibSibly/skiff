use thiserror::Error;

/// All errors produced by skiff-core. The Tauri adapter maps these to
/// `AppError { code, message }` using [`CoreError::code`].
#[derive(Debug, Error)]
pub enum CoreError {
    #[error("could not resolve host \"{0}\"")]
    Dns(String),
    #[error("connection refused by {0}")]
    ConnectionRefused(String),
    #[error("connection to {0} timed out")]
    Timeout(String),
    #[error("connection failed: {0}")]
    Connect(String),
    #[error("authentication failed (check username and credentials)")]
    AuthFailed,
    #[error("a password is required")]
    PasswordRequired,
    #[error("the private key is encrypted: a passphrase is required")]
    PassphraseRequired,
    #[error("could not decrypt the private key (wrong passphrase?)")]
    BadPassphrase,
    #[error("could not load private key: {0}")]
    BadKey(String),
    #[error("no SSH agent available: {0}")]
    AgentUnavailable(String),
    #[error("the SSH agent holds no usable identities")]
    AgentEmpty,
    #[error("host key was rejected")]
    HostKeyRejected,
    #[error("host key for {host} CHANGED (known_hosts line {line}); connection refused")]
    HostKeyChanged { host: String, line: usize },
    #[error("known_hosts error: {0}")]
    KnownHosts(String),
    #[error("keyring error: {0}")]
    Keyring(String),
    #[error("ssh error: {0}")]
    Ssh(#[from] russh::Error),
    #[error("io error: {0}")]
    Io(#[from] std::io::Error),
    #[error("database error: {0}")]
    Database(String),
    #[error("invalid input: {0}")]
    Invalid(String),
    #[error("not found: {0}")]
    NotFound(String),
    #[error("sftp error: {0}")]
    Sftp(String),
    #[error("{0} already exists")]
    Exists(String),
    #[error("cancelled")]
    Cancelled,
    #[error("session closed")]
    Closed,
}

impl CoreError {
    /// Stable machine-readable code for the UI.
    pub fn code(&self) -> &'static str {
        match self {
            Self::Dns(_) => "dns",
            Self::ConnectionRefused(_) => "connection_refused",
            Self::Timeout(_) => "timeout",
            Self::Connect(_) => "connect",
            Self::AuthFailed => "auth_failed",
            Self::PasswordRequired => "password_required",
            Self::PassphraseRequired => "passphrase_required",
            Self::BadPassphrase => "bad_passphrase",
            Self::BadKey(_) => "bad_key",
            Self::AgentUnavailable(_) => "agent_unavailable",
            Self::AgentEmpty => "agent_empty",
            Self::HostKeyRejected => "hostkey_rejected",
            Self::HostKeyChanged { .. } => "hostkey_changed",
            Self::KnownHosts(_) => "known_hosts",
            Self::Keyring(_) => "keyring",
            Self::Ssh(_) => "ssh",
            Self::Io(_) => "io",
            Self::Database(_) => "database",
            Self::Invalid(_) => "invalid",
            Self::NotFound(_) => "not_found",
            Self::Sftp(_) => "sftp",
            Self::Exists(_) => "exists",
            Self::Cancelled => "cancelled",
            Self::Closed => "closed",
        }
    }
}

pub type Result<T> = std::result::Result<T, CoreError>;

impl From<russh_sftp::client::error::Error> for CoreError {
    fn from(e: russh_sftp::client::error::Error) -> Self {
        CoreError::Sftp(e.to_string())
    }
}

use thiserror::Error;

#[derive(Error, Debug)]
pub enum Error {
    #[error("IO error: {0}")]
    Io(#[from] std::io::Error),

    #[error("Configuration error: {0}")]
    Config(String),

    #[error("Storage error: {0}")]
    Storage(String),

    #[error("Coordination error: {0}")]
    Coordination(String),

    #[error("Log error: {0}")]
    Log(String),

    #[error("KV error: {0}")]
    Kv(String),

    #[error("Serialization error: {0}")]
    Serialization(String),

    #[error("CRC validation failed")]
    CrcValidation,

    #[error("Record not found")]
    RecordNotFound,

    #[error("Partition not found: {0}")]
    PartitionNotFound(String),

    #[error("Lease not found: {0}")]
    LeaseNotFound(String),

    #[error("Lease expired: {0}")]
    LeaseExpired(String),

    #[error("Compare and swap failed")]
    CasFailed,

    #[error("Raft error: {0}")]
    Raft(String),
}

pub type Result<T> = std::result::Result<T, Error>;

impl From<serde_json::Error> for Error {
    fn from(e: serde_json::Error) -> Self {
        Error::Serialization(e.to_string())
    }
}

impl From<serde_yaml::Error> for Error {
    fn from(e: serde_yaml::Error) -> Self {
        Error::Config(e.to_string())
    }
}


#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("{0}")]
    Io(#[from] std::io::Error),
    /// The file is not an Alembic archive, or is damaged.
    #[error("not a valid Alembic archive: {0}")]
    Format(String),
    /// What the writer cannot put in a file.
    #[error("cannot write the archive: {0}")]
    Unsupported(String),
}

pub type Result<T> = std::result::Result<T, Error>;

pub(crate) fn format<T>(reason: impl Into<String>) -> Result<T> {
    Err(Error::Format(reason.into()))
}

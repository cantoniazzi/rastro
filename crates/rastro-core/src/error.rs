use std::path::PathBuf;

/// Errors produced by the core.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("catalog error: {0}")]
    Sqlite(#[from] rusqlite::Error),

    #[error("I/O error at {path}: {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },

    #[error(
        "the catalog uses schema version {found}, newer than this build supports ({supported})"
    )]
    SchemaTooNew { found: i64, supported: i64 },

    #[error("{what} {id} doesn't exist")]
    NotFound { what: &'static str, id: i64 },

    #[error("manifest line {line}: {message}")]
    Manifest { line: usize, message: String },
}

pub type Result<T, E = Error> = std::result::Result<T, E>;

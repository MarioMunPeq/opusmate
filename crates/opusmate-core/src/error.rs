use std::path::PathBuf;

#[derive(Debug, thiserror::Error)]
pub enum CoreError {
    #[error("Error de entrada/salida en {path}: {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error("Error de base de datos SQLite: {0}")]
    Database(#[from] rusqlite::Error),
    #[error("Error de metadatos: {0}")]
    Metadata(String),
    #[error("Error al recorrer archivos: {0}")]
    Walk(#[from] walkdir::Error),
    #[error("Falló la herramienta externa {tool}: {message}")]
    ExternalTool { tool: PathBuf, message: String },
    #[error("Conversión cancelada por el usuario.")]
    Cancelled,
    #[error("{0}")]
    InvalidInput(String),
}

pub type Result<T> = std::result::Result<T, CoreError>;

pub(crate) fn io_error(path: impl Into<PathBuf>, source: std::io::Error) -> CoreError {
    CoreError::Io {
        path: path.into(),
        source,
    }
}

use std::path::PathBuf;

use crate::message::{Message, detail_message};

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
    #[error("Operación cancelada por el usuario.")]
    Cancelled,
    #[error("{0}")]
    InvalidInput(String),
    /// Error ya expresado como clave y parámetros para la interfaz.
    #[error("{0}")]
    Ui(Message),
}

pub type Result<T> = std::result::Result<T, CoreError>;

impl CoreError {
    /// Convierte cualquier error del núcleo en un mensaje traducible. Los
    /// detalles técnicos que no tienen clave propia se muestran como
    /// `error.detail` para no inventar traducciones.
    pub fn to_message(&self) -> Message {
        match self {
            Self::Io { path, source } => Message::new("error.io")
                .with("path", path.display())
                .with("detail", source)
                .es(self.to_string()),
            Self::Database(error) => Message::new("error.database")
                .with("detail", error)
                .es(self.to_string()),
            Self::Metadata(detail) => detail_message(detail),
            Self::Walk(error) => Message::new("error.walk")
                .with("detail", error)
                .es(self.to_string()),
            Self::ExternalTool { tool, message } => Message::new("error.externalTool")
                .with("tool", tool.display())
                .with("detail", message)
                .es(self.to_string()),
            Self::Cancelled => {
                Message::new("error.cancelled").es("Operación cancelada por el usuario.")
            }
            Self::Ui(message) => message.clone(),
            Self::InvalidInput(text) => invalid_input_message(text),
        }
    }
}

fn invalid_input_message(text: &str) -> Message {
    if let Some(path) = text.strip_prefix("El archivo de origen no existe: ") {
        return Message::new("error.sourceMissing")
            .with("path", path)
            .es(text);
    }
    if text == "El archivo de salida no puede ser el mismo que el original." {
        return Message::new("error.sameSourceDestination").es(text);
    }
    if text == "El archivo de salida no puede ser el mismo que el de origen." {
        return Message::new("error.sameSourceDestination").es(text);
    }
    if let Some(path) = text.strip_prefix("Ya existe el archivo de salida: ") {
        return Message::new("error.destinationExists")
            .with("path", path)
            .es(text);
    }
    if text == "Selecciona un original y su conversión para comparar." {
        return Message::new("error.compareNeedsTwo").es(text);
    }
    if let Some(path) = text.strip_prefix("La carpeta de música no existe o no es una carpeta: ") {
        return Message::new("error.musicFolderMissing")
            .with("path", path)
            .es(text);
    }
    if let Some(path) = text.strip_prefix("La ruta no es un archivo ni una carpeta: ") {
        return Message::new("error.invalidPath")
            .with("path", path)
            .es(text);
    }
    if let Some(path) = text.strip_prefix("No existe la ruta: ") {
        return Message::new("error.pathMissing")
            .with("path", path)
            .es(text);
    }
    if let Some(value) =
        text.strip_prefix("El bitrate personalizado debe estar entre 64 y 256 kbps; se recibió ")
    {
        return Message::new("error.customBitrate")
            .with("value", value.trim_end_matches('.'))
            .es(text);
    }
    if text == "El bitrate personalizado debe estar entre 64 y 256 kbps." {
        return Message::new("error.customBitrateRange").es(text);
    }
    if let Some(rest) = text.strip_prefix("Preset de bitrate no válido: ") {
        let value = rest.split('.').next().unwrap_or(rest);
        return Message::new("error.invalidPreset")
            .with("value", value)
            .es(text);
    }
    if text == "La calidad debe estar entre 64 y 256 kbps." {
        return Message::new("error.qualityRange").es(text);
    }
    if text == "La calidad predeterminada debe ser 64, 96, 128, 160, 192 o 256 kbps." {
        return Message::new("error.qualityPreset").es(text);
    }
    if text == "El objetivo LUFS debe estar entre -30 y -5." {
        return Message::new("error.lufsRange").es(text);
    }
    if text == "Ya hay una operación con ese identificador." {
        return Message::new("error.jobExists").es(text);
    }
    if text == "No existe una operación activa con ese identificador." {
        return Message::new("error.jobNotFound").es(text);
    }
    if text == "No hay ninguna operación que deshacer." {
        return Message::new("error.nothingToUndo").es(text);
    }
    if text == "Solo se puede abrir la página oficial de Releases de OpusMate." {
        return Message::new("error.releaseUrl").es(text);
    }
    if text == "Añade al menos un archivo para convertir." {
        return Message::new("error.noSources").es(text);
    }
    if text == "Elige una carpeta de salida o activa la subcarpeta /opus." {
        return Message::new("error.outputRequired").es(text);
    }
    detail_message(text)
}

pub(crate) fn io_error(path: impl Into<PathBuf>, source: std::io::Error) -> CoreError {
    CoreError::Io {
        path: path.into(),
        source,
    }
}

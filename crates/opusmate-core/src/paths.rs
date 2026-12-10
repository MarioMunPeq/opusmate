//! Utilidades centralizadas de rutas.
//!
//! En Windows, `std::fs::canonicalize` devuelve rutas verbatim con el prefijo
//! `\\?\` (y `\\?\UNC\` para recursos de red). Ese prefijo se filtra a la
//! interfaz y a los comandos externos, donde resulta confuso o directamente
//! inválido. Todo el proyecto debe pasar por este módulo para canonicalizar,
//! normalizar y limpiar rutas.

use std::path::{Path, PathBuf};

/// Prefijo verbatim de Windows.
pub const VERBATIM_PREFIX: &str = r"\\?\";
/// Prefijo verbatim para rutas UNC de Windows.
pub const VERBATIM_UNC_PREFIX: &str = r"\\?\UNC\";

/// Quita el prefijo verbatim de una ruta en formato de texto.
///
/// - `\\?\C:\Música\tema.flac` → `C:\Música\tema.flac`
/// - `\\?\UNC\servidor\recurso\tema.flac` → `\\servidor\recurso\tema.flac`
///
/// En cualquier otro caso devuelve el texto sin cambios.
pub fn clean_path_string(value: &str) -> String {
    if let Some(rest) = value.strip_prefix(VERBATIM_UNC_PREFIX) {
        return format!(r"\\{rest}");
    }
    if let Some(rest) = value.strip_prefix(VERBATIM_PREFIX) {
        return rest.to_owned();
    }
    value.to_owned()
}

/// Normaliza una ruta y garantiza que no lleve prefijo verbatim.
pub fn normalize_path(path: &Path) -> PathBuf {
    PathBuf::from(clean_path_string(&path.to_string_lossy()))
}

/// Canonicaliza una ruta y elimina el prefijo verbatim si aparece.
///
/// Usa `dunce::canonicalize`, que evita el prefijo en Windows siempre que la
/// ruta lo permita, y aplica una limpieza adicional como red de seguridad.
pub fn canonicalize(path: &Path) -> std::io::Result<PathBuf> {
    dunce::canonicalize(path).map(|path| normalize_path(&path))
}

/// Devuelve la ruta absoluta/canonicalizada o, si falla, la ruta normalizada.
pub fn canonical_or_original(path: &Path) -> PathBuf {
    canonicalize(path).unwrap_or_else(|_| normalize_path(path))
}

/// Convierte una ruta a texto listo para la interfaz o para un comando.
pub fn to_display(path: &Path) -> String {
    normalize_path(path).to_string_lossy().into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strips_verbatim_prefix_from_drive_paths() {
        let path = r"\\?\C:\Música con tildes\Álbum\01 - Canción ñ.mp3";
        assert_eq!(
            clean_path_string(path),
            r"C:\Música con tildes\Álbum\01 - Canción ñ.mp3"
        );
    }

    #[test]
    fn strips_verbatim_prefix_from_unc_paths() {
        let path = r"\\?\UNC\servidor\recurso compartido\artista\tema.flac";
        assert_eq!(
            clean_path_string(path),
            r"\\servidor\recurso compartido\artista\tema.flac"
        );
    }

    #[test]
    fn leaves_normal_paths_untouched() {
        let path = r"D:\PROYECTOS\opusmate\Álbum\canción.flac";
        assert_eq!(clean_path_string(path), path);
    }

    #[test]
    fn normalizes_path_values_without_verbatim_prefix() {
        let normalized = normalize_path(Path::new(r"\\?\C:\Temp\Álbum con espacios"));
        assert_eq!(normalized, PathBuf::from(r"C:\Temp\Álbum con espacios"));
    }

    #[test]
    fn canonicalize_keeps_accents_and_never_returns_verbatim_prefix() {
        let temp = tempfile::tempdir().unwrap();
        let directory = temp.path().join("Álbum con espacios y tildes");
        std::fs::create_dir(&directory).unwrap();
        let file = directory.join("01 - Canción ñ.flac");
        std::fs::write(&file, [0_u8; 4]).unwrap();

        let canonical = canonicalize(&file).unwrap();
        let text = canonical.to_string_lossy();
        assert!(!text.starts_with(VERBATIM_PREFIX));
        assert!(canonical.is_file());
        assert_eq!(canonical.file_name().unwrap(), file.file_name().unwrap());
    }
}

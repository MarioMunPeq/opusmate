//! Menú contextual de Windows para convertir archivos de audio con OpusMate.
//!
//! El registro se escribe solo para el usuario actual (`HKEY_CURRENT_USER`),
//! sin privilegios de administrador, en las extensiones de audio conocidas y
//! en las carpetas. El comando llama al ejecutable actual con la ruta elegida;
//! OpusMate la recibe como argumento al arrancar o a través de la instancia
//! única.

use opusmate_core::message::Message;

const VERB_KEY: &str = "OpusMate";
#[cfg(windows)]
const LABEL: &str = "Convertir con OpusMate";

/// Mismas extensiones de audio que comparte la interfaz.
const AUDIO_EXTENSIONS: &[&str] = &[
    "aac", "aif", "aiff", "ape", "flac", "m4a", "mp3", "ogg", "opus", "wav", "wma",
];

/// Claves del registro que forman la integración completa.
pub fn verb_paths() -> Vec<String> {
    let mut paths = AUDIO_EXTENSIONS
        .iter()
        .map(|extension| {
            format!(r"Software\Classes\SystemFileAssociations\.{extension}\shell\{VERB_KEY}")
        })
        .collect::<Vec<_>>();
    paths.push(format!(r"Software\Classes\Directory\shell\{VERB_KEY}"));
    paths
}

/// `true` si todas las claves apuntan al ejecutable actual.
#[cfg(windows)]
pub fn status() -> bool {
    let Ok(executable) = std::env::current_exe() else {
        return false;
    };
    let expected = command_line(&executable);
    let root = winreg::RegKey::predef(winreg::enums::HKEY_CURRENT_USER);
    verb_paths().iter().all(|path| {
        root.open_subkey(format!(r"{path}\command"))
            .and_then(|command| command.get_value::<String, _>(""))
            .is_ok_and(|value| value == expected)
    })
}

/// En otros sistemas la integración no existe.
#[cfg(not(windows))]
pub fn status() -> bool {
    false
}

#[cfg(windows)]
fn command_line(executable: &std::path::Path) -> String {
    format!("\"{}\" \"%1\"", executable.display())
}

/// Activa o quita las entradas del menú contextual del usuario actual.
pub fn set_enabled(enabled: bool) -> Result<bool, Message> {
    #[cfg(windows)]
    {
        let executable = std::env::current_exe()
            .map_err(|error| failure(format!("No se pudo localizar el ejecutable: {error}")))?;
        let root = winreg::RegKey::predef(winreg::enums::HKEY_CURRENT_USER);
        if enabled {
            let command = command_line(&executable);
            for path in verb_paths() {
                let (verb, _) = root.create_subkey(&path).map_err(|error| {
                    failure(format!("No se pudo crear la clave {path}: {error}"))
                })?;
                verb.set_value("", &LABEL).map_err(|error| {
                    failure(format!(
                        "No se pudo escribir la etiqueta de {path}: {error}"
                    ))
                })?;
                let (command_key, _) =
                    root.create_subkey(format!(r"{path}\command"))
                        .map_err(|error| {
                            failure(format!("No se pudo crear el comando de {path}: {error}"))
                        })?;
                command_key.set_value("", &command).map_err(|error| {
                    failure(format!("No se pudo escribir el comando de {path}: {error}"))
                })?;
            }
        } else {
            for path in verb_paths() {
                match root.delete_subkey_all(&path) {
                    Ok(()) => {}
                    Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
                    Err(error) => {
                        return Err(failure(format!(
                            "No se pudo borrar la clave {path}: {error}"
                        )));
                    }
                }
            }
        }
        Ok(enabled)
    }
    #[cfg(not(windows))]
    {
        let _ = enabled;
        Err(Message::new("error.contextMenuUnsupported")
            .es("El menú contextual solo está disponible en Windows."))
    }
}

#[cfg(windows)]
fn failure(detail: String) -> Message {
    Message::new("error.contextMenuFailed")
        .with("detail", &detail)
        .es(format!(
            "No se pudo actualizar el menú contextual: {detail}"
        ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn registers_audio_extensions_and_directories() {
        let paths = verb_paths();
        assert!(
            paths
                .iter()
                .any(|path| path.ends_with(r"\.mp3\shell\OpusMate"))
        );
        assert!(
            paths
                .iter()
                .any(|path| path.ends_with(r"\.flac\shell\OpusMate"))
        );
        assert!(
            paths
                .iter()
                .any(|path| path.ends_with(r"\Directory\shell\OpusMate"))
        );
        assert!(
            paths
                .iter()
                .all(|path| path.starts_with(r"Software\Classes\"))
        );
    }
}

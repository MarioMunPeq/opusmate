use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::bitrate::{DEFAULT_BITRATE_KBPS, QUALITY_PRESETS_KBPS};
use crate::error::io_error;
use crate::{CoreError, Result};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub bitrate_kbps: u16,
    pub format: String,
    pub output_directory: Option<PathBuf>,
    pub filename_template: String,
    pub target_lufs: f32,
    pub normalize: bool,
    pub clean_tags: bool,
    pub copy_covers: bool,
    pub theme: String,
    pub ffmpeg_path: Option<PathBuf>,
    pub rules_path: Option<PathBuf>,
    pub language: String,
    /// Comprueba si hay versiones nuevas al arrancar. La app instalada puede
    /// descargarlas; el modo portátil solo muestra el aviso.
    pub check_updates: bool,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            bitrate_kbps: DEFAULT_BITRATE_KBPS,
            format: "opus".to_owned(),
            output_directory: None,
            filename_template: "{artist} - {title}".to_owned(),
            target_lufs: -18.0,
            normalize: true,
            clean_tags: true,
            copy_covers: true,
            theme: "dark".to_owned(),
            ffmpeg_path: None,
            rules_path: None,
            language: "es".to_owned(),
            check_updates: true,
        }
    }
}

impl Config {
    pub fn validate(&self) -> Result<()> {
        if !(64..=256).contains(&self.bitrate_kbps) {
            return Err(CoreError::InvalidInput(
                "La calidad debe estar entre 64 y 256 kbps.".to_owned(),
            ));
        }
        if !QUALITY_PRESETS_KBPS.contains(&self.bitrate_kbps) {
            return Err(CoreError::InvalidInput(
                "La calidad predeterminada debe ser 64, 96, 128, 160, 192 o 256 kbps.".to_owned(),
            ));
        }
        if !(-30.0..=-5.0).contains(&self.target_lufs) {
            return Err(CoreError::InvalidInput(
                "El objetivo LUFS debe estar entre -30 y -5.".to_owned(),
            ));
        }
        if !matches!(self.format.as_str(), "opus" | "mp3" | "aac" | "flac") {
            return Err(CoreError::InvalidInput(format!(
                "Formato de salida no válido: {}.",
                self.format
            )));
        }
        if !matches!(self.theme.as_str(), "dark" | "light" | "system") {
            return Err(CoreError::InvalidInput(format!(
                "Tema no válido: {}.",
                self.theme
            )));
        }
        if self.language != "es" {
            return Err(CoreError::InvalidInput(
                "El idioma disponible actualmente es español.".to_owned(),
            ));
        }
        Ok(())
    }
}

pub fn load_config(path: &Path) -> Result<Config> {
    if !path.is_file() {
        return Ok(Config::default());
    }
    let contents = std::fs::read_to_string(path).map_err(|error| io_error(path, error))?;
    let config: Config = toml::from_str(&contents).map_err(|error| {
        CoreError::InvalidInput(format!("No se pudo leer la configuración TOML: {error}"))
    })?;
    config.validate()?;
    Ok(config)
}

pub fn save_config(config: &Config, path: &Path) -> Result<PathBuf> {
    config.validate()?;
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|error| io_error(parent, error))?;
    }
    let contents = toml::to_string_pretty(config).map_err(|error| {
        CoreError::InvalidInput(format!("No se pudo serializar la configuración: {error}"))
    })?;
    let parent = path.parent().unwrap_or_else(|| Path::new("."));
    let temporary =
        tempfile::NamedTempFile::new_in(parent).map_err(|error| io_error(parent, error))?;
    std::fs::write(temporary.path(), contents)
        .map_err(|error| io_error(temporary.path(), error))?;
    temporary
        .persist(path)
        .map_err(|error| io_error(path, error.error))?;
    Ok(path.to_path_buf())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saves_and_reloads_persistent_settings() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("opusmate/config.toml");
        let config = Config {
            bitrate_kbps: 192,
            theme: "light".to_owned(),
            ..Config::default()
        };
        save_config(&config, &path).unwrap();
        assert_eq!(load_config(&path).unwrap(), config);
    }

    #[test]
    fn older_configs_enable_update_checks_by_default() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("config.toml");
        std::fs::write(
            &path,
            "bitrate_kbps = 128\nformat = \"opus\"\ntarget_lufs = -18.0\n",
        )
        .unwrap();
        assert!(load_config(&path).unwrap().check_updates);
    }

    #[test]
    fn missing_config_returns_defaults_and_invalid_settings_are_errors() {
        let temp = tempfile::tempdir().unwrap();
        assert_eq!(
            load_config(&temp.path().join("missing.toml")).unwrap(),
            Config::default()
        );
        let invalid = Config {
            target_lufs: 0.0,
            ..Config::default()
        };
        assert!(invalid.validate().is_err());
    }
}

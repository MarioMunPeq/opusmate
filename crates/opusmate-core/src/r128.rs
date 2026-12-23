use std::fs::File;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

use tempfile::NamedTempFile;

use crate::{CoreError, Result};

const OGG_HEADER_SIZE: usize = 27;
const OGG_CHECKSUM_RANGE: std::ops::Range<usize> = 22..26;
const OPUS_HEAD_SIZE: usize = 19;

#[derive(Debug, Clone, PartialEq)]
pub struct OpusGainResult {
    pub path: PathBuf,
    pub previous_gain_db: f64,
    pub gain_db: f64,
    pub dry_run: bool,
}

pub fn gain_for_target_lufs(measured_lufs: f64, target_lufs: f64) -> Result<f64> {
    if !measured_lufs.is_finite() || !target_lufs.is_finite() {
        return Err(CoreError::InvalidInput(
            "Los valores LUFS deben ser números finitos.".to_owned(),
        ));
    }
    if !(-70.0..=0.0).contains(&measured_lufs) || !(-70.0..=0.0).contains(&target_lufs) {
        return Err(CoreError::InvalidInput(
            "Los valores LUFS deben estar entre -70 y 0.".to_owned(),
        ));
    }
    Ok(target_lufs - measured_lufs)
}

/// Keeps the requested integrated loudness when possible, while capping gain
/// so the measured true peak stays below the selected ceiling.
pub fn gain_for_target_lufs_with_peak(
    measured_lufs: f64,
    measured_true_peak_dbfs: Option<f64>,
    target_lufs: f64,
    true_peak_ceiling_dbfs: f64,
) -> Result<f64> {
    let loudness_gain = gain_for_target_lufs(measured_lufs, target_lufs)?;
    if !true_peak_ceiling_dbfs.is_finite() || !(-6.0..=0.0).contains(&true_peak_ceiling_dbfs) {
        return Err(CoreError::InvalidInput(
            "El techo de pico verdadero debe estar entre -6 y 0 dBTP.".to_owned(),
        ));
    }
    let Some(measured_true_peak_dbfs) = measured_true_peak_dbfs else {
        return Ok(loudness_gain);
    };
    if !measured_true_peak_dbfs.is_finite() {
        return Err(CoreError::InvalidInput(
            "El pico verdadero debe ser un número finito.".to_owned(),
        ));
    }
    Ok(loudness_gain.min(true_peak_ceiling_dbfs - measured_true_peak_dbfs))
}

pub fn apply_opus_gain(path: &Path, gain_db: f64, dry_run: bool) -> Result<OpusGainResult> {
    if !gain_db.is_finite() {
        return Err(CoreError::InvalidInput(
            "La ganancia R128 debe ser un número finito.".to_owned(),
        ));
    }
    let quantized = (gain_db * 256.0).round();
    if !(-32768.0..=32767.0).contains(&quantized) {
        return Err(CoreError::InvalidInput(
            "La ganancia R128 debe estar entre -128 y 127,996 dB.".to_owned(),
        ));
    }
    if !path.is_file() {
        return Err(CoreError::InvalidInput(format!(
            "No existe el archivo Opus: {}",
            path.display()
        )));
    }
    let parent = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let source = File::open(path).map_err(|error| {
        CoreError::InvalidInput(format!("No se pudo leer {}: {error}", path.display()))
    })?;
    let mut reader = std::io::BufReader::new(source);
    let mut temporary = if dry_run {
        None
    } else {
        Some(NamedTempFile::new_in(parent).map_err(|error| {
            CoreError::InvalidInput(format!("No se pudo preparar la escritura Opus: {error}"))
        })?)
    };
    let mut previous_gain = None;
    let mut first_page = true;
    loop {
        let mut header = [0_u8; OGG_HEADER_SIZE];
        match reader.read(&mut header[..1]) {
            Ok(0) => break,
            Ok(_) => {}
            Err(error) => return Err(read_error(path, error)),
        }
        reader
            .read_exact(&mut header[1..])
            .map_err(|error| read_error(path, error))?;
        if &header[..4] != b"OggS" || header[4] != 0 {
            return Err(CoreError::Metadata(format!(
                "La página Ogg de {} tiene una cabecera no válida.",
                path.display()
            )));
        }
        let segment_count = usize::from(header[26]);
        let mut lacing = vec![0_u8; segment_count];
        reader
            .read_exact(&mut lacing)
            .map_err(|error| read_error(path, error))?;
        let body_size = lacing
            .iter()
            .map(|length| usize::from(*length))
            .sum::<usize>();
        let mut page = Vec::with_capacity(OGG_HEADER_SIZE + segment_count + body_size);
        page.extend_from_slice(&header);
        page.extend_from_slice(&lacing);
        page.resize(OGG_HEADER_SIZE + segment_count + body_size, 0);
        reader
            .read_exact(&mut page[OGG_HEADER_SIZE + segment_count..])
            .map_err(|error| read_error(path, error))?;

        if first_page {
            let body_start = OGG_HEADER_SIZE + segment_count;
            let body = &mut page[body_start..];
            if body.len() < OPUS_HEAD_SIZE || &body[..8] != b"OpusHead" {
                return Err(CoreError::Metadata(format!(
                    "{} no empieza con una cabecera OpusHead.",
                    path.display()
                )));
            }
            previous_gain = Some(i16::from_le_bytes([body[16], body[17]]));
            let gain = (quantized as i16).to_le_bytes();
            body[16..18].copy_from_slice(&gain);
            page[OGG_CHECKSUM_RANGE].fill(0);
            let checksum = ogg_crc(&page).to_le_bytes();
            page[OGG_CHECKSUM_RANGE].copy_from_slice(&checksum);
            first_page = false;
        }
        if let Some(output) = temporary.as_mut() {
            output.write_all(&page).map_err(|error| {
                CoreError::InvalidInput(format!("No se pudo escribir la página Ogg: {error}"))
            })?;
        }
    }
    let previous_gain = previous_gain.ok_or_else(|| {
        CoreError::Metadata(format!(
            "El archivo {} no contiene páginas Ogg.",
            path.display()
        ))
    })?;
    if let Some(output) = temporary {
        let permissions = std::fs::metadata(path)
            .map_err(|error| {
                CoreError::InvalidInput(format!(
                    "No se pudieron leer los permisos de {}: {error}",
                    path.display()
                ))
            })?
            .permissions();
        output
            .as_file()
            .set_permissions(permissions)
            .map_err(|error| {
                CoreError::InvalidInput(format!(
                    "No se pudieron conservar los permisos de {}: {error}",
                    path.display()
                ))
            })?;
        output.as_file().sync_all().map_err(|error| {
            CoreError::InvalidInput(format!("No se pudo sincronizar el archivo Opus: {error}"))
        })?;
        replace_file(path, output)?;
    }
    Ok(OpusGainResult {
        path: path.to_path_buf(),
        previous_gain_db: f64::from(previous_gain) / 256.0,
        gain_db: quantized / 256.0,
        dry_run,
    })
}

fn replace_file(path: &Path, temporary: NamedTempFile) -> Result<()> {
    let parent = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let backup = NamedTempFile::new_in(parent).map_err(|error| {
        CoreError::InvalidInput(format!(
            "No se pudo preparar una sustitución segura: {error}"
        ))
    })?;
    std::fs::copy(path, backup.path()).map_err(|error| {
        CoreError::InvalidInput(format!("No se pudo preparar la copia temporal: {error}"))
    })?;
    backup.as_file().sync_all().map_err(|error| {
        CoreError::InvalidInput(format!("No se pudo sincronizar la copia temporal: {error}"))
    })?;
    let (backup_file, backup_path) = backup
        .keep()
        .map_err(|error| CoreError::InvalidInput(error.error.to_string()))?;
    drop(backup_file);
    std::fs::remove_file(&backup_path).map_err(|error| {
        CoreError::InvalidInput(format!(
            "No se pudo reservar el nombre de respaldo: {error}"
        ))
    })?;
    std::fs::rename(path, &backup_path).map_err(|error| {
        CoreError::InvalidInput(format!(
            "No se pudo apartar temporalmente {}: {error}",
            path.display()
        ))
    })?;
    if let Err(error) = temporary.persist(path) {
        let restore_result = std::fs::rename(&backup_path, path);
        if let Err(restore_error) = restore_result {
            return Err(CoreError::InvalidInput(format!(
                "No se pudo sustituir el archivo ({error}) ni restaurar la copia ({restore_error}) en {}.",
                path.display()
            )));
        }
        return Err(CoreError::InvalidInput(format!(
            "No se pudo sustituir {}: {error}",
            path.display()
        )));
    }
    std::fs::remove_file(&backup_path).map_err(|error| {
        CoreError::InvalidInput(format!(
            "Se aplicó el cambio, pero no se pudo retirar la copia temporal: {error}"
        ))
    })?;
    Ok(())
}

fn read_error(path: &Path, error: std::io::Error) -> CoreError {
    CoreError::InvalidInput(format!(
        "No se pudo leer la página Ogg de {}: {error}",
        path.display()
    ))
}

pub fn ogg_crc(bytes: &[u8]) -> u32 {
    let mut crc = 0_u32;
    for byte in bytes {
        crc ^= u32::from(*byte) << 24;
        for _ in 0..8 {
            crc = if crc & 0x8000_0000 != 0 {
                (crc << 1) ^ 0x04c1_1db7
            } else {
                crc << 1
            };
        }
    }
    crc
}

pub fn page_crc_is_valid(page: &[u8]) -> bool {
    if page.len() < OGG_HEADER_SIZE {
        return false;
    }
    let expected = u32::from_le_bytes(
        page[OGG_CHECKSUM_RANGE]
            .try_into()
            .expect("checksum range has four bytes"),
    );
    let mut page_without_checksum = page.to_vec();
    page_without_checksum[OGG_CHECKSUM_RANGE].fill(0);
    ogg_crc(&page_without_checksum) == expected
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_ogg_opus(path: &Path) {
        let mut page = vec![0_u8; OGG_HEADER_SIZE + 1 + OPUS_HEAD_SIZE];
        page[..4].copy_from_slice(b"OggS");
        page[4] = 0;
        page[26] = 1;
        page[27] = OPUS_HEAD_SIZE as u8;
        let body = &mut page[28..];
        body[..8].copy_from_slice(b"OpusHead");
        body[8] = 1;
        body[9] = 2;
        body[16..18].copy_from_slice(&0_i16.to_le_bytes());
        let checksum = ogg_crc(&page).to_le_bytes();
        page[OGG_CHECKSUM_RANGE].copy_from_slice(&checksum);
        std::fs::write(path, page).unwrap();
    }

    #[test]
    fn applies_gain_and_recomputes_ogg_page_checksum() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("track.opus");
        make_ogg_opus(&path);
        let result = apply_opus_gain(&path, -3.25, false).unwrap();
        let page = std::fs::read(path).unwrap();
        assert_eq!(result.gain_db, -3.25);
        assert!(page_crc_is_valid(&page));
        assert_eq!(i16::from_le_bytes([page[44], page[45]]), -832);
    }

    #[test]
    fn dry_run_does_not_modify_ogg_and_gain_is_range_checked() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("track.opus");
        make_ogg_opus(&path);
        let original = std::fs::read(&path).unwrap();
        assert!(apply_opus_gain(&path, 4.5, true).unwrap().dry_run);
        assert_eq!(std::fs::read(&path).unwrap(), original);
        assert!(apply_opus_gain(&path, 128.0, true).is_err());
    }

    #[test]
    fn computes_gain_to_reach_configured_lufs_target() {
        assert_eq!(gain_for_target_lufs(-20.0, -18.0).unwrap(), 2.0);
        assert!(gain_for_target_lufs(-90.0, -18.0).is_err());
    }

    #[test]
    fn limits_loudness_gain_to_the_true_peak_ceiling() {
        assert_eq!(
            gain_for_target_lufs_with_peak(-20.0, Some(-2.0), -16.0, -1.0).unwrap(),
            1.0
        );
        assert_eq!(
            gain_for_target_lufs_with_peak(-20.0, Some(-4.0), -16.0, -1.0).unwrap(),
            3.0
        );
        assert!(gain_for_target_lufs_with_peak(-20.0, Some(-2.0), -16.0, 1.0).is_err());
    }
}

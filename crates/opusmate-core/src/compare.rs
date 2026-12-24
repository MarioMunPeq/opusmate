use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::{CoreError, Result};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Comparison {
    pub original: PathBuf,
    pub converted: PathBuf,
    pub original_bytes: u64,
    pub converted_bytes: u64,
    pub saved_bytes: i64,
    pub reduction_percent: Option<f64>,
    pub original_bitrate_kbps: Option<u32>,
    pub converted_bitrate_kbps: Option<u32>,
    pub spectral_difference: Option<f64>,
    pub loudness_delta_lufs: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LibrarySavings {
    pub original_bytes: u64,
    pub converted_bytes: u64,
    pub saved_bytes: i64,
    pub reduction_percent: Option<f64>,
    pub tracks: usize,
}

pub fn compare_sizes(
    original: &Path,
    converted: &Path,
    original_bitrate_kbps: Option<u32>,
    converted_bitrate_kbps: Option<u32>,
) -> Result<Comparison> {
    let original_bytes = file_size(original)?;
    let converted_bytes = file_size(converted)?;
    Ok(Comparison {
        original: original.to_path_buf(),
        converted: converted.to_path_buf(),
        original_bytes,
        converted_bytes,
        saved_bytes: size_difference(original_bytes, converted_bytes),
        reduction_percent: reduction_percent(original_bytes, converted_bytes),
        original_bitrate_kbps,
        converted_bitrate_kbps,
        spectral_difference: None,
        loudness_delta_lufs: None,
    })
}

pub fn total_savings(comparisons: &[Comparison]) -> LibrarySavings {
    let original_bytes = comparisons
        .iter()
        .map(|comparison| comparison.original_bytes)
        .fold(0_u64, u64::saturating_add);
    let converted_bytes = comparisons
        .iter()
        .map(|comparison| comparison.converted_bytes)
        .fold(0_u64, u64::saturating_add);
    savings_from_totals(original_bytes, converted_bytes, comparisons.len())
}

pub fn savings_from_totals(
    original_bytes: u64,
    converted_bytes: u64,
    tracks: usize,
) -> LibrarySavings {
    LibrarySavings {
        original_bytes,
        converted_bytes,
        saved_bytes: size_difference(original_bytes, converted_bytes),
        reduction_percent: reduction_percent(original_bytes, converted_bytes),
        tracks,
    }
}

fn file_size(path: &Path) -> Result<u64> {
    std::fs::metadata(path)
        .map(|metadata| metadata.len())
        .map_err(|error| {
            CoreError::InvalidInput(format!(
                "No se pudo leer el tamaño de {}: {error}",
                path.display()
            ))
        })
}

fn size_difference(original: u64, converted: u64) -> i64 {
    if original >= converted {
        (original - converted).min(i64::MAX as u64) as i64
    } else {
        -((converted - original).min(i64::MAX as u64) as i64)
    }
}

fn reduction_percent(original: u64, converted: u64) -> Option<f64> {
    (original != 0).then_some((original as f64 - converted as f64) / original as f64 * 100.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reports_reduction_growth_and_library_savings() {
        let temp = tempfile::tempdir().unwrap();
        let original = temp.path().join("original.flac");
        let converted = temp.path().join("converted.opus");
        std::fs::write(&original, [0; 100]).unwrap();
        std::fs::write(&converted, [0; 40]).unwrap();

        let comparison = compare_sizes(&original, &converted, Some(900), Some(128)).unwrap();
        assert_eq!(comparison.saved_bytes, 60);
        assert_eq!(comparison.reduction_percent, Some(60.0));
        assert_eq!(comparison.converted_bitrate_kbps, Some(128));
        assert_eq!(comparison.spectral_difference, None);

        let grew = Comparison {
            original_bytes: 10,
            converted_bytes: 12,
            ..comparison.clone()
        };
        let total = total_savings(&[comparison, grew]);
        assert_eq!(total.saved_bytes, 58);
        assert_eq!(total.tracks, 2);
    }

    #[test]
    fn zero_sized_original_has_no_percentage() {
        let temp = tempfile::tempdir().unwrap();
        let original = temp.path().join("empty");
        let converted = temp.path().join("output");
        std::fs::write(&original, []).unwrap();
        std::fs::write(&converted, [0; 5]).unwrap();
        assert_eq!(
            compare_sizes(&original, &converted, None, None)
                .unwrap()
                .reduction_percent,
            None
        );
    }
}

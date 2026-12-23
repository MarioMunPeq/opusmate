use std::fs::File;
use std::path::{Path, PathBuf};

use ebur128::{EbuR128, Mode};
use rustfft::FftPlanner;
use rustfft::num_complex::Complex;
use serde::{Deserialize, Serialize};
use symphonia::core::audio::sample::Sample;
use symphonia::core::codecs::audio::AudioDecoderOptions;
use symphonia::core::formats::probe::Hint;
use symphonia::core::formats::{FormatOptions, TrackType};
use symphonia::core::io::MediaSourceStream;
use symphonia::core::meta::MetadataOptions;
use symphonia::core::units::Timestamp;

use crate::compare::{Comparison, compare_sizes};
use crate::{CoreError, Result};

const FFT_SIZE: usize = 2048;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AudioProbe {
    pub duration_seconds: Option<f64>,
    pub sample_rate: Option<u32>,
    pub channels: Option<usize>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AudioAnalysis {
    pub path: PathBuf,
    pub integrated_lufs: Option<f64>,
    pub true_peak_dbfs: Option<f64>,
    pub sample_rate: u32,
    pub channels: usize,
    pub duration_seconds: f64,
    pub spectral_signature: Vec<f32>,
    pub highest_significant_frequency_hz: f32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct FakeLosslessResult {
    pub path: PathBuf,
    pub suspected: bool,
    pub highest_significant_frequency_hz: f32,
    pub threshold_hz: u32,
}

pub fn analyze_audio(path: &Path, ffmpeg: Option<&Path>) -> Result<AudioAnalysis> {
    match analyze_symphonia(path) {
        Ok(analysis) => Ok(analysis),
        Err(decode_error) => {
            let Some(ffmpeg) = ffmpeg else {
                return Err(decode_error);
            };
            analyze_with_ffmpeg(path, ffmpeg).map_err(|fallback_error| {
                CoreError::Metadata(format!(
                    "No se pudo analizar {} (decodificador: {}; FFmpeg: {}).",
                    path.display(),
                    decode_error,
                    fallback_error
                ))
            })
        }
    }
}

pub fn compare_audio_files(
    original: &Path,
    converted: &Path,
    ffmpeg: Option<&Path>,
) -> Result<Comparison> {
    let before = analyze_audio(original, ffmpeg)?;
    let after = analyze_audio(converted, ffmpeg)?;
    let mut comparison = compare_sizes(original, converted, None, None)?;
    comparison.spectral_difference = Some(spectral_distance(
        &before.spectral_signature,
        &after.spectral_signature,
    ));
    comparison.loudness_delta_lufs = match (before.integrated_lufs, after.integrated_lufs) {
        (Some(before), Some(after)) => Some(after - before),
        _ => None,
    };
    Ok(comparison)
}

pub fn detect_fake_lossless(
    path: &Path,
    threshold_hz: u32,
    ffmpeg: Option<&Path>,
) -> Result<FakeLosslessResult> {
    if threshold_hz == 0 {
        return Err(CoreError::InvalidInput(
            "El umbral espectral debe ser mayor que cero.".to_owned(),
        ));
    }
    let analysis = analyze_audio(path, ffmpeg)?;
    Ok(FakeLosslessResult {
        path: path.to_path_buf(),
        suspected: analysis.highest_significant_frequency_hz < threshold_hz as f32,
        highest_significant_frequency_hz: analysis.highest_significant_frequency_hz,
        threshold_hz,
    })
}

pub fn probe_audio_info(path: &Path) -> Result<AudioProbe> {
    let file = File::open(path)
        .map_err(|error| CoreError::Metadata(format!("{}: {error}", path.display())))?;
    let stream = MediaSourceStream::new(Box::new(file), Default::default());
    let mut hint = Hint::new();
    if let Some(extension) = path.extension().and_then(|extension| extension.to_str()) {
        hint.with_extension(extension);
    }
    let format = symphonia::default::get_probe()
        .probe(
            &hint,
            stream,
            FormatOptions::default(),
            MetadataOptions::default(),
        )
        .map_err(|error| CoreError::Metadata(format!("{}: {error}", path.display())))?;
    let track = format
        .default_track(TrackType::Audio)
        .ok_or_else(|| CoreError::Metadata(format!("{} no contiene audio.", path.display())))?;
    let codec_params = track
        .codec_params
        .as_ref()
        .and_then(|parameters| parameters.audio())
        .ok_or_else(|| {
            CoreError::Metadata(format!(
                "{} no contiene audio decodificable.",
                path.display()
            ))
        })?;
    let sample_rate = codec_params.sample_rate;
    let channels = codec_params
        .channels
        .as_ref()
        .map(|channels| channels.count());
    let duration_seconds = track
        .duration
        .and_then(|duration| {
            let ticks = i64::try_from(duration.get()).ok()?;
            track.time_base.as_ref()?.calc_time(Timestamp::new(ticks))
        })
        .map(|time| time.as_secs_f64())
        .or_else(|| {
            track
                .num_frames
                .zip(sample_rate)
                .map(|(frames, rate)| frames as f64 / f64::from(rate))
        });
    Ok(AudioProbe {
        duration_seconds,
        sample_rate,
        channels,
    })
}

fn analyze_symphonia(path: &Path) -> Result<AudioAnalysis> {
    let file = File::open(path)
        .map_err(|error| CoreError::Metadata(format!("{}: {error}", path.display())))?;
    let stream = MediaSourceStream::new(Box::new(file), Default::default());
    let mut hint = Hint::new();
    if let Some(extension) = path.extension().and_then(|extension| extension.to_str()) {
        hint.with_extension(extension);
    }
    let mut format = symphonia::default::get_probe()
        .probe(
            &hint,
            stream,
            FormatOptions::default(),
            MetadataOptions::default(),
        )
        .map_err(|error| CoreError::Metadata(format!("{}: {error}", path.display())))?;
    let track = format
        .default_track(TrackType::Audio)
        .ok_or_else(|| CoreError::Metadata(format!("{} no contiene audio.", path.display())))?;
    let track_id = track.id;
    let codec_params = track
        .codec_params
        .as_ref()
        .and_then(|parameters| parameters.audio())
        .ok_or_else(|| {
            CoreError::Metadata(format!(
                "{} no contiene audio decodificable.",
                path.display()
            ))
        })?;
    let mut decoder = symphonia::default::get_codecs()
        .make_audio_decoder(codec_params, &AudioDecoderOptions::default())
        .map_err(|error| CoreError::Metadata(format!("{}: {error}", path.display())))?;

    let mut meter = None;
    let mut fft_planner = FftPlanner::<f32>::new();
    let mut fft = None;
    let mut window = Vec::with_capacity(FFT_SIZE);
    let mut magnitudes = vec![0.0_f64; FFT_SIZE / 2];
    let mut highest_bin = 0_usize;
    let mut sample_rate = 0_u32;
    let mut channel_count = 0_usize;
    let mut total_frames = 0_u64;
    let mut spectral_windows = 0_u64;

    while let Some(packet) = format
        .next_packet()
        .map_err(|error| CoreError::Metadata(format!("{}: {error}", path.display())))?
    {
        if packet.track_id != track_id {
            continue;
        }
        let decoded = decoder
            .decode(&packet)
            .map_err(|error| CoreError::Metadata(format!("{}: {error}", path.display())))?;
        let spec = decoded.spec();
        if meter.is_none() {
            sample_rate = spec.rate();
            channel_count = spec.channels().count();
            if sample_rate == 0 || channel_count == 0 {
                return Err(CoreError::Metadata(format!(
                    "{} tiene una configuración de audio no válida.",
                    path.display()
                )));
            }
            meter = Some(
                EbuR128::new(
                    channel_count as u32,
                    sample_rate,
                    Mode::I | Mode::HISTOGRAM | Mode::TRUE_PEAK,
                )
                .map_err(|error| {
                    CoreError::Metadata(format!("No se pudo iniciar el medidor LUFS: {error}"))
                })?,
            );
            fft = Some(fft_planner.plan_fft_forward(FFT_SIZE));
        } else if sample_rate != spec.rate() || channel_count != spec.channels().count() {
            return Err(CoreError::Metadata(format!(
                "{} cambia de frecuencia o canales durante la lectura.",
                path.display()
            )));
        }

        let mut interleaved = vec![f32::MID; decoded.samples_interleaved()];
        decoded.copy_to_slice_interleaved(&mut interleaved);
        meter
            .as_mut()
            .expect("medidor se crea antes de procesar muestras")
            .add_frames_f32(&interleaved)
            .map_err(|error| CoreError::Metadata(format!("No se pudo medir loudness: {error}")))?;
        total_frames = total_frames.saturating_add(decoded.frames() as u64);

        for frame in interleaved.chunks_exact(channel_count) {
            window.push(frame.iter().copied().sum::<f32>() / channel_count as f32);
            if window.len() == FFT_SIZE {
                let fft_plan = fft.as_ref().expect("FFT plan is initialized");
                accumulate_spectrum(
                    &window,
                    fft_plan.as_ref(),
                    &mut magnitudes,
                    &mut highest_bin,
                );
                spectral_windows += 1;
                window.clear();
            }
        }
    }
    if !window.is_empty() {
        window.resize(FFT_SIZE, 0.0);
        let fft_plan = fft.as_ref().ok_or_else(|| {
            CoreError::Metadata(format!("{} no contiene muestras de audio.", path.display()))
        })?;
        accumulate_spectrum(
            &window,
            fft_plan.as_ref(),
            &mut magnitudes,
            &mut highest_bin,
        );
        spectral_windows += 1;
    }
    if total_frames == 0 || spectral_windows == 0 {
        return Err(CoreError::Metadata(format!(
            "{} no contiene muestras de audio.",
            path.display()
        )));
    }
    let total_magnitude: f64 = magnitudes.iter().sum();
    if total_magnitude > 0.0 {
        for magnitude in &mut magnitudes {
            *magnitude /= total_magnitude;
        }
    }
    let integrated_lufs = meter
        .as_ref()
        .and_then(|meter| meter.loudness_global().ok());
    let true_peak_dbfs = meter.as_ref().and_then(|meter| {
        (0..channel_count)
            .filter_map(|channel| meter.true_peak(channel as u32).ok())
            .filter(|peak| peak.is_finite() && *peak > 0.0)
            .map(|peak| 20.0 * peak.log10())
            .reduce(f64::max)
    });
    Ok(AudioAnalysis {
        path: path.to_path_buf(),
        integrated_lufs,
        true_peak_dbfs,
        sample_rate,
        channels: channel_count,
        duration_seconds: total_frames as f64 / f64::from(sample_rate),
        spectral_signature: magnitudes.into_iter().map(|value| value as f32).collect(),
        highest_significant_frequency_hz: highest_bin as f32 * sample_rate as f32 / FFT_SIZE as f32,
    })
}

fn accumulate_spectrum(
    samples: &[f32],
    fft: &dyn rustfft::Fft<f32>,
    magnitudes: &mut [f64],
    highest_bin: &mut usize,
) {
    let mut buffer: Vec<_> = samples
        .iter()
        .enumerate()
        .map(|(index, sample)| {
            let window = 0.5
                - 0.5 * (2.0 * std::f32::consts::PI * index as f32 / (FFT_SIZE - 1) as f32).cos();
            Complex::new(sample * window, 0.0)
        })
        .collect();
    fft.process(&mut buffer);
    let peak = buffer
        .iter()
        .take(FFT_SIZE / 2)
        .map(|value| value.norm())
        .fold(0.0_f32, f32::max);
    let threshold = peak * 0.05;
    for (index, value) in buffer.iter().take(FFT_SIZE / 2).enumerate() {
        let magnitude = value.norm();
        magnitudes[index] += f64::from(magnitude);
        if magnitude >= threshold && magnitude > 0.0 {
            *highest_bin = (*highest_bin).max(index);
        }
    }
}

fn spectral_distance(left: &[f32], right: &[f32]) -> f64 {
    if left.is_empty() || right.is_empty() {
        return 0.0;
    }
    let bins = left.len().min(right.len());
    left.iter()
        .take(bins)
        .zip(right.iter().take(bins))
        .map(|(left, right)| f64::from((left - right).abs()))
        .sum::<f64>()
        / bins as f64
}

fn analyze_with_ffmpeg(path: &Path, ffmpeg: &Path) -> Result<AudioAnalysis> {
    let temporary = tempfile::Builder::new()
        .suffix(".wav")
        .tempfile()
        .map_err(|error| {
            CoreError::Metadata(format!("No se pudo preparar audio temporal: {error}"))
        })?;
    let output = crate::process::new_command(ffmpeg)
        .args(["-hide_banner", "-loglevel", "error", "-y", "-i"])
        .arg(path)
        .args([
            "-map",
            "0:a:0",
            "-ac",
            "2",
            "-ar",
            "48000",
            "-c:a",
            "pcm_f32le",
        ])
        .arg(temporary.path())
        .output()
        .map_err(|error| CoreError::ExternalTool {
            tool: ffmpeg.to_path_buf(),
            message: error.to_string(),
        })?;
    if !output.status.success() {
        return Err(CoreError::ExternalTool {
            tool: ffmpeg.to_path_buf(),
            message: String::from_utf8_lossy(&output.stderr).trim().to_owned(),
        });
    }
    analyze_symphonia(temporary.path())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f32::consts::TAU;
    use std::io::Write;

    fn write_wav(path: &Path, frequency_hz: f32) {
        let sample_rate = 48_000_u32;
        let sample_count = sample_rate / 2;
        let data_size = sample_count * 2;
        let mut file = File::create(path).unwrap();
        file.write_all(b"RIFF").unwrap();
        file.write_all(&(36 + data_size).to_le_bytes()).unwrap();
        file.write_all(b"WAVEfmt ").unwrap();
        file.write_all(&16_u32.to_le_bytes()).unwrap();
        file.write_all(&1_u16.to_le_bytes()).unwrap();
        file.write_all(&1_u16.to_le_bytes()).unwrap();
        file.write_all(&sample_rate.to_le_bytes()).unwrap();
        file.write_all(&(sample_rate * 2).to_le_bytes()).unwrap();
        file.write_all(&2_u16.to_le_bytes()).unwrap();
        file.write_all(&16_u16.to_le_bytes()).unwrap();
        file.write_all(b"data").unwrap();
        file.write_all(&data_size.to_le_bytes()).unwrap();
        for sample in 0..sample_count {
            let value = (TAU * frequency_hz * sample as f32 / sample_rate as f32).sin() * 0.5;
            let value = (value * i16::MAX as f32) as i16;
            file.write_all(&value.to_le_bytes()).unwrap();
        }
    }

    #[test]
    fn analyzes_lufs_and_spectrum_without_ffmpeg() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("tone.wav");
        write_wav(&path, 1000.0);
        let analysis = analyze_audio(&path, None).unwrap();
        assert_eq!(analysis.sample_rate, 48_000);
        assert_eq!(analysis.channels, 1);
        assert!(analysis.integrated_lufs.is_some());
        assert!(
            (analysis.highest_significant_frequency_hz - 1000.0).abs() < 150.0,
            "frequency was {} Hz",
            analysis.highest_significant_frequency_hz
        );
        assert!(analysis.duration_seconds > 0.49);
    }

    #[test]
    fn flags_lossy_spectral_cutoff_and_compares_waveforms() {
        let temp = tempfile::tempdir().unwrap();
        let original = temp.path().join("original.wav");
        let copy = temp.path().join("copy.wav");
        write_wav(&original, 1000.0);
        write_wav(&copy, 1000.0);
        let comparison = compare_audio_files(&original, &copy, None).unwrap();
        assert!(comparison.spectral_difference.unwrap() < 1e-8);
        assert!(comparison.loudness_delta_lufs.unwrap().abs() < 1e-8);
        let result = detect_fake_lossless(&original, 18_000, None).unwrap();
        assert!(result.suspected);
    }

    #[test]
    fn does_not_silently_replace_decoder_errors_with_missing_ffmpeg() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("corrupt.wav");
        std::fs::write(&path, b"not audio").unwrap();
        assert!(analyze_audio(&path, None).is_err());
    }
}

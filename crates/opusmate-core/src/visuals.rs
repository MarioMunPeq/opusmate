//! Datos ligeros para dibujar forma de onda y espectro medio en la interfaz.

use std::fs::File;
use std::path::Path;

use rustfft::FftPlanner;
use rustfft::num_complex::Complex;
use serde::{Deserialize, Serialize};
use symphonia::core::audio::sample::Sample;
use symphonia::core::codecs::audio::AudioDecoderOptions;
use symphonia::core::formats::probe::Hint;
use symphonia::core::formats::{FormatOptions, TrackType};
use symphonia::core::io::MediaSourceStream;
use symphonia::core::meta::MetadataOptions;

use crate::audio_analysis::probe_audio_info;
use crate::{CoreError, Result};

const FFT_SIZE: usize = 2048;
const SPECTRUM_BINS: usize = 64;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AudioVisuals {
    pub peaks: Vec<f32>,
    pub spectrum: Vec<f32>,
    pub duration_seconds: f64,
    pub sample_rate: u32,
}

/// Decodifica el archivo y devuelve picos normalizados y espectro medio.
pub fn audio_visuals(path: &Path, points: usize) -> Result<AudioVisuals> {
    let points = points.clamp(32, 2048);
    let duration = probe_audio_info(path)
        .ok()
        .and_then(|probe| probe.duration_seconds)
        .unwrap_or(0.0);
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

    let mut peaks = vec![0.0_f32; points];
    let mut samples = 0_u64;
    let mut sample_rate = 0_u32;
    let mut fft_planner = FftPlanner::<f32>::new();
    let mut fft = None;
    let mut window = Vec::with_capacity(FFT_SIZE);
    let mut spectrum = vec![0.0_f64; SPECTRUM_BINS];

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
        sample_rate = spec.rate();
        let channels = spec.channels().count().max(1);
        let mut interleaved = vec![f32::MID; decoded.samples_interleaved()];
        decoded.copy_to_slice_interleaved(&mut interleaved);

        for frame in interleaved.chunks(channels) {
            let mono = frame.iter().copied().sum::<f32>() / channels as f32;
            let estimate = if duration > 0.0 {
                (duration * sample_rate.max(1) as f64).max(1.0) as u128
            } else {
                sample_rate.max(1) as u128 * 60 * 60 * 3
            };
            let bucket = ((samples as u128 * points as u128) / estimate) as usize;
            let bucket = bucket.min(points - 1);
            peaks[bucket] = peaks[bucket].max(mono.abs());
            samples += 1;
            window.push(mono);
        }

        let planner = &mut fft_planner;
        let fft_ref = fft.get_or_insert_with(|| planner.plan_fft_forward(FFT_SIZE));
        while window.len() >= FFT_SIZE {
            let mut buffer = window
                .drain(..FFT_SIZE)
                .enumerate()
                .map(|(index, value)| {
                    let hann = 0.5
                        - 0.5
                            * ((2.0 * std::f32::consts::PI * index as f32) / (FFT_SIZE - 1) as f32)
                                .cos();
                    Complex::new(value * hann, 0.0)
                })
                .collect::<Vec<_>>();
            fft_ref.process(&mut buffer);
            for (bin, value) in buffer.iter().take(FFT_SIZE / 2).enumerate() {
                let target = ((bin * SPECTRUM_BINS) / (FFT_SIZE / 2)).min(SPECTRUM_BINS - 1);
                spectrum[target] += value.norm_sqr() as f64;
            }
        }
    }

    if samples == 0 || sample_rate == 0 {
        return Err(CoreError::Metadata(format!(
            "{} no contiene muestras de audio.",
            path.display()
        )));
    }

    // Reparte los picos en todo el ancho si la estimación de duración se quedó corta.
    let estimate = if duration > 0.0 {
        (duration * sample_rate as f64).max(1.0) as u128
    } else {
        sample_rate as u128 * 60 * 60 * 3
    };
    let used = ((samples as u128 * points as u128) / estimate) as usize;
    if used + 1 < points {
        let available = peaks[..=used.min(points - 1)].to_vec();
        for (index, peak) in peaks.iter_mut().enumerate() {
            let source = (index * available.len()) / points;
            *peak = available[source.min(available.len() - 1)];
        }
    }
    let max_peak = peaks.iter().copied().fold(0.0_f32, f32::max).max(0.0001);
    for peak in &mut peaks {
        *peak = (*peak / max_peak).clamp(0.0, 1.0);
    }

    let max_spectrum = spectrum.iter().copied().fold(0.0_f64, f64::max).max(0.0001);
    let spectrum = spectrum
        .iter()
        .map(|value| ((value / max_spectrum).sqrt() as f32).clamp(0.0, 1.0))
        .collect();

    Ok(AudioVisuals {
        peaks,
        spectrum,
        duration_seconds: samples as f64 / sample_rate as f64,
        sample_rate,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_missing_files() {
        let error = audio_visuals(Path::new("no-existe-opusmate.flac"), 64).unwrap_err();
        assert!(matches!(error, CoreError::Metadata(_)));
    }
}

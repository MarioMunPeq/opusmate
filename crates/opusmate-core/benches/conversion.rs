use std::f32::consts::TAU;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Command;

use criterion::{BatchSize, Criterion, black_box, criterion_group, criterion_main};
use opusmate_core::bitrate::BitrateChoice;
use opusmate_core::convert::{ConversionOptions, convert_file};
use opusmate_core::formats::OutputFormat;

fn write_wav(path: &Path) {
    let sample_rate = 48_000_u32;
    let samples = sample_rate;
    let data_size = samples * 2;
    let mut file = std::fs::File::create(path).unwrap();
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
    for index in 0..samples {
        let sample = (f32::sin(TAU * 440.0 * index as f32 / sample_rate as f32) * 5000.0) as i16;
        file.write_all(&sample.to_le_bytes()).unwrap();
    }
}

fn conversion_benchmark(criterion: &mut Criterion) {
    let ffmpeg = std::env::var_os("FFMPEG")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("ffmpeg"));
    let available = Command::new(&ffmpeg).arg("-version").output();
    assert!(
        available.is_ok_and(|output| output.status.success()),
        "Conversion benchmark requires FFmpeg; set FFMPEG to its executable path."
    );

    let fixture = tempfile::tempdir().unwrap();
    let source = fixture.path().join("tone.wav");
    write_wav(&source);
    criterion.bench_function("convert_wav_to_opus_1s", |bench| {
        bench.iter_batched(
            || tempfile::tempdir().unwrap(),
            |output| {
                let result = convert_file(&ConversionOptions {
                    source: source.clone(),
                    destination: output.path().join("tone.opus"),
                    format: OutputFormat::Opus,
                    quality: BitrateChoice::Preset(128),
                    source_kbps: None,
                    source_is_lossless: true,
                    copy_covers: false,
                    clean_tags: false,
                    normalize: false,
                    target_lufs: -18.0,
                    ffmpeg: ffmpeg.clone(),
                    dry_run: false,
                })
                .unwrap();
                black_box(result);
            },
            BatchSize::SmallInput,
        )
    });
}

criterion_group!(benches, conversion_benchmark);
criterion_main!(benches);

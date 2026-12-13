//! La conversión debe funcionar en un equipo sin ffprobe instalado.
//!
//! Este binario de integración se ejecuta en su propio proceso, así que puede
//! sustituir `PATH` sin afectar al resto de pruebas del workspace.

use std::path::{Path, PathBuf};
use std::process::Command;

use opusmate_core::bitrate::BitrateChoice;
use opusmate_core::convert::{ConversionOptions, ConversionStatus, convert_file};
use opusmate_core::formats::OutputFormat;

fn locate_ffmpeg() -> Option<PathBuf> {
    let status = Command::new("ffmpeg")
        .args(["-hide_banner", "-version"])
        .output()
        .ok()?;
    if !status.status.success() {
        return None;
    }
    let locator = if cfg!(windows) { "where" } else { "which" };
    let output = Command::new(locator).arg("ffmpeg").output().ok()?;
    if !output.status.success() {
        return None;
    }
    String::from_utf8_lossy(&output.stdout)
        .lines()
        .map(str::trim)
        .find(|line| !line.is_empty())
        .map(PathBuf::from)
        .filter(|path| path.is_file())
}

fn isolated_ffmpeg(ffmpeg: &Path, directory: &Path) -> PathBuf {
    let name = if cfg!(windows) {
        "ffmpeg.exe"
    } else {
        "ffmpeg"
    };
    let isolated = directory.join(name);
    if std::fs::hard_link(ffmpeg, &isolated).is_err() {
        std::fs::copy(ffmpeg, &isolated).unwrap();
    }
    isolated
}

fn make_mp3(ffmpeg: &Path, destination: &Path) {
    let output = Command::new(ffmpeg)
        .args([
            "-hide_banner",
            "-loglevel",
            "error",
            "-f",
            "lavfi",
            "-i",
            "anullsrc=r=44100:cl=stereo",
            "-t",
            "0.15",
            "-c:a",
            "libmp3lame",
            "-b:a",
            "128k",
            "-y",
        ])
        .arg(destination)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
}

#[test]
fn converts_thirteen_mp3_when_ffprobe_is_not_in_path() {
    let Some(ffmpeg) = locate_ffmpeg() else {
        eprintln!("FFmpeg no está disponible; se omite la prueba sin ffprobe.");
        return;
    };
    let temp = tempfile::tempdir().unwrap();
    let tools = temp.path().join("tools");
    std::fs::create_dir_all(&tools).unwrap();
    let isolated = isolated_ffmpeg(&ffmpeg, &tools);

    // Solo el directorio aislado y System32: no hay ffprobe en PATH.
    let mut paths = vec![tools.clone()];
    if cfg!(windows)
        && let Some(system_root) = std::env::var_os("SystemRoot")
    {
        paths.push(PathBuf::from(system_root).join("System32"));
    }
    let path_value = std::env::join_paths(paths).unwrap();
    // SAFETY: este binario de integración contiene una sola prueba y no hay
    // otros hilos ejecutando comandos mientras se cambia PATH.
    unsafe {
        std::env::set_var("PATH", &path_value);
    }
    assert!(
        Command::new("ffprobe").arg("-version").output().is_err(),
        "la prueba debe ejecutarse sin ffprobe en PATH"
    );

    let source_root = temp.path().join("origen");
    let output_root = temp.path().join("salida");
    std::fs::create_dir_all(&source_root).unwrap();
    for index in 0..13 {
        let source = source_root.join(format!("Tema {index:02}_spotdown.org.mp3"));
        make_mp3(&isolated, &source);
        let destination = output_root.join(format!("Tema {index:02}.opus"));
        let result = convert_file(&ConversionOptions {
            source,
            destination,
            format: OutputFormat::Opus,
            quality: BitrateChoice::Preset(64),
            source_kbps: None,
            source_is_lossless: false,
            copy_covers: false,
            clean_tags: false,
            normalize: false,
            target_lufs: -18.0,
            ffmpeg: isolated.clone(),
            dry_run: false,
        })
        .unwrap();
        assert_eq!(result.status, ConversionStatus::Converted);
        assert!(
            !result
                .warning_es
                .as_deref()
                .unwrap_or_default()
                .contains("ffprobe")
        );
    }
    assert_eq!(
        std::fs::read_dir(&output_root).unwrap().count(),
        13,
        "deben generarse los 13 Opus sin ffprobe"
    );
}

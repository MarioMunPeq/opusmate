use std::path::PathBuf;

/// Crea recursos provisionales de FFmpeg para que `cargo check`, `clippy` y los
/// tests no dependan de haber ejecutado antes `npm run prepare:ffmpeg`.
///
/// `prepare-ffmpeg.mjs` valida el tamaño del ejecutable y reemplaza cualquier
/// marcador por el binario real antes de empaquetar.
fn main() {
    let manifest = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap_or_default());
    let resources = manifest.join("target").join("ffmpeg-resources");
    let _ = std::fs::create_dir_all(&resources);

    let placeholders = [
        (
            "ffmpeg.exe",
            "Marcador provisional. Ejecuta `npm run prepare:ffmpeg` antes de empaquetar.",
        ),
        (
            "FFMPEG-LICENSE.txt",
            "Aviso de licencia provisional. Se reemplaza al preparar FFmpeg LGPL.",
        ),
    ];
    for (name, contents) in placeholders {
        let path = resources.join(name);
        if !path.exists() {
            let _ = std::fs::write(path, contents);
        }
    }

    println!("cargo:rerun-if-changed=build.rs");
    tauri_build::build()
}

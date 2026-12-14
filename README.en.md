<p align="center">
  <img src="docs/logo.svg" width="96" alt="OpusMate logo">
</p>

<h1 align="center">OpusMate</h1>

<p align="center"><strong>Convert your music to Opus: smaller files, same quality, clean metadata.</strong></p>

<p align="center">
  <a href="https://github.com/MarioMunPeq/opusmate/releases/latest"><img src="https://img.shields.io/github/v/release/MarioMunPeq/opusmate?style=for-the-badge&label=release" alt="Latest release"></a>
  <a href="LICENSE"><img src="https://img.shields.io/github/license/MarioMunPeq/opusmate?style=for-the-badge" alt="MIT license"></a>
  <a href="https://github.com/MarioMunPeq/opusmate/actions/workflows/ci.yml"><img src="https://img.shields.io/github/actions/workflow/status/MarioMunPeq/opusmate/ci.yml?branch=main&label=CI&style=for-the-badge" alt="CI status"></a>
  <img src="https://img.shields.io/badge/Windows-10%2F11-0078D4?style=for-the-badge&logo=windows&logoColor=white" alt="Windows 10 and 11">
</p>

OpusMate is a music converter and library organizer for Windows, built with a
Rust core, a CLI and a Tauri 2 desktop app. It converts audio to Opus to save
space, cleans watermark-like text from filenames and tags, and helps you manage
duplicates, covers, metadata and loudness.

> Documentación completa en español: [README.md](README.md).

## Features

- Convert to Opus, MP3, AAC and FLAC with 64–256 kbps presets, automatic mode
  and a bitrate cap for lossy sources.
- Clean watermarks such as `_spotdown.org`, `y2mate`, `ytmp3` and `(1)` suffixes
  from filenames and free-form tags without touching artist, album or title.
- Incremental SQLite library with search, filters, sorting and statistics.
- Metadata editing, R128 normalization, covers, duplicates, playlists,
  Artist/Album organization, CUE splitting and backups.
- Side-by-side comparison with size savings, waveform, spectrum and A/B
  playback.
- Real cooperative cancellation and a global progress bar for long tasks.
- Automatic updates from GitHub Releases for the installed build, with signature
  verification and restart. The portable build only shows the notice and links
  to the new release.

## Download

Use the [latest release](https://github.com/MarioMunPeq/opusmate/releases/latest).
The portable zip is recommended:

1. Download `OpusMate-portable.zip`.
2. Extract it to a writable folder.
3. Run `opusmate-app.exe`.

Data is stored in `./data` next to the executable. FFmpeg LGPL,
`LICENSE`, `FFMPEG-LICENSE.txt` and `THIRD-PARTY-NOTICES.md` are included.

If SmartScreen appears, choose **More info** → **Run anyway**. The NSIS
installer is available as an alternative for shortcuts and uninstallation.

The installed build checks `latest.json` from the latest GitHub Release in the
background at startup. When a newer version exists it shows a discreet notice;
**Update** downloads the installer, verifies its Tauri signature and restarts
the app, while **Later** hides the notice. The check can be disabled in Settings
or run manually from there. It stays silent when offline or when the endpoint
fails. The portable build never replaces itself: it only links to the release so
you can swap the folder while OpusMate is closed.

Requires Windows 10/11 64-bit.

## CLI

```powershell
opusmate-cli.exe --help
opusmate-cli.exe convert "D:\Music\track.flac" "D:\Music\Opus\track.opus" opus --quality auto --dry-run
opusmate-cli.exe convert-folder "D:\Music" "D:\Music\Opus" opus --quality 128 --threads 4
opusmate-cli.exe compare "D:\Music\track.flac" "D:\Music\Opus\track.opus"
```

## Build

Requirements: Rust 1.88+, Node.js 22, MSVC Build Tools and WebView2.

```powershell
cargo build --release -p opusmate-cli

cd apps\opusmate-app
npm ci
npm run tauri dev
npm run build:portable   # OpusMate-portable.zip
npm run tauri build      # NSIS installer
```

Checks: `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings`,
`cargo test --workspace`, `npm run lint`, `npm run build`.

## License

MIT. See [LICENSE](LICENSE), [FFMPEG-LICENSE.txt](FFMPEG-LICENSE.txt) and
[THIRD-PARTY-NOTICES.md](THIRD-PARTY-NOTICES.md). FFmpeg is bundled as an LGPL
build; GPL builds require different obligations.

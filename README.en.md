<p align="center">
  <img src="docs/logo.svg" width="112" alt="OpusMate logo">
</p>

<h1 align="center">OpusMate</h1>

<p align="center"><strong>Convert your music to Opus: smaller files, same quality, clean metadata.</strong></p>

<p align="center">
  <a href="https://github.com/MarioMunPeq/opusmate/releases/latest"><img src="https://img.shields.io/github/v/release/MarioMunPeq/opusmate?style=for-the-badge&label=release" alt="Latest release"></a>
  <a href="LICENSE"><img src="https://img.shields.io/github/license/MarioMunPeq/opusmate?style=for-the-badge" alt="MIT license"></a>
  <a href="https://github.com/MarioMunPeq/opusmate/actions/workflows/ci.yml"><img src="https://img.shields.io/github/actions/workflow/status/MarioMunPeq/opusmate/ci.yml?branch=main&label=CI&style=for-the-badge" alt="CI status"></a>
  <a href="Cargo.toml"><img src="https://img.shields.io/badge/Rust-1.88%2B-dea584?style=for-the-badge&logo=rust&logoColor=white" alt="Rust 1.88 or later"></a>
  <a href="https://tauri.app/"><img src="https://img.shields.io/badge/Tauri-2-24C8DB?style=for-the-badge&logo=tauri&logoColor=white" alt="Tauri 2"></a>
  <img src="https://img.shields.io/badge/Windows-10%2F11-0078D4?style=for-the-badge&logo=windows&logoColor=white" alt="Windows 10 and 11">
</p>

<p align="center">
  <a href="https://github.com/MarioMunPeq/opusmate/releases/latest/download/OpusMate-portable.zip"><img src="https://img.shields.io/badge/Download-portable-2ea44f?style=for-the-badge&logo=windows&logoColor=white" alt="Download the portable package"></a>
  <a href="https://github.com/MarioMunPeq/opusmate/releases/latest"><img src="https://img.shields.io/badge/Installer-NSIS-1f6feb?style=for-the-badge&logo=windows&logoColor=white" alt="Download the NSIS installer"></a>
</p>

<p align="center"><a href="README.md">Leer en español</a></p>

## Contents

- [What OpusMate is](#what-opusmate-is)
- [Demo and screenshots](#demo-and-screenshots)
- [What it does and why](#what-it-does-and-why)
- [Features](#features)
- [Download and installation](#download-and-installation)
- [Automatic updates](#automatic-updates)
- [Quick start](#quick-start)
- [CLI](#cli)
- [Performance](#performance)
- [Build from source](#build-from-source)
- [Repository structure](#repository-structure)
- [Roadmap](#roadmap)
- [Contributing](#contributing)
- [License and credits](#license-and-credits)

## What OpusMate is

OpusMate is a music converter and organizer for Windows. It has a standalone
Rust core, a CLI and a Tauri 2 desktop app built with React and TypeScript. It
converts your library to Opus so it takes up far less space without losing
audible quality, and along the way it cleans up metadata, covers and file
names.

It is designed for large folders: incremental scanning, parallel conversion,
a preview before touching anything and real cancellation when something takes
too long.
The left navigation groups tools and gives direct access to online lyrics and
cover searches; the inspector holds settings for the active operation.

OpusMate is developed and distributed for **Windows 10/11**. Version 0.10.0
brings navigation, conversion, library and reliability improvements; version
1.0 will focus on stability and reviewing the shipped packages.

Conversion queues are saved so they can be resumed after closing the app;
they can be paused between tracks and only failed files can be retried.
Settings includes a simulation mode for reviewing operations without applying
them, configurable undo-history retention and per-file undo.

## Demo and screenshots

> The screenshots below show the v0.8.5 interface. They will be replaced with
> Analog Studio captures before the redesigned UI is released; they do not
> represent the current working tree.

| Convert | Watermarks |
|:---:|:---:|
| ![Convert tab with source selection, output folder and options](docs/screenshots/convertir.png) | ![Watermarks tab with detection and cleanup of names and tags](docs/screenshots/marcas-agua.png) |

| Compare | Library |
|:---:|:---:|
| ![Comparison of waveform, spectrum, sizes and A/B listening](docs/screenshots/comparar.png) | ![Library with search, filters, sorting and pagination](docs/screenshots/biblioteca.png) |

| Metadata |
|:---:|
| ![Metadata editor with autofill, normalization and field audit](docs/screenshots/metadatos.png) |

<!-- Refresh docs/screenshots/*.png with real Analog Studio captures before publishing. -->

## What it does and why

- **Opus and space savings.** Opus delivers more quality per bitrate than MP3
  and takes a fraction of a FLAC or WAV. A 128 kbps setting is usually
  transparent for everyday listening and greatly reduces library size.
- **Watermark cleanup.** Detects and removes leftovers such as `_spotdown.org`,
  `y2mate`, `ytmp3`, URLs and `(1)` download suffixes in both file names and
  tags. It never alters identity fields such as artist, album, title, genre,
  year or track number just because they repeat.
- **Duplicates without surprises.** Compares by content, tags, name, duration
  or an optional fingerprint. Deletions are recoverable.
- **Covers and metadata.** Extract, embed, resize or search for covers; edit
  tags in bulk, fill them from the file name, audit incomplete fields and
  normalize text.
- **R128 normalization.** Adjusts the volume of Opus files by writing the Q7.8
  gain into `OpusHead`, with a configurable LUFS target.
- **Honest comparison.** Shows size, savings, loudness, waveform and average
  spectrum for the original and the conversion, with synchronized A/B
  listening.
- **Incremental library.** Stores the catalog in SQLite, avoids rescanning
  files that did not change and lets you search, filter and sort thousands of
  tracks.

## Features

| Section | What it does |
|---|---|
| **Convert** | Opus, MP3, AAC and FLAC; 64–256 kbps presets, automatic mode and a cap so it never exceeds the bitrate of a lossy source. Pause and resume queues, persistence after closing, and retry failed files. R128/LUFS, watermark cleanup, covers and file-name template options. Summary with savings and grouped reasons. |
| **Compare** | Size, savings, bitrate, loudness, waveform and average spectrum; A/B listening and detection of possible fake lossless files. |
| **Library** | Incremental SQLite scanning, statistics, search, filters, sorting, pagination and optional columns. |
| **Watermarks** | Detection in names and tags, configurable cleanup with `rules.example.toml`, dry-run and protection of identity fields. |
| **Metadata** | Bulk editing, autofill from file name, text normalization, incomplete-field audit, pruning and template-based renaming. |
| **Covers** | Extract, embed, remove, resize, search MusicBrainz/Cover Art Archive and cache thumbnails. |
| **Duplicates** | Search by content, tags, name, duration or optional acoustic fingerprint (`fpcalc`); recoverable moves. |
| **Tools** | Artist/Album organization, M3U/M3U8 playlists, direct CUE splitting to Opus, backups and restore. Global simulation mode prevents changes from being applied. |
| **CLI** | Every flow above from the terminal, with `--dry-run`, JSON/CSV reports and persistent configuration. |
| **Language** | Spanish and English interface, switched instantly from Settings; dates, sizes, numbers and plurals adapt to the language. |
| **Appearance** | Analog Studio redesign with Dark, Light or System theme, a left navigation rail, stage and inspector, transport bar and locally bundled fonts. Respects the operating system's reduced-motion preference. |
| **Theme and comfort** | `Ctrl+K` command palette, `Ctrl+,`, `Ctrl+O` and `Ctrl+1–9` shortcuts, per-tool settings remembered across sessions, system notification when tasks over 10 s finish, optional shutdown-on-finish (cancellable) and a “Convert with OpusMate” Windows Explorer context menu. |

## Download and installation

Download the latest version from
[Releases](https://github.com/MarioMunPeq/opusmate/releases/latest).

### Portable (recommended)

1. Download `OpusMate-portable.zip`.
2. Extract it to a folder you can write to.
3. Run `opusmate-app.exe`.

It includes FFmpeg LGPL, `LICENSE`, `FFMPEG-LICENSE.txt` and
`THIRD-PARTY-NOTICES.md`. Configuration, database, cache and backups are stored
in `data` next to the executable, so you can move the whole folder to another
computer without losing anything.

### NSIS installer

The installer adds shortcuts and an uninstaller. In that mode the data lives in
AppData. It is the alternative if you prefer a traditional installation.

### SmartScreen warning

Windows may show SmartScreen the first time because the executable is not
signed. Click **More info** and then **Run anyway**.

### Automatic updates

The NSIS-installed build checks GitHub Releases at startup, in the background
and without blocking the interface, for a newer version. If there is no
connection or the service fails, it shows no error. When it finds a newer
version, a discreet notice appears with the release notes and two buttons:

- **Update**: downloads the installer from the Release, verifies its
  cryptographic signature with the public key bundled in the app, installs it
  and restarts OpusMate.
- **Later**: hides the notice for this session.

In **Settings** you can disable the startup check and use **Check for updates**
to query it manually.

The check reads the `latest.json` file published in the latest Release:

```text
https://github.com/MarioMunPeq/opusmate/releases/latest/download/latest.json
```

That file provides the version, the notes, the installer URL and its signature.
The Release workflow generates `latest.json` and the installer `.sig`, and
publishes both alongside the portable package. The updater only installs
packages whose signature matches the app's public key.

The **portable** build never overwrites itself: it shows the same notice, but
the **View Release** button opens the download page so you can replace the
folder while OpusMate is closed. The `data` folder is preserved.

> **For the maintainer:** generate the key pair once with
> `npm run tauri signer generate -- -w $HOME\.tauri\opusmate.key`, paste the
> public key into `plugins.updater.pubkey` in
> `apps\opusmate-app\src-tauri\tauri.conf.json` and store the private key as the
> `TAURI_SIGNING_PRIVATE_KEY` and `TAURI_SIGNING_PRIVATE_KEY_PASSWORD`
> repository secrets. Without the private key the Release workflow fails with
> an explicit message. While the placeholder `PEGA_AQUÍ_LA_CLAVE_PÚBLICA` is
> still there, `tauri build --bundles nsis` will fail while signing the update
> artifacts; paste the real key before building the installer. Back up the key:
> if it is lost, existing installations can no longer update automatically.

### Requirements

- Windows 10 or 11 64-bit.
- About 200 MB free for the portable package with FFmpeg.
- WebView2 (included in Windows 11; Windows 10 can install it automatically).
- FFmpeg does not need to be installed: it is bundled. The CLI does look for it
  in `PATH` unless you pass `--ffmpeg`.

## Quick start

1. Open **Convert** and choose a folder or several files.
2. Adjust format, quality, output folder and options (R128, cleanup, covers and
   template).
3. Press **Convert** and review the summary: before/after, savings and skipped
   or failed files.

The preview shows the final path before anything is written. The global bar
shows the current file, speed, remaining time and lets you actually cancel.

In **Settings** you can choose the Dark, Light or System theme and the language.
The interface uses the Analog Studio design and follows the operating system's
reduced-motion preference. You can also enable the “Convert with OpusMate”
context menu for audio files and folders, and choose **Shut down the computer
when finished** for a conversion (with a cancellable 60 s countdown). Press
`Ctrl+K` to open the command palette with every action; each tool remembers its
settings across sessions.

## CLI

The CLI shares the same core as the app and accepts `--dry-run` to simulate
operations.

```powershell
# Show commands and options
opusmate-cli.exe --help

# Simulate converting one track without writing anything
opusmate-cli.exe convert "D:\Music\track.flac" "D:\Music\Opus\track.opus" opus --quality auto --dry-run

# Convert a folder in parallel while keeping the structure
opusmate-cli.exe convert-folder "D:\Music" "D:\Music\Opus" opus --quality 128 --threads 4

# Analyze files and generate a report
opusmate-cli.exe scan "D:\Music" --report "D:\Music\report.json"

# Compare an original and a conversion
opusmate-cli.exe compare "D:\Music\track.flac" "D:\Music\Opus\track.opus"

# Check watermark rules without modifying anything
opusmate-cli.exe watermarks clean "D:\Music" --rules rules.example.toml --dry-run
```

The CLI also includes `library`, `metadata`, `normalize`, `organize`, `covers`,
`cue`, `duplicates`, `playlist`, `backup`, `backups`, `restore`, `bitrate` and
`config`. Check `--help` on each command.

CLI conversion takes `clean_tags`, `normalize`, `copy_covers`, `target_lufs`,
the bitrate and the output folder from the persistent configuration when no
options are passed. You can change them with `opusmate-cli.exe config set` (see
`config --help`).

## Performance

Real measurements from the 0.5.0 build on the development machine. Times vary
with CPU, disk, file sizes and system load; they are not a speed promise.

| Measurement | Result |
|---|---:|
| `opusmate-app.exe` (release, without FFmpeg) | 14.12 MiB (14,807,552 bytes) |
| `opusmate-cli.exe` (release) | 10.41 MiB (10,915,840 bytes) |
| `OpusMate-portable.zip` (with FFmpeg LGPL) | 59.4 MiB (62,305,012 bytes) |
| NSIS installer | 44.50 MiB (46,666,429 bytes) |
| Test folder | 12 FLAC tracks of 90 s (18 min; 95.0 MiB) |
| Size before → after | 99,582,799 → 14,356,960 bytes (85.6% less) |
| Total conversion time | 19.3 s (1.6 s per track) |
| Average speed | 0.62 tracks/s; about 56× real time |
| Test machine | Intel Core i7-14700F (20 cores, 28 threads), 32 GB RAM, Windows 11 |

The test folder was generated with synthetic audio and converted with the
bundled FFmpeg LGPL 8.1.4 (`--quality 128 --threads 6`). The measurement covers
the full conversion, not the generation of the source files. Savings depend
heavily on the source: they are larger from FLAC or WAV than from an already
compressed MP3.

Conversion is dominated by FFmpeg. The core avoids redundant work: incremental
scanning, parallelism, skipping Opus files that do not improve their bitrate,
and measuring the source with `lofty` without launching `ffprobe` per file.

## Build from source

You need:

- Stable Rust 1.88 or later and **Visual Studio Build Tools** with the
  "Desktop development with C++" workload (MSVC).
- Node.js 22 and npm.
- WebView2 to run the app (Windows 11 includes it).

Build the CLI:

```powershell
cargo build --release -p opusmate-cli
.\target\release\opusmate-cli.exe --help
```

Start the app in development:

```powershell
cd apps\opusmate-app
npm ci
npm run tauri dev
```

Generate the portable package (downloads FFmpeg LGPL the first time):

```powershell
cd apps\opusmate-app
npm run build:portable
```

The result is `apps\opusmate-app\src-tauri\target\OpusMate-portable.zip`.

Generate the NSIS installer:

```powershell
cd apps\opusmate-app
npm run tauri build
```

### Checks

From the root:

```powershell
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

From `apps\opusmate-app`:

```powershell
npm run lint
npm run build
```

Rust tests use local fixtures and do not require FFmpeg to be installed. The
conversion test without `ffprobe` is skipped if FFmpeg is not found.

## Repository structure

```text
opusmate/
├─ crates/
│  ├─ opusmate-core/     Rust core: conversion, library, metadata, rules
│  └─ opusmate-cli/      CLI on top of the core
├─ apps/
│  └─ opusmate-app/      React + Tauri 2 interface and packaging
│     ├─ src/            Components, styles and translations
│     ├─ src-tauri/      Tauri commands, storage and configuration
│     └─ scripts/        FFmpeg preparation and portable package
├─ docs/                 Screenshots, demo and FFmpeg notes
├─ .github/              CI, release and issue templates
├─ CHANGELOG.md
├─ LICENSE
├─ FFMPEG-LICENSE.txt
├─ THIRD-PARTY-NOTICES.md
└─ rules.example.toml    Cleanup, watermark and text rules
```

## Roadmap

No fixed dates; open priorities:

- Saveable, reusable conversion profiles.
- Visual watermark rule editor.
- Library integrity verification and tag repair.
- More contextual help for choosing bitrate by use case (mobile, car,
  archive).
- Evaluate a single-executable mode, only if it does not complicate updates or
  license notices. See [docs/ffmpeg.md](docs/ffmpeg.md).

## Contributing

Contributions are welcome. Before opening a change, read
[CONTRIBUTING.md](CONTRIBUTING.md) and run the formatting, clippy, test and
frontend checks.

- [Report a bug](https://github.com/MarioMunPeq/opusmate/issues/new?template=bug.yml)
- [Suggest an idea](https://github.com/MarioMunPeq/opusmate/issues/new?template=sugerencia.yml)
- [Open a pull request](https://github.com/MarioMunPeq/opusmate/compare)

The interface is available in Spanish and English (the language can be changed
in Settings) and the business logic lives in `opusmate-core`, with no Tauri
dependencies.

## License and credits

OpusMate is released under the [MIT](LICENSE) license.

- **FFmpeg**: an LGPL build is bundled in the portable package and the
  installer. See [FFmpeg Legal](https://ffmpeg.org/legal.html) and
  [FFMPEG-LICENSE.txt](FFMPEG-LICENSE.txt). GPL builds require GPL compliance
  instead of LGPL.
- **Chromaprint / fpcalc**: optional for acoustic fingerprints; not
  redistributed.
- **rsgain**: optional and not redistributed; OpusMate's own R128 normalization
  does not need it.
- **lofty**, **Symphonia**, **Tauri**, **React** and the rest of the
  dependencies keep their original licenses. Details are in
  [THIRD-PARTY-NOTICES.md](THIRD-PARTY-NOTICES.md).

Thanks to the open-source projects that make OpusMate possible, and to everyone
who tests the app and reports problems.

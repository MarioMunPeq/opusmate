# Avisos de terceros

OpusMate se distribuye bajo licencia MIT (ver [LICENSE](LICENSE)). Este archivo
resume los componentes de terceros que pueden acompañar al ejecutable, al
paquete portátil o al instalador. Los textos completos de las licencias se
conservan en los archivos indicados y en los propios paquetes de cada
componente.

## FFmpeg (LGPL v3)

- Proyecto: <https://ffmpeg.org/>
- Información legal: <https://ffmpeg.org/legal.html>
- Compilación incluida: paquete LGPL de
  [FFmpeg-Builds](https://github.com/FFmpeg-Builds/FFmpeg-Builds/releases),
  Windows x64, `ffmpeg-n8.1.4-18-g22b33bc196-win64-lgpl-8.1.zip`
  (release `autobuild-2026-12-12-12-49`).
- Texto de licencia: [FFMPEG-LICENSE.txt](FFMPEG-LICENSE.txt).

El paquete portátil y el instalador copian `ffmpeg.exe` y su aviso de licencia.
FFmpeg se usa como ejecutable externo; no se enlaza estáticamente con
OpusMate. Si se sustituye por otra compilación, deben conservarse los avisos de
esa compilación y cumplirse sus obligaciones de licencia, fuentes y
componentes. Las compilaciones GPL requieren condiciones distintas de las
LGPL.

## Chromaprint / fpcalc (opcional, no incluido)

- Proyecto: <https://acoustid.org/chromaprint>

La búsqueda por huella acústica usa `fpcalc` si está instalado en el equipo.
OpusMate no lo redistribuye.

## rsgain (opcional, no incluido)

- Proyecto: <https://github.com/complexlogic/rsgain>

La normalización R128 propia de OpusMate no necesita `rsgain`. Si el usuario lo
instala para flujos externos, se aplican las condiciones de su proyecto.
OpusMate no redistribuye `rsgain`.

## Bibliotecas Rust y frontend

Las dependencias se declaran en [Cargo.toml](Cargo.toml),
[crates/opusmate-core/Cargo.toml](crates/opusmate-core/Cargo.toml) y
[apps/opusmate-app/package.json](apps/opusmate-app/package.json). Cada
dependencia conserva su licencia original. Entre las principales:

- [lofty](https://github.com/Serial-ATA/lofty-rs): lectura y escritura de
  etiquetas y propiedades de audio.
- [Symphonia](https://github.com/pdeljanov/Symphonia): decodificación y análisis
  de audio en Rust.
- [rusqlite](https://github.com/rusqlite/rusqlite): biblioteca SQLite local.
- [BLAKE3](https://github.com/BLAKE3-team/BLAKE3): huellas de contenido.
- [Tauri](https://tauri.app/): marco de la aplicación de escritorio.
- [React](https://react.dev/), [Vite](https://vite.dev/) y
  [Lucide](https://lucide.dev/): interfaz y recursos visuales.

## Servicios de metadatos

La búsqueda de carátulas puede consultar MusicBrainz y Cover Art Archive. Se
respetan sus límites de uso y su User-Agent identificativo. Los datos obtenidos
pertenecen a sus respectivas fuentes.

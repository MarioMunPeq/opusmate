# Avisos de terceros

OpusMate se distribuye bajo licencia MIT (ver [LICENSE](LICENSE)). Este archivo
resume los componentes de terceros que pueden acompañar al ejecutable, al
paquete portátil o al instalador. Los textos completos de las licencias se
conservan en los archivos indicados y en los propios paquetes de cada
componente.

## FFmpeg and its audio libraries

- Proyecto: <https://ffmpeg.org/>
- Información legal: <https://ffmpeg.org/legal.html>
- Compilación incluida: FFmpeg 8.1.4, Windows x64, fuente oficial fijada al
  commit `b591b1fc0f69af869a2462963b96ef8aeeb456b6`, configurada para los
  codecs y filtros de audio usados por OpusMate. Licencia LGPL 2.1 o posterior.
- Dependencias enlazadas estáticamente dentro de `ffmpeg.exe`: libopus 1.6.1
  (BSD-3-Clause), LAME 4.1 (LGPL 2.0 o posterior) y mpg123 1.34.1
  (LGPL 2.1 o posterior).
- Los textos completos de licencia y las notas de compilación se incluyen en
  [FFMPEG-LICENSE.txt](FFMPEG-LICENSE.txt), junto a `ffmpeg.exe` en el
  instalador y en el paquete portátil.
- Código fuente: [FFmpeg 8.1.4](https://github.com/FFmpeg/FFmpeg/tree/b591b1fc0f69af869a2462963b96ef8aeeb456b6);
  el script de configuración se conserva en `apps/opusmate-app/scripts/`.

El paquete portátil y el instalador copian `ffmpeg.exe` y su aviso de licencia.
FFmpeg se usa como ejecutable externo; sus bibliotecas internas se enlazan
estáticamente dentro de ese proceso. Si se sustituye el binario, hay que
actualizar los avisos y revisar las obligaciones de licencia y fuentes. Las
compilaciones GPL requieren condiciones distintas de las LGPL.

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

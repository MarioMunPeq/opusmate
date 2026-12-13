# FFmpeg en OpusMate

OpusMate usa FFmpeg solo como herramienta externa. La app y la CLI siguen
funcionando sin él para las tareas que dependen de Symphonia, pero la conversión,
la normalización R128 y el análisis de respaldo lo necesitan.

## Compilación incluida actualmente

`npm run prepare:ffmpeg` descarga y copia el paquete oficial de
[FFmpeg-Builds](https://github.com/FFmpeg-Builds/FFmpeg-Builds/releases):

| Dato | Valor |
| --- | --- |
| Paquete | `ffmpeg-n8.1.4-18-g22b33bc196-win64-lgpl-8.1.zip` |
| Release | `autobuild-2026-12-12-12-49` |
| Licencia | LGPL v3 (compilación sin componentes GPL) |
| Plataforma | Windows x64 |
| SHA-256 del ZIP | `8b43d6bc05e0a33522d25bcb85c8ac850a4d488e129160f4db833c260fe99066` |
| Tamaño de `ffmpeg.exe` | 134.102.528 bytes (127,9 MiB) |
| Aviso incluido | `FFMPEG-LICENSE.txt` junto al ejecutable |

La URL está fijada a una release concreta para que la descarga sea reproducible.
El script exige un tamaño mínimo, comprueba el SHA-256, reintenta hasta tres
veces y extrae el ZIP con `tar -xf`, usando `adm-zip` como respaldo. CI y release
cachean la carpeta preparada con una clave basada en esa misma versión.

El aviso de licencia se copia siempre al paquete portátil y al instalador. Si se
sustituye el binario hay que conservar el aviso de la nueva compilación y revisar
sus obligaciones de fuentes y componentes.

## Compilación recortada (opcional)

No se distribuye una compilación recortada porque el binario actual (127,9 MiB)
no está **significativamente** por debajo de 127 MB. Solo conviene adoptarla si
queda claramente por debajo de ese umbral (el script exige menos de 110 MiB) y
tras probar todas las rutas de audio.

Una compilación mínima para OpusMate necesita, como referencia:

- Codificadores: `libopus`, `libmp3lame`, `aac`, `flac`, `pcm_s16le`,
  `pcm_s24le`.
- Decodificadores de entrada: `mp3`, `aac`, `alac`, `flac`, `opus`, `vorbis`,
  `wmav1`, `wmav2`, `wmapro`, `ape`, `pcm_*` y los usados por los contenedores
  `mp3`, `mov`, `flac`, `ogg`, `wav`, `asf`, `ape`, `aiff`.
- Filtros: `aresample`, `loudnorm`, `volume`, `atrim`, `asetpts` y `anull`.
- Demuxers/muxers: `mp3`, `mov`, `flac`, `ogg`, `wav`, `asf`, `ape`, `aiff`,
  `ipod`, `opus`.
- Protocolo `file`; no hace falta red dentro de FFmpeg.

Ejemplo orientativo de configuración (ajustar a la versión de FFmpeg y a las
pruebas reales):

```sh
./configure \
  --disable-everything --disable-network --disable-doc --disable-debug \
  --enable-protocol=file \
  --enable-encoder=libopus,libmp3lame,aac,flac,pcm_s16le,pcm_s24le \
  --enable-decoder=mp3,aac,alac,flac,opus,vorbis,wmav1,wmav2,wmapro,ape,pcm_s16le,pcm_s24le \
  --enable-filter=aresample,loudnorm,volume,atrim,asetpts,anull \
  --enable-demuxer=mp3,mov,flac,ogg,wav,asf,ape,aiff \
  --enable-muxer=mp3,mov,flac,ogg,wav,asf,ape,aiff,ipod,opus \
  --enable-parser=aac,flac,mpegaudio,opus,vorbis \
  --enable-libopus --enable-libmp3lame
```

Para usar un archivo propio sin tocar el script:

```powershell
$env:OPUSMATE_FFMPEG_ARCHIVE = "https://…/ffmpeg-recortado.zip"
npm run prepare:ffmpeg
```

El script comprueba el tamaño resultante y **falla** si el paquete recortado no
baja de 110 MiB. Después hay que ejecutar la batería completa de pruebas y una
conversión real a Opus, MP3, AAC y FLAC antes de publicar.

## Modo ejecutable único (no activado)

Empaquetar FFmpeg comprimido dentro de `opusmate-app.exe` y extraerlo en
`./data` la primera vez es posible, pero no es el modo por defecto.

Ventajas:

- Un solo archivo para descargar y mover.
- Menos riesgo de que el usuario separe el ejecutable y `ffmpeg.exe`.

Inconvenientes:

- El ejecutable crece decenas de MB y tarda más en arrancar la primera vez.
- La extracción escribe ~128 MiB; antivirus y SmartScreen pueden marcarla.
- Si `./data` es de solo lectura o está en una unidad lenta, la app necesita un
  plan B y un mensaje claro.
- Complica las actualizaciones y la verificación del aviso LGPL.

Decisión: mantener el paquete portátil actual (ejecutable + FFmpeg + licencia) y
dejar el ejecutable único como mejora opcional futura.

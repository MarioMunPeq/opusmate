# FFmpeg en OpusMate

OpusMate usa FFmpeg solo como herramienta externa. La app y la CLI siguen
funcionando sin él para las tareas que dependen de Symphonia, pero la conversión,
la normalización R128 y el análisis de respaldo lo necesitan.

## Compilación incluida

La versión reducida se compila desde el código fuente oficial con
[`build-ffmpeg-trimmed.sh`](../apps/opusmate-app/scripts/build-ffmpeg-trimmed.sh)
y se usa en CI, el instalador y el paquete portátil.

| Dato | Valor |
| --- | --- |
| FFmpeg | 8.1.4, commit `b591b1fc0f69af869a2462963b96ef8aeeb456b6` |
| Plataforma/toolchain | Windows x64, MSYS2 UCRT64 |
| Licencia FFmpeg | LGPL 2.1 o posterior; sin componentes GPL |
| Dependencias estáticas | libopus 1.6.1, LAME 4.1, mpg123 1.34.1 |
| `ffmpeg.exe` anterior | 134.102.528 bytes |
| `ffmpeg.exe` reducido | 5.320.192 bytes |
| Reducción del ejecutable | 128.782.336 bytes (96,03 %) |
| ZIP portátil actual (app + FFmpeg + avisos) | 9.288.446 bytes |

El build conserva salida Opus/MP3/AAC/FLAC y decodificación de MP3, AAC,
ALAC, FLAC, Opus, Vorbis, WMA, APE, AIFF y PCM. FFmpeg queda sin red, ffprobe
ni ffplay. Los filtros `loudnorm`, `aresample` y `volume` siguen disponibles.
También se incluye `lavfi/anullsrc` para los tests que generan audio sintético.

MSYS2 necesita GCC UCRT64, make, NASM, YASM, pkgconf, libopus y LAME. El script
valida el commit y las versiones de las bibliotecas, compila con optimización
de tamaño, strip y garbage collection de secciones, copia FFmpeg y genera un
aviso combinado para LGPL y las bibliotecas enlazadas. `npm run prepare:ffmpeg`
lo compila automáticamente si MSYS2 está instalado; CI y release configuran
ese entorno y cachean el recurso bajo una clave separada de la compilación
anterior.

La compilación se verificó con tests del workspace y conversiones desde WAV,
MP3, AAC, M4A, FLAC, OGG, OPUS, WMA y AIFF; también se comprobó salida a los
cuatro formatos y `loudnorm`. APE queda en la lista de decodificadores, aunque
no se encontró un fixture APE local para una conversión real de extremo a
extremo.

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

# opusmate

Convierte tu música a **Opus** con `ffmpeg`, limpia las marcas que dejan webs
como spotdown o y2mate con `mutagen` y normaliza el volumen con `rsgain`
(ReplayGain). Los originales no se tocan.

Nació como un script suelto (`a_opus.py`) y ahora es un paquete instalable con
una CLI basada en `typer` + `rich` y una interfaz gráfica opcional
(`customtkinter`). Toda la lógica vive en `opusmate.core`, sin depender de la
terminal, para poder reutilizarla desde la GUI, un servidor o un script.

## Características

- Conversión de `mp3`, `m4a`, `flac`, `wav`, `ogg`, `wma` y `aac` a Opus VBR.
- Conversión **en paralelo** (`--jobs`).
- Presets de calidad (`movil`, `calidad`, `ahorro`) o bitrate manual (`--kbps`).
- **Búsqueda recursiva** conservando la estructura de subcarpetas en la salida.
- Limpieza de tags configurable mediante un archivo **TOML**; las reglas de
  spotdown/y2mate vienen incluidas por defecto.
- Renombrado con plantilla, por ejemplo `{artist} - {title}`.
- Copia de la carátula incrustada del archivo original.
- **`--dry-run`** para ver qué haría sin escribir nada.
- Salta los archivos que ya tienen su `.opus` y marca como fallidos los que
  ffmpeg no puede leer (posibles archivos corruptos).
- Comprobación de `ffmpeg` y `rsgain` al arrancar, con mensajes de ayuda.
- Barra de progreso y tabla resumen en la terminal.
- **Interfaz gráfica** con arrastrar y soltar, progreso, cancelación y registro
  de lo que va haciendo.
- **`.exe` de Windows** con ffmpeg y rsgain incluidos (ver la sección de
  compilación más abajo).

## Requisitos

- Python 3.10 o superior.
- [`ffmpeg`](https://ffmpeg.org/) en el `PATH` (incluye `ffprobe`).
- [`rsgain`](https://github.com/complexlogic/rsgain/releases) para normalizar el
  volumen. Si no está, la conversión funciona igual, pero avisa de que no se
  normalizó.

En Windows:

```powershell
winget install Gyan.FFmpeg
# rsgain: descarga el .exe y ponlo en el PATH, o usa --rsgain RUTA
```

Si usas el `.exe` de Windows, no necesitas instalar nada de esto: el ejecutable
ya incluye ffmpeg y rsgain.

## Instalación

Desde el repositorio:

```powershell
git clone https://github.com/tu-usuario/opusmate.git
cd opusmate
python -m venv .venv
.venv\Scripts\Activate.ps1
pip install .
```

Para desarrollo (incluye pytest y ruff):

```powershell
pip install -e ".[dev]"
```

Opcional: instala el extra `covers` para que Pillow rellene el ancho y alto de
las carátulas incrustadas (sin él, la carátula se copia igualmente):

```powershell
pip install ".[covers]"
```

Para usar la interfaz gráfica, instala el extra `gui`:

```powershell
pip install ".[gui]"
opusmate gui
# o directamente:
opusmate-gui
```

También puedes instalarlo como herramienta aislada con
[`pipx`](https://pipx.pypa.io/):

```powershell
pipx install .
```

Comprueba que funciona:

```powershell
opusmate --help
opusmate --version
```

## Uso

### Interfaz gráfica

```powershell
opusmate gui
# equivalente al punto de entrada dedicado:
opusmate-gui
```

Arrastra una carpeta o varios archivos de audio a la ventana. Por defecto la
salida es `opus` dentro de la carpeta de entrada (puedes cambiarla), el preset
es `Móvil` y se activan la normalización y la limpieza de tags.

Pulsa **Convertir**: la conversión corre en un hilo aparte, así que la ventana
no se congela, y el log muestra cada archivo. **Cancelar** detiene las
conversiones en curso y descarta las que aún no habían empezado. Al terminar
verás el resumen (convertidas, saltadas y fallidas) y podrás abrir la carpeta
con **Abrir carpeta**.

### Convertir

```powershell
# Toda la carpeta (y subcarpetas) a la carpeta "opus" de la entrada
opusmate convert "D:\Musica"

# Elegir salida y preset
opusmate convert "D:\Musica" -o "D:\Musica\Opus" --preset movil

# Bitrate manual y 6 conversiones en paralelo
opusmate convert "D:\Musica" --kbps 192 --jobs 6

# Simular sin escribir nada
opusmate convert "D:\Musica" --preset calidad --dry-run

# Sin normalizar / sin limpiar tags / sin carátulas
opusmate convert album --no-normalize --no-clean --no-covers

# Plantilla de nombre personalizada
opusmate convert album --template "{track}. {artist} - {title}"
```

Por defecto la salida es `<entrada>/opus` (si la entrada es un archivo, se usa
su carpeta: `<carpeta del archivo>/opus`). Si la entrada es una carpeta, se
reproduce su estructura:

```
D:\Musica\Artista\Album\01 - Tema.flac
  -> D:\Musica\opus\Artista\Album\Artista - Tema.opus
```

Los archivos existentes se saltan salvo que uses `--overwrite`.

### Limpiar tags

```powershell
# Limpieza con las reglas de serie
opusmate clean "D:\Musica\Opus"

# Usar un TOML propio y ver los cambios sin guardarlos
opusmate clean "D:\Musica\Opus" --rules rules.toml --dry-run
```

### Normalizar volumen

```powershell
opusmate normalize "D:\Musica\Opus"

# Indicar dónde está rsgain
opusmate normalize "D:\Musica\Opus" --rsgain "C:\Tools\rsgain\rsgain.exe"
```

Se usa el modo pista (sin álbum) y se saltan los archivos que ya tengan
ReplayGain. Si la entrada es una carpeta, se usa el modo `easy` de rsgain
(recursivo y con 4 hilos); si son archivos concretos, el modo `custom`.

### Escanear y detectar corrupción

```powershell
# Decodifica el audio completo para detectar archivos corruptos
opusmate scan "D:\Musica"

# Análisis rápido (solo comprueba que se pueden abrir)
opusmate scan "D:\Musica" --quick
```

### Presets

| Preset    | Bitrate | Pensado para                                  |
|-----------|---------|-----------------------------------------------|
| `ahorro`  | 64 kbps | Podcasts, audiolibros, almacenamiento limitado |
| `movil`   | 96 kbps | Móvil, auriculares normales                    |
| `calidad` | 160 kbps| Equipos decentes, archivos algo más grandes    |

Sin `--preset` ni `--kbps` se usa el bitrate histórico del script: **128 kbps**.

## Windows: aplicación `.exe`

El ejecutable es autónomo: no necesita Python, ni ffmpeg, ni rsgain instalados
en el equipo.

Para compilarlo necesitas Windows, Python 3.10 o superior y conexión a
internet. Desde la raíz del repositorio:

```powershell
.\build_exe.ps1
```

El script instala las dependencias de compilación, descarga ffmpeg y rsgain
para Windows en `build/vendor` (solo la primera vez) y genera:

```
dist\opusmate.exe
```

Haz doble clic en `opusmate.exe` para abrir la interfaz gráfica. En el primer
arranque el ejecutable extrae sus binarios internos a una carpeta temporal, por
lo que puede tardar unos segundos.

Opciones útiles:

```powershell
.\build_exe.ps1 -Force     # vuelve a descargar ffmpeg y rsgain
.\build_exe.ps1 -OneDir    # genera dist\opusmate\ en vez de un único .exe
python build_exe.py        # si ya tienes las dependencias instaladas
```

Los binarios descargados (`build/vendor`), el icono generado y el resultado
(`dist/`) están en `.gitignore`: no se suben al repositorio. En tiempo de
ejecución, opusmate busca ffmpeg, ffprobe y rsgain primero dentro del paquete y
después en el `PATH`.

## Reglas de limpieza (TOML)

`opusmate` incluye las reglas de spotdown/y2mate. Puedes copiar
[`rules.example.toml`](rules.example.toml) y adaptarlo:

```toml
# Expresiones regulares que se eliminan de los tags
patterns = [
  'https?://\S*spotdown\S*',
  '\[?\s*spotdownloader\.com\s*\]?',
  '_?spotdown\.org',
  '\[?\s*y2mate[^\]\s]*\]?',
]

# Campos que se borran si al limpiarlos quedan vacíos
free_fields = ["comment", "comments", "description", "url", "website", "www", "purl"]

# Caracteres que se recortan de los extremos
trim_chars = " ._-"
```

También se acepta una sección `[cleanup]` con las mismas claves:

```toml
[cleanup]
patterns = ['\[PROMO\]']
free_fields = ["comment"]
```

Las expresiones se aplican sin distinguir mayúsculas/minúsculas. Los campos que
no están en `free_fields` se conservan intactos si quedan vacíos, para no
perder información.

## Plantillas de nombre

Campos disponibles:

| Campo      | Contenido                          |
|------------|------------------------------------|
| `{artist}` | Artista(s), separados por coma     |
| `{title}`  | Título                             |
| `{album}`  | Álbum                              |
| `{track}`  | Número de pista                    |
| `{original}` | Nombre del archivo original      |

La plantilla por defecto es `{artist} - {title}`. Si no hay título, se usa el
nombre original quitando un posible prefijo numérico (`01 - Tema` → `Tema`).
Los caracteres no válidos para un nombre de archivo se sustituyen o eliminan.

## Estructura del proyecto

```
src/opusmate/
├── cli.py              # CLI con typer + rich
├── gui.py              # interfaz gráfica (customtkinter + tkinterdnd2)
└── core/
    ├── convert.py      # ffmpeg y comprobación de herramientas
    ├── covers.py       # extracción e incrustación de carátulas
    ├── files.py        # búsqueda recursiva de audio y salida por defecto
    ├── naming.py       # plantillas y nombres seguros
    ├── pipeline.py     # planificación, cancelación y conversión en paralelo
    ├── presets.py      # presets de bitrate
    ├── replaygain.py   # rsgain
    ├── scan.py         # análisis y detección de corrupción
    ├── tags.py         # lectura de metadatos y limpieza de tags
    └── tools.py        # localización de binarios empaquetados
build_exe.py            # compila dist/opusmate.exe con PyInstaller
build_exe.ps1           # atajo de compilación para Windows
```

`opusmate.core` no importa nada de la CLI ni de la GUI: se puede reutilizar
desde cualquier interfaz.

## Desarrollo

```powershell
pip install -e ".[dev]"
pytest
ruff check .
```

El repositorio incluye GitHub Actions para ejecutar tests en Linux y Windows
(3.10–3.14) y `ruff` en cada push y pull request.

## Licencia

MIT. Consulta [LICENSE](LICENSE).

El antiguo script `a_opus.py` se conserva en la raíz como referencia histórica
del comportamiento original.

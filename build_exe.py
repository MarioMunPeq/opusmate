"""Compila ``dist/opusmate.exe`` para Windows con ffmpeg y rsgain incluidos.

Uso típico::

    .\\build_exe.ps1

o, si ya tienes las dependencias instaladas::

    python build_exe.py

Los binarios descargados se guardan en ``build/vendor`` y no se suben al
repositorio (está en ``.gitignore``).
"""

from __future__ import annotations

import argparse
import json
import os
import shutil
import subprocess
import sys
import tempfile
import urllib.request
import zipfile
from pathlib import Path

ROOT = Path(__file__).resolve().parent
BUILD_DIR = ROOT / "build"
VENDOR_DIR = BUILD_DIR / "vendor"
DIST_DIR = ROOT / "dist"

FFMPEG_URL = "https://www.gyan.dev/ffmpeg/builds/ffmpeg-release-essentials.zip"
RSGAIN_API = "https://api.github.com/repos/complexlogic/rsgain/releases/latest"
USER_AGENT = "opusmate-build"


def download(url: str, destination: Path) -> Path:
    """Descarga ``url`` mostrando un progreso sencillo."""
    destination.parent.mkdir(parents=True, exist_ok=True)
    request = urllib.request.Request(url, headers={"User-Agent": USER_AGENT})
    print(f"Descargando {url}")
    with urllib.request.urlopen(request, timeout=120) as response:
        total = int(response.headers.get("Content-Length") or 0)
        received = 0
        last_marker = -1
        with destination.open("wb") as handle:
            while chunk := response.read(1024 * 256):
                handle.write(chunk)
                received += len(chunk)
                if total:
                    percent = received * 100 // total
                    marker = percent // 5
                    if marker != last_marker or received == total:
                        last_marker = marker
                        mib = received / (1024 * 1024)
                        total_mib = total / (1024 * 1024)
                        print(
                            f"\r  {percent:3d}% · {mib:6.1f} / {total_mib:.1f} MB",
                            end="",
                            flush=True,
                        )
    print()
    return destination


def select_rsgain_asset(assets: list[dict[str, object]]) -> str:
    """Elige el zip win64 de la lista de assets de una release de rsgain."""
    for asset in assets:
        name = str(asset.get("name", ""))
        if name.startswith("rsgain-") and "-win64" in name and name.endswith(".zip"):
            url = asset.get("browser_download_url")
            if url:
                return str(url)
    raise RuntimeError("La última release de rsgain no incluye un paquete win64")


def latest_rsgain_url() -> str:
    """Consulta la API de GitHub para obtener el rsgain win64 más reciente."""
    request = urllib.request.Request(RSGAIN_API, headers={"User-Agent": USER_AGENT})
    with urllib.request.urlopen(request, timeout=60) as response:
        payload = json.load(response)
    return select_rsgain_asset(list(payload.get("assets", [])))


def extract_zip(archive: Path, destination: Path) -> None:
    """Extrae un zip en ``destination``."""
    destination.mkdir(parents=True, exist_ok=True)
    with zipfile.ZipFile(archive) as bundle:
        bundle.extractall(destination)


def prepare_ffmpeg(vendor: Path = VENDOR_DIR, *, force: bool = False) -> Path:
    """Descarga y deja ``ffmpeg.exe`` y ``ffprobe.exe`` en ``vendor/bin``."""
    bin_dir = vendor / "bin"
    ffmpeg = bin_dir / "ffmpeg.exe"
    ffprobe = bin_dir / "ffprobe.exe"
    if ffmpeg.is_file() and ffprobe.is_file() and not force:
        print(f"ffmpeg ya está en {bin_dir}")
        return bin_dir

    with tempfile.TemporaryDirectory(prefix="opusmate-ffmpeg-") as temp_name:
        temp = Path(temp_name)
        archive = download(FFMPEG_URL, temp / "ffmpeg.zip")
        extracted = temp / "extracted"
        extract_zip(archive, extracted)

        source_ffmpeg = next(extracted.rglob("ffmpeg.exe"), None)
        source_ffprobe = next(extracted.rglob("ffprobe.exe"), None)
        if source_ffmpeg is None or source_ffprobe is None:
            raise RuntimeError("El paquete de ffmpeg no contiene ffmpeg.exe y ffprobe.exe")

        bin_dir.mkdir(parents=True, exist_ok=True)
        shutil.copy2(source_ffmpeg, ffmpeg)
        shutil.copy2(source_ffprobe, ffprobe)

    print(f"ffmpeg listo en {bin_dir}")
    return bin_dir


def prepare_rsgain(vendor: Path = VENDOR_DIR, *, force: bool = False) -> Path:
    """Descarga rsgain (exe, DLLs y presets) en ``vendor/rsgain``."""
    rsgain_dir = vendor / "rsgain"
    if (rsgain_dir / "rsgain.exe").is_file() and not force:
        print(f"rsgain ya está en {rsgain_dir}")
        return rsgain_dir

    url = latest_rsgain_url()
    with tempfile.TemporaryDirectory(prefix="opusmate-rsgain-") as temp_name:
        temp = Path(temp_name)
        archive = download(url, temp / "rsgain.zip")
        extracted = temp / "extracted"
        extract_zip(archive, extracted)

        source_exe = next(extracted.rglob("rsgain.exe"), None)
        if source_exe is None:
            raise RuntimeError("El paquete de rsgain no contiene rsgain.exe")

        if rsgain_dir.exists():
            shutil.rmtree(rsgain_dir)
        shutil.copytree(source_exe.parent, rsgain_dir)

    print(f"rsgain listo en {rsgain_dir}")
    return rsgain_dir


def create_icon(path: Path) -> Path:
    """Genera un icono .ico sencillo con Pillow (anillo + play)."""
    try:
        from PIL import Image, ImageDraw
    except ImportError as exc:  # pragma: no cover - depende del entorno de build
        raise SystemExit(
            'Falta Pillow para generar el icono. Instala el extra: pip install ".[build]"'
        ) from exc

    size = 256
    image = Image.new("RGBA", (size, size), (0, 0, 0, 0))
    draw = ImageDraw.Draw(image)
    draw.rounded_rectangle((8, 8, size - 8, size - 8), radius=60, fill=(30, 64, 175, 255))
    draw.ellipse((62, 62, 194, 194), outline=(255, 255, 255, 255), width=22)
    draw.polygon([(112, 92), (112, 164), (172, 128)], fill=(255, 255, 255, 255))

    path.parent.mkdir(parents=True, exist_ok=True)
    image.save(
        path,
        sizes=[(16, 16), (24, 24), (32, 32), (48, 48), (64, 64), (128, 128), (256, 256)],
    )
    return path


def check_tool(executable: Path, flag: str) -> None:
    """Comprueba que un binario descargado se puede ejecutar."""
    try:
        result = subprocess.run(
            [str(executable), flag],
            capture_output=True,
            text=True,
            encoding="utf-8",
            errors="replace",
            timeout=30,
        )
    except OSError as exc:
        raise RuntimeError(f"No se pudo ejecutar {executable}: {exc}") from exc
    lines = (result.stdout or result.stderr).splitlines()
    version = lines[0].strip() if lines else "sin versión"
    print(f"  {executable.name}: {version}")


def pyinstaller_args(vendor: Path, icon: Path, *, onefile: bool) -> list[str]:
    """Construye los argumentos de PyInstaller, incluidos los binarios."""
    launcher = BUILD_DIR / "launcher.py"
    BUILD_DIR.mkdir(parents=True, exist_ok=True)
    launcher.write_text(
        "from opusmate.gui import main\n\nif __name__ == '__main__':\n    main()\n",
        encoding="utf-8",
    )

    args = [
        "--noconfirm",
        "--clean",
        "--windowed",
        "--name",
        "opusmate",
        "--icon",
        str(icon),
        "--paths",
        str(ROOT / "src"),
        "--distpath",
        str(DIST_DIR),
        "--workpath",
        str(BUILD_DIR / "pyinstaller"),
        "--specpath",
        str(BUILD_DIR),
        "--collect-all",
        "customtkinter",
        "--collect-all",
        "tkinterdnd2",
        "--collect-submodules",
        "mutagen",
    ]
    if onefile:
        args.append("--onefile")

    bin_dir = vendor / "bin"
    args.extend(
        [
            "--add-binary",
            f"{bin_dir / 'ffmpeg.exe'}{os.pathsep}bin",
            "--add-binary",
            f"{bin_dir / 'ffprobe.exe'}{os.pathsep}bin",
        ]
    )

    rsgain_dir = vendor / "rsgain"
    for item in sorted(rsgain_dir.iterdir()):
        if item.suffix.lower() in {".exe", ".dll"}:
            args.extend(["--add-binary", f"{item}{os.pathsep}rsgain"])
    presets = rsgain_dir / "presets"
    if presets.is_dir():
        args.extend(["--add-data", f"{presets}{os.pathsep}rsgain/presets"])

    args.append(str(launcher))
    return args


def build(vendor: Path, *, force: bool = False, onefile: bool = True) -> Path:
    """Prepara binarios, icono y lanza PyInstaller."""
    if os.name != "nt":
        raise SystemExit("El .exe de Windows solo se puede compilar en Windows.")

    prepare_ffmpeg(vendor, force=force)
    prepare_rsgain(vendor, force=force)
    check_tool(vendor / "bin" / "ffmpeg.exe", "-version")
    check_tool(vendor / "rsgain" / "rsgain.exe", "--version")

    icon = create_icon(BUILD_DIR / "opusmate.ico")

    try:
        import PyInstaller.__main__
    except ImportError as exc:  # pragma: no cover - depende del entorno de build
        raise SystemExit('Falta PyInstaller. Instala el extra: pip install ".[build]"') from exc

    command = pyinstaller_args(vendor, icon, onefile=onefile)
    print("Ejecutando PyInstaller…")
    PyInstaller.__main__.run(command)

    executable = DIST_DIR / "opusmate.exe"
    if not onefile:
        executable = DIST_DIR / "opusmate" / "opusmate.exe"
    if not executable.is_file():
        raise SystemExit("PyInstaller terminó pero no se encontró el ejecutable")
    return executable


def main(argv: list[str] | None = None) -> None:
    if hasattr(sys.stdout, "reconfigure"):
        sys.stdout.reconfigure(line_buffering=True)

    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "--vendor-dir",
        type=Path,
        default=VENDOR_DIR,
        help="Dónde guardar ffmpeg y rsgain (por defecto: build/vendor).",
    )
    parser.add_argument(
        "--force",
        action="store_true",
        help="Vuelve a descargar ffmpeg y rsgain aunque ya existan.",
    )
    parser.add_argument(
        "--onedir",
        action="store_true",
        help="Genera una carpeta con el ejecutable en vez de un único .exe.",
    )
    args = parser.parse_args(argv)

    executable = build(args.vendor_dir, force=args.force, onefile=not args.onedir)
    print(f"\nListo: {executable}")


if __name__ == "__main__":  # pragma: no cover - se ejecuta como script
    sys.exit(main())

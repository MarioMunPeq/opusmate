#!/usr/bin/env python3
"""
Convierte las canciones de la carpeta donde está este script a Opus 128 kbps,
limpia las marcas de spotdown de los tags y normaliza el volumen (ReplayGain).
El resultado va a la subcarpeta "opus". No toca los originales.
Si una canción ya está convertida en "opus", se salta (puedes dejar lotes viejos sin problema).

Uso: pon este script junto a las canciones y ejecuta:   python a_opus.py

Requisitos: ffmpeg en el PATH, pip install mutagen,
            rsgain (carpeta Documents\\rsgain-3.8-win64, en el PATH, o con --rsgain RUTA)
"""

import argparse
import base64
import io
import re
import shutil
import subprocess
import sys
from pathlib import Path

from mutagen import File as MutagenFile
from mutagen.flac import FLAC, Picture
from mutagen.id3 import ID3
from mutagen.mp4 import MP4, MP4Cover
from mutagen.oggopus import OggOpus

EXTS = {".mp3", ".m4a", ".flac", ".wav", ".ogg", ".wma", ".aac"}
MARCAS = [
    r"https?://\S*spotdown\S*",
    r"\[?\s*spotdownloader\.com\s*\]?",
    r"_?spotdown\.org",
    r"\[?\s*y2mate[^\]\s]*\]?",
]
CAMPOS_LIBRES = {"comment", "comments", "description", "url", "website", "www", "purl"}


def quitar_marcas(s: str) -> str:
    orig = s
    for m in MARCAS:
        s = re.sub(m, "", s, flags=re.I)
    if s != orig:
        s = re.sub(r"\s+", " ", s).strip(" ._-")
    return s


def limpiar_nombre(s: str) -> str:
    s = quitar_marcas(s)
    s = re.sub(r"[\\/:]+", "-", s)
    s = re.sub(r'[*?"<>|]', "", s)
    return re.sub(r"\s+", " ", s).strip(" ._-")


def leer(p: Path):
    artista = titulo = ""
    try:
        m = MutagenFile(p, easy=True)
        if m is not None:
            artista = ", ".join(x.strip() for x in (m.get("artist") or []) if x.strip())
            titulo = (m.get("title") or [""])[0].strip()
    except Exception:
        pass
    return artista, titulo


def nombre_final(p: Path) -> str:
    artista, titulo = (limpiar_nombre(x) for x in leer(p))
    if titulo:
        base = f"{artista} - {titulo}" if artista else titulo
    else:
        base = re.sub(r"^\d+\s*[-_.]\s*", "", limpiar_nombre(p.stem)) or p.stem
    return base[:150].rstrip(" .")


def convertir(src: Path, out: Path, kbps: int) -> bool:
    base = [
        "ffmpeg",
        "-y",
        "-loglevel",
        "error",
        "-i",
        str(src),
        "-map",
        "0:a",
        "-map_metadata",
        "0",
    ]
    codec = ["-c:a", "libopus", "-b:a", f"{kbps}k", "-vbr", "on"]
    intentos = [["-map", "0:v?", "-c:v", "copy"], []]  # con carátula; si falla, sin ella
    for i, extra in enumerate(intentos):
        ultimo = i == len(intentos) - 1
        r = subprocess.run(
            base + extra + codec + [str(out)], stderr=None if ultimo else subprocess.DEVNULL
        )
        if r.returncode == 0:
            return True
    if out.exists():
        out.unlink()
    return False


def extraer_caratula(p: Path):
    """(bytes, mime) de la carátula incrustada en el original, o None."""
    try:
        ext = p.suffix.lower()
        if ext == ".mp3":
            frames = ID3(p).getall("APIC")
            if frames:
                return frames[0].data, frames[0].mime or "image/jpeg"
        elif ext == ".m4a":
            covers = (MP4(p).tags or {}).get("covr")
            if covers:
                png = covers[0].imageformat == MP4Cover.FORMAT_PNG
                return bytes(covers[0]), "image/png" if png else "image/jpeg"
        elif ext == ".flac":
            pics = FLAC(p).pictures
            if pics:
                return pics[0].data, pics[0].mime
    except Exception:
        pass
    return None


def poner_caratula(out: Path, data: bytes, mime: str):
    """Incrusta la carátula en el .opus (si ffmpeg no lo hizo ya)."""
    try:
        m = OggOpus(out)
        if "metadata_block_picture" in m:
            return
        pic = Picture()
        pic.data, pic.mime, pic.type, pic.desc = data, mime, 3, ""
        try:
            from PIL import Image

            with Image.open(io.BytesIO(data)) as img:
                pic.width, pic.height = img.size
                pic.depth = 24
        except Exception:
            pass
        m["metadata_block_picture"] = [base64.b64encode(pic.write()).decode("ascii")]
        m.save()
    except Exception as e:
        print(f"   (no se pudo incrustar la carátula: {e})")


def limpiar_tags(p: Path):
    try:
        m = MutagenFile(p)
    except Exception:
        return
    if m is None or m.tags is None:
        return
    cambiado = False
    for campo in list(m.keys()):
        if "picture" in campo.lower():
            continue
        vals = m.get(campo)
        if not vals or not all(isinstance(v, str) for v in vals):
            continue
        nuevo = [quitar_marcas(v) for v in vals]
        if nuevo == list(vals):
            continue
        if not any(nuevo):
            if campo.lower() in CAMPOS_LIBRES:
                del m[campo]
                cambiado = True
        else:
            m[campo] = nuevo
            cambiado = True
    if cambiado:
        m.save()


def buscar_rsgain(ruta):
    if ruta:
        return ruta
    exe = shutil.which("rsgain")
    if exe:
        return exe
    cand = Path.home() / "Documents" / "rsgain-3.8-win64" / "rsgain.exe"
    return str(cand) if cand.exists() else None


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--kbps", type=int, default=128, help="bitrate Opus (defecto 128)")
    ap.add_argument("--rsgain", help="ruta a rsgain.exe si no se encuentra solo")
    a = ap.parse_args()

    if not shutil.which("ffmpeg"):
        sys.exit("No encuentro ffmpeg en el PATH.")
    carpeta = Path(__file__).resolve().parent
    salida = carpeta / "opus"
    canciones = sorted(p for p in carpeta.iterdir() if p.is_file() and p.suffix.lower() in EXTS)
    if not canciones:
        sys.exit(f"No hay canciones en {carpeta}")
    salida.mkdir(exist_ok=True)

    nuevas = 0
    for i, p in enumerate(canciones, 1):
        out = salida / (nombre_final(p) + ".opus")
        if out.exists():
            print(f"[{i}/{len(canciones)}] ya convertida: {out.name}")
            continue
        print(f"[{i}/{len(canciones)}] {p.name}  ->  {out.name}")
        if not convertir(p, out, a.kbps):
            print("   FALLÓ (¿archivo corrupto?)")
            continue
        limpiar_tags(out)
        caratula = extraer_caratula(p)
        if caratula:
            poner_caratula(out, *caratula)
        nuevas += 1

    if not nuevas:
        print("\nNo había canciones nuevas.")
        return

    exe = buscar_rsgain(a.rsgain)
    if exe:
        print("\nNormalizando volumen...")
        subprocess.run([exe, "easy", "-p", "no_album", "-S", "-m", "4", str(salida)])
    else:
        print(
            "\nNo encuentro rsgain: las canciones están convertidas pero SIN normalizar.\n"
            "Pon rsgain en el PATH o usa:  python a_opus.py --rsgain C:\\ruta\\rsgain.exe"
        )
    print(f"\nListo: {nuevas} canciones en {salida}")


if __name__ == "__main__":
    main()

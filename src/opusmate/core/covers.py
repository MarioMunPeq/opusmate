"""Extracción e incrustación de carátulas."""

from __future__ import annotations

import base64
import io
from pathlib import Path

from mutagen import File as MutagenFile
from mutagen.flac import FLAC, Picture
from mutagen.id3 import ID3
from mutagen.mp4 import MP4, MP4Cover
from mutagen.oggopus import OggOpus


def extract_cover(path: Path) -> tuple[bytes, str] | None:
    """Devuelve ``(datos, mime)`` de la carátula incrustada, o ``None``."""
    try:
        extension = path.suffix.lower()
        if extension == ".mp3":
            frames = ID3(path).getall("APIC")
            if frames:
                return frames[0].data, frames[0].mime or "image/jpeg"
        elif extension == ".m4a":
            covers = (MP4(path).tags or {}).get("covr")
            if covers:
                is_png = covers[0].imageformat == MP4Cover.FORMAT_PNG
                return bytes(covers[0]), "image/png" if is_png else "image/jpeg"
        elif extension == ".flac":
            pictures = FLAC(path).pictures
            if pictures:
                return pictures[0].data, pictures[0].mime
    except Exception:  # noqa: BLE001 - una carátula rota no debe romper la conversión
        return None
    return None


def embed_cover(path: Path, data: bytes, mime: str) -> bool:
    """Incrusta una carátula en un ``.opus`` si aún no tiene una."""
    try:
        audio = OggOpus(path)
        if "metadata_block_picture" in audio:
            return False

        picture = Picture()
        picture.data = data
        picture.mime = mime
        picture.type = 3  # Portada delantera
        picture.desc = ""

        # Pillow es opcional: solo sirve para rellenar ancho/alto.
        try:
            from PIL import Image

            with Image.open(io.BytesIO(data)) as image:
                picture.width, picture.height = image.size
                picture.depth = 24
        except Exception:  # noqa: BLE001 - sin Pillow se guarda igualmente
            pass

        audio["metadata_block_picture"] = [base64.b64encode(picture.write()).decode("ascii")]
        audio.save()
        return True
    except Exception:  # noqa: BLE001 - ffmpeg pudo haber incrustado ya la portada
        return False


def copy_cover(source: Path, destination: Path) -> bool:
    """Extrae la carátula de ``source`` y la incrusta en ``destination``."""
    cover = extract_cover(source)
    if cover is None:
        return False
    return embed_cover(destination, *cover)


def has_cover(path: Path) -> bool:
    """True si el archivo ya tiene una carátula embebida."""
    try:
        audio = MutagenFile(path)
        return audio is not None and "metadata_block_picture" in (audio.tags or {})
    except Exception:  # noqa: BLE001
        return False

"""Extracción, incrustación, borrado y búsqueda de carátulas."""

from __future__ import annotations

import base64
import io
import json
import urllib.error
import urllib.parse
import urllib.request
from pathlib import Path

from mutagen import File as MutagenFile
from mutagen.flac import FLAC, Picture
from mutagen.id3 import APIC, ID3, ID3NoHeaderError
from mutagen.mp4 import MP4, MP4Cover
from mutagen.oggopus import OggOpus

from opusmate.core.metatags import first_value, read_tags

MUSICBRAINZ_API = "https://musicbrainz.org/ws/2/release/"
COVERART_API = "https://coverartarchive.org/release/{mbid}/front-500"
USER_AGENT = "opusmate/0.1.0 (https://github.com/tu-usuario/opusmate)"
DEFAULT_MAX_PX = 600


class CoverLookupError(RuntimeError):
    """Fallo al buscar una carátula online."""


def _read_picture(path: Path) -> tuple[bytes, str] | None:
    extension = path.suffix.lower()
    if extension == ".mp3":
        try:
            frames = ID3(path).getall("APIC")
        except ID3NoHeaderError:
            return None
        if frames:
            return frames[0].data, frames[0].mime or "image/jpeg"
    elif extension in {".m4a", ".mp4"}:
        covers = (MP4(path).tags or {}).get("covr")
        if covers:
            is_png = covers[0].imageformat == MP4Cover.FORMAT_PNG
            return bytes(covers[0]), "image/png" if is_png else "image/jpeg"
    elif extension == ".flac":
        pictures = FLAC(path).pictures
        if pictures:
            return pictures[0].data, pictures[0].mime or "image/jpeg"
    else:
        audio = MutagenFile(path)
        tags = getattr(audio, "tags", None)
        values = tags.get("metadata_block_picture") if tags is not None else None
        if values:
            picture = Picture(base64.b64decode(values[0]))
            return picture.data, picture.mime or "image/jpeg"
    return None


def extract_cover(path: Path | str) -> tuple[bytes, str] | None:
    """Devuelve ``(datos, mime)`` de la carátula incrustada, o ``None``."""
    try:
        return _read_picture(Path(path))
    except Exception:  # noqa: BLE001 - una carátula rota no debe romper la conversión
        return None


def _picture_bytes(data: bytes, mime: str) -> list[str]:
    picture = Picture()
    picture.data = data
    picture.mime = mime
    picture.type = 3  # Portada delantera
    picture.desc = ""

    try:
        from PIL import Image

        with Image.open(io.BytesIO(data)) as image:
            picture.width, picture.height = image.size
            picture.depth = 24
    except Exception:  # noqa: BLE001 - sin Pillow se guarda igualmente
        pass
    return [base64.b64encode(picture.write()).decode("ascii")]


def embed_cover(path: Path | str, data: bytes, mime: str) -> bool:
    """Incrusta una carátula si el archivo aún no tiene una."""
    path = Path(path)
    try:
        extension = path.suffix.lower()
        if extension == ".mp3":
            try:
                tags = ID3(path)
            except ID3NoHeaderError:
                tags = ID3()
            if tags.getall("APIC"):
                return False
            tags.add(APIC(encoding=3, mime=mime, type=3, desc="", data=data))
            tags.save(path)
            return True
        if extension == ".flac":
            audio = FLAC(path)
            if audio.pictures:
                return False
            picture = Picture()
            picture.data = data
            picture.mime = mime
            picture.type = 3
            picture.desc = ""
            audio.add_picture(picture)
            audio.save()
            return True
        if extension in {".m4a", ".mp4"}:
            audio = MP4(path)
            tags = audio.tags
            if tags is None:
                audio.add_tags()
                tags = audio.tags
            if "covr" in tags:
                return False
            image_format = MP4Cover.FORMAT_PNG if mime == "image/png" else MP4Cover.FORMAT_JPEG
            tags["covr"] = [MP4Cover(data, imageformat=image_format)]
            audio.save()
            return True
        if extension == ".opus":
            audio = OggOpus(path)
            if "metadata_block_picture" in audio:
                return False
            audio["metadata_block_picture"] = _picture_bytes(data, mime)
            audio.save()
            return True
        audio = MutagenFile(path)
        if audio is None or "metadata_block_picture" in (audio.tags or {}):
            return False
        audio["metadata_block_picture"] = _picture_bytes(data, mime)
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


def has_cover(path: Path | str) -> bool:
    """True si el archivo ya tiene una carátula embebida."""
    return extract_cover(path) is not None


def remove_cover(path: Path | str, *, dry_run: bool = False) -> bool:
    """Elimina la carátula incrustada. Devuelve ``True`` si había una."""
    path = Path(path)
    if not has_cover(path):
        return False
    if dry_run:
        return True
    try:
        extension = path.suffix.lower()
        if extension == ".mp3":
            tags = ID3(path)
            tags.delall("APIC")
            tags.save(path)
        elif extension == ".flac":
            audio = FLAC(path)
            audio.clear_pictures()
            audio.save()
        elif extension in {".m4a", ".mp4"}:
            audio = MP4(path)
            if audio.tags is not None:
                audio.tags.pop("covr", None)
                audio.save()
        else:
            audio = MutagenFile(path)
            if audio is None:
                return False
            if "metadata_block_picture" in audio:
                del audio["metadata_block_picture"]
                audio.save()
        return True
    except Exception:  # noqa: BLE001
        return False


def resize_cover(
    data: bytes,
    *,
    max_px: int = DEFAULT_MAX_PX,
    quality: int = 85,
) -> tuple[bytes, str]:
    """Reduce y recomprime una imagen a JPEG.

    Pillow es opcional; si no está instalado se lanza un error explicativo.
    """
    try:
        from PIL import Image
    except ImportError as exc:  # pragma: no cover - depende del entorno
        raise RuntimeError(
            'Para redimensionar carátulas instala Pillow: pip install "opusmate[covers]"'
        ) from exc

    with Image.open(io.BytesIO(data)) as image:
        image = image.convert("RGB")
        image.thumbnail((max_px, max_px))
        buffer = io.BytesIO()
        image.save(buffer, format="JPEG", quality=quality, optimize=True)
    return buffer.getvalue(), "image/jpeg"


def embed_cover_file(
    path: Path | str,
    image: Path | str,
    *,
    max_px: int | None = None,
    quality: int = 85,
    replace: bool = False,
    dry_run: bool = False,
) -> bool:
    """Incrusta en ``path`` la imagen de ``image``, opcionalmente redimensionada."""
    image = Path(image)
    try:
        data = image.read_bytes()
    except OSError:
        return False
    mime = "image/png" if image.suffix.lower() == ".png" else "image/jpeg"
    if max_px is not None:
        try:
            data, mime = resize_cover(data, max_px=max_px, quality=quality)
        except RuntimeError:
            return False
    if dry_run:
        return replace or not has_cover(path)
    if replace:
        remove_cover(path)
    return embed_cover(path, data, mime)


def find_missing_covers(paths: list[Path]) -> list[Path]:
    """Archivos de la lista que no tienen carátula incrustada."""
    return [path for path in paths if not has_cover(path)]


def _http_get(url: str, *, timeout: float = 15.0) -> bytes:
    request = urllib.request.Request(url, headers={"User-Agent": USER_AGENT})
    try:
        with urllib.request.urlopen(request, timeout=timeout) as response:
            return response.read()
    except urllib.error.HTTPError as exc:
        if exc.code == 404:
            raise
        raise CoverLookupError(f"HTTP {exc.code} al consultar {url}") from exc
    except urllib.error.URLError as exc:
        raise CoverLookupError(f"No se pudo conectar con {url}: {exc.reason}") from exc


def _http_json(url: str, *, timeout: float = 15.0) -> dict:
    try:
        payload = _http_get(url, timeout=timeout).decode("utf-8")
    except urllib.error.HTTPError as exc:
        if exc.code == 404:
            return {}
        raise CoverLookupError(f"HTTP {exc.code} al consultar {url}") from exc
    return json.loads(payload)


def parse_release_id(payload: dict) -> str | None:
    """Extrae el primer ``release`` de una respuesta de MusicBrainz."""
    releases = payload.get("releases") or []
    if not releases:
        return None
    identifier = releases[0].get("id")
    return str(identifier) if identifier else None


def musicbrainz_release_id(
    artist: str,
    title: str,
    album: str | None = None,
    *,
    timeout: float = 15.0,
) -> str | None:
    """Busca en MusicBrainz el lanzamiento más probable (sin API key)."""
    terms = " ".join(part for part in (artist, album or title) if part).strip()
    if not terms:
        return None
    query = urllib.parse.urlencode({"query": terms, "fmt": "json", "limit": "5"})
    return parse_release_id(_http_json(f"{MUSICBRAINZ_API}?{query}", timeout=timeout))


def _guess_mime(data: bytes) -> str:
    if data.startswith(b"\x89PNG\r\n\x1a\n"):
        return "image/png"
    return "image/jpeg"


def lookup_cover(
    artist: str,
    title: str,
    album: str | None = None,
    *,
    timeout: float = 15.0,
    max_px: int | None = None,
    quality: int = 85,
) -> tuple[bytes, str] | None:
    """Busca una carátula en MusicBrainz + Cover Art Archive.

    Devuelve ``(datos, mime)`` o ``None`` si no hay resultados.
    """
    release_id = musicbrainz_release_id(artist, title, album, timeout=timeout)
    if release_id is None:
        return None
    url = COVERART_API.format(mbid=release_id)
    try:
        data = _http_get(url, timeout=timeout)
    except urllib.error.HTTPError as exc:
        if exc.code == 404:
            return None
        raise CoverLookupError(f"HTTP {exc.code} al descargar la carátula") from exc
    mime = _guess_mime(data)
    if max_px is not None:
        data, mime = resize_cover(data, max_px=max_px, quality=quality)
    return data, mime


def fetch_cover(
    path: Path | str,
    *,
    album: str | None = None,
    max_px: int | None = None,
    quality: int = 85,
    timeout: float = 15.0,
) -> bool:
    """Busca y embebe la carátula de un archivo a partir de sus tags."""
    path = Path(path)
    tags = read_tags(path)
    artist = first_value(tags, "artist")
    title = first_value(tags, "title")
    album = album or first_value(tags, "album")
    if not title and not album:
        return False
    cover = lookup_cover(
        artist,
        title,
        album,
        timeout=timeout,
        max_px=max_px,
        quality=quality,
    )
    if cover is None:
        return False
    return embed_cover(path, *cover)

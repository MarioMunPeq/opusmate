"""Edición, normalización y análisis de metadatos en lote."""

from __future__ import annotations

import re
from collections.abc import Mapping, Sequence
from dataclasses import dataclass, field
from pathlib import Path
from typing import Any

from opusmate.core.metatags import (
    TagEditResult,
    first_value,
    read_tags,
    write_tags,
)
from opusmate.core.naming import DEFAULT_TEMPLATE, sanitize_filename

try:  # Python >= 3.11
    import tomllib
except ModuleNotFoundError:  # pragma: no cover - solo en Python 3.10
    import tomli as tomllib

# Ruido habitual en títulos descargados de plataformas de vídeo.
DEFAULT_NOISE_PATTERNS: tuple[str, ...] = (
    r"\(\s*(?:official\s+)?(?:music\s+)?(?:video|audio)\s*\)",
    r"\[\s*(?:official\s+)?(?:music\s+)?(?:video|audio)\s*\]",
    r"\(\s*(?:official\s+)?(?:lyrics?|letra)\s*(?:video)?\s*\)",
    r"\[\s*(?:official\s+)?(?:lyrics?|letra)\s*(?:video)?\s*\]",
    r"\(\s*(?:full\s*hd|hd|hq|4k|1080p|720p)\s*\)",
    r"\[\s*(?:full\s*hd|hd|hq|4k|1080p|720p)\s*\]",
    r"\b(?:full\s*hd|hd|hq|4k|1080p|720p)\b",
    r"\s*[-–—]\s*(?:official\s+)?(?:music\s+)?(?:video|audio|lyric\s+video|letra)\s*$",
    r"\(\s*(?:audio|video)\s+oficial\s*\)",
    r"\[\s*(?:audio|video)\s+oficial\s*\]",
)

DEFAULT_TITLE_SMALL_WORDS: frozenset[str] = frozenset(
    {
        "a",
        "al",
        "and",
        "de",
        "del",
        "e",
        "el",
        "en",
        "for",
        "in",
        "la",
        "las",
        "los",
        "o",
        "of",
        "on",
        "para",
        "por",
        "the",
        "to",
        "u",
        "y",
    }
)

DEFAULT_UNWANTED: tuple[str, ...] = (
    "comment",
    "description",
    "encoder",
    "encodedby",
    "website",
    "url",
    "www",
    "purl",
)

CASING_MODES = ("title", "sentence", "lower", "upper", "none")
PATTERN_FIELDS: tuple[str, ...] = (
    "artist",
    "albumartist",
    "title",
    "album",
    "genre",
    "year",
    "track",
    "disc",
)


@dataclass(frozen=True)
class TextRules:
    """Reglas para limpiar y normalizar texto de los tags."""

    noise_patterns: tuple[str, ...] = DEFAULT_NOISE_PATTERNS
    casing: str = "title"
    trim_chars: str = " ._-–—"
    small_words: frozenset[str] = DEFAULT_TITLE_SMALL_WORDS

    @classmethod
    def default(cls) -> TextRules:
        return cls()

    @classmethod
    def from_file(cls, path: Path | str) -> TextRules:
        with Path(path).expanduser().open("rb") as handle:
            data = tomllib.load(handle)
        return cls.from_dict(data)

    @classmethod
    def from_dict(cls, data: Mapping[str, Any]) -> TextRules:
        values: Mapping[str, Any] = data.get("text", data)
        raw_patterns = values.get("noise_patterns", DEFAULT_NOISE_PATTERNS)
        if isinstance(raw_patterns, str) or not isinstance(raw_patterns, Sequence):
            raise ValueError("'noise_patterns' debe ser una lista de expresiones regulares")
        patterns = tuple(str(pattern) for pattern in raw_patterns)
        for pattern in patterns:
            try:
                re.compile(pattern)
            except re.error as exc:
                raise ValueError(f"Expresión regular inválida {pattern!r}: {exc}") from exc

        casing = str(values.get("casing", "title")).lower()
        if casing not in CASING_MODES:
            available = ", ".join(CASING_MODES)
            raise ValueError(f"'casing' debe ser uno de: {available}")

        raw_small = values.get("small_words", sorted(DEFAULT_TITLE_SMALL_WORDS))
        if isinstance(raw_small, str) or not isinstance(raw_small, Sequence):
            raise ValueError("'small_words' debe ser una lista de palabras")
        small = frozenset(str(word).lower() for word in raw_small)

        return cls(
            noise_patterns=patterns,
            casing=casing,
            trim_chars=str(values.get("trim_chars", " ._-–—")),
            small_words=small,
        )


def load_text_rules(path: Path | str | None = None) -> TextRules:
    """Carga reglas de un TOML o devuelve las de por defecto."""
    return TextRules.default() if path is None else TextRules.from_file(path)


def _smart_title(value: str, small_words: frozenset[str]) -> str:
    words = value.split(" ")
    result: list[str] = []
    for index, word in enumerate(words):
        if not word:
            result.append(word)
            continue
        if word.isupper() and len(word) >= 2 and word.isalpha():
            result.append(word)
        elif 0 < index < len(words) - 1 and word.lower() in small_words:
            result.append(word.lower())
        else:
            result.append(word[:1].upper() + word[1:])
    return " ".join(result)


def normalize_text(value: str, rules: TextRules | None = None) -> str:
    """Quita ruido, compacta espacios y aplica el estilo de mayúsculas."""
    if not value:
        return ""
    rules = rules or TextRules.default()
    text = value
    for pattern in rules.noise_patterns:
        text = re.sub(pattern, "", text, flags=re.IGNORECASE)
    text = re.sub(r"\s+", " ", text).strip(rules.trim_chars)
    text = re.sub(r"[\(\[\{]\s*[\)\]\}]", "", text)
    text = re.sub(r"\s+", " ", text).strip(rules.trim_chars)

    if rules.casing == "title":
        text = _smart_title(text, rules.small_words)
    elif rules.casing == "sentence":
        text = text[:1].upper() + text[1:].lower()
    elif rules.casing == "lower":
        text = text.lower()
    elif rules.casing == "upper":
        text = text.upper()
    return text.strip(rules.trim_chars)


@dataclass
class TagChange:
    """Un campo que se modifica (o se modificaría)."""

    path: Path
    field: str
    before: str
    after: str
    changed: bool = True
    error: str | None = None


@dataclass
class RenameResult:
    """Resultado de renombrar un archivo a partir de sus tags."""

    source: Path
    destination: Path
    changed: bool = False
    error: str | None = None


@dataclass
class FilenameParse:
    """Resultado de rellenar tags desde el nombre de archivo."""

    path: Path
    parsed: dict[str, str] = field(default_factory=dict)
    updated: list[str] = field(default_factory=list)
    error: str | None = None


@dataclass
class IncompleteEntry:
    """Archivo al que le faltan campos obligatorios."""

    path: Path
    missing: list[str]
    tags: dict[str, list[str]] = field(default_factory=dict)


def _unique_destination(destination: Path) -> Path:
    if not destination.exists():
        return destination
    counter = 2
    while True:
        candidate = destination.with_name(f"{destination.stem} ({counter}){destination.suffix}")
        if not candidate.exists():
            return candidate
        counter += 1


def batch_update(
    paths: Sequence[Path | str],
    updates: Mapping[str, str | Sequence[str] | None],
    *,
    dry_run: bool = False,
) -> list[tuple[Path, TagEditResult]]:
    """Aplica los mismos campos a varios archivos."""
    results: list[tuple[Path, TagEditResult]] = []
    for item in paths:
        path = Path(item)
        results.append((path, write_tags(path, updates, dry_run=dry_run)))
    return results


def normalize_tags(
    paths: Sequence[Path | str],
    *,
    rules: TextRules | None = None,
    fields: Sequence[str] = ("artist", "title", "album"),
    dry_run: bool = False,
) -> list[TagChange]:
    """Normaliza el texto de los campos indicados en varios archivos."""
    rules = rules or TextRules.default()
    changes: list[TagChange] = []
    for item in paths:
        path = Path(item)
        tags = read_tags(path)
        updates: dict[str, str] = {}
        for name in fields:
            before = first_value(tags, name)
            if not before:
                continue
            after = normalize_text(before, rules)
            if after == before or not after:
                continue
            updates[name] = after
            changes.append(TagChange(path=path, field=name, before=before, after=after))
        if updates:
            result = write_tags(path, updates, dry_run=dry_run)
            if result.error:
                for change in changes:
                    if change.path == path:
                        change.changed = False
                        change.error = result.error
    return changes


def _pattern_to_regex(pattern: str) -> tuple[re.Pattern[str], list[str]]:
    pieces = re.split(r"(\{\w+\})", pattern)
    regex_parts: list[str] = []
    names: list[str] = []
    for piece in pieces:
        if piece.startswith("{") and piece.endswith("}"):
            name = piece[1:-1].strip().lower()
            if name not in PATTERN_FIELDS:
                available = ", ".join(PATTERN_FIELDS)
                raise ValueError(
                    f"Campo desconocido en el patrón: {name!r}. Disponibles: {available}"
                )
            if name in names:
                raise ValueError(f"El campo {name!r} aparece dos veces en el patrón")
            names.append(name)
            regex_parts.append(f"(?P<{name}>.+?)")
        else:
            regex_parts.append(re.escape(piece))
    try:
        return re.compile("^" + "".join(regex_parts) + "$", re.IGNORECASE), names
    except re.error as exc:
        raise ValueError(f"Patrón de nombre inválido: {pattern!r}") from exc


def parse_filename(stem: str, pattern: str = "{artist} - {title}") -> dict[str, str]:
    """Extrae campos de un nombre de archivo según una plantilla."""
    regex, names = _pattern_to_regex(pattern)
    match = regex.match(stem)
    if match is None:
        return {}
    groups = match.groupdict()
    return {
        name: groups[name].strip() for name in names if groups.get(name) and groups[name].strip()
    }


def tags_from_filename(
    paths: Sequence[Path | str],
    *,
    pattern: str = "{artist} - {title}",
    overwrite: bool = False,
    dry_run: bool = False,
) -> list[FilenameParse]:
    """Rellena los tags que falten a partir del nombre de archivo."""
    results: list[FilenameParse] = []
    for item in paths:
        path = Path(item)
        parsed = parse_filename(path.stem, pattern)
        if not parsed:
            results.append(FilenameParse(path=path, error="el nombre no encaja con el patrón"))
            continue
        current = read_tags(path)
        updates = {
            name: value
            for name, value in parsed.items()
            if overwrite or not first_value(current, name)
        }
        if not updates:
            results.append(FilenameParse(path=path, parsed=parsed))
            continue
        result = write_tags(path, updates, dry_run=dry_run)
        results.append(
            FilenameParse(
                path=path,
                parsed=parsed,
                updated=sorted(updates),
                error=result.error,
            )
        )
    return results


def tags_to_filename(
    paths: Sequence[Path | str],
    *,
    template: str = DEFAULT_TEMPLATE,
    dry_run: bool = False,
) -> list[RenameResult]:
    """Renombra archivos usando sus tags y una plantilla."""
    results: list[RenameResult] = []
    for item in paths:
        path = Path(item)
        tags = read_tags(path)
        values = {name: first_value(tags, name) for name in PATTERN_FIELDS}
        values["original"] = path.stem
        try:
            rendered = template.format_map(values)
        except KeyError as exc:
            available = ", ".join((*PATTERN_FIELDS, "original"))
            results.append(
                RenameResult(
                    source=path,
                    destination=path,
                    error=(
                        f"Campo desconocido en la plantilla: {exc.args[0]!r}. "
                        f"Disponibles: {available}"
                    ),
                )
            )
            continue
        except (IndexError, ValueError) as exc:
            results.append(
                RenameResult(
                    source=path,
                    destination=path,
                    error=f"Plantilla inválida: {template!r} ({exc})",
                )
            )
            continue

        name = sanitize_filename(rendered)
        if not name:
            results.append(
                RenameResult(source=path, destination=path, error="el nombre quedaría vacío")
            )
            continue
        destination = path.with_name(f"{name}{path.suffix}")
        if destination == path:
            results.append(RenameResult(source=path, destination=path))
            continue
        destination = _unique_destination(destination)
        if not dry_run:
            try:
                path.rename(destination)
            except OSError as exc:
                results.append(RenameResult(source=path, destination=destination, error=str(exc)))
                continue
        results.append(RenameResult(source=path, destination=destination, changed=True))
    return results


def find_incomplete(
    paths: Sequence[Path | str],
    *,
    required: Sequence[str] = ("artist", "title", "album"),
) -> list[IncompleteEntry]:
    """Lista archivos a los que les falta algún campo de ``required``."""
    entries: list[IncompleteEntry] = []
    for item in paths:
        path = Path(item)
        tags = read_tags(path)
        missing = [name for name in required if not first_value(tags, name)]
        if missing:
            entries.append(IncompleteEntry(path=path, missing=missing, tags=tags))
    return entries


def prune_tags(
    paths: Sequence[Path | str],
    *,
    remove: Sequence[str] = DEFAULT_UNWANTED,
    dry_run: bool = False,
) -> list[tuple[Path, TagEditResult]]:
    """Elimina los campos innecesarios indicados."""
    results: list[tuple[Path, TagEditResult]] = []
    for item in paths:
        path = Path(item)
        tags = read_tags(path)
        current = {name: None for name in remove if name in tags}
        if not current:
            results.append((path, TagEditResult()))
            continue
        results.append((path, write_tags(path, current, dry_run=dry_run)))
    return results

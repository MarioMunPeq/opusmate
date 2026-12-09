"""Detección y limpieza de marcas de agua en tags y nombres de archivo."""

from __future__ import annotations

import re
from collections import Counter
from collections.abc import Mapping, Sequence
from dataclasses import dataclass, field
from pathlib import Path
from typing import Any

from opusmate.core.metatags import read_tags, write_tags
from opusmate.core.naming import sanitize_filename

try:  # Python >= 3.11
    import tomllib
except ModuleNotFoundError:  # pragma: no cover - solo en Python 3.10
    import tomli as tomllib

# Patrones genéricos: URLs, dominios, webs de descarga y frases típicas.
DEFAULT_PATTERNS: tuple[str, ...] = (
    r"https?://\S+",
    r"\bwww\.\S+",
    (
        r"\b(?:[a-z0-9-]+\.)+(?:com|net|org|io|me|co|xyz|info|biz|tv|fm|to|cc|"
        r"link|site|online|app|dev|ru|es|mx|ar|cl|pe|us|uk|de|fr|it|nl|pl|br|pt)\b"
        r"(?:/\S*)?"
    ),
    r"\bdownloaded\s+(?:from|at|via|by)\b[^.;\n]*",
    r"\bripped\s+by\b[^.;\n]*",
    r"\bfree\s+download\b[^.;\n]*",
    r"\b(?:mp3|music)\s+download\b[^.;\n]*",
    r"\b(?:converted|encoded)\s+(?:by|with|using)\b[^.;\n]*",
    (
        r"\b(?:spotdown|spotdownloader|y2mate|ytmp3|mp3juice|ssyoutube|"
        r"savefrom|convert2mp3|onlinevideoconverter|yt1s|9convert|320ytmp3|"
        r"flvto|onlymp3|mp3download|youtube-mp3|yt5s)\b[^\s]*"
    ),
    r"\bsuscr[ií]bete\b[^.;\n]*",
)

DEFAULT_FREQUENCY_FIELDS: tuple[str, ...] = (
    "comment",
    "description",
    "album",
    "genre",
    "copyright",
    "grouping",
    "website",
    "url",
)
DEFAULT_MIN_REPEATS = 3

_REMOVABLE_FIELDS = frozenset({"comment", "description", "website", "url", "www", "purl"})
_TRIM_CHARS = " \t\r\n.-_–—|/\\"


@dataclass(frozen=True)
class WatermarkRules:
    """Patrones, lista blanca y umbral de repetición."""

    patterns: tuple[str, ...] = DEFAULT_PATTERNS
    whitelist: tuple[str, ...] = ()
    frequency_fields: tuple[str, ...] = DEFAULT_FREQUENCY_FIELDS
    min_repeats: int = DEFAULT_MIN_REPEATS

    @classmethod
    def default(cls) -> WatermarkRules:
        return cls()

    @classmethod
    def from_file(cls, path: Path | str) -> WatermarkRules:
        with Path(path).expanduser().open("rb") as handle:
            data = tomllib.load(handle)
        return cls.from_dict(data)

    @classmethod
    def from_dict(cls, data: Mapping[str, Any]) -> WatermarkRules:
        values: Mapping[str, Any] = data.get("watermarks", data)
        raw_patterns = values.get("patterns", DEFAULT_PATTERNS)
        if isinstance(raw_patterns, str) or not isinstance(raw_patterns, Sequence):
            raise ValueError("'patterns' debe ser una lista de expresiones regulares")
        patterns = tuple(str(pattern) for pattern in raw_patterns)
        if not patterns:
            raise ValueError("'patterns' no puede estar vacío")
        for pattern in patterns:
            try:
                re.compile(pattern)
            except re.error as exc:
                raise ValueError(f"Expresión regular inválida {pattern!r}: {exc}") from exc

        raw_whitelist = values.get("whitelist", ())
        if isinstance(raw_whitelist, str) or not isinstance(raw_whitelist, Sequence):
            raise ValueError("'whitelist' debe ser una lista de textos o expresiones")
        whitelist = tuple(str(item) for item in raw_whitelist)
        for pattern in whitelist:
            try:
                re.compile(pattern)
            except re.error as exc:
                raise ValueError(
                    f"Expresión regular inválida en la lista blanca {pattern!r}: {exc}"
                ) from exc

        raw_fields = values.get("frequency_fields", values.get("fields", DEFAULT_FREQUENCY_FIELDS))
        if isinstance(raw_fields, str) or not isinstance(raw_fields, Sequence):
            raise ValueError("'frequency_fields' debe ser una lista de campos")
        frequency_fields = tuple(str(item).lower() for item in raw_fields)

        min_repeats = int(values.get("min_repeats", DEFAULT_MIN_REPEATS))
        if min_repeats < 2:
            raise ValueError("'min_repeats' debe ser 2 o más")

        return cls(
            patterns=patterns,
            whitelist=whitelist,
            frequency_fields=frequency_fields,
            min_repeats=min_repeats,
        )


def load_watermark_rules(path: Path | str | None = None) -> WatermarkRules:
    """Carga reglas de un TOML o devuelve las de por defecto."""
    return WatermarkRules.default() if path is None else WatermarkRules.from_file(path)


@dataclass
class WatermarkHit:
    """Marca encontrada en un archivo."""

    path: Path
    field: str
    text: str
    reason: str
    pattern: str | None = None


@dataclass
class WatermarkApplyResult:
    """Resultado de limpiar un archivo."""

    path: Path
    fields: list[str] = field(default_factory=list)
    renamed_to: Path | None = None
    error: str | None = None

    @property
    def changed(self) -> bool:
        return bool(self.fields or self.renamed_to)


def _is_whitelisted(text: str, rules: WatermarkRules) -> bool:
    return any(re.search(pattern, text, flags=re.IGNORECASE) for pattern in rules.whitelist)


def _first_pattern(text: str, rules: WatermarkRules) -> str | None:
    if not text or _is_whitelisted(text, rules):
        return None
    for pattern in rules.patterns:
        if re.search(pattern, text, flags=re.IGNORECASE):
            return pattern
    return None


def _normalized(value: str) -> str:
    return re.sub(r"\s+", " ", value).strip().casefold()


def detect_watermarks(
    paths: Sequence[Path | str],
    *,
    rules: WatermarkRules | None = None,
    include_filenames: bool = True,
) -> list[WatermarkHit]:
    """Analiza tags y nombres y devuelve todas las marcas sospechosas.

    Además de los patrones, cuenta valores idénticos por campo: un texto que se
    repite en varios archivos (por ejemplo, el mismo comentario promocional) se
    marca como sospechoso.
    """
    rules = rules or WatermarkRules.default()
    files = [Path(item) for item in paths]
    counts: Counter[tuple[str, str]] = Counter()
    per_file: dict[Path, dict[str, list[str]]] = {}
    hits: list[WatermarkHit] = []
    seen: set[tuple[str, str, str, str]] = set()

    for path in files:
        tags = read_tags(path)
        per_file[path] = tags
        for name, values in tags.items():
            for value in values:
                if not value.strip() or _is_whitelisted(value, rules):
                    continue
                pattern = _first_pattern(value, rules)
                if pattern is not None:
                    key = (str(path), name, value, "patrón")
                    if key not in seen:
                        seen.add(key)
                        hits.append(
                            WatermarkHit(
                                path=path,
                                field=name,
                                text=value,
                                reason="patrón",
                                pattern=pattern,
                            )
                        )
                if name in rules.frequency_fields:
                    counts[(name, _normalized(value))] += 1

        if include_filenames:
            pattern = _first_pattern(path.stem, rules)
            if pattern is not None:
                key = (str(path), "nombre de archivo", path.stem, "patrón")
                if key not in seen:
                    seen.add(key)
                    hits.append(
                        WatermarkHit(
                            path=path,
                            field="nombre de archivo",
                            text=path.stem,
                            reason="patrón",
                            pattern=pattern,
                        )
                    )

    repeated = {key: count for key, count in counts.items() if count >= rules.min_repeats}
    for path, tags in per_file.items():
        for name, values in tags.items():
            if name not in rules.frequency_fields:
                continue
            for value in values:
                if not value.strip() or _is_whitelisted(value, rules):
                    continue
                count = repeated.get((name, _normalized(value)))
                if count is None:
                    continue
                key = (str(path), name, value, "frecuencia")
                if key in seen:
                    continue
                seen.add(key)
                hits.append(
                    WatermarkHit(
                        path=path,
                        field=name,
                        text=value,
                        reason=f"repetido en {count} archivos",
                    )
                )

    return sorted(hits, key=lambda hit: (str(hit.path).lower(), hit.field, hit.text))


def clean_text(value: str, rules: WatermarkRules | None = None) -> str:
    """Quita las marcas conocidas de un texto."""
    rules = rules or WatermarkRules.default()
    if not value:
        return ""
    cleaned = value
    for pattern in rules.patterns:
        cleaned = re.sub(pattern, "", cleaned, flags=re.IGNORECASE)
    cleaned = re.sub(r"\s+", " ", cleaned)
    cleaned = re.sub(r"[\(\[\{]\s*[\)\]\}]", "", cleaned)
    return cleaned.strip(_TRIM_CHARS)


def _unique_rename(destination: Path) -> Path:
    if not destination.exists():
        return destination
    counter = 2
    while True:
        candidate = destination.with_name(f"{destination.stem} ({counter}){destination.suffix}")
        if not candidate.exists():
            return candidate
        counter += 1


def apply_watermarks(
    paths: Sequence[Path | str],
    *,
    rules: WatermarkRules | None = None,
    clean_filenames: bool = True,
    dry_run: bool = False,
) -> list[WatermarkApplyResult]:
    """Limpia las marcas detectadas y, si se pide, también los nombres."""
    rules = rules or WatermarkRules.default()
    files = [Path(item) for item in paths]
    hits = detect_watermarks(files, rules=rules, include_filenames=False)
    frequency: dict[Path, set[tuple[str, str]]] = {}
    for hit in hits:
        if hit.reason == "frecuencia":
            frequency.setdefault(hit.path, set()).add((hit.field, hit.text))

    results: list[WatermarkApplyResult] = []
    for path in files:
        tags = read_tags(path)
        updates: dict[str, list[str] | None] = {}
        changed_fields: list[str] = []
        repeated = frequency.get(path, set())

        for name, values in tags.items():
            if not values:
                continue
            cleaned_values: list[str] = []
            changed = False
            for value in values:
                if _is_whitelisted(value, rules):
                    cleaned_values.append(value)
                    continue
                if (name, value) in repeated:
                    changed = True
                    continue
                cleaned = clean_text(value, rules)
                if cleaned != value:
                    changed = True
                if cleaned:
                    cleaned_values.append(cleaned)
                else:
                    changed = True
            if changed:
                changed_fields.append(name)
                if cleaned_values:
                    updates[name] = cleaned_values
                elif name in _REMOVABLE_FIELDS or not cleaned_values:
                    updates[name] = None

        result = WatermarkApplyResult(path=path)
        if changed_fields and not dry_run:
            edit = write_tags(path, updates)
            if edit.error:
                result.error = edit.error
                results.append(result)
                continue
        result.fields = changed_fields

        if clean_filenames:
            cleaned_stem = clean_text(path.stem, rules)
            if cleaned_stem and cleaned_stem != path.stem:
                name = sanitize_filename(cleaned_stem)
                if name:
                    destination = _unique_rename(path.with_name(f"{name}{path.suffix}"))
                    if not dry_run:
                        try:
                            path.rename(destination)
                        except OSError as exc:
                            result.error = f"no se pudo renombrar: {exc}"
                            results.append(result)
                            continue
                    result.renamed_to = destination

        results.append(result)

    return results

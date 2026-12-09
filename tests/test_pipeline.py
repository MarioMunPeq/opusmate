"""Tests de planificación del lote de conversión."""

from __future__ import annotations

from pathlib import Path

from opusmate.core.convert import ConversionResult
from opusmate.core.formats import FLAC, MP3
from opusmate.core.pipeline import (
    ConversionJob,
    ConversionOptions,
    JobStatus,
    build_jobs,
    run_jobs,
)


def _touch(path: Path) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_bytes(b"")


def test_salida_fuera_de_la_entrada_no_excluye_los_archivos(tmp_path: Path) -> None:
    root = tmp_path / "music"
    _touch(root / "tema.mp3")

    options = ConversionOptions(
        input_path=root,
        output_dir=tmp_path / "out",
        bitrate=128,
    )
    jobs = build_jobs(options)

    assert len(jobs) == 1
    assert jobs[0].destination == tmp_path / "out" / "tema.opus"


def test_carpeta_de_salida_dentro_de_la_entrada_se_excluye(tmp_path: Path) -> None:
    root = tmp_path / "music"
    _touch(root / "tema.mp3")
    _touch(root / "opus" / "otro.mp3")

    options = ConversionOptions(
        input_path=root,
        output_dir=root / "opus",
        bitrate=128,
    )
    jobs = build_jobs(options)

    assert [job.source.name for job in jobs] == ["tema.mp3"]


def test_salta_destinos_existentes_salvo_overwrite(tmp_path: Path) -> None:
    root = tmp_path / "music"
    _touch(root / "tema.mp3")
    _touch(tmp_path / "out" / "tema.opus")

    normal = ConversionOptions(input_path=root, output_dir=tmp_path / "out", bitrate=128)
    overwrite = ConversionOptions(
        input_path=root,
        output_dir=tmp_path / "out",
        bitrate=128,
        overwrite=True,
    )

    assert build_jobs(normal)[0].status is JobStatus.SKIPPED
    assert build_jobs(overwrite)[0].status is JobStatus.PENDING


def test_destinos_duplicados_se_desambiguan(tmp_path: Path, monkeypatch) -> None:
    root = tmp_path / "music"
    _touch(root / "a.mp3")
    _touch(root / "b.mp3")
    fixed_destination = tmp_path / "out" / "mismo.opus"

    def fake_build_destination(*args, **kwargs) -> Path:  # noqa: ANN002, ANN003
        return fixed_destination

    monkeypatch.setattr("opusmate.core.pipeline.build_destination", fake_build_destination)

    options = ConversionOptions(input_path=root, output_dir=tmp_path / "out", bitrate=128)
    jobs = build_jobs(options)

    destinations = [job.destination for job in jobs]
    assert len(destinations) == len(set(destinations)) == 2
    assert fixed_destination in destinations
    assert tmp_path / "out" / "mismo (b).opus" in destinations


def test_planifica_varias_entradas(tmp_path: Path) -> None:
    root_a = tmp_path / "a"
    root_b = tmp_path / "b"
    _touch(root_a / "uno.mp3")
    _touch(root_b / "dos.flac")

    options = ConversionOptions(
        input_path=root_a,
        output_dir=tmp_path / "out",
        bitrate=128,
    )
    jobs = build_jobs(options, [root_a, root_b])

    assert {job.source.name for job in jobs} == {"uno.mp3", "dos.flac"}
    assert len({job.destination for job in jobs}) == 2


def test_no_duplica_una_entrada_repetida(tmp_path: Path) -> None:
    root = tmp_path / "musica"
    audio = root / "tema.mp3"
    _touch(audio)

    options = ConversionOptions(input_path=root, output_dir=tmp_path / "out", bitrate=128)
    jobs = build_jobs(options, [root, audio, audio])

    assert len(jobs) == 1


def test_cancelacion_marca_los_pendientes(tmp_path: Path) -> None:
    job = ConversionJob(source=tmp_path / "a.mp3", destination=tmp_path / "out" / "a.opus")
    options = ConversionOptions(
        input_path=tmp_path,
        output_dir=tmp_path / "out",
        bitrate=128,
        workers=1,
    )

    run_jobs([job], options, should_cancel=lambda: True)

    assert job.status is JobStatus.CANCELLED


def test_cancelacion_de_ffmpeg_se_propaga(tmp_path: Path, monkeypatch) -> None:
    job = ConversionJob(source=tmp_path / "a.mp3", destination=tmp_path / "out" / "a.opus")
    options = ConversionOptions(
        input_path=tmp_path,
        output_dir=tmp_path / "out",
        bitrate=128,
        workers=1,
    )
    monkeypatch.setattr(
        "opusmate.core.pipeline.convert_file",
        lambda *_args, **_kwargs: ConversionResult(False, error="cancelado", cancelled=True),
    )

    run_jobs([job], options)

    assert job.status is JobStatus.CANCELLED
    assert job.error == "cancelado"


def test_el_formato_de_salida_cambia_la_extension(tmp_path: Path) -> None:
    root = tmp_path / "music"
    _touch(root / "tema.mp3")

    mp3_jobs = build_jobs(
        ConversionOptions(
            input_path=root,
            output_dir=tmp_path / "mp3",
            bitrate=192,
            output_format=MP3,
        )
    )
    flac_jobs = build_jobs(
        ConversionOptions(
            input_path=root,
            output_dir=tmp_path / "flac",
            bitrate=192,
            output_format=FLAC,
        )
    )

    assert mp3_jobs[0].destination == tmp_path / "mp3" / "tema.mp3"
    assert flac_jobs[0].destination == tmp_path / "flac" / "tema.flac"

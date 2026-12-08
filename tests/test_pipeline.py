"""Tests de planificación del lote de conversión."""

from __future__ import annotations

from pathlib import Path

from opusmate.core.pipeline import ConversionOptions, JobStatus, build_jobs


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

"""Interfaz gráfica opcional de opusmate (customtkinter + tkinterdnd2).

La ventana reutiliza ``opusmate.core``: no duplica la lógica de conversión,
limpieza de tags ni normalización. La conversión corre en un hilo aparte para
que la interfaz siga respondiendo y pueda cancelarse.
"""

from __future__ import annotations

import os
import queue
import subprocess
import sys
import threading
import time
from pathlib import Path
from tkinter import filedialog, messagebox
from typing import Any

import customtkinter as ctk
from tkinterdnd2 import DND_FILES, TkinterDnD

from opusmate.core.convert import check_ffmpeg
from opusmate.core.files import AUDIO_EXTENSIONS, default_output_dir
from opusmate.core.pipeline import (
    ConversionJob,
    ConversionOptions,
    JobStatus,
    build_jobs,
    default_workers,
    run_jobs,
)
from opusmate.core.presets import resolve_bitrate
from opusmate.core.replaygain import check_rsgain, normalize_files
from opusmate.core.tags import CleanupRules

PRESET_LABELS: dict[str, str] = {
    "movil": "Móvil · 96 kbps",
    "calidad": "Calidad · 160 kbps",
    "ahorro": "Ahorro · 64 kbps",
}
LABEL_TO_PRESET: dict[str, str] = {label: key for key, label in PRESET_LABELS.items()}

AUDIO_FILETYPES = [
    ("Archivos de audio", "*.mp3 *.m4a *.flac *.wav *.ogg *.wma *.aac"),
    ("Todos los archivos", "*.*"),
]

DROP_BORDER_IDLE = ("gray70", "gray30")
DROP_BORDER_ACTIVE = ("#2563eb", "#3b82f6")


class OpusmateApp(ctk.CTk, TkinterDnD.DnDWrapper):
    """Ventana principal: arrastrar, elegir opciones, convertir y ver el log."""

    def __init__(self) -> None:
        super().__init__()
        self.title("opusmate")
        self.geometry("820x760")
        self.minsize(700, 640)

        self._inputs: list[Path] = []
        self._output_auto = True
        self._last_output: Path | None = None
        self._cancel_event = threading.Event()
        self._queue: queue.Queue[tuple[str, object]] = queue.Queue()
        self._worker: threading.Thread | None = None
        self._total = 0
        self._completed = 0
        self._started_at = 0.0

        self._build_ui()
        self._setup_dnd()
        self.after(100, self._poll_queue)
        self.protocol("WM_DELETE_WINDOW", self._on_close)

    # ------------------------------------------------------------------ UI

    def _build_ui(self) -> None:
        self.grid_columnconfigure(0, weight=1)
        self.grid_rowconfigure(7, weight=1)

        title = ctk.CTkLabel(
            self,
            text="opusmate",
            font=ctk.CTkFont(size=28, weight="bold"),
            anchor="w",
        )
        title.grid(row=0, column=0, padx=22, pady=(20, 0), sticky="ew")

        subtitle = ctk.CTkLabel(
            self,
            text="Arrastra música, elige la calidad y pulsa Convertir.",
            text_color=("gray25", "gray70"),
            anchor="w",
        )
        subtitle.grid(row=1, column=0, padx=22, pady=(0, 10), sticky="ew")

        self._build_drop_zone()
        self._build_output_row()
        self._build_options_row()
        self._build_actions()
        self._build_progress()
        self._build_log()

    def _build_drop_zone(self) -> None:
        self.drop_zone = ctk.CTkFrame(
            self,
            height=118,
            corner_radius=16,
            border_width=2,
            border_color=DROP_BORDER_IDLE,
        )
        self.drop_zone.grid(row=2, column=0, padx=22, pady=(4, 10), sticky="ew")
        self.drop_zone.grid_columnconfigure(0, weight=1)

        self.drop_label = ctk.CTkLabel(
            self.drop_zone,
            text="Arrastra aquí una carpeta o archivos de audio",
            font=ctk.CTkFont(size=15, weight="bold"),
        )
        self.drop_label.grid(row=0, column=0, columnspan=2, padx=12, pady=(18, 2), sticky="ew")

        detail = ctk.CTkLabel(
            self.drop_zone,
            text="mp3 · m4a · flac · wav · ogg · wma · aac",
            text_color=("gray35", "gray65"),
        )
        detail.grid(row=1, column=0, columnspan=2, padx=12, pady=(0, 10), sticky="ew")

        self.pick_folder_button = ctk.CTkButton(
            self.drop_zone,
            text="Elegir carpeta",
            width=150,
            command=self._choose_folder,
        )
        self.pick_folder_button.grid(row=2, column=0, padx=(16, 6), pady=(0, 16), sticky="e")

        self.pick_files_button = ctk.CTkButton(
            self.drop_zone,
            text="Elegir archivos",
            width=150,
            fg_color=("gray75", "gray30"),
            hover_color=("gray70", "gray35"),
            command=self._choose_files,
        )
        self.pick_files_button.grid(row=2, column=1, padx=(6, 16), pady=(0, 16), sticky="w")

    def _build_output_row(self) -> None:
        row = ctk.CTkFrame(self, fg_color="transparent")
        row.grid(row=3, column=0, padx=22, pady=6, sticky="ew")
        row.grid_columnconfigure(1, weight=1)

        label = ctk.CTkLabel(row, text="Carpeta de salida", anchor="w")
        label.grid(row=0, column=0, padx=(0, 10), sticky="w")

        self.output_var = ctk.StringVar()
        self.output_entry = ctk.CTkEntry(row, textvariable=self.output_var)
        self.output_entry.grid(row=0, column=1, padx=(0, 8), sticky="ew")
        self.output_entry.bind("<KeyRelease>", self._on_output_edited)

        self.pick_output_button = ctk.CTkButton(
            row,
            text="Elegir…",
            width=90,
            fg_color=("gray75", "gray30"),
            hover_color=("gray70", "gray35"),
            command=self._choose_output,
        )
        self.pick_output_button.grid(row=0, column=2, sticky="e")

    def _build_options_row(self) -> None:
        row = ctk.CTkFrame(self, fg_color="transparent")
        row.grid(row=4, column=0, padx=22, pady=6, sticky="ew")
        row.grid_columnconfigure(3, weight=1)

        label = ctk.CTkLabel(row, text="Calidad", anchor="w")
        label.grid(row=0, column=0, padx=(0, 8), sticky="w")

        self.preset_var = ctk.StringVar(value=PRESET_LABELS["movil"])
        self.preset_menu = ctk.CTkOptionMenu(
            row,
            values=list(PRESET_LABELS.values()),
            variable=self.preset_var,
            width=170,
        )
        self.preset_menu.grid(row=0, column=1, padx=(0, 18), sticky="w")

        self.normalize_var = ctk.BooleanVar(value=True)
        self.normalize_check = ctk.CTkCheckBox(
            row,
            text="Normalizar volumen",
            variable=self.normalize_var,
        )
        self.normalize_check.grid(row=0, column=2, padx=(0, 18), sticky="w")

        self.clean_var = ctk.BooleanVar(value=True)
        self.clean_check = ctk.CTkCheckBox(
            row,
            text="Limpiar tags de spotdown",
            variable=self.clean_var,
        )
        self.clean_check.grid(row=0, column=3, sticky="w")

    def _build_actions(self) -> None:
        row = ctk.CTkFrame(self, fg_color="transparent")
        row.grid(row=5, column=0, padx=22, pady=(10, 4), sticky="ew")
        row.grid_columnconfigure(0, weight=1)

        self.convert_button = ctk.CTkButton(
            row,
            text="Convertir",
            height=46,
            font=ctk.CTkFont(size=16, weight="bold"),
            command=self._start,
        )
        self.convert_button.grid(row=0, column=0, padx=(0, 8), sticky="ew")

        self.cancel_button = ctk.CTkButton(
            row,
            text="Cancelar",
            height=46,
            width=130,
            state="disabled",
            fg_color=("gray70", "gray30"),
            hover_color=("gray60", "gray35"),
            command=self._cancel,
        )
        self.cancel_button.grid(row=0, column=1, sticky="e")

    def _build_progress(self) -> None:
        frame = ctk.CTkFrame(self, fg_color="transparent")
        frame.grid(row=6, column=0, padx=22, pady=(6, 4), sticky="ew")
        frame.grid_columnconfigure(0, weight=1)

        self.progress = ctk.CTkProgressBar(frame)
        self.progress.grid(row=0, column=0, columnspan=2, sticky="ew")
        self.progress.set(0)

        self.status_label = ctk.CTkLabel(
            frame,
            text="Listo.",
            anchor="w",
            text_color=("gray30", "gray70"),
        )
        self.status_label.grid(row=1, column=0, pady=(6, 0), sticky="w")

        self.summary_label = ctk.CTkLabel(
            frame,
            text="",
            anchor="e",
            text_color=("gray30", "gray70"),
        )
        self.summary_label.grid(row=1, column=1, pady=(6, 0), sticky="e")

    def _build_log(self) -> None:
        frame = ctk.CTkFrame(self, fg_color="transparent")
        frame.grid(row=7, column=0, padx=22, pady=6, sticky="nsew")
        frame.grid_columnconfigure(0, weight=1)
        frame.grid_rowconfigure(0, weight=1)

        self.log_box = ctk.CTkTextbox(frame, height=170, wrap="word")
        self.log_box.grid(row=0, column=0, sticky="nsew")
        self.log_box.configure(state="disabled")

        footer = ctk.CTkFrame(self, fg_color="transparent")
        footer.grid(row=8, column=0, padx=22, pady=(4, 18), sticky="ew")
        footer.grid_columnconfigure(0, weight=1)

        self.open_button = ctk.CTkButton(
            footer,
            text="Abrir carpeta",
            width=150,
            state="disabled",
            fg_color=("gray75", "gray30"),
            hover_color=("gray70", "gray35"),
            command=self._open_output,
        )
        self.open_button.grid(row=0, column=1, sticky="e")

    # ------------------------------------------------------------------ DnD

    def _setup_dnd(self) -> None:
        try:
            self.TkdndVersion = TkinterDnD._require(self)
        except Exception as exc:  # noqa: BLE001 - sin DnD la GUI sigue funcionando
            self._log(f"Aviso: arrastrar y soltar no está disponible ({exc}).")
            return

        try:
            self.drop_target_register(DND_FILES)
            self.dnd_bind("<<Drop>>", self._on_drop)
            self.dnd_bind("<<DropEnter>>", lambda _event: self._highlight(True))
            self.dnd_bind("<<DropLeave>>", lambda _event: self._highlight(False))
        except Exception as exc:  # noqa: BLE001 - entorno sin tkdnd
            self._log(f"Aviso: arrastrar y soltar no está disponible ({exc}).")

    def _on_drop(self, event: Any) -> str:
        self._highlight(False)
        raw = getattr(event, "data", "") or ""
        try:
            items = self.tk.splitlist(raw)
        except Exception:  # noqa: BLE001 - nombres con llaves raras
            items = (raw,)
        self._set_inputs([Path(item) for item in items if item])
        return "copy"

    def _highlight(self, active: bool) -> None:
        self.drop_zone.configure(border_color=DROP_BORDER_ACTIVE if active else DROP_BORDER_IDLE)

    # -------------------------------------------------------------- inputs

    def _set_inputs(self, paths: list[Path]) -> None:
        if self._worker is not None and self._worker.is_alive():
            self._log("Hay una conversión en curso; espera o cancela antes de cambiar la entrada.")
            return

        valid: list[Path] = []
        ignored: list[str] = []
        for path in paths:
            candidate = path.expanduser()
            if candidate.is_dir() or (
                candidate.is_file() and candidate.suffix.lower() in AUDIO_EXTENSIONS
            ):
                valid.append(candidate)
            else:
                ignored.append(str(candidate))

        if ignored:
            self._log("Ignorado (no es audio ni carpeta): " + ", ".join(ignored))
        if not valid:
            if ignored:
                messagebox.showwarning(
                    "opusmate",
                    "No se encontraron archivos de audio válidos en lo que has soltado.",
                )
            return

        self._inputs = valid
        names = ", ".join(item.name for item in valid[:3])
        if len(valid) > 3:
            names += f" y {len(valid) - 3} más"
        self.drop_label.configure(text=f"{len(valid)} elemento(s): {names}")

        if self._output_auto or not self.output_var.get().strip():
            self.output_var.set(str(default_output_dir(valid)))
            self._output_auto = True

    def _choose_folder(self) -> None:
        folder = filedialog.askdirectory(title="Elegir carpeta de música")
        if folder:
            self._set_inputs([Path(folder)])

    def _choose_files(self) -> None:
        files = filedialog.askopenfilenames(
            title="Elegir archivos de audio",
            filetypes=AUDIO_FILETYPES,
        )
        if files:
            self._set_inputs([Path(item) for item in files])

    def _choose_output(self) -> None:
        folder = filedialog.askdirectory(title="Elegir carpeta de salida")
        if folder:
            self.output_var.set(folder)
            self._output_auto = False

    def _on_output_edited(self, _event: Any = None) -> None:
        self._output_auto = False

    # ------------------------------------------------------------ ejecución

    def _start(self) -> None:
        if self._worker is not None and self._worker.is_alive():
            return

        inputs = list(self._inputs)
        if not inputs:
            messagebox.showwarning(
                "opusmate",
                "Primero arrastra una carpeta o elige archivos de audio.",
            )
            return

        output_text = self.output_var.get().strip()
        if not output_text:
            output_text = str(default_output_dir(inputs))
            self.output_var.set(output_text)
        output_dir = Path(output_text).expanduser()

        preset_key = LABEL_TO_PRESET.get(self.preset_var.get(), "movil")
        bitrate = resolve_bitrate(preset_key)

        ffmpeg_info = check_ffmpeg()
        if not ffmpeg_info.found:
            messagebox.showerror("ffmpeg no encontrado", ffmpeg_info.message)
            return

        rsgain_path = None
        rsgain_warning = None
        if self.normalize_var.get():
            rsgain_info = check_rsgain()
            if rsgain_info.path is None:
                rsgain_warning = f"Aviso: {rsgain_info.message} Se convertirá sin normalizar."
            else:
                rsgain_path = rsgain_info.path

        self._cancel_event.clear()
        self._total = 0
        self._completed = 0
        self._started_at = time.monotonic()
        self.progress.set(0)
        self.summary_label.configure(text="")
        self.status_label.configure(text="Preparando…")
        self._clear_log()
        if rsgain_warning:
            self._log(rsgain_warning)
        self._log(f"Entrada: {', '.join(str(item) for item in inputs)}")
        self._log(f"Salida: {output_dir}")
        self._log(
            f"Calidad: {bitrate} kbps · Normalizar: {'sí' if rsgain_path else 'no'} · "
            f"Limpiar tags: {'sí' if self.clean_var.get() else 'no'}"
        )
        self._set_running(True)

        options = ConversionOptions(
            input_path=inputs[0],
            output_dir=output_dir,
            bitrate=bitrate,
            rules=CleanupRules.default(),
            clean_tags=bool(self.clean_var.get()),
            copy_covers=True,
            workers=default_workers(),
            ffmpeg=ffmpeg_info.path,
        )
        self._worker = threading.Thread(
            target=self._run,
            args=(options, inputs, rsgain_path),
            daemon=True,
        )
        self._worker.start()

    def _run(
        self,
        options: ConversionOptions,
        inputs: list[Path],
        rsgain_path: Path | None,
    ) -> None:
        """Trabajo del hilo secundario: nunca toca widgets de Tk."""
        try:
            jobs = build_jobs(options, inputs)
            self._queue.put(("total", len(jobs)))
            if not jobs:
                self._queue.put(("log", "No se encontraron archivos de audio en la entrada."))
                self._queue.put(("done", (jobs, None, 0.0)))
                return

            self._queue.put(("log", f"{len(jobs)} archivo(s) a procesar."))

            def on_progress(job: ConversionJob) -> None:
                self._queue.put(("job", job))

            jobs = run_jobs(
                jobs,
                options,
                on_progress=on_progress,
                should_cancel=self._cancel_event.is_set,
            )

            normalize_error = None
            converted = [job.destination for job in jobs if job.status is JobStatus.CONVERTED]
            if rsgain_path is not None and converted and not self._cancel_event.is_set():
                self._queue.put(("log", f"Normalizando volumen de {len(converted)} archivo(s)…"))
                result = normalize_files(converted, rsgain_path)
                if not result.success:
                    normalize_error = result.error or "rsgain falló"

            self._queue.put(("done", (jobs, normalize_error, time.monotonic() - self._started_at)))
        except Exception as exc:  # noqa: BLE001 - se informa en la ventana
            self._queue.put(("error", str(exc)))

    def _cancel(self) -> None:
        if self._worker is None or not self._worker.is_alive():
            return
        self._cancel_event.set()
        self.cancel_button.configure(state="disabled")
        self.status_label.configure(text="Cancelando… se detendrán las conversiones en curso.")
        self._log("Cancelación solicitada.")

    def _poll_queue(self) -> None:
        try:
            while True:
                kind, payload = self._queue.get_nowait()
                if kind == "log":
                    self._log(str(payload))
                elif kind == "total":
                    self._handle_total(int(payload))
                elif kind == "job":
                    self._handle_job(payload)
                elif kind == "done":
                    jobs, normalize_error, elapsed = payload
                    self._finish(jobs, normalize_error, elapsed)
                elif kind == "error":
                    self._handle_error(str(payload))
        except queue.Empty:
            pass
        self.after(100, self._poll_queue)

    def _handle_total(self, total: int) -> None:
        self._total = total
        self._completed = 0
        self.progress.set(0)

    def _handle_job(self, payload: object) -> None:
        job = payload
        if not isinstance(job, ConversionJob):
            return
        self._completed += 1
        if self._total:
            self.progress.set(min(1.0, self._completed / self._total))

        name = job.source.name
        if job.status is JobStatus.CONVERTED:
            self._log(f"✓ {name} → {job.destination.name}")
        elif job.status is JobStatus.SKIPPED:
            self._log(f"· {name}: ya existía, se salta")
        elif job.status is JobStatus.FAILED:
            self._log(f"✗ {name}: {job.error or 'error desconocido'}")
        elif job.status is JobStatus.CANCELLED:
            self._log(f"– {name}: cancelado")
        else:
            self._log(f"· {name}: {job.status.value}")

        for warning in job.warnings:
            self._log(f"  aviso: {warning}")
        self.status_label.configure(text=f"Procesando… {self._completed}/{self._total}")

    def _finish(
        self,
        jobs: list[ConversionJob],
        normalize_error: str | None,
        elapsed: float,
    ) -> None:
        self._set_running(False)
        counts = {status: 0 for status in JobStatus}
        for job in jobs:
            counts[job.status] += 1

        output_text = self.output_var.get().strip()
        self._last_output = Path(output_text).expanduser() if output_text else None
        self.open_button.configure(state="normal" if self._last_output else "disabled")

        parts = [
            f"Convertidas: {counts[JobStatus.CONVERTED]}",
            f"Saltadas: {counts[JobStatus.SKIPPED]}",
            f"Fallidas: {counts[JobStatus.FAILED]}",
        ]
        if counts[JobStatus.CANCELLED]:
            parts.append(f"Canceladas: {counts[JobStatus.CANCELLED]}")
        summary = " · ".join(parts)
        self.summary_label.configure(text=summary)

        was_cancelled = counts[JobStatus.CANCELLED] > 0
        if not was_cancelled:
            self.progress.set(1.0)
        self.status_label.configure(text="Cancelado." if was_cancelled else "Terminado.")
        self._log("")
        self._log(summary)
        self._log(f"Tiempo: {elapsed:.1f} s")
        if normalize_error:
            self._log(f"Aviso: {normalize_error}")
        if self._last_output is not None:
            self._log(f"Archivos en: {self._last_output}")

        if counts[JobStatus.FAILED] or normalize_error:
            messagebox.showwarning(
                "opusmate",
                "Algunos archivos no se pudieron procesar. Revisa el registro de la ventana.",
            )

    def _handle_error(self, message: str) -> None:
        self._set_running(False)
        self.status_label.configure(text="Error.")
        self._log(f"✗ {message}")
        messagebox.showerror("opusmate", message)

    def _set_running(self, running: bool) -> None:
        state = "disabled" if running else "normal"
        self.convert_button.configure(state=state)
        self.cancel_button.configure(state="normal" if running else "disabled")
        self.pick_folder_button.configure(state=state)
        self.pick_files_button.configure(state=state)
        self.output_entry.configure(state=state)
        self.pick_output_button.configure(state=state)
        self.preset_menu.configure(state=state)
        self.normalize_check.configure(state=state)
        self.clean_check.configure(state=state)

    def _open_output(self) -> None:
        path = self._last_output
        if path is None:
            return
        if not path.exists():
            messagebox.showinfo("opusmate", f"La carpeta todavía no existe:\n{path}")
            return
        try:
            if sys.platform.startswith("win"):
                os.startfile(path)  # type: ignore[attr-defined]
            elif sys.platform == "darwin":
                subprocess.Popen(["open", str(path)])
            else:
                subprocess.Popen(["xdg-open", str(path)])
        except OSError as exc:
            messagebox.showerror("opusmate", f"No se pudo abrir la carpeta:\n{exc}")

    def _on_close(self) -> None:
        if self._worker is not None and self._worker.is_alive():
            if not messagebox.askyesno(
                "opusmate",
                "Hay una conversión en curso. ¿Quieres salir de todos modos?",
            ):
                return
            self._cancel_event.set()
        self.destroy()

    # ------------------------------------------------------------------ log

    def _log(self, message: str) -> None:
        self.log_box.configure(state="normal")
        self.log_box.insert("end", f"{message}\n")
        self.log_box.see("end")
        self.log_box.configure(state="disabled")

    def _clear_log(self) -> None:
        self.log_box.configure(state="normal")
        self.log_box.delete("1.0", "end")
        self.log_box.configure(state="disabled")


def main() -> None:
    """Punto de entrada ``opusmate-gui`` / ``opusmate gui``."""
    app = OpusmateApp()
    app.mainloop()


if __name__ == "__main__":  # pragma: no cover - solo al ejecutar el módulo
    main()

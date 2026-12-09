"""Interfaz gráfica de opusmate, conectada directamente con ``opusmate.core``."""

from __future__ import annotations

import queue
import shutil
import subprocess
import sys
import threading
import tkinter as tk
from collections.abc import Callable
from dataclasses import dataclass
from pathlib import Path
from tkinter import Variable, filedialog, messagebox, ttk

import customtkinter as ctk
from tkinterdnd2 import DND_FILES, TkinterDnD

from opusmate.core.backup import create_backup, restore_backup
from opusmate.core.bitrate import plan_bitrate
from opusmate.core.compare import (
    ABPreview,
    ComparisonResult,
    compare_files,
    extract_ab_preview,
)
from opusmate.core.config import Config, config_path, load_config, save_config, validate_config
from opusmate.core.convert import check_ffmpeg
from opusmate.core.covers import (
    embed_cover,
    embed_cover_file,
    extract_cover,
    has_cover,
    remove_cover,
    resize_cover,
)
from opusmate.core.duplicates import (
    DuplicateGroup,
    group_duplicates,
    inspect_audio,
    move_duplicates,
)
from opusmate.core.files import (
    AUDIO_EXTENSIONS,
    SUPPORTED_EXTENSIONS,
    default_output_dir,
    iter_audio_files,
)
from opusmate.core.formats import FORMATS, resolve_format
from opusmate.core.library import (
    LibraryEntry,
    LibraryStats,
    default_library_path,
    library_list,
    library_stats,
    scan_library,
)
from opusmate.core.metadata import (
    batch_update,
    normalize_tags,
    prune_tags,
    tags_from_filename,
    tags_to_filename,
)
from opusmate.core.naming import sanitize_filename
from opusmate.core.pipeline import (
    ConversionJob,
    ConversionOptions,
    JobStatus,
    build_jobs,
    default_workers,
    run_jobs,
)
from opusmate.core.r128 import RECOMMENDED_TARGETS, normalize_opus_files
from opusmate.core.replaygain import check_rsgain, normalize_files
from opusmate.core.tags import CleanupRules
from opusmate.core.watermarks import (
    WatermarkHit,
    apply_watermarks,
    detect_watermarks,
    load_watermark_rules,
)

ACCENT = "#2563eb"
ACCENT_HOVER = "#1d4ed8"
PAGE_INFO: dict[str, tuple[str, str]] = {
    "convertir": ("Convertir", "Convierte audio sin alterar los originales."),
    "comparar": ("Comparar", "Compara calidad, tamaño y el mismo fragmento A/B."),
    "biblioteca": ("Biblioteca", "Explora y actualiza tu catálogo de audio."),
    "marcas": ("Marcas de agua", "Analiza primero; aplica solo tras revisar."),
    "metadatos": ("Metadatos", "Edita, normaliza y renombra con vista previa."),
    "caratulas": ("Carátulas", "Extrae, elimina, redimensiona o incrusta portadas."),
    "duplicados": ("Duplicados", "Encuentra coincidencias y conserva la mejor copia."),
    "ajustes": ("Ajustes", "Guarda calidad, salida, reglas y apariencia."),
}
NAV_LABELS = {
    "convertir": "♫  Convertir",
    "comparar": "⇄  Comparar",
    "biblioteca": "▦  Biblioteca",
    "marcas": "⌕  Marcas de agua",
    "metadatos": "✎  Metadatos",
    "caratulas": "▣  Carátulas",
    "duplicados": "⧉  Duplicados",
    "ajustes": "⚙  Ajustes",
}


@dataclass
class ConversionAnalysis:
    options: ConversionOptions
    jobs: list[ConversionJob]
    ffmpeg: Path
    rsgain: Path | None
    auto_bitrate: bool
    normalize: bool
    target_lufs: float


@dataclass
class GuiSnapshot:
    values: dict[str, object]
    inputs: tuple[Path, ...]


@dataclass
class OperationOutcome:
    message: str
    undo: Callable[[], object] | None = None
    on_complete: Callable[[], None] | None = None


@dataclass
class LibraryView:
    entries: list[LibraryEntry]
    covers: dict[Path, bool]
    stats: LibraryStats


def _tooltip(widget: ctk.CTkBaseClass, text: str) -> None:
    popup: ctk.CTkToplevel | None = None

    def show(_event: object = None) -> None:
        nonlocal popup
        if popup is not None:
            return
        popup = ctk.CTkToplevel(widget)
        popup.overrideredirect(True)
        popup.attributes("-topmost", True)
        label = ctk.CTkLabel(
            popup,
            text=text,
            justify="left",
            wraplength=280,
            padx=12,
            pady=8,
            fg_color=("gray90", "gray18"),
            corner_radius=8,
        )
        label.pack()
        popup.geometry(f"+{widget.winfo_rootx() + 8}+{widget.winfo_rooty() + 24}")

    def hide(_event: object = None) -> None:
        nonlocal popup
        if popup is not None:
            popup.destroy()
            popup = None

    widget.bind("<Enter>", show, add="+")
    widget.bind("<Leave>", hide, add="+")


class OpusmateApp(ctk.CTk, TkinterDnD.DnDWrapper):
    """Ventana principal con páginas, previsualización y operaciones reversibles."""

    def __init__(self) -> None:
        self.settings = load_config()
        ctk.set_appearance_mode(self.settings.theme)
        ctk.set_default_color_theme("blue")
        super().__init__()
        self.title("opusmate")
        self.geometry("1180x820")
        self.minsize(900, 640)
        self.grid_columnconfigure(1, weight=1)
        self.grid_rowconfigure(0, weight=1)

        self._inputs: list[Path] = []
        self._events: queue.Queue[tuple[str, object]] = queue.Queue()
        self._worker: threading.Thread | None = None
        self._pending_action: Callable[[], object] | None = None
        self._pending_key: str | None = None
        self._undo_action: Callable[[], object] | None = None
        self._active_snapshot: GuiSnapshot | None = None
        self._cancel_event = threading.Event()
        self._progress_total = 0
        self._progress_done = 0
        self._page_previews: dict[str, ctk.CTkTextbox] = {}
        self._page_apply_buttons: dict[str, ctk.CTkButton] = {}
        self._library_entries: list[LibraryEntry] = []
        self._library_rows: dict[str, LibraryEntry] = {}
        self._library_sort: tuple[str, bool] = ("path", False)
        self._ab_preview: ABPreview | None = None
        self._ab_files: tuple[Path, Path] | None = None

        self._build_shell()
        self._build_pages()
        self._show_page("convertir")
        self._setup_dnd()
        self.after(100, self._poll_events)
        self.protocol("WM_DELETE_WINDOW", self._on_close)

    def _build_shell(self) -> None:
        self.sidebar = ctk.CTkFrame(self, width=216, corner_radius=0)
        self.sidebar.grid(row=0, column=0, sticky="nsew")
        self.sidebar.grid_propagate(False)
        self.sidebar.grid_columnconfigure(0, weight=1)
        self.sidebar.grid_rowconfigure(10, weight=1)
        ctk.CTkLabel(
            self.sidebar,
            text="opusmate",
            font=ctk.CTkFont(size=24, weight="bold"),
            anchor="w",
        ).grid(row=0, column=0, padx=24, pady=(24, 4), sticky="ew")
        ctk.CTkLabel(
            self.sidebar,
            text="Audio limpio. Biblioteca ordenada.",
            text_color=("gray40", "gray65"),
            anchor="w",
            wraplength=170,
        ).grid(row=1, column=0, padx=24, pady=(0, 20), sticky="ew")

        self._nav_buttons: dict[str, ctk.CTkButton] = {}
        for row, key in enumerate(PAGE_INFO, start=2):
            button = ctk.CTkButton(
                self.sidebar,
                text=NAV_LABELS[key],
                anchor="w",
                height=40,
                corner_radius=8,
                fg_color="transparent",
                text_color=("gray20", "gray85"),
                hover_color=("gray85", "gray22"),
                command=lambda selected=key: self._show_page(selected),
            )
            button.grid(row=row, column=0, padx=12, pady=4, sticky="ew")
            self._nav_buttons[key] = button

        footer = ctk.CTkFrame(self.sidebar, fg_color="transparent")
        footer.grid(row=11, column=0, padx=16, pady=16, sticky="ew")
        footer.grid_columnconfigure(0, weight=1)
        self.undo_button = ctk.CTkButton(
            footer,
            text="Deshacer último cambio",
            height=36,
            fg_color=("gray82", "gray24"),
            text_color=("gray20", "gray90"),
            state="disabled",
            command=self._undo,
        )
        self.undo_button.grid(row=0, column=0, sticky="ew")
        self.status_label = ctk.CTkLabel(
            footer,
            text="Listo.",
            anchor="w",
            wraplength=175,
            text_color=("gray40", "gray65"),
        )
        self.status_label.grid(row=1, column=0, pady=(8, 0), sticky="ew")

        self.content = ctk.CTkFrame(self, corner_radius=0, fg_color=("gray96", "gray10"))
        self.content.grid(row=0, column=1, sticky="nsew")
        self.content.grid_columnconfigure(0, weight=1)
        self.content.grid_rowconfigure(2, weight=1)

        header = ctk.CTkFrame(self.content, fg_color="transparent")
        header.grid(row=0, column=0, padx=32, pady=(28, 12), sticky="ew")
        header.grid_columnconfigure(0, weight=1)
        self.page_title = ctk.CTkLabel(
            header,
            text="",
            font=ctk.CTkFont(size=27, weight="bold"),
            anchor="w",
        )
        self.page_title.grid(row=0, column=0, sticky="ew")
        self.page_subtitle = ctk.CTkLabel(
            header,
            text="",
            anchor="w",
            text_color=("gray40", "gray65"),
        )
        self.page_subtitle.grid(row=1, column=0, pady=(4, 0), sticky="ew")

        self._build_global_inputs()
        self.page_host = ctk.CTkFrame(self.content, fg_color="transparent")
        self.page_host.grid(row=2, column=0, padx=24, pady=(0, 20), sticky="nsew")
        self.page_host.grid_rowconfigure(0, weight=1)
        self.page_host.grid_columnconfigure(0, weight=1)

    def _build_global_inputs(self) -> None:
        row = ctk.CTkFrame(self.content, fg_color="transparent")
        row.grid(row=1, column=0, padx=32, pady=(0, 16), sticky="ew")
        row.grid_columnconfigure(0, weight=1)
        self.input_label = ctk.CTkLabel(
            row,
            text="Sin archivos seleccionados",
            anchor="w",
            text_color=("gray40", "gray65"),
        )
        self.input_label.grid(row=0, column=0, sticky="ew")
        ctk.CTkButton(
            row,
            text="Añadir archivos",
            width=132,
            height=36,
            command=self._choose_files,
        ).grid(row=0, column=1, padx=(8, 0))
        ctk.CTkButton(
            row,
            text="Añadir carpeta",
            width=132,
            height=36,
            fg_color=("gray82", "gray24"),
            text_color=("gray20", "gray90"),
            command=self._choose_folder,
        ).grid(row=0, column=2, padx=(8, 0))
        self.progress = ctk.CTkProgressBar(row)
        self.progress.grid(row=1, column=0, columnspan=3, pady=(8, 0), sticky="ew")
        self.progress.set(0)
        self.cancel_button = ctk.CTkButton(
            row,
            text="Cancelar",
            width=100,
            height=30,
            state="disabled",
            fg_color=("gray82", "gray24"),
            text_color=("gray20", "gray90"),
            command=self._cancel,
        )
        self.cancel_button.grid(row=2, column=2, pady=(8, 0), sticky="e")

    def _new_page(self, key: str) -> ctk.CTkScrollableFrame:
        page = ctk.CTkScrollableFrame(self.page_host, fg_color="transparent")
        page.grid(row=0, column=0, sticky="nsew")
        page.grid_columnconfigure(0, weight=1)
        self._pages[key] = page
        return page

    def _build_pages(self) -> None:
        self._pages: dict[str, ctk.CTkScrollableFrame] = {}
        self._build_convert_page(self._new_page("convertir"))
        self._build_compare_page(self._new_page("comparar"))
        self._build_library_page(self._new_page("biblioteca"))
        self._build_watermarks_page(self._new_page("marcas"))
        self._build_metadata_page(self._new_page("metadatos"))
        self._build_covers_page(self._new_page("caratulas"))
        self._build_duplicates_page(self._new_page("duplicados"))
        self._build_settings_page(self._new_page("ajustes"))

    def _show_page(self, key: str) -> None:
        self._pending_action = None
        self._pending_key = None
        for button in self._page_apply_buttons.values():
            button.configure(state="disabled")
        for page in self._pages.values():
            page.grid_remove()
        self._pages[key].grid()
        title, subtitle = PAGE_INFO[key]
        self.page_title.configure(text=title)
        self.page_subtitle.configure(text=subtitle)
        for name, button in self._nav_buttons.items():
            button.configure(
                fg_color=ACCENT if name == key else "transparent",
                text_color="white" if name == key else ("gray20", "gray85"),
                hover_color=ACCENT_HOVER if name == key else ("gray85", "gray22"),
            )

    def _field(
        self,
        parent: ctk.CTkBaseClass,
        row: int,
        label: str,
        variable: ctk.StringVar,
        *,
        tooltip: str | None = None,
    ) -> ctk.CTkEntry:
        ctk.CTkLabel(parent, text=label, anchor="w").grid(
            row=row, column=0, padx=(0, 16), pady=8, sticky="w"
        )
        entry = ctk.CTkEntry(parent, textvariable=variable)
        entry.grid(row=row, column=1, pady=8, sticky="ew")
        if tooltip:
            _tooltip(entry, tooltip)
        return entry

    def _option(
        self,
        parent: ctk.CTkBaseClass,
        row: int,
        label: str,
        variable: ctk.StringVar,
        values: list[str],
        *,
        tooltip: str | None = None,
    ) -> ctk.CTkOptionMenu:
        ctk.CTkLabel(parent, text=label, anchor="w").grid(
            row=row, column=0, padx=(0, 16), pady=8, sticky="w"
        )
        menu = ctk.CTkOptionMenu(
            parent,
            variable=variable,
            values=values,
            fg_color=ACCENT,
            button_color=ACCENT_HOVER,
            button_hover_color=ACCENT_HOVER,
        )
        menu.grid(row=row, column=1, pady=8, sticky="ew")
        if tooltip:
            _tooltip(menu, tooltip)
        return menu

    def _action_panel(self, parent: ctk.CTkBaseClass, key: str) -> None:
        actions = ctk.CTkFrame(parent, fg_color="transparent")
        actions.grid(row=100, column=0, padx=4, pady=(16, 8), sticky="ew")
        actions.grid_columnconfigure(0, weight=1)
        ctk.CTkButton(
            actions,
            text="Analizar",
            height=42,
            fg_color=("gray82", "gray24"),
            text_color=("gray20", "gray90"),
            command=lambda page=key: self._analyze_page(page),
        ).grid(row=0, column=0, padx=(0, 8), sticky="ew")
        apply_button = ctk.CTkButton(
            actions,
            text="Aplicar",
            height=42,
            state="disabled",
            command=self._apply_pending,
        )
        apply_button.grid(row=0, column=1, sticky="ew")
        self._page_apply_buttons[key] = apply_button
        preview = ctk.CTkTextbox(parent, height=170, wrap="word")
        preview.grid(row=101, column=0, padx=4, pady=(0, 16), sticky="ew")
        preview.insert("1.0", "Aquí aparecerá la vista previa. El análisis no modifica archivos.")
        preview.configure(state="disabled")
        self._page_previews[key] = preview

    def _build_convert_page(self, page: ctk.CTkScrollableFrame) -> None:
        panel = ctk.CTkFrame(page, corner_radius=12)
        panel.grid(row=0, column=0, padx=4, pady=4, sticky="ew")
        panel.grid_columnconfigure(1, weight=1)
        self.convert_quality = ctk.StringVar(value=str(self.settings.bitrate))
        self.convert_custom = ctk.StringVar(value=str(self.settings.bitrate))
        self.convert_format = ctk.StringVar(value=self.settings.format)
        self.convert_output = ctk.StringVar(value=self.settings.output or "")
        self.convert_template = ctk.StringVar(value=self.settings.template)
        self.convert_target = ctk.StringVar(value=f"{self.settings.target_lufs:g}")
        self._option(
            panel,
            0,
            "Calidad",
            self.convert_quality,
            ["64", "96", "128", "160", "192", "256", "Auto", "Personalizado"],
            tooltip="Auto adapta la calidad al bitrate del original y evita aumentarlo.",
        )
        self._field(panel, 1, "Bitrate personalizado (kbps)", self.convert_custom)
        self._option(panel, 2, "Formato", self.convert_format, list(FORMATS))
        self._field(panel, 3, "Carpeta de salida", self.convert_output)
        ctk.CTkButton(
            panel,
            text="Elegir…",
            width=96,
            command=lambda: self._choose_directory(self.convert_output),
        ).grid(row=3, column=2, padx=(8, 0), pady=8)
        self._field(panel, 4, "Plantilla de nombre", self.convert_template)
        self._option(
            panel,
            5,
            "Objetivo LUFS",
            self.convert_target,
            [f"{value:g}" for value in RECOMMENDED_TARGETS],
            tooltip="Objetivo R128/ReplayGain. Los valores habituales son −23, −18 y −16 LUFS.",
        )
        checks = ctk.CTkFrame(panel, fg_color="transparent")
        checks.grid(row=6, column=0, columnspan=3, padx=4, pady=8, sticky="w")
        self.convert_normalize = ctk.BooleanVar(value=self.settings.normalize)
        self.convert_clean = ctk.BooleanVar(value=self.settings.clean_tags)
        self.convert_covers = ctk.BooleanVar(value=self.settings.copy_covers)
        ctk.CTkCheckBox(checks, text="Normalizar volumen", variable=self.convert_normalize).pack(
            side="left", padx=(0, 16)
        )
        ctk.CTkCheckBox(checks, text="Limpiar metadatos", variable=self.convert_clean).pack(
            side="left", padx=(0, 16)
        )
        ctk.CTkCheckBox(checks, text="Conservar carátulas", variable=self.convert_covers).pack(
            side="left"
        )
        self._action_panel(page, "convertir")

    def _build_compare_page(self, page: ctk.CTkScrollableFrame) -> None:
        panel = ctk.CTkFrame(page, corner_radius=12)
        panel.grid(row=0, column=0, padx=4, pady=4, sticky="ew")
        panel.grid_columnconfigure(1, weight=1)
        self.compare_original = ctk.StringVar()
        self.compare_converted = ctk.StringVar()
        self.compare_position = ctk.StringVar(value="centro")
        self.compare_duration = ctk.StringVar(value="10")
        self._field(panel, 0, "Archivo original", self.compare_original)
        ctk.CTkButton(
            panel,
            text="Elegir…",
            width=96,
            command=lambda: self._choose_audio_file(self.compare_original),
        ).grid(row=0, column=2, padx=(8, 0), pady=8)
        self._field(panel, 1, "Archivo convertido", self.compare_converted)
        ctk.CTkButton(
            panel,
            text="Elegir…",
            width=96,
            command=lambda: self._choose_audio_file(self.compare_converted),
        ).grid(row=1, column=2, padx=(8, 0), pady=8)
        self._field(
            panel,
            2,
            "Inicio A/B (segundos o «centro»)",
            self.compare_position,
            tooltip="Ambos fragmentos usan exactamente el mismo punto de inicio.",
        )
        self._field(panel, 3, "Duración A/B (segundos)", self.compare_duration)
        buttons = ctk.CTkFrame(panel, fg_color="transparent")
        buttons.grid(row=4, column=0, columnspan=3, pady=8, sticky="w")
        self.play_a_button = ctk.CTkButton(
            buttons,
            text="Reproducir original A",
            state="disabled",
            command=lambda: self._play_ab(0),
        )
        self.play_a_button.pack(side="left", padx=(0, 8))
        self.play_b_button = ctk.CTkButton(
            buttons,
            text="Reproducir Opus B",
            state="disabled",
            command=lambda: self._play_ab(1),
        )
        self.play_b_button.pack(side="left")
        self._action_panel(page, "comparar")

    def _build_library_page(self, page: ctk.CTkScrollableFrame) -> None:
        filters = ctk.CTkFrame(page, fg_color="transparent")
        filters.grid(row=0, column=0, padx=4, pady=(4, 12), sticky="ew")
        filters.grid_columnconfigure(0, weight=1)
        self.library_search = ctk.StringVar()
        self.library_status = ctk.StringVar(value="Todos")
        ctk.CTkEntry(filters, textvariable=self.library_search, placeholder_text="Buscar…").grid(
            row=0, column=0, padx=(0, 8), sticky="ew"
        )
        ctk.CTkOptionMenu(
            filters,
            variable=self.library_status,
            values=["Todos", "Pendientes", "Convertidos", "Fallidos"],
        ).grid(row=0, column=1, padx=(0, 8))
        ctk.CTkButton(
            filters,
            text="Actualizar vista",
            command=lambda: self._start_worker(
                "Leyendo biblioteca…", self._load_library, self._render_library
            ),
        ).grid(row=0, column=2)
        table_frame = ctk.CTkFrame(page)
        table_frame.grid(row=1, column=0, padx=4, pady=4, sticky="nsew")
        table_frame.grid_columnconfigure(0, weight=1)
        table_frame.grid_rowconfigure(0, weight=1)
        columns = ("file", "artist", "title", "album", "cover", "bitrate", "warning")
        self.library_table = ttk.Treeview(
            table_frame,
            columns=columns,
            show="headings",
            selectmode="extended",
            height=12,
        )
        labels = {
            "file": "Archivo",
            "artist": "Artista",
            "title": "Título",
            "album": "Álbum",
            "cover": "Carátula",
            "bitrate": "Bitrate",
            "warning": "Avisos",
        }
        widths = {
            "file": 180,
            "artist": 140,
            "title": 150,
            "album": 150,
            "cover": 78,
            "bitrate": 88,
            "warning": 160,
        }
        for column in columns:
            self.library_table.heading(
                column,
                text=labels[column],
                command=lambda key=column: self._sort_library(key),
            )
            self.library_table.column(column, width=widths[column], minwidth=60, stretch=True)
        self.library_table.grid(row=0, column=0, sticky="nsew")
        yscroll = ttk.Scrollbar(table_frame, orient="vertical", command=self.library_table.yview)
        yscroll.grid(row=0, column=1, sticky="ns")
        self.library_table.configure(yscrollcommand=yscroll.set)
        self.library_table.bind("<<TreeviewSelect>>", self._library_selection)
        self.library_summary = ctk.CTkLabel(
            page, text="Selecciona filas para abrirlas en otra sección.", anchor="w"
        )
        self.library_summary.grid(row=2, column=0, padx=4, pady=8, sticky="ew")
        self._action_panel(page, "biblioteca")

    def _build_watermarks_page(self, page: ctk.CTkScrollableFrame) -> None:
        panel = ctk.CTkFrame(page, corner_radius=12)
        panel.grid(row=0, column=0, padx=4, pady=4, sticky="ew")
        panel.grid_columnconfigure(1, weight=1)
        self.watermark_rules = ctk.StringVar(value=self.settings.rules or "")
        self._field(
            panel,
            0,
            "Archivo de reglas TOML (opcional)",
            self.watermark_rules,
            tooltip="Deja vacío para aplicar las reglas integradas.",
        )
        ctk.CTkButton(
            panel,
            text="Elegir…",
            width=96,
            command=lambda: self._choose_rules(),
        ).grid(row=0, column=2, padx=(8, 0), pady=8)
        ctk.CTkLabel(
            panel,
            text="El análisis detecta patrones y textos repetidos. La aplicación limpia tags; no renombra archivos.",
            anchor="w",
            wraplength=720,
        ).grid(row=1, column=0, columnspan=3, padx=8, pady=(8, 12), sticky="ew")
        self._action_panel(page, "marcas")

    def _build_metadata_page(self, page: ctk.CTkScrollableFrame) -> None:
        panel = ctk.CTkFrame(page, corner_radius=12)
        panel.grid(row=0, column=0, padx=4, pady=4, sticky="ew")
        panel.grid_columnconfigure(1, weight=1)
        self.metadata_action = ctk.StringVar(value="Editar tags")
        self._option(
            panel,
            0,
            "Herramienta",
            self.metadata_action,
            [
                "Editar tags",
                "Normalizar texto",
                "Autorrellenar desde nombre",
                "Renombrar según tags",
                "Eliminar tags innecesarios",
            ],
        )
        self.metadata_artist = ctk.StringVar()
        self.metadata_title = ctk.StringVar()
        self.metadata_album = ctk.StringVar()
        self.metadata_template = ctk.StringVar(value="{artist} - {title}")
        self._field(panel, 1, "Artista", self.metadata_artist)
        self._field(panel, 2, "Título", self.metadata_title)
        self._field(panel, 3, "Álbum", self.metadata_album)
        self._field(panel, 4, "Plantilla", self.metadata_template)
        ctk.CTkLabel(
            panel,
            text="Los campos vacíos no se cambian. Renombrar admite {artist}, {album}, {track:02}, {title} y feat.",
            anchor="w",
            wraplength=720,
        ).grid(row=5, column=0, columnspan=2, padx=8, pady=(4, 12), sticky="ew")
        self._action_panel(page, "metadatos")

    def _build_covers_page(self, page: ctk.CTkScrollableFrame) -> None:
        panel = ctk.CTkFrame(page, corner_radius=12)
        panel.grid(row=0, column=0, padx=4, pady=4, sticky="ew")
        panel.grid_columnconfigure(1, weight=1)
        self.cover_action = ctk.StringVar(value="Extraer")
        self.cover_image = ctk.StringVar()
        self.cover_max_px = ctk.StringVar(value="800")
        self._option(
            panel,
            0,
            "Acción",
            self.cover_action,
            ["Extraer", "Eliminar", "Redimensionar", "Incrustar imagen"],
        )
        self._field(panel, 1, "Imagen para incrustar", self.cover_image)
        ctk.CTkButton(
            panel,
            text="Elegir…",
            width=96,
            command=self._choose_cover_image,
        ).grid(row=1, column=2, padx=(8, 0), pady=8)
        self._field(
            panel,
            2,
            "Tamaño máximo (px)",
            self.cover_max_px,
            tooltip="Redimensiona manteniendo la proporción. Requiere el extra Pillow.",
        )
        self._action_panel(page, "caratulas")

    def _build_duplicates_page(self, page: ctk.CTkScrollableFrame) -> None:
        panel = ctk.CTkFrame(page, corner_radius=12)
        panel.grid(row=0, column=0, padx=4, pady=4, sticky="ew")
        panel.grid_columnconfigure(1, weight=1)
        self.duplicate_method = ctk.StringVar(value="tags")
        self.duplicate_destination = ctk.StringVar()
        self._option(
            panel,
            0,
            "Comparar por",
            self.duplicate_method,
            ["Etiquetas", "Nombre", "Duración", "Hash", "Huella acústica"],
            tooltip="Fingerprint requiere fpcalc (Chromaprint) en el PATH.",
        )
        self._field(panel, 1, "Carpeta para duplicados", self.duplicate_destination)
        ctk.CTkButton(
            panel,
            text="Elegir…",
            width=96,
            command=lambda: self._choose_directory(self.duplicate_destination),
        ).grid(row=1, column=2, padx=(8, 0), pady=8)
        self._action_panel(page, "duplicados")

    def _build_settings_page(self, page: ctk.CTkScrollableFrame) -> None:
        panel = ctk.CTkFrame(page, corner_radius=12)
        panel.grid(row=0, column=0, padx=4, pady=4, sticky="ew")
        panel.grid_columnconfigure(1, weight=1)
        self.setting_quality = ctk.StringVar(value=str(self.settings.bitrate))
        self.setting_format = ctk.StringVar(value=self.settings.format)
        self.setting_output = ctk.StringVar(value=self.settings.output or "")
        self.setting_template = ctk.StringVar(value=self.settings.template)
        self.setting_target = ctk.StringVar(value=f"{self.settings.target_lufs:g}")
        self.setting_rules = ctk.StringVar(value=self.settings.rules or "")
        self.setting_theme = ctk.StringVar(
            value={"system": "Automático", "light": "Claro", "dark": "Oscuro"}[self.settings.theme]
        )
        self._option(
            panel,
            0,
            "Calidad predeterminada",
            self.setting_quality,
            ["64", "96", "128", "160", "192", "256"],
        )
        self._option(panel, 1, "Formato predeterminado", self.setting_format, list(FORMATS))
        self._field(panel, 2, "Carpeta de salida", self.setting_output)
        ctk.CTkButton(
            panel,
            text="Elegir…",
            width=96,
            command=lambda: self._choose_directory(self.setting_output),
        ).grid(row=2, column=2, padx=(8, 0), pady=8)
        self._field(panel, 3, "Plantilla", self.setting_template)
        self._option(
            panel,
            4,
            "Objetivo LUFS",
            self.setting_target,
            [f"{value:g}" for value in RECOMMENDED_TARGETS],
        )
        self._field(panel, 5, "Reglas TOML", self.setting_rules)
        ctk.CTkButton(panel, text="Elegir…", width=96, command=self._choose_rules).grid(
            row=5, column=2, padx=(8, 0), pady=8
        )
        self._option(
            panel,
            6,
            "Tema",
            self.setting_theme,
            ["Automático", "Claro", "Oscuro"],
        )
        self.setting_normalize = ctk.BooleanVar(value=self.settings.normalize)
        self.setting_clean = ctk.BooleanVar(value=self.settings.clean_tags)
        self.setting_covers = ctk.BooleanVar(value=self.settings.copy_covers)
        checks = ctk.CTkFrame(panel, fg_color="transparent")
        checks.grid(row=7, column=0, columnspan=3, padx=4, pady=8, sticky="w")
        ctk.CTkCheckBox(checks, text="Normalizar volumen", variable=self.setting_normalize).pack(
            side="left", padx=(0, 16)
        )
        ctk.CTkCheckBox(checks, text="Limpiar tags", variable=self.setting_clean).pack(
            side="left", padx=(0, 16)
        )
        ctk.CTkCheckBox(checks, text="Conservar carátulas", variable=self.setting_covers).pack(
            side="left"
        )
        self._action_panel(page, "ajustes")

    def _setup_dnd(self) -> None:
        try:
            self.TkdndVersion = TkinterDnD._require(self)
            self.drop_target_register(DND_FILES)
            self.dnd_bind("<<Drop>>", self._on_drop)
        except (RuntimeError, tk.TclError, AttributeError) as exc:
            self.status_label.configure(text=f"Arrastrar y soltar no disponible: {exc}")

    def _on_drop(self, event: object) -> str:
        raw = getattr(event, "data", "") or ""
        try:
            paths = [Path(item) for item in self.tk.splitlist(raw) if item]
        except tk.TclError:
            paths = [Path(raw)] if raw else []
        self._set_inputs(paths)
        return "copy"

    def _set_inputs(self, paths: list[Path]) -> None:
        valid = [
            item.expanduser()
            for item in paths
            if item.is_dir() or (item.is_file() and item.suffix.lower() in SUPPORTED_EXTENSIONS)
        ]
        if not valid:
            self.status_label.configure(text="No se encontraron archivos o carpetas de audio.")
            return
        self._inputs = valid
        names = ", ".join(path.name for path in valid[:3])
        remaining = f" y {len(valid) - 3} más" if len(valid) > 3 else ""
        self.input_label.configure(text=f"{len(valid)} elemento(s): {names}{remaining}")
        if not self.convert_output.get().strip():
            self.convert_output.set(str(default_output_dir(valid)))

    def _choose_files(self) -> None:
        selected = filedialog.askopenfilenames(
            title="Elegir archivos de audio",
            filetypes=[("Audio", "*.mp3 *.m4a *.flac *.wav *.ogg *.wma *.aac *.opus")],
        )
        if selected:
            self._set_inputs([Path(item) for item in selected])

    def _choose_folder(self) -> None:
        selected = filedialog.askdirectory(title="Elegir carpeta de música")
        if selected:
            self._set_inputs([Path(selected)])

    def _choose_directory(self, variable: ctk.StringVar) -> None:
        selected = filedialog.askdirectory(title="Elegir carpeta")
        if selected:
            variable.set(selected)

    def _choose_audio_file(self, variable: ctk.StringVar) -> None:
        selected = filedialog.askopenfilename(
            title="Elegir audio",
            filetypes=[("Audio", "*.mp3 *.m4a *.flac *.wav *.ogg *.wma *.aac *.opus")],
        )
        if selected:
            variable.set(selected)

    def _choose_cover_image(self) -> None:
        selected = filedialog.askopenfilename(
            title="Elegir carátula",
            filetypes=[("Imágenes", "*.jpg *.jpeg *.png *.webp *.bmp")],
        )
        if selected:
            self.cover_image.set(selected)

    def _choose_rules(self) -> None:
        selected = filedialog.askopenfilename(
            title="Elegir reglas TOML", filetypes=[("TOML", "*.toml"), ("Todos", "*.*")]
        )
        if selected:
            self.setting_rules.set(selected)
            self.watermark_rules.set(selected)

    def _selected_audio(self, *, include_opus: bool = True) -> list[Path]:
        extensions = SUPPORTED_EXTENSIONS if include_opus else AUDIO_EXTENSIONS
        paths: list[Path] = []
        seen: set[str] = set()
        for source in self._source_inputs():
            for path in iter_audio_files(source, recursive=True, extensions=extensions):
                key = str(path.resolve()).casefold()
                if key not in seen:
                    paths.append(path)
                    seen.add(key)
        return paths

    def _require_selection(self) -> list[Path]:
        paths = self._selected_audio()
        if not paths:
            raise ValueError("Añade primero uno o varios archivos o una carpeta de audio.")
        return paths

    def _analyze_page(self, key: str) -> None:
        actions: dict[
            str,
            tuple[
                str,
                Callable[[], object],
                Callable[[object], str],
                Callable[[object], object] | None,
            ],
        ] = {
            "convertir": (
                "Preparando conversión…",
                self._analyze_conversion,
                self._render_conversion,
                self._apply_conversion,
            ),
            "comparar": (
                "Comparando audio…",
                self._analyze_comparison,
                self._render_comparison,
                self._apply_comparison,
            ),
            "biblioteca": (
                "Leyendo biblioteca…",
                self._load_library,
                self._render_library_result,
                self._scan_library,
            ),
            "marcas": (
                "Buscando marcas de agua…",
                self._analyze_watermarks,
                self._render_watermarks,
                self._apply_watermarks,
            ),
            "metadatos": (
                "Analizando metadatos…",
                self._analyze_metadata,
                self._render_metadata,
                self._apply_metadata,
            ),
            "caratulas": (
                "Analizando carátulas…",
                self._analyze_covers,
                self._render_covers,
                self._apply_covers,
            ),
            "duplicados": (
                "Buscando duplicados…",
                self._analyze_duplicates,
                self._render_duplicates,
                self._apply_duplicates,
            ),
            "ajustes": (
                "Validando ajustes…",
                self._analyze_settings,
                self._render_settings,
                self._save_settings,
            ),
        }
        label, work, render, apply = actions[key]
        snapshot = self._capture_snapshot()

        def complete(result: object) -> None:
            text = render(result)
            self._set_preview(key, text)
            pending = (
                None
                if apply is None
                else lambda: self._with_snapshot(
                    lambda: apply(result),
                    snapshot,
                )
            )
            self._pending_action = pending
            self._pending_key = key
            self._page_apply_buttons[key].configure(state="normal" if pending else "disabled")
            if key == "biblioteca" and isinstance(result, LibraryView):
                self._render_library(result)

        self._start_worker(
            label,
            lambda: self._with_snapshot(work, snapshot),
            complete,
        )

    def _capture_snapshot(self) -> GuiSnapshot:
        values = {
            name: value.get() for name, value in vars(self).items() if isinstance(value, Variable)
        }
        return GuiSnapshot(values=values, inputs=tuple(self._inputs))

    def _with_snapshot(self, work: Callable[[], object], snapshot: GuiSnapshot) -> object:
        self._active_snapshot = snapshot
        try:
            return work()
        finally:
            self._active_snapshot = None

    def _value(self, name: str) -> object:
        if self._active_snapshot is not None and name in self._active_snapshot.values:
            return self._active_snapshot.values[name]
        variable = getattr(self, name)
        return variable.get()

    def _source_inputs(self) -> tuple[Path, ...]:
        if self._active_snapshot is not None:
            return self._active_snapshot.inputs
        return tuple(self._inputs)

    def _set_preview(self, key: str, text: str) -> None:
        box = self._page_previews[key]
        box.configure(state="normal")
        box.delete("1.0", "end")
        box.insert("1.0", text or "No hay cambios que mostrar.")
        box.configure(state="disabled")

    def _start_worker(
        self,
        label: str,
        work: Callable[[], object],
        on_success: Callable[[object], None],
        *,
        cancellable: bool = False,
    ) -> None:
        if self._worker is not None and self._worker.is_alive():
            self.status_label.configure(text="Espera a que termine la operación actual.")
            return
        self.status_label.configure(text=label)
        self._cancel_event.clear()
        self.cancel_button.configure(state="normal" if cancellable else "disabled")

        def run() -> None:
            try:
                self._events.put(("success", (work(), on_success)))
            except Exception as exc:
                self._events.put(("error", f"{label.rstrip('…')}: {exc}"))

        self._worker = threading.Thread(target=run, daemon=True)
        self._worker.start()

    def _poll_events(self) -> None:
        try:
            while True:
                kind, payload = self._events.get_nowait()
                if kind == "progress" and isinstance(payload, ConversionJob):
                    self._progress_done += 1
                    if self._progress_total:
                        self.progress.set(min(1.0, self._progress_done / self._progress_total))
                    self.status_label.configure(
                        text=f"{payload.status.value}: {payload.source.name}"
                    )
                elif kind == "total":
                    self._progress_total = int(payload)
                    self._progress_done = 0
                    self.progress.set(0)
                elif kind == "compare_paths":
                    original, converted = payload
                    self.compare_original.set(original)
                    self.compare_converted.set(converted)
                elif kind == "success":
                    result, callback = payload
                    self._worker = None
                    self.cancel_button.configure(state="disabled")
                    callback(result)
                elif kind == "error":
                    self._worker = None
                    self.cancel_button.configure(state="disabled")
                    self.status_label.configure(text=str(payload))
                    messagebox.showerror("opusmate", str(payload))
        except queue.Empty:
            pass
        self.after(100, self._poll_events)

    def _cancel(self) -> None:
        if self._worker is not None and self._worker.is_alive():
            self._cancel_event.set()
            self.cancel_button.configure(state="disabled")
            self.status_label.configure(text="Cancelando la conversión en curso…")

    def _apply_pending(self) -> None:
        action = self._pending_action
        pending_key = self._pending_key
        if action is None:
            return
        if not messagebox.askyesno(
            "Confirmar cambios",
            "Se aplicarán los cambios a los archivos seleccionados. ¿Continuar?",
        ):
            return
        self._pending_action = None
        self._pending_key = None
        for button in self._page_apply_buttons.values():
            button.configure(state="disabled")

        def complete(result: object) -> None:
            if isinstance(result, OperationOutcome):
                self.status_label.configure(text=result.message)
                self._undo_action = result.undo
                self.undo_button.configure(state="normal" if result.undo else "disabled")
                if result.undo:
                    self.undo_button.configure(text="Deshacer último cambio")
                if result.on_complete:
                    result.on_complete()
            else:
                self.status_label.configure(text=str(result))

        self._start_worker(
            "Aplicando cambios…",
            action,
            complete,
            cancellable=pending_key == "convertir",
        )

    def _audio_rules(self) -> CleanupRules:
        path = self.settings.rules
        return CleanupRules.from_file(path) if path else CleanupRules.default()

    def _analyze_conversion(self) -> ConversionAnalysis:
        inputs = list(self._source_inputs())
        if not inputs:
            raise ValueError("Añade una carpeta o archivos antes de analizar.")
        info = check_ffmpeg()
        if info.path is None:
            raise RuntimeError(info.message)
        quality = str(self._value("convert_quality"))
        auto = quality.lower() == "auto"
        if quality == "Personalizado":
            bitrate = int(self._value("convert_custom"))
        elif auto:
            bitrate = self.settings.bitrate
        else:
            bitrate = int(quality)
        if bitrate <= 0:
            raise ValueError("El bitrate debe ser mayor que cero.")
        output = str(self._value("convert_output")).strip() or str(default_output_dir(inputs))
        output_format = resolve_format(str(self._value("convert_format")))
        template = str(self._value("convert_template")).strip() or self.settings.template
        target_lufs = float(self._value("convert_target"))
        normalize = bool(self._value("convert_normalize"))
        options = ConversionOptions(
            input_path=inputs[0],
            output_dir=Path(output).expanduser(),
            bitrate=bitrate,
            output_format=output_format,
            template=template,
            rules=self._audio_rules(),
            clean_tags=bool(self._value("convert_clean")),
            copy_covers=bool(self._value("convert_covers")),
            workers=default_workers(),
            ffmpeg=info.path,
            auto_bitrate=auto,
            library_path=default_library_path(),
        )
        jobs = build_jobs(options, inputs)
        for job in jobs:
            if job.status is JobStatus.PENDING:
                plan = plan_bitrate(
                    bitrate,
                    job.source,
                    auto=auto,
                    lossless_output=output_format.lossless,
                )
                job.bitrate = plan.bitrate
                if plan.warning:
                    job.warnings.append(plan.warning)
        rsgain = None
        if normalize and output_format.key != "opus":
            rsgain = check_rsgain().path
        self.settings = validate_config(
            Config(
                **{
                    **self.settings.to_dict(),
                    "bitrate": bitrate,
                    "format": output_format.key,
                    "output": output,
                    "template": template,
                    "normalize": normalize,
                    "clean_tags": bool(self._value("convert_clean")),
                    "copy_covers": bool(self._value("convert_covers")),
                    "target_lufs": target_lufs,
                }
            )
        )
        return ConversionAnalysis(options, jobs, info.path, rsgain, auto, normalize, target_lufs)

    @staticmethod
    def _render_conversion(result: object) -> str:
        if not isinstance(result, ConversionAnalysis):
            return "No se pudo preparar la conversión."
        if not result.jobs:
            return "No se encontraron archivos compatibles."
        lines = [f"Se encontraron {len(result.jobs)} archivo(s):"]
        for job in result.jobs:
            bitrate = f" · {job.bitrate} kbps" if job.bitrate else ""
            warnings = f" · Aviso: {'; '.join(job.warnings)}" if job.warnings else ""
            lines.append(f"• {job.source.name} → {job.destination.name}{bitrate}{warnings}")
        return "\n".join(lines)

    def _apply_conversion(self, result: object) -> OperationOutcome:
        if not isinstance(result, ConversionAnalysis):
            raise TypeError("El análisis de conversión no es válido.")
        save_config(self.settings)
        self._events.put(("total", len(result.jobs)))
        jobs = run_jobs(
            result.jobs,
            result.options,
            on_progress=lambda job: self._events.put(("progress", job)),
            should_cancel=self._cancel_event.is_set,
        )
        converted = [job.destination for job in jobs if job.status is JobStatus.CONVERTED]
        warnings: list[str] = []
        if converted and result.normalize and not self._cancel_event.is_set():
            if result.options.output_format.key == "opus":
                normalized = normalize_opus_files(
                    converted,
                    result.ffmpeg,
                    target_lufs=result.target_lufs,
                )
                warnings.extend(item.error for item in normalized if item.error)
            elif result.rsgain is not None:
                normalized = normalize_files(
                    converted,
                    result.rsgain,
                    target_lufs=result.target_lufs,
                )
                if not normalized.success:
                    warnings.append(normalized.error or "rsgain no pudo normalizar.")
            else:
                warnings.append("No se encontró rsgain; se omitió la normalización.")
        failed = sum(job.status is JobStatus.FAILED for job in jobs)
        skipped = sum(job.status is JobStatus.SKIPPED for job in jobs)
        message = f"Conversión terminada: {len(converted)} convertida(s), {skipped} omitida(s), {failed} fallida(s)."
        if warnings:
            message += " Aviso: " + "; ".join(warnings)

        def undo() -> str:
            for path in converted:
                path.unlink(missing_ok=True)
            return f"Se eliminaron {len(converted)} salida(s) de la última conversión."

        return OperationOutcome(message, undo if converted else None)

    def _analyze_comparison(self) -> ComparisonResult:
        original = Path(str(self._value("compare_original"))).expanduser()
        converted = Path(str(self._value("compare_converted"))).expanduser()
        if not original.is_file() or not converted.is_file():
            selected = self._selected_audio()
            if len(selected) < 2:
                raise ValueError("Elige dos archivos de audio para comparar.")
            original, converted = selected[0], selected[1]
        position_text = str(self._value("compare_position")).strip().lower()
        start = None if position_text in {"", "centro", "medio"} else float(position_text)
        duration = float(self._value("compare_duration"))
        if duration <= 0:
            raise ValueError("La duración A/B debe ser mayor que cero.")
        info = check_ffmpeg()
        if info.path is None:
            raise RuntimeError(info.message)
        self._events.put(("compare_paths", (str(original), str(converted))))
        result = compare_files(
            original,
            converted,
            ffmpeg=info.path,
            ab_duration=duration,
            ab_start=start,
        )
        self._ab_preview = result.ab
        return result

    @staticmethod
    def _render_comparison(result: object) -> str:
        if not isinstance(result, ComparisonResult):
            return "No se pudo completar la comparación."
        lines = [
            f"Original: {result.original.name} · {result.original_size:,} bytes · {result.original_bitrate or '—'} bps",
            f"Convertido: {result.converted.name} · {result.converted_size:,} bytes · {result.converted_bitrate or '—'} bps",
            f"Ahorro: {result.saved_bytes:,} bytes ({result.reduction_percent:.1f} %)",
        ]
        if result.loudness_delta is not None:
            lines.append(f"Diferencia de loudness: {result.loudness_delta:+.2f} LU")
        if result.spectral_similarity is not None:
            lines.append(f"Similitud espectral: {result.spectral_similarity:.1f} %")
        if result.spectral_difference_db is not None:
            lines.append(f"Diferencia espectral: {result.spectral_difference_db:.2f} dB")
        if result.error:
            lines.append(f"Aviso: {result.error}")
        if result.ab:
            lines.append(
                f"A/B: mismo punto en {result.ab.start:.1f}s, {result.ab.duration:.1f}s de duración."
            )
        return "\n".join(lines)

    def _apply_comparison(self, result: object) -> OperationOutcome:
        if not isinstance(result, ComparisonResult) or result.ab is None:
            raise ValueError("No hay un fragmento A/B listo para extraer.")
        info = check_ffmpeg()
        if info.path is None:
            raise RuntimeError(info.message)
        destination = config_path().parent / "ab"
        files = extract_ab_preview(result.ab, destination, ffmpeg=info.path)

        def undo() -> OperationOutcome:
            for path in files:
                path.unlink(missing_ok=True)
            return OperationOutcome(
                "Se eliminaron los fragmentos A/B temporales.",
                on_complete=lambda: self._clear_ab_preview(),
            )

        return OperationOutcome(
            f"Fragmentos A/B preparados en {destination}.",
            undo,
            lambda: self._enable_ab_preview(files),
        )

    def _enable_ab_preview(self, files: tuple[Path, Path]) -> None:
        self._ab_files = files
        self.play_a_button.configure(state="normal")
        self.play_b_button.configure(state="normal")

    def _clear_ab_preview(self) -> None:
        self._ab_files = None
        self.play_a_button.configure(state="disabled")
        self.play_b_button.configure(state="disabled")

    def _play_ab(self, index: int) -> None:
        if self._ab_files is None:
            self.status_label.configure(text="Primero analiza y prepara los fragmentos A/B.")
            return
        try:
            if sys.platform.startswith("win"):
                import winsound

                winsound.PlaySound(None, winsound.SND_PURGE)
                winsound.PlaySound(
                    str(self._ab_files[index]),
                    winsound.SND_FILENAME | winsound.SND_ASYNC,
                )
            else:
                subprocess.Popen(["ffplay", "-nodisp", "-autoexit", str(self._ab_files[index])])
        except (ImportError, OSError) as exc:
            messagebox.showerror(
                "Reproductor A/B",
                f"No se pudo reproducir el fragmento. En este sistema se necesita ffplay.\n{exc}",
            )

    def _load_library(self) -> LibraryView:
        status = {
            "Todos": None,
            "Pendientes": "pending",
            "Convertidos": "converted",
            "Fallidos": "failed",
        }[str(self._value("library_status"))]
        entries = library_list(
            default_library_path(),
            status=status,
            search=str(self._value("library_search")).strip() or None,
        )
        return LibraryView(
            entries=entries,
            covers={entry.path: has_cover(entry.path) for entry in entries},
            stats=library_stats(default_library_path()),
        )

    def _render_library_result(self, result: object) -> str:
        if not isinstance(result, LibraryView):
            return "No se pudo leer la biblioteca."
        stats = result.stats
        return (
            f"Archivos registrados: {len(result.entries)}\n"
            f"Total en biblioteca: {stats.total_files} · {stats.converted} convertidos · "
            f"{stats.pending} pendientes · {stats.failed} fallidos\n"
            f"Ahorro registrado: {stats.saved_bytes:,} bytes ({stats.savings_percent:.1f} %)."
        )

    def _render_library(self, result: object) -> None:
        if isinstance(result, LibraryView):
            entries = result.entries
            covers = result.covers
        else:
            entries = result if isinstance(result, list) else []
            covers = {entry.path: False for entry in entries if isinstance(entry, LibraryEntry)}
        self._library_entries = [item for item in entries if isinstance(item, LibraryEntry)]
        for item in self.library_table.get_children():
            self.library_table.delete(item)
        self._library_rows.clear()
        key, reverse = self._library_sort
        sorted_entries = sorted(
            self._library_entries,
            key=lambda entry: (
                covers.get(entry.path, False)
                if key == "cover"
                else (entry.error or "").casefold()
                if key == "warning"
                else str(getattr(entry, key, entry.path)).casefold()
            ),
            reverse=reverse,
        )
        for index, entry in enumerate(sorted_entries):
            cover = "Sí" if covers.get(entry.path, False) else "No"
            warning = entry.error or ("Sin carátula" if cover == "No" else "")
            iid = str(index)
            self.library_table.insert(
                "",
                "end",
                iid=iid,
                values=(
                    entry.path.name,
                    entry.artist,
                    entry.title,
                    entry.album,
                    cover,
                    f"{entry.bitrate / 1000:.0f} kbps" if entry.bitrate else "—",
                    warning,
                ),
            )
            self._library_rows[iid] = entry
        self.library_summary.configure(text=f"{len(self._library_entries)} archivo(s) visibles.")

    def _sort_library(self, key: str) -> None:
        self._library_sort = (
            key,
            not self._library_sort[1] if self._library_sort[0] == key else False,
        )
        self._render_library(self._library_entries)

    def _library_selection(self, _event: object = None) -> None:
        selected = [
            self._library_rows[iid]
            for iid in self.library_table.selection()
            if iid in self._library_rows
        ]
        self.library_summary.configure(
            text=f"{len(selected)} archivo(s) seleccionado(s); los puedes cargar en otra sección."
        )
        self._inputs = [entry.path for entry in selected]
        self.input_label.configure(
            text=f"{len(selected)} archivo(s) seleccionados"
            if selected
            else "Sin archivos seleccionados"
        )

    def _scan_library(self, _result: object) -> OperationOutcome:
        roots = [path for path in self._source_inputs() if path.is_dir()]
        if not roots:
            raise ValueError("Selecciona una carpeta para escanear la biblioteca.")
        result = scan_library(roots[0], default_library_path())
        entries = library_list(default_library_path())
        view = LibraryView(
            entries,
            {entry.path: has_cover(entry.path) for entry in entries},
            library_stats(default_library_path()),
        )
        return OperationOutcome(
            f"Escaneo terminado: {result.added} nuevos, {result.updated} modificados, "
            f"{result.unchanged} sin cambios.",
            on_complete=lambda: self._render_library(view),
        )

    def _watermark_rules(self):
        rule_path = str(self._value("watermark_rules")).strip()
        return load_watermark_rules(rule_path) if rule_path else load_watermark_rules()

    def _analyze_watermarks(self) -> list[WatermarkHit]:
        paths = self._require_selection()
        return detect_watermarks(paths, rules=self._watermark_rules())

    @staticmethod
    def _render_watermarks(result: object) -> str:
        hits = result if isinstance(result, list) else []
        if not hits:
            return "No se detectaron marcas de agua."
        return "\n".join(
            f"• {hit.path.name} · {hit.field}: {hit.text} ({hit.reason})" for hit in hits
        )

    def _apply_watermarks(self, result: object) -> OperationOutcome:
        hits = result if isinstance(result, list) else []
        paths = sorted({hit.path for hit in hits})
        if not paths:
            return OperationOutcome("No hay marcas de agua que aplicar.")
        backup = create_backup(paths, label="watermarks")
        outcome = apply_watermarks(
            paths,
            rules=self._watermark_rules(),
            clean_filenames=False,
        )
        errors = [item.error for item in outcome if item.error]
        return OperationOutcome(
            f"Etiquetas limpiadas en {sum(bool(item.fields) for item in outcome)} archivo(s)."
            + (f" Avisos: {'; '.join(errors)}" if errors else ""),
            lambda: restore_backup(backup),
        )

    def _analyze_metadata(self) -> object:
        paths = self._require_selection()
        action = str(self._value("metadata_action"))
        if action == "Editar tags":
            updates = {
                key: str(self._value(value)).strip()
                for key, value in {
                    "artist": "metadata_artist",
                    "title": "metadata_title",
                    "album": "metadata_album",
                }.items()
                if str(self._value(value)).strip()
            }
            if not updates:
                raise ValueError("Escribe al menos un campo que quieras cambiar.")
            return ("edit", paths, updates)
        if action == "Normalizar texto":
            return ("normalize", paths, normalize_tags(paths, dry_run=True))
        if action == "Autorrellenar desde nombre":
            return ("autofill", paths, tags_from_filename(paths, dry_run=True))
        if action == "Renombrar según tags":
            return (
                "rename",
                paths,
                tags_to_filename(
                    paths,
                    template=str(self._value("metadata_template")),
                    dry_run=True,
                ),
            )
        return ("prune", paths, prune_tags(paths, dry_run=True))

    @staticmethod
    def _render_metadata(result: object) -> str:
        if not isinstance(result, tuple) or len(result) != 3:
            return "No se pudo analizar los metadatos."
        action, _paths, data = result
        if action == "edit":
            return "Se actualizarían estos campos:\n" + "\n".join(
                f"• {key}: {value}" for key, value in data.items()
            )
        if action == "normalize":
            rows = data
            return (
                "\n".join(
                    f"• {row.path.name} · {row.field}: {row.before} → {row.after}" for row in rows
                )
                or "Los metadatos ya están normalizados."
            )
        if action == "autofill":
            return (
                "\n".join(
                    f"• {row.path.name}: {', '.join(f'{key}={value}' for key, value in row.parsed.items())}"
                    for row in data
                )
                or "No hay nombres que coincidan con el patrón «Artista - Título»."
            )
        if action == "rename":
            return (
                "\n".join(f"• {row.source.name} → {row.destination.name}" for row in data)
                or "No hay nombres que cambiar."
            )
        return (
            "\n".join(
                f"• {path.name}: {', '.join(result.changed)}"
                for path, result in data
                if result.changed
            )
            or "No hay tags innecesarios."
        )

    def _apply_metadata(self, result: object) -> OperationOutcome:
        if not isinstance(result, tuple) or len(result) != 3:
            raise TypeError("El análisis de metadatos no es válido.")
        action, paths, data = result
        if action == "rename":
            renamed = tags_to_filename(
                paths,
                template=str(self._value("metadata_template")),
                dry_run=False,
            )
            pairs = [(row.source, row.destination) for row in renamed if row.changed]

            def undo_rename() -> str:
                for source, destination in reversed(pairs):
                    if destination.exists():
                        destination.rename(source)
                return f"Se restauraron {len(pairs)} nombres."

            return OperationOutcome(
                f"Renombrados {len(pairs)} archivo(s).",
                undo_rename if pairs else None,
            )

        backup = create_backup(paths, label="metadata")
        if action == "edit":
            changes = batch_update(paths, data)
            message = (
                f"Metadatos actualizados en {sum(item.changed for _, item in changes)} archivo(s)."
            )
        elif action == "normalize":
            changes = normalize_tags(paths)
            message = f"Normalizados {len(changes)} campo(s)."
        elif action == "autofill":
            changes = tags_from_filename(paths)
            message = (
                f"Autorrelleno aplicado a {sum(bool(item.updated) for item in changes)} archivo(s)."
            )
        else:
            changes = prune_tags(paths)
            message = f"Tags innecesarios eliminados de {sum(item.changed for _, item in changes)} archivo(s)."
        return OperationOutcome(message, lambda: restore_backup(backup))

    def _analyze_covers(self) -> tuple[str, list[Path], list[bool], Path | None, int]:
        paths = self._require_selection()
        action = str(self._value("cover_action"))
        image_text = str(self._value("cover_image")).strip()
        image = Path(image_text).expanduser() if image_text else None
        max_px = int(self._value("cover_max_px"))
        if max_px < 1:
            raise ValueError("El tamaño máximo debe ser mayor que cero.")
        if action == "Incrustar imagen" and (image is None or not image.is_file()):
            raise ValueError("Selecciona una imagen válida para incrustar.")
        present = [has_cover(path) for path in paths]
        return action, paths, present, image, max_px

    @staticmethod
    def _render_covers(result: object) -> str:
        if not isinstance(result, tuple):
            return "No se pudo analizar las carátulas."
        action, paths, present, image, max_px = result
        lines = [f"Acción: {action}"]
        if image:
            lines.append(f"Imagen: {image.name}")
        if action == "Extraer":
            lines.extend(
                f"• {path.name}: {'se extraería' if cover else 'sin carátula'}"
                for path, cover in zip(paths, present, strict=False)
            )
        elif action == "Eliminar":
            lines.extend(
                f"• {path.name}: {'se eliminaría' if cover else 'sin carátula'}"
                for path, cover in zip(paths, present, strict=False)
            )
        elif action == "Redimensionar":
            lines.extend(
                f"• {path.name}: hasta {max_px} px"
                for path, cover in zip(paths, present, strict=False)
                if cover
            )
        else:
            lines.extend(f"• {path.name}: se incrustaría la imagen" for path in paths)
        return "\n".join(lines)

    def _apply_covers(self, result: object) -> OperationOutcome:
        if not isinstance(result, tuple):
            raise TypeError("El análisis de carátulas no es válido.")
        action, paths, present, image, max_px = result
        targets = [
            path
            for path, cover in zip(paths, present, strict=False)
            if cover or action == "Incrustar imagen"
        ]
        if action == "Extraer":
            outputs: list[Path] = []
            for path, cover in zip(paths, present, strict=False):
                if not cover:
                    continue
                image_data = extract_cover(path)
                if image_data is None:
                    continue
                data, mime = image_data
                extension = ".png" if mime == "image/png" else ".jpg"
                directory = path.parent / "covers"
                directory.mkdir(parents=True, exist_ok=True)
                destination = directory / f"{sanitize_filename(path.stem)}{extension}"
                destination.write_bytes(data)
                outputs.append(destination)
            return OperationOutcome(
                f"Extraídas {len(outputs)} carátula(s).",
                lambda: [path.unlink(missing_ok=True) for path in outputs],
            )
        backup = create_backup(targets, label="covers")
        changed = 0
        errors: list[str] = []
        for path in targets:
            if action == "Eliminar":
                changed += bool(remove_cover(path))
            elif action == "Incrustar imagen" and image is not None:
                if embed_cover_file(path, image):
                    changed += 1
                elif not has_cover(path):
                    errors.append(f"{path.name}: no se pudo incrustar la imagen.")
            elif action == "Redimensionar":
                picture = extract_cover(path)
                if picture is None:
                    continue
                try:
                    data, mime = resize_cover(picture[0], max_px=max_px)
                except RuntimeError as exc:
                    raise RuntimeError(str(exc)) from exc
                if remove_cover(path) and embed_cover(path, data, mime):
                    changed += 1
        message = f"Carátulas modificadas en {changed} archivo(s)."
        if errors:
            message += " " + " ".join(errors)
        return OperationOutcome(message, lambda: restore_backup(backup))

    def _analyze_duplicates(self) -> list[DuplicateGroup]:
        paths = self._require_selection()
        infos = [inspect_audio(path) for path in paths]
        method = {
            "Etiquetas": "tags",
            "Nombre": "name",
            "Duración": "duration",
            "Hash": "hash",
            "Huella acústica": "fingerprint",
        }[str(self._value("duplicate_method"))]
        return group_duplicates(infos, by=method)

    @staticmethod
    def _render_duplicates(result: object) -> str:
        groups = result if isinstance(result, list) else []
        if not groups:
            return "No se encontraron duplicados con este criterio."
        lines: list[str] = []
        for group in groups:
            lines.append(f"Grupo: {group.key}")
            lines.append(f"  Conservar: {group.keeper.path.name}")
            lines.extend(f"  Mover: {item.path.name}" for item in group.duplicates)
        return "\n".join(lines)

    def _apply_duplicates(self, result: object) -> OperationOutcome:
        groups = result if isinstance(result, list) else []
        if not groups:
            return OperationOutcome("No hay duplicados que mover.")
        selected = [item.path for group in groups for item in group.duplicates]
        backup = create_backup(selected, label="duplicates")
        destination = str(self._value("duplicate_destination")).strip()
        if not destination:
            destination = str(selected[0].parent / "duplicados")
        moved = move_duplicates(groups, destination)
        errors = [item.error for item in moved if item.error]

        def undo() -> str:
            for item in reversed(moved):
                if item.destination and item.destination.exists():
                    item.destination.parent.mkdir(parents=True, exist_ok=True)
                    shutil.move(str(item.destination), str(item.path))
            restore_backup(backup)
            return f"Se restauraron {len(moved) - len(errors)} archivo(s) duplicado(s)."

        return OperationOutcome(
            f"Movidos {len(moved) - len(errors)} duplicado(s) a {destination}."
            + (f" Avisos: {'; '.join(errors)}" if errors else ""),
            undo if moved else None,
        )

    def _analyze_settings(self) -> Config:
        return self._settings_from_controls()

    def _settings_from_controls(self) -> Config:
        theme = {
            "Automático": "system",
            "Claro": "light",
            "Oscuro": "dark",
        }[str(self._value("setting_theme"))]
        return validate_config(
            Config(
                bitrate=int(self._value("setting_quality")),
                format=str(self._value("setting_format")),
                output=str(self._value("setting_output")).strip() or None,
                template=str(self._value("setting_template")).strip(),
                target_lufs=float(self._value("setting_target")),
                rules=str(self._value("setting_rules")).strip() or None,
                theme=theme,
                normalize=bool(self._value("setting_normalize")),
                clean_tags=bool(self._value("setting_clean")),
                copy_covers=bool(self._value("setting_covers")),
                jobs=self.settings.jobs,
            )
        )

    @staticmethod
    def _render_settings(result: object) -> str:
        if not isinstance(result, Config):
            return "Los ajustes no son válidos."
        return (
            f"Calidad: {result.bitrate} kbps · Formato: {result.format}\n"
            f"Salida: {result.output or 'automática'}\nPlantilla: {result.template}\n"
            f"Objetivo: {result.target_lufs:g} LUFS · Tema: {result.theme}\n"
            f"Reglas: {result.rules or 'integradas'}"
        )

    def _save_settings(self, result: object) -> OperationOutcome:
        if not isinstance(result, Config):
            raise TypeError("Los ajustes no son válidos.")
        previous = self.settings
        saved_path = save_config(result)
        return OperationOutcome(
            f"Ajustes guardados en {saved_path}.",
            lambda: self._restore_settings(previous),
            lambda: self._apply_settings_to_ui(result),
        )

    def _apply_settings_to_ui(self, settings: Config) -> None:
        self.settings = settings
        ctk.set_appearance_mode(settings.theme)
        self.convert_quality.set(str(settings.bitrate))
        self.convert_format.set(settings.format)
        self.convert_output.set(settings.output or "")
        self.convert_template.set(settings.template)
        self.convert_target.set(f"{settings.target_lufs:g}")
        self.convert_normalize.set(settings.normalize)
        self.convert_clean.set(settings.clean_tags)
        self.convert_covers.set(settings.copy_covers)
        self.watermark_rules.set(settings.rules or "")
        self.setting_quality.set(str(settings.bitrate))
        self.setting_format.set(settings.format)
        self.setting_output.set(settings.output or "")
        self.setting_template.set(settings.template)
        self.setting_target.set(f"{settings.target_lufs:g}")
        self.setting_rules.set(settings.rules or "")
        self.setting_theme.set(
            {"system": "Automático", "light": "Claro", "dark": "Oscuro"}[settings.theme]
        )
        self.setting_normalize.set(settings.normalize)
        self.setting_clean.set(settings.clean_tags)
        self.setting_covers.set(settings.copy_covers)

    def _restore_settings(self, settings: Config) -> OperationOutcome:
        save_config(settings)
        return OperationOutcome(
            "Se restauraron los ajustes anteriores.",
            on_complete=lambda: self._apply_settings_to_ui(settings),
        )

    def _undo(self) -> None:
        action = self._undo_action
        if action is None:
            return
        if not messagebox.askyesno("Deshacer", "¿Deshacer el último cambio aplicado?"):
            return
        self._undo_action = None
        self.undo_button.configure(state="disabled")

        def complete(result: object) -> None:
            if isinstance(result, OperationOutcome):
                self.status_label.configure(text=result.message)
                if result.on_complete:
                    result.on_complete()
            else:
                self.status_label.configure(text=str(result))

        self._start_worker("Deshaciendo…", action, complete)

    def _on_close(self) -> None:
        if (
            self._worker is not None
            and self._worker.is_alive()
            and not messagebox.askyesno(
                "opusmate",
                "Hay una operación en curso. ¿Quieres cerrar de todos modos?",
            )
        ):
            return
        try:
            import winsound

            winsound.PlaySound(None, winsound.SND_PURGE)
        except ImportError:
            pass
        self.destroy()


def main() -> None:
    """Punto de entrada ``opusmate-gui`` y ``opusmate gui``."""
    app = OpusmateApp()
    app.mainloop()


if __name__ == "__main__":  # pragma: no cover - solo al ejecutar el módulo
    main()

import { getCurrentWebview } from "@tauri-apps/api/webview";
import { invoke, isTauri } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { open } from "@tauri-apps/plugin-dialog";
import { relaunch } from "@tauri-apps/plugin-process";
import { check, type Update } from "@tauri-apps/plugin-updater";
import { AnimatePresence, motion } from "framer-motion";
import {
  AudioLines,
  ChartNoAxesCombined,
  Disc3,
  FileAudio2,
  FolderOpen,
  Image,
  Library,
  ListMusic,
  RotateCcw,
  Search,
  Settings2,
  Shield,
  Tags,
  Trash2,
  X,
} from "lucide-react";
import { memo, useCallback, useEffect, useMemo, useRef, useState } from "react";
import { formatBytes, PathField, SelectionPanel, type SelectionSummary } from "./components/SelectionControls";
import { FeatureWorkbench } from "./components/FeatureWorkbench";
import { SettingsPanel, type AppSettings } from "./components/SettingsPanel";
import { UpdateNotice } from "./components/UpdateNotice";

type Section =
  | "Convertir"
  | "Comparar"
  | "Biblioteca"
  | "Marcas de agua"
  | "Metadatos"
  | "Carátulas"
  | "Duplicados"
  | "Ajustes";

interface Track {
  path: string;
  status: string;
  artist: string;
  title: string;
  album: string;
  has_cover: boolean;
  bitrate_kbps: number | null;
  warning: string | null;
}

interface ScanSummary {
  total: number;
  added: number;
  updated: number;
  unchanged: number;
  warnings: number;
}

interface LibraryStats {
  total: number;
  total_bytes: number;
  pending: number;
  converted: number;
}

interface PathValidation {
  exists: boolean;
  is_file: boolean;
  is_directory: boolean;
}

interface Notice {
  kind: "success" | "error" | "info";
  text: string;
  undo?: boolean;
}

type TrackSortField = "title" | "artist" | "album";

interface TaskEvent {
  jobId: string;
  task: string;
  done: number;
  total: number;
  percent: number;
  current: string;
  step?: string | null;
  elapsedMs: number;
  speedPerSecond: number;
  etaSeconds: number | null;
  stage: "running" | "finished" | "cancelled" | "error";
  summary: string | null;
  undoAvailable: boolean;
  notice?: "success" | "info" | null;
}

interface ConversionIssue {
  source: string;
  name: string;
  failed: boolean;
}

interface ConversionIssueGroup {
  reason: string;
  failed: boolean;
  items: ConversionIssue[];
}

interface ConversionReport {
  converted: number;
  skipped: number;
  failed: number;
  groups: ConversionIssueGroup[];
  sourceBytes: number;
  outputBytes: number;
  resultFolder: string;
}

interface QueueResult {
  items: { source: string; destination: string; status: string; warning?: string | null; error?: string | null }[];
  completed: number;
  converted?: number;
  skipped?: number;
  failed?: number;
  total: number;
  cancelled: boolean;
  sourceBytes: number;
  outputBytes: number;
}

const sections: { name: Section; icon: typeof AudioLines }[] = [
  { name: "Convertir", icon: AudioLines },
  { name: "Comparar", icon: ChartNoAxesCombined },
  { name: "Biblioteca", icon: Library },
  { name: "Marcas de agua", icon: Shield },
  { name: "Metadatos", icon: Tags },
  { name: "Carátulas", icon: Image },
  { name: "Duplicados", icon: Disc3 },
  { name: "Ajustes", icon: Settings2 },
];

const descriptions: Record<Section, string> = {
  Convertir: "Convierte tu música sin sobrescribir los originales.",
  Comparar: "Compara tamaños y calidad entre originales y conversiones.",
  Biblioteca: "Explora y analiza tu colección local.",
  "Marcas de agua": "Detecta textos promocionales y marcas en los metadatos.",
  Metadatos: "Revisa y organiza etiquetas y nombres de archivo.",
  Carátulas: "Gestiona imágenes embebidas y busca carátulas.",
  Duplicados: "Encuentra copias y decide qué conservar.",
  Ajustes: "Configura calidad, rutas y comportamiento de OpusMate.",
};

interface AppPaths {
  portable: boolean;
  dataDir: string;
  database: string;
  config: string;
  cacheDir: string;
  backupsDir: string;
  windowState: string;
}

const audioExtensions = [
  "aac", "aif", "aiff", "ape", "flac", "m4a", "mp3", "ogg", "opus", "wav", "wma",
];
const folderStorageKey = "opusmate.recentFolders";
const sourceFolderStorageKey = "opusmate.lastSourceFolder";
const outputStorageKey = "opusmate.outputFolder";
const sameFolderStorageKey = "opusmate.sameFolder";
const onboardingStorageKey = "opusmate.seenOnboarding";
const libraryPageSize = 400;
const libraryRowHeight = 58;
const libraryViewportRows = 14;
const defaultSelection: SelectionSummary = {
  paths: [],
  selected_directories: [],
  valid_files: 0,
  total_bytes: 0,
  ignored_files: 0,
};

function storedFolders(): string[] {
  try {
    const stored: unknown = JSON.parse(localStorage.getItem(folderStorageKey) ?? "[]");
    return Array.isArray(stored) ? stored.filter((path): path is string => typeof path === "string") : [];
  } catch {
    return [];
  }
}

function parentPath(path: string): string {
  const index = Math.max(path.lastIndexOf("\\"), path.lastIndexOf("/"));
  return index > 0 ? path.slice(0, index) : path.slice(0, Math.max(index + 1, 0));
}

function fileName(path: string): string {
  const index = Math.max(path.lastIndexOf("\\"), path.lastIndexOf("/"));
  return path.slice(index + 1);
}

function parentDir(path: string): string {
  const index = Math.max(path.lastIndexOf("\\"), path.lastIndexOf("/"));
  return index > 0 ? path.slice(0, index) : "";
}

function getErrorMessage(error: unknown): string {
  const detail = String(error);
  const lower = detail.toLocaleLowerCase();
  if (lower.includes("ffmpeg") && (lower.includes("not found") || lower.includes("no se encontró"))) {
    return "No se encontró FFmpeg. Instálalo o indica su ubicación en Ajustes.";
  }
  if (lower.includes("permission denied") || lower.includes("access is denied")) {
    return "No se pudo acceder al archivo. Comprueba los permisos y que no esté bloqueado.";
  }
  if (lower.includes("no space left") || lower.includes("disk full")) {
    return "No queda espacio suficiente en el disco. Libera espacio y vuelve a intentarlo.";
  }
  return detail;
}

function isCancelledError(error: unknown): boolean {
  return String(error).toLocaleLowerCase().includes("cancelada");
}

function App() {
  const [section, setSection] = useState<Section>("Biblioteca");
  const [folder, setFolder] = useState("");
  const [search, setSearch] = useState("");
  const [tracks, setTracks] = useState<Track[]>([]);
  const [selectedTrackPaths, setSelectedTrackPaths] = useState<string[]>([]);
  const [libraryFilter, setLibraryFilter] = useState("all");
  const [sortField, setSortField] = useState<TrackSortField>("title");
  const [sortAscending, setSortAscending] = useState(true);
  const [libraryOffset, setLibraryOffset] = useState(0);
  const [hasMoreTracks, setHasMoreTracks] = useState(false);
  const [loadingTracks, setLoadingTracks] = useState(false);
  const [tableScrollTop, setTableScrollTop] = useState(0);
  const [stats, setStats] = useState<LibraryStats | null>(null);
  const [notice, setNotice] = useState<Notice | null>(null);
  const [commandOpen, setCommandOpen] = useState(false);
  const [commandQuery, setCommandQuery] = useState("");
  const [commandIndex, setCommandIndex] = useState(0);
  const [undoAvailable, setUndoAvailable] = useState(false);
  const [showGuide, setShowGuide] = useState(localStorage.getItem(onboardingStorageKey) !== "true");
  const [busy, setBusy] = useState(false);
  const [convertSource, setConvertSource] = useState("");
  const [outputFolder, setOutputFolder] = useState(localStorage.getItem(outputStorageKey) ?? "");
  const [sameFolder, setSameFolder] = useState(localStorage.getItem(sameFolderStorageKey) !== "false");
  const [convertFormat, setConvertFormat] = useState("opus");
  const [bitrate, setBitrate] = useState("128");
  const [customBitrate, setCustomBitrate] = useState(160);
  const [convertNormalize, setConvertNormalize] = useState(true);
  const [convertCleanTags, setConvertCleanTags] = useState(true);
  const [convertCovers, setConvertCovers] = useState(true);
  const [convertLufs, setConvertLufs] = useState(-18);
  const [convertTemplate, setConvertTemplate] = useState("{artist} - {title}");
  const [activeJob, setActiveJob] = useState("");
  const [appSettings, setAppSettings] = useState<AppSettings | null>(null);
  const [portable, setPortable] = useState(false);
  const [pendingUpdate, setPendingUpdate] = useState<Update | null>(null);
  const [updateVisible, setUpdateVisible] = useState(false);
  const [updateDownloading, setUpdateDownloading] = useState(false);
  const [updateProgress, setUpdateProgress] = useState(0);
  const [database, setDatabase] = useState("");
  const [resultPath, setResultPath] = useState("");
  const [conversionReport, setConversionReport] = useState<ConversionReport | null>(null);
  const [selection, setSelection] = useState<SelectionSummary>(defaultSelection);
  const [recentFolders, setRecentFolders] = useState<string[]>(storedFolders);
  const [selectionBusy, setSelectionBusy] = useState(false);
  const [dragging, setDragging] = useState(false);
  const [pathValidation, setPathValidation] = useState<Record<string, string>>({});
  const selectionInputs = useRef<string[]>([]);
  const noticeTimer = useRef<number | undefined>(undefined);
  const tracksRequestBusy = useRef(false);
  const tracksRequestId = useRef(0);
  const commandInput = useRef<HTMLInputElement>(null);
  const libraryScroll = useRef<HTMLDivElement>(null);

  const applySettings = useCallback((settings: AppSettings) => {
    setAppSettings(settings);
    setConvertFormat(settings.format);
    setBitrate(String(settings.bitrate_kbps));
    if (settings.output_directory) {
      setOutputFolder(settings.output_directory);
      localStorage.setItem(outputStorageKey, settings.output_directory);
    }
    document.documentElement.dataset.theme = settings.theme;
    setConvertNormalize(settings.normalize);
    setConvertCleanTags(settings.clean_tags);
    setConvertCovers(settings.copy_covers);
    setConvertLufs(settings.target_lufs);
    setConvertTemplate(settings.filename_template || "{artist} - {title}");
  }, []);

  const selectedTrackSet = useMemo(() => new Set(selectedTrackPaths), [selectedTrackPaths]);

  // Callbacks estables: si se recrean en cada render, `memo(TrackRow)` deja de
  // servir y toda la tabla visible se vuelve a pintar con cada evento global.
  const toggleTrackSelection = useCallback((path: string, checked: boolean) => {
    setSelectedTrackPaths((current) =>
      checked ? [...current, path] : current.filter((item) => item !== path),
    );
  }, []);

  const filteredTracks = useMemo(() => {
    const query = search.trim().toLocaleLowerCase();
    const filtered = query
      ? tracks.filter((track) =>
          [track.artist, track.title, track.album, track.path]
            .join(" ")
            .toLocaleLowerCase()
            .includes(query),
        )
      : tracks;
    const matching = filtered.filter((track) => {
      if (libraryFilter === "cover") return track.has_cover;
      if (libraryFilter === "no-cover") return !track.has_cover;
      if (libraryFilter === "warning") return Boolean(track.warning);
      if (libraryFilter === "converted") return track.status === "converted";
      return true;
    });
    return [...matching].sort((left, right) => {
      const compared = left[sortField].localeCompare(right[sortField], "es", { sensitivity: "base" });
      return sortAscending ? compared : -compared;
    });
  }, [libraryFilter, search, sortAscending, sortField, tracks]);

  const visibleTrackWindow = useMemo(() => {
    const start = Math.min(filteredTracks.length, Math.floor(tableScrollTop / libraryRowHeight));
    const end = Math.min(filteredTracks.length, start + libraryViewportRows);
    return {
      start,
      tracks: filteredTracks.slice(start, end),
      top: start * libraryRowHeight,
      bottom: Math.max(0, (filteredTracks.length - end) * libraryRowHeight),
    };
  }, [filteredTracks, tableScrollTop]);

  function resetLibraryScroll() {
    if (libraryScroll.current) libraryScroll.current.scrollTop = 0;
    setTableScrollTop(0);
  }

  const announce = useCallback((kind: Notice["kind"], text: string, undo = false) => {
    setNotice({ kind, text, undo });
    if (noticeTimer.current !== undefined) window.clearTimeout(noticeTimer.current);
    noticeTimer.current = window.setTimeout(() => setNotice(null), 7200);
  }, []);

  const showTrackInExplorer = useCallback((path: string) => {
    void invoke("show_in_explorer", { path }).catch((error: unknown) =>
      announce("error", getErrorMessage(error)),
    );
  }, [announce]);

  // La comprobación de actualizaciones nunca bloquea el arranque: se lanza
  // después de cargar los ajustes y cualquier fallo de red se ignora.
  const checkForUpdates = useCallback(async (manual = false) => {
    if (!isTauri()) {
      if (manual) announce("info", "Las actualizaciones se comprueban en la aplicación de escritorio.");
      return;
    }
    try {
      const update = await check();
      if (update) {
        setPendingUpdate(update);
        setUpdateVisible(true);
        if (manual) announce("info", `Hay una versión nueva (${update.version}).`);
      } else if (manual) {
        announce("info", "Ya tienes la última versión de OpusMate.");
      }
    } catch {
      // Sin internet, endpoint caído o clave aún sin configurar: silencio.
      if (manual) {
        announce("info", "No se pudo comprobar la actualización. Revisa tu conexión e inténtalo más tarde.");
      }
    }
  }, [announce]);

  const installUpdate = useCallback(async () => {
    if (!pendingUpdate) return;
    if (portable) {
      try {
        await invoke("open_release_page", {
          url: `https://github.com/MarioMunPeq/opusmate/releases/tag/v${pendingUpdate.version}`,
        });
        setUpdateVisible(false);
      } catch (error) {
        announce("error", getErrorMessage(error));
      }
      return;
    }

    setUpdateDownloading(true);
    setUpdateProgress(0);
    try {
      let total = 0;
      let downloaded = 0;
      await pendingUpdate.downloadAndInstall((event) => {
        if (event.event === "Started") {
          total = event.data.contentLength ?? 0;
        } else if (event.event === "Progress") {
          downloaded += event.data.chunkLength;
          setUpdateProgress(total > 0 ? Math.min(100, (downloaded / total) * 100) : 0);
        } else if (event.event === "Finished") {
          setUpdateProgress(100);
        }
      });
      await relaunch();
    } catch {
      setUpdateDownloading(false);
      setUpdateProgress(0);
      announce("info", "No se pudo completar la actualización. Puedes descargarla desde la página de Releases.");
    }
  }, [announce, pendingUpdate, portable]);

  // Comprobación silenciosa tras el arranque, con retraso para no competir con
  // la primera carga de la interfaz ni con la restauración de la ventana.
  useEffect(() => {
    if (!isTauri() || !appSettings?.check_updates || pendingUpdate) return;
    const timer = window.setTimeout(() => void checkForUpdates(false), 2000);
    return () => window.clearTimeout(timer);
  }, [appSettings?.check_updates, checkForUpdates, pendingUpdate]);

  // Escucha global de finalización. El progreso frecuente lo consume la barra
  // flotante aislada para no re-renderizar toda la aplicación.
  useEffect(() => {
    if (!isTauri()) return;
    let active = true;
    let stop: (() => void) | undefined;
    void listen<TaskEvent>("task-progress", (event) => {
      if (!active) return;
      const payload = event.payload;
      if (payload.stage === "running") return;
      setBusy(false);
      if (payload.stage === "finished") {
        if (payload.undoAvailable) setUndoAvailable(true);
        const seconds = (payload.elapsedMs / 1000).toFixed(1).replace(".", ",");
        announce(payload.notice === "info" ? "info" : "success", `${payload.summary ?? `${payload.done} de ${payload.total} completados`} · ${seconds} s`, Boolean(payload.undoAvailable));
      } else if (payload.stage === "cancelled") {
        announce("info", payload.summary ?? "Operación cancelada.");
      } else if (payload.summary) {
        announce("error", payload.summary);
      }
    })
      .then((unlisten) => {
        if (active) stop = unlisten;
        else unlisten();
      })
      .catch((error: unknown) => announce("error", `No se pudo recibir el progreso: ${String(error)}`));
    return () => {
      active = false;
      stop?.();
    };
  }, [announce]);

  useEffect(() => {
    if (!isTauri()) return;
    void invoke("frontend_ready", { msSinceNavigation: performance.now() }).catch(() => {});
  }, []);

  const loadTrackPage = useCallback(async (query: string, offset: number, append: boolean) => {
    if (!isTauri() || !database || (append && tracksRequestBusy.current)) return;
    const requestId = ++tracksRequestId.current;
    tracksRequestBusy.current = true;
    setLoadingTracks(true);
    try {
      const page = await invoke<Track[]>("list_library_tracks", {
        database,
        search: query.trim() || null,
        limit: libraryPageSize,
        offset,
        filter: libraryFilter,
        sortField,
        ascending: sortAscending,
      });
      if (requestId !== tracksRequestId.current) return;
      setTracks((current) => append ? [...current, ...page] : page);
      setLibraryOffset(offset + page.length);
      setHasMoreTracks(page.length === libraryPageSize);
      if (!append) resetLibraryScroll();
    } catch (error) {
      if (requestId === tracksRequestId.current) {
        announce("error", `No se pudieron cargar las pistas: ${getErrorMessage(error)}`);
      }
    } finally {
      if (requestId === tracksRequestId.current) {
        tracksRequestBusy.current = false;
        setLoadingTracks(false);
      }
    }
  }, [announce, database, libraryFilter, sortAscending, sortField]);

  const loadMoreTracks = useCallback(() => {
    if (hasMoreTracks && !tracksRequestBusy.current) {
      void loadTrackPage(search, libraryOffset, true);
    }
  }, [hasMoreTracks, libraryOffset, loadTrackPage, search]);

  useEffect(() => {
    if (!isTauri()) return;
    void invoke<AppSettings>("load_app_settings")
      .then(applySettings)
      .catch((error: unknown) => announce("error", `No se pudieron cargar los ajustes: ${getErrorMessage(error)}`));
  }, [announce, applySettings]);

  // Rutas de datos: `./data` en modo portátil o AppData en instalación normal.
  useEffect(() => {
    if (!isTauri()) return;
    let active = true;
    void invoke<AppPaths>("app_paths")
      .then((paths) => {
        if (active) {
          setDatabase(paths.database);
          setPortable(paths.portable);
        }
        // Las estadísticas se cargan en segundo plano; la tabla no espera.
        void invoke<LibraryStats>("get_library_stats", { database: paths.database })
          .then((nextStats) => {
            if (active) setStats(nextStats);
          })
          .catch(() => {
            if (active) setStats(null);
          });
      })
      .catch((error: unknown) => announce("error", `No se pudo preparar la carpeta de datos: ${getErrorMessage(error)}`));
    return () => {
      active = false;
    };
  }, [announce]);

  useEffect(() => {
    function onKeyDown(event: KeyboardEvent) {
      if ((event.ctrlKey || event.metaKey) && event.key.toLocaleLowerCase() === "k") {
        event.preventDefault();
        setCommandOpen(true);
        setCommandQuery("");
        setCommandIndex(0);
      } else if (event.key === "Escape") {
        setCommandOpen(false);
      } else if ((event.ctrlKey || event.metaKey) && /^[1-8]$/.test(event.key)) {
        event.preventDefault();
        setSection(sections[Number(event.key) - 1].name);
      }
    }
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, []);

  useEffect(() => {
    if (!commandOpen) return;
    const timer = window.setTimeout(() => commandInput.current?.focus(), 0);
    return () => window.clearTimeout(timer);
  }, [commandOpen]);

  useEffect(() => {
    if (!database) return;
    const timer = window.setTimeout(() => void loadTrackPage(search, 0, false), 220);
    return () => window.clearTimeout(timer);
  }, [database, loadTrackPage, search]);

  const rememberFolder = useCallback((path: string) => {
    setRecentFolders((current) => {
      const recent = [path, ...current.filter((item) => item.toLocaleLowerCase() !== path.toLocaleLowerCase())].slice(0, 8);
      localStorage.setItem(folderStorageKey, JSON.stringify(recent));
      return recent;
    });
  }, []);

  const addSources = useCallback(async (paths: string[]) => {
    const additions = paths.map((path) => path.trim()).filter(Boolean);
    if (additions.length === 0) return;
    const combined = [...selectionInputs.current];
    for (const path of additions) {
      if (!combined.some((existing) => existing.toLocaleLowerCase() === path.toLocaleLowerCase())) {
        combined.push(path);
      }
    }

    setSelectionBusy(true);
    try {
      const summary = await invoke<SelectionSummary>("inspect_selection", { paths: combined });
      selectionInputs.current = combined;
      setSelection(summary);
      if (summary.selected_directories.length > 0) {
        const selectedFolder = summary.selected_directories[0];
        setFolder(selectedFolder);
        localStorage.setItem(sourceFolderStorageKey, selectedFolder);
        summary.selected_directories.forEach(rememberFolder);
      } else if (summary.paths.length > 0) {
        const selectedFolder = parentPath(summary.paths[0]);
        localStorage.setItem(sourceFolderStorageKey, selectedFolder);
        rememberFolder(selectedFolder);
      }
      if (summary.paths.length > 0 && !convertSource) {
        setConvertSource(summary.paths[0]);
      }
      if (summary.valid_files === 0) {
        announce("info", `${summary.ignored_files} elemento(s) omitido(s): no se encontraron archivos de audio compatibles.`);
      } else {
        announce("success", `Selección lista: ${summary.valid_files.toLocaleString("es-ES")} archivos de audio, ${formatBytes(summary.total_bytes)}.`);
      }
    } catch (error) {
      announce("error", getErrorMessage(error));
    } finally {
      setSelectionBusy(false);
    }
  }, [announce, convertSource, rememberFolder]);

  const chooseFiles = useCallback(async (multiple = true) => {
    if (!isTauri()) {
      announce("info", "Los selectores de archivos están disponibles al abrir OpusMate como aplicación de escritorio.");
      return [];
    }
    try {
      const result = await open({
        multiple,
        directory: false,
        filters: [{ name: "Audio", extensions: audioExtensions }],
      });
      if (!result) return [];
      const paths = Array.isArray(result) ? result : [result];
      await addSources(paths);
      if (paths.length > 0) setConvertSource(paths[0]);
      return paths;
    } catch (error) {
      announce("error", `No se pudieron elegir archivos: ${getErrorMessage(error)}`);
      return [];
    }
  }, [addSources, announce]);

  const chooseFolder = useCallback(async (target: "source" | "output" = "source") => {
    if (!isTauri()) {
      announce("info", "Los selectores de carpetas están disponibles en la aplicación de escritorio.");
      return "";
    }
    try {
      const result = await open({ multiple: false, directory: true });
      if (!result || Array.isArray(result)) return "";
      if (target === "output") {
        setOutputFolder(result);
        localStorage.setItem(outputStorageKey, result);
      } else {
        await addSources([result]);
        setFolder(result);
      }
      return result;
    } catch (error) {
      announce("error", `No se pudo elegir la carpeta: ${getErrorMessage(error)}`);
      return "";
    }
  }, [addSources, announce]);

  useEffect(() => {
    if (!isTauri()) return;
    let active = true;
    let unlisten: (() => void) | undefined;
    void getCurrentWebview()
      .onDragDropEvent((event) => {
        if (event.payload.type === "enter") setDragging(true);
        if (event.payload.type === "leave" || event.payload.type === "drop") setDragging(false);
        if (event.payload.type === "drop") void addSources(event.payload.paths);
      })
      .then((stopListening) => {
        if (active) unlisten = stopListening;
        else stopListening();
      })
      .catch((error: unknown) => announce("error", `No se pudo activar el arrastre de archivos: ${String(error)}`));
    return () => {
      active = false;
      unlisten?.();
      if (noticeTimer.current !== undefined) window.clearTimeout(noticeTimer.current);
    };
  }, [addSources, announce]);

  async function validateField(key: string, value: string) {
    if (!value.trim()) {
      setPathValidation((current) => ({ ...current, [key]: "" }));
      return;
    }
    if (!isTauri()) {
      setPathValidation((current) => ({ ...current, [key]: "Validación disponible en la aplicación de escritorio" }));
      return;
    }
    try {
      const validation = await invoke<PathValidation>("validate_manual_path", { path: value.trim() });
      const message = validation.exists
        ? validation.is_directory
          ? "Carpeta disponible"
          : validation.is_file
            ? "Archivo disponible"
            : "Ruta disponible"
        : "No existe esa ruta";
      setPathValidation((current) => ({ ...current, [key]: message }));
      if (validation.exists && key === "library" && validation.is_directory) {
        setFolder(value.trim());
        localStorage.setItem(sourceFolderStorageKey, value.trim());
        rememberFolder(value.trim());
        void addSources([value.trim()]);
      }
      if (validation.exists && key === "convertSource" && validation.is_file) {
        void addSources([value.trim()]);
      }
    } catch (error) {
      setPathValidation((current) => ({ ...current, [key]: getErrorMessage(error) }));
    }
  }

  function clearSelection() {
    selectionInputs.current = [];
    setSelection(defaultSelection);
    setConvertSource("");
    localStorage.removeItem(sourceFolderStorageKey);
    setResultPath("");
    announce("info", "Selección compartida vaciada.");
  }

  async function selectRecent(path: string) {
    setFolder(path);
    await addSources([path]);
  }

  async function scan() {
    if (!database) {
      announce("info", "La carpeta de datos todavía se está preparando. Inténtalo de nuevo en un momento.");
      return;
    }
    if (!folder.trim()) {
      announce("error", "Indica la carpeta que quieres escanear.");
      return;
    }
    setBusy(true);
    try {
      await invoke<ScanSummary>("scan_music_library", {
        jobId: crypto.randomUUID(),
        folder: folder.trim(),
        database,
      });
      const nextStats = await invoke<LibraryStats>("get_library_stats", { database });
      setStats(nextStats);
      setSearch("");
      resetLibraryScroll();
    } catch (error) {
      if (isCancelledError(error)) {
        announce("info", "Análisis de biblioteca cancelado.");
      } else {
        announce("error", `No se pudo completar el escaneo: ${getErrorMessage(error)}`);
      }
    } finally {
      setBusy(false);
    }
  }

  async function convert() {
    const sources = selection.paths.length > 0
      ? selection.paths
      : convertSource.trim() ? [convertSource.trim()] : [];
    if (sources.length === 0) {
      announce("error", "Elige un archivo de audio de origen.");
      return;
    }
    if (!sameFolder && !outputFolder.trim()) {
      announce("error", "Elige una carpeta de salida o activa la opción de carpeta /opus.");
      return;
    }
    if (bitrate === "custom" && (!Number.isInteger(customBitrate) || customBitrate < 64 || customBitrate > 256)) {
      announce("error", "El bitrate personalizado debe estar entre 64 y 256 kbps.");
      return;
    }
    if (convertNormalize && convertFormat === "opus" && (convertLufs < -30 || convertLufs > -5)) {
      announce("error", "El objetivo de volumen debe estar entre -30 y -5 LUFS.");
      return;
    }
    if (!convertTemplate.trim()) {
      announce("error", "Indica una plantilla de nombre para los archivos convertidos.");
      return;
    }
    const jobId = crypto.randomUUID();
    setActiveJob(jobId);
    setResultPath("");
    setConversionReport(null);
    announce("info", `Conversión iniciada para ${sources.length.toLocaleString("es-ES")} archivo(s)…`);
    try {
      const result = await invoke<QueueResult>("convert_queue", {
        jobId,
        options: {
          sources,
          outputDirectory: outputFolder,
          sameFolder,
          format: convertFormat,
          quality: bitrate === "custom" ? String(customBitrate) : bitrate,
          targetLufs: convertLufs,
          ffmpeg: appSettings?.ffmpeg_path ?? null,
          normalize: convertNormalize,
          cleanTags: convertCleanTags,
          copyCovers: convertCovers,
          filenameTemplate: convertTemplate.trim(),
        },
      });
      const firstOutput = result.items.find((item) => item.status === "converted")?.destination;
      if (firstOutput) setResultPath(firstOutput);
      if (result.items.some((item) => item.status === "converted")) setUndoAvailable(true);
      const issues = result.items.flatMap((item) => {
        if (item.status === "converted" && !item.warning) return [];
        return [{
          source: item.source,
          name: fileName(item.source),
          failed: item.status === "error",
          reason: item.error
            ?? item.warning
            ?? (item.status === "skipped" ? "Omitido sin detalle." : "Sin detalle."),
        }];
      });
      const grouped = new Map<string, ConversionIssueGroup>();
      for (const issue of issues) {
        const key = `${issue.failed ? "error" : "skip"}:${issue.reason}`;
        const group = grouped.get(key) ?? { reason: issue.reason, failed: issue.failed, items: [] };
        group.items.push({ source: issue.source, name: issue.name, failed: issue.failed });
        grouped.set(key, group);
      }
      const converted = result.converted ?? result.items.filter((item) => item.status === "converted").length;
      const skipped = result.skipped ?? result.items.filter((item) => item.status === "skipped").length;
      const failed = result.failed ?? result.items.filter((item) => item.status === "error").length;
      setConversionReport({
        converted,
        skipped,
        failed,
        groups: [...grouped.values()].sort((left, right) => right.items.length - left.items.length),
        sourceBytes: result.sourceBytes ?? 0,
        outputBytes: result.outputBytes ?? 0,
        resultFolder: firstOutput ? parentDir(firstOutput) : "",
      });
    } catch (error) {
      if (isCancelledError(error)) {
        announce("info", "Conversión cancelada.");
      } else {
        announce("error", `No se pudo completar la conversión: ${getErrorMessage(error)}`);
      }
    } finally {
      setActiveJob("");
    }
  }

  async function cancelConversion(jobId = activeJob) {
    if (!jobId) return;
    try {
      await invoke("cancel_operation", { jobId });
      announce("info", "Cancelación solicitada…");
    } catch (error) {
      announce("error", `No se pudo cancelar: ${getErrorMessage(error)}`);
    }
  }

  async function undoLastOperation() {
    try {
      await invoke("undo_last_operation");
      setUndoAvailable(false);
      announce("success", "Se deshizo la última operación.");
    } catch (error) {
      announce("error", `No se pudo deshacer: ${getErrorMessage(error)}`);
    }
  }

  const commandEntries = [
    ...sections.map(({ name }) => ({ label: `Abrir ${name}`, action: () => setSection(name) })),
    { label: "Elegir archivos de audio", action: () => void chooseFiles(true) },
    { label: "Analizar biblioteca", action: () => void scan() },
    { label: "Iniciar conversión", action: () => void convert() },
    { label: "Vaciar selección compartida", action: clearSelection },
  ].filter((entry) => entry.label.toLocaleLowerCase().includes(commandQuery.trim().toLocaleLowerCase()));

  const convertSources = selection.paths.length > 0
    ? selection.paths
    : convertSource.trim() ? [convertSource.trim()] : [];
  const opusSourceCount = convertFormat === "opus"
    ? convertSources.filter((path) => path.toLocaleLowerCase().endsWith(".opus")).length
    : 0;
  const outputExtension = convertFormat === "aac" ? "m4a" : convertFormat;
  const outputExampleName = `${convertTemplate.trim() || "{artist} - {title}"}.${outputExtension}`;
  const outputPreview = convertSources.length > 0
    ? sameFolder
      ? `${parentDir(convertSources[0])}\\opus\\${outputExampleName}`
      : `${outputFolder.trim() || "…"}\\${outputExampleName}`
    : sameFolder
      ? `Cada archivo se guardará en <origen>\\opus\\${outputExampleName}`
      : outputFolder.trim()
        ? `${outputFolder.trim()}\\${outputExampleName}`
        : "Elige la carpeta de salida para ver la ruta final.";
  const sourceFieldValue = selection.paths.length === 0
    ? convertSource
    : selection.paths.length === 1
      ? "1 archivo seleccionado"
      : `${selection.paths.length.toLocaleString("es-ES")} archivos seleccionados`;
  const sourceFieldTitle = selection.paths.length > 0
    ? `${selection.paths[0]}${selection.paths.length > 1 ? `\n… y ${(selection.paths.length - 1).toLocaleString("es-ES")} más` : ""}`
    : undefined;

  return (
    <main className="app-shell">
      <aside className="sidebar">
        <div className="brand">
          <div className="brand-mark"><AudioLines size={21} /></div>
          <div><strong>opusmate</strong><small>Audio, en orden.</small></div>
        </div>
        <div className="side-label">ESPACIO DE TRABAJO</div>
        <nav aria-label="Secciones principales">
          {sections.map(({ name, icon: Icon }) => (
            <button
              className={`nav-item ${section === name ? "active" : ""}`}
              key={name}
              onClick={() => setSection(name)}
              aria-current={section === name ? "page" : undefined}
            >
              <Icon size={18} strokeWidth={1.8} />
              <span>{name}</span>
              {name === "Biblioteca" && stats?.total ? (
                <span className="nav-count">{stats.total.toLocaleString("es-ES")}</span>
              ) : null}
            </button>
          ))}
        </nav>
        <div className="sidebar-bottom">
          <div className="storage-label"><span>Tu colección</span><span>{stats && stats.total > 0 ? `${stats.total.toLocaleString("es-ES")} pistas` : "— pistas"}</span></div>
          <div className="storage-track"><i style={{ width: stats && stats.total > 0 ? "100%" : "4%" }} /></div>
          <div className="sidebar-foot"><ListMusic size={15} />{stats && stats.total > 0 ? formatBytes(stats.total_bytes) : "Biblioteca local"}</div>
        </div>
      </aside>

      <section className="workspace">
        <header className="topbar">
          <div className="breadcrumbs">OpusMate <span>/</span> {section}</div>
          <div className="topbar-actions">
            {undoAvailable && <button className="command-shortcut" onClick={() => void undoLastOperation()} title="Deshacer la última operación"><RotateCcw size={13} /> Deshacer</button>}
            <button className="command-shortcut" onClick={() => { setCommandQuery(""); setCommandIndex(0); setCommandOpen(true); }}>Ctrl K</button>
            <span className="selection-badge"><FileAudio2 size={15} /> {selection.valid_files.toLocaleString("es-ES")} archivos</span>
          </div>
        </header>

        <div className="page">
          <motion.div
            key={section}
            initial={{ opacity: 0, y: 8 }}
            animate={{ opacity: 1, y: 0 }}
            transition={{ duration: 0.22 }}
          >
            <div className="page-heading">
              <div>
                <div className="eyebrow">TU MÚSICA, SIN RUIDO</div>
                <h1>{section}</h1>
                <p className="subtitle">{descriptions[section]}</p>
              </div>
              {section === "Convertir" && (
                <button className="button-primary" onClick={convert} disabled={Boolean(activeJob)} aria-busy={Boolean(activeJob)}>
                  {activeJob ? <span className="button-spinner" aria-hidden="true" /> : <AudioLines size={17} />}
                  {activeJob ? "Convirtiendo…" : "Iniciar conversión"}
                </button>
              )}
            </div>

            {section !== "Biblioteca" && (
              <SelectionPanel
                summary={selection}
                recentFolders={recentFolders}
                busy={selectionBusy}
                onChooseFiles={() => void chooseFiles(true)}
                onChooseFolder={() => void chooseFolder("source")}
                onSelectRecent={(path) => void selectRecent(path)}
                onClear={clearSelection}
              />
            )}

            {section === "Biblioteca" ? (
              <>
                <div className="library-import">
                  <div className="scan-icon"><Library size={19} /></div>
                  <div className="scan-copy">
                    <strong>Añade música y analiza tu biblioteca</strong>
                    <span>Elige la carpeta con el explorador o suelta archivos y carpetas aquí. Solo se analizan archivos nuevos o modificados.</span>
                  </div>
                  <PathField
                    label="Carpeta de biblioteca"
                    value={folder}
                    placeholder="Ruta de la carpeta de música…"
                    validation={pathValidation.library}
                    onChange={setFolder}
                    onBlur={() => void validateField("library", folder)}
                    onChooseFiles={() => void chooseFiles(true)}
                    onChooseFolder={() => void chooseFolder("source")}
                  />
                  <button className="button-primary" onClick={() => void scan()} disabled={busy} aria-busy={busy}>
                    {busy ? <span className="button-spinner" aria-hidden="true" /> : <FolderOpen size={17} />}
                    {busy ? "Analizando…" : "Analizar biblioteca"}
                  </button>
                </div>

                <div className="stats-grid">
                  <StatCard label="Pistas en biblioteca" value={stats && stats.total > 0 ? stats.total.toLocaleString("es-ES") : "—"} meta="Índice local" />
                  <StatCard label="Ya convertidas" value={stats && stats.total > 0 ? stats.converted.toLocaleString("es-ES") : "—"} meta="Listas en salida" />
                  <StatCard label="Por revisar" value={stats && stats.total > 0 ? stats.pending.toLocaleString("es-ES") : "—"} meta="Pendientes de conversión" />
                  <StatCard
                    label="Espacio ocupado"
                    value={stats && stats.total > 0 ? formatBytes(stats.total_bytes) : "—"}
                    meta="Tamaño de originales"
                  />
                </div>

                <div className="table-card">
                  <div className="table-heading">
                    <div><h2>Tu colección</h2><span>{filteredTracks.length.toLocaleString("es-ES")} cargadas{stats ? ` · ${stats.total.toLocaleString("es-ES")} en total` : ""}{loadingTracks ? " · cargando…" : ""}{selectedTrackPaths.length ? ` · ${selectedTrackPaths.length} seleccionadas` : ""}</span></div>
                    <label className="library-filter">Filtro<select value={libraryFilter} onChange={(event) => { setLibraryFilter(event.target.value); resetLibraryScroll(); }}><option value="all">Todas</option><option value="cover">Con carátula</option><option value="no-cover">Sin carátula</option><option value="warning">Con avisos</option><option value="converted">Convertidas</option></select></label>
                    <label className="search-box">
                      <Search size={16} />
                      <input value={search} onChange={(event) => { setSearch(event.target.value); resetLibraryScroll(); }} placeholder="Buscar pistas…" />
                    </label>
                  </div>
                  <div
                    className="table-scroll"
                    ref={libraryScroll}
                    onScroll={(event) => {
                      const element = event.currentTarget;
                      setTableScrollTop(element.scrollTop);
                      if (element.scrollTop + element.clientHeight >= element.scrollHeight - 180) loadMoreTracks();
                    }}
                  >
                    <table>
                      <thead><tr>
                        <th><input type="checkbox" aria-label="Seleccionar pistas visibles" checked={filteredTracks.length > 0 && filteredTracks.every((track) => selectedTrackSet.has(track.path))} onChange={(event) => setSelectedTrackPaths((current) => event.target.checked ? [...new Set([...current, ...filteredTracks.map((track) => track.path)])] : current.filter((path) => !filteredTracks.some((track) => track.path === path)))} /></th>
                        <th><button className="table-sort" onClick={() => { setSortField("title"); setSortAscending((current) => sortField === "title" ? !current : true); resetLibraryScroll(); }}>PISTA ↕</button></th>
                        <th><button className="table-sort" onClick={() => { setSortField("artist"); setSortAscending((current) => sortField === "artist" ? !current : true); resetLibraryScroll(); }}>ARTISTA ↕</button></th>
                        <th><button className="table-sort" onClick={() => { setSortField("album"); setSortAscending((current) => sortField === "album" ? !current : true); resetLibraryScroll(); }}>ÁLBUM ↕</button></th>
                        <th>PORTADA</th><th>BITRATE</th><th>AVISOS</th><th>UBICACIÓN</th>
                      </tr></thead>
                      <tbody>
                        {visibleTrackWindow.top > 0 && <tr aria-hidden="true" className="virtual-spacer"><td colSpan={8} style={{ height: visibleTrackWindow.top, padding: 0 }} /></tr>}
                        {visibleTrackWindow.tracks.map((track) => (
                          <TrackRow
                            key={track.path}
                            track={track}
                            selected={selectedTrackSet.has(track.path)}
                            onToggle={toggleTrackSelection}
                            onShow={showTrackInExplorer}
                          />
                        ))}
                        {visibleTrackWindow.bottom > 0 && <tr aria-hidden="true" className="virtual-spacer"><td colSpan={8} style={{ height: visibleTrackWindow.bottom, padding: 0 }} /></tr>}
                      </tbody>
                    </table>
                    {filteredTracks.length === 0 && (
                      <div className="empty-state"><Library size={26} /><strong>{loadingTracks ? "Cargando pistas…" : search ? "No hay resultados" : "Tu biblioteca empieza aquí"}</strong><span>{search ? "Prueba con otro artista, título, álbum o ruta." : "Elige una carpeta o añade audio para crear el índice local."}</span></div>
                    )}
                  </div>
                </div>
                <FeatureWorkbench section="Biblioteca" paths={selectedTrackPaths.length ? selectedTrackPaths : selection.paths} settings={appSettings} onUndoAvailabilityChange={setUndoAvailable} onNotice={announce} />
              </>
            ) : section === "Convertir" ? (
              <div className="convert-panel">
                <div className="convert-intro">
                  <div className="convert-icon"><AudioLines size={22} /></div>
                  <div><strong>Convierte sin sobrescribir el original</strong><span>El archivo de origen puede proceder de cualquier sección.</span></div>
                </div>
                <div className="convert-fields">
                  <PathField
                    label="Archivo de origen"
                    value={sourceFieldValue}
                    title={sourceFieldTitle}
                    readOnly={selection.paths.length > 0}
                    placeholder="Elige o escribe la ruta del audio…"
                    validation={selection.paths.length > 0 ? undefined : pathValidation.convertSource}
                    onChange={setConvertSource}
                    onBlur={() => void validateField("convertSource", convertSource)}
                    onChooseFiles={() => void chooseFiles(true)}
                    onChooseFolder={() => void chooseFolder("source")}
                  />
                  <label className="output-mode">Carpeta de salida
                    <select
                      value={sameFolder ? "adjacent" : "custom"}
                      onChange={(event) => {
                        const nextSameFolder = event.target.value === "adjacent";
                        setSameFolder(nextSameFolder);
                        localStorage.setItem(sameFolderStorageKey, String(nextSameFolder));
                      }}
                    >
                      <option value="adjacent">Junto al origen, en una subcarpeta /opus</option>
                      <option value="custom">Otra carpeta</option>
                    </select>
                  </label>
                  {!sameFolder && (
                    <PathField
                      label="Carpeta de destino"
                      value={outputFolder}
                      placeholder="Elige la carpeta donde guardar los Opus…"
                      validation={pathValidation.output}
                      picker="folder"
                      onChange={(value) => {
                        setOutputFolder(value);
                        localStorage.setItem(outputStorageKey, value);
                      }}
                      onBlur={() => void validateField("output", outputFolder)}
                      onChooseFolder={() => void chooseFolder("output")}
                    />
                  )}
                  <p className="output-preview" title={outputPreview}>Ruta final: <code>{outputPreview}</code></p>
                  <label>Formato<select value={convertFormat} onChange={(event) => setConvertFormat(event.target.value)}><option value="opus">Opus</option><option value="mp3">MP3</option><option value="aac">AAC</option><option value="flac">FLAC</option></select></label>
                  <label>Calidad<select value={bitrate} onChange={(event) => setBitrate(event.target.value)}><option value="auto">Auto (sin superar el original)</option>{[64, 96, 128, 160, 192, 256].map((rate) => <option key={rate} value={rate}>{rate} kbps</option>)}<option value="custom">Personalizado</option></select></label>
                  {bitrate === "custom" && <label>Bitrate personalizado<input type="number" min={64} max={256} value={customBitrate} onChange={(event) => setCustomBitrate(Number(event.target.value))} /></label>}
                  <fieldset className="convert-options">
                    <legend>Opciones</legend>
                    <label className="field-check"><input type="checkbox" checked={convertNormalize} disabled={convertFormat !== "opus"} onChange={(event) => setConvertNormalize(event.target.checked)} />Normalizar volumen (R128){convertFormat !== "opus" ? " · solo Opus" : ""}</label>
                    <label className="option-inline">Objetivo LUFS<input type="number" min={-30} max={-5} step={1} value={convertLufs} disabled={!convertNormalize || convertFormat !== "opus"} onChange={(event) => setConvertLufs(Number(event.target.value))} /></label>
                    <label className="field-check"><input type="checkbox" checked={convertCleanTags} onChange={(event) => setConvertCleanTags(event.target.checked)} />Limpiar marcas de agua en nombre y etiquetas</label>
                    <label className="field-check"><input type="checkbox" checked={convertCovers} onChange={(event) => setConvertCovers(event.target.checked)} />Conservar carátulas</label>
                    <label className="option-template">Plantilla de nombre<input value={convertTemplate} onChange={(event) => setConvertTemplate(event.target.value)} placeholder="{artist} - {title}" /></label>
                  </fieldset>
                </div>
                {opusSourceCount > 0 && (
                  <p className="convert-hint">
                    {opusSourceCount === 1
                      ? "1 archivo ya está en Opus; se omitirá si no reduce el bitrate para no perder calidad."
                      : `${opusSourceCount.toLocaleString("es-ES")} archivos ya están en Opus; se omitirán si no reducen el bitrate para no perder calidad.`}
                  </p>
                )}
                <div className="convert-footer">
                  <span>{selection.paths.length ? `${selection.paths.length.toLocaleString("es-ES")} archivos en cola. ` : "Un archivo en cola. "}La última carpeta de salida se recuerda automáticamente.</span>
                  {activeJob && <button className="button-secondary" onClick={() => void cancelConversion()}><Trash2 size={15} /> Cancelar</button>}
                </div>
                {conversionReport && (
                  <div className={`conversion-report ${conversionReport.failed > 0 ? "has-errors" : conversionReport.converted > 0 ? "" : "is-info"}`} role="status">
                    <div className="conversion-report-head">
                      <strong>{conversionReport.converted.toLocaleString("es-ES")} convertidos</strong>
                      <span>{conversionReport.skipped.toLocaleString("es-ES")} omitidos</span>
                      <span className={conversionReport.failed > 0 ? "conversion-failed" : ""}>{conversionReport.failed.toLocaleString("es-ES")} fallidos</span>
                      {conversionReport.converted > 0 && conversionReport.sourceBytes > 0 && (
                        <span className="conversion-savings" title="Tamaño original frente al resultado convertido">
                          Antes: {formatBytes(conversionReport.sourceBytes)}
                          {" · Después: "}{formatBytes(conversionReport.outputBytes)}
                          {" · Ahorro: "}{formatBytes(Math.max(0, conversionReport.sourceBytes - conversionReport.outputBytes))}
                          {" ("}
                          {((Math.max(0, conversionReport.sourceBytes - conversionReport.outputBytes) / conversionReport.sourceBytes) * 100).toFixed(1)}
                          {" %)"}
                        </span>
                      )}
                    </div>
                    {conversionReport.groups.length > 0 && (
                      <div className="conversion-groups">
                        {conversionReport.groups.map((group) => (
                          group.items.length === 1 ? (
                            <div className="conversion-group single" key={`${group.failed}-${group.reason}`}>
                              <span className={`conversion-issue-name ${group.failed ? "failed" : ""}`} title={group.items[0].source}>{group.items[0].name}</span>
                              <span className="conversion-issue-reason">{group.reason}</span>
                            </div>
                          ) : (
                            <details className="conversion-group" key={`${group.failed}-${group.reason}`}>
                              <summary>
                                <strong className={group.failed ? "conversion-failed" : ""}>{group.items.length.toLocaleString("es-ES")} archivos:</strong>
                                <span className="conversion-issue-reason">{group.reason}</span>
                              </summary>
                              <ul>
                                {group.items.map((issue) => (
                                  <li key={issue.source} title={issue.source}>{issue.name}</li>
                                ))}
                              </ul>
                            </details>
                          )
                        ))}
                      </div>
                    )}
                  </div>
                )}
                {conversionReport?.resultFolder && (
                  <button className="result-link" title={conversionReport.resultFolder} onClick={() => void invoke("show_in_explorer", { path: conversionReport.resultFolder }).catch((error: unknown) => announce("error", getErrorMessage(error)))}>
                    <FolderOpen size={16} /> Abrir carpeta de salida
                  </button>
                )}
                {!conversionReport?.resultFolder && resultPath && (
                  <button className="result-link" onClick={() => void invoke("show_in_explorer", { path: resultPath }).catch((error: unknown) => announce("error", getErrorMessage(error)))}>
                    <FolderOpen size={16} /> Mostrar resultado en el explorador
                  </button>
                )}
              </div>
            ) : section === "Ajustes" ? (
              <SettingsPanel onNotice={announce} onSettingsSaved={applySettings} onCheckUpdates={() => checkForUpdates(true)} />
            ) : (
              <FeatureWorkbench section={section} paths={selection.paths} settings={appSettings} onUndoAvailabilityChange={setUndoAvailable} onNotice={announce} />
            )}
          </motion.div>
        </div>
      </section>

      <TaskBar />

      <AnimatePresence>
        {updateVisible && pendingUpdate && (
          <UpdateNotice
            version={pendingUpdate.version}
            notes={pendingUpdate.body ?? ""}
            portable={portable}
            downloading={updateDownloading}
            progress={updateProgress}
            onInstall={() => void installUpdate()}
            onLater={() => setUpdateVisible(false)}
          />
        )}
      </AnimatePresence>

      {dragging && (
        <AnimatePresence>
          <motion.div className="drag-overlay" initial={{ opacity: 0 }} animate={{ opacity: 1 }} exit={{ opacity: 0 }}>
            <div className="drag-card"><FileAudio2 size={28} /><strong>Suelta aquí</strong><span>Los archivos estarán disponibles en todas las secciones</span></div>
          </motion.div>
        </AnimatePresence>
      )}
      <AnimatePresence>
        {commandOpen && (
          <motion.div className="command-overlay" initial={{ opacity: 0 }} animate={{ opacity: 1 }} exit={{ opacity: 0 }} onMouseDown={(event) => { if (event.target === event.currentTarget) setCommandOpen(false); }}>
            <motion.div className="command-palette" initial={{ opacity: 0, y: -8, scale: .98 }} animate={{ opacity: 1, y: 0, scale: 1 }} exit={{ opacity: 0, y: -6 }}>
              <label><Search size={17} /><input ref={commandInput} value={commandQuery} onChange={(event) => { setCommandQuery(event.target.value); setCommandIndex(0); }} onKeyDown={(event) => {
                if (event.key === "ArrowDown" && commandEntries.length) { event.preventDefault(); setCommandIndex((index) => (index + 1) % commandEntries.length); }
                if (event.key === "ArrowUp" && commandEntries.length) { event.preventDefault(); setCommandIndex((index) => (index - 1 + commandEntries.length) % commandEntries.length); }
                if (event.key === "Enter" && commandEntries[commandIndex]) { commandEntries[commandIndex].action(); setCommandOpen(false); }
              }} placeholder="¿Qué quieres hacer?" /></label>
              <div className="command-results">
                {commandEntries.map((entry, index) => <button className={index === commandIndex ? "active" : ""} key={entry.label} onMouseEnter={() => setCommandIndex(index)} onClick={() => { entry.action(); setCommandOpen(false); }}><span>{entry.label}</span><kbd>↵</kbd></button>)}
                {commandEntries.length === 0 && <span className="command-empty">No hay comandos coincidentes.</span>}
              </div>
              <footer><span>↑↓ para navegar</span><span>Enter para abrir</span><kbd>Esc</kbd></footer>
            </motion.div>
          </motion.div>
        )}
      </AnimatePresence>
      <AnimatePresence>
        {showGuide && (
          <motion.div className="guide-overlay" initial={{ opacity: 0 }} animate={{ opacity: 1 }} exit={{ opacity: 0 }}>
            <motion.section className="guide-card" initial={{ opacity: 0, y: 10 }} animate={{ opacity: 1, y: 0 }}>
              <div className="guide-icon"><AudioLines size={22} /></div>
              <div className="eyebrow">BIENVENIDO A OPUSMATE</div>
              <h2>Tu música, en tres pasos</h2>
              <ol><li><strong>Añade</strong> archivos o una carpeta desde cualquier sección.</li><li><strong>Analiza</strong> cambios y revisa la vista previa antes de tocar nada.</li><li><strong>Aplica</strong> con confirmación; deshaz la última operación cuando sea necesario.</li></ol>
              <p>Atajos: <kbd>Ctrl K</kbd> abre la paleta y <kbd>Ctrl 1–8</kbd> cambia de sección.</p>
              <button className="button-primary" onClick={() => { localStorage.setItem(onboardingStorageKey, "true"); setShowGuide(false); }}>Empezar</button>
            </motion.section>
          </motion.div>
        )}
      </AnimatePresence>
      <AnimatePresence>
        {notice && (
          <motion.div
            className={`toast toast-${notice.kind}`}
            role={notice.kind === "error" ? "alert" : "status"}
            initial={{ opacity: 0, y: 12 }}
            animate={{ opacity: 1, y: 0 }}
            exit={{ opacity: 0, y: 10 }}
          >
            {notice.text}
            {notice.undo && (
              <button className="toast-action" onClick={() => void undoLastOperation()}>
                <RotateCcw size={14} /> Deshacer
              </button>
            )}
          </motion.div>
        )}
      </AnimatePresence>
    </main>
  );
}

const TrackRow = memo(function TrackRow({
  track,
  selected,
  onToggle,
  onShow,
}: {
  track: Track;
  selected: boolean;
  onToggle: (path: string, checked: boolean) => void;
  onShow: (path: string) => void;
}) {
  return (
    <tr>
      <td><input type="checkbox" checked={selected} onChange={(event) => onToggle(track.path, event.target.checked)} aria-label={`Seleccionar ${track.title || track.path}`} /></td>
      <td><div className="track-cell" title={track.path}><div className="track-art"><AudioLines size={15} /></div><div><strong>{track.title || "Título desconocido"}</strong><small>{track.artist || "Artista desconocido"}</small></div></div></td>
      <td>{track.artist || "—"}</td>
      <td>{track.album || "—"}</td>
      <td><span className={`cover-pill ${track.has_cover ? "yes" : ""}`}>{track.has_cover ? "Sí" : "No"}</span></td>
      <td>{track.bitrate_kbps ? `${track.bitrate_kbps} kbps` : "—"}</td>
      <td>{track.warning ? <span className="warning-dot" title={track.warning}>Aviso</span> : "—"}</td>
      <td><button className="table-action" title="Mostrar en el explorador" aria-label={`Mostrar ${track.title || track.path} en el explorador`} onClick={() => onShow(track.path)}><FolderOpen size={15} /></button></td>
    </tr>
  );
});

function TaskBar() {
  const [task, setTask] = useState<TaskEvent | null>(null);
  const [visible, setVisible] = useState(false);
  const [stalled, setStalled] = useState(false);
  const [cancelling, setCancelling] = useState(false);

  useEffect(() => {
    if (!isTauri()) return;
    let active = true;
    let stop: (() => void) | undefined;
    void listen<TaskEvent>("task-progress", (event) => {
      if (!active) return;
      const payload = event.payload;
      if (payload.stage === "running") {
        setTask(payload);
        setCancelling(false);
      } else {
        setTask((current) => (current && current.jobId === payload.jobId ? { ...current, ...payload } : current));
        setVisible(false);
      }
    })
      .then((unlisten) => {
        if (active) stop = unlisten;
        else unlisten();
      })
      .catch(() => {});
    return () => {
      active = false;
      stop?.();
    };
  }, []);

  // Evita parpadeos en tareas muy cortas.
  useEffect(() => {
    if (!task || task.stage !== "running") {
      setVisible(false);
      return;
    }
    const timer = window.setTimeout(() => setVisible(true), 300);
    return () => window.clearTimeout(timer);
  }, [task?.jobId, task?.stage]);

  // Si en 5 s no ha llegado el primer progreso numérico, mostramos la fase.
  const hasProgress = Boolean(task && task.done > 0);
  useEffect(() => {
    if (!task || task.stage !== "running" || hasProgress) {
      setStalled(false);
      return;
    }
    const timer = window.setTimeout(() => setStalled(true), 5000);
    return () => window.clearTimeout(timer);
  }, [hasProgress, task?.jobId, task?.stage]);

  if (!visible || !task || task.stage !== "running") return null;
  const current = task.current ? fileName(task.current) : "";
  const step = task.step || "Preparando…";
  const detail = current || (stalled ? `${step} · todavía trabajando…` : step);

  return (
    <div className="global-task" role="status" aria-live="polite">
      <div className="global-task-head">
        <span className="global-task-name"><AudioLines size={15} /> {task.task}</span>
        <span className="global-task-count">
          {task.done.toLocaleString("es-ES")} / {task.total.toLocaleString("es-ES")}
          {" · "}{Math.round(task.percent)} %
        </span>
        <span className="global-task-eta">
          {task.speedPerSecond > 0 ? `${formatBytes(task.speedPerSecond)}/s` : "—"}
          {" · "}
          {task.etaSeconds !== null ? `${formatDuration(task.etaSeconds)} restantes` : "Calculando…"}
        </span>
        <button
          className="global-task-cancel"
          disabled={cancelling}
          onClick={() => {
            setCancelling(true);
            void invoke("cancel_operation", { jobId: task.jobId }).catch(() => setCancelling(false));
          }}
        >
          <X size={14} /> {cancelling ? "Cancelando…" : "Cancelar"}
        </button>
      </div>
      <div className="global-task-track"><i style={{ width: `${task.percent}%` }} /></div>
      <span className="global-task-current" title={task.current || step}>{detail}</span>
    </div>
  );
}

function StatCard({ label, value, meta }: { label: string; value: string | number; meta: string }) {
  return <article className="stat-card"><span>{label}</span><strong>{value}</strong><small>{meta}</small></article>;
}

function formatDuration(seconds: number): string {
  if (seconds < 60) return `${Math.max(1, Math.round(seconds))} s`;
  const minutes = Math.floor(seconds / 60);
  const rest = Math.round(seconds % 60);
  return rest > 0 ? `${minutes} min ${rest} s` : `${minutes} min`;
}

export default App;

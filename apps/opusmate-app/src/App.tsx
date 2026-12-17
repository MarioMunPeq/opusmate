import { getCurrentWebview } from "@tauri-apps/api/webview";
import { invoke, isTauri } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { open } from "@tauri-apps/plugin-dialog";
import { isPermissionGranted, requestPermission, sendNotification } from "@tauri-apps/plugin-notification";
import { relaunch } from "@tauri-apps/plugin-process";
import { check, type Update } from "@tauri-apps/plugin-updater";
import { createPortal } from "react-dom";
import {
  AudioLines,
  ChartNoAxesCombined,
  Disc3,
  FileAudio2,
  FolderOpen,
  Image,
  Library,
  ListMusic,
  Power,
  Pin,
  RotateCcw,
  Search,
  Settings2,
  Shield,
  Tags,
  Trash2,
  X,
} from "lucide-react";
import { memo, useCallback, useEffect, useMemo, useRef, useState } from "react";
import { PathField, SelectionPanel, type SelectionSummary } from "./components/SelectionControls";
import { FeatureWorkbench, type WorkbenchPalette } from "./components/FeatureWorkbench";
import { SettingsPanel, type AppSettings } from "./components/SettingsPanel";
import { UpdateNotice } from "./components/UpdateNotice";
import { isMessage, useI18n, type Message } from "./i18n";
import { applyTheme, systemThemeMedia } from "./theme";

type Section =
  | "convert"
  | "compare"
  | "library"
  | "watermarks"
  | "metadata"
  | "covers"
  | "duplicates"
  | "settings";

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
  summary: Message | string | null;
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
  items: {
    source: string;
    destination: string;
    status: string;
    warnings?: Message[];
    warning?: string | null;
    error?: Message | string | null;
  }[];
  completed: number;
  converted?: number;
  skipped?: number;
  failed?: number;
  total: number;
  cancelled: boolean;
  sourceBytes: number;
  outputBytes: number;
}

const sections: { id: Section; labelKey: string; descriptionKey: string; icon: typeof AudioLines }[] = [
  { id: "convert", labelKey: "nav.convert", descriptionKey: "section.convert", icon: AudioLines },
  { id: "compare", labelKey: "nav.compare", descriptionKey: "section.compare", icon: ChartNoAxesCombined },
  { id: "library", labelKey: "nav.library", descriptionKey: "section.library", icon: Library },
  { id: "watermarks", labelKey: "nav.watermarks", descriptionKey: "section.watermarks", icon: Shield },
  { id: "metadata", labelKey: "nav.metadata", descriptionKey: "section.metadata", icon: Tags },
  { id: "covers", labelKey: "nav.covers", descriptionKey: "section.covers", icon: Image },
  { id: "duplicates", labelKey: "nav.duplicates", descriptionKey: "section.duplicates", icon: Disc3 },
  { id: "settings", labelKey: "nav.settings", descriptionKey: "section.settings", icon: Settings2 },
];

const sectionLabels = Object.fromEntries(sections.map(({ id, labelKey }) => [id, labelKey])) as Record<
  Section,
  string
>;
const sectionDescriptions = Object.fromEntries(
  sections.map(({ id, descriptionKey }) => [id, descriptionKey]),
) as Record<Section, string>;
const workSections = sections.filter(({ id }) => ["convert", "compare", "library"].includes(id));
const toolSections = sections.filter(({ id }) => ["watermarks", "metadata", "covers", "duplicates"].includes(id));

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

function firstAudioPath(paths: string[]): string | undefined {
  return paths.find((path) => {
    const lower = path.toLocaleLowerCase();
    return audioExtensions.some((extension) => lower.endsWith(`.${extension}`));
  });
}
const folderStorageKey = "opusmate.recentFolders";
const sourceFolderStorageKey = "opusmate.lastSourceFolder";
const outputStorageKey = "opusmate.outputFolder";
const sameFolderStorageKey = "opusmate.sameFolder";
const onboardingStorageKey = "opusmate.seenOnboarding";
const longTaskNotificationMs = 10_000;
const shutdownDelaySeconds = 60;
const libraryPageSize = 400;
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

function isCancelledError(error: unknown): boolean {
  if (isMessage(error)) return error.key === "error.cancelled";
  const text = String(error).toLocaleLowerCase();
  return text.includes("cancelada") || text.includes("cancelled") || text.includes("canceled");
}

async function sendTaskNotification(title: string, body: string) {
  if (!isTauri()) return;
  try {
    let granted = await isPermissionGranted();
    if (!granted) granted = (await requestPermission()) === "granted";
    if (!granted) return;
    sendNotification({ title, body });
  } catch {
    // La notificación es opcional: si el sistema la rechaza, el aviso interno basta.
  }
}

function App() {
  const { t, translateMessage, formatNumber, formatBytes, locale, setPreference } = useI18n();
  const [section, setSection] = useState<Section>("library");
  const [railPinned, setRailPinned] = useState(false);
  const [inspectorOpen, setInspectorOpen] = useState(true);
  const [inspectorTarget, setInspectorTarget] = useState<HTMLDivElement | null>(null);
  const [folder, setFolder] = useState("");
  const [search, setSearch] = useState("");
  const [tracks, setTracks] = useState<Track[]>([]);
  const [selectedTrackPaths, setSelectedTrackPaths] = useState<string[]>([]);
  const [libraryDensity, setLibraryDensity] = useState<"compact" | "comfortable">("compact");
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
  const [shutdownSeconds, setShutdownSeconds] = useState<number | null>(null);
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
  const startupPathsRequest = useRef<Promise<string[]> | null>(null);
  const startupPathsApplied = useRef(false);
  const workbenchPalette = useRef<WorkbenchPalette | null>(null);

  const errorText = useCallback(
    (error: unknown) => {
      if (isMessage(error)) return translateMessage(error);
      const detail = typeof error === "string" ? error : String(error);
      const lower = detail.toLocaleLowerCase();
      if (lower.includes("ffmpeg") && (lower.includes("not found") || lower.includes("no se encontró"))) { // i18n-exempt
        return t("notice.ffmpegMissing");
      }
      if (lower.includes("permission denied") || lower.includes("access is denied")) {
        return t("notice.permissionDenied");
      }
      if (lower.includes("no space left") || lower.includes("disk full")) {
        return t("notice.diskFull");
      }
      return detail;
    },
    [t, translateMessage],
  );

  const applySettings = useCallback((settings: AppSettings) => {
    setAppSettings(settings);
    setConvertFormat(settings.format);
    setBitrate(String(settings.bitrate_kbps));
    if (settings.output_directory) {
      setOutputFolder(settings.output_directory);
      localStorage.setItem(outputStorageKey, settings.output_directory);
    }
    setConvertNormalize(settings.normalize);
    setConvertCleanTags(settings.clean_tags);
    setConvertCovers(settings.copy_covers);
    setConvertLufs(settings.target_lufs);
    setConvertTemplate(settings.filename_template || "{artist} - {title}");
    setPreference(settings.language);
  }, [setPreference]);

  // El tema `system` sigue al sistema operativo en vivo; `light` y `dark`
  // aplican el valor fijo guardado en Ajustes.
  useEffect(() => {
    const preference = appSettings?.theme ?? "dark";
    applyTheme(preference);
    if (preference !== "system") return;
    const media = systemThemeMedia();
    if (!media) return;
    const update = () => applyTheme("system");
    media.addEventListener("change", update);
    return () => media.removeEventListener("change", update);
  }, [appSettings?.theme]);

  const selectedTrackSet = useMemo(() => new Set(selectedTrackPaths), [selectedTrackPaths]);

  // Callbacks estables: si se recrean en cada render, `memo(TrackRow)` deja de
  // servir y toda la tabla visible se vuelve a pintar con cada evento global.
  const toggleTrackSelection = useCallback((path: string, checked: boolean) => {
    setSelectedTrackPaths((current) =>
      checked ? [...current, path] : current.filter((item) => item !== path),
    );
  }, []);

  const filteredTracks = useMemo(() => {
    const query = search.trim().toLocaleLowerCase(locale);
    const filtered = query
      ? tracks.filter((track) =>
          [track.artist, track.title, track.album, track.path]
            .join(" ")
            .toLocaleLowerCase(locale)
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
      const compared = left[sortField].localeCompare(right[sortField], locale, { sensitivity: "base" });
      return sortAscending ? compared : -compared;
    });
  }, [libraryFilter, locale, search, sortAscending, sortField, tracks]);

  const libraryRowHeight = libraryDensity === "compact" ? 50 : 64;
  const visibleTrackWindow = useMemo(() => {
    const start = Math.min(filteredTracks.length, Math.floor(tableScrollTop / libraryRowHeight));
    const end = Math.min(filteredTracks.length, start + libraryViewportRows);
    return {
      start,
      tracks: filteredTracks.slice(start, end),
      top: start * libraryRowHeight,
      bottom: Math.max(0, (filteredTracks.length - end) * libraryRowHeight),
    };
  }, [filteredTracks, libraryRowHeight, tableScrollTop]);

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
      announce("error", errorText(error)),
    );
  }, [announce, errorText]);

  // La comprobación de actualizaciones nunca bloquea el arranque: se lanza
  // después de cargar los ajustes y cualquier fallo de red se ignora.
  const checkForUpdates = useCallback(async (manual = false) => {
    if (!isTauri()) {
      if (manual) announce("info", t("notice.updateDesktopOnly"));
      return;
    }
    try {
      const update = await check();
      if (update) {
        setPendingUpdate(update);
        setUpdateVisible(true);
        if (manual) announce("info", t("notice.updateAvailable", { version: update.version }));
      } else if (manual) {
        announce("info", t("notice.updateLatest"));
      }
    } catch {
      // Sin internet, endpoint caído o clave aún sin configurar: silencio.
      if (manual) {
        announce("info", t("notice.updateCheckError"));
      }
    }
  }, [announce, t]);

  const installUpdate = useCallback(async () => {
    if (!pendingUpdate) return;
    if (portable) {
      try {
        await invoke("open_release_page", {
          url: `https://github.com/MarioMunPeq/opusmate/releases/tag/v${pendingUpdate.version}`,
        });
        setUpdateVisible(false);
      } catch (error) {
        announce("error", errorText(error));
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
      announce("info", t("notice.updateInstallError"));
    }
  }, [announce, errorText, pendingUpdate, portable, t]);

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
      const summary = translateMessage(payload.summary);
      if (payload.stage === "finished") {
        if (payload.undoAvailable) setUndoAvailable(true);
        const seconds = formatNumber(payload.elapsedMs / 1000, {
          minimumFractionDigits: 1,
          maximumFractionDigits: 1,
        });
        const detail = summary
          || t("task.finishedFallback", { done: payload.done, total: payload.total }, payload.total);
        announce(
          payload.notice === "info" ? "info" : "success",
          t("task.summarySuffix", { summary: detail, seconds }),
          Boolean(payload.undoAvailable),
        );
        if (payload.task === "task.convert" && payload.elapsedMs >= longTaskNotificationMs) {
          void sendTaskNotification(t("notification.convertFinishedTitle"), summary || detail);
        }
      } else if (payload.stage === "cancelled") {
        announce("info", summary || t("notice.cancelled"));
      } else if (summary) {
        announce("error", summary);
        if (payload.task === "task.convert" && payload.elapsedMs >= longTaskNotificationMs) {
          void sendTaskNotification(t("notification.convertErrorTitle"), summary);
        }
      }
    })
      .then((unlisten) => {
        if (active) stop = unlisten;
        else unlisten();
      })
      .catch((error: unknown) => announce("error", t("notice.progressError", { detail: errorText(error) })));
    return () => {
      active = false;
      stop?.();
    };
  }, [announce, errorText, formatNumber, t, translateMessage]);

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
        announce("error", t("notice.tracksError", { detail: errorText(error) }));
      }
    } finally {
      if (requestId === tracksRequestId.current) {
        tracksRequestBusy.current = false;
        setLoadingTracks(false);
      }
    }
  }, [announce, database, errorText, libraryFilter, sortAscending, sortField, t]);

  const loadMoreTracks = useCallback(() => {
    if (hasMoreTracks && !tracksRequestBusy.current) {
      void loadTrackPage(search, libraryOffset, true);
    }
  }, [hasMoreTracks, libraryOffset, loadTrackPage, search]);

  // Solo al montar: recargar al cambiar de idioma devolvería el idioma guardado.
  useEffect(() => {
    if (!isTauri()) return;
    void invoke<AppSettings>("load_app_settings")
      .then(applySettings)
      .catch((error: unknown) => announce("error", t("notice.settingsLoadError", { detail: errorText(error) })));
    // eslint-disable-next-line react-hooks/exhaustive-deps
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
      .catch((error: unknown) => announce("error", t("notice.dataFolderError", { detail: errorText(error) })));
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
      } else if ((event.ctrlKey || event.metaKey) && event.key === ",") {
        event.preventDefault();
        setSection("settings");
      } else if ((event.ctrlKey || event.metaKey) && /^[1-8]$/.test(event.key)) {
        event.preventDefault();
        setSection(sections[Number(event.key) - 1].id);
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
      if (summary.paths.length > 0) {
        setConvertSource((current) => current || summary.paths[0]);
      }
      if (summary.valid_files === 0) {
        announce("info", t("notice.ignored", { count: summary.ignored_files }, summary.ignored_files));
      } else {
        announce(
          "success",
          t(
            "notice.selectionReady",
            {
              files: formatNumber(summary.valid_files),
              size: formatBytes(summary.total_bytes),
            },
            summary.valid_files,
          ),
        );
      }
    } catch (error) {
      announce("error", errorText(error));
    } finally {
      setSelectionBusy(false);
    }
  }, [announce, errorText, formatBytes, formatNumber, rememberFolder, t]);

  const chooseFiles = useCallback(async (multiple = true) => {
    if (!isTauri()) {
      announce("info", t("notice.desktopFiles"));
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
      announce("error", t("notice.pickFilesError", { detail: errorText(error) }));
      return [];
    }
  }, [addSources, announce, errorText, t]);

  const chooseFolder = useCallback(async (target: "source" | "output" = "source") => {
    if (!isTauri()) {
      announce("info", t("notice.desktopFolders"));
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
      announce("error", t("notice.pickFolderError", { detail: errorText(error) }));
      return "";
    }
  }, [addSources, announce, errorText, t]);

  // Arranque desde el menú contextual o con una ruta como argumento.
  useEffect(() => {
    if (!isTauri() || startupPathsApplied.current) return;
    startupPathsRequest.current ??= invoke<string[]>("startup_paths").catch(() => []);
    let active = true;
    void startupPathsRequest.current.then((paths) => {
      if (!active || startupPathsApplied.current) return;
      startupPathsApplied.current = true;
      if (paths.length === 0) return;
      setSection("convert");
      const source = firstAudioPath(paths);
      if (source) setConvertSource(source);
      void addSources(paths);
    });
    return () => {
      active = false;
    };
  }, [addSources]);

  // Si la app ya estaba abierta, la segunda instancia le pasa las rutas.
  useEffect(() => {
    if (!isTauri()) return;
    let active = true;
    let stop: (() => void) | undefined;
    void listen<string[]>("open-paths", (event) => {
      if (!active || !Array.isArray(event.payload) || event.payload.length === 0) return;
      setSection("convert");
      const source = firstAudioPath(event.payload);
      if (source) setConvertSource(source);
      void addSources(event.payload);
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
  }, [addSources]);

  useEffect(() => {
    if (!isTauri()) return;
    function onKeyDown(event: KeyboardEvent) {
      if (commandOpen) return;
      if ((event.ctrlKey || event.metaKey) && event.key.toLocaleLowerCase() === "o") {
        event.preventDefault();
        void chooseFiles(true);
      }
    }
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [chooseFiles, commandOpen]);

  useEffect(() => {
    if (shutdownSeconds === null) return;
    if (shutdownSeconds <= 0) {
      setShutdownSeconds(null);
      return;
    }
    const timer = window.setTimeout(() => {
      setShutdownSeconds((current) => (current === null ? null : current - 1));
    }, 1000);
    return () => window.clearTimeout(timer);
  }, [shutdownSeconds]);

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
      .catch((error: unknown) => announce("error", t("notice.dragError", { detail: errorText(error) })));
    return () => {
      active = false;
      unlisten?.();
      if (noticeTimer.current !== undefined) window.clearTimeout(noticeTimer.current);
    };
  }, [addSources, announce, errorText, t]);

  async function validateField(key: string, value: string) {
    if (!value.trim()) {
      setPathValidation((current) => ({ ...current, [key]: "" }));
      return;
    }
    if (!isTauri()) {
      setPathValidation((current) => ({ ...current, [key]: t("validation.desktopOnly") }));
      return;
    }
    try {
      const validation = await invoke<PathValidation>("validate_manual_path", { path: value.trim() });
      const message = validation.exists
        ? validation.is_directory
          ? t("validation.folderAvailable")
          : validation.is_file
            ? t("validation.fileAvailable")
            : t("validation.pathAvailable")
        : t("validation.missing");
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
      setPathValidation((current) => ({ ...current, [key]: errorText(error) }));
    }
  }

  function clearSelection() {
    selectionInputs.current = [];
    setSelection(defaultSelection);
    setConvertSource("");
    localStorage.removeItem(sourceFolderStorageKey);
    setResultPath("");
    announce("info", t("notice.selectionEmpty"));
  }

  async function toggleShutdownOnFinish(checked: boolean) {
    if (!appSettings) return;
    const next = { ...appSettings, shutdown_on_finish: checked };
    setAppSettings(next);
    if (!isTauri()) return;
    try {
      await invoke("save_app_settings", { config: next });
    } catch (error) {
      setAppSettings(appSettings);
      announce("error", t("notice.settingsSaveError", { detail: errorText(error) }));
    }
  }

  async function updatePreference(patch: Partial<AppSettings>) {
    if (!appSettings) {
      if (patch.theme) applyTheme(patch.theme);
      return;
    }
    const next = { ...appSettings, ...patch };
    if (!isTauri()) {
      applySettings(next);
      return;
    }
    try {
      await invoke("save_app_settings", { config: next });
      applySettings(next);
      announce("info", t("notice.settingsSaved"));
    } catch (error) {
      announce("error", t("notice.settingsSaveError", { detail: errorText(error) }));
    }
  }

  async function cancelScheduledShutdown() {
    setShutdownSeconds(null);
    if (!isTauri()) return;
    try {
      await invoke("cancel_shutdown");
      announce("info", t("notice.shutdownCancelled"));
    } catch (error) {
      announce("error", t("notice.shutdownCancelError", { detail: errorText(error) }));
    }
  }

  async function selectRecent(path: string) {
    setFolder(path);
    await addSources([path]);
  }

  async function scan() {
    if (!database) {
      announce("info", t("notice.dataPreparing"));
      return;
    }
    if (!folder.trim()) {
      announce("error", t("notice.folderRequired"));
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
        announce("info", t("notice.scanCancelled"));
      } else {
        announce("error", t("notice.scanError", { detail: errorText(error) }));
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
      announce("error", t("notice.inputMissing"));
      return;
    }
    if (!sameFolder && !outputFolder.trim()) {
      announce("error", t("notice.outputRequired"));
      return;
    }
    if (bitrate === "custom" && (!Number.isInteger(customBitrate) || customBitrate < 64 || customBitrate > 256)) {
      announce("error", t("notice.bitrateRange"));
      return;
    }
    if (convertNormalize && convertFormat === "opus" && (convertLufs < -30 || convertLufs > -5)) {
      announce("error", t("notice.lufsRange"));
      return;
    }
    if (!convertTemplate.trim()) {
      announce("error", t("notice.templateRequired"));
      return;
    }
    if (shutdownSeconds !== null) {
      setShutdownSeconds(null);
      if (isTauri()) void invoke("cancel_shutdown").catch(() => {});
    }
    const jobId = crypto.randomUUID();
    setActiveJob(jobId);
    setResultPath("");
    setConversionReport(null);
    announce("info", t("notice.conversionStarted", { count: sources.length }, sources.length));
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
        const warnings = (item.warnings ?? []).map(translateMessage).filter(Boolean);
        if (item.status === "converted" && warnings.length === 0 && !item.warning) return [];
        const reason = item.error
          ? translateMessage(item.error)
          : warnings.length > 0
            ? warnings.join(" · ")
            : item.warning
              ? item.warning
              : item.status === "skipped"
                ? t("convert.skippedNoDetail")
                : t("convert.noDetail");
        return [{
          source: item.source,
          name: fileName(item.source),
          failed: item.status === "error",
          reason,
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
      if (appSettings?.shutdown_on_finish && !result.cancelled && converted > 0) {
        try {
          await invoke("schedule_shutdown", { delaySeconds: shutdownDelaySeconds });
          setShutdownSeconds(shutdownDelaySeconds);
          announce("info", t("notice.shutdownScheduled", { seconds: shutdownDelaySeconds }));
        } catch (error) {
          announce("error", t("notice.shutdownError", { detail: errorText(error) }));
        }
      }
    } catch (error) {
      if (isCancelledError(error)) {
        announce("info", t("notice.conversionCancelled"));
      } else {
        announce("error", t("notice.convertError", { detail: errorText(error) }));
      }
    } finally {
      setActiveJob("");
    }
  }

  async function cancelConversion(jobId = activeJob) {
    if (!jobId) return;
    try {
      await invoke("cancel_operation", { jobId });
      announce("info", t("notice.cancelRequested"));
    } catch (error) {
      announce("error", t("notice.cancelError", { detail: errorText(error) }));
    }
  }

  async function undoLastOperation() {
    try {
      await invoke("undo_last_operation");
      setUndoAvailable(false);
      announce("success", t("notice.undoDone"));
    } catch (error) {
      announce("error", t("notice.undoError", { detail: errorText(error) }));
    }
  }

  const workbenchActions = workbenchPalette.current;
  const commandEntries = [
    ...sections.map(({ id }) => ({
      id: `section.${id}`,
      label: t("command.open", { section: t(sectionLabels[id]) }),
      action: () => setSection(id),
    })),
    { id: "choose-files", label: t("command.chooseFiles"), action: () => void chooseFiles(true) },
    { id: "choose-folder", label: t("command.chooseFolder"), action: () => void chooseFolder("source") },
    { id: "scan", label: t("command.scan"), action: () => void scan() },
    { id: "convert", label: t("command.convert"), action: () => void convert() },
    { id: "clear", label: t("command.clear"), action: clearSelection },
    ...(workbenchActions
      ? [
          {
            id: "tool-analyze",
            label: t("command.analyze", { tool: t(workbenchActions.labelKey) }),
            action: () => workbenchActions.analyze(),
          },
          ...(workbenchActions.canApply
            ? [
                {
                  id: "tool-apply",
                  label: t("command.apply", { tool: t(workbenchActions.labelKey) }),
                  action: () => workbenchActions.apply(),
                },
              ]
            : []),
        ]
      : []),
    ...(undoAvailable
      ? [{ id: "undo", label: t("command.undo"), action: () => void undoLastOperation() }]
      : []),
    ...(activeJob
      ? [{ id: "cancel-job", label: t("command.cancel"), action: () => void cancelConversion() }]
      : []),
    ...(shutdownSeconds !== null
      ? [{ id: "cancel-shutdown", label: t("command.cancelShutdown"), action: () => void cancelScheduledShutdown() }]
      : []),
    { id: "theme-dark", label: t("command.themeDark"), action: () => void updatePreference({ theme: "dark" }) },
    { id: "theme-light", label: t("command.themeLight"), action: () => void updatePreference({ theme: "light" }) },
    { id: "theme-system", label: t("command.themeSystem"), action: () => void updatePreference({ theme: "system" }) },
    { id: "language-auto", label: t("command.languageAuto"), action: () => void updatePreference({ language: "auto" }) },
    { id: "language-es", label: t("command.languageEs"), action: () => void updatePreference({ language: "es" }) },
    { id: "language-en", label: t("command.languageEn"), action: () => void updatePreference({ language: "en" }) },
    { id: "check-updates", label: t("command.checkUpdates"), action: () => void checkForUpdates(true) },
  ].filter((entry) => entry.label.toLocaleLowerCase(locale).includes(commandQuery.trim().toLocaleLowerCase(locale)));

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
      ? t("convert.eachFile", { name: outputExampleName })
      : outputFolder.trim()
        ? `${outputFolder.trim()}\\${outputExampleName}`
        : t("convert.chooseOutputHint");
  const sourceFieldValue = selection.paths.length === 0
    ? convertSource
    : selection.paths.length === 1
      ? t("convert.sourceSelectedOne")
      : t("convert.sourceSelectedMany", { count: selection.paths.length }, selection.paths.length);
  const sourceFieldTitle = selection.paths.length > 0
    ? `${selection.paths[0]}${selection.paths.length > 1
      ? `\n${t("convert.sourceMore", { count: selection.paths.length - 1 }, selection.paths.length - 1)}`
      : ""}`
    : undefined;
  const loadedMeta = `${t("library.loaded", { count: filteredTracks.length }, filteredTracks.length)}${
    stats ? t("library.totalSuffix", { count: stats.total }, stats.total) : ""
  }${loadingTracks ? t("library.loading") : ""}${
    selectedTrackPaths.length
      ? t("library.selectedSuffix", { count: selectedTrackPaths.length }, selectedTrackPaths.length)
      : ""
  }`;
  const queueText = selection.paths.length
    ? t("convert.queue", { count: selection.paths.length }, selection.paths.length)
    : convertSources.length
      ? t("convert.queue", { count: convertSources.length }, convertSources.length)
      : t("convert.queueEmpty");
  const shellTheme = appSettings?.theme ?? document.documentElement.dataset.themePreference ?? "system";

  function changeShellTheme(theme: string) {
    applyTheme(theme);
    if (!appSettings || appSettings.theme === theme) return;
    const next = { ...appSettings, theme };
    setAppSettings(next);
    if (isTauri()) {
      void invoke("save_app_settings", { config: next }).catch((error: unknown) =>
        announce("error", t("notice.settingsSaveError", { detail: translateMessage(error) })),
      );
    }
  }

  return (
    <main className="app-shell">
      <aside className={`sidebar ${railPinned ? "is-pinned" : ""}`}>
        <div className="brand">
          <div className="brand-mark"><AudioLines size={21} /></div>
          <div><strong>{t("app.brand")}</strong><small>{t("app.tagline")}</small></div>
        </div>
        <nav aria-label={t("nav.aria")}>
          <div className="nav-group">
            <div className="side-label">{t("nav.group.work")}</div>
            {workSections.map(({ id, icon: Icon }) => (
              <button className={`nav-item ${section === id ? "active" : ""}`} key={id} onClick={() => setSection(id)} title={t(sectionLabels[id])} aria-current={section === id ? "page" : undefined}>
                <Icon size={18} strokeWidth={1.8} /><span>{t(sectionLabels[id])}</span>
                {id === "library" && stats?.total ? <span className="nav-count">{formatNumber(stats.total)}</span> : null}
              </button>
            ))}
          </div>
          <div className="nav-group">
            <div className="side-label">{t("nav.group.tools")}</div>
            {toolSections.map(({ id, icon: Icon }) => (
              <button className={`nav-item ${section === id ? "active" : ""}`} key={id} onClick={() => setSection(id)} title={t(sectionLabels[id])} aria-current={section === id ? "page" : undefined}>
                <Icon size={18} strokeWidth={1.8} /><span>{t(sectionLabels[id])}</span>
              </button>
            ))}
          </div>
        </nav>
        <div className="sidebar-bottom">
          <button className={`nav-item ${section === "settings" ? "active" : ""}`} onClick={() => setSection("settings")} title={t("nav.settings")} aria-current={section === "settings" ? "page" : undefined}>
            <Settings2 size={18} strokeWidth={1.8} /><span>{t("nav.settings")}</span>
          </button>
          <button className="rail-pin" onClick={() => setRailPinned((pinned) => !pinned)} aria-label={t(railPinned ? "nav.unpin" : "nav.pin")} aria-pressed={railPinned}>
            <Pin size={16} /><span>{t(railPinned ? "nav.unpin" : "nav.pin")}</span>
          </button>
          <div className="storage-label">
            <span>{t("app.collection")}</span>
            <span>{t("app.tracks", { count: stats?.total ?? 0 }, stats?.total ?? 0)}</span>
          </div>
          <div className="storage-track"><i style={{ width: stats && stats.total > 0 ? "100%" : "4%" }} /></div>
          <div className="sidebar-foot">
            <ListMusic size={15} />
            {stats && stats.total > 0 ? formatBytes(stats.total_bytes) : t("app.localLibrary")}
          </div>
        </div>
      </aside>

      <section className="workspace">
        <header className="topbar">
          <div className="breadcrumbs">OpusMate <span>/</span> {t(sectionLabels[section])}</div>
          <div className="topbar-actions">
            {undoAvailable && (
              <button
                className="command-shortcut"
                onClick={() => void undoLastOperation()}
                title={t("topbar.undoTitle")}
              >
                <RotateCcw size={13} /> {t("topbar.undo")}
              </button>
            )}
            <button className="command-shortcut" onClick={() => { setCommandQuery(""); setCommandIndex(0); setCommandOpen(true); }}>Ctrl K</button>
            <label className="theme-switch">
              <span className="sr-only">{t("settings.theme")}</span>
              <select value={shellTheme} onChange={(event) => changeShellTheme(event.target.value)} aria-label={t("settings.theme")}>
                <option value="dark">{t("settings.theme.dark")}</option>
                <option value="light">{t("settings.theme.light")}</option>
                <option value="system">{t("settings.theme.system")}</option>
              </select>
            </label>
            <button className={`inspector-toggle ${inspectorOpen ? "active" : ""}`} onClick={() => setInspectorOpen((open) => !open)} aria-label={t("nav.inspector")} aria-pressed={inspectorOpen}>
              <Settings2 size={17} />
            </button>
            <span className="selection-badge">
              <FileAudio2 size={15} /> {t("topbar.files", { count: selection.valid_files }, selection.valid_files)}
            </span>
          </div>
        </header>

        <div className={`shell-content ${inspectorOpen ? "inspector-open" : ""}`} data-section={section}>
        <div className="page">
          <div className="stage" data-section={section}
            key={section}
          >
            <div className="page-heading">
              <div>
                <div className="eyebrow">{t("app.eyebrow")}</div>
                <h1>{t(sectionLabels[section])}</h1>
                <p className="subtitle">{t(sectionDescriptions[section])}</p>
              </div>
            </div>

            {section !== "library" && section !== "settings" && (
              <SelectionPanel
                summary={selection}
                recentFolders={recentFolders}
                busy={selectionBusy}
                variant={section === "convert" ? "convert" : "default"}
                onChooseFiles={() => void chooseFiles(true)}
                onChooseFolder={() => void chooseFolder("source")}
                onSelectRecent={(path) => void selectRecent(path)}
                onClear={clearSelection}
              />
            )}

            {section === "library" ? (
              <>
                <div className="library-import">
                  <div className="scan-icon"><Library size={19} /></div>
                  <div className="scan-copy">
                    <strong>{t("library.addTitle")}</strong>
                    <span>{t("library.addSubtitle")}</span>
                  </div>
                  <PathField
                    label={t("library.folderLabel")}
                    value={folder}
                    placeholder={t("library.folderPlaceholder")}
                    validation={pathValidation.library}
                    onChange={setFolder}
                    onBlur={() => void validateField("library", folder)}
                    onChooseFiles={() => void chooseFiles(true)}
                    onChooseFolder={() => void chooseFolder("source")}
                  />
                  <button className="button-primary" onClick={() => void scan()} disabled={busy} aria-busy={busy}>
                    {busy ? <span className="button-spinner" aria-hidden="true" /> : <FolderOpen size={17} />}
                    {busy ? t("library.analyzing") : t("library.analyze")}
                  </button>
                </div>

                <div className="stats-grid">
                  <StatCard
                    label={t("stat.tracks")}
                    value={stats && stats.total > 0 ? formatNumber(stats.total) : "—"}
                    meta={t("stat.tracksMeta")}
                  />
                  <StatCard
                    label={t("stat.converted")}
                    value={stats && stats.total > 0 ? formatNumber(stats.converted) : "—"}
                    meta={t("stat.convertedMeta")}
                  />
                  <StatCard
                    label={t("stat.pending")}
                    value={stats && stats.total > 0 ? formatNumber(stats.pending) : "—"}
                    meta={t("stat.pendingMeta")}
                  />
                  <StatCard
                    label={t("stat.size")}
                    value={stats && stats.total > 0 ? formatBytes(stats.total_bytes) : "—"}
                    meta={t("stat.sizeMeta")}
                  />
                </div>

                <div className="table-card">
                  <div className="table-heading">
                    <div>
                      <h2>{t("library.collection")}</h2>
                      <span>{loadedMeta}</span>
                    </div>
                    <label className="library-filter">
                      {t("library.filter")}
                      <select
                        value={libraryFilter}
                        onChange={(event) => {
                          setLibraryFilter(event.target.value);
                          resetLibraryScroll();
                        }}
                      >
                        <option value="all">{t("library.filter.all")}</option>
                        <option value="cover">{t("library.filter.cover")}</option>
                        <option value="no-cover">{t("library.filter.noCover")}</option>
                        <option value="warning">{t("library.filter.warning")}</option>
                        <option value="converted">{t("library.filter.converted")}</option>
                      </select>
                    </label>
                    <label className="search-box">
                      <Search size={16} />
                      <input
                        value={search}
                        onChange={(event) => {
                          setSearch(event.target.value);
                          resetLibraryScroll();
                        }}
                        placeholder={t("library.searchPlaceholder")}
                      />
                    </label>
                    <button className="density-toggle" type="button" onClick={() => setLibraryDensity((value) => value === "compact" ? "comfortable" : "compact")} aria-pressed={libraryDensity === "comfortable"}>
                      {libraryDensity === "compact" ? t("library.densityComfortable") : t("library.densityCompact")}
                    </button>
                  </div>
                  <div
                    className={`table-scroll library-table-scroll density-${libraryDensity}`}
                    ref={libraryScroll}
                    onScroll={(event) => {
                      const element = event.currentTarget;
                      setTableScrollTop(element.scrollTop);
                      if (element.scrollTop + element.clientHeight >= element.scrollHeight - 180) loadMoreTracks();
                    }}
                  >
                    <table>
                      <thead><tr>
                        <th>
                          <input
                            type="checkbox"
                            aria-label={t("library.selectVisible")}
                            checked={filteredTracks.length > 0 && filteredTracks.every((track) => selectedTrackSet.has(track.path))}
                            onChange={(event) => setSelectedTrackPaths((current) =>
                              event.target.checked
                                ? [...new Set([...current, ...filteredTracks.map((track) => track.path)])]
                                : current.filter((path) => !filteredTracks.some((track) => track.path === path)),
                            )}
                          />
                        </th>
                        <th><button className="table-sort" onClick={() => { setSortField("title"); setSortAscending((current) => sortField === "title" ? !current : true); resetLibraryScroll(); }}>{t("table.track")} ↕</button></th>
                        <th><button className="table-sort" onClick={() => { setSortField("artist"); setSortAscending((current) => sortField === "artist" ? !current : true); resetLibraryScroll(); }}>{t("table.artist")} ↕</button></th>
                        <th><button className="table-sort" onClick={() => { setSortField("album"); setSortAscending((current) => sortField === "album" ? !current : true); resetLibraryScroll(); }}>{t("table.album")} ↕</button></th>
                        <th>{t("table.cover")}</th>
                        <th>{t("table.bitrate")}</th>
                        <th>{t("table.warnings")}</th>
                        <th>{t("table.location")}</th>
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
                      <div className="empty-state">
                        <Library size={26} />
                        <strong>{loadingTracks ? t("library.emptyLoading") : search ? t("library.emptyNoResults") : t("library.emptyStart")}</strong>
                        <span>{search ? t("library.emptyNoResultsHint") : t("library.emptyStartHint")}</span>
                      </div>
                    )}
                  </div>
                  {selectedTrackPaths.length > 0 && (
                    <div className="library-selection-bar" role="region" aria-label={t("library.selectionActions")}>
                      <span>{t("library.selectedCount", { count: selectedTrackPaths.length }, selectedTrackPaths.length)}</span>
                      <div>
                        <button className="button-secondary" onClick={() => setSelectedTrackPaths([])}>{t("library.clearSelection")}</button>
                        <button className="button-primary" onClick={() => workbenchPalette.current?.analyze()}>{t("library.analyzeSelection")}</button>
                      </div>
                    </div>
                  )}
                </div>
                <FeatureWorkbench
                  section="library"
                  paths={selectedTrackPaths.length ? selectedTrackPaths : selection.paths}
                  settings={appSettings}
                  inspectorTarget={inspectorTarget}
                  paletteRef={workbenchPalette}
                  onUndoAvailabilityChange={setUndoAvailable}
                  onNotice={announce}
                />
              </>
            ) : section === "convert" ? (
              <div className="convert-panel">
                {inspectorTarget && createPortal(<div className="convert-inspector-controls">
                  <PathField
                    label={t("convert.sourceLabel")}
                    value={sourceFieldValue}
                    title={sourceFieldTitle}
                    readOnly={selection.paths.length > 0}
                    placeholder={t("convert.sourcePlaceholder")}
                    validation={selection.paths.length > 0 ? undefined : pathValidation.convertSource}
                    onChange={setConvertSource}
                    onBlur={() => void validateField("convertSource", convertSource)}
                    onChooseFiles={() => void chooseFiles(true)}
                    onChooseFolder={() => void chooseFolder("source")}
                  />
                  <div className="quality-control">
                    <span className="inspector-label">{t("convert.quality")}</span>
                    <div className="quality-presets" role="group" aria-label={t("convert.quality")}>
                      {([["voice", 64], ["music", 128], ["high", 192], ["transparent", 256]] as const).map(([preset, rate]) => (
                        <button className={bitrate === String(rate) ? "active" : ""} type="button" key={preset} aria-pressed={bitrate === String(rate)} onClick={() => setBitrate(String(rate))}>
                          <span>{t("convert.quality." + preset)}</span><code>{rate} kbps</code>
                        </button>
                      ))}
                    </div>
                  </div>
                  <details className="advanced-options">
                    <summary>{t("convert.advanced")}</summary>
                    <div className="advanced-content">
                      <label>{t("convert.format")}<select value={convertFormat} onChange={(event) => setConvertFormat(event.target.value)}>
                        <option value="opus">Opus</option><option value="mp3">MP3</option><option value="aac">AAC</option><option value="flac">FLAC</option>
                      </select></label>
                      <label>{t("convert.quality")}<select value={bitrate} onChange={(event) => setBitrate(event.target.value)}>
                        <option value="auto">{t("convert.qualityAuto")}</option>
                        {[64, 96, 128, 160, 192, 256].map((rate) => <option key={rate} value={rate}>{rate} kbps</option>)}
                        <option value="custom">{t("convert.qualityCustom")}</option>
                      </select></label>
                      {bitrate === "custom" && <label>{t("convert.customBitrate")}<input type="number" min={64} max={256} value={customBitrate} onChange={(event) => setCustomBitrate(Number(event.target.value))} /></label>}
                      <label className="field-check"><input type="checkbox" checked={convertNormalize} disabled={convertFormat !== "opus"} onChange={(event) => setConvertNormalize(event.target.checked)} />{t("convert.normalize")}{convertFormat !== "opus" ? t("convert.opusOnly") : ""}</label>
                      <label>{t("convert.lufs")}<input type="number" min={-30} max={-5} step={1} value={convertLufs} disabled={!convertNormalize || convertFormat !== "opus"} onChange={(event) => setConvertLufs(Number(event.target.value))} /></label>
                      <label className="field-check"><input type="checkbox" checked={convertCleanTags} onChange={(event) => setConvertCleanTags(event.target.checked)} />{t("convert.cleanTags")}</label>
                      <label className="field-check"><input type="checkbox" checked={convertCovers} onChange={(event) => setConvertCovers(event.target.checked)} />{t("convert.keepCovers")}</label>
                      <label className="field-check"><input type="checkbox" checked={Boolean(appSettings?.shutdown_on_finish)} disabled={!appSettings} onChange={(event) => void toggleShutdownOnFinish(event.target.checked)} />{t("convert.shutdownOnFinish")}</label>
                    </div>
                  </details>
                  <div className="inspector-divider" />
                  <label className="output-mode">{t("convert.outputMode")}<select value={sameFolder ? "adjacent" : "custom"} onChange={(event) => {
                    const nextSameFolder = event.target.value === "adjacent";
                    setSameFolder(nextSameFolder);
                    localStorage.setItem(sameFolderStorageKey, String(nextSameFolder));
                  }}>
                    <option value="adjacent">{t("convert.outputAdjacent")}</option><option value="custom">{t("convert.outputCustom")}</option>
                  </select></label>
                  {!sameFolder && <PathField label={t("convert.outputFolderLabel")} value={outputFolder} placeholder={t("convert.outputFolderPlaceholder")} validation={pathValidation.output} picker="folder" onChange={(value) => {
                    setOutputFolder(value);
                    localStorage.setItem(outputStorageKey, value);
                  }} onBlur={() => void validateField("output", outputFolder)} onChooseFolder={() => void chooseFolder("output")} />}
                  <p className="output-preview" title={outputPreview}>{t("convert.finalPath")} <code>{outputPreview}</code></p>
                  <label className="filename-control">{t("convert.template")}<input value={convertTemplate} onChange={(event) => setConvertTemplate(event.target.value)} placeholder="{artist} - {title}" /></label>
                </div>, inspectorTarget)}
                {opusSourceCount > 0 && (
                  <p className="convert-hint">
                    {opusSourceCount === 1
                      ? t("convert.opusHintOne")
                      : t("convert.opusHintMany", { count: opusSourceCount }, opusSourceCount)}
                  </p>
                )}
                <div className="convert-footer">
                  <span>{queueText} {t("convert.queueRemember")}</span>
                  {activeJob && (
                    <button className="button-secondary" onClick={() => void cancelConversion()}>
                      <Trash2 size={15} /> {t("convert.cancel")}
                    </button>
                  )}
                </div>
                {conversionReport && (
                  <div className={`conversion-report ${conversionReport.failed > 0 ? "has-errors" : conversionReport.converted > 0 ? "" : "is-info"}`} role="status">
                    <div className="conversion-report-head">
                      <strong>{t("convert.report.converted", { count: conversionReport.converted }, conversionReport.converted)}</strong>
                      <span>{t("convert.report.skipped", { count: conversionReport.skipped }, conversionReport.skipped)}</span>
                      <span className={conversionReport.failed > 0 ? "conversion-failed" : ""}>
                        {t("convert.report.failed", { count: conversionReport.failed }, conversionReport.failed)}
                      </span>
                      {conversionReport.converted > 0 && conversionReport.sourceBytes > 0 && (
                        <span className="conversion-savings" title={t("convert.report.savingsTitle")}>
                          {t("convert.report.before", { size: formatBytes(conversionReport.sourceBytes) })}
                          {" · "}{t("convert.report.after", { size: formatBytes(conversionReport.outputBytes) })}
                          {" · "}{t("convert.report.saving", {
                            size: formatBytes(Math.max(0, conversionReport.sourceBytes - conversionReport.outputBytes)),
                          })}
                          {" "}{t("convert.report.percent", {
                            percent: formatNumber(
                              (Math.max(0, conversionReport.sourceBytes - conversionReport.outputBytes) / conversionReport.sourceBytes) * 100,
                              { maximumFractionDigits: 1 },
                            ),
                          })}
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
                                <strong className={group.failed ? "conversion-failed" : ""}>
                                  {t("convert.report.files", { count: group.items.length }, group.items.length)}
                                </strong>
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
                  <button className="result-link" title={conversionReport.resultFolder} onClick={() => void invoke("show_in_explorer", { path: conversionReport.resultFolder }).catch((error: unknown) => announce("error", errorText(error)))}>
                    <FolderOpen size={16} /> {t("convert.openOutput")}
                  </button>
                )}
                {!conversionReport?.resultFolder && resultPath && (
                  <button className="result-link" onClick={() => void invoke("show_in_explorer", { path: resultPath }).catch((error: unknown) => announce("error", errorText(error)))}>
                    <FolderOpen size={16} /> {t("convert.showResult")}
                  </button>
                )}
              </div>
            ) : section === "settings" ? (
              <SettingsPanel onNotice={announce} onSettingsSaved={applySettings} onCheckUpdates={() => checkForUpdates(true)} />
            ) : (
              <FeatureWorkbench
                section={section}
                paths={selection.paths}
                settings={appSettings}
                inspectorTarget={inspectorTarget}
                paletteRef={workbenchPalette}
                onUndoAvailabilityChange={setUndoAvailable}
                onNotice={announce}
              />
            )}
          </div>
        </div>
        <aside className="inspector" aria-label={t("inspector.title")} aria-hidden={!inspectorOpen}>
          <div className="inspector-heading">
            <div><span className="eyebrow">{t("inspector.title")}</span><h2>{t(sectionLabels[section])}</h2></div>
            <button className="icon-button" onClick={() => setInspectorOpen(false)} aria-label={t("nav.inspector")}><X size={16} /></button>
          </div>
          <p className="inspector-description">{t(sectionDescriptions[section])}</p>
          <div className="inspector-content" ref={setInspectorTarget} />
        </aside>
        </div>
      </section>

      <TaskBar onPrimary={() => void convert()} canConvert={convertSources.length > 0 && !activeJob} />

      {shutdownSeconds !== null && (
        <div className="shutdown-banner" role="status">
          <Power size={16} />
          <span>{t("convert.shutdownBanner", { seconds: shutdownSeconds })}</span>
          <button className="button-secondary" onClick={() => void cancelScheduledShutdown()}>
            {t("convert.shutdownCancel")}
          </button>
        </div>
      )}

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

      {dragging && (
        <div className="drag-overlay">
          <div className="drag-card">
            <FileAudio2 size={28} />
            <strong>{t("selection.dragTitle")}</strong>
            <span>{t("selection.dragSubtitle")}</span>
          </div>
        </div>
      )}

      {commandOpen && (
          <div className="command-overlay" onMouseDown={(event) => { if (event.target === event.currentTarget) setCommandOpen(false); }}>
            <div className="command-palette">
              <label>
                <Search size={17} />
                <input
                  ref={commandInput}
                  value={commandQuery}
                  onChange={(event) => { setCommandQuery(event.target.value); setCommandIndex(0); }}
                  onKeyDown={(event) => {
                    if (event.key === "ArrowDown" && commandEntries.length) { event.preventDefault(); setCommandIndex((index) => (index + 1) % commandEntries.length); }
                    if (event.key === "ArrowUp" && commandEntries.length) { event.preventDefault(); setCommandIndex((index) => (index - 1 + commandEntries.length) % commandEntries.length); }
                    if (event.key === "Enter" && commandEntries[commandIndex]) { commandEntries[commandIndex].action(); setCommandOpen(false); }
                  }}
                  placeholder={t("command.placeholder")}
                />
              </label>
              <div className="command-results">
                {commandEntries.map((entry, index) => (
                  <button
                    className={index === commandIndex ? "active" : ""}
                    key={entry.id}
                    onMouseEnter={() => setCommandIndex(index)}
                    onClick={() => { entry.action(); setCommandOpen(false); }}
                  >
                    <span>{entry.label}</span><kbd>↵</kbd>
                  </button>
                ))}
                {commandEntries.length === 0 && <span className="command-empty">{t("command.empty")}</span>}
              </div>
              <footer>
                <span>{t("command.navigate")}</span>
                <span>{t("command.enter")}</span>
                <kbd>Esc</kbd>
              </footer>
            </div>
          </div>
      )}

      {showGuide && (
          <div className="guide-overlay">
            <section className="guide-card">
              <div className="guide-icon"><AudioLines size={22} /></div>
              <div className="eyebrow">{t("guide.eyebrow")}</div>
              <h2>{t("guide.title")}</h2>
              <ol>
                <li><strong>{t("guide.addLabel")}</strong> {t("guide.addText")}</li>
                <li><strong>{t("guide.analyzeLabel")}</strong> {t("guide.analyzeText")}</li>
                <li><strong>{t("guide.applyLabel")}</strong> {t("guide.applyText")}</li>
              </ol>
              <p>
                {t("guide.shortcutsPrefix")} <kbd>Ctrl K</kbd> {t("guide.shortcutsPalette")}{" "}
                <kbd>Ctrl 1–8</kbd> {t("guide.shortcutsSections")}{" "}
                <kbd>Ctrl ,</kbd> {t("guide.shortcutsSettings")}{" "}
                <kbd>Ctrl O</kbd> {t("guide.shortcutsFiles")}
              </p>
              <button className="button-primary" onClick={() => { localStorage.setItem(onboardingStorageKey, "true"); setShowGuide(false); }}>
                {t("guide.start")}
              </button>
            </section>
          </div>
      )}

      {notice && (
          <div
            className={`toast toast-${notice.kind}`}
            role={notice.kind === "error" ? "alert" : "status"}
          >
            {notice.text}
            {notice.undo && (
              <button className="toast-action" onClick={() => void undoLastOperation()}>
                <RotateCcw size={14} /> {t("topbar.undo")}
              </button>
            )}
          </div>
      )}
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
  const { t, formatNumber } = useI18n();
  const name = track.title || track.path;
  return (
    <tr>
      <td>
        <input
          type="checkbox"
          checked={selected}
          onChange={(event) => onToggle(track.path, event.target.checked)}
          aria-label={t("table.selectTrack", { name })}
        />
      </td>
      <td>
        <div className="track-cell" title={track.path}>
          <div className="track-art"><AudioLines size={15} /></div>
          <div>
            <strong>{track.title || t("track.unknownTitle")}</strong>
            <small>{track.artist || t("track.unknownArtist")}</small>
          </div>
        </div>
      </td>
      <td>{track.artist || "—"}</td>
      <td>{track.album || "—"}</td>
      <td><span className={`cover-pill ${track.has_cover ? "yes" : ""}`}>{track.has_cover ? t("table.yes") : t("table.no")}</span></td>
      <td>{track.bitrate_kbps ? `${formatNumber(track.bitrate_kbps)} kbps` : "—"}</td>
      <td>{track.warning ? <span className="warning-dot" title={track.warning}>{t("table.warning")}</span> : "—"}</td>
      <td>
        <button
          className="table-action"
          title={t("table.showInExplorer")}
          aria-label={t("table.showTrack", { name })}
          onClick={() => onShow(track.path)}
        >
          <FolderOpen size={15} />
        </button>
      </td>
    </tr>
  );
});

function TaskBar({ onPrimary, canConvert }: { onPrimary: () => void; canConvert: boolean }) {
  const { t, formatNumber, formatBytes, formatDuration } = useI18n();
  const [task, setTask] = useState<TaskEvent | null>(null);
  const [visible, setVisible] = useState(false);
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

  const running = Boolean(visible && task && task.stage === "running");
  const percent = running && task ? Math.max(0, Math.min(100, task.percent)) : 0;
  const taskName = running && task ? t(task.task) : t("transport.ready");

  return (
    <div className={`transport-bar ${running ? "is-running" : ""}`} role="status" aria-live="polite">
      <div className="transport-main">
        <div className="transport-job"><AudioLines size={17} /><strong>{taskName}</strong></div>
        <div className="transport-metrics">
          {running && task ? <span>{formatNumber(task.done)} / {formatNumber(task.total)} · {formatNumber(Math.round(percent))}%</span> : <span>OpusMate</span>}
          {running && task ? <span>{task.speedPerSecond > 0 ? `${formatBytes(task.speedPerSecond)}/s` : "—"}</span> : null}
          {running && task ? <span>{task.etaSeconds !== null ? t("task.remaining", { duration: formatDuration(task.etaSeconds) }) : t("task.calculating")}</span> : null}
        </div>
        <button className="button-primary transport-primary" onClick={onPrimary} disabled={!canConvert || running} aria-busy={running}>
          {running ? t("convert.converting") : t("convert.start")}
        </button>
        {running && task ? (
          <button className="button-secondary transport-cancel" disabled={cancelling} onClick={() => {
            setCancelling(true);
            void invoke("cancel_operation", { jobId: task.jobId }).catch(() => setCancelling(false));
          }}>
            <X size={14} /> {cancelling ? t("task.cancelling") : t("task.cancel")}
          </button>
        ) : null}
      </div>
      <div className="transport-track" role="progressbar" aria-valuemin={0} aria-valuemax={100} aria-valuenow={percent}>
        <i style={{ width: `${percent}%` }} />
      </div>
    </div>
  );
}

function StatCard({ label, value, meta }: { label: string; value: string | number; meta: string }) {
  return <article className="stat-card"><span>{label}</span><strong>{value}</strong><small>{meta}</small></article>;
}

export default App;

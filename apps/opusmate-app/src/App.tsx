import { getCurrentWebview } from "@tauri-apps/api/webview";
import { invoke, isTauri } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { open, save } from "@tauri-apps/plugin-dialog";
import { isPermissionGranted, requestPermission, sendNotification } from "@tauri-apps/plugin-notification";
import { relaunch } from "@tauri-apps/plugin-process";
import { check, type Update } from "@tauri-apps/plugin-updater";
import { createPortal } from "react-dom";
import {
  AudioLines,
  AudioWaveform,
  ChartNoAxesCombined,
  AlignJustify,
  ChevronDown,
  Check,
  Disc3,
  FileAudio2,
  FileDown,
  FolderOpen,
  History,
  Image,
  Library,
  ListMusic,
  Music2,
  Power,
  Radio,
  Sun,
  Moon,
  Monitor,
  Pause,
  Play,
  RotateCcw,
  Search,
  Settings2,
  Shield,
  Tags,
  X,
} from "lucide-react";
import { lazy, memo, Suspense, useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";
import { PathField, SelectionPanel, type SelectionSummary } from "./components/SelectionControls";
import { AccessibleSelect } from "./components/AccessibleSelect";
import type { WorkbenchPalette } from "./components/FeatureWorkbench";
import type { AppSettings } from "./components/SettingsPanel";
import { UpdateNotice } from "./components/UpdateNotice";
import { isMessage, useI18n, type Message } from "./i18n";
import { applyTheme, systemThemeMedia } from "./theme";

const FeatureWorkbench = lazy(() => import("./components/FeatureWorkbench").then((module) => ({ default: module.FeatureWorkbench })));
const FilenamePresets = lazy(() => import("./components/FilenamePresets").then((module) => ({ default: module.FilenamePresets })));
const ConversionPresets = lazy(() => import("./components/ConversionPresets").then((module) => ({ default: module.ConversionPresets })));
const SettingsPanel = lazy(() => import("./components/SettingsPanel").then((module) => ({ default: module.SettingsPanel })));

type Section =
  | "convert"
  | "normalize"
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

interface UndoHistoryItem {
  id: number;
  operation: string;
  created_unix_ms: number;
  reversible: boolean;
  file_count: number;
  paths: string[];
}

interface LibraryStats {
  total: number;
  total_bytes: number;
  pending: number;
  converted: number;
}

interface LibrarySavings {
  original_bytes: number;
  converted_bytes: number;
  saved_bytes: number;
  reduction_percent: number | null;
  tracks: number;
}

interface WatchCandidateEvent {
  watcherId: string;
  path: string;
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
  items: { source: string; status: string; reason?: string }[];
}

interface QueueResult {
  items: {
    source: string;
    destination: string;
    status: string;
    warnings?: Message[];
    warning?: string | Message | null;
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

interface PendingConversionQueue {
  sources: string[];
  completedSources: string[];
}

const sections: { id: Section; labelKey: string; icon: typeof AudioLines }[] = [
  { id: "convert", labelKey: "nav.convert", icon: AudioLines },
  { id: "normalize", labelKey: "nav.normalize", icon: AudioWaveform },
  { id: "compare", labelKey: "nav.compare", icon: ChartNoAxesCombined },
  { id: "library", labelKey: "nav.library", icon: Library },
  { id: "watermarks", labelKey: "nav.watermarks", icon: Shield },
  { id: "metadata", labelKey: "nav.metadata", icon: Tags },
  { id: "covers", labelKey: "nav.covers", icon: Image },
  { id: "duplicates", labelKey: "nav.duplicates", icon: Disc3 },
  { id: "settings", labelKey: "nav.settings", icon: Settings2 },
];

const sectionLabels = Object.fromEntries(sections.map(({ id, labelKey }) => [id, labelKey])) as Record<
  Section,
  string
>;
const workSections = sections.filter(({ id }) => ["convert", "normalize", "compare", "library"].includes(id));
const sidebarToolGroups: { labelKey: string; icon: typeof Tags; items: { section: Section; operation: string; labelKey: string; icon: typeof Tags }[] }[] = [
  { labelKey: "nav.group.online", icon: Music2, items: [
    { section: "metadata", operation: "lyrics-search", labelKey: "nav.lyrics", icon: Music2 },
    { section: "covers", operation: "covers-fetch", labelKey: "nav.coversOnline", icon: Search },
  ] },
  { labelKey: "nav.group.metadata", icon: Tags, items: [
    { section: "metadata", operation: "metadata-edit", labelKey: "tools.edit", icon: Tags },
    { section: "metadata", operation: "metadata-normalize", labelKey: "tools.normalizeText", icon: Tags },
    { section: "metadata", operation: "metadata-autofill", labelKey: "tools.autofill", icon: Tags },
    { section: "metadata", operation: "metadata-incomplete", labelKey: "tools.incomplete", icon: Tags },
    { section: "metadata", operation: "metadata-prune", labelKey: "tools.prune", icon: Tags },
    { section: "metadata", operation: "metadata-rename", labelKey: "tools.rename", icon: Tags },
  ] },
  { labelKey: "nav.group.covers", icon: Image, items: [
    { section: "covers", operation: "covers-missing", labelKey: "tools.coversMissing", icon: Image },
    { section: "covers", operation: "covers-embed", labelKey: "tools.coversEmbed", icon: Image },
    { section: "covers", operation: "covers-extract", labelKey: "tools.coversExtract", icon: Image },
    { section: "covers", operation: "covers-remove", labelKey: "tools.coversRemove", icon: Image },
    { section: "covers", operation: "covers-resize", labelKey: "tools.coversResize", icon: Image },
  ] },
  { labelKey: "nav.group.organize", icon: ListMusic, items: [
    { section: "watermarks", operation: "watermarks", labelKey: "tools.watermarks", icon: Shield },
    { section: "duplicates", operation: "duplicates", labelKey: "tools.duplicates", icon: Disc3 },
    { section: "library", operation: "organize", labelKey: "tools.organize", icon: FolderOpen },
    { section: "library", operation: "playlist", labelKey: "tools.playlist", icon: ListMusic },
    { section: "library", operation: "cue", labelKey: "tools.cue", icon: AudioLines },
    { section: "library", operation: "corrupt", labelKey: "tools.corrupt", icon: Shield },
    { section: "library", operation: "fake-lossless", labelKey: "tools.fakeLossless", icon: AudioWaveform },
    { section: "library", operation: "report", labelKey: "tools.report", icon: FileDown },
  ] },
];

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
const preserveSubfoldersStorageKey = "opusmate.preserveOutputStructure";
const filenameTemplateStorageKey = "opusmate.filenameTemplate";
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

function startupFolders(primary: string): string[] {
  const candidates: Array<{ path: string; key: string }> = [];
  const seen = new Set<string>();
  for (const path of [primary, ...storedFolders()]) {
    const folder = path.trim();
    const key = folder.replaceAll("/", "\\").replace(/\\+$/, "").toLocaleLowerCase();
    if (!folder || seen.has(key)) continue;
    seen.add(key);
    candidates.push({ path: folder, key });
  }
  return candidates
    .filter(({ key }, index) => !candidates.some((candidate, otherIndex) =>
      index !== otherIndex && key.startsWith(`${candidate.key}\\`),
    ))
    .slice(0, 8)
    .map(({ path }) => path);
}

function parentPath(path: string): string {
  const index = Math.max(path.lastIndexOf("\\"), path.lastIndexOf("/"));
  return index > 0 ? path.slice(0, index) : path.slice(0, Math.max(index + 1, 0));
}

function fileName(path: string): string {
  const index = Math.max(path.lastIndexOf("\\"), path.lastIndexOf("/"));
  return path.slice(index + 1);
}

function templatePreview(template: string, sourcePath: string, examples: Record<string, string>): string {
  if (template === "{original}") {
    const name = fileName(sourcePath);
    const extension = name.lastIndexOf(".");
    return extension > 0 ? name.slice(0, extension) : name;
  }
  return template
    .replace(/\{([a-z_]+)(?::([^{}]+))?\}/g, (_match, field: string, spec?: string) => {
      const value = examples[field];
      if (value === undefined) return `{${field}}`;
      if (field !== "track" || !spec) return value;
      const number = Number(value.trim().split("/")[0]);
      const width = Math.min(150, Number.parseInt(spec.trim().replace(/d$/, ""), 10) || 0);
      return Number.isInteger(number) && width > 0 ? String(number).padStart(width, "0") : value;
    })
    .replace(/[\\/:*?"<>|]/g, "-")
    .trim() || examples.file;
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
  const { t, translateMessage, formatNumber, formatBytes, formatDate, locale, setPreference } = useI18n();
  const [section, setSection] = useState<Section>("library");
  const [selectedToolOperation, setSelectedToolOperation] = useState<string | null>(null);
  const [expandedToolGroup, setExpandedToolGroup] = useState("nav.group.online");
  const [indicatorY, setIndicatorY] = useState(0);
  const [windowVisible, setWindowVisible] = useState(() => document.visibilityState === "visible");
  const sidebarRef = useRef<HTMLElement>(null);
  const [controlsTarget, setControlsTarget] = useState<HTMLDivElement | null>(null);
  const [folder, setFolder] = useState(() => localStorage.getItem(sourceFolderStorageKey) ?? "");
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
  const [libraryReportFormat, setLibraryReportFormat] = useState("html");
  const [exportingLibrary, setExportingLibrary] = useState(false);
  const [librarySavings, setLibrarySavings] = useState<LibrarySavings | null>(null);
  const [watchEnabled, setWatchEnabled] = useState(false);
  const [watchStatus, setWatchStatus] = useState("");
  const [notice, setNotice] = useState<Notice | null>(null);
  const [commandOpen, setCommandOpen] = useState(false);
  const [commandQuery, setCommandQuery] = useState("");
  const [commandIndex, setCommandIndex] = useState(0);
  const commandTrigger = useRef<HTMLButtonElement>(null);
  const commandWasOpen = useRef(false);
  const [undoAvailable, setUndoAvailable] = useState(false);
  const [historyOpen, setHistoryOpen] = useState(false);
  const [historyItems, setHistoryItems] = useState<UndoHistoryItem[]>([]);
  const [historyBusy, setHistoryBusy] = useState(false);
  const [showGuide, setShowGuide] = useState(localStorage.getItem(onboardingStorageKey) !== "true");
  const [busy, setBusy] = useState(false);
  const [convertSource, setConvertSource] = useState("");
  const [outputFolder, setOutputFolder] = useState(localStorage.getItem(outputStorageKey) ?? "");
  const [sameFolder, setSameFolder] = useState(localStorage.getItem(sameFolderStorageKey) !== "false");
  const [preserveSubfolders, setPreserveSubfolders] = useState(localStorage.getItem(preserveSubfoldersStorageKey) === "true");
  const [syncOnlyNew, setSyncOnlyNew] = useState(false);
  const [convertFormat, setConvertFormat] = useState("opus");
  const [bitrate, setBitrate] = useState("128");
  const [customBitrate, setCustomBitrate] = useState(160);
  const [convertNormalize, setConvertNormalize] = useState(true);
  const [convertCleanTags, setConvertCleanTags] = useState(true);
  const [convertCovers, setConvertCovers] = useState(true);
  const [convertLufs, setConvertLufs] = useState(-18);
  const savedFilenameTemplate = useRef(localStorage.getItem(filenameTemplateStorageKey));
  const [convertTemplate, setConvertTemplate] = useState(() => savedFilenameTemplate.current ?? "{artist} - {title}");
  const [resolvedOutputPreview, setResolvedOutputPreview] = useState("");
  const customTemplate = useRef(savedFilenameTemplate.current && savedFilenameTemplate.current !== "{original}" ? savedFilenameTemplate.current : "{artist} - {title}");
  const outputPreviewRequest = useRef(0);
  const [activeJob, setActiveJob] = useState("");
  const [pendingQueue, setPendingQueue] = useState<PendingConversionQueue | null>(null);
  const activeJobRef = useRef(activeJob);
  activeJobRef.current = activeJob;
  const [shutdownSeconds, setShutdownSeconds] = useState<number | null>(null);
  const [appSettings, setAppSettings] = useState<AppSettings | null>(null);
  const [portable, setPortable] = useState(false);
  const [pendingUpdate, setPendingUpdate] = useState<Update | null>(null);
  const [updateVisible, setUpdateVisible] = useState(false);
  const [updateDownloading, setUpdateDownloading] = useState(false);
  const [updateProgress, setUpdateProgress] = useState(0);
  const [database, setDatabase] = useState("");
  const [cacheDirectory, setCacheDirectory] = useState("");
  const [libraryReady, setLibraryReady] = useState(false);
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
  const watchProcessed = useRef(new Set<string>());
  const watchPolling = useRef(false);
  const commandInput = useRef<HTMLInputElement>(null);
  const libraryScroll = useRef<HTMLDivElement>(null);
  const pageScroll = useRef<HTMLDivElement>(null);
  const startupPathsRequest = useRef<Promise<string[]> | null>(null);
  const startupPathsApplied = useRef(false);
  const startupLibraryScanStarted = useRef(false);
  const startupFolderList = useRef<string[] | null>(null);
  if (startupFolderList.current === null) startupFolderList.current = startupFolders(folder);
  const workbenchPalette = useRef<WorkbenchPalette | null>(null);
  const previewSourcePath = selection.paths[0] ?? convertSource.trim();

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
    const savedTemplate = savedFilenameTemplate.current ?? settings.filename_template;
    const template = savedTemplate || "{artist} - {title}";
    setConvertTemplate(template);
    if (template !== "{original}") customTemplate.current = template;
    setPreference(settings.language);
  }, [setPreference]);

  // El tema `system` sigue al sistema operativo en vivo; `light` y `dark`
  // aplican el valor fijo guardado en Ajustes.
  useEffect(() => {
    if (!isTauri()) return;
    void invoke<UndoHistoryItem[]>("get_operation_history").then((history) => {
      setHistoryItems(history);
      setUndoAvailable(history.some((entry) => entry.reversible));
    }).catch(() => undefined);
  }, []);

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

  useLayoutEffect(() => {
    const sidebar = sidebarRef.current;
    if (!sidebar) return;
    const measure = () => {
      const active = sidebar.querySelector<HTMLElement>(".nav-item.active");
      if (!active) return;
      const sidebarBounds = sidebar.getBoundingClientRect();
      const activeBounds = active.getBoundingClientRect();
      setIndicatorY(activeBounds.top - sidebarBounds.top + (activeBounds.height - 28) / 2);
    };
    measure();
    const observer = new ResizeObserver(measure);
    observer.observe(sidebar);
    window.addEventListener("resize", measure);
    return () => { observer.disconnect(); window.removeEventListener("resize", measure); };
  }, [section, selectedToolOperation]);

  useEffect(() => {
    const updateVisibility = () => setWindowVisible(document.visibilityState === "visible");
    document.addEventListener("visibilitychange", updateVisibility);
    return () => document.removeEventListener("visibilitychange", updateVisibility);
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
    if (pageScroll.current) pageScroll.current.scrollTop = 0;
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
      const suppressZeroWarning = isMessage(payload.summary) && payload.summary.key === "analysis.corrupt" && Number(payload.summary.count ?? payload.summary.params?.count ?? 0) === 0;
      const summary = suppressZeroWarning ? "" : translateMessage(payload.summary);
      if (payload.stage === "finished") {
        if (payload.undoAvailable) setUndoAvailable(true);
        const seconds = formatNumber(payload.elapsedMs / 1000, {
          minimumFractionDigits: 1,
          maximumFractionDigits: 1,
        });
        const detail = summary
          || t("task.finishedFallback", { done: payload.done, total: payload.total }, payload.total);
        if (!suppressZeroWarning) announce(
          payload.notice === "info" ? "info" : "success",
          t("task.summarySuffix", { summary: detail, seconds }),
          Boolean(payload.undoAvailable),
        );
        if (!suppressZeroWarning && payload.task === "task.convert" && payload.elapsedMs >= longTaskNotificationMs) {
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

  useEffect(() => {
    if (!isTauri() || !previewSourcePath || (!sameFolder && !outputFolder.trim())) {
      setResolvedOutputPreview("");
      return;
    }
    const requestId = ++outputPreviewRequest.current;
    let active = true;
    setResolvedOutputPreview("");
    const timer = window.setTimeout(() => {
      void invoke<string>("preview_conversion_destination", {
        source: previewSourcePath,
        sourcePaths: selection.paths.length > 0 ? selection.paths : [previewSourcePath],
        sourceDirectories: selection.selected_directories,
        outputDirectory: outputFolder,
        sameFolder,
        preserveSubfolders,
        syncOnlyNew,
        format: convertFormat,
        filenameTemplate: convertTemplate,
        cleanTags: convertCleanTags,
      })
        .then((path) => {
          if (active && requestId === outputPreviewRequest.current) setResolvedOutputPreview(path);
        })
        .catch(() => {
          if (active && requestId === outputPreviewRequest.current) setResolvedOutputPreview("");
        });
    }, 140);
    return () => {
      active = false;
      window.clearTimeout(timer);
    };
  }, [convertCleanTags, convertFormat, convertTemplate, outputFolder, previewSourcePath, preserveSubfolders, sameFolder, selection.paths, selection.selected_directories, syncOnlyNew]);

  useEffect(() => {
    localStorage.setItem(filenameTemplateStorageKey, convertTemplate);
    if (convertTemplate !== "{original}") customTemplate.current = convertTemplate;
  }, [convertTemplate]);

  // Rutas de datos: `./data` en modo portátil o AppData en instalación normal.
  useEffect(() => {
    if (!isTauri()) return;
    let active = true;
    void invoke<AppPaths>("app_paths")
      .then(async (paths) => {
        // Inicializa el esquema antes de publicar la ruta: así la primera carga
        // de pistas y el escaneo de inicio no compiten con la apertura inicial.
        try {
          const nextStats = await invoke<LibraryStats>("get_library_stats", { database: paths.database });
          const nextSavings = await invoke<LibrarySavings>("get_library_savings", { database: paths.database });
          if (active) {
            setStats(nextStats);
            setLibrarySavings(nextSavings);
          }
        } catch {
          if (active) {
            setStats(null);
            setLibrarySavings(null);
          }
        }
        if (active) {
          setDatabase(paths.database);
          setCacheDirectory(paths.cacheDir);
          setPortable(paths.portable);
          void invoke<PendingConversionQueue | null>("get_pending_conversion_queue")
            .then((queue) => { if (active) setPendingQueue(queue); })
            .catch(() => {});
        }
      })
      .catch((error: unknown) => announce("error", t("notice.dataFolderError", { detail: errorText(error) })));
    return () => {
      active = false;
    };
  }, [announce]);

  // Reindexa carpetas recientes en serie al abrir. Cada escaneo es incremental
  // y purga solo su raíz si está disponible; una unidad desconectada se conserva.
  useEffect(() => {
    if (!isTauri() || !database || startupLibraryScanStarted.current) return;
    startupLibraryScanStarted.current = true;
    const roots = startupFolderList.current ?? [];
    if (roots.length === 0) {
      setLibraryReady(true);
      return;
    }
    setBusy(true);
    void (async () => {
      for (const root of roots) {
        try {
          const validation = await invoke<PathValidation>("validate_manual_path", { path: root });
          if (!validation.exists || !validation.is_directory) continue;
          await invoke<ScanSummary>("scan_music_library", {
            jobId: crypto.randomUUID(),
            folder: root,
            database,
          });
        } catch {
          // Una carpeta ausente o desconectada no invalida las demás.
        }
      }
      try {
        const nextStats = await invoke<LibraryStats>("get_library_stats", { database });
        const nextSavings = await invoke<LibrarySavings>("get_library_savings", { database });
        setStats(nextStats);
        setLibrarySavings(nextSavings);
      } catch {
        setStats(null);
        setLibrarySavings(null);
      } finally {
        setLibraryReady(true);
        setBusy(false);
      }
    })();
  }, [database]);

  useEffect(() => {
    if (!watchEnabled) {
      setWatchStatus("");
      return;
    }
    const root = folder.trim();
    if (!root || !isTauri()) {
      setWatchEnabled(false);
      announce("error", t("notice.watchFolderRequired"));
      return;
    }
    if (!sameFolder && !outputFolder.trim()) {
      setWatchEnabled(false);
      announce("error", t("notice.outputRequired"));
      return;
    }
    watchProcessed.current.clear();
    let active = true;
    let unlistenCandidate: (() => void) | undefined;
    let unlistenError: (() => void) | undefined;
    let queue: string[] = [];
    let running = false;
    let waitingForAppJob = false;
    const watcherId = crypto.randomUUID();
    const processQueue = async () => {
      if (!active || running || queue.length === 0) return;
      if (activeJobRef.current) {
        window.setTimeout(() => void processQueue(), 1000);
        return;
      }
      running = true;
      watchPolling.current = true;
      try {
        while (active && queue.length > 0) {
          if (activeJobRef.current) {
            waitingForAppJob = true;
            window.setTimeout(() => { waitingForAppJob = false; void processQueue(); }, 1000);
            return;
          }
          const source = queue.shift()!;
          setWatchStatus(t("watch.converting", { count: 1 }, 1));
          const result = await invoke<QueueResult>("convert_queue", {
            jobId: crypto.randomUUID(),
            options: {
              sources: [source],
              sourceDirectories: [root],
              outputDirectory: outputFolder,
              sameFolder,
              preserveSubfolders,
              syncOnlyNew,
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
          if (!active) return;
          result.items.forEach((item) => watchProcessed.current.add(item.destination.toLocaleLowerCase()));
          setWatchStatus(t("watch.completed", { count: result.converted ?? 0 }, result.converted ?? 0));
          setUndoAvailable((available) => available || result.items.some((item) => item.status === "converted"));
        }
      } catch (error) {
        if (active) setWatchStatus(t("watch.error", { detail: errorText(error) }));
      } finally {
        watchPolling.current = false;
        running = false;
        if (active && queue.length > 0 && !waitingForAppJob) void processQueue();
      }
    };
    void Promise.all([
      listen<WatchCandidateEvent>("watch-candidate", (event) => {
        if (!active || event.payload.watcherId !== watcherId) return;
        const key = event.payload.path.toLocaleLowerCase();
        if (watchProcessed.current.has(key)) return;
        watchProcessed.current.add(key);
        queue.push(event.payload.path);
        void processQueue();
      }),
      listen<{ watcherId: string; detail: string }>("watch-error", (event) => {
        if (active && event.payload.watcherId === watcherId) setWatchStatus(t("watch.error", { detail: event.payload.detail }));
      }),
    ]).then(async ([candidate, failure]) => {
      if (!active) {
        candidate();
        failure();
        return;
      }
      unlistenCandidate = candidate;
      unlistenError = failure;
      try {
        await invoke("start_watch_folder", { watcherId, folder: root });
        if (active) setWatchStatus(t("watch.ready"));
        else void invoke("stop_watch_folder", { watcherId }).catch(() => {});
      } catch (error) {
        if (active) {
          setWatchStatus(t("watch.error", { detail: errorText(error) }));
          setWatchEnabled(false);
        }
      }
    }).catch((error: unknown) => {
      if (active) {
        setWatchStatus(t("watch.error", { detail: errorText(error) }));
        setWatchEnabled(false);
      }
    });
    return () => {
      active = false;
      unlistenCandidate?.();
      unlistenError?.();
      void invoke("stop_watch_folder", { watcherId }).catch(() => {});
      watchProcessed.current.clear();
    };
  }, [appSettings?.ffmpeg_path, bitrate, convertCleanTags, convertCovers, convertFormat, convertLufs, convertNormalize, convertTemplate, customBitrate, errorText, folder, outputFolder, preserveSubfolders, sameFolder, t, watchEnabled]);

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
      } else if ((event.ctrlKey || event.metaKey) && /^[1-9]$/.test(event.key)) {
        event.preventDefault();
        setSection(sections[Number(event.key) - 1].id);
      }
    }
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, []);

  useEffect(() => {
    if (commandOpen) {
      commandWasOpen.current = true;
      const timer = window.setTimeout(() => commandInput.current?.focus(), 0);
      return () => window.clearTimeout(timer);
    }
    if (commandWasOpen.current) {
      commandWasOpen.current = false;
      window.requestAnimationFrame(() => commandTrigger.current?.focus());
    }
  }, [commandOpen]);

  useEffect(() => {
    if (!database || !libraryReady) return;
    const timer = window.setTimeout(() => void loadTrackPage(search, 0, false), 220);
    return () => window.clearTimeout(timer);
  }, [database, libraryReady, loadTrackPage, search]);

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
      rememberFolder(folder.trim());
      const nextStats = await invoke<LibraryStats>("get_library_stats", { database });
      const nextSavings = await invoke<LibrarySavings>("get_library_savings", { database });
      setStats(nextStats);
      setLibrarySavings(nextSavings);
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

  async function exportLibraryReport() {
    if (!database) {
      announce("info", t("notice.dataPreparing"));
      return;
    }
    setExportingLibrary(true);
    try {
      const extension = libraryReportFormat;
      const output = await save({
        title: t("library.exportReport"),
        filters: [{ name: t("library.reportName"), extensions: [extension] }],
      });
      if (!output) return;
      const report = await invoke<{ path: string; records: number }>("export_library_report_command", {
        database,
        output,
        format: libraryReportFormat,
      });
      announce("success", t("notice.libraryReportDone", { count: report.records }, report.records));
    } catch (error) {
      announce("error", t("notice.libraryReportError", { detail: errorText(error) }));
    } finally {
      setExportingLibrary(false);
    }
  }

  async function convert(sourcesOverride?: string[]) {
    if (watchPolling.current) {
      announce("info", t("watch.busy"));
      return;
    }
    const sources = sourcesOverride ?? (selection.paths.length > 0
      ? selection.paths
      : convertSource.trim() ? [convertSource.trim()] : []);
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
          sourceDirectories: sourcesOverride ? [] : selection.selected_directories,
          outputDirectory: outputFolder,
          sameFolder,
          preserveSubfolders,
          syncOnlyNew,
          format: convertFormat,
          quality: bitrate === "custom" ? String(customBitrate) : bitrate,
          targetLufs: convertLufs,
          ffmpeg: appSettings?.ffmpeg_path ?? null,
          normalize: convertNormalize,
          cleanTags: convertCleanTags,
          copyCovers: convertCovers,
          filenameTemplate: convertTemplate.trim(),
          simulateOnly: appSettings?.simulate_only ?? false,
        },
      });
      result.items.forEach((item) => watchProcessed.current.add(item.destination.toLocaleLowerCase()));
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
              ? isMessage(item.warning) ? translateMessage(item.warning) : item.warning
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
        items: result.items.map((item) => ({ source: item.source, status: item.status, reason: issues.find((issue) => issue.source === item.source)?.reason })),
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
      if (isTauri()) {
        void invoke<PendingConversionQueue | null>("get_pending_conversion_queue")
          .then(setPendingQueue)
          .catch(() => {});
      }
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

  async function resumePendingQueue() {
    const jobId = crypto.randomUUID();
    setActiveJob(jobId);
    try {
      const result = await invoke<QueueResult>("resume_pending_conversion", { jobId });
      const firstOutput = result.items.find((item) => item.status === "converted")?.destination;
      if (firstOutput) setResultPath(firstOutput);
      const pending = await invoke<PendingConversionQueue | null>("get_pending_conversion_queue");
      setPendingQueue(pending);
      announce(result.failed ? "info" : "success", t("queue.resumeSummary", { converted: result.converted ?? 0, failed: result.failed ?? 0 }));
    } catch (error) {
      announce("error", t("notice.convertError", { detail: errorText(error) }));
    } finally {
      setActiveJob("");
    }
  }

  async function undoLastOperation() {
    try {
      await invoke("undo_last_operation");
      const history = await invoke<UndoHistoryItem[]>("get_operation_history");
      setHistoryItems(history);
      setUndoAvailable(history.some((entry) => entry.reversible));
      announce("success", t("notice.undoDone"));
    } catch (error) {
      announce("error", t("notice.undoError", { detail: errorText(error) }));
    }
  }

  async function openOperationHistory() {
    setHistoryOpen(true);
    setHistoryBusy(true);
    try {
      const history = await invoke<UndoHistoryItem[]>("get_operation_history");
      setHistoryItems(history);
      setUndoAvailable(history.some((entry) => entry.reversible));
    } catch (error) {
      announce("error", t("notice.historyError", { detail: errorText(error) }));
    } finally {
      setHistoryBusy(false);
    }
  }

  function historyOperationLabel(operation: string) {
    const labels: Record<string, string> = {
      convert: "nav.convert",
      compare: "tools.compare",
      watermarks: "tools.watermarks",
      "metadata-normalize": "tools.normalizeText",
      "metadata-incomplete": "tools.incomplete",
      "metadata-prune": "tools.prune",
      "metadata-autofill": "tools.autofill",
      "metadata-rename": "tools.rename",
      "metadata-edit": "tools.edit",
      duplicates: "tools.duplicates",
      "covers-missing": "tools.coversMissing",
      "covers-remove": "tools.coversRemove",
      "covers-extract": "tools.coversExtract",
      "covers-fetch": "tools.coversFetch",
      "covers-embed": "tools.coversEmbed",
      "covers-resize": "tools.coversResize",
      organize: "tools.organize",
      playlist: "tools.playlist",
      cue: "tools.cue",
      corrupt: "tools.corrupt",
      "fake-lossless": "tools.fakeLossless",
      "normalize-r128": "nav.normalize",
      report: "tools.report",
    };
    const key = labels[operation];
    return key ? t(key) : operation;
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
  const outputExampleName = `${templatePreview(convertTemplate.trim() || "{artist} - {title}", convertSources[0] ?? "file.mp3", {
    artist: t("convert.preview.artist"), artist_full: t("convert.preview.artist"), albumartist: t("convert.preview.artist"), primary_artist: t("convert.preview.artist"),
    title: t("convert.preview.title"), album: t("convert.preview.album"), track: t("convert.preview.track"), disc: "1", year: "2024", genre: t("convert.preview.genre"), featuring: t("convert.preview.featuring"), file: t("convert.preview.file"),
  })}.${outputExtension}`;
  const fallbackOutputPreview = convertSources.length > 0
    ? sameFolder
      ? `${parentDir(convertSources[0])}\\opus\\${outputExampleName}`
      : `${outputFolder.trim() || "…"}\\${outputExampleName}`
    : sameFolder
      ? t("convert.eachFile", { name: outputExampleName })
      : outputFolder.trim()
        ? `${outputFolder.trim()}\\${outputExampleName}`
        : t("convert.chooseOutputHint");
  const outputPreview = resolvedOutputPreview || fallbackOutputPreview;
  const loadedMeta = `${t("library.loaded", { count: filteredTracks.length }, filteredTracks.length)}${
    stats ? t("library.totalSuffix", { count: stats.total }, stats.total) : ""
  }${loadingTracks ? t("library.loading") : ""}${
    selectedTrackPaths.length
      ? t("library.selectedSuffix", { count: selectedTrackPaths.length }, selectedTrackPaths.length)
      : ""
  }`;
  const shellTheme = appSettings?.theme ?? document.documentElement.dataset.themePreference ?? "system";
  const activeToolNavigation = sidebarToolGroups.flatMap((group) => group.items).find((item) => item.section === section && item.operation === selectedToolOperation);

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
    <main className={`app-shell ${convertSources.length > 0 || activeJob ? "has-transport" : ""}`} data-window-visible={windowVisible}>
      <aside className="sidebar" ref={sidebarRef}>
        <span className="active-rail-indicator" style={{ transform: `translateY(${indicatorY}px)` }} aria-hidden="true" />
        <div className="brand">
          <div className="brand-mark"><AudioLines size={21} /></div>
          <div><strong>{t("app.brand")}</strong></div>
        </div>
        <nav aria-label={t("nav.aria")}>
          <div className="nav-group">
            <div className="side-label">{t("nav.group.work")}</div>
            {workSections.map(({ id, icon: Icon }) => (
              <button className={`nav-item ${section === id && !activeToolNavigation ? "active" : ""}`} data-section={id} key={id} onClick={() => { setSection(id); setSelectedToolOperation(null); }} title={t(sectionLabels[id])} aria-current={section === id && !activeToolNavigation ? "page" : undefined}>
                <Icon size={20} strokeWidth={1.75} /><span>{t(sectionLabels[id])}</span>
                {id === "library" && stats?.total ? <span className="nav-count">{formatNumber(stats.total)}</span> : null}
              </button>
            ))}
          </div>
          {sidebarToolGroups.map((group) => (
            <details className="sidebar-tool-group" key={group.labelKey} open={expandedToolGroup === group.labelKey}>
              <summary className="side-label" onClick={(event) => { event.preventDefault(); setExpandedToolGroup((current) => current === group.labelKey ? "" : group.labelKey); }} title={t(group.labelKey)}>
                <group.icon size={16} aria-hidden="true" /><span>{t(group.labelKey)}</span>
              </summary>
              <div className="sidebar-tool-items">
                {group.items.map(({ section: targetSection, operation, labelKey, icon: Icon }) => {
                  const active = section === targetSection && selectedToolOperation === operation;
                  return <button className={`nav-item nav-tool-item ${active ? "active" : ""}`} key={operation} onClick={() => {
                    setSection(targetSection);
                    setSelectedToolOperation(operation);
                    setExpandedToolGroup(group.labelKey);
                  }} title={t(labelKey)} aria-current={active ? "page" : undefined}>
                    <Icon size={18} strokeWidth={1.8} /><span>{t(labelKey)}</span>
                    {(operation === "lyrics-search" || operation === "covers-fetch") && <span className="nav-online-mark">{t("nav.online")}</span>}
                  </button>;
                })}
              </div>
            </details>
          ))}
        </nav>
        <div className="sidebar-bottom">
          <button className={`nav-item ${section === "settings" ? "active" : ""}`} onClick={() => { setSection("settings"); setSelectedToolOperation(null); }} title={t("nav.settings")} aria-current={section === "settings" ? "page" : undefined}>
            <Settings2 size={20} strokeWidth={1.75} /><span>{t("nav.settings")}</span>
          </button>
        </div>
      </aside>

      <section className="workspace">
        <header className="topbar">
          <button ref={commandTrigger} className="command-shortcut command-trigger" onClick={() => { setCommandQuery(""); setCommandIndex(0); setCommandOpen(true); }}><Search size={16} /><span>{t("command.placeholder")}</span><kbd>Ctrl K</kbd></button>
          <div className="topbar-actions">
            <button className="icon-button history-trigger" onClick={() => void openOperationHistory()} aria-label={t("history.open")} title={t("history.open")}><History size={17} />{undoAvailable && <i aria-hidden="true" />}</button>
            <div className="theme-switch" role="group" aria-label={t("settings.theme")}>
              {([ ["light", Sun], ["dark", Moon], ["system", Monitor] ] as const).map(([theme, ThemeIcon]) => <button key={theme} className={shellTheme === theme ? "active" : ""} onClick={() => changeShellTheme(theme)} title={t(`settings.theme.${theme}`)} aria-label={t(`settings.theme.${theme}`)} aria-pressed={shellTheme === theme}><ThemeIcon size={17} /></button>)}
            </div>
            {convertSources.length > 0 && <span className="selection-badge"><FileAudio2 size={15} /> {t("topbar.files", { count: convertSources.length }, convertSources.length)}</span>}
          </div>
        </header>

        <div className="shell-content" data-section={section}>
        <div className="page" ref={pageScroll}>
          {pendingQueue && section === "convert" && <div className="pending-queue-banner" role="status">
            <span>{t("queue.pending", { count: pendingQueue.sources.length - pendingQueue.completedSources.length })}</span>
            <button className="button-secondary" type="button" disabled={Boolean(activeJob)} onClick={() => void resumePendingQueue()}>{t("queue.resume")}</button>
            <button className="icon-button" type="button" aria-label={t("queue.dismiss")} onClick={() => {
              void invoke("discard_pending_conversion_queue").then(() => setPendingQueue(null)).catch((error: unknown) => announce("error", errorText(error)));
            }}><X size={15} /></button>
          </div>}
          <div className="stage" data-section={section}
            key={section}
          >
            <div className="page-heading">
                <h1>{activeToolNavigation ? t(activeToolNavigation.labelKey) : t(sectionLabels[section])}</h1>
              <div className="page-heading-actions">
                {undoAvailable && <button className="button-secondary" onClick={() => void undoLastOperation()} title={t("topbar.undoTitle")}><RotateCcw size={15} />{t("topbar.undo")}</button>}
              </div>
            </div>

            {section !== "library" && section !== "settings" && (
              <SelectionPanel
                summary={selection}
                recentFolders={recentFolders}
                busy={selectionBusy}
                variant={section === "convert" ? "convert" : "default"}
                dragging={dragging}
                onChooseFiles={() => void chooseFiles(true)}
                onChooseFolder={() => void chooseFolder("source")}
                onSelectRecent={(path) => void selectRecent(path)}
                onClear={clearSelection}
                manualPath={section === "convert" ? convertSource : undefined}
                onManualPathChange={section === "convert" ? setConvertSource : undefined}
                onManualPathBlur={section === "convert" ? () => void validateField("convertSource", convertSource) : undefined}
                converting={Boolean(activeJob)}
                conversionItems={conversionReport?.items ?? []}
              />
            )}

            {section === "convert" && (
              <section className="convert-station" aria-label={t("convert.setup")}>
                <div className="convert-station-head">
                  <div><span className="eyebrow">{t("convert.setupEyebrow")}</span><h2>{t("convert.setup")}</h2></div>
                  <span className="convert-station-format">{convertFormat.toUpperCase()}</span>
                </div>
                <div className="convert-station-presets" role="group" aria-label={t("convert.quality")}>
                  {([ ["voice", 64], ["music", 128], ["high", 192], ["transparent", 256] ] as const).map(([preset, rate]) => (
                    <button className={bitrate === String(rate) ? "active" : ""} type="button" key={preset} aria-pressed={bitrate === String(rate)} onClick={() => setBitrate(String(rate))}>
                      <span>{t(`convert.quality.${preset}`)}</span><strong>{rate}<small> kbps</small></strong><em>{t(`convert.qualityHint.${preset}`)}</em>
                    </button>
                  ))}
                </div>
                <div className="convert-station-summary">
                  <div className="convert-output-destination">
                    <span>{t("convert.outputMode")}</span>
                    <strong>{sameFolder ? t("convert.outputAdjacent") : outputFolder.trim() || t("convert.chooseOutputHint")}</strong>
                    {(convertSources.length > 0 || outputFolder.trim()) && <code title={outputPreview}>{outputPreview}</code>}
                  </div>
                  <div className="convert-output-name"><span>{t("convert.nameMode")}</span><strong title={outputExampleName}>{outputExampleName}</strong></div>
                  <button className="button-secondary" type="button" onClick={() => controlsTarget?.scrollIntoView({ behavior: "smooth", block: "center" })}><Settings2 size={15} />{t("convert.moreOptions")}</button>
                </div>
              </section>
            )}

            <div className="inline-options-host" ref={setControlsTarget} />
            {section === "library" && (selectedToolOperation || selectedTrackPaths.length > 0) && <Suspense fallback={null}>
              <FeatureWorkbench
                section="library"
                selectedOperation={selectedToolOperation ?? undefined}
                paths={selectedTrackPaths.length ? selectedTrackPaths : selection.paths}
                settings={appSettings}
                controlsTarget={controlsTarget}
                paletteRef={workbenchPalette}
                onUndoAvailabilityChange={setUndoAvailable}
                onNotice={announce}
              />
            </Suspense>}

            {section === "library" ? (
              <>
                <div className="library-import">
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
                    value={stats && stats.total > 0 ? stats.total : "—"}
                    count={stats && stats.total > 0 ? stats.total : undefined}
                    featured
                  />
                  <StatCard
                    label={t("stat.converted")}
                    value={stats && stats.total > 0 ? stats.converted : "—"}
                    count={stats && stats.total > 0 ? stats.converted : undefined}
                    hint={t("library.stat.convertedHint")}
                  />
                  <StatCard
                    label={t("stat.pending")}
                    value={stats && stats.total > 0 ? stats.pending : "—"}
                    count={stats && stats.total > 0 ? stats.pending : undefined}
                    hint={t("library.stat.pendingHint")}
                  />
                  <StatCard
                    label={t("stat.size")}
                    value={stats && stats.total > 0 ? formatBytes(stats.total_bytes) : "—"}
                  />
                  <StatCard
                    label={t("stat.saved")}
                    value={librarySavings && librarySavings.tracks > 0 ? formatBytes(Math.max(0, librarySavings.saved_bytes)) : "—"}
                    hint={t("library.stat.savedHint")}
                  />
                </div>

                <div className="table-card">
                  <div className="table-heading">
                    <div>
                      <h2>{t("library.collection")}</h2>
                      <span>{loadedMeta}</span>
                    </div>
                    <div className="library-table-tools">
                      <div className="library-filter-chips" role="group" aria-label={t("library.filter")}>
                        {([
                          ["all", "library.filter.all"], ["cover", "library.filter.cover"], ["no-cover", "library.filter.noCover"],
                          ["warning", "library.filter.warning"], ["converted", "library.filter.converted"],
                        ] as const).map(([value, labelKey]) => <button key={value} type="button" className={libraryFilter === value ? "active" : ""} aria-pressed={libraryFilter === value} onClick={() => { setLibraryFilter(value); resetLibraryScroll(); }}>{t(labelKey)}</button>)}
                      </div>
                      <div className="library-table-actions">
                        <label className="library-report-format">{t("library.reportFormat")}<AccessibleSelect value={libraryReportFormat} onChange={setLibraryReportFormat} ariaLabel={t("library.reportFormat")} options={["html", "json", "csv"].map((format) => ({ value: format, label: format.toUpperCase() }))} /></label>
                        <button className="button-secondary library-export-button" type="button" onClick={() => void exportLibraryReport()} disabled={exportingLibrary || !stats || !isTauri()} aria-busy={exportingLibrary}>
                          {exportingLibrary ? <span className="button-spinner" aria-hidden="true" /> : <FileDown size={16} />}{t("library.exportReport")}
                        </button>
                      </div>
                    </div>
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
                      {search && <button className="search-clear" type="button" onClick={() => { setSearch(""); resetLibraryScroll(); }} aria-label={t("library.clearSearch")} title={t("library.clearSearch")}><X size={15} /></button>}
                    </label>
                    <button className="density-toggle icon-button" type="button" onClick={() => setLibraryDensity((value) => value === "compact" ? "comfortable" : "compact")} aria-label={libraryDensity === "compact" ? t("library.densityComfortable") : t("library.densityCompact")} title={libraryDensity === "compact" ? t("library.densityComfortable") : t("library.densityCompact")} aria-pressed={libraryDensity === "comfortable"}>
                      <AlignJustify size={16} />
                    </button>
                  </div>
                  <div
                    className={`table-scroll library-table-scroll density-${libraryDensity}`}
                    ref={libraryScroll}
                    onScroll={(event) => {
                      const table = event.currentTarget;
                      setTableScrollTop(table.scrollTop);
                      if (table.scrollTop + table.clientHeight >= table.scrollHeight - 180) loadMoreTracks();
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
                      <div className="empty-state" role={loadingTracks ? "status" : undefined}>
                        {loadingTracks ? <span className="button-spinner" aria-hidden="true" /> : <Library size={26} />}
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
              </>
            ) : section === "convert" ? (
              <div className="convert-panel">
                {controlsTarget && createPortal(<div className="convert-options-panel">
                  <button className="convert-quick-mode" type="button" onClick={() => {
                    setConvertFormat("opus");
                    setBitrate("128");
                    setConvertNormalize(false);
                    setConvertCleanTags(false);
                    setConvertCovers(true);
                    if (convertTemplate !== "{original}") customTemplate.current = convertTemplate;
                    setConvertTemplate("{original}");
                  }}>
                    <span>{t("convert.quickOpus")}</span>
                    <small>{t("convert.quickOpusHint")}</small>
                  </button>
                  <Suspense fallback={null}><ConversionPresets
                    value={{
                      format: convertFormat,
                      bitrate,
                      customBitrate,
                      normalize: convertNormalize,
                      cleanTags: convertCleanTags,
                      copyCovers: convertCovers,
                      targetLufs: convertLufs,
                      filenameTemplate: convertTemplate,
                      sameFolder,
                      outputFolder,
                      preserveSubfolders,
                      syncOnlyNew,
                    }}
                    onApply={(profile) => {
                      setConvertFormat(profile.format);
                      setBitrate(profile.bitrate);
                      setCustomBitrate(profile.customBitrate);
                      setConvertNormalize(profile.normalize);
                      setConvertCleanTags(profile.cleanTags);
                      setConvertCovers(profile.copyCovers);
                      setConvertLufs(profile.targetLufs);
                      customTemplate.current = profile.filenameTemplate === "{original}" ? customTemplate.current : profile.filenameTemplate;
                      setConvertTemplate(profile.filenameTemplate);
                      setSameFolder(profile.sameFolder);
                      setOutputFolder(profile.outputFolder);
                      setPreserveSubfolders(profile.preserveSubfolders);
                      setSyncOnlyNew(profile.syncOnlyNew);
                      localStorage.setItem(sameFolderStorageKey, String(profile.sameFolder));
                      localStorage.setItem(outputStorageKey, profile.outputFolder);
                      localStorage.setItem(preserveSubfoldersStorageKey, String(profile.preserveSubfolders));
                    }}
                  /></Suspense>
                  <details className="advanced-options">
                      <summary><span><strong>{t("convert.advanced")}</strong><small>{t("convert.advancedHint")}</small></span><ChevronDown size={15} aria-hidden="true" /></summary>
                    <div className="advanced-content">
                      <label>{t("convert.format")}<AccessibleSelect value={convertFormat} onChange={setConvertFormat} ariaLabel={t("convert.format")} options={["opus", "mp3", "aac", "flac"].map((value) => ({ value, label: value.toUpperCase() }))} /></label>
                      <label>{t("convert.quality")}<AccessibleSelect value={bitrate} onChange={setBitrate} ariaLabel={t("convert.quality")} options={[{ value: "auto", label: t("convert.qualityAuto") }, ...[64, 96, 128, 160, 192, 256].map((rate) => ({ value: String(rate), label: `${rate} kbps` })), { value: "custom", label: t("convert.qualityCustom") }]} /></label>
                      {bitrate === "custom" && <label>{t("convert.customBitrate")}<input type="number" min={64} max={256} step={1} value={customBitrate} onChange={(event) => setCustomBitrate(Number(event.target.value))} /></label>}
                      <label className="field-check"><input type="checkbox" checked={convertNormalize} disabled={convertFormat !== "opus"} onChange={(event) => setConvertNormalize(event.target.checked)} />{t("convert.normalize")}{convertFormat !== "opus" ? t("convert.opusOnly") : ""}</label>
                      <label>{t("convert.lufs")}<input type="number" min={-30} max={-5} step={1} value={convertLufs} disabled={!convertNormalize || convertFormat !== "opus"} onChange={(event) => setConvertLufs(Number(event.target.value))} /></label>
                      <label className="field-check"><input type="checkbox" checked={convertCleanTags} onChange={(event) => setConvertCleanTags(event.target.checked)} />{t("convert.cleanTags")}</label>
                      <label className="field-check"><input type="checkbox" checked={convertCovers} onChange={(event) => setConvertCovers(event.target.checked)} />{t("convert.keepCovers")}</label>
                      <label className="field-check"><input type="checkbox" checked={Boolean(appSettings?.shutdown_on_finish)} disabled={!appSettings} onChange={(event) => void toggleShutdownOnFinish(event.target.checked)} />{t("convert.shutdownOnFinish")}</label>
                    </div>
                  </details>
                  <div className="convert-output-group" role="group" aria-label={t("convert.outputMode")}>
                  <label className="output-mode">{t("convert.outputMode")}<AccessibleSelect value={sameFolder ? "adjacent" : "custom"} onChange={(value) => {
                    const nextSameFolder = value === "adjacent";
                    setSameFolder(nextSameFolder);
                    localStorage.setItem(sameFolderStorageKey, String(nextSameFolder));
                  }} ariaLabel={t("convert.outputMode")} title={sameFolder ? t("convert.outputAdjacentFull") : t("convert.outputCustom")} options={[{ value: "adjacent", label: t("convert.outputAdjacent") }, { value: "custom", label: t("convert.outputCustom") }]} />
                    </label>
                  {!sameFolder && <PathField label={t("convert.outputFolderLabel")} value={outputFolder} placeholder={t("convert.outputFolderPlaceholder")} validation={pathValidation.output} picker="folder" onChange={(value) => {
                    setOutputFolder(value);
                    localStorage.setItem(outputStorageKey, value);
                  }} onBlur={() => void validateField("output", outputFolder)} onChooseFolder={() => void chooseFolder("output")} />}
                  {!sameFolder && <div className="output-structure-option"><label className="field-check"><input type="checkbox" checked={preserveSubfolders} onChange={(event) => {
                    setPreserveSubfolders(event.target.checked);
                    localStorage.setItem(preserveSubfoldersStorageKey, String(event.target.checked));
                  }} />{t("convert.preserveSubfolders")}</label><p>{t("convert.preserveSubfoldersHint")}</p></div>}
                  <div className="output-structure-option"><label className="field-check"><input type="checkbox" checked={syncOnlyNew} onChange={(event) => setSyncOnlyNew(event.target.checked)} />{t("convert.syncOnlyNew")}</label><p>{t("convert.syncOnlyNewHint")}</p></div>
                  <label className="filename-control">{t("convert.nameMode")}<AccessibleSelect value={convertTemplate === "{original}" ? "original" : "template"} onChange={(value) => {
                    if (value === "original") {
                      if (convertTemplate !== "{original}") customTemplate.current = convertTemplate;
                      setConvertTemplate("{original}");
                    } else {
                      setConvertTemplate(customTemplate.current || "{artist} - {title}");
                    }
                  }} ariaLabel={t("convert.nameMode")} options={[{ value: "original", label: t("convert.nameOriginal") }, { value: "template", label: t("convert.nameTemplate") }]} />
                    {convertTemplate !== "{original}" && <input value={convertTemplate} onChange={(event) => { customTemplate.current = event.target.value; setConvertTemplate(event.target.value); }} placeholder="{artist} - {title}" />}
                  </label>
                  {convertTemplate !== "{original}" && <p className="template-help">{t("convert.templateHelp")}</p>}
                  {convertTemplate !== "{original}" && <Suspense fallback={null}><FilenamePresets value={convertTemplate} onChange={(template) => { customTemplate.current = template; setConvertTemplate(template); }} /></Suspense>}
                  </div>
                </div>, controlsTarget)}
                {opusSourceCount > 0 && (
                  <p className="convert-hint">
                    {opusSourceCount === 1
                      ? t("convert.opusHintOne")
                      : t("convert.opusHintMany", { count: opusSourceCount }, opusSourceCount)}
                  </p>
                )}
                <section className={`watch-panel${watchEnabled ? " is-active" : ""}`} aria-label={t("watch.title")}>
                  <div className="watch-panel-copy">
                    <strong><Radio size={15} aria-hidden="true" />{t("watch.title")}</strong>
                    <p>{t("watch.description")}</p>
                    <span>{folder.trim() || t("watch.noFolder")}</span>
                    {watchStatus && <small role="status">{watchStatus}</small>}
                  </div>
                  <button className={watchEnabled ? "button-secondary" : "button-primary"} type="button" aria-pressed={watchEnabled} disabled={!folder.trim() || !isTauri()} onClick={() => setWatchEnabled((enabled) => !enabled)}>
                    {watchEnabled ? t("watch.stop") : t("watch.start")}
                  </button>
                </section>
                {conversionReport && (
                  <div className={`conversion-report ${conversionReport.failed > 0 ? "has-errors" : conversionReport.converted > 0 ? "" : "is-info"}`} role="status">
                    <div className="conversion-result-hero">
                      {conversionReport.converted > 0 && conversionReport.sourceBytes > 0 ? <SavingsPercent value={(Math.max(0, conversionReport.sourceBytes - conversionReport.outputBytes) / conversionReport.sourceBytes) * 100} /> : <strong>{t("convert.report.converted", { count: conversionReport.converted }, conversionReport.converted)}</strong>}
                      {conversionReport.converted > 0 && conversionReport.sourceBytes > 0 && <span>{formatBytes(conversionReport.sourceBytes)} <b>→</b> {formatBytes(conversionReport.outputBytes)}</span>}
                    </div>
                    {conversionReport.converted > 0 && conversionReport.sourceBytes > 0 && <div className="conversion-size-bars" aria-hidden="true"><i style={{ transform: "scaleX(1)" }} /><i style={{ transform: `scaleX(${Math.min(1, conversionReport.outputBytes / conversionReport.sourceBytes)})` }} /></div>}
                    <div className="conversion-report-head">
                      <strong>{t("convert.report.converted", { count: conversionReport.converted }, conversionReport.converted)}</strong>
                      {conversionReport.skipped > 0 && <span>{t("convert.report.skipped", { count: conversionReport.skipped }, conversionReport.skipped)}</span>}
                      {conversionReport.failed > 0 && <span className="conversion-failed">{t("convert.report.failed", { count: conversionReport.failed }, conversionReport.failed)}</span>}
                      {conversionReport.failed > 0 && <button className="button-secondary" type="button" onClick={() => void convert(conversionReport.items.filter((item) => item.status === "error").map((item) => item.source))}>{t("convert.report.retryFailed")}</button>}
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
                  <div className="conversion-result-actions"><button className="button-secondary" title={conversionReport.resultFolder} onClick={() => void invoke("show_in_explorer", { path: conversionReport.resultFolder }).catch((error: unknown) => announce("error", errorText(error)))}><FolderOpen size={16} /> {t("convert.openOutput")}</button>{undoAvailable && <button className="button-secondary" onClick={() => void undoLastOperation()}><RotateCcw size={15} />{t("topbar.undo")}</button>}</div>
                )}
                {!conversionReport?.resultFolder && resultPath && (
                  <button className="result-link" onClick={() => void invoke("show_in_explorer", { path: resultPath }).catch((error: unknown) => announce("error", errorText(error)))}>
                    <FolderOpen size={16} /> {t("convert.showResult")}
                  </button>
                )}
              </div>
            ) : section === "settings" ? (
              <Suspense fallback={null}><SettingsPanel onNotice={announce} onSettingsSaved={(settings) => {
                savedFilenameTemplate.current = settings.filename_template;
                localStorage.setItem(filenameTemplateStorageKey, settings.filename_template);
                applySettings(settings);
              }} onCheckUpdates={() => checkForUpdates(true)} /></Suspense>
            ) : (
              <Suspense fallback={null}><FeatureWorkbench
                section={section}
                selectedOperation={activeToolNavigation?.operation}
                paths={selection.paths}
                cacheDirectory={cacheDirectory}
                settings={appSettings}
                controlsTarget={controlsTarget}
                paletteRef={workbenchPalette}
                onUndoAvailabilityChange={setUndoAvailable}
                onNotice={announce}
              /></Suspense>
            )}
          </div>
        </div>
        </div>
      </section>

      {section !== "normalize" && <TaskBar onPrimary={() => void convert()} canConvert={convertSources.length > 0 && !activeJob} queueCount={convertSources.length} queueBytes={selection.total_bytes} resultVisible={section === "convert" && Boolean(conversionReport || resultPath)} failureCount={conversionReport?.failed ?? 0} onViewResults={() => { setSection("convert"); pageScroll.current?.scrollTo({ top: 0 }); }} outputPath={conversionReport?.resultFolder || resultPath} canUndo={undoAvailable} onOpenOutput={() => { const path = conversionReport?.resultFolder || resultPath; if (path) void invoke("show_in_explorer", { path }).catch((error: unknown) => announce("error", errorText(error))); }} onUndo={() => void undoLastOperation()} />}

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
              <h2>{t("guide.title")}</h2>
              <ol>
                <li><strong>{t("guide.addLabel")}</strong> {t("guide.addText")}</li>
                <li><strong>{t("guide.analyzeLabel")}</strong> {t("guide.analyzeText")}</li>
                <li><strong>{t("guide.applyLabel")}</strong> {t("guide.applyText")}</li>
              </ol>
              <p>
                {t("guide.shortcutsPrefix")} <kbd>Ctrl K</kbd> {t("guide.shortcutsPalette")}{" "}
                <kbd>Ctrl 1–9</kbd> {t("guide.shortcutsSections")}{" "}
                <kbd>Ctrl ,</kbd> {t("guide.shortcutsSettings")}{" "}
                <kbd>Ctrl O</kbd> {t("guide.shortcutsFiles")}
              </p>
              <button className="button-primary" onClick={() => { localStorage.setItem(onboardingStorageKey, "true"); setShowGuide(false); }}>
                {t("guide.start")}
              </button>
            </section>
          </div>
      )}

      {historyOpen && (
        <div className="guide-overlay history-overlay" onMouseDown={(event) => { if (event.target === event.currentTarget) setHistoryOpen(false); }}>
          <section className="history-card" role="dialog" aria-modal="true" aria-labelledby="history-title">
            <header><div><h2 id="history-title">{t("history.title")}</h2><p>{t("history.description")}</p></div><button className="icon-button" onClick={() => setHistoryOpen(false)} aria-label={t("history.close")}><X size={17} /></button></header>
            {historyBusy ? <p className="history-empty" role="status">{t("history.loading")}</p> : historyItems.length === 0 ? <p className="history-empty">{t("history.empty")}</p> : (
              <ol className="history-list">
                {[...historyItems].reverse().map((entry, index) => (
                  <li key={entry.id}>
                    <div className="history-entry-copy"><strong>{historyOperationLabel(entry.operation)}</strong><time dateTime={new Date(entry.created_unix_ms).toISOString()}>{formatDate(entry.created_unix_ms, { dateStyle: "medium", timeStyle: "short" })}</time><span>{entry.file_count} {t("history.files")}</span></div>
                    {index === 0 && entry.reversible && <button className="button-secondary" onClick={() => void undoLastOperation()}><RotateCcw size={14} />{t("history.undoLatest")}</button>}
                    {entry.reversible && <details className="history-file-undo">
                      <summary>{t("history.undoSelected", { count: entry.paths.length }, entry.paths.length)}</summary>
                      <div>{entry.paths.map((path) => <button className="button-secondary" key={path} title={path} onClick={() => {
                        void invoke("undo_history_file", { id: entry.id, path }).then(() => openOperationHistory()).catch((error: unknown) => announce("error", t("notice.undoError", { detail: errorText(error) })));
                      }}><RotateCcw size={13} />{t("history.undoFile", { name: fileName(path) })}</button>)}</div>
                    </details>}
                  </li>
                ))}
              </ol>
            )}
          </section>
        </div>
      )}

      {notice && (
          <div
            className={`toast toast-${notice.kind}`}
            role={notice.kind === "error" ? "alert" : "status"}
          >
            <span className="toast-mark" aria-hidden="true">{notice.kind === "success" ? <Check size={16} /> : notice.kind === "error" ? <X size={16} /> : <i />}</span>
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
    <tr className={selected ? "library-row-selected" : undefined}>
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

function TaskBar({ onPrimary, canConvert, queueCount, queueBytes, resultVisible, failureCount, onViewResults, outputPath, canUndo, onOpenOutput, onUndo }: { onPrimary: () => void; canConvert: boolean; queueCount: number; queueBytes: number; resultVisible: boolean; failureCount: number; onViewResults: () => void; outputPath: string; canUndo: boolean; onOpenOutput: () => void; onUndo: () => void }) {
  const { t, translateMessage, formatNumber, formatBytes, formatDuration } = useI18n();
  const [task, setTask] = useState<TaskEvent | null>(null);
  const [visible, setVisible] = useState(false);
  const [cancelling, setCancelling] = useState(false);
  const [paused, setPaused] = useState(false);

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
        setPaused(false);
        setVisible(payload.stage === "finished" || payload.stage === "error");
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

  useEffect(() => {
    if (!isTauri()) return;
    let active = true;
    let stop: (() => void) | undefined;
    void listen<{ jobId: string; paused: boolean }>("task-control", (event) => {
      if (active && event.payload.jobId === task?.jobId) setPaused(event.payload.paused);
    }).then((unlisten) => {
      if (active) stop = unlisten;
      else unlisten();
    }).catch(() => {});
    return () => { active = false; stop?.(); };
  }, [task?.jobId]);

  // Evita parpadeos en tareas muy cortas.
  useEffect(() => {
    if (task?.stage === "finished" || task?.stage === "error") {
      if (task.stage === "finished" && resultVisible) { setVisible(false); return; }
      const timer = window.setTimeout(() => setVisible(false), 5000);
      return () => window.clearTimeout(timer);
    }
    if (!task || task.stage !== "running") {
      setVisible(false);
      return;
    }
    const timer = window.setTimeout(() => setVisible(true), 300);
    return () => window.clearTimeout(timer);
  }, [task?.jobId, task?.stage, resultVisible]);

  const running = Boolean(visible && task && task.stage === "running");
  const finished = Boolean(visible && task?.stage === "finished" && !resultVisible);
  const errored = Boolean(visible && !resultVisible && (task?.stage === "error" || (task?.stage === "finished" && failureCount > 0)));
  const percent = running && task ? Math.max(0, Math.min(100, task.percent)) : 0;
  const taskSummary = task && isMessage(task.summary)
    ? translateMessage(task.summary)
    : typeof task?.summary === "string" ? task.summary : null;
  if (!running && !finished && !errored && queueCount === 0) return null;

  return (
    <div className={`transport-bar ${running ? "is-running" : ""} ${finished ? "is-finished" : ""} ${errored ? "has-errors" : ""}`} role="status" aria-live="polite">
      <div className="transport-main">
        {running && task ? <>
          <div className={`transport-run${paused ? " is-paused" : ""}`}>
            <div className="transport-run-heading">
              <strong>{t(task.task)}</strong>
              <span className={`transport-state${paused ? " is-paused" : ""}`}>{paused ? t("task.paused") : t("task.running")}</span>
              {task.step && <span className="transport-stage">{t(task.step)}</span>}
            </div>
            {task.current && <span className="transport-file" title={task.current}>{task.current}</span>}
            <div className="transport-progress-row">
              <div className="transport-track" role="progressbar" aria-label={t("task.progress")} aria-valuemin={0} aria-valuemax={100} aria-valuenow={percent}><i style={{ transform: `scaleX(${percent / 100})` }} /></div>
              <strong className="transport-count">{formatNumber(task.done)} / {formatNumber(task.total)} <span>· {formatNumber(percent)}%</span></strong>
            </div>
            <div className="transport-run-meta">
              <span>{task.etaSeconds !== null ? t("task.remaining", { duration: formatDuration(task.etaSeconds) }) : t("task.calculating")}</span>
              {task.speedPerSecond > 0 && <span>{t("task.speed", { speed: formatNumber(task.speedPerSecond, { maximumFractionDigits: 1 }) })}</span>}
            </div>
          </div>
          {task.task === "task.convert" && <button className="button-secondary transport-cancel" onClick={() => {
            void invoke("set_operation_paused", { jobId: task.jobId, paused: !paused }).catch(() => {});
          }}>
            {paused ? <Play size={14} /> : <Pause size={14} />}{paused ? t("task.resume") : t("task.pause")}
          </button>}
          <button className="button-secondary transport-cancel" disabled={cancelling} onClick={() => {
            setCancelling(true);
            void invoke("cancel_operation", { jobId: task.jobId }).catch(() => setCancelling(false));
          }}>
            <X size={14} /> {cancelling ? t("task.cancelling") : t("task.cancel")}
          </button>
        </> : errored ? <>
          <div className="transport-result"><div className="transport-queue transport-finished"><X size={18} /><span>{failureCount > 0 ? t("convert.report.failed", { count: failureCount }, failureCount) : t("task.error")}</span></div>{taskSummary && <small>{taskSummary}</small>}</div>
          <button className="button-secondary" onClick={onViewResults}>{t("task.view")}</button>
        </> : finished ? <>
          <div className="transport-result transport-completion">
            <div className="transport-queue transport-finished"><Check size={18} /><span>{t("task.done")}</span></div>
            {task && task.total > 0 && <div className="transport-completion-meter" aria-label={`${t("task.progress")}: ${formatNumber(task.done)} / ${formatNumber(task.total)}`}>
              <i style={{ transform: `scaleX(${Math.max(0, Math.min(1, task.done / task.total))})` }} />
            </div>}
            {task && task.total > 0 && <small className="transport-completion-count">{formatNumber(task.done)} / {formatNumber(task.total)}</small>}
            {taskSummary && <small>{taskSummary}</small>}
          </div>
          <div className="transport-finished-actions">{outputPath && <button className="button-secondary" onClick={onOpenOutput}><FolderOpen size={15} />{t("convert.openOutput")}</button>}{canUndo && <button className="button-secondary" onClick={onUndo}><RotateCcw size={15} />{t("topbar.undo")}</button>}</div>
        </> : <>
          <div className="transport-result"><div className="transport-queue"><FileAudio2 size={17} />{t("topbar.files", { count: queueCount }, queueCount)}{queueBytes > 0 ? ` · ${formatBytes(queueBytes)}` : ""}</div><small>{t("task.ready")}</small></div>
          <button className="button-primary transport-primary" onClick={onPrimary} disabled={!canConvert} aria-busy={!canConvert} title={!canConvert ? t("convert.converting") : undefined}>{t("convert.start")}</button>
        </>}
      </div>
    </div>
  );
}

function SavingsPercent({ value }: { value: number }) {
  const { formatNumber } = useI18n();
  const [shown, setShown] = useState(0);
  useEffect(() => {
    const start = performance.now();
    const duration = window.matchMedia("(prefers-reduced-motion: reduce)").matches ? 0 : 560;
    let frame = 0;
    const tick = (now: number) => {
      const progress = duration === 0 ? 1 : Math.min(1, (now - start) / duration);
      setShown(value * progress);
      if (progress < 1) frame = requestAnimationFrame(tick);
    };
    frame = requestAnimationFrame(tick);
    return () => cancelAnimationFrame(frame);
  }, [value]);
  return <strong>−{formatNumber(shown, { maximumFractionDigits: 1 })}%</strong>;
}

function StatCard({ label, value, count, hint, featured = false }: { label: string; value: string | number; count?: number; hint?: string; featured?: boolean }) {
  const { formatNumber } = useI18n();
  const [shownCount, setShownCount] = useState<number | null>(0);
  const currentCount = useRef(0);
  useEffect(() => {
    if (count === undefined) { currentCount.current = 0; setShownCount(null); return; }
    const from = currentCount.current;
    const started = performance.now();
    const duration = window.matchMedia("(prefers-reduced-motion: reduce)").matches ? 0 : 480;
    let frame = 0;
    const tick = (now: number) => {
      const progress = duration === 0 ? 1 : Math.min(1, (now - started) / duration);
      const next = Math.round(from + (count - from) * progress);
      currentCount.current = next;
      setShownCount(next);
      if (progress < 1) frame = requestAnimationFrame(tick);
    };
    frame = requestAnimationFrame(tick);
    return () => cancelAnimationFrame(frame);
  }, [count]);
  return <article className={`stat-card${hint ? " has-hint" : ""}${featured ? " is-featured" : ""}`}><span>{label}</span><strong>{count === undefined ? value : formatNumber(shownCount ?? count)}</strong>{hint && <small>{hint}</small>}</article>;
}

export default App;

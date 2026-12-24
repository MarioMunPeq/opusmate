import { convertFileSrc, invoke, isTauri } from "@tauri-apps/api/core";
import { open, save } from "@tauri-apps/plugin-dialog";
import { createPortal } from "react-dom";
import { Check, FolderOpen, RotateCcw, WandSparkles } from "lucide-react";
import { useEffect, useMemo, useRef, useState, type MutableRefObject } from "react";
import { isMessage, useI18n, type I18nValue, type Message } from "../i18n";
import type { AppSettings } from "./SettingsPanel";
import { AccessibleSelect } from "./AccessibleSelect";

type SectionName = "compare" | "library" | "normalize" | "watermarks" | "metadata" | "covers" | "duplicates";
type OptionValue = string | boolean | number | string[];
type Options = Record<string, OptionValue>;

interface ToolChange {
  id: string;
  path: string;
  field: string;
  field_label: Message;
  before: string;
  before_display?: Message;
  after: string;
  after_display?: Message;
  detail: Message;
  selected: boolean;
  target?: string;
}

interface ToolAnalysis {
  operation: string;
  summary: Message;
  rows: ToolChange[];
  detail: Record<string, unknown> | null;
}

interface AudioVisuals {
  peaks: number[];
  spectrum: number[];
  duration_seconds: number;
  sample_rate: number;
}

function isCancellation(error: unknown) {
  if (isMessage(error)) return error.key === "error.cancelled";
  const text = String(error).toLowerCase();
  return text.includes("cancelada") || text.includes("cancelled") || text.includes("canceled");
}

export interface WorkbenchPalette {
  analyze: () => void;
  apply: () => void;
  canApply: boolean;
  labelKey: string;
}

interface FeatureWorkbenchProps {
  section: SectionName;
  selectedOperation?: string;
  paths: string[];
  cacheDirectory?: string;
  settings?: AppSettings | null;
  controlsTarget?: HTMLDivElement | null;
  paletteRef?: MutableRefObject<WorkbenchPalette | null>;
  onUndoAvailabilityChange?: (available: boolean) => void;
  onNotice: (kind: "success" | "error" | "info", text: string) => void;
}

const operations: Record<SectionName, { id: string; labelKey: string }[]> = {
  compare: [{ id: "compare", labelKey: "tools.compare" }],
  library: [
    { id: "corrupt", labelKey: "tools.corrupt" },
    { id: "fake-lossless", labelKey: "tools.fakeLossless" },
    { id: "playlist", labelKey: "tools.playlist" },
    { id: "organize", labelKey: "tools.organize" },
    { id: "cue", labelKey: "tools.cue" },
    { id: "report", labelKey: "tools.report" },
  ],
  normalize: [{ id: "normalize-r128", labelKey: "nav.normalize" }],
  watermarks: [{ id: "watermarks", labelKey: "tools.watermarks" }],
  metadata: [
    { id: "metadata-normalize", labelKey: "tools.normalizeText" },
    { id: "metadata-autofill", labelKey: "tools.autofill" },
    { id: "metadata-incomplete", labelKey: "tools.incomplete" },
    { id: "metadata-prune", labelKey: "tools.prune" },
    { id: "metadata-rename", labelKey: "tools.rename" },
    { id: "metadata-edit", labelKey: "tools.edit" },
    { id: "lyrics-search", labelKey: "tools.lyrics" },
  ],
  covers: [
    { id: "covers-missing", labelKey: "tools.coversMissing" },
    { id: "covers-remove", labelKey: "tools.coversRemove" },
    { id: "covers-extract", labelKey: "tools.coversExtract" },
    { id: "covers-fetch", labelKey: "tools.coversFetch" },
    { id: "covers-embed", labelKey: "tools.coversEmbed" },
    { id: "covers-resize", labelKey: "tools.coversResize" },
  ],
  duplicates: [{ id: "duplicates", labelKey: "tools.duplicates" }],
};

const fieldOptions = [
  ["artist", "field.artist"],
  ["albumartist", "field.albumArtist"],
  ["title", "field.title"],
  ["album", "field.album"],
  ["genre", "field.genre"],
  ["year", "field.year"],
  ["track", "field.track"],
  ["comment", "field.comment"],
] as const;

const defaultOptions: Options = {
  fields: ["artist", "title", "album", "genre"],
  includeFilenames: true,
  overwrite: false,
  template: "{artist} - {title}",
  mode: "hash",
  destination: "",
  outputDirectory: "",
  output: "",
  format: "opus",
  quality: "128",
  targetLufs: -18,
  targetTruePeakDb: -1,
  moveFiles: false,
  maxDimension: 1000,
};

const toolOptionsStorageKey = "opusmate.toolOptions";

/** Opciones iniciales de una herramienta con los valores de Ajustes como base. */
function baselineOptions(operation: string, settings?: AppSettings | null): Options {
  const options: Options = {
    ...defaultOptions,
    fields: [...(defaultOptions.fields as string[])],
  };
  if (operation === "metadata-prune") options.fields = [];
  if (operation === "metadata-normalize" || operation === "metadata-incomplete") {
    options.fields = ["artist", "title", "album", "genre"];
  }
  if (operation === "metadata-autofill") options.template = "{track:02} - {artist} - {title}";
  if (operation === "metadata-rename") options.template = "{artist} - {title}";
  if (operation === "report") options.format = "json";
  if (settings) {
    if (settings.output_directory) options.outputDirectory = settings.output_directory;
    if (settings.ffmpeg_path) options.ffmpeg = settings.ffmpeg_path;
    if (settings.rules_path) options.rules = settings.rules_path;
    options.targetLufs = settings.target_lufs;
  }
  return options;
}

function loadStoredToolOptions(): Record<string, Options> {
  try {
    const parsed: unknown = JSON.parse(localStorage.getItem(toolOptionsStorageKey) ?? "{}");
    if (!parsed || typeof parsed !== "object" || Array.isArray(parsed)) return {};
    const stored: Record<string, Options> = {};
    for (const [operation, value] of Object.entries(parsed as Record<string, unknown>)) {
      if (!value || typeof value !== "object" || Array.isArray(value)) continue;
      const options: Options = {};
      for (const [key, item] of Object.entries(value as Record<string, unknown>)) {
        if (typeof item === "string" || typeof item === "number" || typeof item === "boolean") {
          options[key] = item;
        } else if (Array.isArray(item) && item.every((entry) => typeof entry === "string")) {
          options[key] = item;
        }
      }
      if (Object.keys(options).length > 0) stored[operation] = options;
    }
    return stored;
  } catch {
    return {};
  }
}

function persistToolOptions(stored: Record<string, Options>) {
  try {
    localStorage.setItem(toolOptionsStorageKey, JSON.stringify(stored));
  } catch {
    // El almacenamiento local puede no estar disponible; la sesión sigue funcionando.
  }
}

const rowHeight = 62;
export function FeatureWorkbench({ section, selectedOperation, paths, cacheDirectory, settings, controlsTarget, paletteRef, onUndoAvailabilityChange, onNotice }: FeatureWorkbenchProps) {
  const { t, translateMessage } = useI18n();
  const [operation, setOperation] = useState(selectedOperation ?? operations[section][0].id);
  const [storedOptions, setStoredOptions] = useState<Record<string, Options>>(loadStoredToolOptions);
  const [analysis, setAnalysis] = useState<ToolAnalysis | null>(null);
  const [busy, setBusy] = useState(false);
  const [busyAction, setBusyAction] = useState<"analyze" | "apply" | null>(null);
  const [undoAvailable, setUndoAvailable] = useState(false);
  const [scrollTop, setScrollTop] = useState(0);
  const [showLocation, setShowLocation] = useState(false);
  const [viewportHeight, setViewportHeight] = useState(434);
  const previewTableRef = useRef<HTMLDivElement>(null);

  useEffect(() => {
    const next = selectedOperation && operations[section].some((item) => item.id === selectedOperation)
      ? selectedOperation
      : operations[section][0].id;
    setOperation(next);
    setAnalysis(null);
    setUndoAvailable(false);
  }, [section, selectedOperation]);

  useEffect(() => {
    const table = previewTableRef.current;
    const page = table?.closest<HTMLElement>(".page");
    if (!table || !page) return;
    const update = () => {
      setViewportHeight(page.clientHeight);
      const top = table.getBoundingClientRect().top - page.getBoundingClientRect().top + page.scrollTop;
      setScrollTop(Math.max(0, page.scrollTop - top));
    };
    update();
    page.addEventListener("scroll", update, { passive: true });
    const observer = new ResizeObserver(update);
    observer.observe(page);
    return () => { page.removeEventListener("scroll", update); observer.disconnect(); };
  }, [analysis]);

  const options = useMemo<Options>(() => ({
    ...baselineOptions(operation, settings),
    ...(storedOptions[operation] ?? {}),
  }), [operation, settings, storedOptions]);

  const selectedCount = analysis?.rows.filter((row) => row.selected).length ?? 0;
  const isReadOnly = operation === "compare" || operation === "metadata-incomplete" || operation === "fake-lossless";
  const virtualRows = useMemo(() => {
    const rows = analysis?.rows ?? [];
    const start = Math.min(rows.length, Math.floor(scrollTop / rowHeight));
    const visibleCount = Math.ceil(viewportHeight / rowHeight) + 2;
    return {
      start,
      end: Math.min(rows.length, start + visibleCount),
      rows: rows.slice(start, start + visibleCount),
      top: start * rowHeight,
      bottom: Math.max(0, (rows.length - Math.min(rows.length, start + visibleCount)) * rowHeight),
    };
  }, [analysis?.rows, scrollTop]);

  function setOption(key: string, value: OptionValue) {
    setStoredOptions((current) => {
      const next = {
        ...current,
        [operation]: { ...(current[operation] ?? {}), [key]: value },
      };
      persistToolOptions(next);
      return next;
    });
  }

  async function pickPath(key: string, extensions?: string[], directory = false) {
    if (!isTauri()) {
      onNotice("info", t("settings.desktopNotice"));
      return;
    }
    try {
      const selected = await open({
        multiple: false,
        directory,
        filters: extensions?.length ? [{ name: t("settings.compatibleFiles"), extensions }] : undefined,
      });
      if (typeof selected === "string") setOption(key, selected);
    } catch (error) {
      onNotice("error", t("notice.pickPathError", { detail: translateMessage(error) }));
    }
  }

  async function pickOutput(key: string, extension: string, label: string) {
    if (!isTauri()) {
      onNotice("info", t("notice.desktopOutput"));
      return;
    }
    try {
      const selected = await save({ filters: [{ name: label, extensions: [extension] }] });
      if (selected) setOption(key, selected);
    } catch (error) {
      onNotice("error", t("notice.pickOutputError", { detail: translateMessage(error) }));
    }
  }

  async function analyze() {
    if (!isTauri()) {
      onNotice("info", t("notice.desktopAnalysis"));
      return;
    }
    if (paths.length === 0 && !["cue", "covers-resize"].includes(operation)) {
      onNotice("error", t("notice.sourceRequired"));
      return;
    }
    setBusy(true);
    setBusyAction("analyze");
    setUndoAvailable(false);
    try {
      const result = await invoke<ToolAnalysis>("analyze_tool", {
        jobId: crypto.randomUUID(),
        operation,
        paths,
        options: optionsForOperation(),
      });
      setAnalysis(result);
      setScrollTop(0);
    } catch (error) {
      if (isCancellation(error)) onNotice("info", t("notice.cancelled"));
      else onNotice("error", t("notice.analyzeError", { detail: translateMessage(error) }));
    } finally {
      setBusy(false);
      setBusyAction(null);
    }
  }

  async function applySelected() {
    if (!analysis || isReadOnly) return;
    const changes = analysis.rows.filter((row) => row.selected);
    if (changes.length === 0) {
      onNotice("error", t("notice.changesRequired"));
      return;
    }
    if (!window.confirm(t("workbench.confirmApply", { count: changes.length }, changes.length))) {
      return;
    }
    setBusy(true);
    setBusyAction("apply");
    try {
      const result = await invoke<{ simulated?: boolean; plannedChanges?: number }>("apply_tool", {
        jobId: crypto.randomUUID(),
        operation,
        changes,
        options: optionsForOperation(),
      });
      if (result.simulated) {
        onNotice("info", t("settings.simulationResult", { count: result.plannedChanges ?? changes.length }));
        return;
      }
      setUndoAvailable(true);
      onUndoAvailabilityChange?.(true);
    } catch (error) {
      if (isCancellation(error)) onNotice("info", t("notice.cancelled"));
      else onNotice("error", t("notice.applyError", { detail: translateMessage(error) }));
    } finally {
      setBusy(false);
      setBusyAction(null);
    }
  }

  async function undo() {
    if (!isTauri()) return;
    setBusy(true);
    try {
      await invoke("undo_last_operation");
      setUndoAvailable(false);
      onUndoAvailabilityChange?.(false);
      onNotice("success", t("notice.undoDone"));
    } catch (error) {
      onNotice("error", t("notice.undoError", { detail: translateMessage(error) }));
    } finally {
      setBusy(false);
    }
  }

  function optionsForOperation(): Options {
    const current = { ...options };
    if (operation === "lyrics-search" && cacheDirectory) current.cacheDirectory = cacheDirectory;
    if (operation === "compare" && paths.length >= 2) {
      current.original = current.original || paths[0];
      current.converted = current.converted || paths[1];
    }
    if (operation === "metadata-normalize" || operation === "metadata-autofill" || operation === "metadata-rename") {
      current.rules = current.rules || "";
    }
    return current;
  }

  function toggleRow(id: string) {
    setAnalysis((current) => current && ({
      ...current,
      rows: current.rows.map((row) => row.id === id ? { ...row, selected: !row.selected } : row),
    }));
  }

  function selectAll(checked: boolean) {
    setAnalysis((current) => current && ({
      ...current,
      rows: current.rows.map((row) => ({ ...row, selected: checked })),
    }));
  }

  const canApply = analysis && !isReadOnly && analysis.rows.some((row) => row.selected);
  const operationLabel = operations[section].find((item) => item.id === operation)?.labelKey ?? operation;
  const operationOptions = renderOptions(operation, options, setOption, pickPath, pickOutput, paths, t);

  useEffect(() => {
    if (!paletteRef) return;
    paletteRef.current = {
      analyze: () => void analyze(),
      apply: () => void applySelected(),
      canApply: Boolean(canApply),
      labelKey: operationLabel,
    };
    return () => {
      if (paletteRef.current?.labelKey === operationLabel) paletteRef.current = null;
    };
  });

  const controls = (
    <div className="workbench-controls">
      <div className="workbench-active-operation"><span>{t("workbench.currentTool")}</span><strong>{t(operationLabel)}</strong><small>{paths.length > 0 ? t("workbench.flow.selected", { count: paths.length }, paths.length) : t("workbench.flow.addFiles")}</small></div>
      {section === "normalize" && <p className="r128-hint">{t("normalize.hint")}</p>}
      {operation === "lyrics-search" && <p className="lyrics-privacy-note">{t("lyrics.privacy")}</p>}
      {(operation === "covers-missing" || operation === "covers-fetch") && <p className="covers-howto-note">{t("covers.onlineHowTo")}</p>}
      {operationOptions && <div className="workbench-option-group">{operationOptions}</div>}
      <button className="button-primary" onClick={() => void analyze()} disabled={busy} aria-busy={busy}>
        {busy ? <span className="button-spinner" aria-hidden="true" /> : <WandSparkles size={16} />} {busy ? t("workbench.analyzing") : t("workbench.analyze")}
      </button>
    </div>
  );

  return (
    <section className="workbench-card">
      <div className={`workbench-flow${analysis ? " has-analysis" : ""}${undoAvailable ? " has-applied" : ""}`} role="group" aria-label={t("workbench.flow.title")}>
        <div className={`workbench-flow-step${paths.length > 0 ? " is-complete" : " is-current"}`}>
          <span>01</span><div><strong>{t("workbench.flow.input")}</strong><small>{paths.length > 0 ? t("workbench.flow.selected", { count: paths.length }, paths.length) : t("workbench.flow.addFiles")}</small></div>
        </div>
        <i aria-hidden="true" />
        <div className={`workbench-flow-step${analysis ? " is-complete" : paths.length > 0 ? " is-current" : ""}`}>
          <span>02</span><div><strong>{t("workbench.flow.analyze")}</strong><small>{analysis ? t("workbench.flow.analyzed") : t("workbench.flow.waiting")}</small></div>
        </div>
        <i aria-hidden="true" />
        <div className={`workbench-flow-step${undoAvailable ? " is-complete" : analysis ? " is-current" : ""}`}>
          <span>03</span><div><strong>{t("workbench.flow.review")}</strong><small>{analysis ? t("workbench.flow.reviewReady") : t("workbench.flow.reviewWaiting")}</small></div>
        </div>
      </div>
      {(section === "compare" || undoAvailable) && <div className={`workbench-heading ${section !== "compare" ? "workbench-heading-actions-only" : ""}`}>
        {section === "compare" && <h2>{t(operationLabel)}</h2>}
        {undoAvailable && (
          <button className="button-secondary" onClick={() => void undo()} disabled={busy}>
            <RotateCcw size={15} /> {t("workbench.undo")}
          </button>
        )}
      </div>}

      {controlsTarget ? createPortal(controls, controlsTarget) : controls}

      {busy ? (
        <div className={`empty-state workbench-loading is-${busyAction ?? "analyze"}`} role="status" aria-live="polite"><span className="button-spinner" aria-hidden="true" /><strong>{t(busyAction === "apply" ? "workbench.applying" : "workbench.analyzing")}</strong></div>
      ) : analysis ? (
        <div className="preview-card">
          <div className="preview-toolbar">
            <div>
              {!(analysis.summary.key === "analysis.corrupt" && Number(analysis.summary.count ?? analysis.summary.params?.count ?? 0) === 0) && <strong>{translateMessage(analysis.summary)}</strong>}
              {undoAvailable && <span className="apply-complete" role="status" aria-live="polite"><Check size={14} aria-hidden="true" />{t("workbench.applyComplete")}</span>}
            </div>
            <div className="preview-actions">
              <button
                className={`button-secondary ${showLocation ? "ab-active" : ""}`}
                onClick={() => setShowLocation((current) => !current)}
                title={t("workbench.locationTitle")}
              >
                <FolderOpen size={14} /> {t("workbench.location")}
              </button>
              <button className="button-secondary" onClick={() => selectAll(selectedCount !== analysis.rows.length)}>
                <Check size={14} /> {selectedCount === analysis.rows.length ? t("workbench.deselectAll") : t("workbench.selectAll")}
              </button>
              {canApply && (
                <button className="button-primary" onClick={() => void applySelected()} disabled={busy} aria-busy={busy}>
                  {busy ? <span className="button-spinner" aria-hidden="true" /> : null}
                  {busy ? t("workbench.applying") : t("workbench.apply", { count: selectedCount }, selectedCount)}
                </button>
              )}
              {canApply && <small className="apply-safety-note">{t("workbench.description")}</small>}
            </div>
          </div>
          {operation === "compare" && analysis.detail ? <ComparisonSummary detail={analysis.detail} /> : null}
          <div className="preview-table-scroll" ref={previewTableRef}>
            {analysis.rows.length > 0 ? (
              <table className="preview-table">
                <thead><tr>
                  <th>{t("workbench.column.apply")}</th>
                  <th>{t("workbench.column.file")}</th>
                  <th>{t("workbench.column.field")}</th>
                  <th>{t("workbench.column.before")}</th>
                  <th>{t("workbench.column.after")}</th>
                  {showLocation ? <th>{t("workbench.column.location")}</th> : null}
                </tr></thead>
                <tbody>
                  {virtualRows.top > 0 && <tr aria-hidden="true"><td colSpan={showLocation ? 6 : 5} style={{ height: virtualRows.top, padding: 0 }} /></tr>}
                  {virtualRows.rows.map((row) => {
                    const beforeText = row.before_display ? translateMessage(row.before_display) : row.before;
                    const afterText = row.after_display ? translateMessage(row.after_display) : row.after;
                    const detailText = row.detail?.key ? translateMessage(row.detail) : "";
                    const willBeRemoved = row.detail?.key === "value.willBeRemoved";
                    return (
                      <tr key={row.id} className={row.selected ? "preview-row-selected" : ""}>
                        <td>
                          <input
                            type="checkbox"
                            checked={row.selected}
                            onChange={() => toggleRow(row.id)}
                            aria-label={t("workbench.selectRow", { name: baseName(row.path) })}
                          />
                        </td>
                        <td title={row.path}>
                          <div className="preview-file">
                            {section === "covers" ? <CoverThumb path={row.path} /> : null}
                            <span>{baseName(row.path)}</span>
                          </div>
                        </td>
                        <td>{translateMessage(row.field_label) || "—"}</td>
                        <td className={row.before ? "diff-before" : ""} title={row.before}>
                          {isFilenameField(row.field) && row.before
                            ? <DiffPart value={row.before} other={row.after} side="before" />
                            : beforeText || "—"}
                        </td>
                        <td className={willBeRemoved || (!row.after && Boolean(row.before)) ? "diff-removed" : !row.before && row.after ? "diff-added" : "diff-kept"} title={row.after || detailText}>
                          {isFilenameField(row.field) && row.after
                            ? <DiffPart value={row.after} other={row.before} side="after" />
                            : afterText || (willBeRemoved ? t("value.willBeRemoved") : "—")}
                          {detailText && !(willBeRemoved && !afterText) ? <small>{detailText}</small> : null}
                        </td>
                        {showLocation ? <td className="location-cell" title={row.path}>{parentDir(row.path) || "—"}</td> : null}
                      </tr>
                    );
                  })}
                  {virtualRows.bottom > 0 && <tr aria-hidden="true"><td colSpan={showLocation ? 6 : 5} style={{ height: virtualRows.bottom, padding: 0 }} /></tr>}
                </tbody>
              </table>
            ) : (
              <div className="empty-state preview-empty is-success" role="status">
                <Check size={23} />
                <strong>{t("workbench.emptyChanges")}</strong>
                <span>{t("workbench.emptyChangesHint")}</span>
              </div>
            )}
          </div>
        </div>
      ) : (
        <div className="empty-state preview-empty" role="status">
          <WandSparkles size={23} />
          <strong>{t("workbench.emptyPreview")}</strong>
          <span>{t("workbench.emptyPreviewHint")}</span>
        </div>
      )}
    </section>
  );
}

function renderOptions(
  operation: string,
  options: Options,
  setOption: (key: string, value: OptionValue) => void,
  pickPath: (key: string, extensions?: string[], directory?: boolean) => Promise<void>,
  pickOutput: (key: string, extension: string, label: string) => Promise<void>,
  paths: string[],
  t: I18nValue["t"],
) {
  switch (operation) {
    case "compare":
      return (
        <>
          <PathSelect label={t("workbench.option.original")} value={String(options.original || paths[0] || "")} paths={paths} onChange={(value) => setOption("original", value)} />
          <PathSelect label={t("workbench.option.conversion")} value={String(options.converted || paths[1] || "")} paths={paths} onChange={(value) => setOption("converted", value)} />
        </>
      );
    case "watermarks":
      return (
        <>
          <CheckOption label={t("workbench.option.includeFilenames")} checked={Boolean(options.includeFilenames)} onChange={(value) => setOption("includeFilenames", value)} />
          <PathInput label={t("workbench.option.rules")} value={String(options.rules || "")} onChange={(value) => setOption("rules", value)} onPick={() => void pickPath("rules", ["toml"])} />
        </>
      );
    case "metadata-normalize":
      return (
        <>
          <FieldChecks value={options.fields as string[]} setOption={setOption} />
          <PathInput label={t("workbench.option.rules")} value={String(options.rules || "")} onChange={(value) => setOption("rules", value)} onPick={() => void pickPath("rules", ["toml"])} />
        </>
      );
    case "metadata-autofill":
      return (
        <>
          <TextInput label={t("workbench.option.template")} value={String(options.template)} onChange={(value) => setOption("template", value)} />
          <CheckOption label={t("workbench.option.overwrite")} checked={Boolean(options.overwrite)} onChange={(value) => setOption("overwrite", value)} />
        </>
      );
    case "metadata-incomplete":
    case "metadata-prune":
      return <FieldChecks value={options.fields as string[]} setOption={setOption} />;
    case "metadata-rename":
      return <TextInput label={t("workbench.option.nameTemplate")} value={String(options.template)} onChange={(value) => setOption("template", value)} />;
    case "metadata-edit":
      return (
        <>
          <AccessibleSelect ariaLabel={t("workbench.option.field")} value={String(options.field || "artist")} onChange={(value) => setOption("field", value)} options={fieldOptions.map(([value, labelKey]) => ({ value, label: t(labelKey) }))} />
          <TextInput label={t("workbench.option.newValue")} value={String(options.value || "")} onChange={(value) => setOption("value", value)} />
        </>
      );
    case "duplicates":
      return (
        <>
          <label className="option-field">
            <span>{t("workbench.option.compareBy")}</span>
            <AccessibleSelect value={String(options.mode)} ariaLabel={t("workbench.option.compareBy")} onChange={(value) => setOption("mode", value)} options={["hash", "tags", "name", "duration", "fingerprint"].map((value) => ({ value, label: t(`workbench.option.${value}`) }))} />
          </label>
          <PathInput label={t("workbench.option.recoverableFolder")} value={String(options.destination)} onChange={(value) => setOption("destination", value)} onPick={() => void pickPath("destination", undefined, true)} />
        </>
      );
    case "covers-missing":
    case "covers-fetch":
      return <PathInput label={t("workbench.option.cache")} value={String(options.cacheDatabase || "")} onChange={(value) => setOption("cacheDatabase", value)} onPick={() => void pickPath("cacheDatabase", ["sqlite3", "db"])} />;
    case "covers-remove":
      return null;
    case "covers-extract":
      return <PathInput label={t("workbench.option.imagesFolder")} value={String(options.outputDirectory)} onChange={(value) => setOption("outputDirectory", value)} onPick={() => void pickPath("outputDirectory", undefined, true)} />;
    case "covers-embed":
      return <PathInput label={t("workbench.option.image")} value={String(options.image || "")} onChange={(value) => setOption("image", value)} onPick={() => void pickPath("image", ["jpg", "jpeg", "png", "webp"])} />;
    case "covers-resize":
      return (
        <>
          <PathInput label={t("workbench.option.image")} value={String(options.image || "")} onChange={(value) => setOption("image", value)} onPick={() => void pickPath("image", ["jpg", "jpeg", "png", "webp"])} />
          <TextInput label={t("workbench.option.maxDimension")} value={String(options.maxDimension)} onChange={(value) => setOption("maxDimension", Number(value))} />
          <PathInput label={t("workbench.option.output")} value={String(options.output || "")} onChange={(value) => setOption("output", value)} onPick={() => void pickOutput("output", "jpg", t("workbench.option.jpeg"))} />
        </>
      );
    case "organize":
      return (
        <>
          <PathInput label={t("workbench.option.destination")} value={String(options.destination)} onChange={(value) => setOption("destination", value)} onPick={() => void pickPath("destination", undefined, true)} />
          <TextInput label={t("workbench.option.template")} value={String(options.template)} onChange={(value) => setOption("template", value)} />
          <CheckOption label={t("workbench.option.move")} checked={Boolean(options.moveFiles)} onChange={(value) => setOption("moveFiles", value)} />
        </>
      );
    case "playlist":
      return (
        <>
          <PathInput label={t("workbench.option.baseDirectory")} value={String(options.baseDirectory || "")} onChange={(value) => setOption("baseDirectory", value)} onPick={() => void pickPath("baseDirectory", undefined, true)} />
          <PathInput label={t("workbench.option.saveList")} value={String(options.output || "")} onChange={(value) => setOption("output", value)} onPick={() => void pickOutput("output", "m3u", t("workbench.option.m3u"))} />
        </>
      );
    case "cue":
      return (
        <>
          <PathInput label={t("workbench.option.cueFile")} value={String(options.cuePath || "")} onChange={(value) => setOption("cuePath", value)} onPick={() => void pickPath("cuePath", ["cue"])} />
          <PathInput label={t("workbench.option.albumImage")} value={String(options.image || "")} onChange={(value) => setOption("image", value)} onPick={() => void pickPath("image", ["jpg", "jpeg", "png", "webp"])} />
          <PathInput label={t("workbench.option.outputFolderOptional")} value={String(options.outputDirectory || "")} onChange={(value) => setOption("outputDirectory", value)} onPick={() => void pickPath("outputDirectory", undefined, true)} />
        </>
      );
    case "normalize-r128":
      return (
        <>
          <NumberInput label={t("workbench.option.targetLufs")} value={Number(options.targetLufs)} min={-30} max={-5} step={1} onChange={(value) => setOption("targetLufs", value)} />
          <NumberInput label={t("workbench.option.truePeakCeiling")} value={Number(options.targetTruePeakDb)} min={-6} max={0} step={0.1} onChange={(value) => setOption("targetTruePeakDb", value)} />
        </>
      );
    case "convert":
      return (
        <>
          <AccessibleSelect ariaLabel={t("workbench.option.format")} value={String(options.format)} onChange={(value) => setOption("format", value)} options={["opus", "mp3", "aac", "flac"].map((value) => ({ value, label: value.toUpperCase() }))} />
          <AccessibleSelect ariaLabel={t("workbench.option.quality")} value={String(options.quality)} onChange={(value) => setOption("quality", value)} options={[{ value: "auto", label: t("workbench.option.auto") }, ...[64, 96, 128, 160, 192, 256].map((value) => ({ value: String(value), label: `${value} kbps` }))]} />
          <PathInput label={t("workbench.option.output")} value={String(options.outputDirectory)} onChange={(value) => setOption("outputDirectory", value)} onPick={() => void pickPath("outputDirectory", undefined, true)} />
        </>
      );
    case "corrupt":
      return <PathInput label={t("workbench.option.ffmpeg")} value={String(options.ffmpeg || "")} onChange={(value) => setOption("ffmpeg", value)} onPick={() => void pickPath("ffmpeg", ["exe"])} />;
    case "fake-lossless":
      return (
        <>
          <TextInput label={t("workbench.option.threshold")} value={String(options.thresholdHz || 16000)} onChange={(value) => setOption("thresholdHz", Number(value))} />
          <PathInput label={t("workbench.option.ffmpeg")} value={String(options.ffmpeg || "")} onChange={(value) => setOption("ffmpeg", value)} onPick={() => void pickPath("ffmpeg", ["exe"])} />
        </>
      );
    case "report":
      return (
        <>
          <AccessibleSelect ariaLabel={t("workbench.option.format")} value={String(options.format)} onChange={(value) => setOption("format", value)} options={[{ value: "json", label: "JSON" }, { value: "csv", label: "CSV" }, { value: "html", label: "HTML" }]} />
          <PathInput label={t("workbench.option.saveReport")} value={String(options.output || "")} onChange={(value) => setOption("output", value)} onPick={() => void pickOutput("output", String(options.format) === "csv" ? "csv" : String(options.format) === "html" ? "html" : "json", t("workbench.option.report"))} />
        </>
      );
    default:
      return null;
  }
}

function PathSelect({ label, value, paths, onChange }: { label: string; value: string; paths: string[]; onChange: (value: string) => void }) {
  return (
    <label className="option-field">
      <span>{label}</span>
      <AccessibleSelect value={value} ariaLabel={label} onChange={onChange} options={paths.map((path) => ({ value: path, label: path.split(/[\\/]/).pop() || path }))} />
    </label>
  );
}

function PathInput({ label, value, onChange, onPick }: { label: string; value: string; onChange: (value: string) => void; onPick: () => void }) {
  const { t } = useI18n();
  return (
    <label className="option-field">
      <span>{label}</span>
      <div className="option-path">
        <input value={value} onChange={(event) => onChange(event.target.value)} />
        <button type="button" className="icon-button" onClick={onPick} aria-label={t("workbench.choosePath", { label })}>
          <FolderOpen size={15} />
        </button>
      </div>
    </label>
  );
}

function TextInput({ label, value, onChange }: { label: string; value: string; onChange: (value: string) => void }) {
  return <label className="option-field"><span>{label}</span><input value={value} onChange={(event) => onChange(event.target.value)} /></label>;
}

function NumberInput({ label, value, min, max, step, onChange }: { label: string; value: number; min: number; max: number; step: number; onChange: (value: number) => void }) {
  return <label className="option-field"><span>{label}</span><input type="number" value={value} min={min} max={max} step={step} onChange={(event) => {
    const next = event.currentTarget.valueAsNumber;
    if (Number.isFinite(next)) onChange(next);
  }} /></label>;
}

function CheckOption({ label, checked, onChange }: { label: string; checked: boolean; onChange: (value: boolean) => void }) {
  return <label className="option-check"><input type="checkbox" checked={checked} onChange={(event) => onChange(event.target.checked)} />{label}</label>;
}

function FieldChecks({ value, setOption }: { value: string[]; setOption: (key: string, value: OptionValue) => void }) {
  const { t } = useI18n();
  return (
    <fieldset className="field-check-group">
      <legend>{t("workbench.fields")}</legend>
      <div className="field-check-list">
        {fieldOptions.map(([field, labelKey]) => (
          <label key={field}>
            <input type="checkbox" checked={value.includes(field)} onChange={(event) => setOption("fields", event.target.checked ? [...value, field] : value.filter((item) => item !== field))} />
            {t(labelKey)}
          </label>
        ))}
      </div>
    </fieldset>
  );
}

function ComparisonSummary({ detail }: { detail: Record<string, unknown> }) {
  const { t, translateMessage, formatNumber, formatBytes } = useI18n();
  const originalRef = useRef<HTMLAudioElement>(null);
  const convertedRef = useRef<HTMLAudioElement>(null);
  const timeRef = useRef(0);
  const [playing, setPlaying] = useState<"original" | "converted" | null>(null);
  const [levelMatch, setLevelMatch] = useState(true);
  const [playError, setPlayError] = useState("");
  const [visuals, setVisuals] = useState<{ original?: AudioVisuals; converted?: AudioVisuals }>({});
  const originalPath = String(detail.original ?? "");
  const convertedPath = String(detail.converted ?? "");
  const originalUrl = isTauri() ? convertFileSrc(originalPath) : "";
  const convertedUrl = isTauri() ? convertFileSrc(convertedPath) : "";

  useEffect(() => {
    const delta = Number(detail.loudness_delta_lufs) || 0;
    if (originalRef.current) originalRef.current.volume = levelMatch && delta < 0 ? 10 ** (Math.max(-24, delta) / 20) : 1;
    if (convertedRef.current) convertedRef.current.volume = levelMatch && delta > 0 ? 10 ** (-Math.min(24, delta) / 20) : 1;
  }, [detail.loudness_delta_lufs, levelMatch]);

  useEffect(() => {
    if (!isTauri() || !originalPath || !convertedPath) return;
    let active = true;
    void Promise.all([
      invoke<AudioVisuals>("audio_visuals", { path: originalPath, points: 480 }),
      invoke<AudioVisuals>("audio_visuals", { path: convertedPath, points: 480 }),
    ])
      .then(([original, converted]) => {
        if (active) setVisuals({ original, converted });
      })
      .catch(() => {
        if (active) setVisuals({});
      });
    return () => {
      active = false;
    };
  }, [originalPath, convertedPath]);

  const maxBytes = Math.max(Number(detail.original_bytes) || 0, Number(detail.converted_bytes) || 0, 1);
  const sizeBars = [
    { label: t("compare.original"), bytes: Number(detail.original_bytes) || 0 },
    { label: t("compare.opus"), bytes: Number(detail.converted_bytes) || 0 },
  ];

  async function play(source: "original" | "converted") {
    const active = source === "original" ? originalRef.current : convertedRef.current;
    const inactive = source === "original" ? convertedRef.current : originalRef.current;
    if (!active) return;
    const delta = Number(detail.loudness_delta_lufs) || 0;
    const originalGain = levelMatch && delta < 0 ? 10 ** (Math.max(-24, delta) / 20) : 1;
    const convertedGain = levelMatch && delta > 0 ? 10 ** (-Math.min(24, delta) / 20) : 1;
    if (originalRef.current) originalRef.current.volume = originalGain;
    if (convertedRef.current) convertedRef.current.volume = convertedGain;
    inactive?.pause();
    active.currentTime = timeRef.current;
    setPlayError("");
    try {
      await active.play();
      setPlaying(source);
    } catch (error) {
      setPlayError(t("compare.playError", { detail: translateMessage(error) }));
    }
  }

  function pause() {
    originalRef.current?.pause();
    convertedRef.current?.pause();
    setPlaying(null);
  }

  const originalBitrate = detail.original_bitrate_kbps == null
    ? "—"
    : formatNumber(Number(detail.original_bitrate_kbps));
  const convertedBitrate = detail.converted_bitrate_kbps == null
    ? "—"
    : formatNumber(Number(detail.converted_bitrate_kbps));
  const metrics: [string, string][] = [
    [t("compare.sizeOriginal"), formatBytes(Number(detail.original_bytes))],
    [t("compare.sizeOpus"), formatBytes(Number(detail.converted_bytes))],
    [t("compare.bitrate"), `${originalBitrate} → ${convertedBitrate} kbps`],
    [t("compare.spectralDifference"), detail.spectral_difference == null ? "—" : formatNumber(Number(detail.spectral_difference), { maximumFractionDigits: 4 })],
    [t("compare.loudnessChange"), detail.loudness_delta_lufs == null ? "—" : `${formatNumber(Number(detail.loudness_delta_lufs), { maximumFractionDigits: 2 })} LUFS`],
  ];
  const savedBytes = Math.abs((Number(detail.original_bytes) || 0) - (Number(detail.converted_bytes) || 0));
  return (
    <>
      <div className="comparison-hero">
        <div className="comparison-hero-value"><span>{t("compare.saving")}</span><strong>{detail.reduction_percent == null ? "—" : <AnimatedReduction value={Number(detail.reduction_percent)} />}</strong><small>{t("compare.savedAmount", { size: formatBytes(savedBytes) })}</small><Check size={16} className="comparison-check" aria-hidden="true" /></div>
        <div className="comparison-size-pair">
          {sizeBars.map(({ label, bytes }) => (
            <div key={label}>
              <span>{label}</span><strong>{formatBytes(bytes)}</strong>
              <i><b style={{ width: `${(bytes / maxBytes) * 100}%` }} /></i>
            </div>
          ))}
        </div>
      </div>
      <div className="comparison-metrics">
        {metrics.map(([label, value]) => <div key={label}><span>{label}</span><strong>{value}</strong></div>)}
      </div>
      {(visuals.original || visuals.converted) && (
        <div className="visual-compare" aria-label={t("compare.waveform")}>
          <AudioGraph label={t("compare.graphOriginal")} data={visuals.original} tone="original" />
          <AudioGraph label={t("compare.graphOpus")} data={visuals.converted} tone="converted" />
        </div>
      )}
      <div className="comparison-player">
        <div className="ab-controls">
          <span>{t("compare.listen")}</span>
          <button className={`button-secondary ${playing === "original" ? "ab-active" : ""}`} onClick={() => void play("original")} disabled={!isTauri()}>{t("compare.graphOriginal")}</button>
          <button className={`button-secondary ${playing === "converted" ? "ab-active" : ""}`} onClick={() => void play("converted")} disabled={!isTauri()}>{t("compare.graphOpus")}</button>
          <button className={`button-secondary ${levelMatch ? "ab-active" : ""}`} onClick={() => setLevelMatch((enabled) => !enabled)} aria-pressed={levelMatch} disabled={detail.loudness_delta_lufs == null}>{t("compare.matchLevels")}</button>
          <button className="icon-button" onClick={pause} disabled={!playing}>{t("compare.pause")}</button>
        </div>
        <audio ref={originalRef} src={originalUrl} preload="metadata" onTimeUpdate={(event) => { timeRef.current = event.currentTarget.currentTime; }} onEnded={() => setPlaying(null)} />
        <audio ref={convertedRef} src={convertedUrl} preload="metadata" onTimeUpdate={(event) => { timeRef.current = event.currentTarget.currentTime; }} onEnded={() => setPlaying(null)} />
        {playError ? <small className="comparison-play-error">{playError}</small> : null}
        {!isTauri() ? <small className="comparison-play-error">{t("compare.desktopOnly")}</small> : null}
      </div>
    </>
  );
}

function AnimatedReduction({ value }: { value: number }) {
  const { formatNumber } = useI18n();
  const [displayValue, setDisplayValue] = useState(0);

  useEffect(() => {
    if (!Number.isFinite(value)) {
      setDisplayValue(0);
      return;
    }
    if (window.matchMedia?.("(prefers-reduced-motion: reduce)").matches) {
      setDisplayValue(value);
      return;
    }

    setDisplayValue(0);
    const startedAt = performance.now();
    let frame = 0;
    const update = (now: number) => {
      const progress = Math.min(1, (now - startedAt) / 550);
      const eased = 1 - (1 - progress) ** 3;
      setDisplayValue(value * eased);
      if (progress < 1) frame = requestAnimationFrame(update);
    };
    frame = requestAnimationFrame(update);
    return () => cancelAnimationFrame(frame);
  }, [value]);

  return <>{formatNumber(displayValue, { maximumFractionDigits: 1, minimumFractionDigits: 1 })} %</>;
}

const coverThumbCache = new Map<string, string>();

function CoverThumb({ path }: { path: string }) {
  const { t } = useI18n();
  const [url, setUrl] = useState(() => coverThumbCache.get(path) ?? "");
  useEffect(() => {
    if (url || !isTauri()) return;
    let active = true;
    void invoke<{ mime_type: string; data: number[] } | null>("cover_preview", { path, size: 96 })
      .then((result) => {
        if (!active || !result) return;
        const blob = new Blob([new Uint8Array(result.data)], { type: result.mime_type });
        const objectUrl = URL.createObjectURL(blob);
        coverThumbCache.set(path, objectUrl);
        setUrl(objectUrl);
      })
      .catch(() => {});
    return () => {
      active = false;
    };
  }, [path, url]);
  return url
    ? <img className="cover-thumb" src={url} alt={t("workbench.coverAlt")} loading="lazy" />
    : <span className="cover-thumb cover-thumb-empty" aria-hidden="true" />;
}

function AudioGraph({ label, data, tone }: { label: string; data?: AudioVisuals; tone: "original" | "converted" }) {
  const { t, formatNumber } = useI18n();
  const canvasRef = useRef<HTMLCanvasElement>(null);

  useEffect(() => {
    const canvas = canvasRef.current;
    if (!canvas || !data) return;
    const context = canvas.getContext("2d");
    if (!context) return;
    const ratio = window.devicePixelRatio || 1;
    const width = canvas.clientWidth || 520;
    const height = 118;
    const themeColors = getComputedStyle(document.documentElement);
    const toneColor = themeColors.getPropertyValue(tone === "original" ? "--accent" : "--text-dim").trim();
    const dividerColor = themeColors.getPropertyValue("--text-faint").trim();
    canvas.width = Math.round(width * ratio);
    canvas.height = Math.round(height * ratio);
    context.setTransform(ratio, 0, 0, ratio, 0, 0);
    context.clearRect(0, 0, width, height);

    const waveHeight = 70;
    const center = waveHeight / 2;
    context.fillStyle = toneColor;
    const bar = width / data.peaks.length;
    data.peaks.forEach((peak, index) => {
      const amplitude = Math.max(0.5, peak * (center - 4));
      context.fillRect(index * bar, center - amplitude, Math.max(1, bar * 0.7), amplitude * 2);
    });

    context.strokeStyle = dividerColor;
    context.globalAlpha = 0.28;
    context.beginPath();
    context.moveTo(0, waveHeight + 4);
    context.lineTo(width, waveHeight + 4);
    context.stroke();
    context.globalAlpha = 1;

    const spectrumTop = waveHeight + 12;
    const spectrumHeight = height - spectrumTop;
    const gradient = context.createLinearGradient(0, spectrumTop + spectrumHeight, 0, spectrumTop);
    gradient.addColorStop(0, toneColor);
    gradient.addColorStop(1, toneColor);
    context.fillStyle = gradient;
    context.beginPath();
    context.moveTo(0, height);
    data.spectrum.forEach((value, index) => {
      const x = (index / (data.spectrum.length - 1)) * width;
      const y = spectrumTop + spectrumHeight - value * spectrumHeight;
      context.lineTo(x, y);
    });
    context.lineTo(width, height);
    context.closePath();
    context.globalAlpha = 0.28;
    context.fill();
    context.globalAlpha = 1;
  }, [data, tone]);

  return (
    <figure className="audio-graph">
      <figcaption>
        <span>{label}</span>
        {data
          ? <small>{data.duration_seconds > 0
            ? `${formatClock(data.duration_seconds)} · ${formatNumber(data.sample_rate / 1000, { maximumFractionDigits: 1, minimumFractionDigits: 1 })} kHz`
            : t("compare.noData")}</small>
          : <small>{t("compare.analyzing")}</small>}
      </figcaption>
      <canvas ref={canvasRef} height={118} aria-label={t("compare.graphLabel", { label })} />
    </figure>
  );
}

function formatClock(seconds: number): string {
  const total = Math.round(seconds);
  const minutes = Math.floor(total / 60);
  const rest = total % 60;
  return `${minutes}:${String(rest).padStart(2, "0")}`;
}

function isFilenameField(field: string): boolean {
  return field === "filename";
}

function baseName(path: string): string {
  const index = Math.max(path.lastIndexOf("\\"), path.lastIndexOf("/"));
  return path.slice(index + 1) || path;
}

function parentDir(path: string): string {
  const index = Math.max(path.lastIndexOf("\\"), path.lastIndexOf("/"));
  return index > 0 ? path.slice(0, index) : "";
}

/** Resalta únicamente la parte que cambia entre dos nombres. */
function DiffPart({ value, other, side }: { value: string; other: string; side: "before" | "after" }) {
  const min = Math.min(value.length, other.length);
  let prefix = 0;
  while (prefix < min && value[prefix] === other[prefix]) prefix += 1;
  let suffix = 0;
  while (suffix < min - prefix && value[value.length - 1 - suffix] === other[other.length - 1 - suffix]) {
    suffix += 1;
  }
  const middle = value.slice(prefix, value.length - suffix);
  return (
    <span className="name-diff">
      {value.slice(0, prefix)}
      {middle ? <mark className={side === "before" ? "diff-removed" : "diff-added"}>{middle}</mark> : null}
      {value.slice(value.length - suffix)}
    </span>
  );
}

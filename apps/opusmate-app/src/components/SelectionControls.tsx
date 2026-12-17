import { FileAudio2, FilePlus2, FolderOpen, X } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { isTauri } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { useI18n } from "../i18n";
import { AccessibleSelect } from "./AccessibleSelect";

export interface SelectionSummary {
  paths: string[];
  selected_directories: string[];
  valid_files: number;
  total_bytes: number;
  ignored_files: number;
}

interface PathFieldProps {
  label: string;
  value: string;
  placeholder: string;
  validation?: string;
  title?: string;
  readOnly?: boolean;
  picker?: "both" | "folder";
  onChange: (value: string) => void;
  onBlur: () => void;
  onChooseFiles?: () => void;
  onChooseFolder: () => void;
}

interface SelectionPanelProps {
  summary: SelectionSummary;
  recentFolders: string[];
  busy: boolean;
  onChooseFiles: () => void;
  onChooseFolder: () => void;
  onSelectRecent: (path: string) => void;
  onClear: () => void;
  variant?: "default" | "convert";
  dragging?: boolean;
  manualPath?: string;
  onManualPathChange?: (path: string) => void;
  onManualPathBlur?: () => void;
  converting?: boolean;
  conversionItems?: { source: string; status: string; reason?: string }[];
}

interface ConversionProgress {
  task: string;
  done: number;
  total: number;
  percent: number;
  current: string;
  stage: string;
}

function normalizedPath(value: string) { return value.replace(/[\\/]+/g, "\\").toLocaleLowerCase(); }

export function PathField({
  label,
  value,
  placeholder,
  validation,
  title,
  readOnly,
  picker = "both",
  onChange,
  onBlur,
  onChooseFiles,
  onChooseFolder,
}: PathFieldProps) {
  const { t } = useI18n();
  const invalid = validation === t("validation.missing");
  return (
    <div className="path-field">
      <span>{label}</span>
      <div className="path-input-row">
        <input
          value={value}
          onChange={(event) => onChange(event.target.value)}
          onBlur={onBlur}
          placeholder={placeholder}
          aria-label={label}
          aria-invalid={invalid}
          title={title}
          readOnly={readOnly}
        />
        {picker === "both" && onChooseFiles && (
          <button type="button" className="icon-button" onClick={onChooseFiles} title={t("selection.path.chooseFiles")}>
            <FilePlus2 size={16} />
            <span>{t("selection.path.files")}</span>
          </button>
        )}
        <button type="button" className="icon-button" onClick={onChooseFolder} title={t("selection.path.chooseFolder")}>
          <FolderOpen size={16} />
          <span>{picker === "folder" ? t("selection.path.chooseFolder") : t("selection.path.folder")}</span>
        </button>
      </div>
      {validation && (
        <small className={`path-validation ${invalid ? "invalid" : ""}`}>{validation}</small>
      )}
    </div>
  );
}

export function SelectionPanel({
  summary,
  recentFolders,
  busy,
  onChooseFiles,
  onChooseFolder,
  onSelectRecent,
  onClear,
  variant = "default",
  dragging = false,
  manualPath = "",
  onManualPathChange,
  onManualPathBlur,
  converting = false,
  conversionItems = [],
}: SelectionPanelProps) {
  const { t, formatBytes, formatNumber } = useI18n();
  const waveformRef = useRef<HTMLSpanElement>(null);
  const [waveformActive, setWaveformActive] = useState(false);
  const [manualPathVisible, setManualPathVisible] = useState(false);
  const [taskProgress, setTaskProgress] = useState<ConversionProgress | null>(null);

  useEffect(() => {
    const element = waveformRef.current;
    if (!element || variant !== "convert") return;
    let inView = false;
    const update = () => setWaveformActive(inView && document.visibilityState === "visible");
    const observer = new IntersectionObserver(([entry]) => {
      inView = Boolean(entry?.isIntersecting);
      update();
    });
    observer.observe(element);
    document.addEventListener("visibilitychange", update);
    update();
    return () => {
      observer.disconnect();
      document.removeEventListener("visibilitychange", update);
    };
  }, [variant]);

  useEffect(() => {
    if (variant !== "convert" || !isTauri()) return;
    let active = true;
    let stop: (() => void) | undefined;
    let lastPaint = 0;
    let pending: ConversionProgress | null = null;
    let timer = 0;
    void listen<ConversionProgress & { stage: "running" | "finished" | "error" | "cancelled" }>("task-progress", (event) => {
      if (event.payload.task !== "task.convert") return;
      if (event.payload.stage !== "running") { pending = null; window.clearTimeout(timer); setTaskProgress(null); return; }
      pending = event.payload;
      const elapsed = performance.now() - lastPaint;
      if (elapsed >= 100) {
        lastPaint = performance.now();
        setTaskProgress(pending);
        pending = null;
      } else if (!timer) {
        timer = window.setTimeout(() => {
          timer = 0;
          if (active && pending) { lastPaint = performance.now(); setTaskProgress(pending); pending = null; }
        }, Math.max(0, 100 - elapsed));
      }
    }).then((unlisten) => { if (active) stop = unlisten; else unlisten(); }).catch(() => {});
    return () => { active = false; stop?.(); window.clearTimeout(timer); };
  }, [variant]);

  return (
    <section className={`selection-panel ${variant === "convert" ? "selection-panel-convert" : ""}`} aria-label={t("selection.sharedFiles")}>
      <div className={`drop-zone ${summary.paths.length ? "has-files" : ""} ${dragging ? "is-dragging" : ""}`} onClick={onChooseFiles} aria-label={t("selection.dropZone")}>
        <button type="button" className="drop-target" onClick={(event) => { event.stopPropagation(); onChooseFiles(); }}>
          <div className="drop-icon"><FileAudio2 size={19} /></div>
          <div className="drop-copy">
            <strong>{summary.paths.length && variant !== "convert" ? t("selection.files", { count: summary.paths.length }, summary.paths.length) : summary.paths.length ? t("selection.addMore") : t("selection.dropShort")}</strong>
          </div>
          {variant === "convert" && summary.paths.length === 0 && (
            <span className={`idle-waveform ${waveformActive ? "is-active" : ""}`} ref={waveformRef} aria-hidden="true">
              {Array.from({ length: 28 }, (_, index) => <i key={index} style={{ animationDelay: `${index * 24}ms` }} />)}
            </span>
          )}
        </button>
        <div className="drop-actions">
        <button
          type="button"
          className={variant === "convert" ? "button-primary" : "button-secondary"}
          disabled={busy}
          onClick={(event) => {
            event.stopPropagation();
            onChooseFiles();
          }}
        >
          <FilePlus2 size={15} /> {t("selection.chooseFiles")}
        </button>
        <button
          type="button"
          className="button-secondary"
          disabled={busy}
          onClick={(event) => {
            event.stopPropagation();
            onChooseFolder();
          }}
        >
          <FolderOpen size={15} /> {t("selection.chooseFolder")}
        </button>
        {summary.valid_files > 0 && (
          <button
            type="button"
            className="icon-button clear-selection"
            onClick={(event) => {
              event.stopPropagation();
              onClear();
            }}
            title={t("selection.clear")}
          >
            <X size={15} /><span>{variant === "convert" ? t("convert.clearQueue") : t("selection.clearShort")}</span>
          </button>
        )}
        {variant === "convert" && summary.paths.length === 0 && onManualPathChange && (
          <button type="button" className="manual-path-toggle" aria-expanded={manualPathVisible} onClick={(event) => { event.stopPropagation(); setManualPathVisible((visible) => !visible); }}>
            {t("convert.writePath")}
          </button>
        )}
        {variant !== "convert" && recentFolders.length > 0 && (
          <label className="recent-picker">
            <span>{t("selection.recent")}</span>
            <AccessibleSelect value="" ariaLabel={t("selection.recent")} onChange={onSelectRecent} options={[{ value: "", label: t("selection.recentPlaceholder") }, ...recentFolders.map((path) => ({ value: path, label: path }))]} />
          </label>
        )}
        </div>
        {variant === "convert" && summary.paths.length === 0 && manualPathVisible && onManualPathChange && (
          <label className="manual-source-path" onClick={(event) => event.stopPropagation()}>
            <span>{t("convert.sourceLabel")}</span>
            <input value={manualPath} onChange={(event) => onManualPathChange(event.target.value)} onBlur={onManualPathBlur} placeholder={t("convert.sourcePlaceholder")} aria-label={t("convert.sourceLabel")} />
          </label>
        )}
        {variant !== "convert" && summary.ignored_files > 0 && <span className="selection-ignored">{t("selection.ignored", { size: formatBytes(summary.total_bytes), count: formatNumber(summary.ignored_files) }, summary.ignored_files)}</span>}
      </div>
      {variant === "convert" && summary.paths.length > 0 && (
        <div className="convert-file-list" aria-label={t("selection.files", { count: summary.paths.length }, summary.paths.length)}>
          {summary.paths.slice(0, 6).map((path) => {
            const name = path.split(/[\\/]/).pop() || path;
            const extension = name.includes(".") ? name.split(".").pop()?.toUpperCase() ?? "AUDIO" : "AUDIO";
            const result = conversionItems.find((item) => normalizedPath(item.source) === normalizedPath(path));
            const activeFile = Boolean(taskProgress && normalizedPath(taskProgress.current) === normalizedPath(path));
            const status = result?.status === "error" ? "failed" : result?.status === "converted" ? "done" : result?.status === "skipped" ? "skipped" : converting ? activeFile ? "converting" : "waiting" : "";
            const progress = activeFile ? Math.max(0, Math.min(1, (taskProgress?.percent ?? 0) / 100)) : 0;
            return <div className={`convert-file-row ${status ? `file-${status}` : ""}`} key={path} title={path}>
                <span className="convert-file-art"><FileAudio2 size={16} /></span>
                <span className="convert-file-name">{name}</span>
                <span className="codec-badge">{extension}</span>
                {summary.paths.length === 1 && <span className="convert-file-size">{formatBytes(summary.total_bytes)}</span>}
                {status === "converting" ? <span className="file-status"><i><b style={{ transform: `scaleX(${progress})` }} /></i>{t("convert.file.converting")}</span> : status === "waiting" ? <span className="file-status">{t("convert.file.waiting")}</span> : status === "done" ? <span className="file-status">{t("convert.file.done")}</span> : status === "failed" ? <span className="file-status" title={result?.reason}>{t("convert.file.failed")}{result?.reason ? ` · ${result.reason}` : ""}</span> : status === "skipped" ? <span className="file-status">{t("convert.file.skipped")}</span> : null}
              </div>;
          })}
          {summary.paths.length > 6 && <div className="convert-file-more">{t("selection.more", { count: summary.paths.length - 6 }, summary.paths.length - 6)}</div>}
        </div>
      )}
      {variant !== "convert" && <div className="selection-meta">
        {summary.ignored_files > 0 && <span>{t("selection.ignored", { size: formatBytes(summary.total_bytes), count: formatNumber(summary.ignored_files) }, summary.ignored_files)}</span>}
      </div>}
    </section>
  );
}

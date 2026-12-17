import { FileAudio2, FilePlus2, FolderOpen, X } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { useI18n } from "../i18n";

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
}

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
}: SelectionPanelProps) {
  const { t, formatBytes, formatNumber } = useI18n();
  const waveformRef = useRef<HTMLSpanElement>(null);
  const [waveformActive, setWaveformActive] = useState(false);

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

  return (
    <section className={`selection-panel ${variant === "convert" ? "selection-panel-convert" : ""}`} aria-label={t("selection.sharedFiles")}>
      <div className={`drop-zone ${summary.paths.length ? "has-files" : ""}`} onClick={onChooseFiles} aria-label={t("selection.dropZone")}>
        <button type="button" className="drop-target" onClick={(event) => { event.stopPropagation(); onChooseFiles(); }}>
          <div className="drop-icon"><FileAudio2 size={19} /></div>
          <div className="drop-copy">
            <strong>
              {summary.valid_files
                ? t("selection.files", { count: summary.valid_files }, summary.valid_files)
                : t("selection.addMusic")}
            </strong>
            <span>
              {summary.valid_files
                ? t(
                    "selection.ignored",
                    {
                      size: formatBytes(summary.total_bytes),
                      count: formatNumber(summary.ignored_files),
                    },
                    summary.ignored_files,
                  )
                : t("selection.dropHint")}
            </span>
            {summary.paths.length > 0 && (
              <span className="selection-preview">
                {summary.paths.slice(0, 3).map((path) => path.split(/[\\/]/).pop()).join(" · ")}
                {summary.paths.length > 3
                  ? t("selection.more", { count: summary.paths.length - 3 }, summary.paths.length - 3)
                  : ""}
              </span>
            )}
          </div>
          {variant === "convert" && summary.paths.length === 0 && (
            <span className={`idle-waveform ${waveformActive ? "is-active" : ""}`} ref={waveformRef} aria-hidden="true">
              {Array.from({ length: 28 }, (_, index) => <i key={index} style={{ animationDelay: `${index * 24}ms` }} />)}
            </span>
          )}
        </button>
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
            <X size={15} />
          </button>
        )}
      </div>
      {variant === "convert" && summary.paths.length > 0 && (
        <div className="convert-file-list" aria-label={t("selection.files", { count: summary.paths.length }, summary.paths.length)}>
          {summary.paths.slice(0, 6).map((path) => {
            const name = path.split(/[\\/]/).pop() || path;
            const extension = name.includes(".") ? name.split(".").pop()?.toUpperCase() ?? "AUDIO" : "AUDIO";
            return (
              <div className="convert-file-row" key={path} title={path}>
                <span className="convert-file-art"><FileAudio2 size={16} /></span>
                <span className="convert-file-name">{name}</span>
                <span className="codec-badge">{extension}</span>
                {summary.paths.length === 1 && <span className="convert-file-size">{formatBytes(summary.total_bytes)}</span>}
              </div>
            );
          })}
          {summary.paths.length > 6 && <div className="convert-file-more">{t("selection.more", { count: summary.paths.length - 6 }, summary.paths.length - 6)}</div>}
        </div>
      )}
      <div className="selection-meta">
        <span>
          {summary.paths.length > 0
            ? t("selection.available", { count: summary.paths.length }, summary.paths.length)
            : t("selection.availableEmpty")}
        </span>
        {recentFolders.length > 0 && (
          <label className="recent-picker">
            <span>{t("selection.recent")}</span>
            <select
              defaultValue=""
              onChange={(event) => {
                if (event.target.value) onSelectRecent(event.target.value);
                event.target.value = "";
              }}
            >
              <option value="">{t("selection.recentPlaceholder")}</option>
              {recentFolders.map((path) => (
                <option key={path} value={path}>{path}</option>
              ))}
            </select>
          </label>
        )}
      </div>
    </section>
  );
}

import { FileAudio2, FilePlus2, FolderOpen, X } from "lucide-react";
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
}: SelectionPanelProps) {
  const { t, formatBytes, formatNumber } = useI18n();
  return (
    <section className="selection-panel" aria-label={t("selection.sharedFiles")}>
      <div className="drop-zone" onClick={onChooseFiles} aria-label={t("selection.dropZone")}>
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
        </button>
        <button
          type="button"
          className="button-secondary"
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

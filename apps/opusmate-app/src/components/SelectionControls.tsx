import { FileAudio2, FilePlus2, FolderOpen, X } from "lucide-react";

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
          aria-invalid={Boolean(validation?.startsWith("No existe"))}
          title={title}
          readOnly={readOnly}
        />
        {picker === "both" && onChooseFiles && (
          <button type="button" className="icon-button" onClick={onChooseFiles} title="Elegir archivos">
            <FilePlus2 size={16} />
            <span>Archivos</span>
          </button>
        )}
        <button type="button" className="icon-button" onClick={onChooseFolder} title="Elegir carpeta">
          <FolderOpen size={16} />
          <span>{picker === "folder" ? "Elegir carpeta" : "Carpeta"}</span>
        </button>
      </div>
      {validation && (
        <small className={`path-validation ${validation.startsWith("No existe") ? "invalid" : ""}`}>
          {validation}
        </small>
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
  return (
    <section className="selection-panel" aria-label="Archivos compartidos">
      <div
        className="drop-zone"
        onClick={onChooseFiles}
        aria-label="Zona para añadir archivos de audio"
      >
        <button type="button" className="drop-target" onClick={(event) => { event.stopPropagation(); onChooseFiles(); }}>
          <div className="drop-icon"><FileAudio2 size={19} /></div>
          <div className="drop-copy">
            <strong>{summary.valid_files ? `${summary.valid_files.toLocaleString("es-ES")} archivos de audio` : "Añade música a tu espacio"}</strong>
            <span>
              {summary.valid_files
                ? `${formatBytes(summary.total_bytes)} · ${summary.ignored_files.toLocaleString("es-ES")} ignorados`
                : "Haz clic para elegir archivos o suelta archivos y carpetas aquí"}
            </span>
            {summary.paths.length > 0 && (
              <span className="selection-preview">
                {summary.paths.slice(0, 3).map((path) => path.split(/[\\/]/).pop()).join(" · ")}
                {summary.paths.length > 3 ? ` · +${(summary.paths.length - 3).toLocaleString("es-ES")} más` : ""}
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
          <FilePlus2 size={15} /> Elegir archivos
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
          <FolderOpen size={15} /> Elegir carpeta
        </button>
        {summary.valid_files > 0 && (
          <button
            type="button"
            className="icon-button clear-selection"
            onClick={(event) => {
              event.stopPropagation();
              onClear();
            }}
            title="Vaciar selección compartida"
          >
            <X size={15} />
          </button>
        )}
      </div>
      <div className="selection-meta">
        <span>
          {summary.paths.length > 0
            ? `${summary.paths.length.toLocaleString("es-ES")} pistas disponibles en todas las secciones`
            : "La selección estará disponible en todas las secciones"}
        </span>
        {recentFolders.length > 0 && (
          <label className="recent-picker">
            <span>Recientes</span>
            <select
              defaultValue=""
              onChange={(event) => {
                if (event.target.value) onSelectRecent(event.target.value);
                event.target.value = "";
              }}
            >
              <option value="">Carpetas recientes…</option>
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

export function formatBytes(bytes: number): string {
  if (bytes < 1000) return `${bytes} B`;
  const units = ["kB", "MB", "GB", "TB"];
  let value = bytes / 1000;
  let unitIndex = 0;
  while (value >= 1000 && unitIndex < units.length - 1) {
    value /= 1000;
    unitIndex += 1;
  }
  return `${value.toFixed(value >= 10 ? 1 : 2)} ${units[unitIndex]}`;
}

import { convertFileSrc, invoke, isTauri } from "@tauri-apps/api/core";
import { open, save } from "@tauri-apps/plugin-dialog";
import { Check, ChevronDown, FolderOpen, RotateCcw, WandSparkles } from "lucide-react";
import { useEffect, useMemo, useRef, useState } from "react";
import type { AppSettings } from "./SettingsPanel";

type SectionName = "Comparar" | "Biblioteca" | "Marcas de agua" | "Metadatos" | "Carátulas" | "Duplicados";
type OptionValue = string | boolean | number | string[];
type Options = Record<string, OptionValue>;

interface ToolChange {
  id: string;
  path: string;
  field: string;
  before: string;
  after: string;
  detail: string;
  selected: boolean;
}

interface ToolAnalysis {
  operation: string;
  summary: string;
  rows: ToolChange[];
  detail: Record<string, unknown> | null;
}

interface FeatureWorkbenchProps {
  section: SectionName;
  paths: string[];
  settings?: AppSettings | null;
  onUndoAvailabilityChange?: (available: boolean) => void;
  onNotice: (kind: "success" | "error" | "info", text: string) => void;
}

const operations: Record<SectionName, { id: string; label: string }[]> = {
  Comparar: [{ id: "compare", label: "Comparar original y conversión" }],
  Biblioteca: [
    { id: "corrupt", label: "Detectar archivos dañados" },
    { id: "fake-lossless", label: "Detectar falsos lossless" },
    { id: "playlist", label: "Crear lista M3U" },
    { id: "organize", label: "Organizar por artista y álbum" },
    { id: "cue", label: "Dividir álbum CUE a Opus" },
    { id: "report", label: "Exportar informe" },
    { id: "normalize-r128", label: "Normalizar Opus (R128)" },
  ],
  "Marcas de agua": [{ id: "watermarks", label: "Detectar marcas y promocionales" }],
  Metadatos: [
    { id: "metadata-normalize", label: "Normalizar texto" },
    { id: "metadata-autofill", label: "Completar desde el nombre" },
    { id: "metadata-incomplete", label: "Revisar campos incompletos" },
    { id: "metadata-prune", label: "Limpiar campos no deseados" },
    { id: "metadata-rename", label: "Renombrar según metadatos" },
    { id: "metadata-edit", label: "Editar un campo" },
  ],
  Carátulas: [
    { id: "covers-missing", label: "Buscar carátulas ausentes online" },
    { id: "covers-remove", label: "Quitar carátulas" },
    { id: "covers-extract", label: "Extraer imágenes" },
    { id: "covers-fetch", label: "Buscar e insertar carátulas" },
    { id: "covers-embed", label: "Insertar una imagen" },
    { id: "covers-resize", label: "Redimensionar una imagen" },
  ],
  Duplicados: [{ id: "duplicates", label: "Buscar duplicados" }],
};

const fieldOptions = [
  ["artist", "Artista"],
  ["albumartist", "Artista del álbum"],
  ["title", "Título"],
  ["album", "Álbum"],
  ["genre", "Género"],
  ["year", "Año"],
  ["track", "Pista"],
  ["comment", "Comentario"],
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
  moveFiles: false,
  maxDimension: 1000,
};

const rowHeight = 62;
const viewportHeight = 434;

export function FeatureWorkbench({ section, paths, settings, onUndoAvailabilityChange, onNotice }: FeatureWorkbenchProps) {
  const [operation, setOperation] = useState(operations[section][0].id);
  const [options, setOptions] = useState<Options>(defaultOptions);
  const [analysis, setAnalysis] = useState<ToolAnalysis | null>(null);
  const [busy, setBusy] = useState(false);
  const [undoAvailable, setUndoAvailable] = useState(false);
  const [scrollTop, setScrollTop] = useState(0);

  useEffect(() => {
    if (!settings) return;
    setOptions((current) => ({
      ...current,
      outputDirectory: current.outputDirectory || settings.output_directory || "",
      ffmpeg: current.ffmpeg || settings.ffmpeg_path || "",
      rules: current.rules || settings.rules_path || "",
      targetLufs: settings.target_lufs,
    }));
  }, [settings?.ffmpeg_path, settings?.output_directory, settings?.rules_path, settings?.target_lufs]);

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
    setOptions((current) => ({ ...current, [key]: value }));
  }

  async function pickPath(key: string, extensions?: string[], directory = false) {
    if (!isTauri()) {
      onNotice("info", "El selector de rutas está disponible en la aplicación de escritorio.");
      return;
    }
    try {
      const selected = await open({
        multiple: false,
        directory,
        filters: extensions?.length ? [{ name: "Archivos compatibles", extensions }] : undefined,
      });
      if (typeof selected === "string") setOption(key, selected);
    } catch (error) {
      onNotice("error", `No se pudo elegir la ruta: ${String(error)}`);
    }
  }

  async function pickOutput(key: string, extension: string, label: string) {
    if (!isTauri()) {
      onNotice("info", "El selector de salida está disponible en la aplicación de escritorio.");
      return;
    }
    try {
      const selected = await save({ filters: [{ name: label, extensions: [extension] }] });
      if (selected) setOption(key, selected);
    } catch (error) {
      onNotice("error", `No se pudo elegir la salida: ${String(error)}`);
    }
  }

  async function analyze() {
    if (!isTauri()) {
      onNotice("info", "El análisis conectado al núcleo requiere OpusMate de escritorio.");
      return;
    }
    if (paths.length === 0 && !["cue", "covers-resize"].includes(operation)) {
      onNotice("error", "Añade archivos de audio en la selección compartida antes de analizar.");
      return;
    }
    setBusy(true);
    setUndoAvailable(false);
    try {
      const result = await invoke<ToolAnalysis>("analyze_tool", {
        operation,
        paths,
        options: optionsForOperation(),
      });
      setAnalysis(result);
      setScrollTop(0);
      onNotice("success", result.summary);
    } catch (error) {
      onNotice("error", `No se pudo analizar: ${String(error)}`);
    } finally {
      setBusy(false);
    }
  }

  async function applySelected() {
    if (!analysis || isReadOnly) return;
    const changes = analysis.rows.filter((row) => row.selected);
    if (changes.length === 0) {
      onNotice("error", "Selecciona al menos un cambio para aplicar.");
      return;
    }
    if (!window.confirm(`¿Aplicar ${changes.length.toLocaleString("es-ES")} cambio(s)? Se guardará una copia para deshacer cuando corresponda.`)) {
      return;
    }
    setBusy(true);
    try {
      const result = await invoke<unknown>("apply_tool", {
        operation,
        changes,
        options: optionsForOperation(),
      });
      setUndoAvailable(true);
      onUndoAvailabilityChange?.(true);
      const detail = typeof result === "object" && result !== null && "updated" in result
        ? ` (${String((result as { updated: unknown }).updated)} actualizados)`
        : "";
      onNotice("success", `Operación completada${detail}.`);
    } catch (error) {
      onNotice("error", `No se pudo aplicar: ${String(error)}`);
    } finally {
      setBusy(false);
    }
  }

  async function undo() {
    if (!isTauri()) return;
    setBusy(true);
    try {
      await invoke("undo_last_operation");
      setUndoAvailable(false);
      onUndoAvailabilityChange?.(false);
      onNotice("success", "Se deshizo la última operación.");
    } catch (error) {
      onNotice("error", `No se pudo deshacer: ${String(error)}`);
    } finally {
      setBusy(false);
    }
  }

  function optionsForOperation(): Options {
    const current = { ...options };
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

  return (
    <section className="workbench-card">
      <div className="workbench-heading">
        <div>
          <div className="eyebrow">HERRAMIENTA DEL NÚCLEO</div>
          <h2>{operations[section].find((item) => item.id === operation)?.label}</h2>
          <p>Primero revisa una vista previa; no se modifica ningún archivo hasta que confirmes.</p>
        </div>
        {undoAvailable && (
          <button className="button-secondary" onClick={() => void undo()} disabled={busy}>
            <RotateCcw size={15} /> Deshacer
          </button>
        )}
      </div>

      <div className="workbench-controls">
        <label className="tool-select">
          <span>Herramienta</span>
          <select
            value={operation}
            onChange={(event) => {
              const nextOperation = event.target.value;
              setOperation(nextOperation);
              if (nextOperation === "metadata-prune") setOption("fields", []);
              if (nextOperation === "metadata-normalize" || nextOperation === "metadata-incomplete") {
                setOption("fields", ["artist", "title", "album", "genre"]);
              }
              if (nextOperation === "metadata-autofill") setOption("template", "{track:02} - {artist} - {title}");
              if (nextOperation === "metadata-rename") setOption("template", "{artist} - {title}");
              setAnalysis(null);
              setUndoAvailable(false);
            }}
          >
            {operations[section].map((item) => <option key={item.id} value={item.id}>{item.label}</option>)}
          </select>
          <ChevronDown size={15} aria-hidden="true" />
        </label>
        {renderOptions(operation, options, setOption, pickPath, pickOutput, paths)}
        <button className="button-primary" onClick={() => void analyze()} disabled={busy}>
          <WandSparkles size={16} /> {busy ? "Analizando…" : "Analizar"}
        </button>
      </div>

      {analysis ? (
        <div className="preview-card">
          <div className="preview-toolbar">
            <div><strong>{analysis.summary}</strong><span>{analysis.rows.length.toLocaleString("es-ES")} elemento(s) en la vista previa</span></div>
            <div className="preview-actions">
              <button className="button-secondary" onClick={() => selectAll(selectedCount !== analysis.rows.length)}>
                <Check size={14} /> {selectedCount === analysis.rows.length ? "Quitar selección" : "Seleccionar todo"}
              </button>
              {canApply && (
                <button className="button-primary" onClick={() => void applySelected()} disabled={busy}>
                  {busy ? "Aplicando…" : `Aplicar (${selectedCount.toLocaleString("es-ES")})`}
                </button>
              )}
            </div>
          </div>
          {operation === "compare" ? <ComparisonSummary detail={analysis.detail} /> : null}
          <div className="preview-table-scroll" onScroll={(event) => setScrollTop(event.currentTarget.scrollTop)}>
            {analysis.rows.length > 0 ? (
              <table className="preview-table">
                <thead><tr><th>APLICAR</th><th>ARCHIVO</th><th>CAMPO</th><th>ANTES</th><th>DESPUÉS / DETALLE</th></tr></thead>
                <tbody>
                  {virtualRows.top > 0 && <tr aria-hidden="true"><td colSpan={5} style={{ height: virtualRows.top, padding: 0 }} /></tr>}
                  {virtualRows.rows.map((row) => (
                    <tr key={row.id} className={row.selected ? "preview-row-selected" : ""}>
                      <td><input type="checkbox" checked={row.selected} onChange={() => toggleRow(row.id)} aria-label={`Seleccionar ${row.path}`} /></td>
                      <td title={row.path}>{row.path.split(/[\\/]/).pop() || row.path}<small>{row.path}</small></td>
                      <td>{row.field || "—"}</td>
                      <td title={row.before}>{row.before || "—"}</td>
                      <td title={row.detail}>{row.after || row.detail || "—"}{row.after && row.detail ? <small>{row.detail}</small> : null}</td>
                    </tr>
                  ))}
                  {virtualRows.bottom > 0 && <tr aria-hidden="true"><td colSpan={5} style={{ height: virtualRows.bottom, padding: 0 }} /></tr>}
                </tbody>
              </table>
            ) : (
              <div className="empty-state preview-empty"><Check size={23} /><strong>No se encontraron cambios</strong><span>Prueba otra herramienta o ajusta sus opciones.</span></div>
            )}
          </div>
        </div>
      ) : (
        <div className="empty-state preview-empty"><WandSparkles size={23} /><strong>Vista previa segura</strong><span>Analiza la selección para ver qué cambiaría antes de aplicar.</span></div>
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
) {
  switch (operation) {
    case "compare":
      return (
        <>
          <PathSelect label="Original" value={String(options.original || paths[0] || "")} paths={paths} onChange={(value) => setOption("original", value)} />
          <PathSelect label="Conversión" value={String(options.converted || paths[1] || "")} paths={paths} onChange={(value) => setOption("converted", value)} />
        </>
      );
    case "watermarks":
      return <><CheckOption label="Incluir nombres de archivo" checked={Boolean(options.includeFilenames)} onChange={(value) => setOption("includeFilenames", value)} /><PathInput label="Reglas TOML" value={String(options.rules || "")} onChange={(value) => setOption("rules", value)} onPick={() => void pickPath("rules", ["toml"])} /></>;
    case "metadata-normalize":
      return <><FieldChecks value={options.fields as string[]} setOption={setOption} /><PathInput label="Reglas TOML" value={String(options.rules || "")} onChange={(value) => setOption("rules", value)} onPick={() => void pickPath("rules", ["toml"])} /></>;
    case "metadata-autofill":
      return <><TextInput label="Plantilla" value={String(options.template)} onChange={(value) => setOption("template", value)} /><CheckOption label="Sobrescribir valores existentes" checked={Boolean(options.overwrite)} onChange={(value) => setOption("overwrite", value)} /></>;
    case "metadata-incomplete":
    case "metadata-prune":
      return <FieldChecks value={options.fields as string[]} setOption={setOption} />;
    case "metadata-rename":
      return <TextInput label="Plantilla de nombre" value={String(options.template)} onChange={(value) => setOption("template", value)} />;
    case "metadata-edit":
      return <><select aria-label="Campo" value={String(options.field || "artist")} onChange={(event) => setOption("field", event.target.value)}>{fieldOptions.map(([value, label]) => <option key={value} value={value}>{label}</option>)}</select><TextInput label="Nuevo valor" value={String(options.value || "")} onChange={(value) => setOption("value", value)} /></>;
    case "duplicates":
      return (
        <>
          <label className="option-field"><span>Comparar por</span><select value={String(options.mode)} onChange={(event) => setOption("mode", event.target.value)}><option value="hash">Contenido (hash)</option><option value="tags">Artista y título</option><option value="name">Nombre</option><option value="duration">Duración</option><option value="fingerprint">Huella acústica</option></select></label>
          <PathInput label="Carpeta recuperable" value={String(options.destination)} onChange={(value) => setOption("destination", value)} onPick={() => void pickPath("destination", undefined, true)} />
        </>
      );
    case "covers-missing":
    case "covers-fetch":
      return <PathInput label="Caché de búsquedas" value={String(options.cacheDatabase || "")} onChange={(value) => setOption("cacheDatabase", value)} onPick={() => void pickPath("cacheDatabase", ["sqlite3", "db"])} />;
    case "covers-remove":
      return null;
    case "covers-extract":
      return <PathInput label="Carpeta de imágenes" value={String(options.outputDirectory)} onChange={(value) => setOption("outputDirectory", value)} onPick={() => void pickPath("outputDirectory", undefined, true)} />;
    case "covers-embed":
      return <PathInput label="Imagen" value={String(options.image || "")} onChange={(value) => setOption("image", value)} onPick={() => void pickPath("image", ["jpg", "jpeg", "png", "webp"])} />;
    case "covers-resize":
      return <><PathInput label="Imagen" value={String(options.image || "")} onChange={(value) => setOption("image", value)} onPick={() => void pickPath("image", ["jpg", "jpeg", "png", "webp"])} /><TextInput label="Dimensión máxima" value={String(options.maxDimension)} onChange={(value) => setOption("maxDimension", Number(value))} /><PathInput label="Salida" value={String(options.output || "")} onChange={(value) => setOption("output", value)} onPick={() => void pickOutput("output", "jpg", "Imagen JPEG")} /></>;
    case "organize":
      return <><PathInput label="Destino" value={String(options.destination)} onChange={(value) => setOption("destination", value)} onPick={() => void pickPath("destination", undefined, true)} /><TextInput label="Plantilla" value={String(options.template)} onChange={(value) => setOption("template", value)} /><CheckOption label="Mover en vez de copiar" checked={Boolean(options.moveFiles)} onChange={(value) => setOption("moveFiles", value)} /></>;
    case "playlist":
      return <><PathInput label="Base relativa" value={String(options.baseDirectory || "")} onChange={(value) => setOption("baseDirectory", value)} onPick={() => void pickPath("baseDirectory", undefined, true)} /><PathInput label="Guardar lista" value={String(options.output || "")} onChange={(value) => setOption("output", value)} onPick={() => void pickOutput("output", "m3u", "Lista M3U")} /></>;
    case "cue":
      return <><PathInput label="Archivo CUE" value={String(options.cuePath || "")} onChange={(value) => setOption("cuePath", value)} onPick={() => void pickPath("cuePath", ["cue"])} /><PathInput label="Imagen del álbum (opcional)" value={String(options.image || "")} onChange={(value) => setOption("image", value)} onPick={() => void pickPath("image", ["jpg", "jpeg", "png", "webp"])} /><PathInput label="Carpeta de salida (opcional)" value={String(options.outputDirectory || "")} onChange={(value) => setOption("outputDirectory", value)} onPick={() => void pickPath("outputDirectory", undefined, true)} /></>;
    case "normalize-r128":
      return <TextInput label="Objetivo LUFS" value={String(options.targetLufs)} onChange={(value) => setOption("targetLufs", Number(value))} />;
    case "convert":
      return <><select aria-label="Formato" value={String(options.format)} onChange={(event) => setOption("format", event.target.value)}><option value="opus">Opus</option><option value="mp3">MP3</option><option value="aac">AAC</option><option value="flac">FLAC</option></select><select aria-label="Calidad" value={String(options.quality)} onChange={(event) => setOption("quality", event.target.value)}><option value="auto">Auto</option>{[64, 96, 128, 160, 192, 256].map((value) => <option key={value} value={value}>{value} kbps</option>)}</select><PathInput label="Salida" value={String(options.outputDirectory)} onChange={(value) => setOption("outputDirectory", value)} onPick={() => void pickPath("outputDirectory", undefined, true)} /></>;
    case "corrupt":
      return <PathInput label="FFmpeg (opcional)" value={String(options.ffmpeg || "")} onChange={(value) => setOption("ffmpeg", value)} onPick={() => void pickPath("ffmpeg", ["exe"])} />;
    case "fake-lossless":
      return <><TextInput label="Umbral espectral (Hz)" value={String(options.thresholdHz || 16000)} onChange={(value) => setOption("thresholdHz", Number(value))} /><PathInput label="FFmpeg (opcional)" value={String(options.ffmpeg || "")} onChange={(value) => setOption("ffmpeg", value)} onPick={() => void pickPath("ffmpeg", ["exe"])} /></>;
    case "report":
      return <><select aria-label="Formato" value={String(options.format)} onChange={(event) => setOption("format", event.target.value)}><option value="json">JSON</option><option value="csv">CSV</option></select><PathInput label="Guardar informe" value={String(options.output || "")} onChange={(value) => setOption("output", value)} onPick={() => void pickOutput("output", String(options.format) === "csv" ? "csv" : "json", "Informe")} /></>;
    default:
      return null;
  }
}

function PathSelect({ label, value, paths, onChange }: { label: string; value: string; paths: string[]; onChange: (value: string) => void }) {
  return <label className="option-field"><span>{label}</span><select value={value} onChange={(event) => onChange(event.target.value)}>{paths.map((path) => <option key={path} value={path}>{path.split(/[\\/]/).pop()}</option>)}</select></label>;
}

function PathInput({ label, value, onChange, onPick }: { label: string; value: string; onChange: (value: string) => void; onPick: () => void }) {
  return <label className="option-field"><span>{label}</span><div className="option-path"><input value={value} onChange={(event) => onChange(event.target.value)} /><button type="button" className="icon-button" onClick={onPick} aria-label={`Elegir ${label}`}><FolderOpen size={15} /></button></div></label>;
}

function TextInput({ label, value, onChange }: { label: string; value: string; onChange: (value: string) => void }) {
  return <label className="option-field"><span>{label}</span><input value={value} onChange={(event) => onChange(event.target.value)} /></label>;
}

function CheckOption({ label, checked, onChange }: { label: string; checked: boolean; onChange: (value: boolean) => void }) {
  return <label className="option-check"><input type="checkbox" checked={checked} onChange={(event) => onChange(event.target.checked)} />{label}</label>;
}

function FieldChecks({ value, setOption }: { value: string[]; setOption: (key: string, value: OptionValue) => void }) {
  return <div className="field-check-list" aria-label="Campos de metadatos">
    {fieldOptions.map(([field, label]) => (
      <label key={field}><input type="checkbox" checked={value.includes(field)} onChange={(event) => setOption("fields", event.target.checked ? [...value, field] : value.filter((item) => item !== field))} />{label}</label>
    ))}
  </div>;
}

function ComparisonSummary({ detail }: { detail: Record<string, unknown> | null }) {
  if (!detail) return null;
  const originalRef = useRef<HTMLAudioElement>(null);
  const convertedRef = useRef<HTMLAudioElement>(null);
  const timeRef = useRef(0);
  const [playing, setPlaying] = useState<"original" | "converted" | null>(null);
  const [playError, setPlayError] = useState("");
  const originalPath = String(detail.original ?? "");
  const convertedPath = String(detail.converted ?? "");
  const originalUrl = isTauri() ? convertFileSrc(originalPath) : "";
  const convertedUrl = isTauri() ? convertFileSrc(convertedPath) : "";
  const maxBytes = Math.max(Number(detail.original_bytes) || 0, Number(detail.converted_bytes) || 0, 1);
  const sizeBars = [
    { label: "Original", bytes: Number(detail.original_bytes) || 0 },
    { label: "Opus", bytes: Number(detail.converted_bytes) || 0 },
  ];

  async function play(source: "original" | "converted") {
    const active = source === "original" ? originalRef.current : convertedRef.current;
    const inactive = source === "original" ? convertedRef.current : originalRef.current;
    if (!active) return;
    inactive?.pause();
    active.currentTime = timeRef.current;
    setPlayError("");
    try {
      await active.play();
      setPlaying(source);
    } catch (error) {
      setPlayError(`No se pudo reproducir el archivo: ${String(error)}`);
    }
  }

  function pause() {
    originalRef.current?.pause();
    convertedRef.current?.pause();
    setPlaying(null);
  }

  const metrics = [
    ["Tamaño original", formatSize(Number(detail.original_bytes))],
    ["Tamaño Opus", formatSize(Number(detail.converted_bytes))],
    ["Ahorro", detail.reduction_percent == null ? "—" : `${Number(detail.reduction_percent).toFixed(1)} %`],
    ["Bitrate", `${detail.original_bitrate_kbps ?? "—"} → ${detail.converted_bitrate_kbps ?? "—"} kbps`],
    ["Diferencia espectral", detail.spectral_difference == null ? "—" : Number(detail.spectral_difference).toFixed(4)],
    ["Cambio de loudness", detail.loudness_delta_lufs == null ? "—" : `${Number(detail.loudness_delta_lufs).toFixed(2)} LUFS`],
  ];
  return (
    <>
      <div className="comparison-metrics">{metrics.map(([label, value]) => <div key={label}><span>{label}</span><strong>{value}</strong></div>)}</div>
      <div className="comparison-player">
        <div className="size-bars" aria-label="Comparación visual de tamaños">
          {sizeBars.map(({ label, bytes }) => <div key={label}><span>{label}</span><i><b style={{ width: `${(bytes / maxBytes) * 100}%` }} /></i></div>)}
        </div>
        <div className="ab-controls">
          <span>Escucha A/B sincronizada</span>
          <button className={`button-secondary ${playing === "original" ? "ab-active" : ""}`} onClick={() => void play("original")} disabled={!isTauri()}>A · Original</button>
          <button className={`button-secondary ${playing === "converted" ? "ab-active" : ""}`} onClick={() => void play("converted")} disabled={!isTauri()}>B · Opus</button>
          <button className="icon-button" onClick={pause} disabled={!playing}>Pausar</button>
        </div>
        <audio ref={originalRef} src={originalUrl} preload="metadata" onTimeUpdate={(event) => { timeRef.current = event.currentTarget.currentTime; }} onEnded={() => setPlaying(null)} />
        <audio ref={convertedRef} src={convertedUrl} preload="metadata" onTimeUpdate={(event) => { timeRef.current = event.currentTarget.currentTime; }} onEnded={() => setPlaying(null)} />
        {playError ? <small className="comparison-play-error">{playError}</small> : null}
        {!isTauri() ? <small className="comparison-play-error">La reproducción sincronizada está disponible en la aplicación de escritorio.</small> : null}
      </div>
    </>
  );
}

function formatSize(bytes: number) {
  if (!Number.isFinite(bytes)) return "—";
  const units = ["B", "kB", "MB", "GB", "TB"];
  let value = bytes;
  let unit = 0;
  while (value >= 1000 && unit < units.length - 1) {
    value /= 1000;
    unit += 1;
  }
  return `${value.toFixed(unit ? 1 : 0)} ${units[unit]}`;
}

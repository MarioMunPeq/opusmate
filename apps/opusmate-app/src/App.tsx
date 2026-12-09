import { invoke } from "@tauri-apps/api/core";
import { AnimatePresence, motion } from "framer-motion";
import {
  AudioLines,
  ChartNoAxesCombined,
  Disc3,
  FolderOpen,
  Image,
  Library,
  ListMusic,
  Search,
  Settings2,
  Shield,
  Tags,
  Trash2,
} from "lucide-react";
import { useMemo, useState } from "react";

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

const database = "opusmate-library.sqlite3";

function App() {
  const [section, setSection] = useState<Section>("Biblioteca");
  const [folder, setFolder] = useState("");
  const [search, setSearch] = useState("");
  const [tracks, setTracks] = useState<Track[]>([]);
  const [stats, setStats] = useState<LibraryStats | null>(null);
  const [status, setStatus] = useState("");
  const [busy, setBusy] = useState(false);
  const [convertSource, setConvertSource] = useState("");
  const [convertDestination, setConvertDestination] = useState("");
  const [convertFormat, setConvertFormat] = useState("opus");
  const [bitrate, setBitrate] = useState(128);
  const [activeJob, setActiveJob] = useState("");

  const filteredTracks = useMemo(() => {
    const query = search.trim().toLocaleLowerCase();
    return query
      ? tracks.filter((track) =>
          [track.artist, track.title, track.album, track.path]
            .join(" ")
            .toLocaleLowerCase()
            .includes(query),
        )
      : tracks;
  }, [search, tracks]);

  async function scan() {
    if (!folder.trim()) {
      setStatus("Indica la carpeta que quieres escanear.");
      return;
    }
    setBusy(true);
    setStatus("");
    try {
      const summary = await invoke<ScanSummary>("scan_music_library", {
        folder: folder.trim(),
        database,
      });
      const [nextStats, nextTracks] = await Promise.all([
        invoke<LibraryStats>("get_library_stats", { database }),
        invoke<Track[]>("list_library_tracks", { database, search: null, limit: 500 }),
      ]);
      setStats(nextStats);
      setTracks(nextTracks);
      setStatus(
        `Escaneo listo: ${summary.added} nuevas, ${summary.updated} modificadas y ${summary.warnings} con avisos.`,
      );
    } catch (error) {
      setStatus(`No se pudo completar el escaneo: ${String(error)}`);
    } finally {
      setBusy(false);
    }
  }

  async function convert() {
    if (!convertSource.trim() || !convertDestination.trim()) {
      setStatus("Indica el archivo original y la ruta de salida.");
      return;
    }
    const jobId = crypto.randomUUID();
    setActiveJob(jobId);
    setStatus("Conversión iniciada…");
    try {
      const result = await invoke<{ status: string; destination: string }>("convert_track", {
        jobId,
        source: convertSource.trim(),
        destination: convertDestination.trim(),
        format: convertFormat,
        bitrateKbps: bitrate,
      });
      setStatus(`Conversión ${result.status.toLocaleLowerCase()}: ${result.destination}`);
    } catch (error) {
      setStatus(`No se pudo completar la conversión: ${String(error)}`);
    } finally {
      setActiveJob("");
    }
  }

  async function cancelConversion() {
    if (!activeJob) return;
    try {
      await invoke("cancel_operation", { jobId: activeJob });
      setStatus("Cancelando la conversión…");
    } catch (error) {
      setStatus(`No se pudo cancelar: ${String(error)}`);
    }
  }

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
            >
              <Icon size={18} strokeWidth={1.8} />
              <span>{name}</span>
              {name === "Biblioteca" && tracks.length > 0 && (
                <span className="nav-count">{tracks.length}</span>
              )}
            </button>
          ))}
        </nav>
        <div className="sidebar-bottom">
          <div className="storage-label"><span>Tu colección</span><span>{stats?.total ?? 0} pistas</span></div>
          <div className="storage-track"><i style={{ width: stats?.total ? "64%" : "4%" }} /></div>
          <div className="sidebar-foot"><ListMusic size={15} /> Biblioteca local</div>
        </div>
      </aside>

      <section className="workspace">
        <header className="topbar">
          <div className="breadcrumbs">OpusMate <span>/</span> {section}</div>
          <button className="avatar" aria-label="Ajustes de usuario" onClick={() => setSection("Ajustes")}>M</button>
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
                <p className="subtitle">Organiza y cuida tu colección musical desde un solo lugar.</p>
              </div>
              {section === "Biblioteca" && (
                <button className="button-primary" onClick={scan} disabled={busy}>
                  <FolderOpen size={17} /> {busy ? "Escaneando…" : "Escanear carpeta"}
                </button>
              )}
              {section === "Convertir" && (
                <button className="button-primary" onClick={convert} disabled={Boolean(activeJob)}>
                  <AudioLines size={17} /> {activeJob ? "Convirtiendo…" : "Iniciar conversión"}
                </button>
              )}
            </div>

            {section === "Biblioteca" ? (
              <>
                <div className="scan-panel">
                  <div className="scan-icon"><Library size={19} /></div>
                  <div className="scan-copy">
                    <strong>Escaneo incremental</strong>
                    <span>Solo se vuelven a analizar archivos nuevos o modificados.</span>
                  </div>
                  <label className="folder-input">
                    <span className="sr-only">Ruta de la carpeta de música</span>
                    <input
                      value={folder}
                      onChange={(event) => setFolder(event.target.value)}
                      onKeyDown={(event) => event.key === "Enter" && void scan()}
                      placeholder="Ruta de la carpeta de música…"
                    />
                  </label>
                  <button className="button-secondary" onClick={scan} disabled={busy}>
                    {busy ? "Analizando…" : "Analizar"}
                  </button>
                </div>

                <div className="stats-grid">
                  <StatCard label="Pistas en biblioteca" value={stats?.total ?? 0} meta="Índice local" />
                  <StatCard label="Ya convertidas" value={stats?.converted ?? 0} meta="Listas en Opus" />
                  <StatCard label="Por revisar" value={stats?.pending ?? 0} meta="Pendientes de conversión" />
                  <StatCard
                    label="Espacio ocupado"
                    value={stats ? `${(stats.total_bytes / 1_000_000_000).toFixed(2)} GB` : "—"}
                    meta="Tamaño de originales"
                  />
                </div>

                <div className="table-card">
                  <div className="table-heading">
                    <div><h2>Tu colección</h2><span>{filteredTracks.length} pistas visibles</span></div>
                    <label className="search-box">
                      <Search size={16} />
                      <input value={search} onChange={(event) => setSearch(event.target.value)} placeholder="Buscar pistas…" />
                    </label>
                  </div>
                  <div className="table-scroll">
                    <table>
                      <thead><tr><th>PISTA</th><th>ARTISTA</th><th>ÁLBUM</th><th>PORTADA</th><th>BITRATE</th><th>AVISOS</th></tr></thead>
                      <tbody>
                        <AnimatePresence initial={false}>
                          {filteredTracks.map((track) => (
                            <motion.tr key={track.path} initial={{ opacity: 0 }} animate={{ opacity: 1 }} exit={{ opacity: 0 }}>
                              <td><div className="track-cell"><div className="track-art"><AudioLines size={15} /></div><div><strong>{track.title || "Título desconocido"}</strong><small>{track.path}</small></div></div></td>
                              <td>{track.artist || "—"}</td>
                              <td>{track.album || "—"}</td>
                              <td><span className={`cover-pill ${track.has_cover ? "yes" : ""}`}>{track.has_cover ? "Sí" : "No"}</span></td>
                              <td>{track.bitrate_kbps ? `${track.bitrate_kbps} kbps` : "—"}</td>
                              <td>{track.warning ? <span className="warning-dot" title={track.warning}>Aviso</span> : "—"}</td>
                            </motion.tr>
                          ))}
                        </AnimatePresence>
                      </tbody>
                    </table>
                    {filteredTracks.length === 0 && (
                      <div className="empty-state"><Library size={26} /><strong>Tu biblioteca empieza aquí</strong><span>Indica una carpeta y analiza tus pistas para crear el índice local.</span></div>
                    )}
                  </div>
                </div>
              </>
            ) : section === "Convertir" ? (
              <div className="convert-panel">
                <div className="convert-intro">
                  <div className="convert-icon"><AudioLines size={22} /></div>
                  <div><strong>Convierte sin sobrescribir el original</strong><span>Las tareas se ejecutan en segundo plano y se pueden cancelar.</span></div>
                </div>
                <div className="convert-fields">
                  <label>Archivo de origen<input value={convertSource} onChange={(event) => setConvertSource(event.target.value)} placeholder="C:\Música\pista.flac" /></label>
                  <label>Archivo de salida<input value={convertDestination} onChange={(event) => setConvertDestination(event.target.value)} placeholder="C:\Música\Opus\pista.opus" /></label>
                  <label>Formato<select value={convertFormat} onChange={(event) => setConvertFormat(event.target.value)}><option value="opus">Opus</option><option value="mp3">MP3</option><option value="aac">AAC</option><option value="flac">FLAC</option></select></label>
                  <label>Calidad<select value={bitrate} onChange={(event) => setBitrate(Number(event.target.value))}><option value={64}>64 kbps</option><option value={96}>96 kbps</option><option value={128}>128 kbps</option><option value={160}>160 kbps</option><option value={192}>192 kbps</option><option value={256}>256 kbps</option></select></label>
                </div>
                <div className="convert-footer">
                  <span>El núcleo verificará el bitrate de origen y conservará la carátula si está disponible.</span>
                  {activeJob && <button className="button-secondary" onClick={cancelConversion}><Trash2 size={15} /> Cancelar</button>}
                </div>
              </div>
            ) : (
              <div className="empty-state section-empty">
                {section === "Duplicados" ? <Trash2 size={26} /> : <Disc3 size={26} />}
                <strong>{section} está lista para conectarse al núcleo</strong>
                <span>Las operaciones de biblioteca ya se ejecutan sin bloquear la interfaz.</span>
              </div>
            )}
            {status && <div className="status-message" role="status">{status}</div>}
          </motion.div>
        </div>
      </section>
    </main>
  );
}

function StatCard({ label, value, meta }: { label: string; value: string | number; meta: string }) {
  return <article className="stat-card"><span>{label}</span><strong>{value}</strong><small>{meta}</small></article>;
}

export default App;

import type { Page } from "@playwright/test";

export async function installVisualAuditFixtures(page: Page, language: "en" | "es" = "en") {
  await page.addInitScript((locale) => {
    type AuditWindow = typeof window & {
      isTauri?: boolean;
      __auditScenario?: "normal" | "empty" | "error";
      __auditEmit?: (event: string, payload: unknown) => number;
      __TAURI_INTERNALS__?: {
        metadata: { currentWindow: { label: string }; currentWebview: { label: string } };
        invoke: (command: string, args?: Record<string, unknown>) => Promise<unknown>;
        transformCallback: (callback: (...args: unknown[]) => void) => number;
        convertFileSrc: () => string;
      };
    };
    const auditWindow = window as AuditWindow;
    const sourcePaths = [
      "C:\\Audio\\Night Drive\\01 - Echos.wav",
      "C:\\Audio\\Night Drive\\02 - Shimmer.mp3",
      "C:\\Audio\\Night Drive\\03 - Afterglow.flac",
    ];
    const tracks = [
      { path: sourcePaths[0], status: "pending", artist: "Mara Sol", title: "Echos", album: "Night Drive", has_cover: true, bitrate_kbps: 1411, warning: null },
      { path: sourcePaths[1], status: "converted", artist: "Mara Sol", title: "Shimmer (Live Edit)", album: "Night Drive — Sessions", has_cover: false, bitrate_kbps: 192, warning: "lossy_source" },
      { path: sourcePaths[2], status: "pending", artist: "Northline Ensemble", title: "Afterglow, Part II", album: "A Long Way Home", has_cover: true, bitrate_kbps: 882, warning: null },
    ];
    const settings = {
      bitrate_kbps: 128, format: "opus", output_directory: "C:\\Audio\\Converted", filename_template: "{artist} - {title}",
      target_lufs: -18, normalize: true, clean_tags: true, copy_covers: true, theme: "dark", ffmpeg_path: null,
      rules_path: null, language: locale, check_updates: true, shutdown_on_finish: false, simulate_only: false, undo_retention_days: 30,
    };
    let callbackId = 0;
    const callbacks = new Map<number, (...args: unknown[]) => void>();
    const listeners = new Map<string, number[]>();
    const transformCallback = (callback: (...args: unknown[]) => void) => {
      const id = ++callbackId;
      callbacks.set(id, callback);
      return id;
    };
    const fieldFor = (operation: string) => operation.startsWith("metadata-") ? "analysis.metadata.edit"
      : operation === "watermarks" ? "analysis.watermarks"
        : operation === "duplicates" ? "analysis.duplicates"
          : operation.startsWith("covers-") ? "analysis.covers.selected"
            : operation === "normalize-r128" ? "analysis.r128"
              : operation === "compare" ? "analysis.compare.reduction"
                : operation === "convert" ? "analysis.convert"
                  : operation === "report" ? "analysis.report"
                    : operation === "organize" ? "analysis.organize"
                      : operation === "playlist" ? "analysis.playlist"
                        : operation === "cue" ? "analysis.cue"
                          : operation === "fake-lossless" ? "analysis.fakeLossless"
                            : "analysis.corrupt";
    const invoke = async (command: string, args: Record<string, unknown> = {}) => {
      if (command === "plugin:event|listen") {
        const event = String(args.event ?? "");
        const handler = Number(args.handler);
        listeners.set(event, [...(listeners.get(event) ?? []), handler]);
        return handler;
      }
      if (command === "plugin:event|unlisten") {
        const event = String(args.event ?? "");
        const handler = Number(args.eventId);
        listeners.set(event, (listeners.get(event) ?? []).filter((id) => id !== handler));
        return null;
      }
      if (command === "plugin:notification|is_permission_granted") return false;
      if (command === "startup_paths") return [sourcePaths[0], sourcePaths[1]];
      if (command === "app_paths") return { portable: true, dataDir: "C:\\AuditProfile\\data", database: "C:\\AuditProfile\\data\\library.sqlite3", config: "C:\\AuditProfile\\data\\config.toml", cacheDir: "C:\\AuditProfile\\data\\cache", backupsDir: "C:\\AuditProfile\\data\\backups", windowState: "C:\\AuditProfile\\data\\window.json", operationHistory: "C:\\AuditProfile\\data\\history.json", conversionQueue: "C:\\AuditProfile\\data\\queue.json" };
      if (command === "load_app_settings") return settings;
      if (command === "context_menu_status") return false;
      if (command === "get_operation_history") return [];
      if (command === "get_pending_conversion_queue") return null;
      if (command === "frontend_ready") return null;
      if (command === "get_library_stats") return { total: 3, total_bytes: 22_300_000, pending: 2, converted: 1 };
      if (command === "get_library_savings") return { original_bytes: 8_100_000, converted_bytes: 3_900_000, saved_bytes: 4_200_000, reduction_percent: 51.8, tracks: 1 };
      if (command === "list_library_tracks") return tracks;
      if (command === "inspect_selection") return { paths: args.paths ?? sourcePaths.slice(0, 2), selected_directories: [], valid_files: 2, total_bytes: 13_900_000, ignored_files: 0 };
      if (command === "preview_conversion_destination") return "C:\\Audio\\Converted\\Mara Sol - Echos.opus";
      if (command === "audio_visuals") return { peaks: Array.from({ length: 60 }, (_, index) => 0.22 + ((index * 17) % 70) / 100), spectrum: Array.from({ length: 24 }, (_, index) => 0.14 + ((index * 13) % 75) / 100), duration_seconds: 236, sample_rate: 48000 };
      if (command === "set_operation_paused" || command === "cancel_operation") return null;
      if (command === "analyze_tool") {
        if (auditWindow.__auditScenario === "error") throw new Error("Fixture analysis error");
        if (auditWindow.__auditScenario === "empty") return { operation: args.operation, summary: { key: fieldFor(String(args.operation)), params: { count: 0 }, count: 0 }, rows: [], detail: null };
        const operation = String(args.operation);
        return {
          operation,
          summary: { key: fieldFor(operation), params: { count: 2, marks: 2, renamed: 1, size: "4.2 MB", percent: "51.8" }, count: 2 },
          rows: sourcePaths.slice(0, 2).map((path, index) => ({
            id: `${operation}-${index}`, path, field: operation.startsWith("metadata-") ? "title" : "filename",
            field_label: { key: operation.startsWith("metadata-") ? "field.title" : "workbench.option.output" },
            before: index === 0 ? "Echos (DownloadSite)" : "Shimmer 2022 Final", after: index === 0 ? "Echos" : "Shimmer (Live Edit)",
            detail: { key: "", params: {} }, selected: true, target: path.replace(/\\.wav$|\\.mp3$/i, ".opus"),
          })),
          detail: operation === "compare" ? { original: sourcePaths[0], converted: sourcePaths[1], original_bytes: 8_100_000, converted_bytes: 3_900_000, original_bitrate_kbps: 1411, converted_bitrate_kbps: 128, reduction_percent: 51.8, loudness_delta_lufs: -0.8, spectral_difference: 0.0012 } : null,
        };
      }
      if (command === "apply_tool") return { simulated: false, plannedChanges: 2 };
      if (command === "undo_last_operation") return null;
      if (command === "convert_queue") {
        const sources = Array.isArray(args.sources) ? args.sources as string[] : sourcePaths.slice(0, 2);
        const items = sources.map((source, index) => ({
          source,
          destination: `C:\\Audio\\Converted\\${source.split(/[\\/]/).pop()?.replace(/\\.[^.]+$/, ".opus") ?? "track.opus"}`,
          status: index === 0 || sources.length === 1 ? "converted" : "error",
          error: index === 0 || sources.length === 1 ? null : "Fixture conversion failure",
        }));
        const converted = items.filter((item) => item.status === "converted").length;
        return { items, completed: items.length, converted, skipped: 0, failed: items.length - converted, total: items.length, cancelled: false, sourceBytes: 13_900_000, outputBytes: 4_200_000 };
      }
      return null;
    };
    Object.assign(auditWindow, {
      isTauri: true,
      __auditScenario: "normal",
      __TAURI_INTERNALS__: {
        metadata: { currentWindow: { label: "main" }, currentWebview: { label: "main" } },
        invoke,
        transformCallback,
        convertFileSrc: () => "data:image/svg+xml,%3Csvg xmlns='http://www.w3.org/2000/svg' width='2' height='2'%3E%3Crect width='2' height='2' fill='%23ff6a3d'/%3E%3C/svg%3E",
      },
      __auditEmit: (event: string, payload: unknown) => {
        const ids = listeners.get(event) ?? [];
        for (const id of ids) callbacks.get(id)?.({ event, payload, id });
        return ids.length;
      },
    });
    localStorage.setItem("opusmate.seenOnboarding", "true");
  }, language);
}

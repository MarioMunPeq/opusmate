import { createWriteStream } from "node:fs";
import { access, copyFile, mkdir, mkdtemp, readdir, readFile, rm, stat, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import path from "node:path";
import { pipeline } from "node:stream/promises";

const defaultArchiveUrl =
  "https://github.com/FFmpeg-Builds/FFmpeg-Builds/releases/download/latest/ffmpeg-n8.1-latest-win64-lgpl-8.1.zip";
// Solo se acepta un FFmpeg propio si es claramente más pequeño que el paquete
// LGPL completo. Ver docs/ffmpeg.md.
const trimmedArchiveUrl = process.env.OPUSMATE_FFMPEG_ARCHIVE?.trim();
const archiveUrl = trimmedArchiveUrl || defaultArchiveUrl;
const maxTrimmedBytes = 110 * 1024 * 1024;
const appRoot = path.resolve(import.meta.dirname, "..");
const resourceDirectory = path.join(appRoot, "src-tauri", "target", "ffmpeg-resources");
const scratchDirectory = await mkdtemp(path.join(tmpdir(), "opusmate-ffmpeg-"));
const archivePath = path.join(scratchDirectory, "ffmpeg.zip");
const extractedDirectory = path.join(scratchDirectory, "extracted");
const executableDestination = path.join(resourceDirectory, "ffmpeg.exe");
const licenseDestination = path.join(resourceDirectory, "FFMPEG-LICENSE.txt");

async function exists(file) {
  try {
    await access(file);
    return true;
  } catch {
    return false;
  }
}

/// `build.rs` crea marcadores para que cargo compile sin red; solo un binario
/// con tamaño real cuenta como FFmpeg preparado.
async function isPrepared() {
  if (!(await exists(executableDestination)) || !(await exists(licenseDestination))) return false;
  const details = await stat(executableDestination);
  return details.size > 1_000_000;
}

async function findFile(directory, name) {
  for (const entry of await readdir(directory, { withFileTypes: true })) {
    const entryPath = path.join(directory, entry.name);
    if (entry.isFile() && entry.name.toLowerCase() === name.toLowerCase()) return entryPath;
    if (entry.isDirectory()) {
      const nested = await findFile(entryPath, name);
      if (nested) return nested;
    }
  }
  return null;
}

try {
  if (await isPrepared()) {
    console.log("FFmpeg LGPL ya está preparado.");
  } else {
    const response = await fetch(archiveUrl, { redirect: "follow" });
    if (!response.ok || !response.body) {
      throw new Error(`Descarga de FFmpeg fallida (${response.status} ${response.statusText}).`);
    }
    await pipeline(response.body, createWriteStream(archivePath));
    await mkdir(extractedDirectory, { recursive: true });

    const escapedArchive = archivePath.replaceAll("'", "''");
    const escapedDestination = extractedDirectory.replaceAll("'", "''");
    const { execFileSync } = await import("node:child_process");
    execFileSync(
      "powershell.exe",
      [
        "-NoProfile",
        "-NonInteractive",
        "-Command",
        `Expand-Archive -LiteralPath '${escapedArchive}' -DestinationPath '${escapedDestination}' -Force`,
      ],
      { stdio: "inherit" },
    );

    const executable = await findFile(extractedDirectory, "ffmpeg.exe");
    const license = await findFile(extractedDirectory, "LICENSE.txt");
    if (!executable || !license) {
      throw new Error("El paquete de FFmpeg no contiene ffmpeg.exe o LICENSE.txt.");
    }

    await mkdir(resourceDirectory, { recursive: true });
    await copyFile(executable, executableDestination);
    const licenseText = await readFile(license, "utf8");
    await writeFile(
      licenseDestination,
      `${licenseText.trimEnd()}\n\nPaquete LGPL de FFmpeg-Builds (Windows x64).\nOrigen: ${archiveUrl}\n`,
      "utf8",
    );
    console.log("FFmpeg LGPL preparado como recurso de OpusMate.");
  }

  const details = await stat(executableDestination);
  const sizeMiB = details.size / (1024 * 1024);
  console.log(`FFmpeg listo: ${sizeMiB.toFixed(1)} MiB (${details.size} bytes).`);
  if (trimmedArchiveUrl && details.size >= maxTrimmedBytes) {
    throw new Error(
      `El FFmpeg recortado ocupa ${sizeMiB.toFixed(1)} MiB y no está significativamente por debajo de 127 MB. ` +
        "Usa el paquete LGPL completo o reduce más la compilación (ver docs/ffmpeg.md).",
    );
  }
} finally {
  await rm(scratchDirectory, { recursive: true, force: true });
}

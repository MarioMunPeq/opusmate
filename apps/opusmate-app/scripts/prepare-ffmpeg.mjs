import { execFileSync } from "node:child_process";
import { createHash } from "node:crypto";
import { createReadStream, createWriteStream } from "node:fs";
import {
  access,
  copyFile,
  mkdir,
  mkdtemp,
  readdir,
  readFile,
  rm,
  stat,
  writeFile,
} from "node:fs/promises";
import { tmpdir } from "node:os";
import path from "node:path";
import { pipeline } from "node:stream/promises";

import AdmZip from "adm-zip";

// Compilación fija de FFmpeg-Builds para que la descarga y el SHA-256 sean
// reproducibles. Si se actualiza, hay que cambiar la URL, el SHA, el tamaño
// mínimo y la clave de caché de los workflows.
const defaultArchiveUrl =
  "https://github.com/FFmpeg-Builds/FFmpeg-Builds/releases/download/autobuild-2026-12-12-12-49/ffmpeg-n8.1.4-18-g22b33bc196-win64-lgpl-8.1.zip";
const defaultArchiveSha256 =
  "8b43d6bc05e0a33522d25bcb85c8ac850a4d488e129160f4db833c260fe99066";
const defaultArchiveMinBytes = 150 * 1024 * 1024;
const customArchiveMinBytes = 1 * 1024 * 1024;
const maxTrimmedBytes = 110 * 1024 * 1024;
const maxDownloadAttempts = 3;
const downloadTimeoutMs = 5 * 60 * 1000;

const customArchiveUrl = process.env.OPUSMATE_FFMPEG_ARCHIVE?.trim();
const archiveUrl = customArchiveUrl || defaultArchiveUrl;
const expectedSha256 =
  process.env.OPUSMATE_FFMPEG_SHA256?.trim().toLowerCase() ||
  (customArchiveUrl ? null : defaultArchiveSha256);
const minimumArchiveBytes = customArchiveUrl
  ? customArchiveMinBytes
  : defaultArchiveMinBytes;

const appRoot = path.resolve(import.meta.dirname, "..");
const resourceDirectory = path.join(
  appRoot,
  "src-tauri",
  "target",
  "ffmpeg-resources",
);
const scratchDirectory = await mkdtemp(path.join(tmpdir(), "opusmate-ffmpeg-"));
const archivePath = path.join(scratchDirectory, "ffmpeg.zip");
const extractedDirectory = path.join(scratchDirectory, "extracted");
const executableDestination = path.join(resourceDirectory, "ffmpeg.exe");
const licenseDestination = path.join(resourceDirectory, "FFMPEG-LICENSE.txt");

function errorMessage(error) {
  return error instanceof Error ? error.message : String(error);
}

function delay(milliseconds) {
  return new Promise((resolve) => setTimeout(resolve, milliseconds));
}

async function exists(file) {
  try {
    await access(file);
    return true;
  } catch {
    return false;
  }
}

/// `build.rs` crea marcadores para que cargo compile sin red; solo un binario
/// con tamaño real y su aviso cuentan como FFmpeg preparado.
async function isPrepared() {
  if (!(await exists(executableDestination))) return false;
  if (!(await exists(licenseDestination))) return false;
  const executable = await stat(executableDestination);
  const license = await stat(licenseDestination);
  return executable.size > 1_000_000 && license.size > 0;
}

async function buildTrimmedWithMsys2() {
  if (process.platform !== "win32") return false;
  const msysRoot = process.env.MSYS2_ROOT?.trim() || "C:\\msys64";
  const bash = path.join(msysRoot, "usr", "bin", "bash.exe");
  if (!(await exists(bash))) return false;

  const drive = appRoot[0].toLowerCase();
  const posixAppRoot = `/${drive}${appRoot.slice(2).replaceAll("\\", "/")}`;
  const safeAppRoot = posixAppRoot.replaceAll("'", "'\\''");
  console.log("Compilando FFmpeg reducido con MSYS2 UCRT64…");
  execFileSync(
    bash,
    ["-lc", `cd '${safeAppRoot}' && ./scripts/build-ffmpeg-trimmed.sh`],
    {
      env: { ...process.env, MSYSTEM: "UCRT64" },
      stdio: "inherit",
      windowsHide: true,
    },
  );
  const executable = await stat(executableDestination);
  if (executable.size >= maxTrimmedBytes || !(await isPrepared())) {
    throw new Error(
      `La compilación de FFmpeg no cumple el umbral de tamaño (${executable.size} bytes).`,
    );
  }
  return true;
}

async function sha256File(file) {
  const hash = createHash("sha256");
  for await (const chunk of createReadStream(file)) {
    hash.update(chunk);
  }
  return hash.digest("hex");
}

async function downloadArchive() {
  let lastError = null;

  for (let attempt = 1; attempt <= maxDownloadAttempts; attempt += 1) {
    try {
      await rm(archivePath, { force: true });
      const response = await fetch(archiveUrl, {
        redirect: "follow",
        signal: AbortSignal.timeout(downloadTimeoutMs),
      });
      if (!response.ok || !response.body) {
        throw new Error(
          `respuesta HTTP ${response.status} ${response.statusText}`.trim(),
        );
      }
      console.log(
        `Descargando FFmpeg desde ${archiveUrl} (intento ${attempt}/${maxDownloadAttempts})…`,
      );
      await pipeline(response.body, createWriteStream(archivePath));

      const details = await stat(archivePath);
      if (details.size < minimumArchiveBytes) {
        throw new Error(
          `el archivo descargado ocupa ${details.size} bytes, por debajo del mínimo de ${minimumArchiveBytes} bytes`,
        );
      }

      const digest = await sha256File(archivePath);
      if (expectedSha256 && digest !== expectedSha256) {
        throw new Error(
          `el SHA-256 no coincide (esperado ${expectedSha256}, obtenido ${digest})`,
        );
      }

      console.log(
        `FFmpeg descargado: ${(details.size / (1024 * 1024)).toFixed(1)} MiB.`,
      );
      console.log(
        `SHA-256: ${digest}${expectedSha256 ? " (verificado)" : " (sin valor esperado; no verificado)"}`,
      );
      if (!expectedSha256) {
        console.warn(
          "No hay SHA-256 fijado para esta URL personalizada; define OPUSMATE_FFMPEG_SHA256 para verificarla.",
        );
      }
      return digest;
    } catch (error) {
      lastError = error;
      await rm(archivePath, { force: true });
      if (attempt < maxDownloadAttempts) {
        const waitMs = attempt * 5_000;
        console.warn(
          `Descarga fallida (intento ${attempt}/${maxDownloadAttempts}): ${errorMessage(error)}. Reintentando en ${waitMs / 1000} s…`,
        );
        await delay(waitMs);
      }
    }
  }

  throw new Error(
    `No se pudo descargar FFmpeg desde ${archiveUrl} tras ${maxDownloadAttempts} intentos: ${errorMessage(lastError)}`,
  );
}

async function listFiles(directory, limit = 20) {
  const entries = [];

  async function walk(current) {
    if (entries.length >= limit) return;
    let children;
    try {
      children = await readdir(current, { withFileTypes: true });
    } catch {
      return;
    }
    children.sort((left, right) => left.name.localeCompare(right.name));
    for (const child of children) {
      if (entries.length >= limit) return;
      const fullPath = path.join(current, child.name);
      const relative = path.relative(directory, fullPath).split(path.sep).join("/");
      entries.push(`${relative}${child.isDirectory() ? "/" : ""}`);
      if (child.isDirectory()) await walk(fullPath);
    }
  }

  await walk(directory);
  return entries;
}

async function extractArchive() {
  await mkdir(extractedDirectory, { recursive: true });

  try {
    // bsdtar (incluido en Windows 10/11 y en los runners) entiende ZIP.
    // execFileSync pasa cada argumento tal cual, así que las rutas con
    // espacios no necesitan comillas manuales.
    execFileSync("tar", ["-xf", archivePath, "-C", extractedDirectory], {
      stdio: "pipe",
      windowsHide: true,
    });
    console.log("ZIP extraído con tar -xf.");
    return;
  } catch (error) {
    console.warn(
      `tar -xf no pudo extraer el ZIP: ${errorMessage(error)}. Probando adm-zip…`,
    );
  }

  try {
    const archive = new AdmZip(archivePath);
    archive.extractAllTo(extractedDirectory, true);
    console.log("ZIP extraído con adm-zip.");
  } catch (error) {
    throw new Error(
      `No se pudo extraer ${archivePath} ni con tar -xf ni con adm-zip: ${errorMessage(error)}`,
    );
  }
}

async function findFile(directory, name) {
  for (const entry of await readdir(directory, { withFileTypes: true })) {
    const entryPath = path.join(directory, entry.name);
    if (entry.isFile() && entry.name.toLowerCase() === name.toLowerCase()) {
      return entryPath;
    }
    if (entry.isDirectory()) {
      const nested = await findFile(entryPath, name);
      if (nested) return nested;
    }
  }
  return null;
}

try {
  const prepared = await isPrepared();
  const preparedSize = prepared ? (await stat(executableDestination)).size : 0;
  if (prepared && preparedSize < maxTrimmedBytes) {
    console.log("FFmpeg LGPL ya está preparado.");
  } else if (await buildTrimmedWithMsys2()) {
    console.log("FFmpeg reducido preparado mediante el script local.");
  } else {
    if (prepared) {
      console.warn(
        `El FFmpeg existente ocupa ${preparedSize} bytes; se conservará porque MSYS2 no está instalado.`,
      );
    }
    const archiveDigest = await downloadArchive();
    await extractArchive();

    const executable =
      (await findFile(extractedDirectory, "ffmpeg.exe")) ||
      (await findFile(extractedDirectory, "ffmpeg"));
    const license =
      (await findFile(extractedDirectory, "LICENSE.txt")) ||
      (await findFile(extractedDirectory, "LICENSE"));
    if (!executable || !license) {
      const listing = await listFiles(extractedDirectory);
      const shown = listing.length > 0 ? listing : ["(sin archivos)"];
      throw new Error(
        [
          "El paquete de FFmpeg no contiene ffmpeg.exe o LICENSE.txt.",
          `URL descargada: ${archiveUrl}`,
          `Extraído en: ${extractedDirectory}`,
          `Contenido encontrado (primeros ${shown.length}):`,
          ...shown.map((entry) => `  - ${entry}`),
        ].join("\n"),
      );
    }

    const executableDetails = await stat(executable);
    if (executableDetails.size <= 1_000_000) {
      throw new Error(
        `El ffmpeg.exe extraído ocupa solo ${executableDetails.size} bytes; se esperaban más de 1 MB. URL: ${archiveUrl}. Extraído en: ${extractedDirectory}`,
      );
    }

    const licenseText = await readFile(license, "utf8");
    if (!licenseText.trim()) {
      throw new Error(
        `El aviso de licencia extraído está vacío: ${license}. URL: ${archiveUrl}. Extraído en: ${extractedDirectory}`,
      );
    }

    await mkdir(resourceDirectory, { recursive: true });
    await copyFile(executable, executableDestination);
    await writeFile(
      licenseDestination,
      `${licenseText.trimEnd()}\n\nPaquete LGPL de FFmpeg-Builds (Windows x64).\nOrigen: ${archiveUrl}\nSHA-256: ${archiveDigest}\n`,
      "utf8",
    );
    console.log("FFmpeg LGPL preparado como recurso de OpusMate.");
  }

  const details = await stat(executableDestination);
  const sizeMiB = details.size / (1024 * 1024);
  console.log(`FFmpeg listo: ${sizeMiB.toFixed(1)} MiB (${details.size} bytes).`);
  if (customArchiveUrl && details.size >= maxTrimmedBytes) {
    throw new Error(
      `El FFmpeg recortado ocupa ${sizeMiB.toFixed(1)} MiB y no está significativamente por debajo de 127 MB. ` +
        "Usa el paquete LGPL completo o reduce más la compilación (ver docs/ffmpeg.md).",
    );
  }
} catch (error) {
  console.error(errorMessage(error));
  process.exitCode = 1;
} finally {
  await rm(scratchDirectory, { recursive: true, force: true });
}

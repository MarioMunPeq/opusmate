import { access, copyFile, mkdir, rm, writeFile } from "node:fs/promises";
import { execSync } from "node:child_process";
import path from "node:path";

const appRoot = path.resolve(import.meta.dirname, "..");
const repoRoot = path.resolve(appRoot, "..", "..");
const targetRoot = path.join(appRoot, "src-tauri", "target");
const workspaceTarget = path.join(repoRoot, "target");
const releaseCandidates = [
  path.join(workspaceTarget, "release", "opusmate-app.exe"),
  path.join(targetRoot, "release", "opusmate-app.exe"),
];
const resources = path.join(targetRoot, "ffmpeg-resources");
const staging = path.join(targetRoot, "portable", "OpusMate");
const archive = path.join(targetRoot, "OpusMate-portable.zip");

async function exists(file) {
  try {
    await access(file);
    return true;
  } catch {
    return false;
  }
}

function run(command) {
  execSync(command, { cwd: appRoot, stdio: "inherit", shell: true });
}

try {
  console.log("Preparando FFmpeg LGPL…");
  run("npm run prepare:ffmpeg");

  console.log("Compilando OpusMate sin instalador…");
  run("npx tauri build --no-bundle");

  const releaseExe = (await Promise.all(releaseCandidates.map(async (file) => (await exists(file) ? file : null))))
    .find(Boolean);
  if (!releaseExe) {
    throw new Error(`No se encontró el ejecutable en: ${releaseCandidates.join(", ")}`);
  }
  if (!(await exists(path.join(resources, "ffmpeg.exe")))) {
    throw new Error("Falta ffmpeg.exe en los recursos preparados.");
  }

  await rm(staging, { recursive: true, force: true });
  await mkdir(staging, { recursive: true });
  await copyFile(releaseExe, path.join(staging, "opusmate-app.exe"));
  await copyFile(path.join(resources, "ffmpeg.exe"), path.join(staging, "ffmpeg.exe"));
  for (const name of ["FFMPEG-LICENSE.txt", "LICENSE", "THIRD-PARTY-NOTICES.md"]) {
    const source = name === "FFMPEG-LICENSE.txt" ? path.join(resources, name) : path.join(repoRoot, name);
    if (!(await exists(source))) {
      throw new Error(`Falta ${name} para incluir en el paquete portátil.`);
    }
    await copyFile(source, path.join(staging, name));
  }
  await writeFile(
    path.join(staging, "portable.flag"),
    "Activa el modo portátil de OpusMate: los datos se guardan en la carpeta data.\n",
    "utf8",
  );
  await writeFile(
    path.join(staging, "LEEME.txt"),
    [
      "OpusMate portátil",
      "",
      "1. Descomprime esta carpeta donde quieras.",
      "2. Ejecuta opusmate-app.exe.",
      "3. Si Windows SmartScreen muestra un aviso, pulsa «Más información» y",
      "   después «Ejecutar de todas formas».",
      "",
      "La configuración, la base de datos de la biblioteca y las copias de",
      "seguridad se guardan en la carpeta «data» junto al ejecutable.",
      "Puedes mover la carpeta completa a otro equipo sin perder tus datos.",
      "",
      "Licencias: LICENSE (MIT), FFMPEG-LICENSE.txt (FFmpeg LGPL) y",
      "THIRD-PARTY-NOTICES.md (avisos de terceros).",
    ].join("\n"),
    "utf8",
  );

  await rm(archive, { force: true });
  run(
    `powershell.exe -NoProfile -NonInteractive -Command "Compress-Archive -LiteralPath '${staging.replaceAll("'", "''")}' -DestinationPath '${archive.replaceAll("'", "''")}' -Force"`,
  );
  console.log(`Paquete portátil listo: ${archive}`);
} catch (error) {
  console.error(error instanceof Error ? error.message : error);
  process.exitCode = 1;
}

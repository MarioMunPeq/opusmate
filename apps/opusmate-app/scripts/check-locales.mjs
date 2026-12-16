import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const localesDir = path.join(root, "src", "locales");
const sourceDir = path.join(root, "src");

function readDictionary(locale) {
  const file = path.join(localesDir, `${locale}.json`);
  return JSON.parse(fs.readFileSync(file, "utf8"));
}

function placeholders(value) {
  return new Set([...value.matchAll(/\{(\w+)\}/g)].map((match) => match[1]));
}

function compareDictionaries(es, en) {
  const errors = [];
  const esKeys = new Set(Object.keys(es));
  const enKeys = new Set(Object.keys(en));

  for (const key of esKeys) {
    if (!enKeys.has(key)) errors.push(`Missing in en.json: ${key}`);
  }
  for (const key of enKeys) {
    if (!esKeys.has(key)) errors.push(`Missing in es.json: ${key}`);
  }
  for (const key of esKeys) {
    if (!enKeys.has(key)) continue;
    if (typeof es[key] !== "string" || typeof en[key] !== "string") {
      errors.push(`Key is not a string in both dictionaries: ${key}`);
      continue;
    }
    const esParams = placeholders(es[key]);
    const enParams = placeholders(en[key]);
    for (const param of esParams) {
      if (!enParams.has(param)) errors.push(`Placeholder {${param}} missing in en.json: ${key}`);
    }
    for (const param of enParams) {
      if (!esParams.has(param)) errors.push(`Placeholder {${param}} missing in es.json: ${key}`);
    }
  }
  return errors;
}

function walk(dir) {
  const files = [];
  for (const entry of fs.readdirSync(dir, { withFileTypes: true })) {
    const full = path.join(dir, entry.name);
    if (entry.isDirectory()) {
      if (entry.name === "locales" || entry.name === "node_modules") continue;
      files.push(...walk(full));
    } else if (/\.(ts|tsx)$/.test(entry.name)) {
      files.push(full);
    }
  }
  return files;
}

function stripComments(source) {
  return source
    .replace(/\/\*[\s\S]*?\*\//g, (comment) => comment.replace(/[^\n]/g, ""))
    .replace(/(^|[^:"'`])\/\/.*$/gm, "$1");
}

const spanishCharacters = /[áéíóúüñÁÉÍÓÚÜÑ¿¡]/;
const spanishWords = [
  "archivo", "archivos", "carpeta", "carpetas", "añadir", "elegir", "guardar",
  "cancelar", "buscar", "ajustes", "convertir", "comparar", "biblioteca",
  "duplicados", "carátula", "carátulas", "metadatos", "pista", "pistas",
  "canción", "canciones", "título", "títulos", "artista", "álbum", "género",
  "salida", "origen", "limpiar", "restablecer", "seleccionar", "selección",
  "vaciar", "deshacer", "aplicar", "analizar", "eliminar", "quitar", "incluir",
  "conservar", "normalizar", "idioma", "bienvenido", "siguiente", "anterior",
  "cerrar", "cargando", "ninguno", "ninguna", "todas", "todos", "música",
  "omitido", "omitidos", "fallido", "fallidos", "ejemplo", "pestaña",
];
const spanishWordPattern = new RegExp(`\\b(${spanishWords.join("|")})\\b`, "iu");

function findHardcodedSpanish() {
  const errors = [];
  for (const file of walk(sourceDir)) {
    const raw = fs.readFileSync(file, "utf8");
    const rawLines = raw.split(/\r?\n/);
    const source = stripComments(raw);
    const relative = path.relative(root, file).replace(/\\/g, "/");
    source.split(/\r?\n/).forEach((line, index) => {
      // Texto técnico heredado (no visible): se permite con una marca explícita.
      if (/i18n-exempt/.test(rawLines[index] ?? "")) return;
      if (spanishCharacters.test(line)) {
        errors.push(`${relative}:${index + 1}: non-English character: ${line.trim()}`);
      } else if (spanishWordPattern.test(line)) {
        errors.push(`${relative}:${index + 1}: Spanish word: ${line.trim()}`);
      }
    });
  }
  return errors;
}

const es = readDictionary("es");
const en = readDictionary("en");
const errors = [...compareDictionaries(es, en), ...findHardcodedSpanish()];

if (errors.length > 0) {
  console.error("Locale checks failed:");
  for (const error of errors) console.error(`  - ${error}`);
  process.exit(1);
}

console.log(`Locale checks passed (${Object.keys(es).length} keys in both dictionaries).`);

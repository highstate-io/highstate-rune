// Writes the page (index.html) and its service worker (sw.js) into a built web folder:
// - the page gets the build's id and the English messages it shows before the module is in
//   (the `rune.web.*` keys and the shared ones it uses), with the catalog's locales, so it picks
//   the user's language as the app does and fetches that locale's `i18n/<id>.json` (the module
//   reads the same file a moment later);
// - the worker gets the build's id and the assets to cache, at install or on demand.
// Usage: node (or bun) scripts/web-page.mjs <built folder>
import { createHash } from "node:crypto"
import { existsSync, readdirSync, readFileSync, writeFileSync } from "node:fs"
import { join, relative, sep } from "node:path"
import { fileURLToPath } from "node:url"

const out = process.argv[2]
if (!out) throw new Error("usage: node scripts/web-page.mjs <built folder>")
const root = fileURLToPath(new URL("..", import.meta.url))
const locales = join(root, "crates", "opencode-i18n", "locales")
const SHARED = ["common.connect", "common.ok"]

const htmlTemplate = readFileSync(join(root, "apps", "web", "index.html"), "utf8")
const workerTemplate = readFileSync(join(root, "apps", "web", "sw.js"), "utf8")
const bodyReader = readFileSync(join(root, "crates", "ureq-web", "src", "body.js"), "utf8")
const manifest = JSON.parse(readFileSync(join(locales, "locales.json"), "utf8"))
const english = {}
for (const layer of manifest.layers) {
  const file = join(locales, layer, "en.json")
  if (!existsSync(file)) continue
  const all = JSON.parse(readFileSync(file, "utf8"))
  for (const [key, value] of Object.entries(all)) if (key.startsWith("rune.web.") || SHARED.includes(key)) english[key] = value
}
const page = {
  shared: SHARED,
  locales: manifest.locales.map((l) => (l.rtl ? [l.id, l.tag, 1] : [l.id, l.tag])),
  en: english,
}

const files = (dir) => readdirSync(dir, { withFileTypes: true }).flatMap((entry) => {
  const path = join(dir, entry.name)
  return entry.isDirectory() ? files(path) : [relative(out, path).split(sep).join("/")]
})
const packaged = files(out).sort()
const shell = ["", "app.js", "app_bg.wasm", "manifest.webmanifest",
  ...packaged.filter((path) => /^snippets\/.*\.js$/.test(path)),
  ...packaged.filter((path) => path.startsWith("icons/") && !path.endsWith(".br")),
  ...packaged.filter((path) => /^fonts\/.*CommitMono-.*\.otf$/.test(path)),
]
const later = ["fonts/", "i18n/", "spell/", "sounds/", "icons/", "snippets/"]

function renderPage(build) {
  // `</` can't end the script element early: JSON never needs it raw.
  const json = JSON.stringify({ build, ...page }).replaceAll("</", "<\\/")
  return htmlTemplate.replace('/* bounded-response-reader */', () => bodyReader)
    .replace('<script id="page" type="application/json">{}</script>', () => `<script id="page" type="application/json">${json}</script>`)
}

function renderWorker(build) {
  return workerTemplate.replace("'__BUILD__'", JSON.stringify(build))
    .replace("__SHELL__", () => JSON.stringify(shell))
    .replace("__LATER__", () => JSON.stringify(later))
}

// Hash sorted paths and their content, including served Brotli variants. Render the generated
// files with an empty build id so they participate without depending on their own hash.
const cacheInputs = new Set([
  ...shell.slice(1),
  ...packaged.filter((path) => later.some((prefix) => path.startsWith(prefix))
    || (path.endsWith(".br") && shell.includes(path.slice(0, -3)))),
])
const hash = createHash("sha256")
function hashFile(path, contents) {
  const digest = createHash("sha256").update(contents).digest("hex")
  hash.update(JSON.stringify([path, digest]))
}
hashFile("index.html", renderPage(""))
hashFile("sw.js", renderWorker(""))
for (const path of [...cacheInputs].sort()) hashFile(path, readFileSync(join(out, path)))
const build = hash.digest("hex").slice(0, 12)

writeFileSync(join(out, "index.html"), renderPage(build))
writeFileSync(join(out, "sw.js"), renderWorker(build))
console.log(`web page: build ${build}, ${Object.keys(english).length} messages, ${shell.length} files in the shell`)

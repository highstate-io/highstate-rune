// Writes the page (index.html) and its service worker (sw.js) into a built web folder:
// - the page gets the build's id and the English messages it shows before the module is in
//   (the `rune.web.*` keys and the shared ones it uses), with the catalog's locales, so it picks
//   the user's language as the app does and fetches that locale's `i18n/<id>.json` (the module
//   reads the same file a moment later);
// - the worker gets the offline asset list, packaged asset digests, and an offline cache version.
// Usage: node (or bun) scripts/web-page.mjs <built folder> [--bridge]
import { createHash } from "node:crypto"
import { spawnSync } from "node:child_process"
import { existsSync, readdirSync, readFileSync, unlinkSync, writeFileSync } from "node:fs"
import { extname, join, relative, sep } from "node:path"
import { fileURLToPath, pathToFileURL } from "node:url"
import * as vm from "node:vm"

const out = process.argv[2]
const bridge = process.argv[3] === "--bridge"
if (!out || process.argv.length !== (bridge ? 4 : 3)) {
  throw new Error("usage: node scripts/web-page.mjs <built folder> [--bridge]")
}
// Node's public VM module parser needs this flag. Bun can scan imports directly.
if (!process.versions.bun && !vm.SourceTextModule && !process.execArgv.includes("--experimental-vm-modules")) {
  const result = spawnSync(process.execPath, ["--experimental-vm-modules", ...process.argv.slice(1)], { stdio: "inherit" })
  if (result.error) throw result.error
  process.exit(result.status ?? 1)
}

const root = fileURLToPath(new URL("..", import.meta.url))
const locales = join(root, "crates", "opencode-i18n", "locales")
const SHARED = ["common.ok"]

function moduleScanner() {
  if (process.versions.bun) {
    const parser = new Bun.Transpiler({ loader: "js" })
    return (source) => parser.scanImports(source)
      .filter(({ kind }) => kind === "import-statement")
      .map(({ path }) => path)
  }
  return (source) => {
    // Construction parses static imports and re-exports without linking or executing the module.
    const module = new vm.SourceTextModule(source)
    return module.moduleRequests?.map(({ specifier }) => specifier) ?? module.dependencySpecifiers
  }
}

function packagedModules(packaged) {
  const scan = moduleScanner()
  const available = new Set(packaged)
  const packageUrl = new URL(".", pathToFileURL(join(out, "app.js")))
  const modules = new Set(["app.js"])
  if (!bridge) modules.add("standalone-check-v1.js")
  else if (available.has("check.js")) modules.add("check.js")
  for (const path of modules) {
    // JSON imports are assets too, but have no JS module dependencies.
    if (extname(path) === ".json") continue
    const file = pathToFileURL(join(out, path))
    let imports
    try {
      imports = scan(readFileSync(file, "utf8"))
    } catch (error) {
      throw new Error(`Could not read packaged module ${path}: ${error.message}`)
    }
    for (const specifier of imports) {
      if (!specifier.startsWith("./") && !specifier.startsWith("../")) {
        throw new Error(`Packaged module ${path} imports ${specifier}; offline modules require a relative ./ or ../ path`)
      }
      const url = new URL(specifier, file)
      const target = relative(out, fileURLToPath(url)).split(sep).join("/")
      if (!available.has(target) || target === "index.html" || target === "sw.js") {
        throw new Error(`Missing packaged module ${specifier} imported by ${path} (resolved to ${target})`)
      }
      // The bundled server reads the URL pathname literally and serves JS modules as .js.
      if (url.pathname !== packageUrl.pathname + target || ![".js", ".json"].includes(extname(target))) {
        throw new Error(`The bundled web server cannot serve ${specifier} imported by ${path}; use unescaped .js or .json paths`)
      }
      modules.add(target)
    }
  }
  return [...modules].sort()
}

const sha256 = (bytes) => createHash("sha256").update(bytes).digest("hex")
const wasmDigest = sha256(readFileSync(join(out, "app_bg.wasm")))
const build = wasmDigest.slice(0, 12)
const pageTag = '<script id="page" type="application/json">'

function packagePage() {
  if (bridge) {
    // Keep the sign-in page and its storage contract paired with the old app.
    const bytes = readFileSync(join(out, "index.html"))
    const metadata = bytes.toString("utf8").split(pageTag)[1]?.split("</script>")[0]
    if (!metadata) throw new Error("Bridge index.html is missing its packaged page metadata")
    const page = JSON.parse(metadata)
    if (page?.build !== build) throw new Error("Bridge index.html does not match app_bg.wasm")
    if (!Array.isArray(page.locales) || !page.locales.every(locale =>
      Array.isArray(locale) && typeof locale[0] === "string" && /^[a-z0-9-]+$/i.test(locale[0]))) {
      throw new Error("Bridge index.html has invalid locale metadata")
    }
    return { html: bytes, page }
  }
  const manifest = JSON.parse(readFileSync(join(locales, "locales.json"), "utf8"))
  const english = {}
  for (const layer of manifest.layers) {
    const file = join(locales, layer, "en.json")
    if (!existsSync(file)) continue
    const all = JSON.parse(readFileSync(file, "utf8"))
    for (const [key, value] of Object.entries(all)) if (key.startsWith("rune.web.") || SHARED.includes(key)) english[key] = value
  }
  const page = {
    build,
    shared: SHARED,
    locales: manifest.locales.map((l) => (l.rtl ? [l.id, l.tag, 1] : [l.id, l.tag])),
    en: english,
  }
  // `</` can't end the script element early: JSON never needs it raw.
  const json = JSON.stringify(page).replaceAll("</", "<\\/")
  const html = readFileSync(join(root, "apps", "web", "index.html"), "utf8")
    .replace(`${pageTag}{}</script>`, () => `${pageTag}${json}</script>`)
  return { html, page }
}

const { html, page } = packagePage()
const files = (dir) => readdirSync(dir, { withFileTypes: true }).flatMap((e) => (e.isDirectory() ? files(join(dir, e.name)) : [join(dir, e.name)]))
const packaged = files(out).map((file) => relative(out, file).split(sep).join("/")).sort()

function packagedIcons() {
  const file = join(out, "manifest.webmanifest")
  const base = pathToFileURL(file)
  const icons = []
  for (const icon of JSON.parse(readFileSync(file, "utf8")).icons ?? []) {
    if (typeof icon?.src !== "string" || !icon.src.trim()) throw new Error("Missing icon src in manifest.webmanifest")
    const src = icon.src.trim()
    // Embedded and hosted icons don't name a file in this bundle.
    if (/^(?:https?:|data:|\/\/)/i.test(src)) continue
    const url = new URL(src, base)
    if (url.protocol !== "file:" || /^[\/\\]|^file:/i.test(src)) {
      throw new Error(`Manifest icon must be relative to the deployment mount: ${src}`)
    }
    const path = relative(out, fileURLToPath(url)).split(sep).join("/")
    if (!packaged.includes(path) || staleSidecars.has(path) || path === "sw.js"
        || url.pathname !== new URL(".", base).pathname + path) {
      throw new Error(`Missing or unservable packaged icon in manifest.webmanifest: ${src}`)
    }
    icons.push(path)
  }
  return icons
}
// A bridge replaces the manifest and rewrites the page and worker. A static
// host must not negotiate an older compressed copy of any of those files.
const staleSidecars = new Set(packaged.filter(path => /^(index\.html|sw\.js|manifest\.webmanifest)\.(br|gz)$/.test(path)))
const compressedSuffix = /\.(br|gz)$/
// Keep the required package layout even when a directory has no matching shell files.
for (const dir of ["icons", "fonts"]) readdirSync(join(out, dir))
if (!bridge && !packaged.includes("branding/highstate-splash.png")) {
  throw new Error("Missing required standalone splash: branding/highstate-splash.png")
}
const modules = packagedModules(packaged)
const shell = [...new Set([
  "",
  ...modules,
  "app_bg.wasm",
  "manifest.webmanifest",
  ...packagedIcons(),
  ...page.locales.map(([id]) => id).filter(id => id !== "en").map(id => `i18n/${id}.json`),
  ...packaged.filter((f) => /^(branding|fonts|i18n|spell|sounds|icons|snippets)\//.test(f) && !compressedSuffix.test(f)),
])]
// Compressed sidecars affect the build version, but fetch the ordinary URLs:
// the server negotiates the encoding and the browser verifies decoded bytes.
const cacheFiles = new Set(shell.slice(1))
for (const path of packaged) {
  if (!staleSidecars.has(path) && compressedSuffix.test(path) && shell.includes(path.replace(compressedSuffix, ""))) {
    cacheFiles.add(path)
  }
}
for (const path of cacheFiles) {
  if (path.split("/").some((segment) => encodeURIComponent(segment) !== segment)) {
    throw new Error(`The bundled web server cannot serve asset ${JSON.stringify(path)}; use a filename that does not require URL escaping`)
  }
}
const digests = new Map([...cacheFiles].sort().map((path) => [path, path === "app_bg.wasm" ? wasmDigest : sha256(readFileSync(join(out, path)))]))
digests.set("index.html", sha256(html))
// Use the uncompressed package bytes: fetch decodes HTTP content encodings before validation.
const assetDigests = Object.fromEntries(shell.map(path => [path, digests.get(path || "index.html")]))
const worker = readFileSync(join(root, "apps", "web", "sw.js"), "utf8")
  .replace("'__BUILD__'", JSON.stringify(build))
  .replace("__SHELL__", JSON.stringify(shell))
  .replace("__JSON_MODULES__", JSON.stringify(modules.filter(path => path.endsWith(".json"))))
  .replace("__ASSET_DIGESTS__", JSON.stringify(assetDigests))
// The worker participates with its offline version placeholder still present.
const offlineVersion = sha256(JSON.stringify([...digests, ["sw.js", sha256(worker)]]))

for (const path of staleSidecars) unlinkSync(join(out, path))
if (!bridge) writeFileSync(join(out, "index.html"), html)
writeFileSync(join(out, "sw.js"), worker.replace("'__OFFLINE_VERSION__'", JSON.stringify(offlineVersion)))
console.log(`web page: build ${build}, ${shell.length} files in the shell`)

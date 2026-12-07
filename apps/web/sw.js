// The page's own files, kept on the device: a second open takes the shell and the module from
// here instead of the network, and an open with no network still starts the app, which then says
// it can't reach the server. Only this build's files under the page's folder are answered; the
// server's API (on the same origin when the page is mounted beside it) always goes to the network.
// `scripts/web-page.mjs` inserts the Wasm build id, offline cache version and asset digests.
const BUILD = '__BUILD__';
const OFFLINE_VERSION = '__OFFLINE_VERSION__';
// Cache the whole installed build, including assets a tab may first need after a deployment.
const SHELL = __SHELL__;
const JSON_MODULES = new Set(__JSON_MODULES__);
const ASSET_DIGESTS = __ASSET_DIGESTS__;
const scope = new URL(self.registration.scope);
// CacheStorage is shared by the origin. Only retire Highstate builds for this mount.
const CACHE_PREFIX = `highstate-rune:${encodeURIComponent(scope.pathname)}:`;
const CACHE = `${CACHE_PREFIX}${BUILD}:${OFFLINE_VERSION}`;

// HTML's module loader uses the JavaScript MIME types from the MIME Sniffing Standard.
const JAVASCRIPT_MIME = new Set([
  'application/ecmascript', 'application/javascript', 'application/x-ecmascript', 'application/x-javascript',
  'text/ecmascript', 'text/javascript', 'text/javascript1.0', 'text/javascript1.1',
  'text/javascript1.2', 'text/javascript1.3', 'text/javascript1.4', 'text/javascript1.5',
  'text/jscript', 'text/livescript', 'text/x-ecmascript', 'text/x-javascript',
]);

function usableAssetMime(path, mime) {
  if (path === '') return mime === 'text/html';
  if (path.endsWith('.wasm')) return path === 'app_bg.wasm' || mime === 'application/wasm';
  if (path.endsWith('.js')) return JAVASCRIPT_MIME.has(mime);
  // JSON modules are in the shell. Catalogs fetched as data don't need a JSON MIME type.
  if (JSON_MODULES.has(path)) {
    return mime === 'application/json' || mime === 'text/json' || /^[a-z0-9!#$%&'*+.^_`|~-]+\/[a-z0-9!#$%&'*+.^_`|~-]*\+json$/.test(mime);
  }
  return true;
}

async function verifyAsset(response, path) {
  if (!response) throw new Error(`Missing response for ${path || './'}`);
  if (!response.ok) throw new Error(`Could not cache ${path || './'}: HTTP ${response.status}`);
  const mime = (response.headers.get('content-type') ?? '').split(';', 1)[0].trim().toLowerCase();
  if (!usableAssetMime(path, mime)) throw new Error(`Unexpected MIME type for ${path || './'}: ${mime || '(missing)'}`);
  const bytes = await response.arrayBuffer();
  const digest = new Uint8Array(await crypto.subtle.digest('SHA-256', bytes));
  const actual = Array.from(digest, byte => byte.toString(16).padStart(2, '0')).join('');
  if (actual !== ASSET_DIGESTS[path]) throw new Error(`Asset digest mismatch for ${path || './'}`);
  return bytes;
}

function needsWasmMime(response) {
  return response.headers.get('content-type') !== 'application/wasm';
}

function withWasmMime(response, body, size) {
  // The host may negotiate compression. The supplied body is already decoded.
  const headers = new Headers(response.headers);
  headers.set('Content-Type', 'application/wasm');
  headers.delete('Content-Encoding');
  headers.set('Content-Length', String(size));
  return new Response(body, { status: response.status, statusText: response.statusText, headers });
}

async function verifiedAsset(response, path) {
  const normalizeWasm = path === 'app_bg.wasm' && needsWasmMime(response);
  const bytes = await verifyAsset(normalizeWasm ? response : response.clone(), path);
  return normalizeWasm ? withWasmMime(response, bytes, bytes.byteLength) : response;
}

async function installWasm(cache, url, cached) {
  if (cached) {
    const bytes = await verifyAsset(cached, 'app_bg.wasm');
    if (needsWasmMime(cached)) await cache.put(url, withWasmMime(cached, bytes, bytes.byteLength));
    return;
  }
  // Stream to a temporary cache so hashing doesn't tee the download and
  // buffer a second full body. Only copy it into the build cache after verification.
  const stageName = `${CACHE}:wasm-install`;
  const stage = await caches.open(stageName);
  try {
    await stage.put(url, await fetch(url, { cache: 'no-cache' }));
    const { byteLength } = await verifyAsset(await stage.match(url), 'app_bg.wasm');
    const response = await stage.match(url);
    if (!response) throw new Error('Verified Wasm was evicted before installation');
    await cache.put(url, needsWasmMime(response) ? withWasmMime(response, response.body, byteLength) : response);
  } finally {
    await caches.delete(stageName).catch(() => {});
  }
}

self.addEventListener('install', event => {
  event.waitUntil(navigator.locks.request(CACHE_PREFIX, async () => {
    // A rollback can reinstall the exact build still serving open tabs.
    const reuse = await caches.has(CACHE);
    const cache = await caches.open(CACHE);
    // `no-cache` revalidates with the server, so what the page just downloaded comes from the
    // browser's cache (a 304) instead of the network a second time.
    const remaining = SHELL.values();
    async function cacheFiles() {
      for (const path of remaining) {
        const url = new URL(path, scope);
        const cached = await cache.match(url);
        if (path === 'app_bg.wasm') {
          await installWasm(cache, url, cached);
          continue;
        }
        const response = await verifiedAsset(cached ?? await fetch(url, { cache: 'no-cache' }), path);
        if (response !== cached) await cache.put(url, response);
      }
    }
    // Bound the number of files being downloaded and hashed at once.
    const precache = await Promise.allSettled(Array.from({ length: 6 }, cacheFiles));
    const failure = precache.find(result => result.status === 'rejected');
    if (failure) {
      if (!reuse) await caches.delete(CACHE).catch(() => {});
      throw failure.reason;
    }
    // The active worker knows its own cache and can observe when this candidate
    // actually replaces the waiting worker. Older workers clean up at activation.
    try { self.registration.active?.postMessage({ type: 'offline-build-installed', cache: CACHE }); }
    catch { /* The active worker has already retired; activation also cleans up. */ }
  }));
});

async function retireOtherBuilds(keep) {
  for (const name of await caches.keys()) {
    if (name.startsWith(CACHE_PREFIX) && !keep.includes(name)) await caches.delete(name);
  }
}

async function waitForInstall(worker) {
  if (worker.state === 'installing') {
    await new Promise(resolve => worker.addEventListener('statechange', resolve, { once: true }));
  }
  return worker.state;
}

self.addEventListener('message', event => {
  const { installing, waiting } = self.registration;
  const candidate = event.source;
  const cache = event.data?.cache;
  if (event.data?.type !== 'offline-build-installed' || !candidate ||
      (candidate !== installing && candidate !== waiting) ||
      typeof cache !== 'string' || !cache.startsWith(CACHE_PREFIX)) return;

  event.waitUntil((async () => {
    await waitForInstall(candidate);
    for (;;) {
      // A rollback may reuse an old cache name. Don't race the next install's writes.
      const competing = await navigator.locks.request(CACHE_PREFIX, async () => {
        if (self.registration.waiting !== candidate) return null;
        const installing = self.registration.installing;
        if (installing && installing.state !== 'redundant') return installing;
        await retireOtherBuilds([CACHE, cache]);
        return null;
      });
      // A successful replacement owns the next cleanup. On failure this
      // candidate still waits, so recheck under the lock after that install.
      if (!competing || await waitForInstall(competing) !== 'redundant') return;
    }
  })());
});

self.addEventListener('activate', event => {
  event.waitUntil((async () => {
    await navigator.locks.request(CACHE_PREFIX, async () => {
      if (!self.registration.installing && !self.registration.waiting) await retireOtherBuilds([CACHE]);
    });
    // Reclaim legacy modules after activation. Pages already loading stay uncontrolled until
    // their next navigation rather than switching to a cached shell midway through startup.
    await reclaimLegacyWasm().catch(() => {});
  })());
});

async function reclaimLegacyWasm() {
  const legacyNames = (await caches.keys()).filter(name => /^rune-[0-9a-f]{12}$/.test(name));
  if (!legacyNames.length) return;
  const current = await caches.open(CACHE);
  const shell = await Promise.all(SHELL.map(path => current.match(new URL(path, scope))));
  if (shell.some(response => !response?.ok)) return;

  const wasmUrl = new URL('app_bg.wasm', scope);
  for (const name of legacyNames) {
    try {
      const legacy = await caches.open(name);
      const wasm = await legacy.match(wasmUrl);
      if (!wasm?.ok || wasm.url !== wasmUrl.href) continue;
      const index = await legacy.match(scope);
      if (!index?.ok || index.url !== scope.href) continue;
      const html = await index.text();
      // The old Highstate page used these keys before the cache namespace changed. The pinned
      // Rune page used opencode-rune.* instead. The old packager put the Wasm hash in both places.
      const build = name.slice('rune-'.length);
      if (!html.includes("const SERVER_KEY = 'highstate-rune.server';")
          || !html.includes("const SIGNIN_KEY = 'highstate-rune.signin';")
          || !html.includes(`<script id="page" type="application/json">{"build":"${build}",`)) continue;

      const digest = new Uint8Array(await crypto.subtle.digest('SHA-256', await wasm.arrayBuffer()));
      const wasmBuild = Array.from(digest.subarray(0, 6), byte => byte.toString(16).padStart(2, '0')).join('');
      // Delete just this mount's module, never the shared cache or any path prefix.
      if (wasmBuild === build) await legacy.delete(wasmUrl);
    } catch { /* Leave unreadable or inaccessible legacy entries alone. */ }
  }
}

async function serveAsset(event, path) {
  const key = new URL(path, scope);
  const kept = await caches.match(key, { cacheName: CACHE }).catch(() => undefined);
  if (kept) return kept;

  // A browser can evict the cache without unregistering the worker. Only restore bytes from
  // this build; the server may already be serving a replacement.
  try {
    const response = await verifiedAsset(await fetch(key, { cache: 'no-cache' }), path);
    // A verified response can still serve the page if storage is unavailable or full.
    await caches.open(CACHE).then(cache => cache.put(key, response.clone())).catch(() => {});
    return response;
  } catch {
    event.waitUntil(self.registration.update().catch(() => {}));
    return Response.error();
  }
}

self.addEventListener('fetch', event => {
  const request = event.request;
  if (request.method !== 'GET') return;
  const url = new URL(request.url);
  if (url.origin !== scope.origin || !url.pathname.startsWith(scope.pathname)) return;
  const path = url.pathname.slice(scope.pathname.length);
  // The page itself, whatever its query (`?server=…&session=…`): the folder's index.
  const page = request.mode === 'navigate' && (path === '' || path === 'index.html');
  if (page || Object.hasOwn(ASSET_DIGESTS, path)) {
    event.respondWith(serveAsset(event, page ? '' : path));
  }
});

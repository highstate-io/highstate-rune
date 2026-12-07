// The page's own files, kept on the device: a second open takes the shell and the module from
// here instead of the network, and an open with no network still starts the app, which then says
// it can't reach the server. Only this build's files under the page's folder are answered; the
// server's API (on the same origin when the page is mounted beside it) always goes to the network.
// `scripts/web-page.mjs` inserts the Wasm build id, offline cache version and shell digests.
const BUILD = '__BUILD__';
const OFFLINE_VERSION = '__OFFLINE_VERSION__';
// Fetched when the worker installs: what the first frame needs.
const SHELL = __SHELL__;
const SHELL_DIGESTS = __SHELL_DIGESTS__;
// Kept the first time the page asks for one: fonts, catalogs, the dictionary and sounds.
const LATER = /^(fonts|i18n|spell|sounds|icons|snippets)\//;
const scope = new URL(self.registration.scope);
// CacheStorage is shared by the origin. Only retire Highstate builds for this mount.
const CACHE_PREFIX = `highstate-rune:${encodeURIComponent(scope.pathname)}:`;
const CACHE = `${CACHE_PREFIX}${BUILD}:${OFFLINE_VERSION}`;

async function verifyShell(response, path) {
  if (!response.ok) throw new Error(`Could not cache ${path || './'}: HTTP ${response.status}`);
  const digest = new Uint8Array(await crypto.subtle.digest('SHA-256', await response.arrayBuffer()));
  const actual = Array.from(digest, byte => byte.toString(16).padStart(2, '0')).join('');
  if (actual !== SHELL_DIGESTS[path]) throw new Error(`Shell digest mismatch for ${path || './'}`);
}

self.addEventListener('install', event => {
  event.waitUntil((async () => {
    const cache = await caches.open(CACHE);
    // `no-cache` revalidates with the server, so what the page just downloaded comes from the
    // browser's cache (a 304) instead of the network a second time.
    const precache = await Promise.allSettled(SHELL.map(async path => {
      const url = new URL(path, scope);
      const cached = await cache.match(url);
      const response = cached ?? await fetch(url, { cache: 'no-cache' });
      // Reject an incomplete Highstate cache so the browser keeps the prior worker in control.
      await verifyShell(cached ?? response.clone(), path);
      if (!cached) await cache.put(url, response);
    }));
    const failure = precache.find(result => result.status === 'rejected');
    if (failure) {
      // The version includes the worker and shell, so only this candidate owns its cache.
      // Wait for every cache write before discarding it.
      await caches.delete(CACHE).catch(() => {});
      throw failure.reason;
    }
    // Let existing controlled pages finish with the worker that served their HTML.
  })());
});

self.addEventListener('activate', event => {
  event.waitUntil((async () => {
    for (const name of await caches.keys()) if (name.startsWith(CACHE_PREFIX) && name !== CACHE) await caches.delete(name);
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

async function serveShell(event, path) {
  const key = new URL(path, scope);
  const kept = await caches.match(key, { cacheName: CACHE }).catch(() => undefined);
  if (kept) return kept;
  if (!self.navigator.onLine) return Response.error();

  // A browser can evict the cache without unregistering the worker. Only restore bytes from
  // this build; the server may already be serving a replacement.
  try {
    const response = await fetch(key, { cache: 'no-cache' });
    await verifyShell(response.clone(), path);
    // A verified response can still serve the page if storage is unavailable or full.
    await caches.open(CACHE).then(cache => cache.put(key, response.clone())).catch(() => {});
    return response;
  } catch {
    if (self.navigator.onLine) event.waitUntil(self.registration.update().catch(() => {}));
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
  if (page || SHELL.includes(path)) {
    event.respondWith(serveShell(event, page ? '' : path));
    return;
  }
  if (!LATER.test(path)) return;
  event.respondWith((async () => {
    const cache = await caches.open(CACHE);
    const key = new URL(path, scope);
    const kept = await cache.match(key);
    if (kept) return kept;
    const response = await fetch(request);
    if (response.ok) await cache.put(key, response.clone());
    return response;
  })());
});

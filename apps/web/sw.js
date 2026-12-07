// The page's own files, kept on the device: a second open takes the shell and the module from
// here instead of the network, and an open with no network still starts the app, which then says
// it can't reach the server. Only this build's files under the page's folder are answered; the
// server's API (on the same origin when the page is mounted beside it) always goes to the network.
// `scripts/web.ps1` writes the build's id and its file list in place of the two names below.
const BUILD = '__BUILD__';
// Fetched when the worker installs: what the first frame needs.
const SHELL = __SHELL__;
// Kept the first time the page asks for one: fonts, catalogs, the dictionary and sounds.
const LATER = /^(fonts|i18n|spell|sounds|icons|snippets)\//;
const scope = new URL(self.registration.scope);
// CacheStorage is shared by the origin. Only retire Highstate builds for this mount.
const CACHE_PREFIX = `highstate-rune:${encodeURIComponent(scope.pathname)}:`;
const CACHE = CACHE_PREFIX + BUILD;

self.addEventListener('install', event => {
  event.waitUntil((async () => {
    const cache = await caches.open(CACHE);
    // `no-cache` revalidates with the server, so what the page just downloaded comes from the
    // browser's cache (a 304) instead of the network a second time.
    await Promise.all(SHELL.map(async path => {
      const url = new URL(path, scope);
      if (await cache.match(url)) return;
      const response = await fetch(url, { cache: 'no-cache' });
      if (response.ok) await cache.put(url, response);
    }));
    await self.skipWaiting();
  })());
});

self.addEventListener('activate', event => {
  event.waitUntil((async () => {
    for (const name of await caches.keys()) if (name.startsWith(CACHE_PREFIX) && name !== CACHE) await caches.delete(name);
    await self.clients.claim();
    // Installation can succeed with failed precache requests. Keep the legacy copy until the
    // replacement has a complete shell, and don't make activation depend on this cleanup.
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

self.addEventListener('fetch', event => {
  const request = event.request;
  if (request.method !== 'GET') return;
  const url = new URL(request.url);
  if (url.origin !== scope.origin || !url.pathname.startsWith(scope.pathname)) return;
  const path = url.pathname.slice(scope.pathname.length);
  // The page itself, whatever its query (`?server=…&session=…`): the folder's index.
  const page = request.mode === 'navigate' && (path === '' || path === 'index.html');
  const shellAsset = page || SHELL.includes(path);
  if (!shellAsset && !LATER.test(path)) return;
  // The module goes to the browser's own fetch while there's a network: Chrome keeps its compiled
  // code only beside the HTTP cache's copy, so one answered from here compiles again on every open
  // (11,250 functions, 290-450 ms; from the HTTP cache, about 450 and 45 ms). Offline, it's here.
  if (path === 'app_bg.wasm' && self.navigator.onLine) return;
  event.respondWith((async () => {
    const cache = await caches.open(CACHE);
    const key = page ? new URL('./', scope) : new URL(path, scope);
    const kept = await cache.match(key);
    if (kept) return kept;
    const response = await fetch(page ? key : request);
    if (response.ok) {
      await cache.put(key, response.clone());
      // This fill may complete a shell that was incomplete at activation. Keep cleanup alive
      // without waiting for it before returning the asset; cache hits need no retry.
      if (shellAsset) event.waitUntil(reclaimLegacyWasm().catch(() => {}));
    }
    return response;
  })());
});

// The page's own files, kept on the device: a second open takes the shell and the module from
// here instead of the network, and an open with no network still starts the app, which then says
// it can't reach the server. Only this build's files under the page's folder are answered; the
// server's API (on the same origin when the page is mounted beside it) always goes to the network.
// `scripts/web-page.mjs` inserts the build's id and its cache rules below.
const BUILD = '__BUILD__';
// Fetched when the worker installs: what the first frame needs.
const SHELL = __SHELL__;
// Kept the first time the page asks for one: fonts, catalogs, the dictionary and sounds.
const LATER = __LATER__;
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
  })());
});

self.addEventListener('fetch', event => {
  const request = event.request;
  if (request.method !== 'GET') return;
  const url = new URL(request.url);
  if (url.origin !== scope.origin || !url.pathname.startsWith(scope.pathname)) return;
  const path = url.pathname.slice(scope.pathname.length);
  // The page itself, whatever its query (`?server=…&session=…`): the folder's index.
  const page = request.mode === 'navigate' && (path === '' || path === 'index.html');
  const cacheable = page || SHELL.includes(path) || LATER.some(prefix => path.startsWith(prefix));
  if (!cacheable) return;
  // The module goes to the browser's own fetch while there's a network: Chrome keeps its compiled
  // code only beside the HTTP cache's copy, so one answered from here compiles again on every open
  // (11,250 functions, 290-450 ms; from the HTTP cache, about 450 and 45 ms). Offline, it's here.
  if (path === 'app_bg.wasm' && self.navigator.onLine) return;
  event.respondWith((async () => {
    const cache = await caches.open(CACHE);
    const key = page ? new URL('./', scope) : new URL(path, scope);
    const kept = await cache.match(key);
    if (kept) return kept;
    // A previous build may still have this URL in the HTTP cache.
    const response = await fetch(page ? key : request, { cache: 'no-cache' });
    if (response.ok) await cache.put(key, response.clone());
    return response;
  })());
});

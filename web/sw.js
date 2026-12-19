// The build supplies every file's Subresource Integrity value, including JS snippets.
const assets = __ASSETS__;
const scope = self.registration.scope;
const prefix = `highstate:${scope}:`;
const version = prefix + "__VERSION__";
const index = new URL("index.html", scope).href;
const urls = new Map(Object.entries(assets).map(([path, hash]) => [new URL(path, scope).href, hash]));

self.addEventListener("install", event => {
  // addAll is atomic. Wait for old windows to close before activating this build.
  event.waitUntil(caches.open(version).then(cache => cache.addAll(
    Array.from(urls, ([url, integrity]) => new Request(url, {
      integrity, cache: "reload", redirect: "error",
    }))
  )));
});

self.addEventListener("activate", event => {
  event.waitUntil((async () => {
    const keys = await caches.keys();
    await Promise.all(keys.filter(key => key.startsWith(prefix) && key !== version)
      .map(key => caches.delete(key)));
    await self.clients.claim();
  })());
});

self.addEventListener("fetch", event => {
  const { request } = event;
  if (request.method !== "GET") return;
  const url = new URL(request.url);
  // A bookmark's fragment can reach the worker, but never names a different file.
  url.hash = "";
  if (request.mode === "navigate") url.search = "";
  const key = url.href === scope ? index : url.href;
  if (!urls.has(key)) return;
  event.respondWith((async () => {
    const hit = await caches.match(key, { cacheName: version });
    return hit ?? fetch(key, { integrity: urls.get(key), redirect: "error" });
  })());
});

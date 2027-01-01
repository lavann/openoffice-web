// FILES, RELEASE and PREFIX are generated from the exact image inputs.
const scope = self.registration.scope;
const files = Object.keys(FILES);
const paths = files.map(file => new URL(file, scope).href);
const cacheName = PREFIX + RELEASE;

async function install() {
  // addAll is atomic. A failed fetch, redirect, partial response or integrity
  // failure must leave the previous working release in control.
  const cache = await caches.open(cacheName);
  const requests = paths.map((path, index) => new Request(path, {
    credentials: 'omit', redirect: 'error', cache: 'no-store',
    integrity: FILES[files[index]],
  }));
  try {
    await cache.addAll(requests);
  } catch (error) {
    await caches.delete(cacheName);
    throw error;
  }
  // Open editors contain their own engine and never need a forced reload.
  await self.skipWaiting();
}

self.addEventListener('install', event => event.waitUntil(install()));
self.addEventListener('activate', event => event.waitUntil((async () => {
  await self.clients.claim();
  for (const key of await caches.keys()) {
    if (key.startsWith(PREFIX) && key !== cacheName) await caches.delete(key);
  }
})()));

self.addEventListener('fetch', event => {
  const request = event.request;
  if (request.method !== 'GET') return;
  const path = request.url === scope ? new URL('index.html', scope).href : request.url;
  if (!paths.includes(path)) return;
  // Match only the seven built-in assets. Never cache arbitrary requests,
  // workbook URLs, query strings, or anything belonging to another app.
  event.respondWith(caches.match(path, { cacheName }).then(response => response || fetch(request)));
});

self.addEventListener('message', event => {
  if (event.data !== 'calc-offline-state' || !event.ports[0]) return;
  event.waitUntil((async () => {
    const ok = await Promise.all(paths.map(path => caches.match(path, { cacheName })));
    event.ports[0].postMessage({ ready: ok.every(Boolean), release: RELEASE });
  })());
});

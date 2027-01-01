// FILES, RELEASE and PREFIX are generated from the exact image inputs.
const scope = self.registration.scope;
const files = Object.keys(FILES);
const paths = files.map(file => new URL(file, scope).href);
const cacheName = PREFIX + RELEASE;

async function storeFiles() {
  // addAll is atomic. A failed fetch, redirect, partial response or integrity
  // failure must leave the previous working release in control.
  const cache = await caches.open(cacheName);
  const requests = paths.map((path, index) => new Request(path, {
    credentials: 'omit', redirect: 'error', cache: 'no-store',
    integrity: FILES[files[index]],
  }));
  await cache.addAll(requests);
}

async function install() {
  try {
    await storeFiles();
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

// A response can exist even if its body is incomplete. Reuse the release
// hashes and read only the allowlisted local app files, never a workbook.
async function intact(path, index) {
  try {
    const response = await caches.match(path, { cacheName });
    if (!response || response.status !== 200) return false;
    const hash = await crypto.subtle.digest('SHA-256', await response.arrayBuffer());
    return 'sha256-' + btoa(String.fromCharCode(...new Uint8Array(hash))) === FILES[files[index]];
  } catch {
    return false;
  }
}

self.addEventListener('message', event => {
  if (!event.ports[0]) return;
  const repair = event.data === 'calc-offline-repair';
  if (!repair && event.data !== 'calc-offline-state') return;
  event.waitUntil((async () => {
    if (repair) {
      // Re-registering the same script need not fire install. Repair in
      // place so a failed download does not remove the remaining files.
      try {
        await storeFiles();
      } catch {
        event.ports[0].postMessage({ ready: false, release: RELEASE });
        return;
      }
    }
    const ok = await Promise.all(paths.map(intact));
    event.ports[0].postMessage({ ready: ok.every(Boolean), release: RELEASE });
  })());
});

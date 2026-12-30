// Install from the trusted distribution only. The generated prefix binds
// every file to one build. Neither grants nor imported tools enter the cache.
const prefix = 'authoring:' + self.registration.scope + ':';
const key = prefix + version;
const base = self.registration.scope;
const files = new Map(Object.entries(assets).map(([path, meta]) => [new URL(path, base).href, meta]));
self.addEventListener('install', event => event.waitUntil((async () => {
    const cache = await caches.open(key);
    try {
        for (const [url, { digest, length }] of files) {
            const response = await fetch(url, { cache: 'no-store', redirect: 'error' });
            if (!response.ok || Number(response.headers.get('content-length')) > length) {
                throw Error('Incomplete offline package');
            }
            const bytes = await response.clone().arrayBuffer();
            const actual = new Uint8Array(await crypto.subtle.digest('SHA-256', bytes));
            const hash = Array.from(actual, v => v.toString(16).padStart(2, '0')).join('');
            if (bytes.byteLength !== length || hash !== digest) throw Error('Offline package changed');
            await cache.put(url, response);
        }
    } catch (error) {
        await caches.delete(key);
        throw error;
    }
})()));
self.addEventListener('activate', event => event.waitUntil((async () => {
    for (const name of await caches.keys()) {
        if (name.startsWith(prefix) && name !== key) await caches.delete(name);
    }
    await self.clients.claim();
})()));
self.addEventListener('fetch', event => {
    const url = event.request.url === base ? base + 'index.html' : event.request.url;
    if (event.request.method !== 'GET' || !files.has(url)) return;
    event.respondWith(caches.open(key).then(cache => cache.match(url)).then(r => r ?? Response.error()));
});

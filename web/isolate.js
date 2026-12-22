// The game needs SharedArrayBuffer, which browsers allow only on a page served with two
// headers that some hosts (GitHub Pages) cannot send. There, this file is loaded twice:
// by the page, to install itself as a service worker and reload once, and as that
// service worker, to add the headers to every response of this site.
if (typeof window === "undefined") {
  self.addEventListener("install", () => self.skipWaiting());
  self.addEventListener("activate", (event) => event.waitUntil(self.clients.claim()));
  self.addEventListener("fetch", (event) => {
    if (new URL(event.request.url).origin !== self.location.origin) return;
    event.respondWith(withIsolation(event.request));
  });
} else if (!window.crossOriginIsolated && navigator.serviceWorker) {
  isolate();
}

async function withIsolation(request) {
  const response = await fetch(request);
  // Such responses do not let a script read or rebuild them.
  if (response.status === 0) return response;
  const headers = new Headers(response.headers);
  headers.set("Cross-Origin-Opener-Policy", "same-origin");
  headers.set("Cross-Origin-Embedder-Policy", "require-corp");
  headers.set("Cross-Origin-Resource-Policy", "same-origin");
  return new Response(response.body, {
    status: response.status, statusText: response.statusText, headers,
  });
}

async function isolate() {
  // Marks the one reload, so a browser that ignores the headers does not reload forever.
  const mark = "ristar-isolated";
  await navigator.serviceWorker.register("isolate.js");
  await navigator.serviceWorker.ready;
  if (sessionStorage.getItem(mark)) return;
  sessionStorage.setItem(mark, "1");
  location.reload();
}

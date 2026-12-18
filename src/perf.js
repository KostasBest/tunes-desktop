// Tunes: performance fixes for music.apple.com.
// Injected by the app before Apple's own code runs.
(() => {
  // Only in the player, not on Apple's sign-in pages
  if (location.hostname !== "music.apple.com" || window.__tunesPerf) return;
  // Kill switch in case Apple changes things: in DevTools run
  //   localStorage.setItem("tunes:perf", "off")  and reload.
  if (localStorage.getItem("tunes:perf") === "off") return;
  window.__tunesPerf = true;

  // ---------------------------------------------------------------------------
  // 1) Artwork without forced style recalculation
  //
  // Apple's artwork component calls getComputedStyle(img).opacity after EVERY
  // loaded image. That forces the browser to recalculate styles for the whole
  // page immediately - 100 times in a row for 100 covers.
  // Measured: main-thread blocking when opening a playlist 450-660 ms -> 190-270 ms.
  //
  // For exactly these images we answer "opacity" directly; every other property
  // still comes from the browser (lazily, only when actually read).
  // ---------------------------------------------------------------------------
  const realGetComputedStyle = window.getComputedStyle.bind(window);
  window.getComputedStyle = function (el, pseudo) {
    if (
      !pseudo &&
      el instanceof HTMLImageElement &&
      el.classList.contains("artwork-component__image")
    ) {
      let real;
      return new Proxy({}, {
        get(_, prop) {
          if (prop === "opacity") return "1";
          real ??= realGetComputedStyle(el);
          const v = real[prop];
          return typeof v === "function" ? v.bind(real) : v;
        },
      });
    }
    return realGetComputedStyle(el, pseudo);
  };

  // ---------------------------------------------------------------------------
  // 2) In-memory cache for Apple's data API (stale-while-revalidate)
  //
  // The web player refetches its data on every page change (300-600 ms), even for
  // pages you just had open. Until then the old page stays on screen.
  //
  // Visited pages now come from memory right away; a fresh copy is still fetched
  // in the background so the next visit is up to date. As soon as you change
  // something (add a song, edit a playlist, rate ...), the cache is cleared so
  // nothing stale is shown. Nothing is written to disk.
  // ---------------------------------------------------------------------------
  const API = /^https:\/\/amp-api(-edge)?\.music\.apple\.com\//;
  const FRESH_MS = 15 * 1000;        // use directly without refetching for this long
  const MAX_AGE_MS = 30 * 60 * 1000; // older -> fetch from the server as usual
  const MAX_ENTRIES = 300;
  const cache = new Map(); // key -> { t, body, status, statusText, headers, url }
  const realFetch = window.fetch;

  const keyOf = (req) => {
    // Keep entries per account (sign-in/out, different account)
    const user = (req.headers.get("media-user-token") || "").slice(-24);
    return `${req.url}|${user}`;
  };

  const toResponse = (e) => {
    const res = new Response(e.body.slice(0), {
      status: e.status,
      statusText: e.statusText,
      headers: e.headers,
    });
    Object.defineProperty(res, "url", { value: e.url });
    return res;
  };

  const store = async (key, res) => {
    if (res.status !== 200) return;
    const body = await res.clone().arrayBuffer();
    cache.delete(key);
    cache.set(key, {
      t: Date.now(),
      body,
      status: res.status,
      statusText: res.statusText,
      headers: [...res.headers],
      url: res.url,
    });
    if (cache.size > MAX_ENTRIES) cache.delete(cache.keys().next().value);
  };

  const inflight = new Map(); // key -> Promise (no duplicate refetches)
  const revalidate = (key, req) => {
    if (inflight.has(key)) return;
    // No abort signal: Apple aborts requests on page changes, but the
    // background refresh should still complete.
    const p = realFetch(new Request(req, { signal: null }))
      .then((res) => store(key, res))
      .catch(() => {})
      .finally(() => inflight.delete(key));
    inflight.set(key, p);
  };

  // Read URL and method WITHOUT building a new Request: new Request(req) would consume
  // the body of a passed-in request, and the real request then fails
  // ("Request object that has already been used").
  const urlOf = (input) =>
    typeof input === "string" ? input : input instanceof URL ? input.href : input?.url ?? "";
  const methodOf = (input, init) =>
    (init?.method ?? (input instanceof Request ? input.method : "GET")).toUpperCase();

  window.fetch = function (input, init) {
    let mode = "pass";
    try {
      // Pass everything except Apple's data API through untouched.
      if (API.test(urlOf(input))) mode = methodOf(input, init) === "GET" ? "cache" : "write";
    } catch {
      mode = "pass"; // our own error -> never put the request at risk
    }
    if (mode === "write") cache.clear(); // account changed -> don't show anything stale
    if (mode === "cache") return cachedGet.call(this, input, init);
    return realFetch.call(this, input, init);
  };

  async function cachedGet(input, init) {
    let req;
    try {
      req = new Request(input, init); // GET has no body, so this is safe here
    } catch {
      return realFetch.call(this, input, init);
    }
    try {
      const key = keyOf(req);
      const hit = cache.get(key);
      const age = hit ? Date.now() - hit.t : Infinity;
      if (hit && age < MAX_AGE_MS) {
        if (age > FRESH_MS) revalidate(key, req);
        return toResponse(hit);
      }
    } catch {
      // Cache broken? Then just fetch from the server.
    }

    const res = await realFetch.call(this, input, init);
    try {
      store(keyOf(req), res).catch(() => {});
    } catch {}
    return res;
  }

  // For inspection in DevTools: __tunesCache.size
  window.__tunesCache = cache;
})();

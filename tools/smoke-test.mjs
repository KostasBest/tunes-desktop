// Tunes - automated smoke test.
//
// Starts the app with a DevTools port, checks the most important features and quits it again.
// Playback is tested MUTED; the volume is restored afterwards.
//
//   node tools/smoke-test.mjs                 # doesn't build, starts target/debug/tunes.exe
//   node tools/smoke-test.mjs --exe <path>    # another exe (e.g. the release build)
//   node tools/smoke-test.mjs --attach        # attach to a running app (started with TUNES_DEBUG_PORT)
//
// Needs Node 22+ (built-in WebSocket). Quit any other Tunes instance first:
// the app only allows a single instance.

import { spawn } from "node:child_process";
import { existsSync } from "node:fs";

const PORT = 9333;
const args = process.argv.slice(2);
const attach = args.includes("--attach");
const exe = args.includes("--exe") ? args[args.indexOf("--exe") + 1] : "target/debug/tunes.exe";

const results = [];
const ok = (name, detail = "") => results.push({ pass: true, name, detail });
const fail = (name, detail = "") => results.push({ pass: false, name, detail });
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

// ------------------------------------------------------------------ DevTools connection
class Page {
  static async find(match, timeout = 30000) {
    const start = Date.now();
    while (Date.now() - start < timeout) {
      try {
        const list = await (await fetch(`http://127.0.0.1:${PORT}/json/list`)).json();
        const p = list.find((t) => t.type === "page" && t.url.includes(match));
        if (p) return Page.connect(p.webSocketDebuggerUrl);
      } catch {}
      await sleep(500);
    }
    throw new Error(`page "${match}" not found`);
  }
  static async connect(url) {
    const page = new Page();
    page.ws = new WebSocket(url);
    page.id = 0;
    page.pending = new Map();
    page.exceptions = [];
    page.ws.addEventListener("message", (m) => {
      const d = JSON.parse(m.data);
      if (d.id && page.pending.has(d.id)) {
        page.pending.get(d.id)(d);
        page.pending.delete(d.id);
      } else if (d.method === "Runtime.exceptionThrown") {
        const e = d.params.exceptionDetails;
        page.exceptions.push((e.exception?.description ?? e.text).split("\n")[0]);
      }
    });
    await new Promise((r) => page.ws.addEventListener("open", r, { once: true }));
    await page.send("Runtime.enable");
    return page;
  }
  send(method, params = {}) {
    return new Promise((r) => {
      const i = ++this.id;
      this.pending.set(i, r);
      this.ws.send(JSON.stringify({ id: i, method, params }));
    });
  }
  async eval(expression, timeoutMs = 20000) {
    const res = await Promise.race([
      this.send("Runtime.evaluate", { expression, awaitPromise: true, returnByValue: true }),
      sleep(timeoutMs).then(() => ({ timeout: true })),
    ]);
    if (res.timeout) throw new Error(`timeout: ${expression.slice(0, 60)}`);
    const r = res.result;
    if (r?.exceptionDetails) throw new Error(r.exceptionDetails.exception?.description ?? r.exceptionDetails.text);
    return r?.result?.value;
  }
  close() {
    this.ws.close();
  }
}

// ------------------------------------------------------------------ Start the app
const portInUse = () =>
  fetch(`http://127.0.0.1:${PORT}/json/version`).then(() => true, () => false);

let child;
if (!attach) {
  if (!existsSync(exe)) {
    console.error(`exe not found: ${exe} (run "cargo build" first)`);
    process.exit(2);
  }
  // An instance that just quit often holds the port for a few more seconds.
  // Otherwise the test would attach to its dying page.
  for (let i = 0; i < 30 && (await portInUse()); i++) await sleep(500);
  if (await portInUse()) {
    console.error(`port ${PORT} is in use: is another Tunes instance with TUNES_DEBUG_PORT running? Quit it first.`);
    process.exit(2);
  }
  child = spawn(exe, [], { env: { ...process.env, TUNES_DEBUG_PORT: String(PORT) }, stdio: "ignore" });
}

let player, titlebar;
let savedVolume = null;
try {
  // 1) Both areas present
  player = await Page.find("music.apple.com");
  titlebar = await Page.find("titlebar.html");
  ok("Window: player and title bar loaded");

  // 2) MusicKit ready
  // Short individual queries instead of one long promise in the still-loading page
  // (a long-running promise started that early made the page hang while loading).
  let mkReady = false;
  for (let i = 0; i < 120 && !mkReady; i++) {
    mkReady = await player.eval(`(() => { try { return !!MusicKit.getInstance(); } catch { return false; } })()`, 3000).catch(() => false);
    if (!mkReady) await sleep(250);
  }
  if (mkReady) ok("Apple's player (MusicKit) ready");
  else {
    const diag = await player.eval(`({ href: location.href, ready: document.readyState, mk: typeof window.MusicKit })`, 3000).catch((e) => e.message);
    throw new Error("Apple's player not ready after 30 s: " + JSON.stringify(diag));
  }

  // 3) Own scripts active
  const hooks = await player.eval(`({ perf: !!window.__tunesPerf, player: !!window.__tunesPlayer, theme: !!document.getElementById('tunes-theme'), ipc: typeof window.__TAURI_INTERNALS__?.invoke })`);
  hooks.perf && hooks.player && hooks.theme && hooks.ipc === "function"
    ? ok("Own scripts active (perf, player, theme, IPC)")
    : fail("Own scripts active", JSON.stringify(hooks));

  // 4) Regression: requests with a body must not break
  const bodyReq = await player.eval(`fetch(new Request('https://music.apple.com/tunes-smoke-404', { method: 'POST', body: 'x' })).then(() => 'ok', e => e.message)`);
  bodyReq === "ok" ? ok("Requests with a body pass through") : fail("Requests with a body pass through", bodyReq);

  // 5) Title bar talks to the app
  const ui = await titlebar.eval(`window.__TAURI__.core.invoke('get_state')`);
  ui && "now" in ui ? ok("Title bar ↔ app", `${ui.dev ? "development" : "release"} build, language: ${ui.lang}`) : fail("Title bar ↔ app", JSON.stringify(ui));

  // 6) Playback (muted)
  const auth = await player.eval(`MusicKit.getInstance().isAuthorized`);
  savedVolume = await player.eval(`MusicKit.getInstance().volume`);
  await player.eval(`MusicKit.getInstance().volume = 0`);

  const songs = auth
    ? await player.eval(`MusicKit.getInstance().api.music('/v1/me/library/songs', { limit: 10 }).then(r => r.data.data.map(s => s.id))`)
    : await player.eval(`MusicKit.getInstance().api.music('/v1/catalog/{{storefrontId}}/charts', { types: 'songs', limit: 10 }).then(r => r.data.results.songs[0].data.map(s => s.id))`);
  const label = auth ? "signed in, full tracks" : "signed out, previews";

  const waitPlaying = async (before, timeout = 12000) => {
    const start = Date.now();
    while (Date.now() - start < timeout) {
      const s = await player.eval(`(() => { const m = MusicKit.getInstance(); return { id: m.nowPlayingItem?.id ?? null, playing: m.isPlaying, t: m.currentPlaybackTime }; })()`);
      if (s.id && s.id !== before && s.playing && s.t > 0.3) return Date.now() - start;
      await sleep(150);
    }
    return null;
  };

  const times = [];
  for (const idx of [0, 3, 6]) {
    const before = await player.eval(`MusicKit.getInstance().nowPlayingItem?.id ?? null`);
    await player.eval(`MusicKit.getInstance().setQueue({ songs: ${JSON.stringify(songs)}, startWith: ${idx}, startPlaying: true }).then(() => true)`);
    const ms = await waitPlaying(before);
    times.push(ms);
  }
  times.every((t) => t !== null)
    ? ok(`Playback (${label})`, `started after ${times.map((t) => (t / 1000).toFixed(1) + " s").join(", ")}`)
    : fail(`Playback (${label})`, `stuck: ${times.map((t) => (t === null ? "STUCK" : t + "ms")).join(", ")}`);

  // 7) Skip to next
  {
    const before = await player.eval(`MusicKit.getInstance().nowPlayingItem?.id`);
    await player.eval(`MusicKit.getInstance().skipToNextItem().then(() => true)`);
    const ms = await waitPlaying(before);
    ms !== null ? ok("Skip to next", `${(ms / 1000).toFixed(1)} s`) : fail("Skip to next", "stuck");
  }

  // 8) Track shows up in the title bar (Apple's page -> app -> title bar)
  await sleep(500);
  const shown = await titlebar.eval(`document.getElementById('np-title').textContent`);
  const playingTitle = await player.eval(`MusicKit.getInstance().nowPlayingItem?.title`);
  shown && shown === playingTitle ? ok("Title bar shows current track") : fail("Title bar shows current track", "title bar and player disagree");

  // 9) Cache works
  const cached = await player.eval(`window.__tunesCache?.size ?? 0`);
  cached > 0 ? ok("Cache active", `${cached} entries`) : fail("Cache active", "empty");

  const ex = [...new Set(player.exceptions)].filter((e) => !/play\(\) method was called without a previous stop/.test(e));
  ex.length ? fail("No page errors", ex.join(" | ")) : ok("No page errors");
} catch (e) {
  fail("Test run", e.message);
} finally {
  try {
    if (player) {
      await player.eval(`(() => { const m = MusicKit.getInstance(); m.pause(); ${savedVolume !== null ? `m.volume = ${savedVolume};` : ""} return true; })()`, 5000);
    }
  } catch {}
  player?.close();
  titlebar?.close();
  if (child) {
    await sleep(800); // let the volume setting be saved
    child.kill();
    // Wait until WebView2 is really gone so an immediately following run starts cleanly.
    for (let i = 0; i < 30 && (await portInUse()); i++) await sleep(500);
    await sleep(3000);
  }
}

// ------------------------------------------------------------------ Result
console.log("\nTunes - smoke test\n");
for (const r of results) console.log(`${r.pass ? "  OK  " : " FAIL "}  ${r.name}${r.detail ? "  –  " + r.detail : ""}`);
const failed = results.filter((r) => !r.pass).length;
console.log(`\n${results.length - failed}/${results.length} passed`);
process.exit(failed ? 1 : 0);

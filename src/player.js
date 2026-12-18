// Tunes: runs inside Apple's page (music.apple.com).
//
//  1. Reports what's playing to the app (title bar, tray, taskbar, Windows media).
//  2. Reports whether back/forward is possible (title bar).
//  3. Self-healing: Apple's DRM can get stuck in a broken state
//     (observed: "MediaKeySession: The session is already initialized"). After that
//     every track loads forever. Reloading the page fixes it.
//     - After signing in, the page is reloaded once (fresh player with the account).
//     - If a track is stuck "loading" for too long, the page is reloaded and the
//       queue continues at the same position.
//
// Per capabilities/player.json this script may only call "player_state" and "nav_state".
(() => {
  if (location.hostname !== "music.apple.com" || window.__tunesPlayer) return;
  window.__tunesPlayer = true;

  const invoke = (cmd, args) =>
    window.__TAURI_INTERNALS__?.invoke(cmd, args).catch(() => {});

  const STUCK_MS = 10000;               // "loading" this long counts as stuck (normal: < 2 s)
  const RECOVER_COOLDOWN_MS = 3 * 60e3; // reload at most once every 3 minutes
  const RESUME_KEY = "tunes:resume";
  const RECOVER_KEY = "tunes:last-recover";

  // ------------------------------------------------------------ Navigation
  const reportNav = () => {
    const nav = window.navigation;
    invoke("nav_state", {
      canGoBack: nav ? nav.canGoBack : history.length > 1,
      canGoForward: nav ? nav.canGoForward : false,
    });
  };
  window.navigation?.addEventListener("currententrychange", reportNav);
  addEventListener("load", reportNav);

  // ------------------------------------------------------------ Track info
  const art = (item, size) => {
    const url = item?.attributes?.artwork?.url ?? item?.artwork?.url ?? item?.artworkURL;
    return url ? url.replace("{w}", size).replace("{h}", size).replace("{f}", "jpg") : null;
  };

  let last = "";
  const report = (m) => {
    const it = m.nowPlayingItem;
    const now = {
      id: it?.id ?? null,
      title: it?.title ?? null,
      artist: it?.artistName ?? null,
      album: it?.albumName ?? null,
      artwork: art(it, 96),
      artworkLarge: art(it, 600),
      playing: !!m.isPlaying,
    };
    const key = JSON.stringify(now);
    if (key !== last) {
      last = key;
      invoke("player_state", { now });
    }
  };

  // ------------------------------------------------------------ Self-healing
  const stateName = (m) => {
    const PS = window.MusicKit?.PlaybackStates ?? {};
    return Object.keys(PS).find((k) => PS[k] === m.playbackState) ?? "";
  };

  function recover(m, reason) {
    const lastTry = Number(sessionStorage.getItem(RECOVER_KEY) || 0);
    if (Date.now() - lastTry < RECOVER_COOLDOWN_MS) return; // no reload loops
    sessionStorage.setItem(RECOVER_KEY, String(Date.now()));
    try {
      const items = m.queue?.items ?? [];
      const resume = {
        t: Date.now(),
        ids: items.map((i) => i.id).filter(Boolean).slice(0, 300),
        index: Math.max(0, m.queue?.position ?? 0),
        time: m.currentPlaybackTime || 0,
      };
      if (resume.ids.length) sessionStorage.setItem(RESUME_KEY, JSON.stringify(resume));
    } catch {}
    console.warn(`[Tunes] Player stuck (${reason}) - reloading and resuming.`);
    location.reload();
  }

  async function resumeAfterReload(m) {
    const raw = sessionStorage.getItem(RESUME_KEY);
    if (!raw) return;
    sessionStorage.removeItem(RESUME_KEY);
    try {
      const r = JSON.parse(raw);
      if (Date.now() - r.t > 60e3 || !r.ids?.length) return;
      await m.setQueue({ songs: r.ids, startWith: Math.min(r.index, r.ids.length - 1) });
      await m.play();
      if (r.time > 2) await m.seekToTime(r.time);
    } catch (e) {
      console.warn("[Tunes] Resuming after reload failed:", e);
    }
  }

  function watchdog(m) {
    let loadingSince = 0;
    const onState = () => {
      const s = stateName(m);
      if (s === "loading" || s === "waiting" || s === "stalled") loadingSince ||= Date.now();
      else loadingSince = 0;
    };
    m.addEventListener("playbackStateDidChange", onState);

    // DRM errors: reload right away instead of waiting.
    m.addEventListener("mediaPlaybackError", (e) => {
      const text = `${e?.name ?? ""} ${e?.message ?? ""} ${e?.errorCode ?? ""} ${e?.description ?? ""}`;
      if (/key|drm|licen|decrypt|eme|widevine|playready/i.test(text)) recover(m, "DRM error");
    });

    setInterval(() => {
      if (loadingSince && m.nowPlayingItem && Date.now() - loadingSince > STUCK_MS) {
        loadingSince = 0;
        recover(m, `${stateName(m)} for ${STUCK_MS / 1000}s`);
      }
    }, 1000);
  }

  // ------------------------------------------------------------ Start
  const hook = () => {
    let m;
    try {
      m = window.MusicKit?.getInstance?.();
    } catch {
      return false;
    }
    if (!m) return false;

    const update = () => report(m);
    m.addEventListener("nowPlayingItemDidChange", update);
    m.addEventListener("playbackStateDidChange", update);
    update();
    reportNav();

    // Reload once after signing in: otherwise the DRM state from the signed-out
    // session lingers and tracks load forever.
    const authorizedAtStart = m.isAuthorized;
    m.addEventListener("authorizationStatusDidChange", () => {
      if (m.isAuthorized && !authorizedAtStart) setTimeout(() => location.reload(), 300);
    });

    watchdog(m);
    resumeAfterReload(m);
    return true;
  };
  const timer = setInterval(() => hook() && clearInterval(timer), 300);
})();

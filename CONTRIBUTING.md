# Contributing to Tunes

## Requirements

- Windows 10/11, [Rust](https://rustup.rs) (stable)
- Node.js 22+ (only for the smoke test)
- For the installer: nothing extra. `tools/build-release.ps1` uses `cargo tauri` if installed,
  otherwise the prebuilt Tauri CLI from npm.

## Build and run

```powershell
cargo run                                                    # development build (title bar shows "DEV")
powershell -ExecutionPolicy Bypass -File tools/build-release.ps1   # installer -> target/release/bundle/nsis/
```

Always build installers with **`tools/build-release.ps1`** (CI does the same). Rust embeds
source paths into the binary, which would include your Windows user name
(`C:\Users\<name>\.cargo\…`). The script strips them and refuses to finish if any are left.

The development build and the installed app share one profile and sign-in. Only **one**
instance runs at a time: launching a second one just brings the running one to the front.
So quit the development build from the tray before testing the installed app.

## Tests

```powershell
cargo test                                               # unit tests
cargo clippy --all-targets -- -D warnings                # linter (same as CI)
node tools/smoke-test.mjs                                # smoke test, development build
node tools/smoke-test.mjs --exe target/release/tunes.exe # smoke test, release build
```

The **smoke test** starts the app, checks ten things and quits it again: window and title bar,
Apple's player, own scripts, requests with a body (regression test), title bar ↔ app,
playback of three tracks, skipping, current track in the title bar, cache, page errors.
Signed in, it plays full tracks from your library; signed out, previews – always **muted**,
and the volume is restored afterwards. Quit other Tunes instances first.

`TUNES_DEBUG_PORT=9333` opens the app's Chrome DevTools (`http://127.0.0.1:9333`).

## Architecture

One frameless window with two areas: our own title bar (local page) on top, Apple's web
player below.

| File | Purpose |
|---|---|
| `src/main.rs` | Startup, plugins, tray, shortcuts, clean shutdown |
| `src/layout.rs` | Window with title bar + player, link rules, load watchdog, browser arguments |
| `src/player.rs` | Playback state, controls, notifications, sleep timer |
| `src/media.rs` | Windows media controls (SMTC): media keys, overlay with artwork |
| `src/taskbar.rs` | Taskbar thumbnail buttons |
| `src/i18n.rs` | English/German, based on the Windows display language |
| `src/player.js` | In Apple's page: reports track and back/forward, self-healing |
| `src/perf.js` | In Apple's page: performance fixes (artwork stutter, cache) |
| `src/theme.css` | Custom CSS for Apple's page |
| `ui/titlebar.html` | The title bar |
| `capabilities/` | Permissions: the title bar may control the window, Apple's page may only report track and back/forward |
| `tools/smoke-test.mjs` | Automated smoke test |
| `tools/build-release.ps1` | Release build without local paths |

Controls call the MusicKit instance that Apple's page itself uses
(`MusicKit.getInstance().play()` etc.) – more robust than clicking buttons.

**If Apple changes the page**, the `perf.js` fixes might stop working. The page still works,
just slower. Kill switch in DevTools: `localStorage.setItem("tunes:perf", "off")`, then reload.

## Creating a release

1. Bump the version in **`Cargo.toml`** and **`tauri.conf.json`** (both the same).
2. In **`CHANGELOG.md`**, rename `## [Unreleased]` to `## [X.Y.Z] - YYYY-MM-DD`, add a new
   empty `[Unreleased]` section and update the links at the bottom.
3. Check locally: `cargo test`, `tools/build-release.ps1`,
   `node tools/smoke-test.mjs --exe target/release/tunes.exe`.
4. Commit, then tag and push:
   ```powershell
   git tag vX.Y.Z
   git push origin main vX.Y.Z
   ```
5. The **Release** action checks that tag and versions match, builds the installer and creates a
   **draft release** with the changelog notes.
6. On GitHub under *Releases*, review the draft and click **Publish release**.

To only build the installer without a release: *Actions → Release → Run workflow*. The
installer is then attached to the run as an artifact.

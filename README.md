<div align="center">

<img src="icons/icon.png" width="96" alt="Tunes icon" />

# Tunes

**Apple Music as a real desktop app for Windows.**
Fast, lightweight, with media keys, a tray icon and everything you expect from a music player.

[**Download**](https://github.com/KostasBest/tunes-desktop/releases/latest) ·
[Features](#features) · [Usage](#usage) · [FAQ](#faq) · [Contributing](CONTRIBUTING.md)

<img src="docs/screenshot.png" width="900" alt="Tunes showing the New page of Apple Music" />

</div>

---

**Remember iTunes on Windows?** If you've ever used it, you know the feeling: you just wanted to
play one song, and somehow ended up watching a progress bar think about its life choices.
We love music too much for that.

**Tunes** is the opposite: a small, fast window for Apple Music. Press play. That's it.
No time machine back to 2009 required.

---

Tunes shows Apple's official web player (music.apple.com) in its own app window and adds what
a browser tab can't: media keys, the Windows media overlay, taskbar buttons, a tray icon, a
sleep timer and noticeably smoother page changes.

You sign in with your Apple ID as usual. There are no extra costs; you only need an
**Apple Music subscription** (without one, Apple plays 30-second previews).

> Tunes is an independent project and is not affiliated with Apple Inc.
> Apple Music is a trademark of Apple Inc.

## Install

1. Download `Tunes_<version>_x64-setup.exe` from
   [**Releases**](https://github.com/KostasBest/tunes-desktop/releases/latest) and run it.
2. Open Tunes, click **Sign In** in the top right and sign in with your Apple ID. Done.

- **No admin rights needed.** Installs to `%LOCALAPPDATA%\Tunes` with a Start menu entry.
- **Updating:** install the new version over the old one. Sign-in and settings are kept.
- **Uninstall:** *Settings → Apps → Tunes*.
- **Requirements:** Windows 10 or 11 (64-bit). WebView2 ships with Windows 11 and is installed
  automatically if missing.
- **Language:** English, or German if Windows is set to German.

> **Windows SmartScreen** warns on first launch because the installer isn't code-signed (yet):
> *More info → Run anyway*.

## Features

**A proper music player**
- **Media keys** on your keyboard (play/pause, next, previous) – everywhere, even in the background
- **Windows media overlay** with title, artist, album and artwork (volume flyout, quick settings,
  lock screen)
- **Taskbar preview buttons** for previous / play-pause / next – hover the Tunes taskbar icon
- **Tray icon** with controls; the tooltip shows the current track
- **Keeps playing in the background:** the X button only hides the window, quit from the tray
- **Track change notifications** while Tunes isn't in front (can be turned off)
- **Start with Windows** (toggle in the tray) – starts quietly in the tray

**Custom title bar**
- Back/forward, current track with artwork (click = play/pause)
- **Sleep timer:** pauses after 15–90 minutes, remaining time is shown
- **Pin:** keep the window on top

**Faster and more reliable than the website** (measured on playlists with 100 tracks)

| | in the browser | in Tunes |
|---|---|---|
| Stutter when opening a playlist | 450–660 ms | 190–340 ms |
| Switching to a page you already visited | 300–600 ms | 70–90 ms |

A track starts playing in about 0.6 s.

- **Self-healing:** Apple's DRM can get stuck, and then a track loads forever. Tunes notices
  after 10 s, reloads the player and continues at the same position.
- Remembers window size and position; launching it again just brings the existing window to the front.

## Usage

| Shortcut | Action |
|---|---|
| Media keys ⏯ / ⏭ / ⏮ | Play/pause, next, previous track |
| `Ctrl` + `Alt` + `P` | Play/pause (works everywhere) |
| `Ctrl` + `Alt` + `→` / `←` | Next / previous track (works everywhere) |
| `Alt` + `←` / `→` | Back / forward inside the app |
| Double-click the title bar | Maximize / restore |

**Tray menu** (right-click the icon next to the clock): play/pause, next/previous,
notifications, start with Windows, show window, **Quit**.

## FAQ

**Some tracks are grayed out (marked "E").**
Those are explicit tracks, and your Apple account has a content restriction enabled. You can
change it in the settings of Apple Music or your Apple account (content restrictions /
explicit content). For child or family accounts only the family organizer can change it.

**I only hear 30-second previews.**
That happens when you're not signed in or don't have an active Apple Music subscription.

**A track keeps loading.**
Tunes reloads the player automatically after 10 s and continues playing. If that doesn't help,
quit Tunes from the tray and start it again. If it keeps happening, please
[report a bug](https://github.com/KostasBest/tunes-desktop/issues/new/choose).

**Is there a Linux or macOS version?**
Not for now – Tunes is Windows-only. On Linux, the system web view has no Widevine DRM, so
Apple Music would only play 30-second previews. On macOS, Apple's own Music app already exists.

**Why not just use the browser?**
A browser tab has no taskbar buttons, no tray icon and no sleep timer, it gets lost between
other tabs, and page changes are noticeably slower (see the table above).

## Privacy

- Tunes collects **no data** and has **no telemetry** of its own. There is no Tunes server.
- Signing in happens directly with Apple. Sign-in data is only stored locally in the app
  profile (`%LOCALAPPDATA%\dev.tunes.desktop`), just like in a browser.
- What music.apple.com itself collects is covered by [Apple's privacy policy](https://www.apple.com/legal/privacy/).
- Apple's page can only tell the app two things: which track is playing and whether
  back/forward is possible (technically enforced, see `capabilities/player.json`).

## Contributing

Bug reports and ideas are welcome as [issues](https://github.com/KostasBest/tunes-desktop/issues/new/choose).
How to build, test and release Tunes is described in [CONTRIBUTING.md](CONTRIBUTING.md).
Changes per version: [CHANGELOG.md](CHANGELOG.md).

## License

[MIT](LICENSE) © 2026 KostasBest

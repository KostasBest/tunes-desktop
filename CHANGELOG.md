# Changelog

All notable changes to Tunes. The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/)
and this project follows [Semantic Versioning](https://semver.org/).

## [Unreleased]

## [0.2.0] - 2026-12-18

First public version.

### Features
- Apple's web player (music.apple.com) as a Windows app, sign in with your Apple ID.
- Media keys and the Windows media overlay with title, album and artwork.
- Taskbar preview buttons (previous, play/pause, next).
- Custom title bar: back/forward, current track with artwork, sleep timer, keep on top.
- Tray icon with controls, track change notifications, global shortcuts (Ctrl+Alt+P/←/→).
- "Start with Windows" in the tray menu (starts quietly in the tray).
- English and German, based on the Windows display language.
- Installer without admin rights.

### Performance and reliability
- Less stutter when opening playlists (450–660 ms → 190–340 ms main-thread blocking) and
  near-instant switching to visited pages (300–600 ms → 70–90 ms).
- Tracks start in about 0.6 s; play via tray, shortcuts, taskbar and media keys works without
  clicking into the page first.
- Self-healing: if Apple's DRM gets stuck and a track loads forever, Tunes reloads the player
  after 10 s and continues at the same position. The player also reloads once after signing in,
  and Apple's page is reloaded if it hangs on startup.
- Clean shutdown so sign-in data is always saved.

[Unreleased]: https://github.com/KostasBest/tunes-desktop/compare/v0.2.0...HEAD
[0.2.0]: https://github.com/KostasBest/tunes-desktop/releases/tag/v0.2.0

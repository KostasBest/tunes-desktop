//! Playback state, controls, notifications and sleep timer.

use crate::i18n::{lang, tr};
use serde::{Deserialize, Serialize};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tauri::{
    AppHandle, Emitter, Manager, State,
    menu::{Menu, MenuItem, PredefinedMenuItem},
};
use tauri_plugin_notification::NotificationExt;

/// What's playing. Reported by Apple's page (src/player.js).
#[derive(Clone, Default, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NowPlaying {
    pub id: Option<String>,
    pub title: Option<String>,
    pub artist: Option<String>,
    pub album: Option<String>,
    pub artwork: Option<String>,
    /// Larger artwork for the Windows media overlay
    pub artwork_large: Option<String>,
    pub playing: bool,
}

impl NowPlaying {
    /// Data comes from a web page: limit lengths, https images only.
    fn sanitized(mut self) -> Self {
        let cut = |s: &mut Option<String>| {
            if let Some(v) = s
                && v.chars().count() > 200
            {
                *v = v.chars().take(200).collect();
            }
        };
        cut(&mut self.id);
        cut(&mut self.title);
        cut(&mut self.artist);
        cut(&mut self.album);
        let https = |a: &String| a.starts_with("https://") && a.len() < 600;
        self.artwork = self.artwork.filter(https);
        self.artwork_large = self.artwork_large.filter(https);
        self
    }

    pub fn label(&self) -> Option<String> {
        let title = self.title.as_deref()?;
        Some(match self.artist.as_deref() {
            Some(artist) if !artist.is_empty() => format!("{title} – {artist}"),
            _ => title.to_string(),
        })
    }
}

pub struct Player {
    now: Mutex<NowPlaying>,
    /// Notify on track change (only while the window isn't in front)
    pub notify: AtomicBool,
    sleep_gen: AtomicU64,
    sleep_until: Mutex<Option<u64>>,
    nav: Mutex<NavState>,
}

/// Whether back/forward is currently possible in Apple's page.
#[derive(Clone, Copy, Default, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NavState {
    pub can_go_back: bool,
    pub can_go_forward: bool,
}

impl Default for Player {
    fn default() -> Self {
        Self {
            now: Mutex::default(),
            notify: AtomicBool::new(true),
            sleep_gen: AtomicU64::new(0),
            sleep_until: Mutex::new(None),
            nav: Mutex::default(),
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UiState {
    now: NowPlaying,
    sleep_until: Option<u64>,
    nav: NavState,
    /// Development build (cargo run)? The title bar then shows "DEV".
    dev: bool,
    /// UI language for the title bar ("en" / "de").
    lang: &'static str,
}

// ----------------------------------------------------------------- Commands

/// From Apple's page: the current track changed.
#[tauri::command]
pub fn player_state(app: AppHandle, player: State<'_, Player>, now: NowPlaying) {
    let now = now.sanitized();
    let previous = {
        let mut slot = player.now.lock().unwrap();
        if *slot == now {
            return;
        }
        std::mem::replace(&mut *slot, now.clone())
    };

    let label = now.label();
    if let Some(w) = app.get_window("main") {
        let _ = w.set_title(label.as_deref().unwrap_or("Tunes"));
    }
    if let Some(tray) = app.tray_by_id("tunes") {
        let _ = tray.set_tooltip(Some(label.as_deref().unwrap_or("Tunes")));
    }
    let _ = app.emit("now-playing", &now);
    #[cfg(windows)]
    {
        crate::taskbar::set_playing(&app, now.playing);
        crate::media::update(&app, now.clone());
    }

    // New track while you're not looking -> short Windows notification.
    // Not for the first track after start/reload (previous empty), only on changes.
    let new_song =
        previous.id.is_some() && now.id.is_some() && now.id != previous.id && now.playing;
    if new_song && player.notify.load(Ordering::Relaxed) && !window_in_front(&app) {
        let _ = app
            .notification()
            .builder()
            .title(now.title.clone().unwrap_or_default())
            .body(match (&now.artist, &now.album) {
                (Some(a), Some(b)) if !b.is_empty() => format!("{a} · {b}"),
                (Some(a), _) => a.clone(),
                _ => String::new(),
            })
            .show();
    }
}

/// For the title bar on startup.
#[tauri::command]
pub fn get_state(player: State<'_, Player>) -> UiState {
    UiState {
        now: player.now.lock().unwrap().clone(),
        sleep_until: *player.sleep_until.lock().unwrap(),
        nav: *player.nav.lock().unwrap(),
        dev: cfg!(debug_assertions),
        lang: lang().code(),
    }
}

/// From Apple's page: whether back/forward is possible.
#[tauri::command]
pub fn nav_state(
    app: AppHandle,
    player: State<'_, Player>,
    can_go_back: bool,
    can_go_forward: bool,
) {
    let nav = NavState {
        can_go_back,
        can_go_forward,
    };
    let mut slot = player.nav.lock().unwrap();
    if *slot != nav {
        *slot = nav;
        let _ = app.emit("nav-state", nav);
    }
}

/// Title bar buttons: back/forward and play/pause.
#[tauri::command]
pub fn player_cmd(app: AppHandle, action: String) {
    control(&app, &action);
}

/// Opens the sleep timer menu at the mouse position.
#[tauri::command]
pub fn sleep_menu(app: AppHandle) -> tauri::Result<()> {
    let Some(window) = app.get_window("main") else {
        return Ok(());
    };
    let active = app.state::<Player>().sleep_until.lock().unwrap().is_some();
    let mut items: Vec<MenuItem<_>> = Vec::new();
    for min in [15, 30, 45, 60, 90] {
        items.push(MenuItem::with_id(
            &app,
            format!("sleep:{min}"),
            match lang() {
                crate::i18n::Lang::De => format!("In {min} Minuten pausieren"),
                crate::i18n::Lang::En => format!("Pause in {min} minutes"),
            },
            true,
            None::<&str>,
        )?);
    }
    let off = MenuItem::with_id(
        &app,
        "sleep:0",
        tr("Turn off sleep timer", "Schlaf-Timer aus"),
        active,
        None::<&str>,
    )?;
    let sep = PredefinedMenuItem::separator(&app)?;
    let mut refs: Vec<&dyn tauri::menu::IsMenuItem<_>> = items.iter().map(|i| i as _).collect();
    refs.push(&sep);
    refs.push(&off);
    let menu = Menu::with_items(&app, &refs)?;
    window.popup_menu(&menu)
}

// ----------------------------------------------------------------- Helpers

/// Controls the player in Apple's page through the MusicKit instance the page itself uses.
pub fn control(app: &AppHandle, action: &str) {
    let js = match action {
        "toggle" => {
            "{ const m = window.MusicKit?.getInstance?.(); if (m) m.isPlaying ? m.pause() : m.play(); }"
        }
        "play" => "{ const m = window.MusicKit?.getInstance?.(); if (m) m.play(); }",
        "pause" => "{ const m = window.MusicKit?.getInstance?.(); if (m) m.pause(); }",
        "next" => "{ const m = window.MusicKit?.getInstance?.(); if (m) m.skipToNextItem(); }",
        "prev" => "{ const m = window.MusicKit?.getInstance?.(); if (m) m.skipToPreviousItem(); }",
        "back" => "history.back()",
        "forward" => "history.forward()",
        _ => return,
    };
    if let Some(webview) = app.get_webview("player") {
        let _ = webview.eval(js);
    }
}

/// Sets the sleep timer (0 = off). Pauses when it runs out.
pub fn set_sleep_timer(app: &AppHandle, minutes: u64) {
    let player = app.state::<Player>();
    let generation = player.sleep_gen.fetch_add(1, Ordering::SeqCst) + 1;
    let until = (minutes > 0).then(|| now_ms() + minutes * 60_000);
    *player.sleep_until.lock().unwrap() = until;
    let _ = app.emit("sleep-timer", until);
    if minutes == 0 {
        return;
    }

    let app = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_secs(minutes * 60));
        let player = app.state::<Player>();
        // Reset or turned off in the meantime?
        if player.sleep_gen.load(Ordering::SeqCst) != generation {
            return;
        }
        *player.sleep_until.lock().unwrap() = None;
        control(&app, "pause");
        let _ = app.emit("sleep-timer", None::<u64>);
        let _ = app
            .notification()
            .builder()
            .title(tr("Sleep timer", "Schlaf-Timer"))
            .body(tr(
                "Music paused. Good night!",
                "Musik wurde pausiert. Gute Nacht!",
            ))
            .show();
    });
}

fn window_in_front(app: &AppHandle) -> bool {
    app.get_window("main")
        .map(|w| w.is_visible().unwrap_or(false) && w.is_focused().unwrap_or(false))
        .unwrap_or(false)
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sanitize_cuts_long_text_and_rejects_non_https_artwork() {
        let n = NowPlaying {
            title: Some("x".repeat(500)),
            artwork: Some("javascript:alert(1)".into()),
            ..Default::default()
        }
        .sanitized();
        assert_eq!(n.title.unwrap().chars().count(), 200);
        assert_eq!(n.artwork, None);

        let ok = NowPlaying {
            artwork: Some("https://is1-ssl.mzstatic.com/a.jpg".into()),
            ..Default::default()
        }
        .sanitized();
        assert!(ok.artwork.is_some());
    }

    #[test]
    fn label_joins_title_and_artist() {
        let n = NowPlaying {
            title: Some("Junge".into()),
            artist: Some("Die Ärzte".into()),
            ..Default::default()
        };
        assert_eq!(n.label().unwrap(), "Junge – Die Ärzte");
        assert_eq!(NowPlaying::default().label(), None);
    }
}

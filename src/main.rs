// No console window for release builds on Windows.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

//! Tunes: a desktop window for Apple's web player (music.apple.com).
//!
//! No developer key needed: the page is Apple's own player and you sign in with your
//! Apple ID as usual. The app adds desktop features on top.

mod i18n;
mod layout;
#[cfg(windows)]
mod media;
mod player;
#[cfg(windows)]
mod taskbar;

use i18n::tr;
use std::sync::atomic::Ordering;
use tauri::{
    AppHandle, Manager, WindowEvent,
    menu::{CheckMenuItem, Menu, MenuItem, PredefinedMenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
};
use tauri_plugin_autostart::{MacosLauncher, ManagerExt};
use tauri_plugin_global_shortcut::{Code, GlobalShortcutExt, Modifiers, Shortcut, ShortcutState};
use tauri_plugin_window_state::StateFlags;

/// Global shortcuts, work even while Tunes is in the background.
const SHORTCUTS: [(Code, &str); 3] = [
    (Code::KeyP, "toggle"),     // Ctrl+Alt+P
    (Code::ArrowRight, "next"), // Ctrl+Alt+→
    (Code::ArrowLeft, "prev"),  // Ctrl+Alt+←
];

/// Windows starts the app with this argument at sign-in (see tray menu).
const AUTOSTART_ARG: &str = "--autostart";

fn shortcut(code: Code) -> Shortcut {
    Shortcut::new(Some(Modifiers::CONTROL | Modifiers::ALT), code)
}

/// Quit cleanly: destroy the window first so WebView2 flushes cookies and
/// sign-in data to disk, then exit.
fn quit_app(app: &AppHandle) {
    if let Some(w) = app.get_window("main") {
        let _ = w.destroy();
    }
    let app = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_millis(400));
        app.exit(0);
    });
}

fn show_main(app: &AppHandle) {
    if let Some(w) = app.get_window("main") {
        let _ = w.unminimize();
        let _ = w.show();
        let _ = w.set_focus();
    }
}

fn build_tray(app: &tauri::App) -> tauri::Result<()> {
    let item = |id: &str, text: &str| MenuItem::with_id(app, id, text, true, None::<&str>);
    let toggle = item(
        "toggle",
        tr("Play / Pause\tCtrl+Alt+P", "Play / Pause\tStrg+Alt+P"),
    )?;
    let prev = item(
        "prev",
        tr("Previous track\tCtrl+Alt+←", "Vorheriger Titel\tStrg+Alt+←"),
    )?;
    let next = item(
        "next",
        tr("Next track\tCtrl+Alt+→", "Nächster Titel\tStrg+Alt+→"),
    )?;
    let notify = CheckMenuItem::with_id(
        app,
        "notify",
        tr("Notify on track change", "Benachrichtigung bei Songwechsel"),
        true,
        true,
        None::<&str>,
    )?;
    let autostart_on = app.autolaunch().is_enabled().unwrap_or(false);
    let autostart = CheckMenuItem::with_id(
        app,
        "autostart",
        tr("Start with Windows", "Mit Windows starten"),
        true,
        autostart_on,
        None::<&str>,
    )?;
    let show = item("show", tr("Show window", "Fenster anzeigen"))?;
    let quit = item("quit", tr("Quit", "Beenden"))?;
    let sep1 = PredefinedMenuItem::separator(app)?;
    let sep2 = PredefinedMenuItem::separator(app)?;
    let menu = Menu::with_items(
        app,
        &[
            &toggle, &prev, &next, &sep1, &notify, &autostart, &sep2, &show, &quit,
        ],
    )?;

    TrayIconBuilder::with_id("tunes")
        .tooltip("Tunes")
        .icon(
            app.default_window_icon()
                .cloned()
                .expect("app icon missing"),
        )
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(move |app, event| match event.id().as_ref() {
            "show" => show_main(app),
            "quit" => quit_app(app),
            "notify" => {
                let on = notify.is_checked().unwrap_or(true);
                app.state::<player::Player>()
                    .notify
                    .store(on, Ordering::Relaxed);
            }
            "autostart" => {
                let al = app.autolaunch();
                let result = if autostart.is_checked().unwrap_or(false) {
                    al.enable()
                } else {
                    al.disable()
                };
                if result.is_err() {
                    // Didn't work: reset the check mark to the real state.
                    let _ = autostart.set_checked(al.is_enabled().unwrap_or(false));
                }
            }
            action => player::control(app, action),
        })
        // Left-click on the tray icon brings the window to the front.
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                show_main(tray.app_handle());
            }
        })
        .build(app)?;
    Ok(())
}

fn main() {
    tauri::Builder::default()
        // Second launch -> bring the existing window to the front instead of a new instance.
        .plugin(tauri_plugin_single_instance::init(|app, _, _| {
            show_main(app)
        }))
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_notification::init())
        // Autostart: launches with "--autostart" and then stays quietly in the tray.
        .plugin(tauri_plugin_autostart::init(
            MacosLauncher::LaunchAgent,
            Some(vec![AUTOSTART_ARG]),
        ))
        // Remember window size/position (not visibility/decorations: the app controls those).
        .plugin(
            tauri_plugin_window_state::Builder::default()
                .with_state_flags(StateFlags::SIZE | StateFlags::POSITION | StateFlags::MAXIMIZED)
                .build(),
        )
        .plugin(
            tauri_plugin_global_shortcut::Builder::new()
                .with_handler(|app, pressed, event| {
                    if event.state() != ShortcutState::Pressed {
                        return;
                    }
                    if let Some((_, action)) = SHORTCUTS
                        .iter()
                        .find(|(code, _)| shortcut(*code) == *pressed)
                    {
                        player::control(app, action);
                    }
                })
                .build(),
        )
        .manage(player::Player::default())
        .invoke_handler(tauri::generate_handler![
            player::player_state,
            player::nav_state,
            player::get_state,
            player::player_cmd,
            player::sleep_menu,
        ])
        .setup(|app| {
            // On autostart don't pop up, stay quietly in the tray.
            let visible = !std::env::args().any(|a| a == AUTOSTART_ARG);
            let window = layout::build(app, visible)?;
            #[cfg(windows)]
            {
                taskbar::init(app.handle(), &window)?;
                media::init(app.handle(), &window)?;
            }
            build_tray(app)?;

            for (code, _) in SHORTCUTS {
                // If another program already owns the shortcut, just skip it.
                if let Err(e) = app.global_shortcut().register(shortcut(code)) {
                    eprintln!("Shortcut not available: {e}");
                }
            }

            // Selection in the sleep timer menu (popup from the title bar)
            app.on_menu_event(|app, event| {
                if let Some(min) = event.id().as_ref().strip_prefix("sleep:") {
                    player::set_sleep_timer(app, min.parse().unwrap_or(0));
                }
            });
            Ok(())
        })
        .on_window_event(|window, event| match event {
            // X only hides the window: music keeps playing. Quit via the tray menu.
            WindowEvent::CloseRequested { api, .. } if window.label() == "main" => {
                api.prevent_close();
                let _ = window.hide();
            }
            WindowEvent::Resized(_) | WindowEvent::ScaleFactorChanged { .. } => {
                layout::relayout(window);
            }
            _ => {}
        })
        .run(tauri::generate_context!())
        .expect("failed to start Tunes");
}

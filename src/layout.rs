//! Window layout: one frameless window with two areas.
//!
//!   ┌──────────────────────────────────────────────┐
//!   │ titlebar  (local: ui/titlebar.html)          │  TITLE_H
//!   ├──────────────────────────────────────────────┤
//!   │ player    (music.apple.com)                  │
//!   └──────────────────────────────────────────────┘
//!
//! The title bar is our own local page and may control the window.
//! Apple's page may only report what's playing and the back/forward state (see capabilities/).

use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};
use std::time::Duration;
use tauri::webview::PageLoadEvent;
use tauri::{
    App, LogicalPosition, LogicalSize, Manager, Theme, Url, WebviewBuilder, WebviewUrl, Window,
    WindowBuilder, webview::NewWindowResponse,
};
use tauri_plugin_opener::OpenerExt;

/// Load watchdog: if Apple's page is still loading after LOAD_TIMEOUT,
/// reload it (at most MAX_AUTO_RELOADS times in a row).
const LOAD_TIMEOUT: Duration = Duration::from_secs(20);
const MAX_AUTO_RELOADS: u32 = 3;
static LOAD_GEN: AtomicU64 = AtomicU64::new(0);
static FINISHED_GEN: AtomicU64 = AtomicU64::new(0);
static AUTO_RELOADS: AtomicU32 = AtomicU32::new(0);

pub const TITLE_H: f64 = 40.0;
/// No storefront in the URL: Apple picks the right country/language itself.
const START_URL: &str = "https://music.apple.com/";

/// Same background as Apple's dark mode, so nothing flashes white.
pub const DARK_BG: tauri::webview::Color = tauri::webview::Color(31, 31, 31, 255);

/// WebView2 browser arguments (apply to both areas and must be identical there).
/// - Keeps Tauri's default (`--disable-features=…`).
/// - `HardwareMediaKeyHandling` off: otherwise WebView2 creates a SECOND Windows media
///   session ("msedgewebview2.exe") next to our own (src/media.rs).
/// - Allow autoplay: play via tray, shortcuts, taskbar and media keys doesn't arrive as a
///   click in the page and would be blocked otherwise.
/// - `TUNES_DEBUG_PORT=9333` opens the DevTools port (for tools/smoke-test.mjs).
fn browser_args() -> String {
    let mut args = String::from(
        "--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection,HardwareMediaKeyHandling \
         --autoplay-policy=no-user-gesture-required",
    );
    if let Ok(port) = std::env::var("TUNES_DEBUG_PORT")
        && port.parse::<u16>().is_ok()
    {
        args.push_str(&format!(" --remote-debugging-port={port}"));
    }
    args
}

const THEME_CSS: &str = include_str!("theme.css");
const PERF_JS: &str = include_str!("perf.js");
const PLAYER_JS: &str = include_str!("player.js");

/// Only Apple pages may run inside the app window (player + Apple ID sign-in).
pub fn is_apple(url: &Url) -> bool {
    match (url.scheme(), url.host_str()) {
        ("about", _) => true,
        ("https", Some(host)) => host == "apple.com" || host.ends_with(".apple.com"),
        _ => false,
    }
}

fn open_external(app: &tauri::AppHandle, url: &Url) {
    if matches!(url.scheme(), "http" | "https" | "mailto") {
        let _ = app.opener().open_url(url.as_str(), None::<&str>);
    }
}

/// Injects the theme CSS as soon as the page has a <head>.
fn theme_script() -> String {
    let css = serde_json::to_string(THEME_CSS).expect("CSS as JSON string");
    format!(
        r#"(() => {{
  if (location.hostname !== "music.apple.com") return;
  const add = () => {{
    if (document.getElementById("tunes-theme")) return;
    const s = document.createElement("style");
    s.id = "tunes-theme";
    s.textContent = {css};
    document.head.appendChild(s);
  }};
  if (document.head) add();
  else document.addEventListener("DOMContentLoaded", add, {{ once: true }});
}})();"#
    )
}

pub fn build(app: &App, visible: bool) -> tauri::Result<Window> {
    let window = WindowBuilder::new(app, "main")
        .title("Tunes")
        .inner_size(1280.0, 820.0)
        .min_inner_size(900.0, 600.0)
        .decorations(false) // own title bar
        .theme(Some(Theme::Dark))
        .background_color(DARK_BG)
        .visible(false) // show once everything is set up
        .build()?;

    let size = logical_size(&window);

    let args = browser_args();
    let titlebar = WebviewBuilder::new("titlebar", WebviewUrl::App("titlebar.html".into()))
        .additional_browser_args(&args)
        .background_color(DARK_BG);
    window.add_child(
        titlebar,
        LogicalPosition::new(0.0, 0.0),
        LogicalSize::new(size.width, TITLE_H),
    )?;

    let nav_app = app.handle().clone();
    let popup_app = app.handle().clone();
    let player = WebviewBuilder::new("player", WebviewUrl::External(START_URL.parse().unwrap()))
        .additional_browser_args(&args)
        .background_color(DARK_BG)
        .initialization_script(PERF_JS)
        .initialization_script(PLAYER_JS)
        .initialization_script(theme_script())
        // Open foreign pages in the default browser, not in the app window.
        .on_navigation(move |url| {
            if is_apple(url) {
                true
            } else {
                open_external(&nav_app, url);
                false
            }
        })
        .on_page_load(|webview, payload| {
            if payload.url().host_str() != Some("music.apple.com") {
                return;
            }
            match payload.event() {
                PageLoadEvent::Started => {
                    let generation = LOAD_GEN.fetch_add(1, Ordering::SeqCst) + 1;
                    std::thread::spawn(move || {
                        std::thread::sleep(LOAD_TIMEOUT);
                        let stuck = LOAD_GEN.load(Ordering::SeqCst) == generation
                            && FINISHED_GEN.load(Ordering::SeqCst) != generation;
                        if stuck && AUTO_RELOADS.fetch_add(1, Ordering::SeqCst) < MAX_AUTO_RELOADS {
                            eprintln!(
                                "Apple's page still loading after {LOAD_TIMEOUT:?} - reloading"
                            );
                            let _ = webview.reload();
                        }
                    });
                }
                PageLoadEvent::Finished => {
                    FINISHED_GEN.store(LOAD_GEN.load(Ordering::SeqCst), Ordering::SeqCst);
                    AUTO_RELOADS.store(0, Ordering::SeqCst);
                }
            }
        })
        // Allow popups (e.g. Apple ID sign-in) if they belong to Apple.
        .on_new_window(move |url, _| {
            if is_apple(&url) {
                NewWindowResponse::Allow
            } else {
                open_external(&popup_app, &url);
                NewWindowResponse::Deny
            }
        });
    window.add_child(
        player,
        LogicalPosition::new(0.0, TITLE_H),
        LogicalSize::new(size.width, (size.height - TITLE_H).max(0.0)),
    )?;

    // On Windows, frameless windows only get their invisible resize borders
    // when "resizable" is set after the webviews were added.
    window.set_resizable(true)?;
    if visible {
        window.show()?;
        window.set_focus()?;
    }
    Ok(window)
}

/// Fits both areas to the new window size.
pub fn relayout(window: &Window) {
    let size = logical_size(window);
    if size.width < 1.0 || size.height < 1.0 {
        return; // minimized
    }
    let app = window.app_handle();
    if let Some(t) = app.get_webview("titlebar") {
        let _ = t.set_position(LogicalPosition::new(0.0, 0.0));
        let _ = t.set_size(LogicalSize::new(size.width, TITLE_H));
    }
    if let Some(p) = app.get_webview("player") {
        let _ = p.set_position(LogicalPosition::new(0.0, TITLE_H));
        let _ = p.set_size(LogicalSize::new(
            size.width,
            (size.height - TITLE_H).max(0.0),
        ));
    }
}

fn logical_size(window: &Window) -> LogicalSize<f64> {
    let scale = window.scale_factor().unwrap_or(1.0);
    window
        .inner_size()
        .map(|s| s.to_logical(scale))
        .unwrap_or(LogicalSize::new(1280.0, 820.0))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn u(s: &str) -> Url {
        s.parse().unwrap()
    }

    #[test]
    fn apple_hosts_stay_in_app() {
        assert!(is_apple(&u("https://music.apple.com/de/home")));
        assert!(is_apple(&u("https://idmsa.apple.com/appleauth/auth")));
        assert!(is_apple(&u("https://apple.com/")));
        assert!(is_apple(&u("about:blank")));
    }

    #[test]
    fn everything_else_goes_to_browser() {
        assert!(!is_apple(&u("https://example.com/")));
        assert!(!is_apple(&u("https://evilapple.com/")));
        assert!(!is_apple(&u("https://apple.com.evil.net/")));
        assert!(!is_apple(&u("http://music.apple.com/")));
    }
}

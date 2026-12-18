//! Windows media controls (System Media Transport Controls), like Spotify:
//! - keyboard media keys (play/pause, next, previous) work everywhere
//! - Windows shows title, artist and artwork in the media overlay (volume flyout,
//!   quick settings, lock screen)
//!
//! WebView2's own media session is turned off (see `browser_args` in layout.rs) so there
//! is exactly one session, shown as "Tunes" and including the album.
//! The SMTC object lives on the main thread.

use std::cell::RefCell;
use tauri::{AppHandle, Window};
use windows::Foundation::{TypedEventHandler, Uri};
use windows::Media::{
    MediaPlaybackStatus, MediaPlaybackType, SystemMediaTransportControls,
    SystemMediaTransportControlsButton, SystemMediaTransportControlsButtonPressedEventArgs,
};
use windows::Storage::Streams::RandomAccessStreamReference;
use windows::Win32::Foundation::HWND;
use windows::Win32::System::WinRT::ISystemMediaTransportControlsInterop;
use windows::core::{HSTRING, factory};

use crate::player::NowPlaying;

thread_local! {
    static SMTC: RefCell<Option<SystemMediaTransportControls>> = const { RefCell::new(None) };
    static SHOWN_ID: RefCell<Option<String>> = const { RefCell::new(None) };
}

/// Call once on startup (main thread).
pub fn init(app: &AppHandle, window: &Window) -> tauri::Result<()> {
    let hwnd = HWND(window.hwnd()?.0 as _);
    match create(app, hwnd) {
        Ok(smtc) => SMTC.with(|s| *s.borrow_mut() = Some(smtc)),
        Err(e) => eprintln!("Windows media controls not available: {e}"),
    }
    Ok(())
}

fn create(app: &AppHandle, hwnd: HWND) -> windows::core::Result<SystemMediaTransportControls> {
    let interop = factory::<SystemMediaTransportControls, ISystemMediaTransportControlsInterop>()?;
    let smtc: SystemMediaTransportControls = unsafe { interop.GetForWindow(hwnd)? };
    smtc.SetIsPlayEnabled(true)?;
    smtc.SetIsPauseEnabled(true)?;
    smtc.SetIsNextEnabled(true)?;
    smtc.SetIsPreviousEnabled(true)?;
    smtc.SetIsEnabled(false)?; // only visible once a track is loaded

    let app = app.clone();
    smtc.ButtonPressed(&TypedEventHandler::<
        SystemMediaTransportControls,
        SystemMediaTransportControlsButtonPressedEventArgs,
    >::new(move |_, args| {
        let action = match args.ok()?.Button()? {
            SystemMediaTransportControlsButton::Play => "play",
            SystemMediaTransportControlsButton::Pause => "pause",
            SystemMediaTransportControlsButton::Next => "next",
            SystemMediaTransportControlsButton::Previous => "prev",
            _ => return Ok(()),
        };
        crate::player::control(&app, action);
        Ok(())
    }))?;
    Ok(smtc)
}

/// Track or playback state changed.
pub fn update(app: &AppHandle, now: NowPlaying) {
    let _ = app.run_on_main_thread(move || {
        SMTC.with(|s| {
            if let Some(smtc) = s.borrow().as_ref()
                && let Err(e) = apply(smtc, &now)
            {
                eprintln!("Windows media controls: {e}");
            }
        });
    });
}

fn apply(smtc: &SystemMediaTransportControls, now: &NowPlaying) -> windows::core::Result<()> {
    let Some(title) = now.title.as_deref() else {
        smtc.SetPlaybackStatus(MediaPlaybackStatus::Stopped)?;
        smtc.SetIsEnabled(false)?;
        return Ok(());
    };
    smtc.SetIsEnabled(true)?;
    smtc.SetPlaybackStatus(if now.playing {
        MediaPlaybackStatus::Playing
    } else {
        MediaPlaybackStatus::Paused
    })?;

    // Only refresh the display for a new track (loading artwork has a cost).
    let changed = SHOWN_ID.with(|id| {
        let mut id = id.borrow_mut();
        let differs = *id != now.id;
        *id = now.id.clone();
        differs
    });
    if changed {
        let du = smtc.DisplayUpdater()?;
        du.ClearAll()?;
        du.SetType(MediaPlaybackType::Music)?;
        let music = du.MusicProperties()?;
        music.SetTitle(&HSTRING::from(title))?;
        music.SetArtist(&HSTRING::from(now.artist.as_deref().unwrap_or("")))?;
        music.SetAlbumTitle(&HSTRING::from(now.album.as_deref().unwrap_or("")))?;
        if let Some(url) = now.artwork_large.as_deref().or(now.artwork.as_deref())
            && let Ok(uri) = Uri::CreateUri(&HSTRING::from(url))
        {
            du.SetThumbnail(&RandomAccessStreamReference::CreateFromUri(&uri)?)?;
        }
        du.Update()?;
    }
    Ok(())
}

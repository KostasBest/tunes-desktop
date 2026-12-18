//! Buttons in the taskbar thumbnail preview (previous, play/pause, next) - like Spotify.
//!
//! Windows shows them below the preview when hovering the Tunes taskbar icon.
//! Clicks arrive at the window as WM_COMMAND with THBN_CLICKED, so we hook in via
//! window subclassing. Everything here runs on the main thread (where the COM object lives).

use crate::i18n::tr;
use std::cell::RefCell;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU32, Ordering};
use tauri::{AppHandle, Window};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::Graphics::Gdi::{CreateBitmap, DeleteObject};
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance};
use windows::Win32::UI::Shell::{
    DefSubclassProc, ITaskbarList3, SetWindowSubclass, THB_FLAGS, THB_ICON, THB_TOOLTIP,
    THBF_ENABLED, THBN_CLICKED, THUMBBUTTON, TaskbarList,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateIconIndirect, GetSystemMetrics, HICON, ICONINFO, RegisterWindowMessageW, SM_CXSMICON,
    WM_COMMAND,
};
use windows::core::{IUnknown, w};

// Unusual ids so they don't collide with menu ids (both arrive as WM_COMMAND).
const ID_PREV: u32 = 0x7A01;
const ID_TOGGLE: u32 = 0x7A02;
const ID_NEXT: u32 = 0x7A03;
const SUBCLASS_ID: usize = 0x7A00;

static APP: OnceLock<AppHandle> = OnceLock::new();
static MAIN_HWND: AtomicIsize = AtomicIsize::new(0);
static TASKBAR_CREATED: AtomicU32 = AtomicU32::new(0);
static PLAYING: AtomicBool = AtomicBool::new(false);

thread_local! {
    static TASKBAR: RefCell<Option<ITaskbarList3>> = const { RefCell::new(None) };
    static ICONS: RefCell<Option<Icons>> = const { RefCell::new(None) };
}

/// Call once on startup (main thread), after the window exists.
pub fn init(app: &AppHandle, window: &Window) -> tauri::Result<()> {
    let _ = APP.set(app.clone());
    let hwnd = HWND(window.hwnd()?.0 as _);
    MAIN_HWND.store(hwnd.0 as isize, Ordering::SeqCst);
    unsafe {
        // Sent when Windows (re)creates the taskbar button: on startup, when the window
        // is shown again from the tray, and after an Explorer restart.
        TASKBAR_CREATED.store(
            RegisterWindowMessageW(w!("TaskbarButtonCreated")),
            Ordering::SeqCst,
        );
        let _ = SetWindowSubclass(hwnd, Some(subclass_proc), SUBCLASS_ID, 0);
    }
    add_buttons(hwnd); // in case the button already exists
    Ok(())
}

/// Switch the play/pause icon when the state changes.
pub fn set_playing(app: &AppHandle, playing: bool) {
    if PLAYING.swap(playing, Ordering::SeqCst) == playing {
        return;
    }
    let _ = app.run_on_main_thread(|| {
        let hwnd = HWND(MAIN_HWND.load(Ordering::SeqCst) as _);
        with_taskbar(|tb| unsafe {
            let _ = tb.ThumbBarUpdateButtons(hwnd, &buttons());
        });
    });
}

unsafe extern "system" fn subclass_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    _id: usize,
    _data: usize,
) -> LRESULT {
    let created = TASKBAR_CREATED.load(Ordering::Relaxed);
    if created != 0 && msg == created {
        add_buttons(hwnd);
    } else if msg == WM_COMMAND && ((wparam.0 >> 16) & 0xFFFF) as u32 == THBN_CLICKED {
        let action = match (wparam.0 & 0xFFFF) as u32 {
            ID_PREV => Some("prev"),
            ID_TOGGLE => Some("toggle"),
            ID_NEXT => Some("next"),
            _ => None,
        };
        if let (Some(action), Some(app)) = (action, APP.get()) {
            crate::player::control(app, action);
            return LRESULT(0);
        }
    }
    unsafe { DefSubclassProc(hwnd, msg, wparam, lparam) }
}

fn add_buttons(hwnd: HWND) {
    with_taskbar(|tb| unsafe {
        let b = buttons();
        // "Add" works only once per created taskbar button, after that "Update".
        let result = match tb.ThumbBarAddButtons(hwnd, &b) {
            Ok(()) => Ok("added"),
            Err(_) => tb.ThumbBarUpdateButtons(hwnd, &b).map(|()| "updated"),
        };
        #[cfg(debug_assertions)]
        eprintln!("Taskbar buttons: {result:?}");
        let _ = result;
    });
}

fn with_taskbar(f: impl FnOnce(&ITaskbarList3)) {
    TASKBAR.with(|slot| {
        let mut slot = slot.borrow_mut();
        if slot.is_none() {
            *slot = unsafe {
                CoCreateInstance::<_, ITaskbarList3>(
                    &TaskbarList,
                    None::<&IUnknown>,
                    CLSCTX_INPROC_SERVER,
                )
            }
            .ok()
            .filter(|tb| unsafe { tb.HrInit() }.is_ok());
        }
        if let Some(tb) = slot.as_ref() {
            f(tb);
        }
    });
}

fn buttons() -> [THUMBBUTTON; 3] {
    ICONS.with(|icons| {
        let mut icons = icons.borrow_mut();
        let i = icons.get_or_insert_with(Icons::create);
        let playing = PLAYING.load(Ordering::SeqCst);
        [
            button(ID_PREV, i.prev, tr("Previous track", "Vorheriger Titel")),
            if playing {
                button(ID_TOGGLE, i.pause, "Pause")
            } else {
                button(ID_TOGGLE, i.play, tr("Play", "Wiedergabe"))
            },
            button(ID_NEXT, i.next, tr("Next track", "Nächster Titel")),
        ]
    })
}

fn button(id: u32, icon: HICON, tip: &str) -> THUMBBUTTON {
    let mut b = THUMBBUTTON {
        dwMask: THB_ICON | THB_TOOLTIP | THB_FLAGS,
        iId: id,
        hIcon: icon,
        dwFlags: THBF_ENABLED,
        ..Default::default()
    };
    for (slot, c) in b.szTip.iter_mut().zip(tip.encode_utf16().take(259)) {
        *slot = c;
    }
    b
}

// ----------------------------------------------------------------- Icons

struct Icons {
    prev: HICON,
    play: HICON,
    pause: HICON,
    next: HICON,
}

impl Icons {
    fn create() -> Self {
        // Small system icon size: 16 px at 100 %, 20 at 125 %, 24 at 150 % ...
        let size = unsafe { GetSystemMetrics(SM_CXSMICON) }.clamp(16, 64);
        Self {
            prev: make_icon(size, |u, v| shape_next(1.0 - u, v)),
            play: make_icon(size, shape_play),
            pause: make_icon(size, shape_pause),
            next: make_icon(size, shape_next),
        }
    }
}

// Shapes in 0..1 coordinates (u = left→right, v = top→bottom)
fn shape_play(u: f32, v: f32) -> bool {
    (0.28..=0.80).contains(&u) && (v - 0.5).abs() <= (0.80 - u) / 0.52 * 0.32
}

fn shape_pause(u: f32, v: f32) -> bool {
    (0.22..=0.78).contains(&v) && ((0.26..=0.42).contains(&u) || (0.58..=0.74).contains(&u))
}

fn shape_next(u: f32, v: f32) -> bool {
    let triangle = (0.18..=0.62).contains(&u) && (v - 0.5).abs() <= (0.62 - u) / 0.44 * 0.29;
    let bar = (0.66..=0.78).contains(&u) && (0.21..=0.79).contains(&v);
    triangle || bar
}

/// White icon with smooth edges (4×4 samples per pixel) as an HICON.
fn make_icon(size: i32, shape: impl Fn(f32, f32) -> bool) -> HICON {
    const SS: i32 = 4;
    let n = size as usize;
    let mut bgra = vec![0u8; n * n * 4];
    for y in 0..size {
        for x in 0..size {
            let mut hits = 0;
            for sy in 0..SS {
                for sx in 0..SS {
                    let u = (x as f32 + (sx as f32 + 0.5) / SS as f32) / size as f32;
                    let v = (y as f32 + (sy as f32 + 0.5) / SS as f32) / size as f32;
                    hits += shape(u, v) as i32;
                }
            }
            let a = (hits * 255 / (SS * SS)) as u8;
            let i = (y as usize * n + x as usize) * 4;
            bgra[i..i + 4].copy_from_slice(&[255, 255, 255, a]);
        }
    }
    // 1-bit mask (rows aligned to 16 bits); for 32-bit icons the alpha channel is what counts.
    let mask = vec![0u8; ((size as usize).div_ceil(16) * 2) * n];
    unsafe {
        let hbm_color = CreateBitmap(size, size, 1, 32, Some(bgra.as_ptr().cast()));
        let hbm_mask = CreateBitmap(size, size, 1, 1, Some(mask.as_ptr().cast()));
        let info = ICONINFO {
            fIcon: true.into(),
            xHotspot: 0,
            yHotspot: 0,
            hbmMask: hbm_mask,
            hbmColor: hbm_color,
        };
        let icon = CreateIconIndirect(&info).unwrap_or_default();
        let _ = DeleteObject(hbm_color.into());
        let _ = DeleteObject(hbm_mask.into());
        icon
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shapes_are_where_expected() {
        // Center of the play triangle filled, corners empty
        assert!(shape_play(0.4, 0.5));
        assert!(!shape_play(0.1, 0.1));
        // Pause: two bars with a gap in the middle
        assert!(shape_pause(0.3, 0.5) && shape_pause(0.7, 0.5));
        assert!(!shape_pause(0.5, 0.5));
        // Next: triangle + bar on the right
        assert!(shape_next(0.3, 0.5) && shape_next(0.72, 0.5));
    }
}

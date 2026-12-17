use std::sync::mpsc;
use tracing::{info, warn};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HotkeyAction {
    ToggleOverlay,
    ShowDashboard,
    ToggleLock,
}

#[derive(Debug, Clone)]
pub struct HotkeyStatus {
    pub toggle_overlay_ok: bool,
    pub show_dashboard_ok: bool,
    pub toggle_lock_ok: bool,
}

/// Returns the primary monitor resolution `(width, height)` in logical pixels.
#[cfg(windows)]
pub fn primary_monitor_size() -> (f32, f32) {
    use windows::Win32::UI::WindowsAndMessaging::{GetSystemMetrics, SM_CXSCREEN, SM_CYSCREEN};
    unsafe {
        let w = GetSystemMetrics(SM_CXSCREEN).max(1280) as f32;
        let h = GetSystemMetrics(SM_CYSCREEN).max(720) as f32;
        (w, h)
    }
}

#[cfg(not(windows))]
pub fn primary_monitor_size() -> (f32, f32) {
    (1920.0, 1080.0)
}

/// Computes a clean default top-right position for the overlay (clear of Agent Select & Minimap).
pub fn default_overlay_position(overlay_width: f32) -> [f32; 2] {
    let (screen_w, _) = primary_monitor_size();
    let x = (screen_w - overlay_width - 20.0).max(20.0);
    [x, 24.0]
}

/// Toggles Win32 `WS_EX_LAYERED | WS_EX_TRANSPARENT` (click-through) on the application window.
#[cfg(windows)]
pub fn set_click_through_by_title(window_title: &str, enabled: bool) {
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;
    use windows::core::PCWSTR;
    use windows::Win32::UI::WindowsAndMessaging::{
        FindWindowW, GetWindowLongW, SetWindowLongW, GWL_EXSTYLE, WS_EX_LAYERED, WS_EX_TRANSPARENT,
    };

    let wide: Vec<u16> = OsStr::new(window_title)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();

    unsafe {
        let Ok(hwnd) = FindWindowW(PCWSTR::null(), PCWSTR(wide.as_ptr())) else {
            return;
        };
        if hwnd.0.is_null() {
            return;
        }

        let current_style = GetWindowLongW(hwnd, GWL_EXSTYLE);
        let layered = WS_EX_LAYERED.0 as i32;
        let transparent = WS_EX_TRANSPARENT.0 as i32;

        let new_style = if enabled {
            current_style | layered | transparent
        } else {
            current_style & !transparent
        };

        if new_style != current_style {
            SetWindowLongW(hwnd, GWL_EXSTYLE, new_style);
        }
    }
}

#[cfg(not(windows))]
pub fn set_click_through_by_title(_window_title: &str, _enabled: bool) {}

/// Spawns a dedicated Win32 message-pump thread for `RegisterHotKey` so `winit` never swallows `WM_HOTKEY`.
///
/// Registered shortcuts:
/// - `Alt+V` (id 1): Toggle overlay visibility
/// - `Alt+Shift+V` (id 2): Show Dashboard
/// - `Alt+L` (id 3): Lock / unlock overlay dragging
#[cfg(windows)]
pub fn spawn_hotkey_listener(
    tx: mpsc::Sender<HotkeyAction>,
    on_trigger: Box<dyn Fn() + Send + Sync>,
) -> HotkeyStatus {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        RegisterHotKey, MOD_ALT, MOD_NOREPEAT, MOD_SHIFT, VK_L, VK_V,
    };
    use windows::Win32::UI::WindowsAndMessaging::{GetMessageW, MSG, WM_HOTKEY};

    let (status_tx, status_rx) = mpsc::channel();

    std::thread::spawn(move || unsafe {
        const ID_TOGGLE_OVERLAY: i32 = 1;
        const ID_SHOW_DASHBOARD: i32 = 2;
        const ID_TOGGLE_LOCK: i32 = 3;

        let ok_toggle = RegisterHotKey(
            Some(HWND(std::ptr::null_mut())),
            ID_TOGGLE_OVERLAY,
            MOD_ALT | MOD_NOREPEAT,
            u32::from(VK_V.0),
        )
        .is_ok();

        let ok_dash = RegisterHotKey(
            Some(HWND(std::ptr::null_mut())),
            ID_SHOW_DASHBOARD,
            MOD_ALT | MOD_SHIFT | MOD_NOREPEAT,
            u32::from(VK_V.0),
        )
        .is_ok();

        let ok_lock = RegisterHotKey(
            Some(HWND(std::ptr::null_mut())),
            ID_TOGGLE_LOCK,
            MOD_ALT | MOD_NOREPEAT,
            u32::from(VK_L.0),
        )
        .is_ok();

        if !ok_toggle {
            warn!("Echec RegisterHotKey Alt+V (peut-etre deja utilise par une autre app)");
        }
        if !ok_dash {
            warn!("Echec RegisterHotKey Alt+Shift+V");
        }
        if !ok_lock {
            warn!("Echec RegisterHotKey Alt+L");
        }
        if ok_toggle && ok_dash && ok_lock {
            info!("Raccourcis Win32 actifs : Alt+V, Alt+Shift+V, Alt+L");
        }

        let _ = status_tx.send(HotkeyStatus {
            toggle_overlay_ok: ok_toggle,
            show_dashboard_ok: ok_dash,
            toggle_lock_ok: ok_lock,
        });

        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            if msg.message == WM_HOTKEY {
                let action = match msg.wParam.0 as i32 {
                    ID_TOGGLE_OVERLAY => Some(HotkeyAction::ToggleOverlay),
                    ID_SHOW_DASHBOARD => Some(HotkeyAction::ShowDashboard),
                    ID_TOGGLE_LOCK => Some(HotkeyAction::ToggleLock),
                    _ => None,
                };
                if let Some(act) = action {
                    let _ = tx.send(act);
                    on_trigger();
                }
            }
        }
    });

    status_rx.recv().unwrap_or(HotkeyStatus {
        toggle_overlay_ok: false,
        show_dashboard_ok: false,
        toggle_lock_ok: false,
    })
}

#[cfg(not(windows))]
pub fn spawn_hotkey_listener(
    _tx: mpsc::Sender<HotkeyAction>,
    _on_trigger: Box<dyn Fn() + Send + Sync>,
) -> HotkeyStatus {
    HotkeyStatus {
        toggle_overlay_ok: false,
        show_dashboard_ok: false,
        toggle_lock_ok: false,
    }
}

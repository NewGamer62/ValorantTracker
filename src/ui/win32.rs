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

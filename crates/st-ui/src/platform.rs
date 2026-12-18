use gpui::Window;

/// Apply Windows 11 native Fluent dark titlebar & Mica backdrop when supported.
pub fn apply_fluent_window_backdrop(window: &Window, is_dark: bool, enable_mica: bool) {
    #[cfg(target_os = "windows")]
    {
        use raw_window_handle::{HasWindowHandle, RawWindowHandle};
        use windows_sys::Win32::Graphics::Dwm::DwmSetWindowAttribute;

        let Ok(handle) = HasWindowHandle::window_handle(window) else {
            return;
        };
        if let RawWindowHandle::Win32(h) = handle.as_raw() {
            let hwnd = h.hwnd.get() as *mut core::ffi::c_void;
            // DWMWA_USE_IMMERSIVE_DARK_MODE = 20
            let dark_val: i32 = if is_dark { 1 } else { 0 };
            unsafe {
                let _ = DwmSetWindowAttribute(
                    hwnd,
                    20,
                    &dark_val as *const _ as *const _,
                    std::mem::size_of::<i32>() as u32,
                );
                if enable_mica {
                    // DWMWA_SYSTEMBACKDROP_TYPE = 38, DWMSBT_MAINWINDOW (Mica) = 2
                    let backdrop: i32 = 2;
                    let _ = DwmSetWindowAttribute(
                        hwnd,
                        38,
                        &backdrop as *const _ as *const _,
                        std::mem::size_of::<i32>() as u32,
                    );
                }
            }
        }
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = (window, is_dark, enable_mica);
    }
}

/// Apply native Always-on-Top and Click-Through OS window attributes for floating Subtitle Overlays.
pub fn apply_overlay_window_flags(window: &Window, always_on_top: bool, click_through: bool) {
    #[cfg(target_os = "windows")]
    {
        use raw_window_handle::{HasWindowHandle, RawWindowHandle};
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            GWL_EXSTYLE, GetWindowLongPtrW, HWND_NOTOPMOST, HWND_TOPMOST, SWP_NOACTIVATE,
            SWP_NOMOVE, SWP_NOSIZE, SetWindowLongPtrW, SetWindowPos, WS_EX_LAYERED,
            WS_EX_TRANSPARENT,
        };

        let Ok(handle) = HasWindowHandle::window_handle(window) else {
            return;
        };
        if let RawWindowHandle::Win32(h) = handle.as_raw() {
            let hwnd = h.hwnd.get() as *mut core::ffi::c_void;
            unsafe {
                let z = if always_on_top {
                    HWND_TOPMOST
                } else {
                    HWND_NOTOPMOST
                };
                let _ = SetWindowPos(
                    hwnd,
                    z,
                    0,
                    0,
                    0,
                    0,
                    SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
                );

                let ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
                let new_ex = if click_through {
                    ex | (WS_EX_LAYERED as isize) | (WS_EX_TRANSPARENT as isize)
                } else {
                    ex & !(WS_EX_TRANSPARENT as isize)
                };
                if new_ex != ex {
                    SetWindowLongPtrW(hwnd, GWL_EXSTYLE, new_ex);
                }
            }
        }
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = (window, always_on_top, click_through);
    }
}

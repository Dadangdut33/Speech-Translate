use gpui::{ResizeEdge, Window};

#[cfg(target_os = "windows")]
fn win32_hwnd(window: &Window) -> Option<*mut core::ffi::c_void> {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    let handle = HasWindowHandle::window_handle(window).ok()?;
    if let RawWindowHandle::Win32(h) = handle.as_raw() {
        Some(h.hwnd.get() as *mut core::ffi::c_void)
    } else {
        None
    }
}

/// Apply Windows 11 native Fluent dark titlebar & Mica backdrop when supported.
pub fn apply_fluent_window_backdrop(window: &Window, is_dark: bool, enable_mica: bool) {
    #[cfg(target_os = "windows")]
    {
        use windows_sys::Win32::Graphics::Dwm::DwmSetWindowAttribute;
        let Some(hwnd) = win32_hwnd(window) else {
            return;
        };
        let dark_val: i32 = if is_dark { 1 } else { 0 };
        unsafe {
            let _ = DwmSetWindowAttribute(
                hwnd,
                20,
                &dark_val as *const _ as *const _,
                std::mem::size_of::<i32>() as u32,
            );
            if enable_mica {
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
    #[cfg(not(target_os = "windows"))]
    {
        let _ = (window, is_dark, enable_mica);
    }
}

/// Apply native Always-on-Top and Click-Through OS window attributes for floating Subtitle Overlays.
pub fn apply_overlay_window_flags(window: &Window, always_on_top: bool, click_through: bool) {
    #[cfg(target_os = "windows")]
    {
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            GWL_EXSTYLE, GetWindowLongPtrW, HWND_NOTOPMOST, HWND_TOPMOST, SWP_NOACTIVATE,
            SWP_NOMOVE, SWP_NOSIZE, SetWindowLongPtrW, SetWindowPos, WS_EX_LAYERED,
            WS_EX_TOOLWINDOW, WS_EX_TRANSPARENT,
        };
        let Some(hwnd) = win32_hwnd(window) else {
            return;
        };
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
            let mut new_ex = ex | (WS_EX_TOOLWINDOW as isize);
            if click_through {
                new_ex |= (WS_EX_LAYERED as isize) | (WS_EX_TRANSPARENT as isize);
            } else {
                new_ex &= !(WS_EX_TRANSPARENT as isize);
            }
            if new_ex != ex {
                SetWindowLongPtrW(hwnd, GWL_EXSTYLE, new_ex);
            }
        }
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = (window, always_on_top, click_through);
    }
}

/// Hide a window cleanly into the system tray (no taskbar button).
pub fn hide_window_to_tray(window: &Window) {
    #[cfg(target_os = "windows")]
    {
        use windows_sys::Win32::UI::WindowsAndMessaging::{SW_HIDE, ShowWindow};
        if let Some(hwnd) = win32_hwnd(window) {
            unsafe {
                ShowWindow(hwnd, SW_HIDE);
            }
        }
    }
    #[cfg(not(target_os = "windows"))]
    {
        window.minimize_window();
    }
}

/// Restore and focus a window hidden in the system tray.
pub fn show_window_from_tray(window: &Window) {
    #[cfg(target_os = "windows")]
    {
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            SW_RESTORE, SW_SHOW, SetForegroundWindow, ShowWindow,
        };
        if let Some(hwnd) = win32_hwnd(window) {
            unsafe {
                ShowWindow(hwnd, SW_SHOW);
                ShowWindow(hwnd, SW_RESTORE);
                SetForegroundWindow(hwnd);
            }
        }
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = window;
    }
}

/// Begin an OS-native drag move on a frameless popup window without re-entering GPUI's `App` borrow.
pub fn begin_native_window_drag(window: &Window) {
    #[cfg(target_os = "windows")]
    {
        use windows_sys::Win32::UI::Input::KeyboardAndMouse::ReleaseCapture;
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            HTCAPTION, PostMessageW, WM_NCLBUTTONDOWN,
        };
        if let Some(hwnd) = win32_hwnd(window) {
            unsafe {
                ReleaseCapture();
                PostMessageW(hwnd, WM_NCLBUTTONDOWN, HTCAPTION as usize, 0);
            }
        }
    }
    #[cfg(not(target_os = "windows"))]
    {
        window.start_window_move();
    }
}

/// Begin an OS-native edge/corner resize on a frameless popup window without re-entering GPUI's `App` borrow.
pub fn begin_native_window_resize(window: &Window, edge: ResizeEdge) {
    #[cfg(target_os = "windows")]
    {
        use windows_sys::Win32::UI::Input::KeyboardAndMouse::ReleaseCapture;
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            HTBOTTOM, HTBOTTOMLEFT, HTBOTTOMRIGHT, HTLEFT, HTRIGHT, HTTOP, HTTOPLEFT, HTTOPRIGHT,
            PostMessageW, WM_NCLBUTTONDOWN,
        };
        if let Some(hwnd) = win32_hwnd(window) {
            let ht = match edge {
                ResizeEdge::Top => HTTOP,
                ResizeEdge::Bottom => HTBOTTOM,
                ResizeEdge::Left => HTLEFT,
                ResizeEdge::Right => HTRIGHT,
                ResizeEdge::TopLeft => HTTOPLEFT,
                ResizeEdge::TopRight => HTTOPRIGHT,
                ResizeEdge::BottomLeft => HTBOTTOMLEFT,
                ResizeEdge::BottomRight => HTBOTTOMRIGHT,
            };
            unsafe {
                ReleaseCapture();
                PostMessageW(hwnd, WM_NCLBUTTONDOWN, ht as usize, 0);
            }
        }
    }
    #[cfg(not(target_os = "windows"))]
    {
        window.start_window_resize(edge);
    }
}

/// Reposition an existing OS window in logical GPUI pixels without activating or resizing it.
pub fn set_window_position_logical(window: &Window, x: f32, y: f32) {
    #[cfg(target_os = "windows")]
    {
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            SWP_NOACTIVATE, SWP_NOSIZE, SWP_NOZORDER, SetWindowPos,
        };
        if let Some(hwnd) = win32_hwnd(window) {
            let scale = window.scale_factor();
            let px_x = (x * scale).round() as i32;
            let px_y = (y * scale).round() as i32;
            unsafe {
                SetWindowPos(
                    hwnd,
                    core::ptr::null_mut(),
                    px_x,
                    px_y,
                    0,
                    0,
                    SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
                );
            }
        }
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = (window, x, y);
    }
}

/// Physical screen metrics for the client origin and monitor work area of a GPUI window.
/// Coordinates are in true virtual-desktop physical pixels (supports negative multi-monitor coordinates).
#[derive(Debug, Clone, Copy)]
pub struct MonitorClientMetrics {
    pub client_x_px: i32,
    pub client_y_px: i32,
    pub work_left_px: i32,
    pub work_top_px: i32,
    pub work_right_px: i32,
    pub work_bottom_px: i32,
    pub scale: f32,
}

/// Returns the exact physical screen coordinates of the window's client `(0, 0)` origin
/// plus the work area of the monitor containing that window (works across all monitors & DPIs).
pub fn get_window_client_and_monitor_physical(window: &Window) -> Option<MonitorClientMetrics> {
    #[cfg(target_os = "windows")]
    {
        use windows_sys::Win32::Foundation::POINT;
        use windows_sys::Win32::Graphics::Gdi::{
            ClientToScreen, GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO,
            MonitorFromWindow,
        };
        let hwnd = win32_hwnd(window)?;
        let mut origin = POINT { x: 0, y: 0 };
        let ok = unsafe { ClientToScreen(hwnd, &mut origin) };
        if ok == 0 {
            return None;
        }
        let hmon = unsafe { MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST) };
        let mut info: MONITORINFO = unsafe { std::mem::zeroed() };
        info.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
        let has_mon = !hmon.is_null() && unsafe { GetMonitorInfoW(hmon, &mut info) } != 0;
        let (wl, wt, wr, wb) = if has_mon {
            (
                info.rcWork.left,
                info.rcWork.top,
                info.rcWork.right,
                info.rcWork.bottom,
            )
        } else {
            (origin.x - 1920, origin.y - 1080, origin.x + 3840, origin.y + 2160)
        };
        Some(MonitorClientMetrics {
            client_x_px: origin.x,
            client_y_px: origin.y,
            work_left_px: wl,
            work_top_px: wt,
            work_right_px: wr,
            work_bottom_px: wb,
            scale: window.scale_factor().max(0.5),
        })
    }
    #[cfg(not(target_os = "windows"))]
    {
        let b = window.bounds();
        let scale = window.scale_factor().max(0.5);
        let cx = (f32::from(b.origin.x) * scale).round() as i32;
        let cy = (f32::from(b.origin.y) * scale).round() as i32;
        Some(MonitorClientMetrics {
            client_x_px: cx,
            client_y_px: cy,
            work_left_px: 0,
            work_top_px: 0,
            work_right_px: 3840,
            work_bottom_px: 2160,
            scale,
        })
    }
}

/// Position and size an existing OS window using exact virtual-desktop physical pixels.
/// Works accurately on secondary monitors (including negative X/Y coordinates and mixed DPI).
pub fn set_window_rect_physical(window: &Window, x: i32, y: i32, w: i32, h: i32) {
    #[cfg(target_os = "windows")]
    {
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            HWND_TOPMOST, SWP_NOACTIVATE, SetWindowPos,
        };
        if let Some(hwnd) = win32_hwnd(window) {
            unsafe {
                SetWindowPos(
                    hwnd,
                    HWND_TOPMOST,
                    x,
                    y,
                    w.max(64),
                    h.max(36),
                    SWP_NOACTIVATE,
                );
            }
        }
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = (window, x, y, w, h);
    }
}

/// Returns the true outer OS screen rect `(x, y, w, h)` in logical GPUI pixels.
pub fn get_window_screen_rect_logical(window: &Window) -> Option<(f32, f32, f32, f32)> {
    #[cfg(target_os = "windows")]
    {
        use windows_sys::Win32::Foundation::RECT;
        use windows_sys::Win32::UI::WindowsAndMessaging::GetWindowRect;
        let hwnd = win32_hwnd(window)?;
        let mut rect = RECT {
            left: 0,
            top: 0,
            right: 0,
            bottom: 0,
        };
        let ok = unsafe { GetWindowRect(hwnd, &mut rect) };
        if ok != 0 {
            let scale = window.scale_factor().max(0.5);
            return Some((
                rect.left as f32 / scale,
                rect.top as f32 / scale,
                (rect.right - rect.left) as f32 / scale,
                (rect.bottom - rect.top) as f32 / scale,
            ));
        }
        None
    }
    #[cfg(not(target_os = "windows"))]
    {
        let b = window.bounds();
        Some((
            f32::from(b.origin.x),
            f32::from(b.origin.y),
            f32::from(b.size.width),
            f32::from(b.size.height),
        ))
    }
}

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

const EMBEDDED_APP_ICON_ICO: &[u8] = include_bytes!("../../../assets/icon.ico");

#[cfg(target_os = "windows")]
fn cached_win32_hicon(target_px: i32) -> Option<*mut core::ffi::c_void> {
    use std::sync::OnceLock;
    use windows_sys::Win32::UI::WindowsAndMessaging::{CreateIconFromResourceEx, LR_DEFAULTCOLOR};

    static HICON_SMALL: OnceLock<usize> = OnceLock::new();
    static HICON_BIG: OnceLock<usize> = OnceLock::new();
    let slot = if target_px <= 20 { &HICON_SMALL } else { &HICON_BIG };

    let val = *slot.get_or_init(|| {
        let data = EMBEDDED_APP_ICON_ICO;
        if data.len() < 6 {
            return 0;
        }
        let count = u16::from_le_bytes([data[4], data[5]]) as usize;
        if count == 0 || data.len() < 6 + count * 16 {
            return 0;
        }
        let mut best: Option<(usize, usize, i32)> = None;
        for i in 0..count {
            let off = 6 + i * 16;
            let w_raw = data[off] as i32;
            let w = if w_raw == 0 { 256 } else { w_raw };
            let bytes_in_res = u32::from_le_bytes([
                data[off + 8],
                data[off + 9],
                data[off + 10],
                data[off + 11],
            ]) as usize;
            let image_offset = u32::from_le_bytes([
                data[off + 12],
                data[off + 13],
                data[off + 14],
                data[off + 15],
            ]) as usize;
            if image_offset + bytes_in_res > data.len() {
                continue;
            }
            let diff = (w - target_px).abs();
            if best.map(|(_, _, bd)| diff < bd).unwrap_or(true) {
                best = Some((image_offset, bytes_in_res, diff));
            }
        }
        let Some((img_off, img_len, _)) = best else {
            return 0;
        };
        let slice = &data[img_off..img_off + img_len];
        let hicon = unsafe {
            CreateIconFromResourceEx(
                slice.as_ptr(),
                slice.len() as u32,
                1,
                0x0003_0000,
                target_px,
                target_px,
                LR_DEFAULTCOLOR,
            )
        };
        hicon as usize
    });

    if val != 0 {
        Some(val as *mut core::ffi::c_void)
    } else {
        None
    }
}

/// Apply the embedded Speech Translate application icon to any OS window (titlebar + taskbar).
pub fn apply_window_app_icon(window: &Window) {
    #[cfg(target_os = "windows")]
    {
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            ICON_BIG, ICON_SMALL, SendMessageW, WM_SETICON,
        };
        let Some(hwnd) = win32_hwnd(window) else {
            return;
        };
        if let Some(small) = cached_win32_hicon(16) {
            unsafe {
                SendMessageW(hwnd, WM_SETICON, ICON_SMALL as usize, small as isize);
            }
        }
        if let Some(big) = cached_win32_hicon(48) {
            unsafe {
                SendMessageW(hwnd, WM_SETICON, ICON_BIG as usize, big as isize);
            }
        }
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = window;
    }
}

/// Apply Windows 11 native Fluent dark titlebar, Mica backdrop, and the Speech Translate window icon.
pub fn apply_fluent_window_backdrop(window: &Window, is_dark: bool, enable_mica: bool) {
    apply_window_app_icon(window);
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
/// Dispatches `SetWindowPos` asynchronously (`SWP_ASYNCWINDOWPOS`) so it NEVER re-enters GPUI's `App` borrow.
pub fn apply_overlay_window_flags(window: &Window, always_on_top: bool, click_through: bool) {
    #[cfg(target_os = "windows")]
    {
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            GWL_EXSTYLE, GetWindowLongPtrW, HWND_NOTOPMOST, HWND_TOPMOST, SWP_ASYNCWINDOWPOS,
            SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SetWindowLongPtrW, SetWindowPos, WS_EX_LAYERED,
            WS_EX_TOOLWINDOW, WS_EX_TRANSPARENT,
        };
        let Some(hwnd) = win32_hwnd(window) else {
            return;
        };
        unsafe {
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
        let hwnd_addr = hwnd as usize;
        std::thread::spawn(move || unsafe {
            let z = if always_on_top {
                HWND_TOPMOST
            } else {
                HWND_NOTOPMOST
            };
            let _ = SetWindowPos(
                hwnd_addr as *mut core::ffi::c_void,
                z,
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS,
            );
        });
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = (window, always_on_top, click_through);
    }
}

/// Returns true if the OS window is currently visible (not hidden to tray).
pub fn is_window_visible(window: &Window) -> bool {
    #[cfg(target_os = "windows")]
    {
        use windows_sys::Win32::UI::WindowsAndMessaging::IsWindowVisible;
        if let Some(hwnd) = win32_hwnd(window) {
            return unsafe { IsWindowVisible(hwnd) != 0 };
        }
        true
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = window;
        true
    }
}

/// Hide a window cleanly into the system tray (no taskbar button) without re-entering GPUI's `App` borrow.
pub fn hide_window_to_tray(window: &Window) {
    #[cfg(target_os = "windows")]
    {
        use windows_sys::Win32::UI::WindowsAndMessaging::{SW_HIDE, ShowWindowAsync};
        if let Some(hwnd) = win32_hwnd(window) {
            unsafe {
                ShowWindowAsync(hwnd, SW_HIDE);
            }
        }
    }
    #[cfg(not(target_os = "windows"))]
    {
        window.minimize_window();
    }
}

/// Show a floating overlay/toolbar window WITHOUT stealing keyboard focus or re-entering GPUI's `App` borrow.
pub fn show_window_no_activate(window: &Window) {
    #[cfg(target_os = "windows")]
    {
        use windows_sys::Win32::UI::WindowsAndMessaging::{SW_SHOWNOACTIVATE, ShowWindowAsync};
        if let Some(hwnd) = win32_hwnd(window) {
            unsafe {
                ShowWindowAsync(hwnd, SW_SHOWNOACTIVATE);
            }
        }
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = window;
    }
}

/// Restore and focus a window hidden in the system tray without re-entering GPUI's `App` borrow.
pub fn show_window_from_tray(window: &Window) {
    focus_window_async(window);
}

/// Focus/restore an existing OS window asynchronously so Win32 `WM_ACTIVATE` / `WM_SHOWWINDOW`
/// never re-enters GPUI's active `App` borrow (`RefCell already borrowed`).
pub fn focus_window_async(window: &Window) {
    #[cfg(target_os = "windows")]
    {
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            SW_RESTORE, SW_SHOW, SetForegroundWindow, ShowWindowAsync,
        };
        if let Some(hwnd) = win32_hwnd(window) {
            let hwnd_addr = hwnd as usize;
            std::thread::spawn(move || unsafe {
                let h = hwnd_addr as *mut core::ffi::c_void;
                ShowWindowAsync(h, SW_SHOW);
                ShowWindowAsync(h, SW_RESTORE);
                std::thread::sleep(std::time::Duration::from_millis(20));
                SetForegroundWindow(h);
            });
        }
    }
    #[cfg(not(target_os = "windows"))]
    {
        window.activate_window();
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

/// Reposition an existing OS window in logical GPUI pixels without re-entering GPUI's `App` borrow.
pub fn set_window_position_logical(window: &Window, x: f32, y: f32) {
    #[cfg(target_os = "windows")]
    {
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            SWP_ASYNCWINDOWPOS, SWP_NOACTIVATE, SWP_NOSIZE, SWP_NOZORDER, SetWindowPos,
        };
        if let Some(hwnd) = win32_hwnd(window) {
            let scale = window.scale_factor();
            let px_x = (x * scale).round() as i32;
            let px_y = (y * scale).round() as i32;
            let hwnd_addr = hwnd as usize;
            std::thread::spawn(move || unsafe {
                SetWindowPos(
                    hwnd_addr as *mut core::ffi::c_void,
                    core::ptr::null_mut(),
                    px_x,
                    px_y,
                    0,
                    0,
                    SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS,
                );
            });
        }
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = (window, x, y);
    }
}

/// Returns the current global OS mouse cursor position in physical screen pixels.
pub fn get_cursor_screen_pos_physical() -> Option<(i32, i32)> {
    #[cfg(target_os = "windows")]
    {
        use windows_sys::Win32::Foundation::POINT;
        use windows_sys::Win32::UI::WindowsAndMessaging::GetCursorPos;
        let mut pt = POINT { x: 0, y: 0 };
        if unsafe { GetCursorPos(&mut pt) } != 0 {
            return Some((pt.x, pt.y));
        }
        None
    }
    #[cfg(not(target_os = "windows"))]
    {
        None
    }
}

/// Returns the true outer OS window rect `(left, top, right, bottom)` in physical screen pixels.
pub fn get_window_screen_rect_physical(window: &Window) -> Option<(i32, i32, i32, i32)> {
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
        if unsafe { GetWindowRect(hwnd, &mut rect) } != 0 {
            return Some((rect.left, rect.top, rect.right, rect.bottom));
        }
        None
    }
    #[cfg(not(target_os = "windows"))]
    {
        let b = window.bounds();
        let s = window.scale_factor().max(0.5);
        let l = (f32::from(b.origin.x) * s).round() as i32;
        let t = (f32::from(b.origin.y) * s).round() as i32;
        let w = (f32::from(b.size.width) * s).round() as i32;
        let h = (f32::from(b.size.height) * s).round() as i32;
        Some((l, t, l + w, t + h))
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
/// Uses `SWP_ASYNCWINDOWPOS` from a lightweight helper thread so Win32 posts the move/resize
/// to the UI message loop cleanly without re-entering GPUI's `App` borrow (`RefCell already borrowed`).
pub fn set_window_rect_physical(window: &Window, x: i32, y: i32, w: i32, h: i32) {
    #[cfg(target_os = "windows")]
    {
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            HWND_TOPMOST, SWP_ASYNCWINDOWPOS, SWP_NOACTIVATE, SetWindowPos,
        };
        if let Some(hwnd) = win32_hwnd(window) {
            let hwnd_addr = hwnd as usize;
            let w_clamped = w.max(64);
            let h_clamped = h.max(36);
            std::thread::spawn(move || unsafe {
                SetWindowPos(
                    hwnd_addr as *mut core::ffi::c_void,
                    HWND_TOPMOST,
                    x,
                    y,
                    w_clamped,
                    h_clamped,
                    SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS,
                );
            });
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

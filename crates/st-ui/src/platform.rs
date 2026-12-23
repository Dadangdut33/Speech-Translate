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

/// Bind this to the window's root view. Hiding to tray keeps the view and its input alive.
pub fn guard_window_input<V: 'static>(window: &Window, cx: &mut gpui::Context<V>) {
    #[cfg(target_os = "windows")]
    if let Some(hwnd) = win32_hwnd(window) {
        closing_input::watch(hwnd, window.window_handle().window_id(), cx);
    }
    #[cfg(not(target_os = "windows"))]
    let _ = (window, cx);
}

// GPUI 0.3 removes the WindowId before WindowsWindow::drop asynchronously hides
// and destroys its HWND. Windows can deliver queued input in between. Stop it
// at the native boundary without filtering GPUI errors for live windows.
#[cfg(target_os = "windows")]
mod closing_input;

const EMBEDDED_APP_ICON_ICO: &[u8] = include_bytes!("../../../assets/icon.ico");

#[cfg(target_os = "windows")]
fn cached_win32_hicon(target_px: i32) -> Option<*mut core::ffi::c_void> {
    use std::sync::OnceLock;
    use windows_sys::Win32::UI::WindowsAndMessaging::{CreateIconFromResourceEx, LR_DEFAULTCOLOR};

    static HICON_SMALL: OnceLock<usize> = OnceLock::new();
    static HICON_BIG: OnceLock<usize> = OnceLock::new();
    let slot = if target_px <= 20 {
        &HICON_SMALL
    } else {
        &HICON_BIG
    };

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
            let bytes_in_res =
                u32::from_le_bytes([data[off + 8], data[off + 9], data[off + 10], data[off + 11]])
                    as usize;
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
/// Cached per `(WindowId, is_dark, enable_mica)` so `SendMessageW(WM_SETICON)` and DWM calls NEVER fire on every render frame.
pub fn apply_fluent_window_backdrop(window: &Window, is_dark: bool, enable_mica: bool) {
    use std::cell::RefCell;
    use std::collections::HashMap;
    thread_local! {
        static APPLIED_BACKDROP: RefCell<HashMap<gpui::WindowId, (bool, bool)>> =
            RefCell::new(HashMap::new());
    }
    let wid = window.window_handle().window_id();
    let changed = APPLIED_BACKDROP.with(|c| {
        let mut map = c.borrow_mut();
        if map.get(&wid) == Some(&(is_dark, enable_mica)) {
            false
        } else {
            map.insert(wid, (is_dark, enable_mica));
            true
        }
    });
    if !changed {
        return;
    }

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

/// Disables or restores Windows DWM drop shadow, rounded frame, and outer border color for frameless
/// floating caption overlays (used by YouTube Subtitle Style so text pills float cleanly with zero box/shadow).
pub fn set_overlay_frameless_shadow(window: &Window, disable_shadow_and_border: bool) {
    #[cfg(target_os = "windows")]
    {
        use windows_sys::Win32::Graphics::Dwm::DwmSetWindowAttribute;
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            GCL_STYLE, GetClassLongPtrW, SetClassLongPtrW,
        };
        let Some(hwnd) = win32_hwnd(window) else {
            return;
        };
        // DWMWA_NCRENDERING_POLICY = 2 (DWMNCRP_DISABLED = 1, DWMNCRP_ENABLED = 2)
        let nc_policy: i32 = if disable_shadow_and_border { 1 } else { 2 };
        // DWMWA_WINDOW_CORNER_PREFERENCE = 33 (DWMWCP_DONOTROUND = 1, DWMWCP_ROUND = 2)
        let corner_pref: i32 = if disable_shadow_and_border { 1 } else { 2 };
        // DWMWA_BORDER_COLOR = 34 (DWMWA_COLOR_NONE = 0xFFFFFFFE, DWMWA_COLOR_DEFAULT = 0xFFFFFFFF)
        let border_col: u32 = if disable_shadow_and_border {
            0xFFFF_FFFE
        } else {
            0xFFFF_FFFF
        };
        unsafe {
            let _ = DwmSetWindowAttribute(
                hwnd,
                2,
                &nc_policy as *const _ as *const _,
                std::mem::size_of::<i32>() as u32,
            );
            let _ = DwmSetWindowAttribute(
                hwnd,
                33,
                &corner_pref as *const _ as *const _,
                std::mem::size_of::<i32>() as u32,
            );
            let _ = DwmSetWindowAttribute(
                hwnd,
                34,
                &border_col as *const _ as *const _,
                std::mem::size_of::<u32>() as u32,
            );
            const CS_DROPSHADOW: usize = 0x0002_0000;
            let cls_style = GetClassLongPtrW(hwnd, GCL_STYLE);
            let next_style = if disable_shadow_and_border {
                cls_style & !CS_DROPSHADOW
            } else {
                cls_style
            };
            if next_style != cls_style {
                SetClassLongPtrW(hwnd, GCL_STYLE, next_style as isize);
            }
        }
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = (window, disable_shadow_and_border);
    }
}

/// Windows UAC elevation applies to the process token, irrespective of group membership.
pub fn windows_elevation() -> Option<bool> {
    #[cfg(not(windows))]
    {
        None
    }
    #[cfg(windows)]
    {
        static ELEVATED: std::sync::OnceLock<Option<bool>> = std::sync::OnceLock::new();
        *ELEVATED.get_or_init(|| unsafe {
            use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};
            use windows_sys::Win32::Security::{
                GetTokenInformation, TOKEN_ELEVATION, TOKEN_QUERY, TokenElevation,
            };
            use windows_sys::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};
            let mut token: HANDLE = std::ptr::null_mut();
            if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) == 0 {
                return None;
            }
            let mut elevation = TOKEN_ELEVATION { TokenIsElevated: 0 };
            let mut ret_len = 0u32;
            let ok = GetTokenInformation(
                token,
                TokenElevation,
                &mut elevation as *mut _ as *mut _,
                std::mem::size_of::<TOKEN_ELEVATION>() as u32,
                &mut ret_len,
            );
            let _ = CloseHandle(token);
            (ok != 0 && ret_len as usize == std::mem::size_of::<TOKEN_ELEVATION>())
                .then_some(elevation.TokenIsElevated != 0)
        })
    }
}

/// Relaunches the current executable requesting Administrator elevation (Windows UAC `runas`).
pub fn restart_as_admin() -> Result<(), String> {
    #[cfg(target_os = "windows")]
    {
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        let exe_escaped = exe.display().to_string().replace('\'', "''");
        let ps = format!("Start-Process -FilePath '{exe_escaped}' -Verb RunAs");
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let status = std::process::Command::new("powershell")
            .args(["-NoProfile", "-WindowStyle", "Hidden", "-Command", &ps])
            .creation_flags(CREATE_NO_WINDOW)
            .status()
            .map_err(|e| format!("Failed to trigger elevation: {e}"))?;
        if status.success() {
            Ok(())
        } else {
            Err("Elevation prompt was cancelled or failed.".into())
        }
    }
    #[cfg(not(target_os = "windows"))]
    {
        Err("Administrator relaunch is only applicable on Windows.".into())
    }
}

/// Registers or removes Speech Translate from OS login autostart.
pub fn apply_system_startup(enabled: bool, start_in_background: bool) -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let key = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run";
        if enabled {
            let val = if start_in_background {
                format!("\"{}\" --minimized", exe.display())
            } else {
                format!("\"{}\"", exe.display())
            };
            let out = std::process::Command::new("reg")
                .args([
                    "add",
                    key,
                    "/v",
                    "SpeechTranslate",
                    "/t",
                    "REG_SZ",
                    "/d",
                    &val,
                    "/f",
                ])
                .creation_flags(CREATE_NO_WINDOW)
                .output()
                .map_err(|e| e.to_string())?;
            if out.status.success() {
                Ok(())
            } else {
                Err(String::from_utf8_lossy(&out.stderr).trim().to_string())
            }
        } else {
            let _ = std::process::Command::new("reg")
                .args(["delete", key, "/v", "SpeechTranslate", "/f"])
                .creation_flags(CREATE_NO_WINDOW)
                .output();
            Ok(())
        }
    }
    #[cfg(target_os = "linux")]
    {
        let home = std::env::var("HOME").map_err(|e| e.to_string())?;
        let dir = std::path::PathBuf::from(home).join(".config/autostart");
        let desktop = dir.join("speech-translate.desktop");
        if enabled {
            std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
            let exec_line = if start_in_background {
                format!("{} --minimized", exe.display())
            } else {
                exe.display().to_string()
            };
            let content = format!(
                "[Desktop Entry]\nType=Application\nName=Speech Translate\nExec={exec_line}\nX-GNOME-Autostart-enabled=true\n"
            );
            std::fs::write(&desktop, content).map_err(|e| e.to_string())?;
        } else if desktop.exists() {
            let _ = std::fs::remove_file(&desktop);
        }
        Ok(())
    }
    #[cfg(not(any(target_os = "windows", target_os = "linux")))]
    {
        let _ = (exe, enabled, start_in_background);
        Err("Configure login items in System Settings on macOS.".into())
    }
}

/// Dispatches `SetWindowPos` asynchronously (`SWP_ASYNCWINDOWPOS`) so it NEVER re-enters GPUI's `App` borrow.
/// Change z-order without turning the main window into a floating tool window.
pub fn set_window_topmost(window: &Window, always_on_top: bool) {
    #[cfg(target_os = "windows")]
    {
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            HWND_NOTOPMOST, HWND_TOPMOST, SWP_ASYNCWINDOWPOS, SWP_NOACTIVATE, SWP_NOMOVE,
            SWP_NOSIZE, SetWindowPos,
        };
        let Some(hwnd) = win32_hwnd(window) else {
            return;
        };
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
    let _ = (window, always_on_top);
}

/// Apply pin and click-through flags only to floating windows.
pub fn apply_overlay_window_flags(window: &Window, always_on_top: bool, click_through: bool) {
    #[cfg(target_os = "windows")]
    {
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            GWL_EXSTYLE, GetWindowLongPtrW, SetWindowLongPtrW, WS_EX_LAYERED, WS_EX_TOOLWINDOW,
            WS_EX_TRANSPARENT,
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
        set_window_topmost(window, always_on_top);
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

/// Returns true if the OS window is currently minimized to the taskbar/dock.
pub fn is_window_minimized(window: &Window) -> bool {
    #[cfg(target_os = "windows")]
    {
        use windows_sys::Win32::UI::WindowsAndMessaging::IsIconic;
        win32_hwnd(window)
            .map(|h| unsafe { IsIconic(h) != 0 })
            .unwrap_or(false)
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = window;
        false
    }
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
            (
                origin.x - 1920,
                origin.y - 1080,
                origin.x + 3840,
                origin.y + 2160,
            )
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

pub(crate) mod dictation;

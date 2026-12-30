use windows_sys::Win32::{
    Foundation::{HWND, LPARAM, LRESULT, WPARAM},
    UI::{
        Controls::WM_MOUSELEAVE,
        Shell::{DefSubclassProc, GetWindowSubclass, RemoveWindowSubclass, SetWindowSubclass},
        WindowsAndMessaging::*,
    },
};

pub(super) fn watch<V: 'static>(hwnd: HWND, id: gpui::WindowId, cx: &mut gpui::Context<V>) {
    let token = id.as_u64() as usize;
    if !install(hwnd, token) {
        tracing::warn!(?id, "Could not install the window close guard");
        return;
    }
    let observer = cx.on_window_closed(move |_, closed| {
        if closed == id {
            retire(hwnd, token);
        }
    });
    cx.on_release(move |_, _| drop(observer)).detach();
}

fn install(hwnd: HWND, token: usize) -> bool {
    // The GPUI window and its native message loop live on the same thread.
    // The subclass owns no memory. Its data is a single closing flag.
    unsafe { SetWindowSubclass(hwnd, Some(input_guard), token, 0) != 0 }
}

fn retire(hwnd: HWND, token: usize) {
    // Windows can destroy an owned HWND first. Only update our original
    // subclass, never attach to a new window that reused its handle.
    let mut data = 0;
    unsafe {
        if GetWindowSubclass(hwnd, Some(input_guard), token, &mut data) != 0
            && SetWindowSubclass(hwnd, Some(input_guard), token, 1) == 0
        {
            tracing::warn!("Could not retire input for a closed window");
        }
    }
}

unsafe extern "system" fn input_guard(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    token: usize,
    closing: usize,
) -> LRESULT {
    if msg == WM_NCDESTROY {
        unsafe { RemoveWindowSubclass(hwnd, Some(input_guard), token) };
    } else if closing != 0 {
        match msg {
            // GPUI also dispatches ModifiersChanged on activation.
            WM_ACTIVATE
            | WM_MOUSEFIRST..=WM_MOUSELAST
            | WM_NCMOUSEMOVE..=WM_NCXBUTTONDBLCLK
            | WM_MOUSELEAVE
            | WM_NCMOUSELEAVE
            | WM_KEYFIRST..=WM_KEYLAST
            | WM_IME_STARTCOMPOSITION
            | WM_IME_COMPOSITION => return 0,
            WM_NCHITTEST => return HTTRANSPARENT as LRESULT,
            _ => {}
        }
    }
    // Preserve the native destruction path and all other subclass callbacks.
    unsafe { DefSubclassProc(hwnd, msg, wparam, lparam) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ptr::null_mut;

    // A message-only window lets us hold the native handle open after GPUI
    // drops its window, with no desktop, audio devices or user settings.
    struct MessageWindow(HWND);

    impl MessageWindow {
        fn new() -> Self {
            let hwnd = unsafe {
                CreateWindowExW(
                    0,
                    windows_sys::w!("STATIC"),
                    std::ptr::null(),
                    0,
                    0,
                    0,
                    0,
                    0,
                    HWND_MESSAGE,
                    null_mut(),
                    null_mut(),
                    std::ptr::null(),
                )
            };
            assert!(!hwnd.is_null());
            let window = Self(hwnd);
            assert_ne!(unsafe { SetWindowSubclass(hwnd, Some(probe), 1, 0) }, 0);
            window
        }

        fn send(&self, msg: u32) -> LRESULT {
            unsafe { SendMessageW(self.0, msg, 0, 0) }
        }
    }

    impl Drop for MessageWindow {
        fn drop(&mut self) {
            unsafe { DestroyWindow(self.0) };
        }
    }

    unsafe extern "system" fn probe(
        hwnd: HWND,
        msg: u32,
        w: WPARAM,
        l: LPARAM,
        _: usize,
        _: usize,
    ) -> LRESULT {
        match msg {
            WM_MOUSEMOVE | WM_MOUSELEAVE | WM_LBUTTONUP | WM_KEYUP | WM_ACTIVATE | WM_APP => 42,
            _ => unsafe { DefSubclassProc(hwnd, msg, w, l) },
        }
    }

    #[gpui::test]
    fn late_input_stops_at_window_close(cx: &mut gpui::TestAppContext) {
        let native = MessageWindow::new();
        let handle = cx.add_window(|win, cx| {
            watch(native.0, win.window_handle().window_id(), cx);
            gpui::Empty
        });
        let other = cx.add_window(|_, _| gpui::Empty);
        other.update(cx, |_, win, _| win.remove_window()).unwrap();
        assert_eq!(native.send(WM_MOUSEMOVE), 42);
        assert_eq!(native.send(WM_KEYUP), 42);

        // Enqueue before removal and dispatch during the asynchronous HWND teardown.
        assert_ne!(unsafe { PostMessageW(native.0, WM_LBUTTONUP, 0, 0) }, 0);
        handle.update(cx, |_, win, _| win.remove_window()).unwrap();
        cx.run_until_parked();
        let mut msg: MSG = unsafe { std::mem::zeroed() };
        assert_ne!(
            unsafe { PeekMessageW(&mut msg, native.0, WM_LBUTTONUP, WM_LBUTTONUP, PM_REMOVE) },
            0
        );
        assert_eq!(unsafe { DispatchMessageW(&msg) }, 0);
        for input in [WM_MOUSEMOVE, WM_MOUSELEAVE, WM_KEYUP, WM_ACTIVATE] {
            assert_eq!(native.send(input), 0);
        }
        assert_eq!(native.send(WM_APP), 42);
    }
}

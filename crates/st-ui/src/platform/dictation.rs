//! Text delivery is invoked only by an explicitly armed, foreground dictation session.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Target {
    process: u32,
    window: usize,
    field: usize,
}

pub(crate) fn supports_typing() -> bool {
    if cfg!(target_os = "linux") {
        std::env::var_os("WAYLAND_DISPLAY").is_none() && std::env::var_os("DISPLAY").is_some()
    } else {
        cfg!(any(windows, target_os = "macos"))
    }
}

const SWITCH: &str =
    "Focus changed. The last result was skipped. Arm Dictate again to change destinations.";
const FOCUS: &str = "Place the cursor in another app before speaking.";

#[cfg(windows)]
pub(crate) fn foreground() -> Result<Target, &'static str> {
    use windows_sys::Win32::UI::WindowsAndMessaging::*;
    // These handles are only compared. No text, window titles or key state is recorded.
    unsafe {
        let window = GetForegroundWindow();
        let mut process = 0;
        let thread = GetWindowThreadProcessId(window, &mut process);
        if window.is_null() || thread == 0 || process == std::process::id() {
            return Err(FOCUS);
        }
        let mut info: GUITHREADINFO = std::mem::zeroed();
        info.cbSize = std::mem::size_of::<GUITHREADINFO>() as u32;
        if GetGUIThreadInfo(thread, &mut info) == 0
            || info.hwndFocus.is_null()
            || info.hwndActive != window
        {
            return Err(FOCUS);
        }
        Ok(Target {
            process,
            window: window as usize,
            field: info.hwndFocus as usize,
        })
    }
}

#[cfg(windows)]
pub(crate) fn write(target: Target, text: &str) -> Result<(), &'static str> {
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
    let mut events = Vec::with_capacity(text.len() * 2);
    for unit in text.encode_utf16() {
        for flags in [KEYEVENTF_UNICODE, KEYEVENTF_UNICODE | KEYEVENTF_KEYUP] {
            events.push(INPUT {
                r#type: INPUT_KEYBOARD,
                Anonymous: INPUT_0 {
                    ki: KEYBDINPUT {
                        wVk: 0,
                        wScan: unit,
                        dwFlags: flags,
                        time: 0,
                        dwExtraInfo: 0,
                    },
                },
            });
        }
    }
    // Send the entire UTF-16 sequence as one batch. Never synthesize shortcuts or Enter.
    if foreground()? != target {
        return Err(SWITCH);
    }
    unsafe {
        if [VK_CONTROL, VK_MENU, VK_SHIFT, VK_LWIN, VK_RWIN]
            .iter()
            .any(|key| GetAsyncKeyState(i32::from(*key)) < 0)
        {
            return Err("Release modifier keys and try again. Text is still in the transcript.");
        }
        if SendInput(
            events.len() as u32,
            events.as_ptr(),
            std::mem::size_of::<INPUT>() as i32,
        ) != events.len() as u32
        {
            return Err("Windows blocked typing. Try a regular text field or use Copy mode.");
        }
    }
    Ok(())
}

#[cfg(target_os = "linux")]
fn xdo(args: &[&str]) -> Result<usize, &'static str> {
    let result = std::process::Command::new("xdotool")
        .args(args)
        .output()
        .map_err(|_| "Install xdotool for X11 typing or choose Copy.")?;
    if !result.status.success() {
        return Err(FOCUS);
    }
    String::from_utf8_lossy(&result.stdout)
        .trim()
        .parse()
        .map_err(|_| FOCUS)
}

#[cfg(target_os = "linux")]
pub(crate) fn foreground() -> Result<Target, &'static str> {
    if !supports_typing() {
        return Err("Use Copy on Wayland.");
    }
    let window = xdo(&["getwindowfocus"])?;
    let process = xdo(&["getwindowpid", &window.to_string()])? as u32;
    if process == 0 || process == std::process::id() {
        return Err(FOCUS);
    }
    Ok(Target {
        process,
        window,
        field: window,
    })
}

#[cfg(target_os = "linux")]
pub(crate) fn write(target: Target, text: &str) -> Result<(), &'static str> {
    use std::{
        io::Write,
        process::{Command, Stdio},
    };
    const ERROR: &str = "X11 typing failed. Check xdotool or switch to Copy.";
    if foreground()? != target {
        return Err(SWITCH);
    }
    let mut child = Command::new("xdotool")
        .args([
            "type",
            "--window",
            &target.window.to_string(),
            "--delay",
            "1",
            "--file",
            "-",
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|_| ERROR)?;
    let sent = child
        .stdin
        .take()
        .is_some_and(|mut pipe| pipe.write_all(text.as_bytes()).is_ok());
    if child.wait().is_ok_and(|s| s.success()) && sent {
        Ok(())
    } else {
        Err(ERROR)
    }
}

#[cfg(target_os = "macos")]
pub(crate) fn foreground() -> Result<Target, &'static str> {
    let out=std::process::Command::new("/usr/bin/osascript")
        .args(["-e","tell application \"System Events\" to get unix id of first application process whose frontmost is true"])
        .output().map_err(|_|FOCUS)?;
    let process = String::from_utf8_lossy(&out.stdout)
        .trim()
        .parse::<u32>()
        .map_err(|_| "Allow System Events access for Dictate, or choose Copy.")?;
    if process == std::process::id() || process == 0 {
        return Err(FOCUS);
    }
    Ok(Target {
        process,
        window: 0,
        field: 0,
    })
}

#[cfg(target_os = "macos")]
pub(crate) fn write(target: Target, text: &str) -> Result<(), &'static str> {
    use std::ffi::c_void;
    #[link(name = "ApplicationServices", kind = "framework")]
    unsafe extern "C" {
        fn AXIsProcessTrusted() -> bool;
        fn CGEventCreateKeyboardEvent(src: *const c_void, key: u16, down: bool) -> *mut c_void;
        fn CGEventKeyboardSetUnicodeString(event: *mut c_void, len: usize, chars: *const u16);
        fn CGEventPostToPid(pid: i32, event: *mut c_void);
        fn CFRelease(object: *mut c_void);
    }
    if foreground()? != target {
        return Err(SWITCH);
    }
    if !unsafe { AXIsProcessTrusted() } {
        return Err("Allow Accessibility access or choose Copy.");
    }
    for c in text.chars() {
        let mut buf = [0; 2];
        let chars = c.encode_utf16(&mut buf);
        for down in [true, false] {
            unsafe {
                let event = CGEventCreateKeyboardEvent(std::ptr::null(), 0, down);
                if event.is_null() {
                    return Err("Could not create a typing event.");
                }
                CGEventKeyboardSetUnicodeString(event, chars.len(), chars.as_ptr());
                CGEventPostToPid(target.process as i32, event);
                CFRelease(event);
            }
        }
    }
    Ok(())
}

#[cfg(not(any(windows, target_os = "macos", target_os = "linux")))]
pub(crate) fn foreground() -> Result<Target, &'static str> {
    Err(FOCUS)
}
#[cfg(not(any(windows, target_os = "macos", target_os = "linux")))]
pub(crate) fn write(_: Target, _: &str) -> Result<(), &'static str> {
    Err(SWITCH)
}

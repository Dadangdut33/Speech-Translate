//! Windows-only UAC handoff. The replacement waits for the old IPC listener to
//! exit before loading settings or checking for another running instance.
use std::os::windows::{
    ffi::OsStrExt,
    io::{AsRawHandle, FromRawHandle, OwnedHandle},
};
use windows_sys::Win32::{
    Foundation::{ERROR_CANCELLED, HANDLE, WAIT_OBJECT_0},
    Security::{GetTokenInformation, TOKEN_ELEVATION, TOKEN_QUERY, TokenElevation},
    System::{
        Com::{COINIT_APARTMENTTHREADED, CoInitializeEx, CoUninitialize},
        Threading::*,
    },
    UI::{
        Shell::{SEE_MASK_NOASYNC, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW, ShellExecuteExW},
        WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId, SW_SHOWNORMAL},
    },
};

fn wide(value: impl AsRef<std::ffi::OsStr>) -> Vec<u16> {
    value.as_ref().encode_wide().chain(Some(0)).collect()
}

// SAFETY: caller supplies a new, owned Win32 handle or NULL on failure.
unsafe fn owned(raw: HANDLE) -> std::io::Result<OwnedHandle> {
    if raw.is_null() {
        Err(std::io::Error::last_os_error())
    } else {
        Ok(unsafe { OwnedHandle::from_raw_handle(raw) })
    }
}

fn token_elevation(process: HANDLE) -> Option<bool> {
    // SAFETY: process is valid for this call, token and output buffers are local.
    unsafe {
        let mut token = std::ptr::null_mut();
        if OpenProcessToken(process, TOKEN_QUERY, &mut token) == 0 {
            return None;
        }
        let token = owned(token).ok()?;
        let mut result = TOKEN_ELEVATION { TokenIsElevated: 0 };
        let mut len = 0;
        let size = size_of::<TOKEN_ELEVATION>() as u32;
        let ok = GetTokenInformation(
            token.as_raw_handle(),
            TokenElevation,
            &mut result as *mut _ as _,
            size,
            &mut len,
        );
        (ok != 0 && len == size).then_some(result.TokenIsElevated != 0)
    }
}

pub fn windows_elevation() -> Option<bool> {
    static ELEVATED: std::sync::OnceLock<Option<bool>> = std::sync::OnceLock::new();
    *ELEVATED.get_or_init(|| token_elevation(unsafe { GetCurrentProcess() }))
}

pub(crate) fn elevated_foreground() -> bool {
    // SAFETY: only read the foreground process's elevation bit. No titles or input.
    unsafe {
        let mut pid = 0;
        GetWindowThreadProcessId(GetForegroundWindow(), &mut pid);
        if pid == 0 || pid == std::process::id() {
            return false;
        }
        owned(OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid))
            .is_ok_and(|p| token_elevation(p.as_raw_handle()) == Some(true))
    }
}

fn ready_event(pid: u32) -> Vec<u16> {
    wide(format!(r"Local\SpeechTranslate.ElevationReady.{pid}"))
}

/// Called before the secondary-instance probe and before loading the old config.
pub fn accept_elevation() -> std::io::Result<()> {
    let Some(pid) = std::env::args_os().find_map(|arg| {
        arg.to_str()?
            .strip_prefix("--elevation-parent=")?
            .parse::<u32>()
            .ok()
    }) else {
        return Ok(());
    };
    if windows_elevation() != Some(true) {
        return Err(std::io::Error::other("Windows did not grant elevation."));
    }
    let parent = unsafe { owned(OpenProcess(PROCESS_SYNCHRONIZE, 0, pid))? };
    signal_and_wait(pid, parent)
}

fn signal_and_wait(pid: u32, parent: OwnedHandle) -> std::io::Result<()> {
    // SAFETY: both handles are owned until the wait completes.
    unsafe {
        let event = owned(OpenEventW(EVENT_MODIFY_STATE, 0, ready_event(pid).as_ptr()))?;
        if SetEvent(event.as_raw_handle()) == 0 {
            return Err(std::io::Error::last_os_error());
        }
        if WaitForSingleObject(parent.as_raw_handle(), 30_000) != WAIT_OBJECT_0 {
            return Err(std::io::Error::other("The previous instance did not exit."));
        }
    }
    Ok(())
}

pub fn restart_as_admin(minimized: bool) -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let pid = std::process::id();
    let params = format!(
        "--elevation-parent={pid}{}",
        if minimized { " --minimized" } else { "" }
    );
    let exe = wide(exe);
    let params = wide(params);
    let verb = wide("runas");
    // SAFETY: the strings live through ShellExecuteExW. The parent keeps running
    // unless the new, elevated process explicitly acknowledges the handoff.
    unsafe {
        let event = owned(CreateEventW(
            std::ptr::null(),
            1,
            0,
            ready_event(pid).as_ptr(),
        ))
        .map_err(|e| format!("Could not prepare restart: {e}"))?;
        let mut info = SHELLEXECUTEINFOW {
            cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
            fMask: SEE_MASK_NOASYNC | SEE_MASK_NOCLOSEPROCESS,
            lpFile: exe.as_ptr(),
            lpVerb: verb.as_ptr(),
            lpParameters: params.as_ptr(),
            nShow: SW_SHOWNORMAL,
            ..std::mem::zeroed()
        };
        let com = CoInitializeEx(std::ptr::null(), COINIT_APARTMENTTHREADED as u32);
        let launched = ShellExecuteExW(&mut info);
        let error = std::io::Error::last_os_error();
        if com >= 0 {
            CoUninitialize();
        }
        if launched == 0 {
            return Err(if error.raw_os_error() == Some(ERROR_CANCELLED as i32) {
                "Administrator request cancelled. Continuing as a standard user.".into()
            } else {
                format!("Could not launch as administrator: {error}")
            });
        }
        let child = owned(info.hProcess).map_err(|_| "Windows did not return a process handle.")?;
        let handles = [event.as_raw_handle(), child.as_raw_handle()];
        if WaitForMultipleObjects(2, handles.as_ptr(), 0, 15_000) != WAIT_OBJECT_0 {
            return Err(
                "The administrator instance did not start. The current window will stay open."
                    .into(),
            );
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn replacement_waits_for_previous_instance_before_probing_ipc() {
        let id = std::process::id();
        // Simulate the process handle with a second waitable event. No UAC or app launch.
        unsafe {
            let ready = owned(CreateEventW(
                std::ptr::null(),
                1,
                0,
                ready_event(id).as_ptr(),
            ))
            .unwrap();
            let exit = owned(CreateEventW(std::ptr::null(), 1, 0, std::ptr::null())).unwrap();
            let parent = exit.try_clone().unwrap();
            let child = std::thread::spawn(move || signal_and_wait(id, parent));
            assert_eq!(
                WaitForSingleObject(ready.as_raw_handle(), 5000),
                WAIT_OBJECT_0
            );
            assert!(!child.is_finished());
            assert_ne!(SetEvent(exit.as_raw_handle()), 0);
            child.join().unwrap().unwrap();
        }
    }
}

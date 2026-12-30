//! Per-user sign-in registration. Never modify the system from the GPUI thread.
use st_core::SystemIntegrationConfig as Preferences;

#[derive(Clone, Copy, Debug)]
pub(crate) enum Change {
    Enabled,
    Background,
    #[cfg(windows)]
    Elevated,
}

impl Change {
    pub fn next(self, current: &Preferences, elevated: bool) -> Result<Preferences, &'static str> {
        let mut next = current.clone();
        match self {
            Self::Enabled => {
                next.run_at_startup = !next.run_at_startup;
                next.run_admin_at_startup = false;
            }
            Self::Background => next.start_in_background = !next.start_in_background,
            #[cfg(windows)]
            Self::Elevated => {
                next.run_admin_at_startup = !next.run_admin_at_startup;
                next.run_at_startup = true;
            }
        }
        if cfg!(windows) && !elevated && (current.run_admin_at_startup || next.run_admin_at_startup)
        {
            return Err("Restart as administrator to change elevated startup.");
        }
        Ok(next)
    }
}

pub(crate) fn apply(previous: &Preferences, next: &Preferences) -> Result<(), String> {
    if !previous.run_at_startup && !next.run_at_startup && !previous.run_admin_at_startup {
        return Ok(());
    }
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    #[cfg(windows)]
    {
        let admin = next.run_admin_at_startup || previous.run_admin_at_startup;
        if admin && super::windows_elevation() != Some(true) {
            return Err("Restart as administrator to update the Windows sign-in task.".into());
        }
        let mode = if !next.run_at_startup {
            "off"
        } else if next.run_admin_at_startup {
            "highest"
        } else {
            "normal"
        };
        windows_login(mode, &exe, next.start_in_background, admin).map(|_| ())
    }
    #[cfg(target_os = "linux")]
    {
        let home = std::env::var_os("HOME").ok_or("HOME unavailable")?;
        let dir = std::path::PathBuf::from(home).join(".config/autostart");
        let desktop = dir.join("speech-translate.desktop");
        if next.run_at_startup {
            std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
            let flag = if next.start_in_background {
                " --minimized"
            } else {
                ""
            };
            let path = exe
                .to_string_lossy()
                .replace('%', "%%")
                .replace('"', "\\\"");
            let content = format!(
                "[Desktop Entry]\nType=Application\nName=Speech Translate\nExec=\"{path}\"{flag}\nX-GNOME-Autostart-enabled=true\n"
            );
            std::fs::write(&desktop, content).map_err(|e| e.to_string())?;
        } else if let Err(e) = std::fs::remove_file(&desktop)
            && e.kind() != std::io::ErrorKind::NotFound
        {
            return Err(e.to_string());
        }
        Ok(())
    }
}

#[cfg(windows)]
fn windows_login(
    mode: &str,
    path: &std::path::Path,
    background: bool,
    manage_task: bool,
) -> Result<String, String> {
    use std::os::windows::process::CommandExt;
    let root = std::env::var_os("SystemRoot").ok_or("Windows system directory unavailable")?;
    let powershell =
        std::path::PathBuf::from(root).join(r"System32\WindowsPowerShell\v1.0\powershell.exe");
    let output = std::process::Command::new(powershell)
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-Command",
            include_str!("login.ps1"),
        ])
        .env("ST_LOGIN_MODE", mode)
        .env("ST_LOGIN_EXE", path)
        .env("ST_LOGIN_BACKGROUND", if background { "1" } else { "0" })
        .env("ST_LOGIN_TASK", if manage_task { "1" } else { "0" })
        .creation_flags(0x0800_0000)
        .output()
        .map_err(|e| format!("Could not update Windows startup: {e}"))?;
    if !output.status.success() {
        let detail = String::from_utf8_lossy(&output.stderr);
        return Err(format!(
            "Windows startup failed: {}",
            detail
                .lines()
                .next()
                .unwrap_or("Task Scheduler unavailable")
        ));
    }
    Ok(String::from_utf8_lossy(&output.stdout).trim().to_owned())
}

/// Earlier builds saved a preference without actually registering the task.
#[cfg(windows)]
pub(crate) fn check_existing_task() -> Result<bool, String> {
    windows_login("inspect", std::path::Path::new(""), false, false)
        .map(|answer| answer == "registered")
}

#[cfg(windows)]
pub(crate) fn start_checks(
    state: &std::sync::Arc<parking_lot::Mutex<crate::AppState>>,
    rt: &tokio::runtime::Handle,
) {
    use crate::state::InfoSeverity;
    let elevated = super::windows_elevation();
    if elevated == Some(true) && state.lock().config.system_integration.run_admin_at_startup {
        state.lock().startup_pending = true;
        let state = state.clone();
        rt.spawn(async move {
            let result = tokio::task::spawn_blocking(check_existing_task).await;
            let mut s = state.lock();
            s.startup_pending = false;
            match result {
                Ok(Ok(false)) => {
                    s.config.system_integration.run_admin_at_startup = false;
                    s.mark_save_dirty();
                    s.set_notice(
                        InfoSeverity::Warning,
                        "The elevated sign-in task is missing. Enable it in Startup & permissions to register it.",
                    );
                }
                Ok(Ok(true)) => s.notify_ui(),
                _ => s.set_notice(InfoSeverity::Warning, "Could not check the Windows sign-in task."),
            }
        });
    }
    if elevated != Some(false) {
        return;
    }
    let state = std::sync::Arc::downgrade(state);
    rt.spawn(async move {
        let mut warned = false;
        loop {
            tokio::time::sleep(std::time::Duration::from_secs(2)).await;
            let Some(state) = state.upgrade() else {
                break;
            };
            let enabled = {
                let s = state.lock();
                if s.quitting {
                    break;
                }
                s.config.admin.warn_elevated_app
            };
            let active = enabled && super::elevated_foreground();
            if active && !warned {
                state.lock().set_notice(
                    InfoSeverity::Warning,
                    "The active window is elevated. Windows may block Speech Translate shortcuts.",
                );
            }
            warned = active;
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn background_does_not_enable_login() {
        let p = Change::Background
            .next(&Preferences::default(), false)
            .unwrap();
        assert!(p.start_in_background && !p.run_at_startup);
        let p = Change::Enabled.next(&p, false).unwrap();
        assert!(p.run_at_startup && !p.run_admin_at_startup);
    }

    #[cfg(windows)]
    #[test]
    fn editing_elevated_login_requires_admin_and_never_leaves_two_modes() {
        let off = Preferences::default();
        assert!(Change::Elevated.next(&off, false).is_err());
        let admin = Change::Elevated.next(&off, true).unwrap();
        assert!(admin.run_at_startup && admin.run_admin_at_startup);
        for change in [Change::Elevated, Change::Enabled, Change::Background] {
            assert!(change.next(&admin, false).is_err());
        }
        let regular = Change::Elevated.next(&admin, true).unwrap();
        assert!(regular.run_at_startup && !regular.run_admin_at_startup);
        assert_eq!(Change::Enabled.next(&admin, true).unwrap(), off);
    }
}

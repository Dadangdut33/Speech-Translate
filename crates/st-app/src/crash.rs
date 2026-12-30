//! The UI event loop may be unwinding or aborting. Display diagnostics in a
//! separate process so no GPUI state or native window pump has to be reentered.
use std::{
    io::{Read, Write},
    path::PathBuf,
    process::{Command, Stdio},
    sync::{
        OnceLock,
        atomic::{AtomicBool, Ordering},
    },
};

const REPORT: &str = "--show-crash-report";
static LOGS: OnceLock<PathBuf> = OnceLock::new();

pub fn set_log_directory(path: PathBuf) {
    let _ = LOGS.set(path);
}

pub fn show_if_requested() -> bool {
    if std::env::args_os().nth(1).as_deref() != Some(std::ffi::OsStr::new(REPORT)) {
        return false;
    }
    let mut message = String::new();
    if std::io::stdin()
        .take(8192)
        .read_to_string(&mut message)
        .is_ok()
        && !message.is_empty()
    {
        rfd::MessageDialog::new()
            .set_title("Speech Translate stopped unexpectedly")
            .set_level(rfd::MessageLevel::Error)
            .set_description(message)
            .show();
    }
    true
}

pub fn install() {
    let main_thread = std::thread::current().id();
    let previous = std::panic::take_hook();
    let reported = AtomicBool::new(false);
    std::panic::set_hook(Box::new(move |info| {
        // The second panic on a non-unwinding window callback is a consequence
        // of the first. Background tasks may recover from their own panics.
        if std::thread::current().id() == main_thread && !reported.swap(true, Ordering::Relaxed) {
            let reason = info
                .payload_as_str()
                .unwrap_or("Unexpected application error");
            let source = info
                .location()
                .map(|l| format!("{} (line {})", l.file(), l.line()))
                .unwrap_or_default();
            let message = format!(
                "The desktop app encountered an error. Unsaved edits may be lost.\n\n{}\n{}\n\nRestart Speech Translate. If this happens again, include these details when reporting the problem.",
                reason.chars().take(600).collect::<String>(),
                source
            );
            let mut report = message.replace('\0', " ");
            if let Some(dir) = LOGS.get() {
                report.push_str(&format!("\n\nLog folder   {}", dir.display()));
            }
            let _ = launch(&report);
        }
        previous(info);
    }));
}

fn launch(report: &str) -> std::io::Result<()> {
    let mut cmd = Command::new(std::env::current_exe()?);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x08000000);
    }
    let mut child = cmd
        .arg(REPORT)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()?;
    if let Some(mut pipe) = child.stdin.take() {
        pipe.write_all(report.as_bytes())?;
    }
    // The report must survive a panic that immediately aborts the app.
    Ok(())
}

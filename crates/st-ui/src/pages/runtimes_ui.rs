mod actions;
mod directory;
mod kyutai;
mod packs;
#[cfg(test)]
mod tests;

pub(crate) use actions::spawn_runtime_install;
pub(crate) use kyutai::install_kyutai_cuda;

pub(crate) fn install_helper_runtime(app: &SpeechTranslateApp) {
    install_dependency(app, RuntimePackId::OnnxCpu);
}

pub(crate) fn install_dependency(app: &SpeechTranslateApp, pack: RuntimePackId) {
    let (dir, version, installed, size) = {
        let s = app.state.lock();
        let info = s.runtime_packs.iter().find(|p| p.id == pack.as_str());
        (
            s.paths.runtimes_dir.clone(),
            s.runtime_versions.get(pack.as_str()).cloned(),
            info.and_then(|p| p.version.clone()),
            info.map_or(0, |p| p.approx_size_mb),
        )
    };
    trigger_runtime_install_or_update(
        app.state.clone(),
        pack,
        pack.display_name().into(),
        dir,
        version.clone(),
        installed.clone(),
        installed.is_some(),
        version.is_some(),
        size,
    );
}
pub use actions::{dismiss, settings_dialog};
pub use directory::render_runtime_directory_card;
pub use packs::render_runtime_packs_section;

use actions::{choose_version, trigger_runtime_install_or_update};
use kyutai::kyutai_card;

use crate::app_view::SpeechTranslateApp;
use crate::dropdown_window::{
    DropdownOption, DropdownPopupWindow, DropdownRequest, popup_anchor_below_click,
};
use crate::fluent::*;
use crate::state::InfoSeverity;
use gpui::prelude::FluentBuilder;
use gpui::*;
use st_core::RuntimeResolutionMode;
use st_models::speech_build::BuildDevice;

#[derive(Clone, Copy)]
pub enum RuntimeDialog {
    Build(RuntimePackId, BuildDevice),
    Import(RuntimePackId),
}

pub(super) fn devices(app: &SpeechTranslateApp, pack: RuntimePackId) -> Vec<BuildDevice> {
    let nvidia = app
        .state
        .lock()
        .telemetry_snapshot
        .gpus
        .iter()
        .any(|g| g.accelerator == st_models::RuntimeAccelerator::Cuda);
    BuildDevice::options(pack, nvidia)
}

pub(super) fn speech_pack(pack: RuntimePackId) -> bool {
    matches!(pack, RuntimePackId::Speech(_))
}
use st_models::{
    RuntimeInstallEvent, RuntimeInstallPhase, RuntimeInstallProgress, RuntimePackId,
    RuntimePackState, import_runtime_folder, pack_dir, uninstall_runtime_pack, verify_runtime_pack,
};
use std::path::PathBuf;
use std::sync::Arc;
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;

pub(super) fn install_progress_card(
    t: FluentTheme,
    name: &str,
    progress: &RuntimeInstallProgress,
) -> Div {
    let (phase, detail, fraction) = install_progress_details(progress);
    let pill = fraction.map_or_else(
        || "Working…".into(),
        |pct| format!("{}%", (pct * 100.0).floor() as u32),
    );
    let pack_id = progress.pack_id.clone();
    fluent_download_progress_card(
        t,
        format!("{phase} {name}"),
        pill,
        detail,
        fraction.unwrap_or_default(),
        false,
    )
    .debug_selector(move || format!("runtime-{phase}-{pack_id}"))
}

/// Keep the runtime card and the compact Setup log in sync. Some phases
/// report the archive size even though their own progress is unknown.
pub(super) fn install_progress_details(
    progress: &RuntimeInstallProgress,
) -> (&'static str, String, Option<f32>) {
    let phase = match progress.phase {
        RuntimeInstallPhase::Preparing => "Preparing",
        RuntimeInstallPhase::Downloading => "Downloading",
        RuntimeInstallPhase::Extracting => "Extracting",
        RuntimeInstallPhase::Verifying => "Verifying",
    };
    let measured = matches!(
        progress.phase,
        RuntimeInstallPhase::Downloading | RuntimeInstallPhase::Extracting
    );
    let fraction =
        (measured && progress.total_bytes.is_some_and(|n| n > 0)).then(|| progress.fraction());
    let detail = if measured {
        let total = progress
            .total_bytes
            .filter(|n| *n > 0)
            .map(|n| format!(" / {}", fmt_size_mb(n)))
            .unwrap_or_default();
        let eta = progress
            .eta_secs
            .filter(|s| *s > 0)
            .map(|s| format!(" · ETA {s}s"))
            .unwrap_or_default();
        format!(
            "{}{total} · {}/s · {}s elapsed{eta} · {}",
            fmt_size_mb(progress.processed_bytes),
            fmt_size_mb(progress.speed_bps),
            progress.elapsed_secs,
            progress.filename
        )
    } else {
        progress.filename.clone()
    };
    (phase, detail, fraction)
}

pub(super) fn fmt_size_mb(bytes: u64) -> String {
    let mb = bytes as f64 / (1024.0 * 1024.0);
    if mb >= 1024.0 {
        format!("{:.2} GB", mb / 1024.0)
    } else if mb >= 1.0 {
        format!("{mb:.1} MB")
    } else if bytes > 0 {
        format!("{:.0} KB", bytes as f64 / 1024.0)
    } else {
        "0 B".into()
    }
}

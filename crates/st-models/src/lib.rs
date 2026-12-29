pub mod catalog;
mod checkpoints;
pub mod custom;
pub mod downloader;
pub mod kyutai;
pub mod listing;
pub mod nmt;
mod nvidia;
mod onnx_env;
pub mod registry;
pub use onnx_env::{onnx_environment, onnx_gpu_environment};
pub mod runtimes;
pub mod rust_asr;
pub mod sherpa;
pub mod speech_build;
pub mod telemetry;
pub mod workers;

pub use catalog::builtin_catalog;
pub use downloader::{DownloadEvent, DownloadProgress, ModelDownloader};
pub use registry::{
    InstalledState, ModelRegistry, ModelWithStatus, ParsedModelUrl, RegistryError,
    humanize_model_filename, parse_model_source_url,
};
pub use runtimes::{
    GitHubAsset, GitHubRelease, RUNTIME_MARKER_FILE, RuntimeInstallEvent, RuntimeInstallPhase,
    RuntimeInstallProgress, RuntimeMarker, RuntimePackId, RuntimePackInfo, RuntimePackState,
    dir_total_size_bytes, find_managed_onnx_dylib, find_managed_whisper_cli,
    find_managed_whisper_server, import_runtime_folder, inspect_runtime_packs,
    inspect_runtime_packs_full, inspect_runtime_packs_with_mode, install_runtime_pack, pack_dir,
    pick_latest_release_with_asset, select_release_asset_for_platform, uninstall_runtime_pack,
    verify_runtime_pack,
};
pub use telemetry::{GpuInfo, HardwareTelemetry, RuntimeAccelerator, TelemetrySnapshot};
pub use workers::{
    ActiveWorkerSnapshot, MemorySample, PerformanceSnapshot, WorkerManager, WorkerRole,
    trim_current_process_memory,
};

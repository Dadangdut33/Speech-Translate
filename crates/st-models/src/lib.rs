pub mod catalog;
pub mod downloader;
pub mod registry;
pub mod telemetry;
pub mod workers;

pub use catalog::builtin_catalog;
pub use downloader::{DownloadEvent, DownloadProgress, ModelDownloader};
pub use registry::{
    InstalledState, ModelRegistry, ModelWithStatus, ParsedModelUrl, RegistryError,
    humanize_model_filename, parse_model_source_url,
};
pub use telemetry::{GpuInfo, HardwareTelemetry, RuntimeAccelerator, TelemetrySnapshot};
pub use workers::{
    ActiveWorkerSnapshot, MemorySample, PerformanceSnapshot, RuntimePackInfo, WorkerManager,
    WorkerRole, inspect_runtime_packs, trim_current_process_memory,
};

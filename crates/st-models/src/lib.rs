pub mod catalog;
pub mod downloader;
pub mod registry;
pub mod telemetry;

pub use catalog::builtin_catalog;
pub use downloader::{DownloadEvent, DownloadProgress, ModelDownloader};
pub use registry::{InstalledState, ModelRegistry, ModelWithStatus, RegistryError};
pub use telemetry::{GpuInfo, HardwareTelemetry, RuntimeAccelerator, TelemetrySnapshot};

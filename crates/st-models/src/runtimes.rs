use chrono::Utc;
use flate2::read::GzDecoder;
use futures::StreamExt;
use serde::{Deserialize, Serialize};
use st_core::{RuntimeResolutionMode, RustEngine};
use std::io;
use std::path::{Component, Path, PathBuf};
use std::time::{Duration, Instant};
use tar::Archive;
use tokio::io::AsyncWriteExt;
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;
use uuid::Uuid;

/// Marker file written into every installed app-managed runtime pack directory (mirrors Screen Translate).
pub const RUNTIME_MARKER_FILE: &str = "st-runtime.json";

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Hash)]
#[serde(rename_all = "snake_case")]
pub enum RuntimePackId {
    WhisperCpu,
    WhisperVulkan,
    WhisperMetal,
    WhisperCuda,
    PocketTts,
    SherpaCpu,
    SherpaCuda12,
    SherpaCuda13,
    SherpaDirectMl,
    SherpaOpenVino,
    OnnxCpu,
    OnnxGpu,
    Speech(RustEngine),
}

impl RuntimePackId {
    pub fn all() -> &'static [RuntimePackId] {
        &[
            Self::WhisperCpu,
            #[cfg(not(target_os = "macos"))]
            Self::WhisperVulkan,
            #[cfg(not(target_os = "macos"))]
            Self::WhisperCuda,
            #[cfg(target_os = "macos")]
            Self::WhisperMetal,
            Self::PocketTts,
            Self::SherpaCpu,
            #[cfg(all(any(windows, target_os = "linux"), target_arch = "x86_64"))]
            Self::SherpaCuda12,
            #[cfg(all(any(windows, target_os = "linux"), target_arch = "x86_64"))]
            Self::SherpaCuda13,
            #[cfg(windows)]
            Self::SherpaDirectMl,
            #[cfg(all(any(windows, target_os = "linux"), target_arch = "x86_64"))]
            Self::SherpaOpenVino,
            Self::OnnxCpu,
            Self::OnnxGpu,
            Self::Speech(RustEngine::Qwen),
            Self::Speech(RustEngine::Trit),
        ]
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::WhisperCpu => "whisper-cpu",
            Self::WhisperVulkan => "whisper-vulkan",
            Self::WhisperMetal => "whisper-metal",
            Self::WhisperCuda => "whisper-cuda",
            Self::PocketTts => "pocket-tts",
            Self::SherpaCpu => "sherpa-cpu",
            Self::SherpaCuda12 => "sherpa-cuda12",
            Self::SherpaCuda13 => "sherpa-cuda13",
            Self::SherpaDirectMl => "sherpa-directml",
            Self::SherpaOpenVino => "sherpa-openvino",
            Self::OnnxCpu => "onnx-cpu",
            Self::OnnxGpu => "onnx-gpu",
            Self::Speech(engine) => engine.binary(),
        }
    }

    pub fn from_str_id(id: &str) -> Option<Self> {
        Self::all().iter().copied().find(|pack| pack.as_str() == id)
    }

    pub fn backend(self) -> &'static str {
        match self {
            Self::WhisperCpu | Self::WhisperMetal | Self::WhisperVulkan | Self::WhisperCuda => {
                "whisper"
            }
            Self::PocketTts => "pocket-tts",
            Self::SherpaCpu
            | Self::SherpaCuda12
            | Self::SherpaCuda13
            | Self::SherpaDirectMl
            | Self::SherpaOpenVino => "sherpa",
            Self::OnnxCpu | Self::OnnxGpu => "onnx",
            Self::Speech(engine) => engine.family(),
        }
    }

    pub fn subdir(self) -> &'static str {
        match self {
            Self::WhisperCpu => "whisper/cpu",
            Self::WhisperVulkan => "whisper/vulkan",
            Self::WhisperMetal => "whisper/metal",
            Self::WhisperCuda => "whisper/cuda",
            Self::PocketTts => "tts/pocket-tts",
            Self::SherpaCpu => "sherpa/cpu",
            Self::SherpaCuda12 => "sherpa/cuda12",
            Self::SherpaCuda13 => "sherpa/cuda13",
            Self::SherpaDirectMl => "sherpa/directml",
            Self::SherpaOpenVino => "sherpa/openvino",
            Self::OnnxCpu => "onnx/cpu",
            Self::OnnxGpu => "onnx/gpu",
            Self::Speech(RustEngine::Qwen) => "rust-asr/qwen-asr",
            Self::Speech(RustEngine::Trit) => "rust-asr/trit",
            Self::Speech(RustEngine::Kyutai) => "rust-asr/st-kyutai",
        }
    }

    pub fn display_name(self) -> &'static str {
        match self {
            Self::WhisperCpu => "whisper.cpp Runtime (CPU)",
            Self::WhisperVulkan => "whisper.cpp Runtime (Vulkan GPU)",
            Self::WhisperMetal => "whisper.cpp Runtime (Metal GPU)",
            Self::WhisperCuda => "whisper.cpp Runtime (NVIDIA CUDA)",
            Self::PocketTts => "Pocket TTS",
            Self::SherpaCpu if cfg!(target_os = "macos") => "Sherpa ONNX (CPU / Core ML)",
            Self::SherpaCpu => "Sherpa ONNX (CPU)",
            Self::SherpaCuda12 => "Sherpa ONNX (CUDA 12)",
            Self::SherpaCuda13 => "Sherpa ONNX (CUDA 13)",
            Self::SherpaDirectMl => "Sherpa ONNX (DirectML)",
            Self::SherpaOpenVino => "Sherpa ONNX (OpenVINO)",
            Self::OnnxCpu => "ONNX Runtime (CPU)",
            Self::OnnxGpu => "ONNX Runtime (GPU)",
            Self::Speech(e) => e.label(),
        }
    }

    pub fn device_label(self) -> &'static str {
        match self {
            Self::WhisperCpu => "CPU",
            Self::WhisperVulkan => "Vulkan",
            Self::WhisperMetal => "Metal",
            Self::WhisperCuda => "CUDA",
            Self::PocketTts => "CPU",
            Self::SherpaCpu => "CPU",
            Self::SherpaCuda12 => "CUDA 12",
            Self::SherpaCuda13 => "CUDA 13",
            Self::SherpaDirectMl => "DirectML",
            Self::SherpaOpenVino => "OpenVINO GPU",
            Self::OnnxCpu => "CPU",
            Self::OnnxGpu => "GPU",
            Self::Speech(RustEngine::Trit | RustEngine::Kyutai) => "CPU / GPU",
            Self::Speech(_) => "CPU",
        }
    }

    pub fn approx_size_mb(self) -> u32 {
        match self {
            Self::WhisperCpu => 9,
            Self::WhisperVulkan => 35,
            Self::WhisperMetal => 35,
            Self::WhisperCuda => 702,
            Self::PocketTts => 8,
            Self::SherpaCpu if cfg!(windows) => 28,
            Self::SherpaCpu if cfg!(target_os = "macos") => 33,
            Self::SherpaCpu => 41,
            Self::SherpaCuda12 if cfg!(target_os = "linux") => 411,
            Self::SherpaCuda13 if cfg!(target_os = "linux") => 273,
            Self::SherpaCuda12 => 607,
            Self::SherpaCuda13 => 489,
            Self::SherpaDirectMl => 0,
            Self::SherpaOpenVino => 0,
            Self::OnnxCpu => 93,
            Self::OnnxGpu => 442,
            Self::Speech(_) => 0,
        }
    }

    /// Whether upstream GitHub releases currently publish a prebuilt binary for this OS/arch.
    pub fn has_official_prebuilt(self) -> bool {
        let os = std::env::consts::OS;
        let arch = std::env::consts::ARCH;
        match (self, os, arch) {
            (Self::Speech(RustEngine::Kyutai), _, _) => false,
            (Self::Speech(RustEngine::Trit), "linux", "aarch64") => true,
            (Self::Speech(RustEngine::Qwen), "windows", _) => false,
            (Self::Speech(_), "windows" | "linux", "x86_64")
            | (Self::Speech(_), "macos", "aarch64") => true,
            (Self::WhisperCpu, "windows", "x86_64" | "aarch64") => true,
            (Self::WhisperCpu, "linux", "x86_64" | "aarch64") => true,
            (Self::WhisperCuda, "windows", "x86_64" | "aarch64") => true,
            (Self::WhisperVulkan | Self::WhisperMetal, _, _) => false,
            (Self::PocketTts, "windows", "x86_64")
            | (Self::PocketTts, "linux" | "macos", "x86_64" | "aarch64") => pocket_cpu_supported(),
            (Self::SherpaCpu, "windows" | "linux" | "macos", "x86_64" | "aarch64") => true,
            (Self::SherpaCuda12 | Self::SherpaCuda13, "windows" | "linux", "x86_64") => true,
            (Self::OnnxCpu, "windows", "x86_64" | "aarch64") => true,
            (Self::OnnxCpu, "linux", "x86_64" | "aarch64") => true,
            (Self::OnnxCpu | Self::OnnxGpu, "macos", "aarch64" | "x86_64") => true,
            (Self::OnnxGpu, "windows" | "linux", "x86_64") => true,
            _ => false,
        }
    }

    pub fn release_repo(self) -> &'static str {
        match self {
            Self::WhisperCpu | Self::WhisperMetal | Self::WhisperVulkan | Self::WhisperCuda => {
                "ggml-org/whisper.cpp"
            }
            Self::PocketTts => "kyutai-labs/pocket-tts",
            Self::SherpaCpu
            | Self::SherpaCuda12
            | Self::SherpaCuda13
            | Self::SherpaDirectMl
            | Self::SherpaOpenVino => "k2-fsa/sherpa-onnx",
            Self::OnnxCpu | Self::OnnxGpu => "microsoft/onnxruntime",
            Self::Speech(RustEngine::Trit) => "Hi9841/trit",
            Self::Speech(RustEngine::Kyutai) => "kyutai-labs/delayed-streams-modeling",
            Self::Speech(RustEngine::Qwen) => "huanglizhuo/QwenASR",
        }
    }

    pub fn upstream_repo(self) -> &'static str {
        self.release_repo()
    }

    pub fn release_page_url(self) -> &'static str {
        match self {
            Self::WhisperCpu | Self::WhisperMetal | Self::WhisperVulkan | Self::WhisperCuda => {
                "https://github.com/ggml-org/whisper.cpp/releases"
            }
            Self::PocketTts => "https://github.com/kyutai-labs/pocket-tts/releases",
            Self::SherpaCpu
            | Self::SherpaCuda12
            | Self::SherpaCuda13
            | Self::SherpaDirectMl
            | Self::SherpaOpenVino => "https://github.com/k2-fsa/sherpa-onnx/releases",
            Self::OnnxCpu | Self::OnnxGpu => "https://github.com/microsoft/onnxruntime/releases",
            Self::Speech(RustEngine::Trit) => "https://github.com/Hi9841/trit/releases",
            Self::Speech(RustEngine::Kyutai) => {
                "https://github.com/kyutai-labs/delayed-streams-modeling"
            }
            Self::Speech(RustEngine::Qwen) => "https://github.com/huanglizhuo/QwenASR/releases",
        }
    }

    pub fn description(self) -> &'static str {
        match self {
            Self::Speech(RustEngine::Kyutai) => "Bundled Kyutai speech recognizer.",
            Self::Speech(RustEngine::Trit) => {
                "Speech recognition with optional GPU acceleration on supported models."
            }
            Self::Speech(RustEngine::Qwen) => {
                "Alternate CPU runtime for Qwen3-ASR on Linux x64 and Apple Silicon."
            }
            Self::WhisperCpu => {
                "Standalone whisper-cli executable for offline GGML speech transcription on CPU."
            }
            Self::WhisperMetal => "Apple Metal acceleration for whisper.cpp on macOS.",
            Self::WhisperVulkan => {
                "Standalone whisper-cli executable with Vulkan GPU acceleration (AMD, Intel, NVIDIA)."
            }
            Self::WhisperCuda => {
                "Standalone whisper-cli executable with NVIDIA CUDA/cuBLAS acceleration."
            }
            Self::PocketTts => {
                "Kyutai’s standalone CPU synthesizer. The x64 release requires AVX2."
            }
            Self::SherpaCpu if cfg!(target_os = "macos") => {
                "Speech recognition on CPU or Apple Core ML."
            }
            Self::SherpaCpu => "Speech recognition on CPU. Includes the ONNX Runtime library.",
            Self::SherpaCuda12 => {
                "Requires NVIDIA CUDA 12.x, cuBLAS, cuFFT and cuDNN 9 installed separately."
            }
            Self::SherpaCuda13 => {
                "Requires NVIDIA CUDA 13.x, cuBLAS, cuFFT and cuDNN 9 installed separately."
            }
            Self::SherpaDirectMl => {
                "Upstream sherpa-onnx does not publish prebuilt DirectML binaries. Import a DirectML-enabled build for Windows GPUs."
            }
            Self::SherpaOpenVino => {
                "Upstream sherpa-onnx does not publish prebuilt OpenVINO binaries. Import a build with the OpenVINO provider for Intel GPUs."
            }
            Self::OnnxCpu => {
                "Shared ONNX Runtime library for other features. Speech recognition uses Sherpa ONNX."
            }
            Self::OnnxGpu => {
                "Shared GPU library for other features. Speech recognition uses Sherpa ONNX."
            }
        }
    }

    /// Explains why a runtime pack cannot be downloaded directly on the current OS/CPU,
    /// along with actionable next steps for the user.
    pub fn unavailable_guidance(self) -> Option<(&'static str, &'static str)> {
        if self.has_official_prebuilt() {
            return None;
        }
        let os = std::env::consts::OS;
        let arch = std::env::consts::ARCH;
        Some(match (self, os, arch) {
            (Self::Speech(RustEngine::Kyutai), _, _) => (
                "Kyutai is bundled with Speech Translate rather than downloaded from an external release.",
                "If the worker is missing, reinstall Speech Translate or rebuild st-kyutai from source.",
            ),
            (Self::Speech(RustEngine::Qwen), "windows", _) => (
                "Upstream huanglizhuo/QwenASR only publishes prebuilt archives for Linux x64 and Apple Silicon.",
                "Build locally with Build…, import a Windows archive, or use whisper.cpp / ONNX / Trit instead.",
            ),
            (Self::WhisperVulkan, _, _) => (
                "Upstream ggml-org/whisper.cpp does not publish a matched prebuilt Vulkan archive for this platform here.",
                "Click Build… with the Vulkan SDK installed, import a Vulkan build, or use CPU / CUDA.",
            ),
            (Self::WhisperMetal, _, _) => (
                "Metal acceleration for whisper.cpp is compiled locally on macOS.",
                "Click Build… with Xcode and the Metal toolchain installed, or import a prebuilt Metal archive.",
            ),
            (Self::WhisperCuda, _, _) => (
                "No matched prebuilt CUDA archive from ggml-org/whisper.cpp is available for this OS/architecture.",
                "Click Build… with the CUDA Toolkit installed, import a CUDA build, or use CPU.",
            ),
            (Self::SherpaDirectMl, _, _) => (
                "Upstream k2-fsa/sherpa-onnx does not publish prebuilt DirectML binaries (only CPU/Core ML and CUDA).",
                "Import a DirectML-enabled sherpa-onnx build via Import…, or use Sherpa ONNX CPU / CUDA.",
            ),
            (Self::SherpaOpenVino, _, _) => (
                "Upstream k2-fsa/sherpa-onnx does not publish prebuilt OpenVINO binaries (only CPU/Core ML and CUDA).",
                "Import an OpenVINO-enabled sherpa-onnx build via Import…, or use Sherpa ONNX CPU / CUDA.",
            ),
            (Self::SherpaCuda12 | Self::SherpaCuda13, _, _) => (
                "Upstream k2-fsa/sherpa-onnx CUDA archives are only published for x86-64 Windows and Linux.",
                "Use Sherpa ONNX (CPU / Core ML) on this device, or import a custom build.",
            ),
            (Self::PocketTts, "windows", "x86_64") | (Self::PocketTts, "linux" | "macos", _) => (
                "This CPU is missing AVX2/FMA/BMI1/BMI2/F16C/LZCNT instructions required by official x86-64 Pocket TTS builds.",
                "Use System OS Voice or Cloud TTS instead, or import a custom build compiled for your CPU.",
            ),
            (Self::PocketTts, _, _) => (
                "No official prebuilt Pocket TTS binary is published for this OS/architecture.",
                "Import a compatible build from kyutai-labs/pocket-tts, or use System OS Voice / Cloud TTS.",
            ),
            (Self::OnnxGpu, _, _) => (
                "No matched prebuilt GPU archive from microsoft/onnxruntime is available for this OS/architecture.",
                "Use ONNX Runtime (CPU), or import a compatible GPU build via Import….",
            ),
            _ => (
                "No official prebuilt release is available for this OS and CPU architecture.",
                "Use Build… (if supported) or Import… to supply a compatible build, or open Releases to check upstream.",
            ),
        })
    }

    /// Optional prerequisite note shown even when direct download is supported.
    pub fn prerequisite_note(self) -> Option<&'static str> {
        match self {
            Self::SherpaCuda12 => Some(
                "Requires NVIDIA CUDA 12.x, cuBLAS, cuFFT, and cuDNN 9 installed on your system.",
            ),
            Self::SherpaCuda13 => Some(
                "Requires NVIDIA CUDA 13.x, cuBLAS, cuFFT, and cuDNN 9 installed on your system.",
            ),
            Self::WhisperCuda => Some(
                "Requires an NVIDIA GPU and up-to-date graphics driver (CUDA 12 runtime libraries are included or loaded from driver).",
            ),
            Self::PocketTts => Some(
                "Official x86-64 builds require AVX2/FMA CPU support. Weights download on first voice preview.",
            ),
            _ => None,
        }
    }
}

/// Persisted metadata marker (`st-runtime.json`) inside an installed runtime pack directory.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct RuntimeMarker {
    pub pack_id: String,
    pub version: String,
    pub backend: String,
    pub device: String,
    pub installed_at: String,
    pub source_url: String,
    pub primary_file: String,
    #[serde(default)]
    pub files: Vec<String>,
    #[serde(default)]
    pub size_bytes: u64,
}

/// Honest runtime readiness state (never claims an engine is installed unless verified).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum RuntimePackState {
    NotInstalled,
    Installed {
        version: String,
        path: String,
        primary_file: String,
        size_bytes: u64,
        marker_verified: bool,
    },
    SystemDetected {
        version: String,
        path: String,
    },
    MissingFiles {
        dir: String,
        reason: String,
    },
    Embedded,
}

impl RuntimePackState {
    pub fn is_ready(&self) -> bool {
        matches!(
            self,
            Self::Installed { .. } | Self::SystemDetected { .. } | Self::Embedded
        )
    }

    pub fn is_uninstallable(&self) -> bool {
        matches!(self, Self::Installed { .. } | Self::MissingFiles { .. })
    }
}

/// Full status record for one managed runtime pack displayed in Settings.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RuntimePackInfo {
    pub id: String,
    pub name: String,
    pub backend: String,
    pub device_label: String,
    pub subdir: String,
    pub approx_size_mb: u32,
    pub installed: bool,
    pub ready: bool,
    pub version: Option<String>,
    pub size_bytes: u64,
    pub path: String,
    pub primary_file: Option<String>,
    pub source_page_url: String,
    #[serde(default)]
    pub installed_source: Option<String>,
    pub description: String,
    pub has_official_prebuilt: bool,
    pub state: RuntimePackState,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RuntimeInstallPhase {
    Preparing,
    Downloading,
    Extracting,
    Verifying,
}

/// Byte counts and rates are relative to the current phase.
#[derive(Debug, Clone)]
pub struct RuntimeInstallProgress {
    pub pack_id: String,
    pub filename: String,
    pub phase: RuntimeInstallPhase,
    pub processed_bytes: u64,
    pub total_bytes: Option<u64>,
    pub speed_bps: u64,
    pub elapsed_secs: u64,
    pub eta_secs: Option<u64>,
}

impl RuntimeInstallProgress {
    pub(crate) fn extracting(
        id: &str,
        filename: &str,
        processed: u64,
        total: u64,
        elapsed: Duration,
    ) -> Self {
        let speed_bps = (processed as f64 / elapsed.as_secs_f64().max(0.05)) as u64;
        Self {
            pack_id: id.into(),
            filename: filename.into(),
            phase: RuntimeInstallPhase::Extracting,
            processed_bytes: processed,
            total_bytes: Some(total),
            elapsed_secs: elapsed.as_secs(),
            speed_bps,
            eta_secs: total.saturating_sub(processed).checked_div(speed_bps),
        }
    }

    pub fn fraction(&self) -> f32 {
        match self.total_bytes {
            Some(total) if total > 0 => {
                (self.processed_bytes as f32 / total as f32).clamp(0.0, 1.0)
            }
            _ => 0.0,
        }
    }
}

/// Progress & log events emitted during async runtime installation.
#[derive(Debug, Clone)]
pub enum RuntimeInstallEvent {
    Log(String),
    Progress(RuntimeInstallProgress),
    Completed(RuntimeMarker),
    Failed(String),
    Cancelled,
}

#[derive(Debug, Deserialize)]
pub struct GitHubRelease {
    pub tag_name: String,
    #[serde(default)]
    pub draft: bool,
    #[serde(default)]
    pub assets: Vec<GitHubAsset>,
}

#[derive(Debug, Deserialize)]
pub struct GitHubAsset {
    pub name: String,
    pub browser_download_url: String,
    #[serde(default)]
    pub digest: Option<String>,
    #[serde(default)]
    pub size: u64,
}

pub fn pack_dir(runtimes_dir: &Path, pack_id: RuntimePackId) -> PathBuf {
    runtimes_dir.join(pack_id.subdir())
}

fn read_marker(dir: &Path) -> Option<RuntimeMarker> {
    let raw = std::fs::read_to_string(dir.join(RUNTIME_MARKER_FILE)).ok()?;
    serde_json::from_str(&raw).ok()
}

fn write_marker(dir: &Path, marker: &RuntimeMarker) -> Result<(), String> {
    std::fs::create_dir_all(dir).map_err(|e| {
        format!(
            "Failed to create runtime directory '{}': {e}",
            dir.display()
        )
    })?;
    let json = serde_json::to_string_pretty(marker)
        .map_err(|e| format!("Failed to serialize runtime marker: {e}"))?;
    std::fs::write(dir.join(RUNTIME_MARKER_FILE), json)
        .map_err(|e| format!("Failed to write {}: {e}", RUNTIME_MARKER_FILE))
}

// Official x86-64 Pocket TTS builds target x86-64-v3.
fn pocket_cpu_supported() -> bool {
    #[cfg(target_arch = "x86_64")]
    {
        std::is_x86_feature_detected!("avx2")
            && std::is_x86_feature_detected!("fma")
            && std::is_x86_feature_detected!("bmi1")
            && std::is_x86_feature_detected!("bmi2")
            && std::is_x86_feature_detected!("f16c")
            && std::is_x86_feature_detected!("lzcnt")
    }
    #[cfg(not(target_arch = "x86_64"))]
    {
        cfg!(target_arch = "aarch64")
    }
}

fn is_whisper_cli_filename(name: &str) -> bool {
    let n = name.to_lowercase();
    #[cfg(target_os = "windows")]
    {
        matches!(n.as_str(), "whisper-cli.exe" | "main.exe" | "whisper.exe")
    }
    #[cfg(not(target_os = "windows"))]
    {
        matches!(n.as_str(), "whisper-cli" | "whisper")
    }
}

fn is_onnx_dylib_filename(name: &str) -> bool {
    let n = name.to_lowercase();
    #[cfg(target_os = "windows")]
    {
        n == "onnxruntime.dll"
    }
    #[cfg(target_os = "macos")]
    {
        n == "libonnxruntime.dylib" || (n.starts_with("libonnxruntime.") && n.ends_with(".dylib"))
    }
    #[cfg(all(not(target_os = "windows"), not(target_os = "macos")))]
    {
        n == "libonnxruntime.so" || n.starts_with("libonnxruntime.so.")
    }
}

fn is_primary_file_for_pack(pack_id: RuntimePackId, filename: &str) -> bool {
    if let RuntimePackId::Speech(engine) = pack_id {
        return filename == crate::rust_asr::binary_name(engine);
    }
    match pack_id.backend() {
        "pocket-tts" => {
            filename
                == if cfg!(windows) {
                    "pocket-tts.exe"
                } else {
                    "pocket-tts"
                }
        }
        "whisper" => is_whisper_cli_filename(filename),
        "sherpa" => {
            filename
                == if cfg!(windows) {
                    "sherpa-onnx-offline.exe"
                } else {
                    "sherpa-onnx-offline"
                }
        }
        _ => is_onnx_dylib_filename(filename),
    }
}

/// Recursively walks up to `max_depth` levels looking for a matching primary binary/library.
fn find_primary_file_in_dir(
    dir: &Path,
    pack_id: RuntimePackId,
    max_depth: usize,
) -> Option<PathBuf> {
    if !dir.is_dir() {
        return None;
    }
    let mut stack: Vec<(PathBuf, usize)> = vec![(dir.to_path_buf(), 0)];
    let mut fallback: Option<PathBuf> = None;
    while let Some((cur, depth)) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&cur) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_file() {
                if let Some(name) = path.file_name().and_then(|n| n.to_str()) {
                    if is_primary_file_for_pack(pack_id, name) {
                        // Prefer exact canonical name (`whisper-cli` or `onnxruntime.dll`).
                        let lower = name.to_lowercase();
                        if lower.starts_with("whisper-cli")
                            || lower == "onnxruntime.dll"
                            || lower == "libonnxruntime.so"
                            || lower == "libonnxruntime.dylib"
                        {
                            return Some(path);
                        }
                        if fallback.is_none() {
                            fallback = Some(path);
                        }
                    }
                }
            } else if path.is_dir() && depth < max_depth {
                stack.push((path, depth + 1));
            }
        }
    }
    fallback
}

/// Collects relative paths for marker verification (capped so huge CUDA dirs stay snappy).
fn collect_relative_files(root: &Path, limit: usize) -> Vec<String> {
    let mut out = Vec::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(cur) = stack.pop() {
        let Ok(rd) = std::fs::read_dir(&cur) else {
            continue;
        };
        for entry in rd.flatten() {
            let p = entry.path();
            if p.is_file() {
                let fname = p.file_name().and_then(|n| n.to_str()).unwrap_or("");
                if fname == RUNTIME_MARKER_FILE {
                    continue;
                }
                if let Ok(rel) = p.strip_prefix(root) {
                    out.push(rel.to_string_lossy().replace('\\', "/"));
                    if out.len() >= limit {
                        return out;
                    }
                }
            } else if p.is_dir() {
                stack.push(p);
            }
        }
    }
    out.sort();
    out
}

pub fn dir_total_size_bytes(dir: &Path) -> u64 {
    if !dir.is_dir() {
        return 0;
    }
    let mut total = 0u64;
    let mut stack = vec![dir.to_path_buf()];
    while let Some(cur) = stack.pop() {
        let Ok(rd) = std::fs::read_dir(&cur) else {
            continue;
        };
        for entry in rd.flatten() {
            let p = entry.path();
            if p.is_file() {
                total = total.saturating_add(entry.metadata().map(|m| m.len()).unwrap_or(0));
            } else if p.is_dir() {
                stack.push(p);
            }
        }
    }
    total
}

fn find_in_system_path(pack_id: RuntimePackId) -> Option<PathBuf> {
    if let RuntimePackId::Speech(engine) = pack_id {
        return crate::rust_asr::locate(engine, Path::new(""), RuntimeResolutionMode::System);
    }
    // A generic executable on PATH cannot establish which GPU providers it includes.
    if pack_id.backend() == "sherpa" && pack_id != RuntimePackId::SherpaCpu {
        return None;
    }
    let path_var = std::env::var_os("PATH")?;
    for dir in std::env::split_paths(&path_var) {
        if let Some(found) = find_primary_file_in_dir(&dir, pack_id, 0) {
            return Some(found);
        }
    }
    #[cfg(unix)]
    {
        for extra in [
            "/usr/local/lib",
            "/usr/lib",
            "/opt/homebrew/lib",
            "/usr/local/bin",
            "/opt/homebrew/bin",
        ] {
            if let Some(found) = find_primary_file_in_dir(Path::new(extra), pack_id, 0) {
                return Some(found);
            }
        }
    }
    None
}

fn inspect_single_pack(
    runtimes_dir: &Path,
    pack_id: RuntimePackId,
    mode: RuntimeResolutionMode,
    embedded_whisper: bool,
    embedded_onnx: bool,
) -> RuntimePackInfo {
    let target_dir = pack_dir(runtimes_dir, pack_id);
    let embedded = match pack_id.backend() {
        "whisper" => embedded_whisper,
        "onnx" => embedded_onnx,
        _ => false,
    };

    let check_app = matches!(
        mode,
        RuntimeResolutionMode::AppOnly | RuntimeResolutionMode::Auto
    );
    let check_system = matches!(
        mode,
        RuntimeResolutionMode::System | RuntimeResolutionMode::Auto
    );

    let mut installed_source = None;
    let state = if embedded {
        RuntimePackState::Embedded
    } else if check_app {
        if let Some(marker) = read_marker(&target_dir) {
            let primary_path = target_dir.join(&marker.primary_file);
            if primary_path.is_file() {
                installed_source = Some(marker.source_url);
                let bytes = if marker.size_bytes > 0 {
                    marker.size_bytes
                } else {
                    dir_total_size_bytes(&target_dir)
                };
                RuntimePackState::Installed {
                    version: marker.version,
                    path: target_dir.display().to_string(),
                    primary_file: primary_path.display().to_string(),
                    size_bytes: bytes,
                    marker_verified: true,
                }
            } else {
                RuntimePackState::MissingFiles {
                    dir: target_dir.display().to_string(),
                    reason: format!("Marker present, but '{}' is missing.", marker.primary_file),
                }
            }
        } else if let Some(primary) = find_primary_file_in_dir(&target_dir, pack_id, 3) {
            let bytes = dir_total_size_bytes(&target_dir);
            RuntimePackState::Installed {
                version: "untracked".into(),
                path: target_dir.display().to_string(),
                primary_file: primary.display().to_string(),
                size_bytes: bytes,
                marker_verified: false,
            }
        } else if check_system {
            if let Some(sys_path) = find_in_system_path(pack_id) {
                RuntimePackState::SystemDetected {
                    version: "system".into(),
                    path: sys_path.display().to_string(),
                }
            } else {
                RuntimePackState::NotInstalled
            }
        } else {
            RuntimePackState::NotInstalled
        }
    } else if check_system {
        if let Some(sys_path) = find_in_system_path(pack_id) {
            RuntimePackState::SystemDetected {
                version: "system".into(),
                path: sys_path.display().to_string(),
            }
        } else {
            RuntimePackState::NotInstalled
        }
    } else {
        RuntimePackState::NotInstalled
    };

    let (installed, version, size_bytes, primary_file, disp_path) = match &state {
        RuntimePackState::Installed {
            version,
            path,
            primary_file,
            size_bytes,
            ..
        } => (
            true,
            Some(version.clone()),
            *size_bytes,
            Some(primary_file.clone()),
            path.clone(),
        ),
        RuntimePackState::SystemDetected { version, path } => (
            true,
            Some(version.clone()),
            0,
            Some(path.clone()),
            path.clone(),
        ),
        RuntimePackState::Embedded => (
            true,
            Some("embedded".into()),
            0,
            None,
            target_dir.display().to_string(),
        ),
        RuntimePackState::MissingFiles { dir, .. } => (false, None, 0, None, dir.clone()),
        RuntimePackState::NotInstalled => (false, None, 0, None, target_dir.display().to_string()),
    };

    RuntimePackInfo {
        id: pack_id.as_str().into(),
        name: pack_id.display_name().into(),
        backend: pack_id.backend().into(),
        device_label: pack_id.device_label().into(),
        subdir: pack_id.subdir().into(),
        approx_size_mb: pack_id.approx_size_mb(),
        installed,
        ready: state.is_ready(),
        version,
        size_bytes,
        path: disp_path,
        primary_file,
        installed_source,
        source_page_url: pack_id.release_page_url().into(),
        description: pack_id.description().into(),
        has_official_prebuilt: pack_id.has_official_prebuilt(),
        state,
    }
}

/// Inspects all managed runtime packs with full awareness of resolution mode and embedded Cargo features.
pub fn inspect_runtime_packs_full(
    runtimes_dir: &Path,
    mode: RuntimeResolutionMode,
    embedded_whisper: bool,
    embedded_onnx: bool,
) -> Vec<RuntimePackInfo> {
    RuntimePackId::all()
        .iter()
        .map(|&id| inspect_single_pack(runtimes_dir, id, mode, embedded_whisper, embedded_onnx))
        .collect()
}

pub fn inspect_runtime_packs_with_mode(
    runtimes_dir: &Path,
    mode: RuntimeResolutionMode,
) -> Vec<RuntimePackInfo> {
    inspect_runtime_packs_full(runtimes_dir, mode, false, false)
}

/// Default inspection helper (`AppOnly`, no embedded assumptions).
pub fn inspect_runtime_packs(runtimes_dir: &Path) -> Vec<RuntimePackInfo> {
    inspect_runtime_packs_with_mode(runtimes_dir, RuntimeResolutionMode::AppOnly)
}

/// Verifies a single pack on disk and returns its fresh status record.
pub fn verify_runtime_pack(
    pack_id: RuntimePackId,
    runtimes_dir: &Path,
    mode: RuntimeResolutionMode,
    embedded_whisper: bool,
    embedded_onnx: bool,
) -> RuntimePackInfo {
    inspect_single_pack(runtimes_dir, pack_id, mode, embedded_whisper, embedded_onnx)
}

/// Locates the best installed `whisper-cli` executable respecting `mode` and GPU preference.
/// Also checks legacy `{runtimes_dir}/whisper/` for manually dropped binaries.
pub fn find_managed_whisper_cli(
    runtimes_dir: &Path,
    mode: RuntimeResolutionMode,
    prefer_gpu: bool,
) -> Option<(PathBuf, String)> {
    let order = if prefer_gpu {
        [
            RuntimePackId::WhisperMetal,
            RuntimePackId::WhisperCuda,
            RuntimePackId::WhisperVulkan,
            RuntimePackId::WhisperCpu,
        ]
    } else {
        [
            RuntimePackId::WhisperCpu,
            RuntimePackId::WhisperMetal,
            RuntimePackId::WhisperVulkan,
            RuntimePackId::WhisperCuda,
        ]
    };

    if matches!(
        mode,
        RuntimeResolutionMode::AppOnly | RuntimeResolutionMode::Auto
    ) {
        for pid in order {
            let dir = pack_dir(runtimes_dir, pid);
            if let Some(marker) = read_marker(&dir) {
                let p = dir.join(&marker.primary_file);
                if p.is_file() {
                    return Some((p, pid.device_label().into()));
                }
            } else if let Some(p) = find_primary_file_in_dir(&dir, pid, 3) {
                return Some((p, pid.device_label().into()));
            }
        }
        // Legacy flat folder fallback: `{runtimes_dir}/whisper/`
        if let Some(p) =
            find_primary_file_in_dir(&runtimes_dir.join("whisper"), RuntimePackId::WhisperCpu, 1)
        {
            return Some((p, "Local".into()));
        }
    }

    if matches!(
        mode,
        RuntimeResolutionMode::Auto | RuntimeResolutionMode::System
    ) {
        if let Some(p) = find_in_system_path(RuntimePackId::WhisperCpu) {
            return Some((p, "System".into()));
        }
    }

    None
}

/// Locates `whisper-server` right beside the resolved `whisper-cli` executable (or on PATH).
/// Keeping `whisper-server` warm eliminates multi-second model/CUDA cold-start delays per utterance.
pub fn find_managed_whisper_server(
    runtimes_dir: &Path,
    mode: RuntimeResolutionMode,
    prefer_gpu: bool,
) -> Option<(PathBuf, String)> {
    let exe_name = if cfg!(target_os = "windows") {
        "whisper-server.exe"
    } else {
        "whisper-server"
    };
    if let Some((cli_path, dev_label)) = find_managed_whisper_cli(runtimes_dir, mode, prefer_gpu) {
        if let Some(parent) = cli_path.parent() {
            let sibling = parent.join(exe_name);
            if sibling.is_file() {
                return Some((sibling, dev_label));
            }
        }
    }
    if matches!(
        mode,
        RuntimeResolutionMode::Auto | RuntimeResolutionMode::System
    ) {
        if let Ok(path_var) = std::env::var("PATH") {
            for dir in std::env::split_paths(&path_var) {
                let candidate = dir.join(exe_name);
                if candidate.is_file() {
                    return Some((candidate, "System".into()));
                }
            }
        }
    }
    None
}

/// Locates the best installed `onnxruntime` dynamic library respecting `mode` and GPU preference.
pub fn find_managed_onnx_dylib(
    runtimes_dir: &Path,
    mode: RuntimeResolutionMode,
    prefer_gpu: bool,
) -> Option<(PathBuf, String)> {
    let order = if prefer_gpu {
        [RuntimePackId::OnnxGpu, RuntimePackId::OnnxCpu]
    } else {
        [RuntimePackId::OnnxCpu, RuntimePackId::OnnxGpu]
    };

    if matches!(
        mode,
        RuntimeResolutionMode::AppOnly | RuntimeResolutionMode::Auto
    ) {
        for pid in order {
            let dir = pack_dir(runtimes_dir, pid);
            if let Some(marker) = read_marker(&dir) {
                let p = dir.join(&marker.primary_file);
                if p.is_file() {
                    return Some((p, pid.device_label().into()));
                }
            } else if let Some(p) = find_primary_file_in_dir(&dir, pid, 3) {
                return Some((p, pid.device_label().into()));
            }
        }
        // Legacy flat folder fallback: `{runtimes_dir}/onnx/`
        if let Some(p) =
            find_primary_file_in_dir(&runtimes_dir.join("onnx"), RuntimePackId::OnnxCpu, 2)
        {
            return Some((p, "Local".into()));
        }
    }

    if matches!(
        mode,
        RuntimeResolutionMode::Auto | RuntimeResolutionMode::System
    ) {
        if let Some(p) = find_in_system_path(RuntimePackId::OnnxCpu) {
            return Some((p, "System".into()));
        }
    }

    None
}

/// Pure asset matcher selecting the right official GitHub release archive for OS/CPU architecture.
pub fn select_release_asset_for_platform(
    pack_id: RuntimePackId,
    assets: &[GitHubAsset],
    os: &str,
    arch: &str,
) -> Option<(String, String, u64)> {
    let matches_all = |name: &str, needles: &[&str]| -> bool {
        let lower = name.to_lowercase();
        needles.iter().all(|n| lower.contains(n))
    };

    let found = match (pack_id, os, arch) {
        (RuntimePackId::SherpaCpu, _, _) => {
            let suffix = match (os, arch) {
                ("windows", "x86_64") => "-win-x64-shared-MD-Release-no-tts.tar.bz2",
                ("windows", "aarch64") => "-win-arm64-shared-MD-Release-no-tts.tar.bz2",
                ("linux", "x86_64") => "-linux-x64-shared-no-tts.tar.bz2",
                ("linux", "aarch64") => "-linux-aarch64-shared-cpu.tar.bz2",
                ("macos", "aarch64") => "-osx-arm64-shared-no-tts.tar.bz2",
                ("macos", "x86_64") => "-osx-x64-shared-no-tts.tar.bz2",
                _ => return None,
            };
            assets.iter().find(|a| {
                a.name
                    .strip_prefix("sherpa-onnx-v")
                    .and_then(|n| n.strip_suffix(suffix))
                    .is_some_and(|v| v.bytes().all(|b| b.is_ascii_digit() || b == b'.'))
            })
        }
        (
            RuntimePackId::SherpaCuda12 | RuntimePackId::SherpaCuda13,
            "windows" | "linux",
            "x86_64",
        ) => {
            let cuda = if pack_id == RuntimePackId::SherpaCuda12 {
                "-cuda-12.x-cudnn-9.x-"
            } else {
                "-cuda-13.x-cudnn-9.x-"
            };
            let suffix = if os == "windows" {
                "-win-x64-cuda.tar.bz2"
            } else {
                "-linux-x64-gpu.tar.bz2"
            };
            assets.iter().find(|a| {
                a.name.starts_with("sherpa-onnx-v")
                    && a.name.contains(cuda)
                    && a.name.ends_with(suffix)
            })
        }
        (RuntimePackId::PocketTts, _, _) => {
            let suffix = match (os, arch) {
                ("windows", "x86_64") => "pc-windows-msvc.zip",
                ("linux", "x86_64" | "aarch64") => "unknown-linux-gnu.tar.gz",
                ("macos", "x86_64" | "aarch64") => "apple-darwin.tar.gz",
                _ => return None,
            };
            let target = format!("-{arch}-{suffix}");
            assets
                .iter()
                .find(|a| a.name.starts_with("pocket-tts-") && a.name.ends_with(&target))
        }
        (RuntimePackId::Speech(RustEngine::Kyutai), _, _) => return None,
        (RuntimePackId::Speech(RustEngine::Trit), _, _) => {
            let ext = if os == "windows" { "zip" } else { "tar.gz" };
            let suffix = format!("-{arch}-{os}.{ext}");
            assets
                .iter()
                .find(|a| a.name.starts_with("trit-v") && a.name.ends_with(&suffix))
        }
        (RuntimePackId::Speech(RustEngine::Qwen), _, _) => {
            let suffix = match (os, arch) {
                ("linux", "x86_64") => "-x86_64-unknown-linux-gnu.tar.gz",
                ("macos", "aarch64") => "-aarch64-apple-darwin.tar.gz",
                _ => return None,
            };
            assets
                .iter()
                .find(|a| a.name.starts_with("qwen-asr-") && a.name.ends_with(suffix))
        }
        (RuntimePackId::WhisperCpu, "windows", "x86_64") => assets.iter().find(|a| {
            let l = a.name.to_lowercase();
            l == "whisper-bin-x64.zip"
                || (l.starts_with("whisper-bin-")
                    && l.ends_with("x64.zip")
                    && !l.contains("cublas")
                    && !l.contains("cuda")
                    && !l.contains("vulkan")
                    && !l.contains("ubuntu")
                    && !l.contains("blas"))
        }),
        (RuntimePackId::WhisperCpu, "windows", "aarch64") => assets.iter().find(|a| {
            let l = a.name.to_lowercase();
            matches_all(&l, &["whisper-bin-win-cpu-arm64", ".zip"])
        }),
        (RuntimePackId::WhisperCpu, "linux", "x86_64") => assets.iter().find(|a| {
            let l = a.name.to_lowercase();
            matches_all(&l, &["whisper-bin-ubuntu-x64", ".tar.gz"])
        }),
        (RuntimePackId::WhisperCpu, "linux", "aarch64") => assets.iter().find(|a| {
            let l = a.name.to_lowercase();
            matches_all(&l, &["whisper-bin-ubuntu-arm64", ".tar.gz"])
        }),
        (RuntimePackId::WhisperCuda, "windows", "x86_64") => assets
            .iter()
            .find(|a| {
                matches_all(&a.name, &["cuda", "12", "x64", ".zip"])
                    || matches_all(&a.name, &["cublas", "12", "x64", ".zip"])
            })
            .or_else(|| {
                assets.iter().find(|a| {
                    matches_all(&a.name, &["cuda", "x64", ".zip"])
                        || matches_all(&a.name, &["cublas", "x64", ".zip"])
                })
            }),
        (RuntimePackId::WhisperCuda, "windows", "aarch64") => assets
            .iter()
            .find(|a| matches_all(&a.name, &["cuda", "arm64", ".zip"])),
        (RuntimePackId::WhisperVulkan, "windows", "x86_64") => assets.iter().find(|a| {
            matches_all(&a.name, &["vulkan", "x64", ".zip"])
                || matches_all(&a.name, &["vulkan", "win", ".zip"])
        }),
        (RuntimePackId::OnnxCpu, "windows", "x86_64") => assets.iter().find(|a| {
            let l = a.name.to_lowercase();
            l.starts_with("onnxruntime-win-x64-") && !l.contains("-gpu") && l.ends_with(".zip")
        }),
        (RuntimePackId::OnnxCpu, "windows", "aarch64") => assets.iter().find(|a| {
            let l = a.name.to_lowercase();
            l.starts_with("onnxruntime-win-arm64-") && !l.contains("-gpu") && l.ends_with(".zip")
        }),
        (RuntimePackId::OnnxGpu, "windows", "x86_64") => assets
            .iter()
            .find(|a| {
                let l = a.name.to_lowercase();
                l.starts_with("onnxruntime-win-x64-gpu_cuda12-") && l.ends_with(".zip")
            })
            .or_else(|| {
                assets.iter().find(|a| {
                    let l = a.name.to_lowercase();
                    l.starts_with("onnxruntime-win-x64-gpu") && l.ends_with(".zip")
                })
            }),
        (RuntimePackId::OnnxCpu, "linux", "x86_64") => assets.iter().find(|a| {
            let l = a.name.to_lowercase();
            l.starts_with("onnxruntime-linux-x64-")
                && !l.contains("-gpu")
                && (l.ends_with(".tgz") || l.ends_with(".tar.gz"))
        }),
        (RuntimePackId::OnnxGpu, "linux", "x86_64") => assets
            .iter()
            .find(|a| {
                let l = a.name.to_lowercase();
                l.starts_with("onnxruntime-linux-x64-gpu_cuda12-")
                    && (l.ends_with(".tgz") || l.ends_with(".tar.gz"))
            })
            .or_else(|| {
                assets.iter().find(|a| {
                    let l = a.name.to_lowercase();
                    l.starts_with("onnxruntime-linux-x64-gpu")
                        && (l.ends_with(".tgz") || l.ends_with(".tar.gz"))
                })
            }),
        (RuntimePackId::OnnxCpu, "linux", "aarch64") => assets.iter().find(|a| {
            let l = a.name.to_lowercase();
            l.starts_with("onnxruntime-linux-aarch64-")
                && !l.contains("-gpu")
                && (l.ends_with(".tgz") || l.ends_with(".tar.gz"))
        }),
        (RuntimePackId::OnnxCpu | RuntimePackId::OnnxGpu, "macos", "aarch64") => {
            assets.iter().find(|a| {
                let l = a.name.to_lowercase();
                l.starts_with("onnxruntime-osx-arm64-")
                    && (l.ends_with(".tgz") || l.ends_with(".tar.gz"))
            })
        }
        (RuntimePackId::OnnxCpu | RuntimePackId::OnnxGpu, "macos", "x86_64") => {
            assets.iter().find(|a| {
                let l = a.name.to_lowercase();
                l.starts_with("onnxruntime-osx-x86_64-")
                    && (l.ends_with(".tgz") || l.ends_with(".tar.gz"))
            })
        }
        _ => None,
    };

    found.map(|a| (a.name.clone(), a.browser_download_url.clone(), a.size))
}

/// Scans recent GitHub releases (newest first) skipping draft/empty/plugin-EP tags until a
/// matching prebuilt archive for `(pack_id, os, arch)` is found.
pub fn pick_latest_release_with_asset(
    pack_id: RuntimePackId,
    releases: &[GitHubRelease],
    os: &str,
    arch: &str,
) -> Option<(String, String, String, u64)> {
    for rel in releases {
        if rel.draft || rel.assets.is_empty() {
            continue;
        }
        let tag_lower = rel.tag_name.to_lowercase();
        if pack_id.backend() == "sherpa" && !tag_lower.starts_with('v') {
            continue;
        }
        if pack_id.backend() == "onnx" && tag_lower.starts_with("plugin-ep-") {
            continue;
        }
        if let Some((name, url, sz)) =
            select_release_asset_for_platform(pack_id, &rel.assets, os, arch)
        {
            return Some((rel.tag_name.clone(), name, url, sz));
        }
    }
    None
}

fn safe_join(dest_root: &Path, entry_path: &Path) -> Result<PathBuf, String> {
    let mut clean = PathBuf::new();
    for comp in entry_path.components() {
        match comp {
            Component::Normal(c) => clean.push(c),
            Component::CurDir => {}
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => {
                return Err(format!(
                    "Blocked unsafe archive path: {}",
                    entry_path.display()
                ));
            }
        }
    }
    Ok(dest_root.join(clean))
}

/// Count bytes while the decoder is working, even for a single large library.
/// Emit at most one update per percentage point, independent of read buffer size.
pub(crate) struct Extraction<'a> {
    cancel: &'a CancellationToken,
    report: &'a dyn Fn(u64, u64),
    total: u64,
    done: u64,
    percent: u64,
}

impl<'a> Extraction<'a> {
    pub(crate) fn new(
        total: u64,
        cancel: &'a CancellationToken,
        report: &'a dyn Fn(u64, u64),
    ) -> Self {
        report(0, total);
        Self {
            cancel,
            report,
            total,
            done: 0,
            percent: 0,
        }
    }

    pub(crate) fn track<'m, R: io::Read + 'm>(&'m mut self, reader: R) -> impl io::Read + 'm {
        struct Tracked<'m, 'a, R> {
            meter: &'m mut Extraction<'a>,
            reader: R,
        }
        impl<R: io::Read> io::Read for Tracked<'_, '_, R> {
            fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
                let m = &mut self.meter;
                if m.cancel.is_cancelled() {
                    return Err(io::Error::other("Cancelled"));
                }
                let n = self.reader.read(buf)?;
                m.done = m.done.saturating_add(n as u64);
                let percent = m.done.saturating_mul(100) / m.total.max(1);
                if percent > m.percent && percent < 100 {
                    m.percent = percent;
                    (m.report)(m.done, m.total);
                }
                Ok(n)
            }
        }
        Tracked {
            meter: self,
            reader,
        }
    }

    pub(crate) fn finish(self) {
        (self.report)(self.total, self.total);
    }
}

fn extract_zip_archive(
    archive_path: &Path,
    dest_dir: &Path,
    cancel: &CancellationToken,
    report: &dyn Fn(u64, u64),
) -> Result<(), String> {
    let file = std::fs::File::open(archive_path)
        .map_err(|e| format!("Failed to open zip archive: {e}"))?;
    let mut zip = zip::ZipArchive::new(file).map_err(|e| format!("Invalid zip archive: {e}"))?;
    let mut total = 0u64;
    for i in 0..zip.len() {
        if cancel.is_cancelled() {
            return Err("Cancelled".into());
        }
        let entry = zip
            .by_index_raw(i)
            .map_err(|e| format!("Invalid ZIP entry {i}: {e}"))?;
        if !entry.is_dir() && entry.enclosed_name().is_some() {
            total = total
                .checked_add(entry.size())
                .ok_or("Invalid archive size")?;
        }
    }
    let mut meter = Extraction::new(total, cancel, report);
    for i in 0..zip.len() {
        let mut entry = zip
            .by_index(i)
            .map_err(|e| format!("Failed to read zip entry {i}: {e}"))?;
        let Some(raw_name) = entry.enclosed_name().map(|p| p.to_path_buf()) else {
            continue;
        };
        let out_path = safe_join(dest_dir, &raw_name)?;
        if entry.is_dir() {
            std::fs::create_dir_all(&out_path)
                .map_err(|e| format!("Failed to create dir '{}': {e}", out_path.display()))?;
        } else {
            if let Some(parent) = out_path.parent() {
                std::fs::create_dir_all(parent)
                    .map_err(|e| format!("Failed to create dir '{}': {e}", parent.display()))?;
            }
            let mut out = std::fs::File::create(&out_path)
                .map_err(|e| format!("Failed to create file '{}': {e}", out_path.display()))?;
            io::copy(&mut meter.track(&mut entry), &mut out)
                .map_err(|e| format!("Failed to extract '{}': {e}", out_path.display()))?;
            #[cfg(unix)]
            if let Some(mode) = entry.unix_mode() {
                use std::os::unix::fs::PermissionsExt;
                let _ = std::fs::set_permissions(&out_path, std::fs::Permissions::from_mode(mode));
            }
        }
    }
    meter.finish();
    Ok(())
}

fn extract_tar_archive(
    archive_path: &Path,
    dest_dir: &Path,
    cancel: &CancellationToken,
    report: &dyn Fn(u64, u64),
) -> Result<(), String> {
    let file =
        std::fs::File::open(archive_path).map_err(|e| format!("Failed to open tarball: {e}"))?;
    // TAR has no directory of unpacked sizes. Track compressed input bytes in
    // one pass without decompressing the archive twice or losing Unix modes.
    let total = file.metadata().map_err(|err| err.to_string())?.len();
    let mut meter = Extraction::new(total, cancel, report);
    use std::io::BufRead;
    let mut reader = io::BufReader::new(meter.track(file));
    let dec: Box<dyn io::Read + '_> = if reader
        .fill_buf()
        .map_err(|e| e.to_string())?
        .starts_with(b"BZh")
    {
        Box::new(bzip2::read::BzDecoder::new(reader))
    } else {
        Box::new(GzDecoder::new(reader))
    };
    let mut archive = Archive::new(dec);
    let entries = archive
        .entries()
        .map_err(|e| format!("Failed to read tarball entries: {e}"))?;
    for entry_res in entries {
        let mut entry = entry_res.map_err(|e| format!("Tarball entry error: {e}"))?;
        let rel = entry
            .path()
            .map_err(|e| format!("Invalid tar entry path: {e}"))?
            .into_owned();
        let out_path = safe_join(dest_dir, &rel)?;
        if entry.header().entry_type().is_dir() {
            std::fs::create_dir_all(&out_path)
                .map_err(|e| format!("Failed to create dir '{}': {e}", out_path.display()))?;
        } else if entry.header().entry_type().is_file() {
            if let Some(parent) = out_path.parent() {
                std::fs::create_dir_all(parent)
                    .map_err(|e| format!("Failed to create dir '{}': {e}", parent.display()))?;
            }
            entry
                .unpack(&out_path)
                .map_err(|e| format!("Failed to unpack '{}': {e}", out_path.display()))?;
        }
    }
    drop(archive);
    meter.finish();
    Ok(())
}

#[cfg(unix)]
fn ensure_executable(path: &Path) {
    use std::os::unix::fs::PermissionsExt;
    if let Ok(meta) = std::fs::metadata(path) {
        let mut perms = meta.permissions();
        perms.set_mode(perms.mode() | 0o755);
        let _ = std::fs::set_permissions(path, perms);
    }
}

/// Copies a directory tree recursively (used by `import_runtime_folder`).
fn copy_dir_recursive(src: &Path, dst: &Path) -> Result<(), String> {
    std::fs::create_dir_all(dst)
        .map_err(|e| format!("Failed to create dir '{}': {e}", dst.display()))?;
    for entry in std::fs::read_dir(src)
        .map_err(|e| format!("Failed to read folder '{}': {e}", src.display()))?
    {
        let entry = entry.map_err(|e| format!("Directory entry error: {e}"))?;
        let sp = entry.path();
        let dp = dst.join(entry.file_name());
        if entry.file_type().map_err(|e| e.to_string())?.is_symlink() {
            return Err("Import an unpacked folder without symbolic links.".into());
        }
        if sp.is_dir() {
            copy_dir_recursive(&sp, &dp)?;
        } else if sp.is_file() {
            std::fs::copy(&sp, &dp).map_err(|e| {
                format!(
                    "Failed to copy '{}' -> '{}': {e}",
                    sp.display(),
                    dp.display()
                )
            })?;
        }
    }
    Ok(())
}

/// Accept a trusted local ZIP or a standalone executable.
pub fn import_speech_file(
    engine: RustEngine,
    root: &Path,
    source: &Path,
) -> Result<RuntimeMarker, String> {
    import_speech_file_with_progress(engine, root, source, &CancellationToken::new(), |_| {})
}

pub fn import_speech_file_with_progress(
    engine: RustEngine,
    root: &Path,
    source: &Path,
    cancel: &CancellationToken,
    progress: impl Fn(RuntimeInstallProgress),
) -> Result<RuntimeMarker, String> {
    if source
        .extension()
        .is_none_or(|ext| !ext.eq_ignore_ascii_case("zip"))
    {
        return install_speech_binary(engine, root, source, "local-import", "local");
    }
    let temp = root.join(".tmp").join(format!("import-{}", Uuid::new_v4()));
    std::fs::create_dir_all(&temp).map_err(|e| e.to_string())?;
    let started = Instant::now();
    let name = source.file_name().and_then(|n| n.to_str()).unwrap_or("ZIP");
    let result = extract_zip_archive(source, &temp, cancel, &|done, total| {
        progress(RuntimeInstallProgress::extracting(
            engine.binary(),
            name,
            done,
            total,
            started.elapsed(),
        ));
    })
    .and_then(|_| {
        if cancel.is_cancelled() {
            return Err("Cancelled".into());
        }
        let primary = find_primary_file_in_dir(&temp, RuntimePackId::Speech(engine), 3)
            .ok_or_else(|| format!("The archive does not contain {}", engine.binary()))?;
        install_speech_binary(engine, root, &primary, "local-import", "local-archive")
    });
    let _ = std::fs::remove_dir_all(temp);
    result
}

/// Stage the complete pack before replacing the active directory. A failed update
/// must leave an existing working engine intact.
pub fn install_speech_binary(
    engine: RustEngine,
    root: &Path,
    source: &Path,
    version: &str,
    origin: &str,
) -> Result<RuntimeMarker, String> {
    use std::fs;
    if engine == RustEngine::Kyutai {
        return Err("Kyutai ships with Speech Translate and cannot be imported.".into());
    }
    let id = RuntimePackId::Speech(engine);
    let name = crate::rust_asr::binary_name(engine);
    if source.file_name() != Some(std::ffi::OsStr::new(&name))
        || !source.metadata().is_ok_and(|m| m.is_file() && m.len() > 0)
    {
        return Err(format!("Select a valid {name} executable."));
    }
    let dest = pack_dir(root, id);
    let tmp = root.join(".tmp");
    let stage = tmp.join(format!("pack-{}", Uuid::new_v4()));
    let backup = tmp.join(format!("old-{}", Uuid::new_v4()));
    let install = || -> Result<RuntimeMarker, String> {
        fs::create_dir_all(&stage).map_err(|e| e.to_string())?;
        let binary = stage.join(&name);
        // Only copy neighboring files from our own extracted archives.
        if source.starts_with(&tmp) && (origin == "local-archive" || origin.starts_with("https://"))
        {
            copy_dir_recursive(source.parent().ok_or("Missing archive folder")?, &stage)?;
        } else {
            fs::copy(source, &binary).map_err(|e| e.to_string())?;
        }
        #[cfg(unix)]
        ensure_executable(&binary);
        let marker = RuntimeMarker {
            pack_id: id.as_str().into(),
            version: version.into(),
            backend: id.backend().into(),
            device: version
                .strip_suffix(" build")
                .unwrap_or_else(|| id.device_label())
                .into(),
            installed_at: Utc::now().to_rfc3339(),
            source_url: origin.into(),
            primary_file: name.clone(),
            files: collect_relative_files(&stage, 128),
            size_bytes: dir_total_size_bytes(&stage),
        };
        write_marker(&stage, &marker)?;
        fs::create_dir_all(root.join("rust-asr")).map_err(|e| e.to_string())?;
        if dest.exists() {
            fs::rename(&dest, &backup).map_err(|e| {
                format!(
                    "Cannot update {}. Stop active jobs and retry. {e}",
                    engine.label()
                )
            })?;
        }
        if let Err(err) = fs::rename(&stage, &dest) {
            if backup.exists() {
                fs::rename(&backup, &dest)
                    .map_err(|e| format!("Restore {} manually. {e}", backup.display()))?;
            }
            return Err(err.to_string());
        }
        if backup.exists() {
            let _ = fs::remove_dir_all(&backup);
        }
        Ok(marker)
    };
    let result = install();
    if stage.exists() {
        let _ = fs::remove_dir_all(&stage);
    }
    result
}

/// Imports an already-downloaded/unpacked local folder into `{runtimes_dir}/{pack_subdir}` and writes `st-runtime.json`.
pub fn import_runtime_folder(
    pack_id: RuntimePackId,
    runtimes_dir: &Path,
    source_folder: &Path,
) -> Result<RuntimeMarker, String> {
    install_folder(
        pack_id,
        runtimes_dir,
        source_folder,
        "local-import",
        &source_folder.display().to_string(),
    )
}

pub(crate) fn install_folder(
    pack_id: RuntimePackId,
    runtimes_dir: &Path,
    source_folder: &Path,
    version: &str,
    origin: &str,
) -> Result<RuntimeMarker, String> {
    if !source_folder.is_dir() {
        return Err(format!(
            "Selected path is not a folder: {}",
            source_folder.display()
        ));
    }
    if let RuntimePackId::Speech(engine) = pack_id {
        let src = source_folder.join(crate::rust_asr::binary_name(engine));
        return install_speech_binary(engine, runtimes_dir, &src, "local-import", "local");
    }
    if find_primary_file_in_dir(source_folder, pack_id, 3).is_none() {
        let expected = match pack_id.backend() {
            "pocket-tts" => "pocket-tts executable",
            "whisper" => "whisper-cli executable",
            _ => "onnxruntime shared library (.dll / .so / .dylib)",
        };
        return Err(format!(
            "Could not find a {expected} inside '{}'.",
            source_folder.display()
        ));
    }

    use std::fs;
    fs::create_dir_all(runtimes_dir).map_err(|e| e.to_string())?;
    let root = fs::canonicalize(runtimes_dir).map_err(|e| e.to_string())?;
    let source = fs::canonicalize(source_folder).map_err(|e| e.to_string())?;
    let dest = pack_dir(&root, pack_id);
    if root.starts_with(&source) || source.starts_with(&dest) || dest.starts_with(&source) {
        return Err("Select a separate source folder outside the installed runtime.".into());
    }
    let stage = root.join(".tmp").join(format!("import-{}", Uuid::new_v4()));
    let result = copy_dir_recursive(&source, &stage)
        .and_then(|_| commit_runtime(pack_id, &stage, &dest, version, origin));
    if result.is_err() {
        let _ = fs::remove_dir_all(&stage);
    }
    result
}

// Validate the staged tree and write its marker before replacing the working copy.
fn commit_runtime(
    pack_id: RuntimePackId,
    stage: &Path,
    target: &Path,
    version: &str,
    origin: &str,
) -> Result<RuntimeMarker, String> {
    use std::fs;
    let primary_abs = find_primary_file_in_dir(stage, pack_id, 4)
        .ok_or_else(|| "Primary runtime file missing after import.".to_string())?;
    #[cfg(unix)]
    if matches!(pack_id.backend(), "whisper" | "pocket-tts" | "sherpa") {
        ensure_executable(&primary_abs);
    }

    let rel_primary = primary_abs
        .strip_prefix(stage)
        .map(|p| p.to_string_lossy().replace('\\', "/"))
        .unwrap_or_else(|_| {
            primary_abs
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_default()
        });
    let marker = RuntimeMarker {
        pack_id: pack_id.as_str().into(),
        version: version.into(),
        backend: pack_id.backend().into(),
        device: pack_id.device_label().into(),
        installed_at: Utc::now().to_rfc3339(),
        source_url: origin.into(),
        primary_file: rel_primary,
        files: collect_relative_files(stage, 128),
        size_bytes: dir_total_size_bytes(stage),
    };
    write_marker(stage, &marker)?;
    fs::create_dir_all(target.parent().ok_or("Invalid runtime path")?)
        .map_err(|e| e.to_string())?;
    let backup = stage.with_file_name(format!("previous-{}", Uuid::new_v4()));
    let replacing = target.exists();
    if replacing {
        fs::rename(target, &backup).map_err(|e| format!("Stop active jobs and retry. {e}"))?;
    }
    if let Err(err) = fs::rename(stage, target) {
        if replacing {
            fs::rename(&backup, target)
                .map_err(|e| format!("Restore {} manually. {e}", backup.display()))?;
        }
        return Err(err.to_string());
    }
    if replacing {
        let _ = fs::remove_dir_all(backup);
    }
    Ok(marker)
}

/// Safely removes an installed managed runtime pack directory and returns freed bytes.
pub fn uninstall_runtime_pack(pack_id: RuntimePackId, runtimes_dir: &Path) -> Result<u64, String> {
    let target = pack_dir(runtimes_dir, pack_id);
    if !target.exists() {
        return Ok(0);
    }
    if !target.starts_with(runtimes_dir) {
        return Err("Refusing to remove path outside configured runtimes directory.".into());
    }
    let freed = dir_total_size_bytes(&target);
    std::fs::remove_dir_all(&target)
        .map_err(|e| format!("Failed to remove '{}': {e}", target.display()))?;
    Ok(freed)
}

/// Downloads, extracts, verifies, and registers a managed runtime pack asynchronously.
pub async fn install_runtime_pack(
    pack_id: RuntimePackId,
    runtimes_dir: PathBuf,
    custom_url: Option<String>,
    proxy_url: Option<String>,
    cancel: CancellationToken,
    tx: mpsc::UnboundedSender<RuntimeInstallEvent>,
) -> Result<RuntimeMarker, String> {
    install_runtime_pack_version(
        pack_id,
        runtimes_dir,
        custom_url,
        proxy_url,
        cancel,
        tx,
        None,
    )
    .await
}

pub(crate) fn release_client(proxy_url: Option<String>) -> Result<reqwest::Client, String> {
    let mut client_builder = reqwest::Client::builder()
        .user_agent("SpeechTranslate-v2/2.0")
        .connect_timeout(Duration::from_secs(20));
    if let Some(p) = proxy_url
        .as_deref()
        .map(str::trim)
        .filter(|p| !p.is_empty())
    {
        let proxy = reqwest::Proxy::all(p).map_err(|_| "Invalid proxy URL".to_string())?;
        client_builder = client_builder.proxy(proxy);
    }
    let client = client_builder
        .build()
        .map_err(|e| format!("HTTP client error: {e}"))?;

    Ok(client)
}

// GitHub's shared, unauthenticated REST quota can run out independently of
// the public release pages. Only accept paths in this upstream repository.
fn release_tags(html: &str, repo: &str) -> Vec<String> {
    let prefix = format!(r#"src="https://github.com/{repo}/releases/expanded_assets/"#);
    html.split(&prefix)
        .skip(1)
        .filter_map(|part| part.split_once('"').map(|pair| pair.0))
        .filter(|tag| safe_release_component(tag))
        .take(10)
        .map(str::to_owned)
        .collect()
}

fn safe_release_component(value: &str) -> bool {
    !matches!(value, "" | "." | "..")
        && value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._-+".contains(&b))
}

fn page_release(repo: &str, tag: &str, html: &str) -> GitHubRelease {
    let path = format!("/{repo}/releases/download/{tag}/");
    let assets = html
        .split("</li>")
        .filter_map(|row| {
            let (_, link) = row.split_once(&format!(r#"href="{path}"#))?;
            let (name, rest) = link.split_once('"')?;
            if !safe_release_component(name) {
                return None;
            }
            let digest = rest.split_once("sha256:").and_then(|(_, value)| {
                let hash = value.get(..64)?;
                hash.bytes()
                    .all(|b| b.is_ascii_hexdigit())
                    .then(|| format!("sha256:{hash}"))
            });
            Some(GitHubAsset {
                name: name.into(),
                browser_download_url: format!("https://github.com{path}{name}"),
                digest,
                size: 0,
            })
        })
        .collect();
    GitHubRelease {
        tag_name: tag.into(),
        draft: false,
        assets,
    }
}

async fn release_html(client: &reqwest::Client, url: &str) -> Result<String, String> {
    client
        .get(url)
        .timeout(Duration::from_secs(12))
        .send()
        .await
        .and_then(reqwest::Response::error_for_status)
        .map_err(|e| format!("GitHub release page unavailable: {}", e.without_url()))?
        .text()
        .await
        .map_err(|_| "Could not read GitHub release page".to_owned())
}

async fn public_releases(
    client: &reqwest::Client,
    pack: RuntimePackId,
) -> Result<Vec<GitHubRelease>, String> {
    let repo = pack.release_repo();
    let page = pack.release_page_url();
    let html = release_html(client, page).await?;
    let tags = release_tags(&html, repo);
    if tags.is_empty() {
        return Err(format!("No release listings found for {repo}"));
    }
    // Keep newest-first ordering even when an older asset list arrives first.
    let mut requests = futures::stream::iter(tags)
        .map(|tag| async move {
            let html = release_html(client, &format!("{page}/expanded_assets/{tag}")).await?;
            Ok::<_, String>(page_release(repo, &tag, &html))
        })
        .buffered(3);
    let mut releases = Vec::new();
    while let Some(result) = requests.next().await {
        releases.push(result?);
    }
    Ok(releases)
}

async fn query_releases(
    client: &reqwest::Client,
    pack_id: RuntimePackId,
) -> Result<Vec<GitHubRelease>, String> {
    let api_url = format!(
        "https://api.github.com/repos/{}/releases?per_page={}",
        pack_id.release_repo(),
        if pack_id.backend() == "sherpa" {
            10
        } else {
            100
        }
    );

    let resp = client
        .get(&api_url)
        .timeout(Duration::from_secs(30))
        .send()
        .await
        .map_err(|e| format!("Failed to query GitHub Releases: {e}"))?;
    if matches!(resp.status().as_u16(), 403 | 429) {
        return public_releases(client, pack_id).await;
    }
    if !resp.status().is_success() {
        return Err(format!(
            "GitHub Releases API returned HTTP {} for {}",
            resp.status(),
            pack_id.release_repo()
        ));
    }
    let releases: Vec<GitHubRelease> = resp
        .json()
        .await
        .map_err(|e| format!("Failed to parse GitHub releases JSON: {e}"))?;
    Ok(releases)
}

// Both the picker and installer use the same platform, archive and digest requirements.
fn compatible_releases(
    pack: RuntimePackId,
    releases: &[GitHubRelease],
    os: &str,
    arch: &str,
) -> Vec<(String, String, String, u64)> {
    releases
        .iter()
        .filter_map(|rel| {
            let item = pick_latest_release_with_asset(pack, std::slice::from_ref(rel), os, arch)?;
            if (matches!(pack, RuntimePackId::Speech(_) | RuntimePackId::PocketTts)
                || pack.backend() == "sherpa")
                && !rel.assets.iter().any(|a| {
                    a.browser_download_url == item.2
                        && a.digest
                            .as_deref()
                            .and_then(|d| d.strip_prefix("sha256:"))
                            .is_some_and(|hash| {
                                hash.len() == 64 && hash.bytes().all(|c| c.is_ascii_hexdigit())
                            })
                })
            {
                return None;
            }
            Some(item)
        })
        .collect()
}

fn select_version<'a>(
    items: &'a [(String, String, String, u64)],
    version: Option<&str>,
) -> Option<&'a (String, String, String, u64)> {
    items
        .iter()
        .find(|(tag, ..)| version.is_none_or(|wanted| wanted == tag))
}

pub async fn runtime_versions(
    pack: RuntimePackId,
    proxy_url: Option<String>,
) -> Result<Vec<(String, String)>, String> {
    let releases = query_releases(&release_client(proxy_url)?, pack).await?;
    Ok(compatible_releases(
        pack,
        &releases,
        std::env::consts::OS,
        std::env::consts::ARCH,
    )
    .into_iter()
    .map(|(tag, name, _, _)| (tag, name))
    .collect())
}

pub fn runtime_archive_url(input: &str) -> Result<reqwest::Url, String> {
    let url = reqwest::Url::parse(input.trim()).map_err(|_| "Enter an HTTPS archive URL.")?;
    if url.scheme() != "https"
        || url.host_str().is_none()
        || !url.username().is_empty()
        || url.password().is_some()
    {
        return Err("Use HTTPS without embedded credentials.".into());
    }
    let file = url.path().to_ascii_lowercase();
    if ![".zip", ".tar.gz", ".tgz", ".tar.bz2"]
        .iter()
        .any(|ext| file.ends_with(ext))
    {
        return Err("Use a direct .zip, .tar.bz2, .tar.gz or .tgz download link.".into());
    }
    Ok(url)
}

pub async fn install_runtime_pack_version(
    pack_id: RuntimePackId,
    runtimes_dir: PathBuf,
    custom_url: Option<String>,
    proxy_url: Option<String>,
    cancel: CancellationToken,
    tx: mpsc::UnboundedSender<RuntimeInstallEvent>,
    version: Option<String>,
) -> Result<RuntimeMarker, String> {
    let emit_log = |msg: String| {
        let _ = tx.send(RuntimeInstallEvent::Log(msg));
    };

    let client = release_client(proxy_url)?;
    if custom_url.is_some() && version.is_some() {
        return Err("Choose either a custom archive or a release version.".into());
    }
    let mut expected_digest = None;
    let (asset_name, download_url, version_tag, expected_size) = if let Some(url) =
        custom_url.filter(|u| !u.trim().is_empty())
    {
        let url = runtime_archive_url(&url)?;
        let fname = url.path().rsplit('/').next().unwrap_or_default().to_owned();
        emit_log(format!(
            "Importing archive from {}",
            url.origin().ascii_serialization()
        ));
        (fname, url.to_string(), "custom".to_string(), None)
    } else {
        emit_log(format!(
            "Checking releases from {}...",
            pack_id.release_repo()
        ));
        let releases = tokio::select! {
            _ = cancel.cancelled() => return Err("Cancelled".into()),
            result = query_releases(&client,pack_id) => result?,
        };
        let os = std::env::consts::OS;
        let arch = std::env::consts::ARCH;
        let candidates = compatible_releases(pack_id, &releases, os, arch);
        let Some((tag, name, url, sz)) = select_version(&candidates, version.as_deref()).cloned()
        else {
            if let Some(wanted) = version {
                return Err(format!(
                    "Release {wanted} is unavailable for {os}/{arch}. Select a different version."
                ));
            }
            return Err(format!(
                "No prebuilt {} archive found in recent {} releases for {}/{}. Use 'Import...' with a local folder or switch Runtime Resolution Mode to 'Auto (App then System)'.",
                pack_id.display_name(),
                pack_id.release_repo(),
                os,
                arch
            ));
        };
        if matches!(pack_id, RuntimePackId::Speech(_) | RuntimePackId::PocketTts)
            || pack_id.backend() == "sherpa"
        {
            let digest = releases
                .iter()
                .flat_map(|r| &r.assets)
                .find(|asset| asset.browser_download_url == url)
                .and_then(|a| a.digest.as_deref())
                .and_then(|d| d.strip_prefix("sha256:"))
                .ok_or("Release asset has no SHA-256 digest. Import a verified local copy.")?;
            expected_digest = Some(digest.to_owned());
        }
        emit_log(format!(
            "Selected release asset {} ({}, {:.1} MB).",
            name,
            tag,
            sz as f64 / (1024.0 * 1024.0)
        ));
        (name, url, tag, if sz > 0 { Some(sz) } else { None })
    };

    if cancel.is_cancelled() {
        let _ = tx.send(RuntimeInstallEvent::Cancelled);
        return Err("Cancelled".into());
    }

    let tmp_dir = runtimes_dir.join(".tmp");
    std::fs::create_dir_all(&tmp_dir)
        .map_err(|e| format!("Failed to create temp dir '{}': {e}", tmp_dir.display()))?;
    let archive_path = tmp_dir.join(format!("{}-{}", pack_id.as_str(), Uuid::new_v4()));
    let resp = tokio::select! {
        _ = cancel.cancelled() => return Err("Cancelled".into()),
        res = client.get(&download_url).send() => res.map_err(|e| format!("Download request failed: {}",e.without_url()))?,
    };
    if version_tag == "custom" && resp.url().scheme() != "https" {
        return Err("Archive redirected to an insecure URL.".into());
    }
    let origin = if version_tag == "custom" {
        runtime_archive_url(&download_url)?
            .origin()
            .ascii_serialization()
    } else {
        download_url.clone()
    };
    if !resp.status().is_success() {
        return Err(format!("Download failed with HTTP {}", resp.status()));
    }
    let total_bytes = resp.content_length().or(expected_size);
    let mut out_file = tokio::fs::File::create(&archive_path)
        .await
        .map_err(|e| format!("Failed to create temp archive: {e}"))?;

    use sha2::{Digest, Sha256};
    let mut digest = Sha256::new();
    let mut stream = resp.bytes_stream();
    let mut downloaded: u64 = 0;
    let started = Instant::now();
    let mut last_emit = Instant::now() - Duration::from_secs(1);

    let _ = tx.send(RuntimeInstallEvent::Progress(RuntimeInstallProgress {
        pack_id: pack_id.as_str().into(),
        filename: asset_name.clone(),
        phase: RuntimeInstallPhase::Downloading,
        processed_bytes: 0,
        total_bytes,
        speed_bps: 0,
        elapsed_secs: 0,
        eta_secs: None,
    }));

    while let Some(chunk_res) = stream.next().await {
        if cancel.is_cancelled() {
            drop(out_file);
            let _ = std::fs::remove_file(&archive_path);
            emit_log("Runtime download cancelled.".into());
            let _ = tx.send(RuntimeInstallEvent::Cancelled);
            return Err("Cancelled".into());
        }
        let chunk = chunk_res.map_err(|e| {
            let _ = std::fs::remove_file(&archive_path);
            format!("Download stream error: {}", e.without_url())
        })?;
        if expected_digest.is_some() {
            digest.update(&chunk);
        }
        out_file.write_all(&chunk).await.map_err(|e| {
            let _ = std::fs::remove_file(&archive_path);
            format!("Disk write error: {e}")
        })?;
        downloaded = downloaded.saturating_add(chunk.len() as u64);
        if last_emit.elapsed() >= Duration::from_millis(120) {
            let elapsed = started.elapsed();
            let secs = elapsed.as_secs_f64().max(0.05);
            let speed_bps = (downloaded as f64 / secs) as u64;
            let eta_secs = total_bytes.and_then(|tot| {
                if speed_bps > 0 && tot > downloaded {
                    Some((tot - downloaded) / speed_bps)
                } else {
                    None
                }
            });
            let _ = tx.send(RuntimeInstallEvent::Progress(RuntimeInstallProgress {
                pack_id: pack_id.as_str().into(),
                filename: asset_name.clone(),
                phase: RuntimeInstallPhase::Downloading,
                processed_bytes: downloaded,
                total_bytes,
                speed_bps,
                elapsed_secs: elapsed.as_secs(),
                eta_secs,
            }));
            last_emit = Instant::now();
        }
    }
    out_file
        .flush()
        .await
        .map_err(|e| format!("Failed to flush archive: {e}"))?;
    drop(out_file);

    if expected_digest
        .is_some_and(|hash| !hash.eq_ignore_ascii_case(&hex::encode(digest.finalize())))
    {
        let _ = std::fs::remove_file(&archive_path);
        return Err("Runtime download failed SHA-256 verification.".into());
    }
    emit_log(format!(
        "Downloaded {:.1} MB. Extracting archive...",
        downloaded as f64 / (1024.0 * 1024.0)
    ));

    let dest = pack_dir(&runtimes_dir, pack_id);
    let staging = tmp_dir.join(format!("extract-{}", Uuid::new_v4()));
    let arch_clone = archive_path.clone();
    let stage_clone = staging.clone();
    let lower_name = asset_name.to_lowercase();

    let extract_tx = tx.clone();
    let extract_cancel = cancel.clone();
    let extract_res = tokio::task::spawn_blocking(move || -> Result<(), String> {
        let started = Instant::now();
        let report = |processed, total| {
            let _ = extract_tx.send(RuntimeInstallEvent::Progress(
                RuntimeInstallProgress::extracting(
                    pack_id.as_str(),
                    &asset_name,
                    processed,
                    total,
                    started.elapsed(),
                ),
            ));
        };
        std::fs::create_dir_all(&stage_clone)
            .map_err(|e| format!("Failed to create staging dir: {e}"))?;
        if lower_name.ends_with(".zip") {
            extract_zip_archive(&arch_clone, &stage_clone, &extract_cancel, &report)
        } else if lower_name.ends_with(".tgz") || lower_name.ends_with(".tar.gz") || lower_name.ends_with(".tar.bz2") {
            extract_tar_archive(&arch_clone, &stage_clone, &extract_cancel, &report)
        } else {
            Err(format!(
                "Unsupported archive format: {lower_name} (expected .zip, .tar.bz2, .tgz, or .tar.gz)"
            ))
        }
    })
    .await
    .map_err(|e| format!("Extraction task panicked: {e}"))?;

    let _ = std::fs::remove_file(&archive_path);
    if cancel.is_cancelled() {
        let _ = std::fs::remove_dir_all(&staging);
        let _ = tx.send(RuntimeInstallEvent::Cancelled);
        return Err("Cancelled".into());
    }
    if let Err(e) = extract_res {
        let _ = std::fs::remove_dir_all(&staging);
        return Err(e);
    }

    if let RuntimePackId::Speech(engine) = pack_id {
        let installed = if cancel.is_cancelled() {
            Err("Cancelled".into())
        } else {
            find_primary_file_in_dir(&staging, pack_id, 4)
                .ok_or_else(|| format!("Missing {} in downloaded archive", engine.binary()))
                .and_then(|src| {
                    install_speech_binary(engine, &runtimes_dir, &src, &version_tag, &origin)
                })
        };
        let _ = std::fs::remove_dir_all(staging);
        let marker = installed?;
        let _ = tx.send(RuntimeInstallEvent::Completed(marker.clone()));
        return Ok(marker);
    }
    let installed = if cancel.is_cancelled() {
        Err("Cancelled".into())
    } else {
        commit_runtime(pack_id, &staging, &dest, &version_tag, &origin)
    };
    if installed.is_err() {
        let _ = std::fs::remove_dir_all(&staging);
    }
    let marker = installed?;
    emit_log(format!(
        "Installed {} ({}) into {}.",
        pack_id.display_name(),
        marker.version,
        dest.display()
    ));
    let _ = tx.send(RuntimeInstallEvent::Completed(marker.clone()));
    Ok(marker)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_rt_dir() -> PathBuf {
        let p = std::env::temp_dir().join(format!("st-rt-test-{}", Uuid::new_v4()));
        std::fs::create_dir_all(&p).unwrap();
        p
    }

    #[test]
    fn extraction_progress_tracks_large_files_and_can_cancel_mid_file() {
        use std::cell::RefCell;
        use std::io::Write;
        let root = temp_rt_dir();
        let zip_path = root.join("gpu.zip");
        let mut zip = zip::ZipWriter::new(std::fs::File::create(&zip_path).unwrap());
        zip.start_file(
            "lib/onnxruntime.dll",
            zip::write::SimpleFileOptions::default(),
        )
        .unwrap();
        let payload = vec![42; 1024 * 1024];
        zip.write_all(&payload).unwrap();
        drop(zip.finish().unwrap());
        let progress = RefCell::new(Vec::new());
        let cancel = CancellationToken::new();
        extract_zip_archive(&zip_path, &root.join("ok"), &cancel, &|done, total| {
            assert_eq!(total, payload.len() as u64);
            progress.borrow_mut().push(done);
        })
        .unwrap();
        let updates = progress.into_inner();
        assert_eq!(updates[0], 0);
        assert!(updates.len() > 2);
        assert!(updates.windows(2).all(|pair| pair[0] < pair[1]));
        assert_eq!(updates.last(), Some(&(payload.len() as u64)));
        let partial = root.join("cancel");
        let result = extract_zip_archive(&zip_path, &partial, &cancel, &|done, total| {
            if done > 0 && done < total {
                cancel.cancel();
            }
        });
        assert!(result.is_err());
        assert!(
            partial
                .join("lib/onnxruntime.dll")
                .metadata()
                .unwrap()
                .len()
                < payload.len() as u64
        );
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn sherpa_assets_are_platform_and_cuda_specific() {
        use RuntimePackId::*;
        let assets = [
            "sherpa-onnx-v2.0.4-win-x64-shared-MD-Release-no-tts-lib.tar.bz2",
            "sherpa-onnx-v2.0.4-win-x64-shared-MD-Release-no-tts.tar.bz2",
            "sherpa-onnx-v2.0.4-cuda-13.x-cudnn-9.x-onnxruntime1.28.2-win-x64-cuda.tar.bz2",
            "sherpa-onnx-v2.0.4-cuda-12.x-cudnn-9.x-onnxruntime1.28.2-linux-x64-gpu.tar.bz2",
            "sherpa-onnx-v2.0.4-osx-arm64-shared-no-tts.tar.bz2",
        ]
        .map(|name| GitHubAsset {
            name: name.into(),
            browser_download_url: format!("https://example.com/{name}"),
            size: 1,
            digest: None,
        });
        for (pack, os, arch, i) in [
            (SherpaCpu, "windows", "x86_64", 1),
            (SherpaCuda13, "windows", "x86_64", 2),
            (SherpaCuda12, "linux", "x86_64", 3),
            (SherpaCpu, "macos", "aarch64", 4),
        ] {
            assert_eq!(
                select_release_asset_for_platform(pack, &assets, os, arch)
                    .unwrap()
                    .0,
                assets[i].name
            );
        }
        for pack in [SherpaCuda12, SherpaDirectMl, SherpaOpenVino] {
            assert!(
                select_release_asset_for_platform(pack, &assets, "windows", "x86_64").is_none()
            );
        }
    }

    #[test]
    fn tar_extraction_reports_input_bytes() {
        let root = temp_rt_dir();
        let path = root.join("runtime.tgz");
        let encoder = flate2::write::GzEncoder::new(
            std::fs::File::create(&path).unwrap(),
            flate2::Compression::none(),
        );
        let mut tar = tar::Builder::new(encoder);
        let mut header = tar::Header::new_gnu();
        header.set_size(256 * 1024);
        header.set_mode(0o755);
        tar.append_data(&mut header, "lib/file", &vec![0u8; 256 * 1024][..])
            .unwrap();
        tar.into_inner().unwrap().finish().unwrap();
        let total = std::fs::metadata(&path).unwrap().len();
        let updates = std::cell::RefCell::new(Vec::new());
        extract_tar_archive(
            &path,
            &root.join("out"),
            &CancellationToken::new(),
            &|done, size| {
                assert_eq!(size, total);
                updates.borrow_mut().push(done);
            },
        )
        .unwrap();
        let updates = updates.into_inner();
        assert_eq!(updates[0], 0);
        assert!(updates.len() > 2);
        assert_eq!(updates.last(), Some(&total));
        assert_eq!(
            root.join("out/lib/file").metadata().unwrap().len(),
            256 * 1024
        );
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn imported_runtime_zip_preserves_companion_files_and_rejects_wrong_engine() {
        use std::io::Write;
        let root = temp_rt_dir();
        let zip_path = root.join("runtime.zip");
        let mut zip = zip::ZipWriter::new(std::fs::File::create(&zip_path).unwrap());
        let engine = RustEngine::Qwen;
        let name = crate::rust_asr::binary_name(engine);
        for file in [name.as_str(), "LICENSE"] {
            zip.start_file(
                format!("pack/{file}"),
                zip::write::SimpleFileOptions::default(),
            )
            .unwrap();
            zip.write_all(b"fixture").unwrap();
        }
        drop(zip.finish().unwrap());
        assert!(import_speech_file(RustEngine::Trit, &root, &zip_path).is_err());
        let events = std::cell::RefCell::new(Vec::new());
        let marker = import_speech_file_with_progress(
            engine,
            &root,
            &zip_path,
            &CancellationToken::new(),
            |p| events.borrow_mut().push(p),
        )
        .unwrap();
        let events = events.into_inner();
        assert!(events.iter().all(|p| p.phase==RuntimeInstallPhase::Extracting && p.pack_id==engine.binary()));
        assert_eq!(events.first().unwrap().fraction(), 0.);
        assert_eq!(events.last().unwrap().fraction(), 1.);
        assert_eq!(marker.primary_file, name);
        assert!(marker.files.contains(&"LICENSE".to_string()));
        assert!(crate::rust_asr::locate(engine, &root, RuntimeResolutionMode::AppOnly).is_some());
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn custom_runtime_link_validation() {
        assert!(
            runtime_archive_url("https://host.invalid/files/test.tar.gz?signature=abc").is_ok()
        );
        for url in [
            "file:///test.zip",
            "https://a:b@example.org/test.zip",
            "http://example.org/test.zip",
            "https://example.org/web",
        ] {
            assert!(runtime_archive_url(url).is_err());
        }
    }
    #[test]
    fn public_release_pages_keep_order_and_bind_checksums_to_upstream_assets() {
        let repo = "Hi9841/trit";
        let index = r#"<include-fragment src="https://github.com/Hi9841/trit/releases/expanded_assets/v2">
            <include-fragment src="https://github.com/Hi9841/trit/releases/expanded_assets/../other">
            <include-fragment src="https://github.com/Hi9841/trit/releases/expanded_assets/v1">"#;
        assert_eq!(release_tags(index, repo), ["v2", "v1"]);
        let hash = "a".repeat(64);
        let html = format!(
            r#"<li><a href="/other/trit/releases/download/v1/evil.zip"></a></li>
            <li><a href="/Hi9841/trit/releases/download/v1/trit-v1-x86_64-windows.zip"></a><span>sha256:{hash}</span></li>
            <li><a href="/Hi9841/trit/releases/download/v1/trit-v1-x86_64-linux.tar.gz"></a></li>"#
        );
        let release = page_release(repo, "v1", &html);
        assert_eq!(release.assets.len(), 2);
        let pack = RuntimePackId::Speech(RustEngine::Trit);
        let releases = [page_release(repo, "v2", ""), release];
        assert_eq!(
            compatible_releases(pack, &releases, "windows", "x86_64")[0].0,
            "v1"
        );
        assert!(compatible_releases(pack, &releases, "linux", "x86_64").is_empty());
    }

    #[test]
    fn release_picker_and_installer_agree_on_compatible_versions() {
        let pack = RuntimePackId::Speech(RustEngine::Trit);
        let make = |tag: &str, platform: &str, draft: bool, signed: bool| GitHubRelease {
            tag_name: tag.into(),
            draft,
            assets: vec![GitHubAsset {
                name: format!("trit-{tag}-{platform}.zip"),
                browser_download_url: format!("https://example.invalid/{tag}"),
                digest: signed.then(|| format!("sha256:{}", "0".repeat(64))),
                size: 42,
            }],
        };
        let releases = [
            make("v5", "x86_64-windows", true, true),
            make("v4", "aarch64-windows", false, true),
            make("v3", "x86_64-windows", false, false),
            make("v2", "x86_64-windows", false, true),
            make("v1", "x86_64-windows", false, true),
        ];
        let candidates = compatible_releases(pack, &releases, "windows", "x86_64");
        assert_eq!(candidates.len(), 2);
        assert_eq!(select_version(&candidates, None).unwrap().0, "v2");
        assert_eq!(
            select_version(&candidates, Some("v1")).unwrap().2,
            "https://example.invalid/v1"
        );
        assert!(select_version(&candidates, Some("v3")).is_none());
        for engine in RustEngine::ALL {
            let pack = RuntimePackId::Speech(engine);
            assert!(pack.release_page_url().contains(pack.upstream_repo()));
            assert!(!pack.release_page_url().contains("Speech-Translate"));
        }
    }

    #[test]
    fn speech_pack_lifecycle_and_platform_selection() {
        let root = temp_rt_dir();
        assert!(!RuntimePackId::all().contains(&RuntimePackId::Speech(RustEngine::Kyutai)));
        for engine in [RustEngine::Trit, RustEngine::Qwen] {
            let id = RuntimePackId::Speech(engine);
            assert_eq!(RuntimePackId::from_str_id(id.as_str()), Some(id));
            let name = crate::rust_asr::binary_name(engine);
            let input = root.join(&name);
            std::fs::write(&input, b"test executable").unwrap();
            let mode = RuntimeResolutionMode::AppOnly;
            install_speech_binary(engine, &root, &input, "test", "local").unwrap();
            let info = verify_runtime_pack(id, &root, mode, true, true);
            assert!(info.ready);
            let exe = crate::rust_asr::locate(engine, &root, mode).unwrap();
            assert_eq!(exe, pack_dir(&root, id).join(&name));
            std::fs::write(&input, b"").unwrap();
            assert!(install_speech_binary(engine, &root, &input, "broken", "local").is_err());
            assert_eq!(std::fs::read(&exe).unwrap(), b"test executable");
            uninstall_runtime_pack(id, &root).unwrap();
            assert!(crate::rust_asr::locate(engine, &root, mode).is_none());
        }
        let assets = [
            "trit-v0.27.4-x86_64-windows.zip.sha256",
            "trit-v0.27.4-x86_64-windows.zip",
            "qwen-asr-0.10.4-aarch64-apple-darwin.tar.gz",
        ]
        .map(|name| GitHubAsset {
            name: name.into(),
            browser_download_url: "fixture".into(),
            digest: None,
            size: 3,
        });
        let choose = |e, os, arch| {
            select_release_asset_for_platform(RuntimePackId::Speech(e), &assets, os, arch)
        };
        assert_eq!(
            choose(RustEngine::Trit, "windows", "x86_64").unwrap().0,
            assets[1].name
        );
        assert!(choose(RustEngine::Trit, "windows", "aarch64").is_none());
        assert!(choose(RustEngine::Qwen, "macos", "aarch64").is_some());
        assert!(choose(RustEngine::Qwen, "windows", "x86_64").is_none());
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn marker_roundtrip_and_missing_file_detection() {
        let dir = temp_rt_dir();
        let packs_empty =
            inspect_runtime_packs_full(&dir, RuntimeResolutionMode::AppOnly, false, false);
        assert_eq!(packs_empty.len(), RuntimePackId::all().len());
        assert!(packs_empty.iter().all(|p| !p.ready));

        // Write a marker referencing a missing executable -> MissingFiles
        let pdir = pack_dir(&dir, RuntimePackId::WhisperCpu);
        let exe_name = if cfg!(target_os = "windows") {
            "whisper-cli.exe"
        } else {
            "whisper-cli"
        };
        let marker = RuntimeMarker {
            pack_id: "whisper-cpu".into(),
            version: "v1.7.5".into(),
            backend: "whisper".into(),
            device: "CPU".into(),
            installed_at: "2026-12-19T00:00:00Z".into(),
            source_url: "https://example.invalid/whisper.zip".into(),
            primary_file: exe_name.into(),
            files: vec![exe_name.into()],
            size_bytes: 1234,
        };
        write_marker(&pdir, &marker).unwrap();
        let miss = verify_runtime_pack(
            RuntimePackId::WhisperCpu,
            &dir,
            RuntimeResolutionMode::AppOnly,
            false,
            false,
        );
        assert!(!miss.ready);
        assert!(matches!(miss.state, RuntimePackState::MissingFiles { .. }));

        // Create primary binary -> Installed & discoverable
        std::fs::write(pdir.join(exe_name), b"dummy").unwrap();
        let ok = verify_runtime_pack(
            RuntimePackId::WhisperCpu,
            &dir,
            RuntimeResolutionMode::AppOnly,
            false,
            false,
        );
        assert!(ok.ready);
        assert_eq!(ok.version.as_deref(), Some("v1.7.5"));
        assert!(find_managed_whisper_cli(&dir, RuntimeResolutionMode::AppOnly, false).is_some());
        assert!(find_managed_whisper_cli(&dir, RuntimeResolutionMode::System, false).is_none());

        // Uninstall cleanly removes folder
        let freed = uninstall_runtime_pack(RuntimePackId::WhisperCpu, &dir).unwrap();
        assert!(freed > 0);
        assert!(!pdir.exists());

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn pocket_runtime_import_and_removal_keep_the_original() {
        let root = temp_rt_dir();
        let source = temp_rt_dir();
        let bin = source.join(format!("pocket-tts{}", std::env::consts::EXE_SUFFIX));
        let pack = RuntimePackId::PocketTts;
        std::fs::write(&bin, b"stub").unwrap();
        import_runtime_folder(pack, &root, &source).unwrap();
        let installed =
            verify_runtime_pack(pack, &root, RuntimeResolutionMode::AppOnly, true, true);
        assert!(installed.ready);
        assert!(Path::new(installed.primary_file.as_ref().unwrap()).is_file());
        uninstall_runtime_pack(pack, &root).unwrap();
        assert!(bin.is_file());
        assert!(!pack_dir(&root, pack).exists());
        std::fs::remove_dir_all(root).unwrap();
        std::fs::remove_dir_all(source).unwrap();
    }

    #[test]
    fn pocket_runtime_selects_the_upstream_target_triple() {
        let assets = [
            "x86_64-pc-windows-msvc.zip",
            "x86_64-unknown-linux-gnu.tar.gz",
            "aarch64-unknown-linux-gnu.tar.gz",
            "x86_64-apple-darwin.tar.gz",
            "aarch64-apple-darwin.tar.gz",
        ]
        .map(|target| GitHubAsset {
            name: format!("pocket-tts-3.3.0-{target}"),
            size: 10,
            browser_download_url: "https://example.invalid/runtime".into(),
            digest: None,
        });
        let pick = |os, arch| {
            select_release_asset_for_platform(RuntimePackId::PocketTts, &assets, os, arch)
        };
        for (i, (os, arch)) in [
            ("windows", "x86_64"),
            ("linux", "x86_64"),
            ("linux", "aarch64"),
            ("macos", "x86_64"),
            ("macos", "aarch64"),
        ]
        .into_iter()
        .enumerate()
        {
            assert_eq!(pick(os, arch).unwrap().0, assets[i].name);
        }
        assert!(pick("windows", "aarch64").is_none());
    }

    #[test]
    fn import_runtime_folder_and_asset_matcher() {
        let dir = temp_rt_dir();
        let src = temp_rt_dir();
        let lib_name = if cfg!(target_os = "windows") {
            "onnxruntime.dll"
        } else if cfg!(target_os = "macos") {
            "libonnxruntime.dylib"
        } else {
            "libonnxruntime.so"
        };
        std::fs::write(src.join(lib_name), b"onnx-stub").unwrap();
        let marker = import_runtime_folder(RuntimePackId::OnnxCpu, &dir, &src).unwrap();
        assert_eq!(marker.version, "local-import");
        let installed = pack_dir(&dir, RuntimePackId::OnnxCpu);
        assert!(import_runtime_folder(RuntimePackId::OnnxCpu, &dir, &installed).is_err());
        assert!(import_runtime_folder(RuntimePackId::OnnxCpu, &dir, &dir).is_err());
        assert_eq!(
            std::fs::read(installed.join(lib_name)).unwrap(),
            b"onnx-stub"
        );
        assert!(find_managed_onnx_dylib(&dir, RuntimeResolutionMode::AppOnly, false).is_some());

        let assets = vec![
            GitHubAsset {
                name: "whisper-bin-x64.zip".into(),
                digest: None,
                browser_download_url: "https://example/w-cpu.zip".into(),
                size: 10,
            },
            GitHubAsset {
                name: "whisper-cublas-12.4.0-bin-x64.zip".into(),
                digest: None,
                browser_download_url: "https://example/w-cuda.zip".into(),
                size: 20,
            },
            GitHubAsset {
                name: "onnxruntime-win-x64-1.20.1.zip".into(),
                digest: None,
                browser_download_url: "https://example/ort-cpu.zip".into(),
                size: 30,
            },
            GitHubAsset {
                name: "onnxruntime-win-x64-gpu-1.20.1.zip".into(),
                digest: None,
                browser_download_url: "https://example/ort-gpu.zip".into(),
                size: 40,
            },
        ];
        assert_eq!(
            select_release_asset_for_platform(
                RuntimePackId::WhisperCpu,
                &assets,
                "windows",
                "x86_64"
            )
            .map(|x| x.0),
            Some("whisper-bin-x64.zip".into())
        );
        assert_eq!(
            select_release_asset_for_platform(
                RuntimePackId::WhisperCuda,
                &assets,
                "windows",
                "x86_64"
            )
            .map(|x| x.0),
            Some("whisper-cublas-12.4.0-bin-x64.zip".into())
        );
        assert_eq!(
            select_release_asset_for_platform(RuntimePackId::OnnxCpu, &assets, "windows", "x86_64")
                .map(|x| x.0),
            Some("onnxruntime-win-x64-1.20.1.zip".into())
        );
        assert_eq!(
            select_release_asset_for_platform(RuntimePackId::OnnxGpu, &assets, "windows", "x86_64")
                .map(|x| x.0),
            Some("onnxruntime-win-x64-gpu-1.20.1.zip".into())
        );

        // Verify real upstream naming conventions (v1.9.6 empty tag skipped, b5907 CUDA zip, ORT v1.32.0 gpu_cuda12 zip)
        let real_whisper_rels = vec![
            GitHubRelease {
                tag_name: "v1.9.6".into(),
                draft: false,
                assets: vec![],
            },
            GitHubRelease {
                tag_name: "b5907".into(),
                draft: false,
                assets: vec![
                    GitHubAsset {
                        name: "whisper-bin-win-cuda-12.4.0-x64.zip".into(),
                        digest: None,
                        browser_download_url: "https://example/w-b5907-cuda12.zip".into(),
                        size: 700_000_000,
                    },
                    GitHubAsset {
                        name: "whisper-bin-ubuntu-x64.tar.gz".into(),
                        digest: None,
                        browser_download_url: "https://example/w-b5907-linux.tar.gz".into(),
                        size: 10_000_000,
                    },
                ],
            },
        ];
        assert_eq!(
            pick_latest_release_with_asset(
                RuntimePackId::WhisperCuda,
                &real_whisper_rels,
                "windows",
                "x86_64"
            )
            .map(|(tag, name, _, _)| (tag, name)),
            Some(("b5907".into(), "whisper-bin-win-cuda-12.4.0-x64.zip".into()))
        );
        assert_eq!(
            pick_latest_release_with_asset(
                RuntimePackId::WhisperCpu,
                &real_whisper_rels,
                "linux",
                "x86_64"
            )
            .map(|(tag, name, _, _)| (tag, name)),
            Some(("b5907".into(), "whisper-bin-ubuntu-x64.tar.gz".into()))
        );

        let real_ort_rels = vec![
            GitHubRelease {
                tag_name: "plugin-ep-cuda/v0.4.0".into(),
                draft: false,
                assets: vec![GitHubAsset {
                    name: "cuda_ep_cuda12_0.4.0_win-x64.zip".into(),
                    digest: None,
                    browser_download_url: "https://example/ep.zip".into(),
                    size: 100,
                }],
            },
            GitHubRelease {
                tag_name: "v1.32.0".into(),
                draft: false,
                assets: vec![
                    GitHubAsset {
                        name: "onnxruntime-win-x64-1.32.0.zip".into(),
                        digest: None,
                        browser_download_url: "https://example/ort-132-cpu.zip".into(),
                        size: 92_000_000,
                    },
                    GitHubAsset {
                        name: "onnxruntime-win-x64-gpu_cuda12-1.32.0.zip".into(),
                        digest: None,
                        browser_download_url: "https://example/ort-132-cuda12.zip".into(),
                        size: 441_000_000,
                    },
                ],
            },
        ];
        assert_eq!(
            pick_latest_release_with_asset(
                RuntimePackId::OnnxGpu,
                &real_ort_rels,
                "windows",
                "x86_64"
            )
            .map(|(tag, name, _, _)| (tag, name)),
            Some((
                "v1.32.0".into(),
                "onnxruntime-win-x64-gpu_cuda12-1.32.0.zip".into()
            ))
        );

        let _ = std::fs::remove_dir_all(&dir);
        let _ = std::fs::remove_dir_all(&src);
    }
}

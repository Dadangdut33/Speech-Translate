use super::inspect::pocket_cpu_supported;
use serde::{Deserialize, Serialize};
use st_core::RustEngine;
use std::time::Duration;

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
    EspeakNg,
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
            Self::EspeakNg,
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
            Self::EspeakNg => "espeak-ng",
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
            Self::EspeakNg => "espeak",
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
            Self::EspeakNg => "tts/espeak-ng",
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
            Self::EspeakNg => "eSpeak NG Phonemizer",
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
            Self::EspeakNg => "Phonemizer",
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
            Self::OnnxGpu if super::onnx_cuda::SUPPORTED => {
                442 + (super::onnx_cuda::PACKAGES
                    .iter()
                    .map(|p| p.size)
                    .sum::<u64>()
                    / 1_000_000) as u32
            }
            Self::OnnxGpu => 442,
            Self::EspeakNg => 13,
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
            (Self::EspeakNg, "windows", "x86_64" | "aarch64") => true,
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
            Self::EspeakNg => "espeak-ng/espeak-ng",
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
            Self::EspeakNg => "https://github.com/espeak-ng/espeak-ng/releases",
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
                "CPU inference for speech recognition, translation and synthesis. ASR also needs a Sherpa decoder."
            }
            Self::OnnxGpu if super::onnx_cuda::SUPPORTED => {
                "GPU speech recognition, translation and synthesis. Includes CUDA 12 and cuDNN 9. ASR also needs a Sherpa decoder and an NVIDIA driver."
            }
            Self::OnnxGpu => {
                "Shared GPU library for other features. Speech recognition uses Sherpa ONNX."
            }
            Self::EspeakNg => {
                "Provides pronunciation dictionaries for Kokoro and Piper. Language support depends on the selected voice."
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
            (Self::EspeakNg, "macos", _) => (
                "Install eSpeak NG via Homebrew (`brew install espeak-ng`) or switch Runtime Resolution Mode to 'Auto (App then System)'.",
                "Kokoro and Piper automatically detect Homebrew / system eSpeak NG once installed.",
            ),
            (Self::EspeakNg, "linux", _) => (
                "Install eSpeak NG from your distribution package manager (e.g. `sudo apt install espeak-ng`) or switch Runtime Resolution Mode to 'Auto (App then System)'.",
                "Kokoro and Piper automatically detect system eSpeak NG once installed.",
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

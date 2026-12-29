pub mod arguments;
pub mod batch;
pub mod cloud;
pub mod diarization;
pub mod helpers;
mod kyutai;
pub mod onnx;
mod rust_asr;
pub mod whisper_cpp;

pub use batch::{
    BatchFileResult, BatchProgress, config_with_translator_profile, process_media_file,
};
pub use kyutai::{
    is_kyutai_model_warm, kyutai_is_idle, remove_kyutai_cuda, unload_idle_kyutai,
    warm_kyutai_worker,
};
pub use rust_asr::prime_trit_cache;
pub use whisper_cpp::{is_whisper_model_warm, stop_whisper_server, warm_whisper_server};

pub const WHISPER_CPP_ENABLED: bool = cfg!(feature = "whisper-cpp");
/// Passed to runtime inspection as the *embedded* flag. The ort dependency
/// loads a shared library dynamically, even with the legacy onnx-runtime flag.
pub const ONNX_ENABLED: bool = false;

use async_trait::async_trait;
use st_core::{ModelInferenceParams, ModelRuntime, ModelSource, ModelSpec, Segment};
use st_models::{ModelRegistry, RuntimeAccelerator};
use std::time::Instant;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum AsrError {
    #[error("Model '{0}' is not installed on disk. Download it in Model Hub first.")]
    ModelNotInstalled(String),
    #[error("Missing API key '{0}' for cloud ASR model. Configure it in Settings → API Keys.")]
    MissingApiKey(String),
    #[error("Backend '{0}' not enabled in this build (compile with --features {1}).")]
    BackendNotEnabled(String, String),
    #[error("Inference failed: {0}")]
    Inference(String),
    #[error("Network/HTTP error: {0}")]
    Http(String),
    #[error("IO error: {0}")]
    Io(#[from] std::io::Error),
}

#[derive(Debug, Clone)]
pub struct AsrRequest {
    pub source_language: String,
    pub translate_to_english: bool,
    pub time_offset_ms: u64,
    pub params: ModelInferenceParams,
    /// Optional app-managed runtimes directory for external `whisper-cli` / `onnxruntime` execution.
    pub runtime_dir: Option<std::path::PathBuf>,
    pub runtime_mode: st_core::RuntimeResolutionMode,
    pub idle_timeout: Option<std::time::Duration>,
}

#[derive(Debug, Clone)]
pub struct AsrOutput {
    pub segments: Vec<Segment>,
    pub detected_language: Option<String>,
    pub accelerator: RuntimeAccelerator,
    pub inference_ms: u64,
    pub audio_duration_ms: u64,
}

#[async_trait]
pub trait AsrEngine: Send + Sync {
    fn model_id(&self) -> &str;
    async fn transcribe(&self, pcm_16khz: &[f32], req: &AsrRequest) -> Result<AsrOutput, AsrError>;
}

/// Dispatches transcription transparently using any `ModelSpec` (built-in, edited, or custom).
pub async fn transcribe_with_spec(
    spec: &ModelSpec,
    registry: &ModelRegistry,
    api_key: Option<&str>,
    pcm_16khz: &[f32],
    req: &AsrRequest,
) -> Result<AsrOutput, AsrError> {
    let start = Instant::now();
    let audio_duration_ms = (pcm_16khz.len() as u64 * 1000) / 16_000;

    let mut out = match &spec.runtime {
        ModelRuntime::RustAsr(engine) => {
            let dir = match &spec.source {
                st_core::ModelSource::LocalPath { path } => std::path::PathBuf::from(path),
                _ => registry.model_dir_for(spec),
            };
            rust_asr::recognize(*engine, &dir, pcm_16khz, req).await?
        }
        ModelRuntime::WhisperCpp => {
            let path = registry
                .primary_file_for(spec)
                .filter(|p| p.exists())
                .ok_or_else(|| AsrError::ModelNotInstalled(spec.display_name.clone()))?;
            whisper_cpp::transcribe_whisper_cpp(&path, pcm_16khz, req).await?
        }
        ModelRuntime::CloudOpenAi
        | ModelRuntime::CloudGroq
        | ModelRuntime::CloudDeepgram
        | ModelRuntime::CloudAssemblyAi
        | ModelRuntime::CloudCustomOpenAi => {
            let ModelSource::CloudApi {
                base_url,
                remote_model_name,
                api_key_setting,
            } = &spec.source
            else {
                return Err(AsrError::Inference(
                    "Cloud model requires CloudApi source".into(),
                ));
            };
            let key = api_key.unwrap_or("").trim();
            if key.is_empty()
                && !api_key_setting.is_empty()
                && spec.runtime != ModelRuntime::CloudCustomOpenAi
            {
                return Err(AsrError::MissingApiKey(api_key_setting.clone()));
            }
            cloud::transcribe_openai_compat(base_url, remote_model_name, key, pcm_16khz, req)
                .await?
        }
        runtime if runtime.is_onnx_asr() => {
            let dir = match &spec.source {
                ModelSource::LocalPath { path } => std::path::PathBuf::from(path),
                _ => registry.model_dir_for(spec),
            };
            if !dir.exists() {
                return Err(AsrError::ModelNotInstalled(spec.display_name.clone()));
            }
            onnx::transcribe_onnx_asr(spec, &dir, pcm_16khz, req).await?
        }
        other => {
            return Err(AsrError::Inference(format!(
                "Runtime {:?} is not an ASR engine",
                other
            )));
        }
    };

    out.inference_ms = start.elapsed().as_millis() as u64;
    out.audio_duration_ms = audio_duration_ms;
    Ok(out)
}

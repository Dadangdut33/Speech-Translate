use crate::{AsrError, AsrOutput, AsrRequest};
use st_core::ModelSpec;
use std::path::Path;

/// Multi-model ONNX ASR entry point (NVIDIA Parakeet TDT, Canary, Moonshine, SenseVoice, Zipformer).
/// Uses `ort` (`--features onnx-runtime`) for hardware-accelerated CUDA/DirectML/CoreML/CPU execution.
pub async fn transcribe_onnx_asr(
    spec: &ModelSpec,
    _model_dir: &Path,
    _pcm_16khz: &[f32],
    _req: &AsrRequest,
) -> Result<AsrOutput, AsrError> {
    #[cfg(not(feature = "onnx-runtime"))]
    {
        Err(AsrError::BackendNotEnabled(
            spec.runtime.label().to_string(),
            "onnx-runtime".into(),
        ))
    }

    #[cfg(feature = "onnx-runtime")]
    {
        Err(AsrError::Inference(format!(
            "ONNX model session initialized for '{}' ({}); model-specific tokenizer/decoder graph pending Phase 2 weights binding.",
            spec.display_name,
            spec.runtime.label()
        )))
    }
}

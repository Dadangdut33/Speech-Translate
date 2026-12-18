use crate::{AsrError, AsrOutput, AsrRequest};
#[cfg(feature = "whisper-cpp")]
use st_core::Segment;
#[cfg(feature = "whisper-cpp")]
use st_models::RuntimeAccelerator;
use std::path::Path;

/// Native `whisper.cpp` GGML inference via `whisper-rs` (#43, #97).
#[cfg(feature = "whisper-cpp")]
pub async fn transcribe_whisper_cpp(
    model_path: &Path,
    pcm_16khz: &[f32],
    req: &AsrRequest,
) -> Result<AsrOutput, AsrError> {
    use whisper_rs::{FullParams, SamplingStrategy, WhisperContext, WhisperContextParameters};

    let model_path = model_path.to_path_buf();
    let pcm = pcm_16khz.to_vec();
    let req = req.clone();

    tokio::task::spawn_blocking(move || {
        let mut ctx_params = WhisperContextParameters::default();
        ctx_params.use_gpu(!matches!(req.params.device, st_core::ComputeDevice::Cpu));
        let ctx = WhisperContext::new_with_params(
            model_path.to_string_lossy().as_ref(),
            ctx_params,
        )
        .map_err(|e| AsrError::Inference(format!("whisper.cpp load error: {e}")))?;

        let mut state = ctx
            .create_state()
            .map_err(|e| AsrError::Inference(format!("whisper.cpp state error: {e}")))?;

        let strategy = if req.params.beam_size > 1 {
            SamplingStrategy::BeamSearch {
                beam_size: req.params.beam_size as i32,
                patience: 1.0,
            }
        } else {
            SamplingStrategy::Greedy {
                best_of: req.params.best_of.max(1) as i32,
            }
        };

        let mut params = FullParams::new(strategy);
        if req.params.cpu_threads > 0 {
            params.set_n_threads(req.params.cpu_threads as i32);
        }
        params.set_translate(req.translate_to_english);
        if req.source_language != "auto" && !req.source_language.is_empty() {
            params.set_language(Some(&req.source_language));
        }
        params.set_temperature(req.params.temperature);
        params.set_no_speech_thold(req.params.no_speech_threshold);
        params.set_suppress_blank(req.params.suppress_blank);
        params.set_token_timestamps(req.params.word_timestamps);
        if let Some(prompt) = &req.params.initial_prompt {
            if !prompt.trim().is_empty() {
                params.set_initial_prompt(prompt);
            }
        }

        state
            .full(params, &pcm)
            .map_err(|e| AsrError::Inference(format!("whisper.cpp decode error: {e}")))?;

        let n_segments = state.full_n_segments();
        let mut segments = Vec::with_capacity(n_segments as usize);
        for i in 0..n_segments {
            if let Some(seg) = state.get_segment(i) {
                let text = seg.to_str_lossy().unwrap_or_default().trim().to_string();
                if text.is_empty() {
                    continue;
                }
                let start_ms = req.time_offset_ms + (seg.start_timestamp().max(0) as u64 * 10);
                let end_ms = req.time_offset_ms + (seg.end_timestamp().max(0) as u64 * 10);
                segments.push(Segment::new(start_ms, end_ms, text));
            }
        }

        let accelerator = if matches!(req.params.device, st_core::ComputeDevice::Cpu) {
            RuntimeAccelerator::Cpu
        } else if cfg!(feature = "whisper-cuda") {
            RuntimeAccelerator::Cuda
        } else if cfg!(feature = "whisper-vulkan") {
            RuntimeAccelerator::Vulkan
        } else if cfg!(feature = "whisper-metal") {
            RuntimeAccelerator::Metal
        } else {
            RuntimeAccelerator::Cpu
        };

        Ok(AsrOutput {
            segments,
            detected_language: None,
            accelerator,
            inference_ms: 0,
            audio_duration_ms: 0,
        })
    })
    .await
    .map_err(|e| AsrError::Inference(e.to_string()))?
}

#[cfg(not(feature = "whisper-cpp"))]
pub async fn transcribe_whisper_cpp(
    _model_path: &Path,
    _pcm_16khz: &[f32],
    _req: &AsrRequest,
) -> Result<AsrOutput, AsrError> {
    Err(AsrError::BackendNotEnabled(
        "whisper.cpp".into(),
        "whisper-cpp (or whisper-vulkan / whisper-cuda / whisper-metal)".into(),
    ))
}

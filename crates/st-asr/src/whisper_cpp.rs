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
    model_path: &Path,
    pcm_16khz: &[f32],
    req: &AsrRequest,
) -> Result<AsrOutput, AsrError> {
    use st_core::Segment;
    use st_models::{RuntimeAccelerator, find_managed_whisper_cli};
    use std::process::Stdio;

    let prefer_gpu = !matches!(req.params.device, st_core::ComputeDevice::Cpu);
    let rt_dir = req
        .runtime_dir
        .clone()
        .unwrap_or_else(|| std::path::PathBuf::from("runtimes"));
    let Some((cli_path, dev_label)) =
        find_managed_whisper_cli(&rt_dir, req.runtime_mode, prefer_gpu)
    else {
        return Err(AsrError::Inference(
            "Managed whisper.cpp runtime is not installed. Open Settings -> Performance (or Speech & ASR) to install a whisper.cpp runtime pack, or switch Runtime Resolution Mode to Auto/System.".into(),
        ));
    };

    let tmp_dir = std::env::temp_dir().join("speech-translate-whisper");
    let _ = std::fs::create_dir_all(&tmp_dir);
    let stem = format!(
        "st-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0)
    );
    let wav_path = tmp_dir.join(format!("{stem}.wav"));
    let out_prefix = tmp_dir.join(&stem);
    let json_path = tmp_dir.join(format!("{stem}.json"));

    let pcm_copy = pcm_16khz.to_vec();
    let wav_clone = wav_path.clone();
    tokio::task::spawn_blocking(move || -> Result<(), AsrError> {
        let spec = hound::WavSpec {
            channels: 1,
            sample_rate: 16_000,
            bits_per_sample: 16,
            sample_format: hound::SampleFormat::Int,
        };
        let mut writer = hound::WavWriter::create(&wav_clone, spec)
            .map_err(|e| AsrError::Inference(format!("WAV write error: {e}")))?;
        for &s in &pcm_copy {
            let clamped = (s.clamp(-1.0, 1.0) * i16::MAX as f32) as i16;
            writer
                .write_sample(clamped)
                .map_err(|e| AsrError::Inference(format!("WAV sample error: {e}")))?;
        }
        writer
            .finalize()
            .map_err(|e| AsrError::Inference(format!("WAV finalize error: {e}")))?;
        Ok(())
    })
    .await
    .map_err(|e| AsrError::Inference(e.to_string()))??;

    let mut cmd = tokio::process::Command::new(&cli_path);
    cmd.arg("-m")
        .arg(model_path)
        .arg("-f")
        .arg(&wav_path)
        .arg("-oj")
        .arg("-of")
        .arg(&out_prefix)
        .arg("--no-prints")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());

    if req.source_language != "auto" && !req.source_language.trim().is_empty() {
        cmd.arg("-l").arg(req.source_language.trim());
    } else {
        cmd.arg("-l").arg("auto");
    }
    if req.translate_to_english {
        cmd.arg("-tr");
    }
    if !prefer_gpu {
        cmd.arg("-ng");
    }
    if req.params.cpu_threads > 0 {
        cmd.arg("-t").arg(req.params.cpu_threads.to_string());
    }
    if req.params.beam_size > 1 {
        cmd.arg("-bs").arg(req.params.beam_size.to_string());
    } else if req.params.best_of > 1 {
        cmd.arg("-bo").arg(req.params.best_of.to_string());
    }
    cmd.arg("-tp").arg(format!("{:.2}", req.params.temperature));
    if let Some(ref prompt) = req.params.initial_prompt {
        if !prompt.trim().is_empty() {
            cmd.arg("--prompt").arg(prompt.trim());
        }
    }
    #[cfg(target_os = "windows")]
    {
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }

    let output = cmd.output().await.map_err(|e| {
        let _ = std::fs::remove_file(&wav_path);
        let _ = std::fs::remove_file(&json_path);
        AsrError::Inference(format!(
            "Failed to launch whisper-cli at '{}': {e}",
            cli_path.display()
        ))
    })?;

    let _ = std::fs::remove_file(&wav_path);
    if !output.status.success() {
        let _ = std::fs::remove_file(&json_path);
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(AsrError::Inference(format!(
            "whisper-cli exited with {}: {}",
            output.status,
            stderr.trim()
        )));
    }

    let raw_json = std::fs::read_to_string(&json_path).map_err(|e| {
        AsrError::Inference(format!("whisper-cli did not produce JSON transcript: {e}"))
    })?;
    let _ = std::fs::remove_file(&json_path);

    let parsed: serde_json::Value = serde_json::from_str(&raw_json)
        .map_err(|e| AsrError::Inference(format!("Invalid whisper-cli JSON output: {e}")))?;

    let detected_language = parsed
        .get("result")
        .and_then(|r| r.get("language"))
        .and_then(|v| v.as_str())
        .map(|s| s.to_string());

    let mut segments = Vec::new();
    if let Some(items) = parsed.get("transcription").and_then(|v| v.as_array()) {
        for item in items {
            let text = item
                .get("text")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .trim()
                .to_string();
            if text.is_empty() {
                continue;
            }
            let from_ms = item
                .get("offsets")
                .and_then(|o| o.get("from"))
                .and_then(|v| v.as_u64())
                .unwrap_or(0);
            let to_ms = item
                .get("offsets")
                .and_then(|o| o.get("to"))
                .and_then(|v| v.as_u64())
                .unwrap_or(from_ms);
            segments.push(Segment::new(
                req.time_offset_ms + from_ms,
                req.time_offset_ms + to_ms,
                text,
            ));
        }
    }

    let accelerator = match dev_label.as_str() {
        "CUDA" => RuntimeAccelerator::Cuda,
        "Vulkan" => RuntimeAccelerator::Vulkan,
        _ => RuntimeAccelerator::Cpu,
    };

    Ok(AsrOutput {
        segments,
        detected_language,
        accelerator,
        inference_ms: 0,
        audio_duration_ms: 0,
    })
}

//! File-based, isolated recognizers. The desktop process never loads their model weights.
use super::{AsrError, AsrOutput, AsrRequest, Segment};
use st_core::{ComputeDevice, RustEngine};
use st_models::{RuntimeAccelerator as Device, rust_asr::locate};
use std::path::{Path, PathBuf};
use tokio::process::Command;

struct AudioFile(PathBuf);
impl Drop for AudioFile {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

fn fail(message: impl Into<String>) -> AsrError {
    AsrError::Inference(message.into())
}

// qwen-asr-cli v0.10.4 normalizes English names, not ISO codes.
// Trit accepts ISO codes, including when running Qwen3-ASR weights.
fn language_argument(engine: RustEngine, source: &str) -> Option<String> {
    let code = source.trim();
    if code.is_empty() || code.eq_ignore_ascii_case("auto") {
        return None;
    }
    if engine == RustEngine::Qwen {
        let base = code.split(['-', '_']).next().unwrap_or(code);
        if let Some(entry) = st_core::builtin_languages()
            .into_iter()
            .find(|entry| entry.code.eq_ignore_ascii_case(base))
        {
            return Some(entry.name);
        }
    }
    Some(code.to_owned())
}

fn trit_device(device: &ComputeDevice) -> (&'static str, Device) {
    // The text CLI reports no per-operation backend. A GPU request may still
    // use CPU kernels, particularly on short clips.
    match device {
        ComputeDevice::Cpu | ComputeDevice::Auto => ("cpu", Device::Cpu),
        _ => ("gpu", Device::GpuRequested),
    }
}

/// Trit starts a fresh process per clip. A short silent request builds the
/// selected precision's mapped weights without publishing any transcript.
pub async fn prime_trit_cache(dir: &Path, req: &AsrRequest) -> Result<(), AsrError> {
    recognize(RustEngine::Trit, dir, &vec![0.; 16_000], req).await?;
    Ok(())
}

pub async fn recognize(
    engine: RustEngine,
    dir: &Path,
    pcm: &[f32],
    req: &AsrRequest,
) -> Result<AsrOutput, AsrError> {
    // Avoid loading several multi-gigabyte checkpoints concurrently for mic, loopback and batch.
    static SLOT: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(1);
    let _slot = SLOT
        .acquire()
        .await
        .map_err(|_| fail("Speech runtime unavailable"))?;
    if req.translate_to_english {
        return Err(fail(
            "Select a separate translator for this speech engine. Native Whisper translation is unavailable.",
        ));
    }
    let tab = match engine {
        RustEngine::Kyutai => st_core::AsrBackendTab::Kyutai,
        RustEngine::Qwen => st_core::AsrBackendTab::Qwen,
        RustEngine::Trit => st_core::AsrBackendTab::Trit,
    };
    let options = crate::arguments::command(tab, None, &req.params)?;
    let root = req
        .runtime_dir
        .as_deref()
        .ok_or_else(|| fail("Missing runtime directory"))?;
    if engine == RustEngine::Kyutai {
        return super::kyutai::recognize(dir, root, pcm, req).await;
    }
    super::unload_idle_kyutai();
    let exe = locate(engine, root, req.runtime_mode).ok_or_else(|| {
        fail(format!(
            "Set up {} in Settings → STT / ASR",
            engine.binary()
        ))
    })?;
    let scratch = root.join("rust-asr").join("scratch");
    tokio::fs::create_dir_all(&scratch).await?;
    let audio = AudioFile(scratch.join(format!("{}.wav", uuid::Uuid::new_v4())));
    tokio::fs::write(&audio.0, super::cloud::encode_pcm_to_wav_bytes(pcm)?).await?;
    let mut command = Command::new(exe);
    command
        .kill_on_drop(true)
        .stdin(std::process::Stdio::null());
    #[cfg(windows)]
    command.creation_flags(0x08000000);
    let (mode, accelerator) = trit_device(&req.params.device);
    if mode == "gpu" && engine == RustEngine::Qwen {
        return Err(fail(
            "Qwen ASR CLI requires CPU. Select a Qwen3-ASR model in Trit for GPU support.",
        ));
    }
    if engine == RustEngine::Qwen {
        command
            .arg("-d")
            .arg(dir)
            .arg("-i")
            .arg(&audio.0)
            .arg("--silent");
    } else {
        command
            .arg("transcribe")
            .arg(&audio.0)
            .arg("--model")
            .arg(dir)
            .args(["--device", mode, "--format", "text"])
            .env_remove("TRIT_DEVICE");
    }
    command.args(options);
    if let Some(lang) = language_argument(engine, &req.source_language) {
        command.arg("--language").arg(lang);
    }
    let output = tokio::time::timeout(std::time::Duration::from_secs(600), command.output())
        .await
        .map_err(|_| {
            fail(format!(
                "{} exceeded the segment time limit",
                engine.label()
            ))
        })??;
    if !output.status.success() {
        if mode == "gpu" {
            return Err(fail(format!(
                "{} failed in GPU mode ({}). Check GPU support for this runtime and model, or select CPU.",
                engine.label(),
                output.status
            )));
        }
        return Err(fail(format!(
            "{} exited with {}. Check the model files, runtime dependencies and available memory.",
            engine.label(),
            output.status
        )));
    }
    let stdout = std::str::from_utf8(&output.stdout)
        .map_err(|_| fail("The speech runtime returned invalid text"))?;
    let accelerator = if engine == RustEngine::Trit {
        accelerator
    } else {
        Device::Cpu
    };
    Ok(parse(
        accelerator,
        stdout,
        req.time_offset_ms,
        pcm.len() as u64 / 16,
    ))
}

fn parse(accelerator: Device, raw: &str, offset: u64, length: u64) -> AsrOutput {
    let text = raw.trim().to_owned();
    let segments = if text.is_empty() {
        Vec::new()
    } else {
        let segment = Segment::new(offset, offset.saturating_add(length), text);
        vec![segment]
    };
    AsrOutput {
        segments,
        accelerator,
        detected_language: None,
        inference_ms: 0,
        audio_duration_ms: length,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    // Optional offline integration check with a locally supplied voice sample.
    #[tokio::test]
    #[ignore = "requires ST_TRIT_BIN, ST_MOONSHINE_DIR and ST_SPEECH_WAV"]
    async fn transcribe_local_speech_with_trit() {
        transcribe_local(RustEngine::Trit, "ST_TRIT_BIN", "ST_MOONSHINE_DIR").await;
    }

    async fn transcribe_local(engine: RustEngine, binary: &str, model: &str) {
        let path = |name| PathBuf::from(std::env::var_os(name).expect("local test asset"));
        let root = std::env::temp_dir().join(format!("st-speech-{}", uuid::Uuid::new_v4()));
        st_models::runtimes::import_speech_file(engine, &root, &path(binary)).unwrap();
        let audio = st_audio::decode::decode_file_to_16khz_mono(&path("ST_SPEECH_WAV")).unwrap();
        let request = AsrRequest {
            source_language: "en".into(),
            translate_to_english: false,
            time_offset_ms: 1000,
            params: st_core::ModelInferenceParams {
                device: ComputeDevice::Gpu,
                ..Default::default()
            },
            runtime_dir: Some(root.clone()),
            runtime_mode: st_core::RuntimeResolutionMode::AppOnly,
            idle_timeout: None,
        };
        let result = recognize(engine, &path(model), &audio.pcm_16khz, &request).await;
        assert_eq!(
            std::fs::read_dir(root.join("rust-asr/scratch"))
                .unwrap()
                .count(),
            0
        );
        let _ = std::fs::remove_dir_all(&root);
        let result = result.unwrap();
        assert_eq!(result.accelerator, Device::GpuRequested);
        assert!(result.segments[0].start_ms >= request.time_offset_ms);
        assert!(
            result.segments.last().unwrap().end_ms
                <= request.time_offset_ms + result.audio_duration_ms
        );
        if engine == RustEngine::Trit {
            assert_eq!(result.segments[0].start_ms, request.time_offset_ms);
        }
        assert!(!result.segments[0].text.is_empty());
    }
    #[test]
    fn language_flags_follow_the_selected_cli() {
        assert_eq!(
            language_argument(RustEngine::Qwen, "en-US").as_deref(),
            Some("English")
        );
        assert_eq!(
            language_argument(RustEngine::Qwen, "yue").as_deref(),
            Some("Cantonese")
        );
        assert_eq!(
            language_argument(RustEngine::Trit, "en").as_deref(),
            Some("en")
        );
        assert_eq!(language_argument(RustEngine::Qwen, "auto"), None);
    }

    #[test]
    fn trit_modes_and_segment_offsets() {
        for (device, mode, expected) in [
            (ComputeDevice::Auto, "cpu", Device::Cpu),
            (ComputeDevice::Gpu, "gpu", Device::GpuRequested),
            (ComputeDevice::Cpu, "cpu", Device::Cpu),
        ] {
            let (flag, report) = trit_device(&device);
            assert_eq!(flag, mode);
            let out = parse(report, "Hello world", 10, 200);
            assert_eq!(out.accelerator, expected);
            assert_eq!(out.segments[0].end_ms, 210);
        }
    }
}

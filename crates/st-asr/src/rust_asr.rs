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

fn language_name(code: &str) -> &str {
    match code {
        "zh" => "chinese",
        "en" => "english",
        "yue" => "cantonese",
        "ar" => "arabic",
        "de" => "german",
        "fr" => "french",
        "es" => "spanish",
        "pt" => "portuguese",
        "id" => "indonesian",
        "it" => "italian",
        "ko" => "korean",
        "ru" => "russian",
        "th" => "thai",
        "vi" => "vietnamese",
        "ja" => "japanese",
        "tr" => "turkish",
        "hi" => "hindi",
        "ms" => "malay",
        "nl" => "dutch",
        "sv" => "swedish",
        "da" => "danish",
        "fi" => "finnish",
        "pl" => "polish",
        "cs" => "czech",
        "fil" => "filipino",
        "fa" => "persian",
        "el" => "greek",
        "ro" => "romanian",
        "hu" => "hungarian",
        "mk" => "macedonian",
        other => other,
    }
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
            "Select a separate translator for Rust ASR. Native Whisper translation is unavailable.",
        ));
    }
    let root = req
        .runtime_dir
        .as_deref()
        .ok_or_else(|| fail("Missing runtime directory"))?;
    let exe = locate(engine, root, req.runtime_mode).ok_or_else(|| {
        fail(format!(
            "Install {} in Speech & ASR → Rust ASR",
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
    let cpu = matches!(req.params.device, ComputeDevice::Cpu);
    let lang = req.source_language.trim();
    let lang = if lang.is_empty() { "auto" } else { lang };
    match engine {
        RustEngine::Qwen => {
            command
                .arg("-d")
                .arg(dir)
                .arg("-i")
                .arg(&audio.0)
                .arg("--silent");
        }
        RustEngine::Trit => {
            command
                .arg("transcribe")
                .arg(&audio.0)
                .arg("--model")
                .arg(dir)
                .args(["--device", "cpu", "--format", "text"])
                .env_remove("TRIT_DEVICE");
        }
        RustEngine::QwenCandle => {
            command.arg(dir).arg(&audio.0).arg(language_name(lang));
        }
        RustEngine::CandleWhisper => {
            command
                .env("ST_MODEL_DIR", dir)
                .args(["--model", "tiny", "--input"])
                .arg(&audio.0);
        }
        RustEngine::Kyutai => {
            command.env("ST_MODEL_DIR", dir).arg(&audio.0);
        }
    }
    if cpu
        && matches!(
            engine,
            RustEngine::CandleWhisper | RustEngine::Kyutai | RustEngine::QwenCandle
        )
    {
        command.arg("--cpu");
    }
    if lang != "auto" && !matches!(engine, RustEngine::Kyutai | RustEngine::QwenCandle) {
        command.args(["--language", lang]);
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
        return Err(fail(format!(
            "{} exited with {}. Check the model files, runtime dependencies and available memory.",
            engine.label(),
            output.status
        )));
    }
    let stdout = std::str::from_utf8(&output.stdout)
        .map_err(|_| fail("The speech runtime returned invalid text"))?;
    parse(engine, stdout, req.time_offset_ms, pcm.len() as u64 / 16)
}

fn device(name: &str) -> Device {
    let name = name.to_ascii_lowercase();
    if name.contains("cuda") {
        Device::Cuda
    } else if name.contains("metal") {
        Device::Metal
    } else {
        Device::Cpu
    }
}

fn parse(engine: RustEngine, raw: &str, offset: u64, length: u64) -> Result<AsrOutput, AsrError> {
    let mut accelerator = Device::Cpu;
    let mut detected_language = None;
    let text = match engine {
        RustEngine::Qwen | RustEngine::Trit => raw.trim().to_string(),
        RustEngine::QwenCandle => {
            let data: serde_json::Value =
                serde_json::from_str(raw).map_err(|_| fail("Invalid Qwen3-ASR response"))?;
            accelerator = device(data["device"].as_str().unwrap_or_default());
            if let Some(lang) = data["language"].as_str().filter(|l| !l.is_empty()) {
                const CODES: &str = "zh en yue ar de fr es pt id it ko ru th vi ja tr hi ms nl sv da fi pl cs fil fa el ro hu mk";
                detected_language = CODES
                    .split_whitespace()
                    .find(|code| {
                        language_name(code).eq_ignore_ascii_case(lang)
                            || code.eq_ignore_ascii_case(lang)
                    })
                    .map(str::to_owned);
            }
            data["text"]
                .as_str()
                .ok_or_else(|| fail("Qwen3-ASR returned no transcript"))?
                .trim()
                .to_string()
        }
        RustEngine::Kyutai => {
            let (header, text) = raw
                .split_once("Running inference")
                .ok_or_else(|| fail("Unexpected Kyutai output"))?;
            accelerator = device(
                header
                    .lines()
                    .find(|l| l.starts_with("Using device:"))
                    .unwrap_or_default(),
            );
            text.trim().to_string()
        }
        RustEngine::CandleWhisper => {
            accelerator = device(
                raw.lines()
                    .find(|l| l.starts_with("Using device:"))
                    .unwrap_or_default(),
            );
            let mut segments = Vec::new();
            for line in raw.lines() {
                if line.starts_with("Error running at ") {
                    return Err(fail("Candle failed to decode this segment"));
                }
                let Some((a, rest)) = line.split_once("s -- ") else {
                    continue;
                };
                let Some((b, words)) = rest.split_once("s: ") else {
                    continue;
                };
                let time = |s: &str| {
                    s.trim()
                        .parse::<f64>()
                        .ok()
                        .filter(|v| v.is_finite())
                        .map(|v| ((v * 1000.).round() as u64).min(length))
                };
                if let (Some(a), Some(b)) = (time(a), time(b))
                    && b > a
                    && !words.trim().is_empty()
                {
                    segments.push(Segment::new(offset + a, offset + b, words.trim()));
                }
            }
            if segments.is_empty() && !raw.contains("pcm data loaded") {
                return Err(fail("Unexpected Candle Whisper output"));
            }
            return Ok(AsrOutput {
                segments,
                accelerator,
                detected_language,
                inference_ms: 0,
                audio_duration_ms: length,
            });
        }
    };
    let segments = if text.is_empty() {
        Vec::new()
    } else {
        vec![Segment::new(offset, offset + length, text)]
    };
    Ok(AsrOutput {
        segments,
        accelerator,
        detected_language,
        inference_ms: 0,
        audio_duration_ms: length,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    // Optional offline integration check with a locally supplied voice sample.
    #[tokio::test]
    #[ignore = "requires ST_TRIT_BIN, ST_MOONSHINE_DIR and ST_SPEECH_WAV"]
    async fn transcribe_local_speech_with_trit() {
        let path = |name| PathBuf::from(std::env::var_os(name).expect("local test asset"));
        let root = std::env::temp_dir().join(format!("st-trit-{}", uuid::Uuid::new_v4()));
        let engine = RustEngine::Trit;
        st_models::rust_asr::import(engine, &root, &path("ST_TRIT_BIN")).unwrap();
        let audio = st_audio::decode::decode_file_to_16khz_mono(&path("ST_SPEECH_WAV")).unwrap();
        let request = AsrRequest {
            source_language: "en".into(),
            translate_to_english: false,
            time_offset_ms: 1000,
            params: Default::default(),
            runtime_dir: Some(root.clone()),
            runtime_mode: st_core::RuntimeResolutionMode::AppOnly,
        };
        let result = recognize(
            engine,
            &path("ST_MOONSHINE_DIR"),
            &audio.pcm_16khz,
            &request,
        )
        .await;
        assert_eq!(
            std::fs::read_dir(root.join("rust-asr/scratch"))
                .unwrap()
                .count(),
            0
        );
        let _ = std::fs::remove_dir_all(&root);
        let result = result.unwrap();
        assert_eq!(result.segments[0].start_ms, 1000);
        assert!(!result.segments[0].text.is_empty());
    }
    #[test]
    fn extracts_only_speech_with_absolute_times() {
        let out = parse(
            RustEngine::CandleWhisper,
            "Using device: Cuda(0)\n0.1s -- 7.8s: hello",
            20_000,
            3200,
        )
        .unwrap();
        assert_eq!(
            (out.segments[0].start_ms, out.segments[0].end_ms),
            (20100, 23200)
        );
        let out = parse(
            RustEngine::Kyutai,
            "Using device: Cpu\nRunning inference\n bonjour",
            0,
            1000,
        )
        .unwrap();
        assert_eq!(out.segments[0].text, "bonjour");
        let out = parse(
            RustEngine::QwenCandle,
            r#"{"text":"teste","language":"Portuguese","device":"metal"}"#,
            1,
            450,
        )
        .unwrap();
        assert_eq!(out.detected_language.as_deref(), Some("pt"));
        for engine in [RustEngine::Trit, RustEngine::Qwen] {
            let out = parse(engine, "Hello world\n", 10, 200).unwrap();
            assert_eq!(out.segments[0].end_ms, 210);
        }
        assert!(parse(RustEngine::Kyutai, "unexpected banner", 0, 1000).is_err());
    }
}

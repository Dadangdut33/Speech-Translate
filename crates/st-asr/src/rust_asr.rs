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

fn candle_model(model_id: &str) -> &str {
    // The original Tiny checkpoint predates per-model suffixes.
    model_id.strip_prefix("candle-whisper-").unwrap_or("tiny")
}

pub async fn recognize(
    engine: RustEngine,
    model_id: &str,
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
    let root = req
        .runtime_dir
        .as_deref()
        .ok_or_else(|| fail("Missing runtime directory"))?;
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
    let cpu = matches!(req.params.device, ComputeDevice::Cpu | ComputeDevice::Auto);
    // Candle uses Rayon. Scope thread limits to the isolated helper process.
    if engine.has_source_build() && req.params.cpu_threads > 0 {
        let cap = std::thread::available_parallelism().map_or(1, |n| n.get());
        command.env(
            "RAYON_NUM_THREADS",
            (req.params.cpu_threads as usize).min(cap).to_string(),
        );
    }
    command.env_remove("ST_REQUIRE_GPU");
    if !cpu {
        if engine == RustEngine::Qwen {
            return Err(fail(
                "QwenASR CLI requires CPU. Choose Qwen3-ASR for GPU support.",
            ));
        }
        command.env("ST_REQUIRE_GPU", "1");
    }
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
                .args([
                    "--device",
                    if cpu { "cpu" } else { "gpu" },
                    "--format",
                    "text",
                ])
                .env_remove("TRIT_DEVICE");
        }
        RustEngine::QwenCandle => {
            command.arg(dir).arg(&audio.0).arg(language_name(lang));
        }
        RustEngine::CandleWhisper => {
            command
                .env("ST_MODEL_DIR", dir)
                .args(["--model", candle_model(model_id), "--input"])
                .arg(&audio.0);
        }
        RustEngine::CandleVoxtral => {
            if !matches!(lang, "auto" | "en") {
                return Err(fail("Candle Voxtral supports English transcription only."));
            }
            command.env("ST_MODEL_DIR", dir).arg(&audio.0);
        }
        RustEngine::Kyutai => {
            command.env("ST_MODEL_DIR", dir).arg(&audio.0);
            if req.params.word_timestamps {
                command.arg("--timestamps");
            }
        }
    }
    if cpu && engine.has_source_build() {
        command.arg("--cpu");
    }
    if lang != "auto"
        && !(engine == RustEngine::CandleWhisper && model_id.ends_with(".en"))
        && !matches!(
            engine,
            RustEngine::Kyutai | RustEngine::QwenCandle | RustEngine::CandleVoxtral
        )
    {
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
        if !cpu {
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
    let mut result = parse(engine, stdout, req.time_offset_ms, pcm.len() as u64 / 16)?;
    if !cpu {
        if engine == RustEngine::Trit {
            // The text CLI does not report the backend actually used by each encoder.
            result.accelerator = Device::GpuRequested;
        } else if result.accelerator == Device::Cpu {
            return Err(fail(
                "The runtime reported CPU in GPU mode. Import a GPU build or select CPU.",
            ));
        }
    }
    Ok(result)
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

/// Kyutai's word boundaries include configurable leading silence. Its last
/// word may have no stop time. Keep older helpers' untimed output readable.
fn kyutai_words(
    text: &str,
    offset: u64,
    length: u64,
) -> Result<(String, Vec<st_core::Word>), AsrError> {
    let mut lines = text.trim().lines().peekable();
    let time = |seconds: &str| {
        seconds
            .trim()
            .parse::<f64>()
            .ok()
            .filter(|v| v.is_finite() && *v >= 0.)
            .map(|v| (v * 1000.).round() as u64)
    };
    let prefix = if let Some(value) = lines
        .peek()
        .and_then(|l| l.strip_prefix("ST_AUDIO_PREFIX "))
    {
        let prefix = time(value).ok_or_else(|| fail("Invalid Kyutai prefix"))?;
        lines.next();
        prefix
    } else {
        0
    };
    let mut words = Vec::new();
    let mut transcript = Vec::new();
    for line in lines.map(str::trim).filter(|line| !line.is_empty()) {
        let Some(((start, end), word)) = line
            .strip_prefix('[')
            .and_then(|s| s.split_once("] "))
            .and_then(|(span, word)| Some((span.split_once('-')?, word)))
        else {
            transcript.push(line);
            continue;
        };
        let timestamp = |raw: &str| {
            time(raw)
                .map(|t| offset.saturating_add(length.min(t.saturating_sub(prefix))))
                .ok_or_else(|| fail("Invalid Kyutai word timestamp"))
        };
        let start_ms = timestamp(start)?;
        let end_ms = if end.trim().is_empty() {
            offset.saturating_add(length)
        } else {
            timestamp(end)?
        };
        if end_ms > start_ms && !word.trim().is_empty() {
            transcript.push(word.trim());
            words.push(st_core::Word {
                word: word.trim().into(),
                start_ms,
                end_ms,
                probability: 1.,
                speaker_id: None,
            });
        }
    }
    Ok((transcript.join(" "), words))
}

fn parse(engine: RustEngine, raw: &str, offset: u64, length: u64) -> Result<AsrOutput, AsrError> {
    let mut accelerator = Device::Cpu;
    let mut detected_language = None;
    let mut words = Vec::new();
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
            let (text, times) = kyutai_words(text, offset, length)?;
            words = times;
            text
        }
        RustEngine::CandleVoxtral => {
            let line = raw
                .lines()
                .rev()
                .find_map(|l| l.strip_prefix("ST_VOXTRAL "))
                .ok_or_else(|| fail("Expected the offline Candle Voxtral helper"))?;
            let data: serde_json::Value =
                serde_json::from_str(line).map_err(|_| fail("Invalid Candle Voxtral response"))?;
            accelerator = device(data["device"].as_str().unwrap_or_default());
            data["text"]
                .as_str()
                .ok_or_else(|| fail("Candle Voxtral returned no transcript"))?
                .trim()
                .to_string()
        }
        RustEngine::CandleWhisper => {
            accelerator = device(
                raw.lines()
                    .find(|l| l.starts_with("Using device:"))
                    .unwrap_or_default(),
            );
            let mut segments = Vec::new();
            let time = |s: &str| {
                s.trim()
                    .parse::<f64>()
                    .ok()
                    .filter(|v| v.is_finite() && *v >= 0.)
                    .map(|v| ((v * 1000.).round() as u64).min(length))
            };
            // Candle prints absolute chunk headers, then cue times relative to each chunk.
            // Its final chunk can be padded beyond the actual audio duration.
            let (mut start, mut end) = (0, length);
            for line in raw.lines() {
                if line.starts_with("Error running at ") {
                    return Err(fail("Candle failed to decode this segment"));
                }
                let (a, b, words) = if let Some((a, rest)) = line.split_once("s -- ")
                    && let Some(a) = time(a)
                {
                    if let Some(b) = rest.strip_suffix('s').and_then(time) {
                        (start, end) = (a, b);
                        continue;
                    }
                    // Older or timestamp-disabled builds print one cue per chunk.
                    let Some((b, words)) = rest.split_once("s: ") else {
                        continue;
                    };
                    let Some(b) = time(b) else { continue };
                    (a, b, words)
                } else {
                    let Some((a, rest)) = line.trim_start().split_once("s-") else {
                        continue;
                    };
                    let Some(a) = time(a) else { continue };
                    let (b, words) = if let Some(words) = rest.strip_prefix("...: ") {
                        (end, words)
                    } else {
                        let Some((b, words)) = rest.split_once("s: ") else {
                            continue;
                        };
                        let Some(b) = time(b) else { continue };
                        (start.saturating_add(b).min(end), words)
                    };
                    (start.saturating_add(a), b, words)
                };
                if b > a && !words.trim().is_empty() {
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
        let mut segment = Segment::new(offset, offset.saturating_add(length), text);
        segment.words = words;
        vec![segment]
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
    #[test]
    fn candle_uses_the_selected_checkpoint() {
        assert_eq!(candle_model("candle-whisper"), "tiny");
        assert_eq!(
            candle_model("candle-whisper-distil-medium.en"),
            "distil-medium.en"
        );
        assert_eq!(
            candle_model("candle-whisper-large-v3-turbo"),
            "large-v3-turbo"
        );
    }

    // Optional offline integration check with a locally supplied voice sample.
    #[tokio::test]
    #[ignore = "requires ST_TRIT_BIN, ST_MOONSHINE_DIR and ST_SPEECH_WAV"]
    async fn transcribe_local_speech_with_trit() {
        transcribe_local(RustEngine::Trit, "ST_TRIT_BIN", "ST_MOONSHINE_DIR").await;
    }

    #[tokio::test]
    #[ignore = "requires ST_CANDLE_PACK, ST_WHISPER_DIR and ST_SPEECH_WAV"]
    async fn transcribe_local_speech_with_candle() {
        transcribe_local(
            RustEngine::CandleWhisper,
            "ST_CANDLE_PACK",
            "ST_WHISPER_DIR",
        )
        .await;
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
            params: Default::default(),
            runtime_dir: Some(root.clone()),
            runtime_mode: st_core::RuntimeResolutionMode::AppOnly,
        };
        let result = recognize(
            engine,
            "candle-whisper",
            &path(model),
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
    fn candle_cues_use_relative_times_and_trim_padded_audio() {
        let raw = "Using device: Cpu\n0.0s -- 30.0s\n  0.0s-0.0s: \n  1.0s-4.0s: Hello\n  4.0s-...: world\n30.0s -- 60.0s\n  0.0s-...: Again";
        let out = parse(RustEngine::CandleWhisper, raw, 2000, 32000).unwrap();
        let cues: Vec<_> = out
            .segments
            .iter()
            .map(|s| (s.start_ms, s.end_ms, s.text.as_str()))
            .collect();
        assert_eq!(
            cues,
            [
                (3000, 6000, "Hello"),
                (6000, 32000, "world"),
                (32000, 34000, "Again")
            ]
        );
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
        let out = parse(RustEngine::Kyutai, "Using device: Cuda\nRunning inference\nST_AUDIO_PREFIX 1\n[ 1.20- 1.50] Hello\n[ 1.60-     ] world\n", 1500, 1200).unwrap();
        assert_eq!(out.segments[0].text, "Hello world");
        let words = &out.segments[0].words;
        assert_eq!((words[0].start_ms, words[0].end_ms), (1700, 2000));
        assert_eq!((words[1].start_ms, words[1].end_ms), (2100, 2700));
        let out = parse(
            RustEngine::CandleVoxtral,
            "ignored\nST_VOXTRAL {\"text\":\"Welcome\",\"device\":\"cuda\"}\n",
            100,
            750,
        )
        .unwrap();
        assert_eq!(out.accelerator, Device::Cuda);
        assert_eq!(out.segments[0].text, "Welcome");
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

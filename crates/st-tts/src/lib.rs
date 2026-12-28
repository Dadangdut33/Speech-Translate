pub mod kokoro;
pub mod onnx_runtime;
pub mod phonemizer;
pub mod piper;
pub mod pocket;

use async_trait::async_trait;
use st_core::{ModelRuntime, ModelSpec};
use std::process::Command;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum TtsError {
    #[error("Missing API key for cloud TTS provider '{0}'")]
    MissingApiKey(String),
    #[error("TTS model '{0}' is not downloaded yet")]
    ModelNotInstalled(String),
    #[error("Synthesis failed: {0}")]
    Synthesis(String),
    #[error("Network error: {0}")]
    Network(#[from] reqwest::Error),
}

#[derive(Debug, Clone)]
pub struct SynthesizedAudio {
    pub pcm_mono: Vec<f32>,
    pub sample_rate: u32,
}

#[async_trait]
pub trait TtsEngine: Send + Sync {
    async fn synthesize(
        &self,
        text: &str,
        voice: &str,
        speed: f32,
    ) -> Result<SynthesizedAudio, TtsError>;
}

/// Synthesize speech using the configured TTS ModelSpec (#65):
/// - Cloud OpenAI TTS (`gpt-4o-mini-tts` PCM)
/// - Cloud ElevenLabs TTS (`pcm_24000`)
/// - Local / System zero-dependency fallback (Windows SAPI5 / macOS `say` / Linux `espeak-ng`)
///   so Speech-to-Speech & Test Speak work out-of-the-box without requiring API keys!
pub async fn synthesize_with_spec(
    spec: &ModelSpec,
    api_key: Option<&str>,
    text: &str,
    voice: Option<&str>,
    speed: f32,
) -> Result<SynthesizedAudio, TtsError> {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return Ok(SynthesizedAudio {
            pcm_mono: Vec::new(),
            sample_rate: 24_000,
        });
    }

    match &spec.runtime {
        ModelRuntime::CloudOpenAi => {
            let key = api_key.unwrap_or("").trim();
            if key.is_empty() {
                return synthesize_os_native_fallback(trimmed, speed).await;
            }
            synthesize_openai_pcm(
                key,
                trimmed,
                voice.unwrap_or("alloy"),
                speed,
                "gpt-4o-mini-tts",
            )
            .await
        }
        ModelRuntime::CloudElevenLabs => {
            let key = api_key.unwrap_or("").trim();
            if key.is_empty() {
                return Err(TtsError::MissingApiKey("elevenlabs_api_key".into()));
            }
            synthesize_elevenlabs_pcm(
                key,
                trimmed,
                voice.unwrap_or("21m00Tcm4TlvDq8ikWAM"),
                "eleven_multilingual_v2",
            )
            .await
        }
        // Kokoro/Piper gracefully use local OS neural/SAPI/espeak fallback until
        // full ONNX phoneme graph synthesis is active, so S2S always speaks live.
        ModelRuntime::OnnxKokoroTts | ModelRuntime::OnnxPiperTts => {
            synthesize_os_native_fallback(trimmed, speed).await
        }
        other => Err(TtsError::Synthesis(format!(
            "Runtime {:?} is not a TTS engine",
            other
        ))),
    }
}

async fn synthesize_openai_pcm(
    api_key: &str,
    text: &str,
    voice: &str,
    speed: f32,
    model: &str,
) -> Result<SynthesizedAudio, TtsError> {
    let client = reqwest::Client::new();
    let payload = serde_json::json!({
        "model": model,
        "input": text,
        "voice": voice,
        "response_format": "pcm",
        "speed": speed.clamp(0.25, 4.0)
    });
    let resp = client
        .post("https://api.openai.com/v1/audio/speech")
        .bearer_auth(api_key)
        .json(&payload)
        .send()
        .await?;
    if !resp.status().is_success() {
        let status = resp.status();
        let body = resp.text().await.unwrap_or_default();
        return Err(TtsError::Synthesis(format!(
            "OpenAI TTS HTTP {status}: {body}"
        )));
    }
    let bytes = resp.bytes().await?;
    Ok(SynthesizedAudio {
        pcm_mono: pcm_i16le_to_f32(&bytes),
        sample_rate: 24_000,
    })
}

async fn synthesize_elevenlabs_pcm(
    api_key: &str,
    text: &str,
    voice_id: &str,
    model: &str,
) -> Result<SynthesizedAudio, TtsError> {
    let client = reqwest::Client::new();
    let url =
        format!("https://api.elevenlabs.io/v1/text-to-speech/{voice_id}?output_format=pcm_24000");
    let payload = serde_json::json!({
        "text": text,
        "model_id": model
    });
    let resp = client
        .post(&url)
        .header("xi-api-key", api_key)
        .json(&payload)
        .send()
        .await?;
    if !resp.status().is_success() {
        let status = resp.status();
        let body = resp.text().await.unwrap_or_default();
        return Err(TtsError::Synthesis(format!(
            "ElevenLabs TTS HTTP {status}: {body}"
        )));
    }
    let bytes = resp.bytes().await?;
    Ok(SynthesizedAudio {
        pcm_mono: pcm_i16le_to_f32(&bytes),
        sample_rate: 24_000,
    })
}

/// Dynamically discover speech voices installed on the current operating system.
pub fn list_system_voices() -> Vec<String> {
    let mut voices = vec!["OS Default Speech Voice".to_string()];

    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let ps = "Add-Type -AssemblyName System.Speech; \
                  $s = New-Object System.Speech.Synthesis.SpeechSynthesizer; \
                  $s.GetInstalledVoices() | Where-Object { $_.Enabled } | ForEach-Object { \
                      $i = $_.VoiceInfo; Write-Output ($i.Name + ' (' + $i.Culture.Name + ')') \
                  }; $s.Dispose()";
        if let Ok(out) = Command::new("powershell")
            .args(["-NoProfile", "-NonInteractive", "-Command", ps])
            .creation_flags(CREATE_NO_WINDOW)
            .output()
            && out.status.success()
        {
            for line in String::from_utf8_lossy(&out.stdout).lines() {
                let v = line.trim();
                if !v.is_empty() && !voices.iter().any(|x| x == v) {
                    voices.push(v.to_string());
                }
            }
        }
    }

    #[cfg(target_os = "macos")]
    {
        if let Ok(out) = Command::new("say").args(["-v", "?"]).output()
            && out.status.success()
        {
            for line in String::from_utf8_lossy(&out.stdout).lines() {
                let trimmed = line.trim();
                if let Some((name, rest)) = trimmed.split_once("  ") {
                    let locale = rest.split_whitespace().next().unwrap_or("");
                    let label = if locale.is_empty() {
                        name.trim().to_string()
                    } else {
                        format!("{} ({locale})", name.trim())
                    };
                    if !voices.iter().any(|x| x == &label) {
                        voices.push(label);
                    }
                }
            }
        }
    }

    #[cfg(all(not(target_os = "windows"), not(target_os = "macos")))]
    {
        if let Ok(out) = Command::new("espeak-ng").arg("--voices").output()
            && out.status.success()
        {
            for line in String::from_utf8_lossy(&out.stdout)
                .lines()
                .skip(1)
                .take(60)
            {
                let cols: Vec<&str> = line.split_whitespace().collect();
                if cols.len() >= 4 {
                    let label = format!("{} ({})", cols[3], cols[1]);
                    if !voices.iter().any(|x| x == &label) {
                        voices.push(label);
                    }
                }
            }
        }
    }

    voices
}

/// Cross-platform zero-dependency local TTS synthesizer rendering directly to WAV PCM so it can
/// be routed to ANY chosen output device or Virtual Microphone (VB-Cable / PipeWire / BlackHole)!
pub async fn synthesize_os_native_fallback(
    text: &str,
    speed: f32,
) -> Result<SynthesizedAudio, TtsError> {
    synthesize_native_voice(text, speed, "").await
}

async fn synthesize_native_voice(
    text: &str,
    speed: f32,
    voice: &str,
) -> Result<SynthesizedAudio, TtsError> {
    let text = text.to_string();
    let voice = voice.to_owned();
    tokio::task::spawn_blocking(move || {
        let tmp_wav = std::env::temp_dir().join(format!(
            "st-tts-{}-{}.wav",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));

        #[cfg(target_os = "windows")]
        {
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            // SAPI5 rate is -10..10; map 0.5x..2.0x -> -5..5
            let rate = ((speed - 1.0) * 6.0).round().clamp(-8.0, 8.0) as i32;
            let escaped = text.replace('\'', "''");
            let wav_str = tmp_wav.to_string_lossy().replace('\'', "''");
            let selection = if !voice.trim().is_empty() && voice != "OS Default Speech Voice" {
                let name = voice
                    .split(" (")
                    .next()
                    .unwrap_or_default()
                    .replace('\'', "''");
                format!("$s.SelectVoice('{name}');")
            } else {
                String::new()
            };
            let ps = format!(
                "$ErrorActionPreference = 'Stop'; Add-Type -AssemblyName System.Speech; \
                 $s = New-Object System.Speech.Synthesis.SpeechSynthesizer; \
                 {selection} $s.Rate = {rate}; \
                 $s.SetOutputToWaveFile('{wav_str}'); \
                 $s.Speak('{escaped}'); \
                 $s.Dispose();"
            );
            let out = Command::new("powershell")
                .args(["-NoProfile", "-NonInteractive", "-Command", &ps])
                .creation_flags(CREATE_NO_WINDOW)
                .output()
                .map_err(|e| TtsError::Synthesis(format!("Windows SAPI5 error: {e}")))?;
            if !out.status.success() {
                return Err(TtsError::Synthesis(
                    String::from_utf8_lossy(&out.stderr).to_string(),
                ));
            }
        }

        #[cfg(target_os = "macos")]
        {
            let wpm = (180.0 * speed.clamp(0.5, 2.5)) as u32;
            let mut say = Command::new("say");
            if !voice.trim().is_empty() && voice != "OS Default Speech Voice" {
                let name = voice
                    .strip_prefix("macOS ")
                    .unwrap_or(&voice)
                    .split(" (")
                    .next()
                    .unwrap_or_default()
                    .split(" / ")
                    .next()
                    .unwrap_or_default()
                    .trim();
                if !name.is_empty() {
                    say.args(["-v", name]);
                }
            }
            let out = say
                .args([
                    "-r",
                    &wpm.to_string(),
                    "--data-format=LEI16@22050",
                    "-o",
                    &tmp_wav.to_string_lossy(),
                    &text,
                ])
                .output()
                .map_err(|e| TtsError::Synthesis(format!("macOS say error: {e}")))?;
            if !out.status.success() {
                return Err(TtsError::Synthesis(
                    String::from_utf8_lossy(&out.stderr).to_string(),
                ));
            }
        }

        #[cfg(target_os = "linux")]
        {
            let wpm = (165.0 * speed.clamp(0.5, 2.5)) as u32;
            let mut cmd = Command::new("espeak-ng");
            if !voice.trim().is_empty()
                && voice != "OS Default Speech Voice"
                && !voice.starts_with("Linux ")
            {
                let v = voice
                    .split(" (")
                    .next()
                    .unwrap_or_default()
                    .trim();
                if !v.is_empty() {
                    cmd.args(["-v", v]);
                }
            }
            let out = cmd
                .args([
                    "-s",
                    &wpm.to_string(),
                    "-w",
                    &tmp_wav.to_string_lossy(),
                    &text,
                ])
                .output()
                .map_err(|e| {
                    TtsError::Synthesis(format!(
                        "Linux espeak-ng not installed ({e}). Install espeak-ng or configure Cloud TTS."
                    ))
                })?;
            if !out.status.success() {
                return Err(TtsError::Synthesis(
                    String::from_utf8_lossy(&out.stderr).to_string(),
                ));
            }
        }

        let audio = read_wav_to_mono(&tmp_wav);
        let _ = std::fs::remove_file(&tmp_wav);
        audio
    })
    .await
    .map_err(|e| TtsError::Synthesis(e.to_string()))?
}

fn read_wav_to_mono(path: &std::path::Path) -> Result<SynthesizedAudio, TtsError> {
    let mut reader = hound::WavReader::open(path)
        .map_err(|e| TtsError::Synthesis(format!("Failed reading synthesized WAV: {e}")))?;
    let spec = reader.spec();
    let channels = spec.channels.max(1) as usize;
    let raw: Vec<f32> = match spec.sample_format {
        hound::SampleFormat::Float => reader.samples::<f32>().filter_map(Result::ok).collect(),
        hound::SampleFormat::Int => {
            let max_val = ((1i64 << (spec.bits_per_sample.saturating_sub(1))) - 1) as f32;
            reader
                .samples::<i32>()
                .filter_map(Result::ok)
                .map(|s| s as f32 / max_val.max(1.0))
                .collect()
        }
    };
    let pcm_mono = if channels <= 1 {
        raw
    } else {
        let inv = 1.0 / channels as f32;
        raw.chunks_exact(channels)
            .map(|c| c.iter().sum::<f32>() * inv)
            .collect()
    };
    Ok(SynthesizedAudio {
        pcm_mono,
        sample_rate: spec.sample_rate,
    })
}

fn pcm_i16le_to_f32(bytes: &[u8]) -> Vec<f32> {
    let mut out = Vec::with_capacity(bytes.len() / 2);
    for chunk in bytes.chunks_exact(2) {
        let s = i16::from_le_bytes([chunk[0], chunk[1]]);
        out.push(s as f32 / i16::MAX as f32);
    }
    out
}

/// Convenience helper: synthesize speech and play it directly to the selected output / virtual mic!
pub async fn speak_to_device(
    spec: &ModelSpec,
    api_key: Option<&str>,
    text: &str,
    voice: Option<&str>,
    speed: f32,
    output_device: Option<String>,
) -> Result<(), TtsError> {
    let audio = synthesize_with_spec(spec, api_key, text, voice, speed).await?;
    play_speech(audio, output_device).await
}

/// Synthesize preview audio PCM without playing it immediately (so callers can drive an
/// interactive seekbar player with Play / Pause / Stop controls).
pub async fn synthesize_preview_audio(
    engine: &str,
    key: &str,
    text: &str,
    voice: &str,
    model: &str,
    speed: f32,
) -> Result<SynthesizedAudio, TtsError> {
    match engine {
        "system" => synthesize_native_voice(text, speed, voice).await,
        "elevenlabs" | "openai" if key.trim().is_empty() => {
            Err(TtsError::MissingApiKey(engine.into()))
        }
        "elevenlabs" => synthesize_elevenlabs_pcm(key.trim(), text, voice, model).await,
        "openai" => synthesize_openai_pcm(key.trim(), text, voice, speed, model).await,
        _ => Err(TtsError::Synthesis(
            "Voice preview unavailable for this engine".into(),
        )),
    }
}

/// Preview requests never substitute a different provider.
pub async fn preview_voice(
    engine: &str,
    key: &str,
    text: &str,
    voice: &str,
    model: &str,
    speed: f32,
    device: Option<String>,
) -> Result<(), TtsError> {
    let audio = synthesize_preview_audio(engine, key, text, voice, model, speed).await?;
    play_speech(audio, device).await
}

async fn play_speech(
    audio: SynthesizedAudio,
    output_device: Option<String>,
) -> Result<(), TtsError> {
    if audio.pcm_mono.is_empty() {
        return Ok(());
    }
    let dur_ms = (audio.pcm_mono.len() as u64 * 1000) / audio.sample_rate.max(1) as u64;
    tokio::task::spawn_blocking(move || {
        let mut player = st_audio::AudioPlayer::new();
        player
            .load_pcm(&audio.pcm_mono, audio.sample_rate, output_device.as_deref())
            .map_err(TtsError::Synthesis)?;
        player.play();
        std::thread::sleep(std::time::Duration::from_millis(dur_ms + 120));
        Ok::<(), TtsError>(())
    })
    .await
    .map_err(|e| TtsError::Synthesis(e.to_string()))??;
    Ok(())
}

#[test]
fn unavailable_previews_fail_before_playback() {
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    for engine in ["piper", "kokoro", "openai", "elevenlabs"] {
        let result = rt.block_on(preview_voice(
            engine, "", "test", "voice", "model", 1.0, None,
        ));
        assert!(result.is_err(), "{engine}");
    }
}

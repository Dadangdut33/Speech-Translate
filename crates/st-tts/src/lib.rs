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
        let ps = "[Console]::OutputEncoding = [System.Text.Encoding]::UTF8; \
                  Add-Type -AssemblyName System.Speech; \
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
    synthesize_native_voice(text, speed, "", None).await
}

#[cfg(target_os = "windows")]
fn encode_base64(input: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(input.len().div_ceil(3) * 4);
    for chunk in input.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = chunk.get(1).copied().unwrap_or(0) as u32;
        let b2 = chunk.get(2).copied().unwrap_or(0) as u32;
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(TABLE[((n >> 18) & 0x3F) as usize] as char);
        out.push(TABLE[((n >> 12) & 0x3F) as usize] as char);
        if chunk.len() > 1 {
            out.push(TABLE[((n >> 6) & 0x3F) as usize] as char);
        } else {
            out.push('=');
        }
        if chunk.len() > 2 {
            out.push(TABLE[(n & 0x3F) as usize] as char);
        } else {
            out.push('=');
        }
    }
    out
}

/// Detect the dominant non-Latin script language of `text` so OS default voice can auto-pick
/// a matching installed voice (e.g. Microsoft Haruka on Windows or Kyoko on macOS for Japanese).
fn detect_text_script_lang(text: &str) -> Option<&'static str> {
    let mut has_han = false;
    for ch in text.chars() {
        match ch as u32 {
            0x3040..=0x30FF | 0x31F0..=0x31FF => return Some("ja"),
            0xAC00..=0xD7A3 => return Some("ko"),
            0x0400..=0x04FF => return Some("ru"),
            0x0600..=0x06FF => return Some("ar"),
            0x0900..=0x097F => return Some("hi"),
            0x0E00..=0x0E7F => return Some("th"),
            0x0370..=0x03FF => return Some("el"),
            0x4E00..=0x9FFF | 0x3400..=0x4DBF => has_han = true,
            _ => {}
        }
    }
    has_han.then_some("zh")
}

async fn synthesize_native_voice(
    text: &str,
    speed: f32,
    voice: &str,
    lang_hint: Option<&str>,
) -> Result<SynthesizedAudio, TtsError> {
    let text = text.to_string();
    let voice = voice.to_owned();
    let effective_lang = lang_hint
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.eq_ignore_ascii_case("auto"))
        .map(|l| {
            l.split(['-', '_', ' '])
                .next()
                .unwrap_or(l)
                .to_ascii_lowercase()
        })
        .or_else(|| detect_text_script_lang(&text).map(str::to_string));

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
            // Pass UTF-8 text and paths as Base64 so PowerShell 5.1 never mangles Japanese/CJK/Unicode!
            let text_b64 = encode_base64(text.as_bytes());
            let wav_b64 = encode_base64(tmp_wav.to_string_lossy().as_bytes());
            let selection = if !voice.trim().is_empty() && voice != "OS Default Speech Voice" {
                let name = voice.split(" (").next().unwrap_or_default().trim();
                let name_b64 = encode_base64(name.as_bytes());
                format!(
                    "$vname = [System.Text.Encoding]::UTF8.GetString([System.Convert]::FromBase64String('{name_b64}')); \
                     $s.SelectVoice($vname);"
                )
            } else if let Some(ref lang) = effective_lang {
                let lang_clean: String = lang
                    .chars()
                    .filter(|c| c.is_ascii_alphanumeric() || *c == '-')
                    .collect();
                format!(
                    "if ($s.Voice.Culture.TwoLetterISOLanguageName -ine '{lang_clean}') {{ \
                         $match = $s.GetInstalledVoices() | Where-Object {{ $_.Enabled -and $_.VoiceInfo.Culture.TwoLetterISOLanguageName -ieq '{lang_clean}' }} | Select-Object -First 1; \
                         if ($null -ne $match) {{ $s.SelectVoice($match.VoiceInfo.Name); }} \
                     }}"
                )
            } else {
                String::new()
            };
            let ps = format!(
                "$ErrorActionPreference = 'Stop'; \
                 [Console]::OutputEncoding = [System.Text.Encoding]::UTF8; \
                 Add-Type -AssemblyName System.Speech; \
                 $s = New-Object System.Speech.Synthesis.SpeechSynthesizer; \
                 {selection} \
                 $s.Rate = {rate}; \
                 $wav = [System.Text.Encoding]::UTF8.GetString([System.Convert]::FromBase64String('{wav_b64}')); \
                 $txt = [System.Text.Encoding]::UTF8.GetString([System.Convert]::FromBase64String('{text_b64}')); \
                 $s.SetOutputToWaveFile($wav); \
                 $s.Speak($txt); \
                 $s.Dispose();"
            );
            let out = Command::new("powershell")
                .args(["-NoProfile", "-NonInteractive", "-Command", &ps])
                .creation_flags(CREATE_NO_WINDOW)
                .output()
                .map_err(|e| TtsError::Synthesis(format!("Windows SAPI5 error: {e}")))?;
            if !out.status.success() {
                let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
                tracing::warn!(target: "st_tts::system", stderr = %err, "Windows SAPI5 synthesis failed");
                return Err(TtsError::Synthesis(if err.is_empty() {
                    format!("Windows SAPI5 exited with {}", out.status)
                } else {
                    err
                }));
            }
        }

        #[cfg(target_os = "macos")]
        {
            let wpm = (180.0 * speed.clamp(0.5, 2.5)) as u32;
            let mut say = Command::new("say");
            let explicit_name = if !voice.trim().is_empty() && voice != "OS Default Speech Voice" {
                let name = voice
                    .strip_prefix("macOS ")
                    .unwrap_or(&voice)
                    .split(" (")
                    .next()
                    .unwrap_or_default()
                    .split(" / ")
                    .next()
                    .unwrap_or_default()
                    .trim()
                    .to_string();
                (!name.is_empty()).then_some(name)
            } else if let Some(ref lang) = effective_lang {
                list_system_voices().into_iter().find_map(|entry| {
                    let (name, rest) = entry.rsplit_once('(')?;
                    let loc = rest.trim_end_matches(')').trim().to_ascii_lowercase();
                    loc.starts_with(lang.as_str()).then(|| name.trim().to_string())
                })
            } else {
                None
            };
            if let Some(name) = explicit_name {
                say.args(["-v", &name]);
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
                let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
                tracing::warn!(target: "st_tts::system", stderr = %err, "macOS say synthesis failed");
                return Err(TtsError::Synthesis(err));
            }
        }

        #[cfg(target_os = "linux")]
        {
            let wpm = (165.0 * speed.clamp(0.5, 2.5)) as u32;
            let voice_arg = if !voice.trim().is_empty()
                && voice != "OS Default Speech Voice"
                && !voice.starts_with("Linux ")
            {
                let v = voice.split(" (").next().unwrap_or_default().trim();
                (!v.is_empty()).then(|| v.to_string())
            } else {
                effective_lang
                    .as_deref()
                    .map(|l| crate::phonemizer::normalize_espeak_voice(l).to_string())
            };
            let run_espeak = |bin: &str| {
                let mut cmd = Command::new(bin);
                if let Some(ref v) = voice_arg {
                    cmd.args(["-v", v]);
                }
                cmd.args([
                    "-s",
                    &wpm.to_string(),
                    "-w",
                    &tmp_wav.to_string_lossy(),
                    &text,
                ])
                .output()
            };
            let out = match run_espeak("espeak-ng") {
                Ok(out) => out,
                Err(_) => run_espeak("espeak").map_err(|e| {
                    TtsError::Synthesis(format!(
                        "Linux espeak-ng / espeak not installed ({e}). Install espeak-ng or configure another TTS engine."
                    ))
                })?,
            };
            if !out.status.success() {
                let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
                tracing::warn!(target: "st_tts::system", stderr = %err, "Linux espeak-ng synthesis failed");
                return Err(TtsError::Synthesis(err));
            }
        }

        let audio = read_wav_to_mono(&tmp_wav);
        let _ = std::fs::remove_file(&tmp_wav);
        let audio = audio?;
        let peak = audio
            .pcm_mono
            .iter()
            .fold(0.0_f32, |acc, &x| acc.max(x.abs()));
        if audio.pcm_mono.len() < 160 || peak < 1e-4 {
            tracing::warn!(
                target: "st_tts::system",
                voice = %voice,
                lang = ?effective_lang,
                samples = audio.pcm_mono.len(),
                peak,
                "System OS speech voice produced empty or silent WAV"
            );
            return Err(TtsError::Synthesis(format!(
                "The selected OS voice ('{}') produced no speech for this text. Select an installed OS voice that supports this language, or install the language's speech pack in OS Settings.",
                if voice.trim().is_empty() {
                    "OS Default Speech Voice"
                } else {
                    voice.as_str()
                }
            )));
        }
        Ok(audio)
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
    synthesize_preview_audio_with_lang(engine, key, text, voice, model, speed, None).await
}

/// Same as [`synthesize_preview_audio`], with an optional language code hint used by OS System
/// voices when `"OS Default Speech Voice"` is selected.
pub async fn synthesize_preview_audio_with_lang(
    engine: &str,
    key: &str,
    text: &str,
    voice: &str,
    model: &str,
    speed: f32,
    lang_hint: Option<&str>,
) -> Result<SynthesizedAudio, TtsError> {
    match engine {
        "system" => synthesize_native_voice(text, speed, voice, lang_hint).await,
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

pub async fn play_speech(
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
            .load_speech(&audio.pcm_mono, audio.sample_rate, output_device.as_deref())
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

#[test]
fn detects_non_latin_script_languages_for_os_voice_matching() {
    assert_eq!(
        detect_text_script_lang("こんにちは。私の声はこのように聞こえます。"),
        Some("ja")
    );
    assert_eq!(detect_text_script_lang("你好！这是我的声音。"), Some("zh"));
    assert_eq!(detect_text_script_lang("안녕하세요."), Some("ko"));
    assert_eq!(detect_text_script_lang("Здравствуйте!"), Some("ru"));
    assert_eq!(detect_text_script_lang("नमस्ते!"), Some("hi"));
    assert_eq!(detect_text_script_lang("Hello world!"), None);
    #[cfg(target_os = "windows")]
    assert_eq!(
        encode_base64("こんにちは".as_bytes()),
        "44GT44KT44Gr44Gh44Gv"
    );
}

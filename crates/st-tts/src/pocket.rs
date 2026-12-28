//! Kyutai Pocket TTS standalone Rust CLI. Model names, flags and voices follow
//! https://github.com/kyutai-labs/pocket-tts/tree/v4.0.1/rust
use crate::{SynthesizedAudio, TtsError, pcm_i16le_to_f32, play_speech};
use std::{
    path::{Path, PathBuf},
    process::{ExitStatus, Stdio},
    time::Duration,
};
use tokio::{io::AsyncWriteExt, process::Command};

pub const MODELS: &[(&str, &str)] = &[
    ("english", "English"),
    ("english_18m_2026-10", "English · 18M"),
    ("english_7m_2026-10", "English · 7M"),
    ("english_2m_2026-10", "English · 2M"),
    ("english_18m_refl_2026-10", "English · 18M Refl"),
    ("english_7m_refl_2026-10", "English · 7M Refl"),
    ("english_2m_refl_2026-10", "English · 2M Refl"),
    ("english_drifting_26-09", "English · Drifting"),
    ("dutch", "Dutch"),
    ("french", "French"),
    ("german", "German"),
    ("italian", "Italian"),
    ("portuguese", "Portuguese"),
    ("spanish", "Spanish"),
    ("dutch_24l", "Dutch · 24 layers (preview)"),
    ("french_24l", "French · 24 layers (preview)"),
    ("german_24l", "German · 24 layers (preview)"),
    ("italian_24l", "Italian · 24 layers (preview)"),
    ("portuguese_24l", "Portuguese · 24 layers (preview)"),
    ("spanish_24l", "Spanish · 24 layers (preview)"),
];

// Every listed language has all 27 precomputed embeddings in
// kyutai/pocket-tts-without-voice-cloning at the CLI's pinned revision a3055dcb.
pub const VOICES: &[&str] = &[
    "alba",
    "anna",
    "azelma",
    "bill_boerst",
    "caro_davy",
    "charles",
    "cosette",
    "daan",
    "eponine",
    "estelle",
    "eve",
    "fantine",
    "george",
    "giovanni",
    "jane",
    "javert",
    "jean",
    "juergen",
    "lola",
    "marius",
    "mary",
    "michael",
    "paul",
    "peter_yearsley",
    "rafael",
    "stuart_bell",
    "vera",
];

/// Public (ungated) Kyutai voice reference audio prompts usable with any `--config`
/// community Pocket TTS checkpoint via zero-shot voice cloning.
pub const UNGATED_CLONE_VOICE_URLS: &[(&str, &str)] = &[
    ("alba", "hf://kyutai/tts-voices/alba-mackenna/casual.wav"),
    ("anna", "hf://kyutai/tts-voices/vctk/p228_023_enhanced.wav"),
    (
        "cosette",
        "hf://kyutai/tts-voices/expresso/ex04-ex02_confused_001_channel1_499s.wav",
    ),
    (
        "estelle",
        "hf://kyutai/tts-voices/unmute-prod-website/developpeuse-3.wav@1fc7395b7e012e2bbebfca14b942a4ef62ccc899",
    ),
    (
        "marius",
        "hf://kyutai/tts-voices/voice-donations/Selfie.wav",
    ),
    (
        "javert",
        "hf://kyutai/tts-voices/voice-donations/Butter.wav",
    ),
    (
        "jean",
        "hf://kyutai/tts-voices/ears/p010/freeform_speech_01_enhanced.wav",
    ),
    ("vera", "hf://kyutai/tts-voices/vctk/p229_023_enhanced.wav"),
    (
        "fantine",
        "hf://kyutai/tts-voices/vctk/p244_023_enhanced.wav",
    ),
    (
        "charles",
        "hf://kyutai/tts-voices/vctk/p254_023_enhanced.wav",
    ),
    ("paul", "hf://kyutai/tts-voices/vctk/p259_023_enhanced.wav"),
    (
        "eponine",
        "hf://kyutai/tts-voices/vctk/p262_023_enhanced.wav",
    ),
    (
        "azelma",
        "hf://kyutai/tts-voices/vctk/p303_023_enhanced.wav",
    ),
    (
        "george",
        "hf://kyutai/tts-voices/vctk/p315_023_enhanced.wav",
    ),
    ("mary", "hf://kyutai/tts-voices/vctk/p333_023_enhanced.wav"),
    ("jane", "hf://kyutai/tts-voices/vctk/p339_023_enhanced.wav"),
    (
        "michael",
        "hf://kyutai/tts-voices/vctk/p360_023_enhanced.wav",
    ),
    ("eve", "hf://kyutai/tts-voices/vctk/p361_023_enhanced.wav"),
    (
        "bill_boerst",
        "hf://kyutai/tts-voices/voice-zero/bill_boerst.wav",
    ),
    (
        "peter_yearsley",
        "hf://kyutai/tts-voices/voice-zero/peter_yearsley.wav",
    ),
    (
        "stuart_bell",
        "hf://kyutai/tts-voices/voice-zero/stuart_bell.wav",
    ),
    (
        "caro_davy",
        "hf://kyutai/tts-voices/voice-zero/caro_davy.wav",
    ),
];

/// Map a predefined Kyutai voice name (like `"anna"` or `"alba"`) to its public
/// ungated reference audio file on `kyutai/tts-voices` so `--config` community models
/// can clone it instead of failing with `"Cannot use predefined voices"`.
pub fn predefined_voice_audio_url(name: &str) -> Option<&'static str> {
    let key = name.trim();
    UNGATED_CLONE_VOICE_URLS
        .iter()
        .find(|(voice, _)| voice.eq_ignore_ascii_case(key))
        .map(|(_, url)| *url)
}

/// Human-friendly display label for either a built-in voice name or an `hf://`/local voice path.
pub fn voice_display_label(voice: &str) -> String {
    let trimmed = voice.trim();
    if trimmed.is_empty() || trimmed.eq_ignore_ascii_case("default") {
        return "Default voice (alba)".into();
    }
    if trimmed.starts_with("hf://")
        || trimmed.starts_with("http://")
        || trimmed.starts_with("https://")
        || trimmed.contains('/')
        || trimmed.contains('\\')
    {
        let no_rev = trimmed.split('@').next().unwrap_or(trimmed);
        let file = no_rev.rsplit(['/', '\\']).next().unwrap_or(no_rev);
        let stem = Path::new(file)
            .file_stem()
            .and_then(|s| s.to_str())
            .filter(|s| !s.is_empty())
            .unwrap_or(file);
        return format!("{stem} (repo voice)");
    }
    trimmed.to_string()
}

pub fn default_voice(model: &str) -> &'static str {
    match model.split('_').next() {
        Some("dutch") => "daan",
        Some("french") => "estelle",
        Some("german") => "juergen",
        Some("italian") => "giovanni",
        Some("portuguese") => "rafael",
        Some("spanish") => "lola",
        _ => "alba",
    }
}

/// The English 2M model has 112-wide layers. The upstream int8 kernel
/// requires multiples of 32 and rejects this checkpoint at load time.
pub fn supports_int8(model: &str) -> bool {
    !model.starts_with("english_2m_")
}

/// Format an actionable error message from `pocket-tts` stderr output instead of swallowing it.
pub fn format_pocket_failure(status: ExitStatus, stderr: &str) -> String {
    let cleaned_lines: Vec<String> = stderr
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .map(|line| {
            line.strip_prefix("ERROR:")
                .or_else(|| line.strip_prefix("Error:"))
                .map(str::trim)
                .unwrap_or(line)
                .to_string()
        })
        .collect();

    // Prioritize lines containing real error details over INFO/WARNING noise.
    let err_lines: Vec<&str> = stderr
        .lines()
        .map(str::trim)
        .filter(|l| {
            l.starts_with("ERROR:")
                || l.starts_with("Error:")
                || l.starts_with("error:")
                || l.starts_with("Caused by:")
                || l.contains("failed")
                || l.contains("cannot")
                || l.contains("Cannot")
                || l.contains("unknown field")
                || l.contains("missing field")
                || l.contains("401")
                || l.contains("403")
                || l.contains("404")
        })
        .map(|l| {
            l.strip_prefix("ERROR:")
                .or_else(|| l.strip_prefix("Error:"))
                .map(str::trim)
                .unwrap_or(l)
        })
        .collect();

    let raw_detail = if !err_lines.is_empty() {
        err_lines.join(" | ")
    } else if !cleaned_lines.is_empty() {
        cleaned_lines
            .iter()
            .rev()
            .take(3)
            .cloned()
            .collect::<Vec<_>>()
            .into_iter()
            .rev()
            .collect::<Vec<_>>()
            .join(" | ")
    } else {
        String::new()
    };

    let detail: String = if raw_detail.chars().count() > 360 {
        let mut s: String = raw_detail.chars().take(357).collect();
        s.push_str("...");
        s
    } else {
        raw_detail
    };

    if detail.is_empty() {
        return format!(
            "Pocket TTS exited with {status} and produced no error details. Check the installed runtime version, model compatibility, and Hugging Face access."
        );
    }

    let lower = detail.to_ascii_lowercase();
    let hint = if lower.contains("unknown field") || lower.contains("missing field") {
        " (This Hugging Face YAML config is not compatible with the installed pocket-tts CLI schema — try updating the Pocket TTS runtime or using another model.)"
    } else if lower.contains("401")
        || lower.contains("403")
        || lower.contains("gated")
        || lower.contains("unauthorized")
    {
        " (Hugging Face denied access — this repo or voice may be gated/private. Set HF_TOKEN or choose an ungated model/voice.)"
    } else if lower.contains("voice cloning") || lower.contains("without voice cloning") {
        " (This checkpoint lacks the Mimi voice encoder needed to clone audio prompts.)"
    } else if lower.contains("cannot use predefined voices") {
        " (Community --config models require a .wav/.safetensors voice prompt instead of a built-in voice name.)"
    } else if lower.contains("multiple of 32") || lower.contains("quantiz") {
        " (Try turning off the INT8 Reduce memory use toggle for this model.)"
    } else {
        ""
    };

    format!("Pocket TTS failed ({status}): {detail}{hint}")
}

/// If `config_path` is a local YAML downloaded into a model folder alongside its
/// `.safetensors` weights and/or `tokenizer*.model`, write a resolved sibling YAML
/// pointing directly to those local files so `pocket-tts` skips re-downloading them
/// and works offline. Leaves remote `hf://` entries intact when a local file isn't present.
fn resolve_local_pocket_config(config_path: &str) -> (String, Option<PathBuf>) {
    let path = Path::new(config_path);
    if !path.is_file() {
        return (config_path.to_string(), None);
    }
    let Some(dir) = path.parent() else {
        return (config_path.to_string(), None);
    };
    let Ok(raw) = std::fs::read_to_string(path) else {
        return (config_path.to_string(), Some(dir.to_path_buf()));
    };

    let mut changed = false;
    let mut out = String::with_capacity(raw.len() + 128);
    for line in raw.lines() {
        let trimmed = line.trim_start();
        let rewritten = if !trimmed.starts_with('#')
            && (trimmed.starts_with("weights_path:") || trimmed.starts_with("tokenizer_path:"))
        {
            rewrite_hf_yaml_line_if_local(line, dir)
        } else {
            None
        };
        if let Some(new_line) = rewritten {
            changed = true;
            out.push_str(&new_line);
        } else {
            out.push_str(line);
        }
        out.push('\n');
    }

    if changed {
        let stem = path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("config");
        let resolved_path = dir.join(format!("{stem}.resolved.yaml"));
        if std::fs::write(&resolved_path, out).is_ok() {
            return (resolved_path.display().to_string(), Some(dir.to_path_buf()));
        }
    }

    (config_path.to_string(), Some(dir.to_path_buf()))
}

fn rewrite_hf_yaml_line_if_local(line: &str, dir: &Path) -> Option<String> {
    let (key_part, val_part) = line.split_once(':')?;
    let val = val_part.trim().trim_matches('"').trim_matches('\'');
    let hf_rest = val.strip_prefix("hf://")?;
    let without_rev = hf_rest.split('@').next().unwrap_or(hf_rest);
    let leaf = without_rev.rsplit('/').next()?;
    if leaf.is_empty() {
        return None;
    }
    let local_file = dir.join(leaf);
    let meta = std::fs::metadata(&local_file).ok()?;
    if !meta.is_file() || meta.len() == 0 {
        return None;
    }
    // Forward slashes work cleanly in both YAML strings and Rust PathBuf on Windows/Unix.
    let yaml_path = local_file.to_string_lossy().replace('\\', "/");
    Some(format!("{key_part}: \"{yaml_path}\""))
}

pub struct PocketTts {
    pub executable: Option<PathBuf>,
    pub home: PathBuf,
    pub model: String,
    pub voice: String,
    pub quantize: bool,
    /// Sampling temperature passed via `--temperature` (upstream default: `0.3`).
    pub temperature: f32,
    /// Sampler decode steps passed via `--sampler-decode-steps` (upstream default: `1`).
    pub decode_steps: u32,
    /// EOS threshold passed via `--eos-threshold` (upstream default: `-4.0`).
    pub eos_threshold: f32,
    /// Optional extra frames generated after EOS (`0` uses model default).
    pub frames_after_eos: u32,
    pub proxy: Option<String>,
    /// Optional custom Hugging Face endpoint mirror (e.g. `https://hf-mirror.com`).
    pub hf_mirror: Option<String>,
    /// Optional custom YAML config path/URL/hf:// passed via `--config` instead of `--language`.
    pub config_path: Option<String>,
}

impl PocketTts {
    pub fn validate(&self) -> Result<(), TtsError> {
        if self.executable.is_none() {
            return Err(TtsError::Synthesis(
                "Set up Pocket TTS in TTS / S2S settings.".into(),
            ));
        }
        let valid_model = !self.model.is_empty()
            && self
                .model
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"_-".contains(&b));
        if self.config_path.is_none() && (!valid_model || !VOICES.contains(&self.voice.as_str())) {
            return Err(TtsError::Synthesis(
                "Choose a Pocket TTS model and matching voice.".into(),
            ));
        }
        Ok(())
    }

    /// Resolve the `--voice` CLI argument safely for either an official `--language` model
    /// or a community/custom `--config` YAML model.
    pub fn resolve_voice_arg(&self) -> Option<String> {
        let v = self.voice.trim();
        if self.config_path.is_none() {
            return Some(if v.is_empty() {
                default_voice(&self.model).to_string()
            } else {
                v.to_string()
            });
        }
        // Custom/community `--config` models cannot take bare Kyutai predefined voice names
        // (pocket-tts rejects them with "Cannot use predefined voices"). Convert predefined
        // names to their ungated `hf://kyutai/tts-voices/...` reference WAV URL, pass repo/local
        // audio prompts straight through, or omit `--voice` to use pocket-tts's default alba WAV.
        if v.is_empty() || v.eq_ignore_ascii_case("default") {
            return None;
        }
        if v.starts_with("hf://")
            || v.starts_with("http://")
            || v.starts_with("https://")
            || Path::new(v).is_file()
        {
            return Some(v.to_string());
        }
        predefined_voice_audio_url(v).map(str::to_string)
    }

    pub async fn speak(
        &self,
        text: &str,
        speed: f32,
        device: Option<String>,
    ) -> Result<(), TtsError> {
        let audio = self.synthesize_with_speed(text, speed).await?;
        play_speech(audio, device).await
    }

    pub async fn synthesize_with_speed(
        &self,
        text: &str,
        speed: f32,
    ) -> Result<SynthesizedAudio, TtsError> {
        let mut audio = self.synthesize(text).await?;
        // The CPU binary has no speed argument. Use playback rate for the S2S speed control.
        audio.sample_rate = (audio.sample_rate as f32 * speed.clamp(0.5, 2.0)).round() as u32;
        Ok(audio)
    }

    async fn synthesize(&self, text: &str) -> Result<SynthesizedAudio, TtsError> {
        self.validate()?;
        let exe = self
            .executable
            .as_ref()
            .ok_or_else(|| TtsError::ModelNotInstalled("Pocket TTS".into()))?;
        if text.trim().is_empty() {
            return Err(TtsError::Synthesis("Enter text to speak.".into()));
        }
        tokio::fs::create_dir_all(&self.home).await.map_err(|e| {
            TtsError::Synthesis(format!("Cannot create Pocket TTS model folder. {e}"))
        })?;
        let mut cmd = Command::new(exe);
        cmd.env("HF_HOME", &self.home).args(["generate", "--quiet"]);
        if let Some(cfg) = &self.config_path {
            let (resolved_cfg, work_dir) = resolve_local_pocket_config(cfg);
            cmd.args(["--config", &resolved_cfg]);
            if let Some(dir) = work_dir {
                cmd.current_dir(dir);
            }
        } else {
            cmd.args(["--language", &self.model]);
        }
        if let Some(voice_arg) = self.resolve_voice_arg() {
            cmd.args(["--voice", &voice_arg]);
        }
        cmd.args(["--text", "-", "--output-path", "-"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true);
        if let Some(proxy) = &self.proxy {
            cmd.env("HTTPS_PROXY", proxy);
        }
        if let Some(mirror) = self
            .hf_mirror
            .as_deref()
            .map(str::trim)
            .filter(|m| !m.is_empty() && !m.eq_ignore_ascii_case("https://huggingface.co"))
        {
            cmd.env("HF_ENDPOINT", mirror.trim_end_matches('/'));
        }
        if self.quantize && (self.config_path.is_some() || supports_int8(&self.model)) {
            cmd.arg("--quantize");
        }
        let temp = self.temperature.clamp(0.0, 1.5);
        if (temp - 0.3).abs() > 0.005 {
            cmd.args(["--temperature", &format!("{temp:.2}")]);
        }
        let steps = self.decode_steps.clamp(1, 16);
        if steps > 1 {
            cmd.args(["--sampler-decode-steps", &steps.to_string()]);
        }
        let eos = self.eos_threshold.clamp(-10.0, 0.0);
        if (eos - (-4.0)).abs() > 0.05 {
            cmd.args(["--eos-threshold", &format!("{eos:.2}")]);
        }
        if self.frames_after_eos > 0 {
            cmd.args([
                "--frames-after-eos",
                &self.frames_after_eos.min(20).to_string(),
            ]);
        }
        #[cfg(windows)]
        cmd.creation_flags(0x08000000);
        let result = tokio::time::timeout(Duration::from_secs(600), async {
            let mut child = cmd.spawn()?;
            if let Some(mut stdin) = child.stdin.take() {
                stdin.write_all(text.as_bytes()).await?;
            }
            child.wait_with_output().await
        })
        .await
        .map_err(|_| {
            TtsError::Synthesis("Pocket TTS timed out. Check the model download connection.".into())
        })?
        .map_err(|e| TtsError::Synthesis(format!("Cannot run Pocket TTS. {e}")))?;
        if !result.status.success() {
            let stderr_text = String::from_utf8_lossy(&result.stderr);
            if !stderr_text.trim().is_empty() {
                tracing::warn!(
                    target: "st_tts::pocket",
                    status = %result.status,
                    stderr = %stderr_text.trim(),
                    "Pocket TTS CLI exited with error"
                );
            }
            return Err(TtsError::Synthesis(format_pocket_failure(
                result.status,
                &stderr_text,
            )));
        }
        decode_wav(&result.stdout)
    }
}

fn decode_wav(bytes: &[u8]) -> Result<SynthesizedAudio, TtsError> {
    if bytes.len() < 44 || &bytes[..4] != b"RIFF" || &bytes[8..12] != b"WAVE" {
        return Err(TtsError::Synthesis(
            "Pocket TTS returned invalid audio.".into(),
        ));
    }
    let mut offset = 12;
    let mut sample_rate = 0;
    let mut channels = 0;
    let mut bits = 0;
    let mut pcm = None;
    while offset + 8 <= bytes.len() {
        let id = &bytes[offset..offset + 4];
        let size = u32::from_le_bytes(bytes[offset + 4..offset + 8].try_into().unwrap()) as usize;
        offset += 8;
        let end = if id == b"data" && (size == 0 || size == u32::MAX as usize) {
            bytes.len()
        } else {
            offset.saturating_add(size).min(bytes.len())
        };
        let chunk = &bytes[offset..end];
        if id == b"fmt " && chunk.len() >= 16 {
            channels = u16::from_le_bytes([chunk[2], chunk[3]]);
            sample_rate = u32::from_le_bytes(chunk[4..8].try_into().unwrap());
            bits = u16::from_le_bytes([chunk[14], chunk[15]]);
        } else if id == b"data" {
            pcm = Some(chunk);
        }
        offset = end + (size & 1);
    }
    let Some(data) = pcm else {
        return Err(TtsError::Synthesis(
            "Pocket TTS returned empty audio.".into(),
        ));
    };
    if sample_rate == 0 || channels != 1 || bits != 16 {
        return Err(TtsError::Synthesis(
            "Pocket TTS returned an unsupported audio format.".into(),
        ));
    }
    Ok(SynthesizedAudio {
        pcm_mono: pcm_i16le_to_f32(data),
        sample_rate,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_streaming_wav_with_unknown_data_length() {
        let mut wav = Vec::new();
        wav.extend_from_slice(b"RIFF");
        wav.extend_from_slice(&u32::MAX.to_le_bytes());
        wav.extend_from_slice(b"WAVEfmt ");
        wav.extend_from_slice(&16u32.to_le_bytes());
        wav.extend_from_slice(&1u16.to_le_bytes());
        wav.extend_from_slice(&1u16.to_le_bytes());
        wav.extend_from_slice(&24_000u32.to_le_bytes());
        wav.extend_from_slice(&48_000u32.to_le_bytes());
        wav.extend_from_slice(&2u16.to_le_bytes());
        wav.extend_from_slice(&16u16.to_le_bytes());
        wav.extend_from_slice(b"data");
        wav.extend_from_slice(&u32::MAX.to_le_bytes());
        wav.extend_from_slice(&16_384i16.to_le_bytes());
        let audio = decode_wav(&wav).unwrap();
        assert_eq!(audio.sample_rate, 24_000);
        assert_eq!(audio.pcm_mono.len(), 1);
        assert!((audio.pcm_mono[0] - 0.5).abs() < 0.001);
    }

    #[test]
    fn custom_config_converts_predefined_voices_and_preserves_repo_voices() {
        let base = |voice: &str, cfg: Option<&str>| PocketTts {
            executable: Some(PathBuf::from("pocket-tts")),
            home: PathBuf::from("home"),
            model: "english".into(),
            voice: voice.into(),
            quantize: false,
            temperature: 0.3,
            decode_steps: 1,
            eos_threshold: -4.0,
            frames_after_eos: 0,
            proxy: None,
            hf_mirror: None,
            config_path: cfg.map(str::to_string),
        };
        // Official model keeps bare voice name
        assert_eq!(
            base("anna", None).resolve_voice_arg().as_deref(),
            Some("anna")
        );
        // Community --config model translates ungated Kyutai voice name to its public WAV URL
        assert_eq!(
            base("anna", Some("hf://takuma104/pocket-tts-ja/japanese.yaml"))
                .resolve_voice_arg()
                .as_deref(),
            Some("hf://kyutai/tts-voices/vctk/p228_023_enhanced.wav")
        );
        // Repo voice prompt URL passes straight through
        assert_eq!(
            base(
                "hf://takuma104/pocket-tts-ja/voices/female_01.wav",
                Some("hf://takuma104/pocket-tts-ja/japanese.yaml")
            )
            .resolve_voice_arg()
            .as_deref(),
            Some("hf://takuma104/pocket-tts-ja/voices/female_01.wav")
        );
        // Gated Kyutai voice falls back to None (pocket-tts default ungated alba WAV)
        assert_eq!(
            base(
                "giovanni",
                Some("hf://takuma104/pocket-tts-ja/japanese.yaml")
            )
            .resolve_voice_arg(),
            None
        );
    }

    #[test]
    fn local_pocket_config_rewrites_hf_entries_when_sibling_files_exist() {
        let dir = std::env::temp_dir().join(format!("st-pocket-yaml-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let yaml_path = dir.join("japanese.yaml");
        std::fs::write(dir.join("model.safetensors"), b"fake-weights").unwrap();
        std::fs::write(
            &yaml_path,
            "weights_path: hf://takuma104/pocket-tts-ja/japanese/model.safetensors@abc\n\
             flow_lm:\n  lookup_table:\n    tokenizer_path: hf://takuma104/pocket-tts-ja/tokenizer.model@abc\n",
        )
        .unwrap();

        let (resolved, cwd) = resolve_local_pocket_config(yaml_path.to_str().unwrap());
        assert_eq!(cwd.as_deref(), Some(dir.as_path()));
        assert!(resolved.ends_with("japanese.resolved.yaml"));
        let contents = std::fs::read_to_string(&resolved).unwrap();
        assert!(contents.contains("model.safetensors\""));
        assert!(!contents.contains("hf://takuma104/pocket-tts-ja/japanese/model.safetensors"));
        // Tokenizer wasn't downloaded locally, so its hf:// URI remains intact for pocket-tts
        assert!(contents.contains("hf://takuma104/pocket-tts-ja/tokenizer.model@abc"));

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn pocket_failure_surfaces_stderr_and_actionable_hint() {
        #[cfg(windows)]
        let status = std::os::windows::process::ExitStatusExt::from_raw(1);
        #[cfg(unix)]
        let status = std::os::unix::process::ExitStatusExt::from_raw(256);

        let msg = format_pocket_failure(
            status,
            "ERROR: Cannot use predefined voices when the model is not loaded from a config associated with a language.\n",
        );
        assert!(msg.contains("Cannot use predefined voices"));
        assert!(msg.contains("Community --config models"));

        let schema_msg =
            format_pocket_failure(status, "ERROR: unknown field `custom_foo`, expected one of");
        assert!(schema_msg.contains("unknown field `custom_foo`"));
        assert!(schema_msg.contains("YAML config is not compatible"));
    }
}

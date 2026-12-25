//! Kyutai Pocket TTS standalone Rust CLI. Model names, flags and voices follow
//! https://github.com/kyutai-labs/pocket-tts/tree/v4.0.1/rust
use crate::{SynthesizedAudio, TtsError, pcm_i16le_to_f32, play_speech};
use std::{path::PathBuf, process::Stdio, time::Duration};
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

/// Only allow built-in voices. The CLI also accepts URLs and arbitrary paths as voice inputs.
pub struct PocketTts {
    pub executable: Option<PathBuf>,
    pub home: PathBuf,
    pub model: String,
    pub voice: String,
    pub quantize: bool,
    pub proxy: Option<String>,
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

    pub async fn speak(
        &self,
        text: &str,
        speed: f32,
        device: Option<String>,
    ) -> Result<(), TtsError> {
        let mut audio = self.synthesize(text).await?;
        // The CPU binary has no speed argument. Use playback rate for the S2S speed control.
        audio.sample_rate = (audio.sample_rate as f32 * speed.clamp(0.5, 2.0)).round() as u32;
        play_speech(audio, device).await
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
            cmd.args(["--config", cfg]);
        } else {
            cmd.args(["--language", &self.model]);
        }
        cmd.args(["--voice", &self.voice, "--text", "-", "--output-path", "-"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .kill_on_drop(true);
        if let Some(proxy) = &self.proxy {
            cmd.env("HTTPS_PROXY", proxy);
        }
        if self.quantize && supports_int8(&self.model) {
            cmd.arg("--quantize");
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
            return Err(TtsError::Synthesis(format!(
                "Pocket TTS failed ({}). Check the installed version, model access on Hugging Face and available disk space.",
                result.status
            )));
        }
        decode_stream(&result.stdout)
    }
}

// StreamingWavWriter uses a 44-byte mono PCM header with a placeholder frame
// count on stdout. Use the actual byte count and avoid a temporary audio file.
fn decode_stream(bytes: &[u8]) -> Result<SynthesizedAudio, TtsError> {
    let wrong_format = || TtsError::Synthesis("Pocket TTS returned invalid WAV audio.".into());
    if bytes.len() < 46
        || bytes.len() % 2 != 0
        || &bytes[..4] != b"RIFF"
        || &bytes[8..16] != b"WAVEfmt "
        || bytes[20..24] != [1, 0, 1, 0]
        || bytes[34..36] != [16, 0]
        || &bytes[36..40] != b"data"
    {
        return Err(wrong_format());
    }
    let sample_rate = u32::from_le_bytes(bytes[24..28].try_into().map_err(|_| wrong_format())?);
    if !(8000..=96000).contains(&sample_rate) {
        return Err(wrong_format());
    }
    Ok(SynthesizedAudio {
        pcm_mono: pcm_i16le_to_f32(&bytes[44..]),
        sample_rate,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn pocket_requires_known_voices_and_valid_stream() {
        let mut tts = PocketTts {
            executable: Some("pocket-tts".into()),
            home: PathBuf::new(),
            model: String::new(),
            voice: String::new(),
            quantize: false,
            proxy: None,
            config_path: None,
        };
        for &(id, _) in MODELS {
            tts.model = id.into();
            tts.voice = default_voice(id).into();
            assert!(tts.validate().is_ok());
            tts.voice = "estelle".into();
            assert!(tts.validate().is_ok());
        }
        assert_eq!(default_voice("french_24l"), "estelle");
        assert_eq!(VOICES.len(), 27);
        assert!(!supports_int8("english_2m_refl_2026-10"));
        tts.voice = "../sample.wav".into();
        assert!(tts.validate().is_err());
        assert!(decode_stream(b"RIFF").is_err());
        assert!(!supports_int8("english_2m_2026-10"));
        assert!(supports_int8("english_7m_2026-10"));
    }

    #[tokio::test]
    #[ignore = "Requires an offline HF cache and a Pocket TTS binary"]
    async fn pocket_offline_generation() {
        let tts = PocketTts {
            executable: Some(std::env::var_os("ST_POCKET_BIN").unwrap().into()),
            home: std::env::var_os("ST_POCKET_HOME").unwrap().into(),
            model: "english_2m_2026-10".into(),
            voice: "alba".into(),
            quantize: false,
            proxy: None,
            config_path: None,
        };
        let audio = tts
            .synthesize("The train is ready to leave.")
            .await
            .unwrap();
        assert!(audio.pcm_mono.len() > 8000);
        assert!(audio.pcm_mono.iter().any(|s| s.abs() > 0.01));
    }
}

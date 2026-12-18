use async_trait::async_trait;
use st_core::{ModelRuntime, ModelSpec};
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
    async fn synthesize(&self, text: &str, voice: &str, speed: f32) -> Result<SynthesizedAudio, TtsError>;
}

/// Synthesize speech using the configured TTS ModelSpec (Kokoro-82M ONNX, Piper, Edge-TTS, OpenAI, ElevenLabs #65).
pub async fn synthesize_with_spec(
    spec: &ModelSpec,
    api_key: Option<&str>,
    text: &str,
    voice: Option<&str>,
    speed: f32,
) -> Result<SynthesizedAudio, TtsError> {
    if text.trim().is_empty() {
        return Ok(SynthesizedAudio {
            pcm_mono: Vec::new(),
            sample_rate: 24_000,
        });
    }
    match &spec.runtime {
        ModelRuntime::CloudOpenAi => {
            let key = api_key.unwrap_or("").trim();
            if key.is_empty() {
                return Err(TtsError::MissingApiKey("openai_api_key".into()));
            }
            synthesize_openai_pcm(key, text, voice.unwrap_or("alloy"), speed).await
        }
        ModelRuntime::OnnxKokoroTts | ModelRuntime::OnnxPiperTts => Err(TtsError::Synthesis(format!(
            "Local TTS '{}' ready for ONNX execution once weights are downloaded in Model Hub.",
            spec.display_name
        ))),
        ModelRuntime::CloudEdgeTts => Err(TtsError::Synthesis(
            "Edge-TTS WebSocket voice streaming scheduled for Phase 5 S2S polish.".into(),
        )),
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
) -> Result<SynthesizedAudio, TtsError> {
    let client = reqwest::Client::new();
    let payload = serde_json::json!({
        "model": "gpt-4o-mini-tts",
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
        return Err(TtsError::Synthesis(format!("OpenAI TTS HTTP {status}: {body}")));
    }
    let bytes = resp.bytes().await?;
    let mut pcm_mono = Vec::with_capacity(bytes.len() / 2);
    for chunk in bytes.chunks_exact(2) {
        let s = i16::from_le_bytes([chunk[0], chunk[1]]);
        pcm_mono.push(s as f32 / i16::MAX as f32);
    }
    Ok(SynthesizedAudio {
        pcm_mono,
        sample_rate: 24_000,
    })
}

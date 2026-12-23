use crate::{AsrError, AsrOutput, AsrRequest};
use reqwest::multipart::{Form, Part};
use serde::Deserialize;
use st_core::Segment;
use st_models::RuntimeAccelerator;
use std::io::Cursor;

#[derive(Deserialize)]
struct OpenAiVerboseResp {
    #[serde(default)]
    text: String,
    #[serde(default)]
    language: Option<String>,
    #[serde(default)]
    segments: Vec<OpenAiSeg>,
}

#[derive(Deserialize)]
struct OpenAiSeg {
    start: f64,
    end: f64,
    text: String,
}

/// Real async OpenAI-compatible Cloud/Remote ASR client (OpenAI, Groq, self-hosted Faster-Whisper/WhisperX/Colab #79).
pub async fn transcribe_openai_compat(
    base_url: &str,
    model_name: &str,
    api_key: &str,
    pcm_16khz: &[f32],
    req: &AsrRequest,
) -> Result<AsrOutput, AsrError> {
    let wav_bytes = encode_pcm_to_wav_bytes(pcm_16khz)?;
    let endpoint = if req.translate_to_english {
        format!("{}/audio/translations", base_url.trim_end_matches('/'))
    } else {
        format!("{}/audio/transcriptions", base_url.trim_end_matches('/'))
    };

    let file_part = Part::bytes(wav_bytes)
        .file_name("audio.wav")
        .mime_str("audio/wav")
        .map_err(|e| AsrError::Http(e.to_string()))?;

    let mut form = Form::new()
        .part("file", file_part)
        .text("model", model_name.to_string())
        .text("response_format", "verbose_json");

    if !req.translate_to_english && req.source_language != "auto" && !req.source_language.is_empty()
    {
        form = form.text("language", req.source_language.clone());
    }
    if let Some(prompt) = &req.params.initial_prompt {
        if !prompt.trim().is_empty() {
            form = form.text("prompt", prompt.clone());
        }
    }

    let client = reqwest::Client::new();
    let mut http_req = client.post(&endpoint).multipart(form);
    if !api_key.is_empty() {
        http_req = http_req.bearer_auth(api_key);
    }

    let resp = http_req
        .send()
        .await
        .map_err(|e| AsrError::Http(e.to_string()))?;

    let status = resp.status();
    let body = resp
        .text()
        .await
        .map_err(|e| AsrError::Http(e.to_string()))?;
    if !status.is_success() {
        return Err(AsrError::Http(format!("HTTP {status}: {body}")));
    }

    let parsed: OpenAiVerboseResp =
        serde_json::from_str(&body).map_err(|e| AsrError::Inference(format!("Bad JSON: {e}")))?;

    let segments = if !parsed.segments.is_empty() {
        parsed
            .segments
            .into_iter()
            .filter(|s| !s.text.trim().is_empty())
            .map(|s| {
                Segment::new(
                    req.time_offset_ms + (s.start.max(0.0) * 1000.0) as u64,
                    req.time_offset_ms + (s.end.max(0.0) * 1000.0) as u64,
                    s.text.trim().to_string(),
                )
            })
            .collect()
    } else if !parsed.text.trim().is_empty() {
        let dur_ms = (pcm_16khz.len() as u64 * 1000) / 16_000;
        vec![Segment::new(
            req.time_offset_ms,
            req.time_offset_ms + dur_ms,
            parsed.text.trim().to_string(),
        )]
    } else {
        Vec::new()
    };

    Ok(AsrOutput {
        segments,
        detected_language: parsed.language,
        accelerator: RuntimeAccelerator::Cpu,
        inference_ms: 0,
        audio_duration_ms: 0,
    })
}

pub(crate) fn encode_pcm_to_wav_bytes(pcm_16khz: &[f32]) -> Result<Vec<u8>, AsrError> {
    let spec = hound::WavSpec {
        channels: 1,
        sample_rate: 16_000,
        bits_per_sample: 16,
        sample_format: hound::SampleFormat::Int,
    };
    let mut cursor = Cursor::new(Vec::with_capacity(pcm_16khz.len() * 2 + 44));
    {
        let mut writer = hound::WavWriter::new(&mut cursor, spec)
            .map_err(|e| AsrError::Inference(e.to_string()))?;
        for &sample in pcm_16khz {
            let s = (sample.clamp(-1.0, 1.0) * i16::MAX as f32) as i16;
            writer
                .write_sample(s)
                .map_err(|e| AsrError::Inference(e.to_string()))?;
        }
        writer
            .finalize()
            .map_err(|e| AsrError::Inference(e.to_string()))?;
    }
    Ok(cursor.into_inner())
}

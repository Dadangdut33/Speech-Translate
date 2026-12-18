use crate::diarization::OnlineSpeakerClusterer;
use crate::{AsrError, AsrRequest, transcribe_with_spec};
use st_audio::{DecodedAudio, decode_file_to_16khz_mono, segment_decoded_audio};
use st_core::{
    AppConfig, ExportOptions, HallucinationFilter, HallucinationFilterConfig, ModelSource, Profile,
    Transcript, TranslatorKind, export_transcript_to_file, remove_repetitions,
};
use st_models::ModelRegistry;
use st_translate::translate_texts;
use std::path::{Path, PathBuf};
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;

#[derive(Debug, Clone)]
pub struct BatchProgress {
    pub file_path: String,
    pub stage: String,
    pub chunk_index: usize,
    pub total_chunks: usize,
}

#[derive(Debug, Clone)]
pub struct BatchFileResult {
    pub transcript: Transcript,
    pub decoded_audio: DecodedAudio,
    pub exported_paths: Vec<PathBuf>,
}

/// Complete WhisperX-style VAD-chunked batch audio/video pipeline:
/// Decode (Symphonia + native/FFmpeg OPUS #70) → Silence-boundary VAD chunking (#38) →
/// ASR (whisper.cpp / Cloud / ONNX) → Diarization (#72) → Hallucination & Repetition Filters (#83/#89) →
/// Batch Translation (DeepL/Yandex/Google/LLM #74/#86) → Atomic Multi-Format Export (.srt/.vtt/.ass/.lrc/.json).
pub async fn process_media_file(
    path: &Path,
    profile: &Profile,
    config: &AppConfig,
    registry: &ModelRegistry,
    filter: &HallucinationFilter,
    cancel: CancellationToken,
    progress_tx: Option<mpsc::UnboundedSender<BatchProgress>>,
) -> Result<BatchFileResult, AsrError> {
    let file_str = path.display().to_string();
    let send_prog = |stage: &str, idx: usize, total: usize| {
        if let Some(tx) = &progress_tx {
            let _ = tx.send(BatchProgress {
                file_path: file_str.clone(),
                stage: stage.to_string(),
                chunk_index: idx,
                total_chunks: total,
            });
        }
    };

    send_prog("Decoding audio...", 0, 1);
    let path_owned = path.to_path_buf();
    let decoded_audio = tokio::task::spawn_blocking(move || decode_file_to_16khz_mono(&path_owned))
        .await
        .map_err(|e| AsrError::Inference(e.to_string()))?
        .map_err(|e| AsrError::Inference(e.to_string()))?;

    if cancel.is_cancelled() {
        return Err(AsrError::Inference("Cancelled".into()));
    }

    let model_item = registry
        .get(&profile.asr_model_id)
        .ok_or_else(|| AsrError::ModelNotInstalled(profile.asr_model_id.clone()))?;
    let spec = model_item.spec;
    let api_key = match &spec.source {
        ModelSource::CloudApi { api_key_setting, .. } => config
            .translator
            .cloud_api_keys
            .get(api_key_setting)
            .cloned(),
        _ => None,
    };

    send_prog("VAD silence-boundary chunking...", 0, 1);
    let mut vad_cfg = config.audio.vad.clone();
    vad_cfg.max_segment_secs = vad_cfg.max_segment_secs.max(25);
    let chunks = segment_decoded_audio(&decoded_audio.pcm_16khz, vad_cfg);
    let total_chunks = chunks.len().max(1);

    let title = path
        .file_stem()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| "Batch File".into());
    let mut transcript = Transcript::new(title.clone(), profile.source_language.clone());
    transcript.media_path = Some(file_str.clone());
    transcript.asr_model_id = Some(spec.id.clone());
    if profile.enable_translate {
        transcript.target_language = Some(profile.target_language.clone());
        transcript.translator_id = Some(profile.translator.label().to_string());
    }

    let mut diarizer = OnlineSpeakerClusterer::new(0.80, 8);
    let params = profile
        .asr_params_override
        .clone()
        .unwrap_or_else(|| spec.params.clone());

    for (i, (start_ms, _end_ms, pcm_chunk)) in chunks.into_iter().enumerate() {
        if cancel.is_cancelled() {
            return Err(AsrError::Inference("Cancelled".into()));
        }
        send_prog("Transcribing...", i + 1, total_chunks);

        let req = AsrRequest {
            source_language: profile.source_language.clone(),
            translate_to_english: profile.translator == TranslatorKind::WhisperNativeToEnglish,
            time_offset_ms: start_ms,
            params: params.clone(),
        };
        let out = transcribe_with_spec(&spec, registry, api_key.as_deref(), &pcm_chunk, &req).await?;
        let sp_id = if profile.enable_diarization {
            let sig = OnlineSpeakerClusterer::quick_acoustic_signature(&pcm_chunk);
            let id = diarizer.assign(&sig);
            transcript.ensure_speaker(&id);
            Some(id)
        } else {
            None
        };

        for mut seg in out.segments {
            if let Some(ref sid) = sp_id {
                seg.speaker_id = Some(sid.clone());
            }
            transcript.segments.push(seg);
        }
    }

    if config.enable_hallucination_filter {
        let fcfg = HallucinationFilterConfig::default();
        let lang = profile.source_language.clone();
        transcript
            .segments
            .retain(|s| !filter.is_hallucination(&lang, &s.text, &fcfg));
    }
    if config.enable_repetition_removal {
        transcript.segments = remove_repetitions(transcript.segments, 1);
    }

    if profile.enable_translate
        && profile.translator != TranslatorKind::WhisperNativeToEnglish
        && !transcript.segments.is_empty()
    {
        send_prog("Translating...", total_chunks, total_chunks);
        let texts: Vec<String> = transcript.segments.iter().map(|s| s.text.clone()).collect();
        if let Ok(translated) = translate_texts(
            &profile.translator,
            &config.translator,
            &texts,
            &profile.source_language,
            &profile.target_language,
            profile.llm_prompt.as_deref(),
        )
        .await
        {
            for (seg, tl) in transcript.segments.iter_mut().zip(translated.into_iter()) {
                seg.translated_text = Some(tl);
            }
        }
    }

    send_prog("Exporting files...", total_chunks, total_chunks);
    let export_dir = config.paths().exports_dir;
    let opts = ExportOptions {
        use_translated: false,
        bilingual: profile.enable_translate,
        include_speaker_labels: profile.enable_diarization,
        max_chars_per_cue: None,
    };
    let mut exported_paths = Vec::new();
    for fmt in &config.export_formats {
        if let Ok(p) = export_transcript_to_file(&transcript, &export_dir, &title, *fmt, &opts) {
            exported_paths.push(p);
        }
    }

    send_prog("Done", total_chunks, total_chunks);
    Ok(BatchFileResult {
        transcript,
        decoded_audio,
        exported_paths,
    })
}

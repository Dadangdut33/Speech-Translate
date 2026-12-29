use crate::diarization::OnlineSpeakerClusterer;
use crate::{AsrError, AsrRequest, transcribe_with_spec};
use st_audio::{DecodedAudio, decode_file_to_16khz_mono, vad::segment_with_detector};
use st_core::{
    AppConfig, AsrEngineProfile, ExportOptions, HallucinationFilterPack, ModelSource, Transcript,
    TranslatorKind, TranslatorProfile, export_transcript_to_file, is_hallucination_in_packs,
    remove_repetitions,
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
    pub helper_warnings: Vec<String>,
}

/// Complete WhisperX-style VAD-chunked batch audio/video pipeline using the selected
/// per-engine `AsrEngineProfile` and `TranslatorProfile`.
pub async fn process_media_file(
    path: &Path,
    asr_profile: &AsrEngineProfile,
    translator_profile: &TranslatorProfile,
    config: &AppConfig,
    registry: &ModelRegistry,
    packs: &[HallucinationFilterPack],
    cancel: CancellationToken,
    progress_tx: Option<mpsc::UnboundedSender<BatchProgress>>,
    project_title: &str,
    max_words_per_line: usize,
) -> Result<BatchFileResult, AsrError> {
    let started = std::time::Instant::now();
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
        .get(&asr_profile.model_id)
        .ok_or_else(|| AsrError::ModelNotInstalled(asr_profile.model_id.clone()))?;
    let mut spec = model_item.spec;
    if !asr_profile.base_url.trim().is_empty() {
        if let ModelSource::CloudApi {
            ref mut base_url,
            ref mut remote_model_name,
            ..
        } = spec.source
        {
            *base_url = asr_profile.base_url.clone();
            if !asr_profile.remote_model.trim().is_empty() {
                *remote_model_name = asr_profile.remote_model.clone();
            }
        }
    }

    let api_key = if !asr_profile.api_key.trim().is_empty() {
        Some(asr_profile.api_key.clone())
    } else {
        match &spec.source {
            ModelSource::CloudApi {
                api_key_setting, ..
            } => config
                .translator
                .cloud_api_keys
                .get(api_key_setting)
                .cloned(),
            _ => None,
        }
    };

    send_prog("Preprocessing & VAD silence-boundary chunking...", 0, 1);
    let mut processed_pcm = decoded_audio.pcm_16khz.clone();
    if asr_profile.preprocessing.enabled {
        let mut dsp = st_audio::VoicePreprocessor::new(asr_profile.preprocessing.clone(), 16_000);
        dsp.process_buffer(&mut processed_pcm);
    }
    let mut vad_cfg = asr_profile
        .preprocessing
        .to_live_vad_config(asr_profile.enable_vad);
    vad_cfg.max_segment_secs = vad_cfg.max_segment_secs.max(25);
    let mut options = asr_profile.helpers;
    options.silero &= asr_profile.enable_vad;
    options.pyannote &= asr_profile.enable_diarization;
    options.wav2vec2 &= asr_profile.enable_forced_alignment;
    options.mms &= asr_profile.enable_forced_alignment;
    let mut helpers = crate::helpers::SpeechHelpers::load(
        registry,
        options,
        &config.paths().runtimes_dir,
        config.runtime_resolution_mode,
        false,
    );
    let raw = segment_with_detector(&processed_pcm, vad_cfg, helpers.detectors[0].take());
    let mut chunks = Vec::new();
    for (start, _, pcm) in raw {
        if cancel.is_cancelled() {
            return Err(AsrError::Inference("Cancelled".into()));
        }
        for (index, (ms, turn)) in helpers.split_turns(start, pcm).into_iter().enumerate() {
            chunks.push((ms, index > 0, turn));
        }
    }
    let total_chunks = chunks.len().max(1);

    let title = path
        .file_stem()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| "Batch File".into());
    let mut transcript = Transcript::new(project_title, config.source_language.clone());
    let mut run = st_core::BatchRun {
        asr_profile: asr_profile.id.clone(),
        model: match &spec.source {
            ModelSource::CloudApi {
                remote_model_name, ..
            } => remote_model_name.clone(),
            _ => asr_profile.model_id.clone(),
        },
        translator_profile: config
            .enable_translate
            .then(|| translator_profile.id.clone()),
        language: config.source_language.clone(),
        target: config
            .enable_translate
            .then(|| config.target_language.clone()),
        vad: asr_profile.enable_vad,
        diarize: asr_profile.enable_diarization,
        align: asr_profile.params.word_timestamps,
        speaker_labels: asr_profile.enable_diarization
            && asr_profile.diarization.include_labels_in_export,
        formats: config.export_formats.clone(),
        max_words_per_line,
        chunks: chunks.len(),
        size_bytes: tokio::fs::metadata(path)
            .await
            .map(|m| m.len())
            .unwrap_or(0),
        ..Default::default()
    };
    transcript.media_path = Some(file_str.clone());
    transcript.asr_model_id = Some(asr_profile.dropdown_label());
    if config.enable_translate {
        transcript.target_language = Some(config.target_language.clone());
        transcript.translator_id = Some(translator_profile.dropdown_label());
    }

    let mut diarizer = OnlineSpeakerClusterer::new(
        asr_profile.diarization.similarity_threshold,
        asr_profile.diarization.max_speakers,
    );
    let params = asr_profile.params.clone();

    for (i, (start_ms, changed, pcm_chunk)) in chunks.into_iter().enumerate() {
        if cancel.is_cancelled() {
            return Err(AsrError::Inference("Cancelled".into()));
        }
        send_prog("Transcribing...", i + 1, total_chunks);

        let req = AsrRequest {
            source_language: config.source_language.clone(),
            translate_to_english: config.enable_translate
                && translator_profile.kind == TranslatorKind::WhisperNativeToEnglish,
            time_offset_ms: start_ms,
            params: params.clone(),
            runtime_dir: Some(config.paths().runtimes_dir),
            runtime_mode: config.runtime_resolution_mode,
            idle_timeout: config.performance.asr_idle_timeout(),
        };
        let out =
            transcribe_with_spec(&spec, registry, api_key.as_deref(), &pcm_chunk, &req).await?;
        if run.detected_language.is_none() {
            run.detected_language = out.detected_language.clone();
        }
        run.accelerator = format!("{:?}", out.accelerator);
        let sp_id = if asr_profile.enable_diarization {
            let sig = OnlineSpeakerClusterer::quick_acoustic_signature(&pcm_chunk);
            let id = diarizer.assign_turn(&sig, changed);
            transcript.ensure_speaker(&id);
            Some(id)
        } else {
            None
        };

        let language = out
            .detected_language
            .as_deref()
            .unwrap_or(&config.source_language);
        let first = transcript.segments.len();
        for mut seg in out.segments {
            let cleaned = st_core::apply_text_processing(&seg.text, &config.text_processing);
            if cleaned.is_empty()
                || (config.enable_hallucination_filter
                    && is_hallucination_in_packs(
                        packs,
                        &asr_profile.hallucination_pack_ids,
                        language,
                        &cleaned,
                    ))
            {
                continue;
            }
            seg.text = cleaned;
            if let Some(ref sid) = sp_id {
                seg.speaker_id = Some(sid.clone());
            }
            transcript.segments.push(seg);
        }
        helpers.align(
            &mut transcript.segments[first..],
            &pcm_chunk,
            start_ms,
            language,
            req.translate_to_english,
        );
    }

    if config.enable_repetition_removal {
        transcript.segments = remove_repetitions(transcript.segments, 1);
    }

    if config.enable_translate
        && translator_profile.kind != TranslatorKind::WhisperNativeToEnglish
        && !transcript.segments.is_empty()
    {
        send_prog("Translating...", total_chunks, total_chunks);
        let texts: Vec<String> = transcript.segments.iter().map(|s| s.text.clone()).collect();
        let effective_tl_cfg = config_with_translator_profile(
            &config.translation_settings(&config.paths()),
            translator_profile,
        );
        let prompt = (!translator_profile.system_template.trim().is_empty())
            .then_some(translator_profile.system_template.as_str());
        let translated = translate_texts(
            &translator_profile.kind,
            &effective_tl_cfg,
            &texts,
            if config.source_language == "auto"
                && matches!(
                    translator_profile.kind,
                    TranslatorKind::Argos | TranslatorKind::LocalOnnxNmt
                )
            {
                run.detected_language.as_deref().unwrap_or("auto")
            } else {
                &config.source_language
            },
            &config.target_language,
            prompt,
        )
        .await
        .map_err(|e| AsrError::Inference(e.to_string()))?;
        if translated.len() != transcript.segments.len() {
            return Err(AsrError::Inference(
                "The translator returned an incomplete set of cues.".into(),
            ));
        }
        for (seg, tl) in transcript.segments.iter_mut().zip(translated) {
            seg.translated_text = Some(tl);
        }
    }

    run.elapsed_ms = started.elapsed().as_millis() as u64;
    transcript.record_batch_run(run);
    send_prog("Exporting files...", total_chunks, total_chunks);
    let export_dir = config.paths().exports_dir;
    let opts = ExportOptions {
        use_translated: false,
        bilingual: config.enable_translate,
        include_speaker_labels: asr_profile.enable_diarization
            && asr_profile.diarization.include_labels_in_export,
        max_chars_per_cue: None,
        max_words_per_line,
    };
    let mut exported_paths = Vec::new();
    for fmt in &config.export_formats {
        if cancel.is_cancelled() {
            return Err(AsrError::Inference("Cancelled".into()));
        }
        let p = export_transcript_to_file(&transcript, &export_dir, &title, *fmt, &opts)
            .map_err(|e| AsrError::Inference(format!("Export failed: {e}")))?;
        exported_paths.push(p);
    }

    send_prog("Done", total_chunks, total_chunks);
    Ok(BatchFileResult {
        transcript,
        decoded_audio,
        exported_paths,
        helper_warnings: helpers.warnings,
    })
}

/// Overlay a specific `TranslatorProfile` onto `TranslatorConfig` so each profile uses its own
/// API key, base URL, model, and prompt template transparently.
pub fn config_with_translator_profile(
    base: &st_core::TranslatorConfig,
    prof: &TranslatorProfile,
) -> st_core::TranslatorConfig {
    let mut cfg = base.clone();
    match prof.kind {
        TranslatorKind::LocalOnnxNmt => prof.apply_nmt(&mut cfg),
        TranslatorKind::DeepL => {
            if !prof.api_key.trim().is_empty() {
                cfg.deepl_api_key = prof.api_key.clone();
            }
        }
        TranslatorKind::Yandex => {
            if !prof.api_key.trim().is_empty() {
                cfg.yandex_api_key = prof.api_key.clone();
            }
        }
        TranslatorKind::LibreTranslate => {
            if !prof.base_url.trim().is_empty() {
                cfg.libre_url = prof.base_url.clone();
            }
            if !prof.api_key.trim().is_empty() {
                cfg.libre_api_key = prof.api_key.clone();
            }
        }
        TranslatorKind::LlmOpenAiCompat => {
            if !prof.base_url.trim().is_empty() {
                cfg.llm.base_url = prof.base_url.clone();
            }
            if !prof.api_key.trim().is_empty() {
                cfg.llm.api_key = prof.api_key.clone();
            }
            if !prof.model.trim().is_empty() {
                cfg.llm.model = prof.model.clone();
            }
            if !prof.system_template.trim().is_empty() {
                cfg.llm.system_prompt = prof.system_template.clone();
            }
        }
        _ => {}
    }
    cfg
}

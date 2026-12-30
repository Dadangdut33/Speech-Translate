use crate::diarization::OnlineSpeakerClusterer;
use crate::{AsrError, AsrRequest, transcribe_with_spec};
use st_audio::{DecodedAudio, decode_file_to_16khz_mono, vad::segment_with_detector};
use st_core::subtitle::fmt_srt_ts;
use st_core::{
    AppConfig, AsrEngineProfile, DiarizationMethod, ExportOptions, HallucinationFilterPack,
    ModelSource, Transcript, TranslatorKind, TranslatorProfile, export_run_dir,
    export_transcript_to_file, is_hallucination_in_packs, remove_repetitions,
};
use st_models::ModelRegistry;
use st_translate::translate_texts_with_progress;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;

#[derive(Debug, Clone)]
pub struct BatchProgress {
    pub file_path: String,
    pub stage: String,
    pub detail: String,
    /// Wall time since processing this media file began.
    pub elapsed: Duration,
    /// Completed units in the current stage. A zero total indicates an
    /// operation with no measurable intermediate steps.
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
    let started = Instant::now();
    let file_str = path.display().to_string();
    // A cancelled blocking inference may still be winding down. Its callback
    // must not keep the queue's progress receiver alive after this future drops.
    let sender = progress_tx.as_ref().map(mpsc::UnboundedSender::downgrade);
    let file = file_str.clone();
    let report = move |stage: &str, idx: usize, total: usize, detail: String| {
        if let Some(tx) = sender.as_ref().and_then(mpsc::WeakUnboundedSender::upgrade) {
            let _ = tx.send(BatchProgress {
                file_path: file.clone(),
                stage: stage.to_string(),
                detail,
                elapsed: started.elapsed(),
                chunk_index: idx,
                total_chunks: total,
            });
        }
    };

    report(
        "Decoding",
        0,
        0,
        "Converting media to 16 kHz mono audio".into(),
    );
    let path_owned = path.to_path_buf();
    let decoded_audio = tokio::task::spawn_blocking(move || decode_file_to_16khz_mono(&path_owned))
        .await
        .map_err(|e| AsrError::Inference(e.to_string()))?
        .map_err(|e| AsrError::Inference(e.to_string()))?;
    report(
        "Decoding",
        0,
        0,
        format!(
            "Audio ready · {} · {} samples",
            fmt_srt_ts(decoded_audio.duration_ms),
            decoded_audio.pcm_16khz.len()
        ),
    );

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

    let mut processed_pcm = decoded_audio.pcm_16khz.clone();
    if asr_profile.preprocessing.enabled {
        report("Preparing", 0, 0, "Applying voice preprocessing".into());
        let mut dsp = st_audio::VoicePreprocessor::new(asr_profile.preprocessing.clone(), 16_000);
        dsp.process_buffer(&mut processed_pcm);
    }
    let mut vad_cfg = asr_profile
        .preprocessing
        .to_live_vad_config(asr_profile.enable_vad);
    vad_cfg.max_segment_secs = vad_cfg.max_segment_secs.max(25);
    let mut options = asr_profile.helpers;
    options.silero &= asr_profile.enable_vad;
    let diar_method = asr_profile.diarization.method;
    let pyannote_available = asr_profile.enable_diarization
        && crate::helpers::has_helper_model(registry, crate::helpers::PYANNOTE)
        && st_models::find_managed_onnx_dylib(
            &config.paths().runtimes_dir,
            config.runtime_resolution_mode,
            false,
        )
        .is_some();
    options.pyannote = match diar_method {
        DiarizationMethod::Auto => {
            asr_profile.enable_diarization && (options.pyannote || pyannote_available)
        }
        DiarizationMethod::Voiceprint => false,
        DiarizationMethod::Classic => options.pyannote && asr_profile.enable_diarization,
    };
    options.wav2vec2 &= asr_profile.enable_forced_alignment;
    options.mms &= asr_profile.enable_forced_alignment;
    if options != Default::default() {
        report("Preparing", 0, 0, "Loading speech helpers".into());
    }
    let mut helpers = crate::helpers::SpeechHelpers::load(
        registry,
        options,
        &config.paths().runtimes_dir,
        config.runtime_resolution_mode,
        false,
    );
    if asr_profile.enable_diarization {
        let mode_detail = match (diar_method, options.pyannote) {
            (DiarizationMethod::Auto, true) => "Auto (Pyannote turns + Formant & Pitch voiceprint)",
            (DiarizationMethod::Auto, false) => "Auto (Formant & Pitch voiceprint)",
            (DiarizationMethod::Voiceprint, _) => "Voiceprint (Formant & Pitch)",
            (DiarizationMethod::Classic, true) => "Classic (Pyannote turns + fast acoustic)",
            (DiarizationMethod::Classic, false) => "Classic (Fast acoustic)",
        };
        report(
            "Preparing",
            0,
            0,
            format!(
                "Speaker identification · {mode_detail} · max {} · sens {:.2}",
                asr_profile.diarization.max_speakers, asr_profile.diarization.similarity_threshold
            ),
        );
    }
    let method = if !asr_profile.enable_vad {
        "Splitting audio without voice detection"
    } else if helpers.detectors[0].is_some() {
        "Finding speech with Silero VAD"
    } else {
        "Finding speech with energy VAD"
    };
    report("Preparing", 0, 0, method.into());
    let raw = segment_with_detector(&processed_pcm, vad_cfg, helpers.detectors[0].take());
    let regions = raw.len();
    let mut chunks = Vec::new();
    for (region, (start, _, pcm)) in raw.into_iter().enumerate() {
        if cancel.is_cancelled() {
            return Err(AsrError::Inference("Cancelled".into()));
        }
        if options.pyannote && region % 10 == 0 {
            report(
                "Preparing",
                region,
                regions,
                "Checking audio for speaker changes".into(),
            );
        }
        for (index, (ms, turn)) in helpers.split_turns(start, pcm).into_iter().enumerate() {
            chunks.push((ms, index > 0, turn));
        }
    }
    let total_chunks = chunks.len();
    report(
        "Preparing",
        regions,
        regions,
        format!("Audio regions {regions} · Recognition chunks {total_chunks}"),
    );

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
        diarization_method: asr_profile.enable_diarization.then_some(diar_method),
        diarization_max_speakers: asr_profile
            .enable_diarization
            .then_some(asr_profile.diarization.max_speakers),
        diarization_sensitivity_pct: asr_profile.enable_diarization.then_some(
            (asr_profile.diarization.similarity_threshold * 100.0)
                .round()
                .clamp(10.0, 99.0) as u8,
        ),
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
    let mut turn_change_starts_ms: std::collections::HashSet<u64> =
        std::collections::HashSet::new();
    let params = asr_profile.params.clone();

    for (i, (start_ms, changed, pcm_chunk)) in chunks.into_iter().enumerate() {
        if cancel.is_cancelled() {
            return Err(AsrError::Inference("Cancelled".into()));
        }
        if changed {
            turn_change_starts_ms.insert(start_ms);
        }
        let chunk_speaker =
            if asr_profile.enable_diarization && diar_method == DiarizationMethod::Classic {
                let sig = OnlineSpeakerClusterer::classic_acoustic_signature(&pcm_chunk);
                let sp_id = diarizer.assign_turn(&sig, changed);
                transcript.ensure_speaker(&sp_id);
                Some(sp_id)
            } else {
                None
            };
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
        let end_ms = start_ms + pcm_chunk.len() as u64 / 16;
        let action = if req.translate_to_english {
            "Translating to English"
        } else {
            "Recognizing"
        };
        report(
            "Transcribing",
            i,
            total_chunks,
            format!(
                "{action} {} – {} · {} · {}",
                fmt_srt_ts(start_ms),
                fmt_srt_ts(end_ms),
                asr_profile.backend.label(),
                run.model
            ),
        );
        let chunk_start = Instant::now();
        let out =
            transcribe_with_spec(&spec, registry, api_key.as_deref(), &pcm_chunk, &req).await?;
        if run.detected_language.is_none() {
            run.detected_language = out.detected_language.clone();
        }
        run.accelerator = format!("{:?}", out.accelerator);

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
            if let Some(ref sp) = chunk_speaker {
                seg.speaker_id = Some(sp.clone());
            }
            transcript.segments.push(seg);
        }
        if (options.wav2vec2 || options.mms)
            && !req.translate_to_english
            && first < transcript.segments.len()
        {
            report(
                "Transcribing",
                i,
                total_chunks,
                format!(
                    "Checking word alignment · {language} · Cues {}",
                    transcript.segments.len() - first
                ),
            );
        }
        helpers.align(
            &mut transcript.segments[first..],
            &pcm_chunk,
            start_ms,
            language,
            req.translate_to_english,
        );
        let cues = &transcript.segments[first..];
        let timed: usize = cues.iter().map(|seg| seg.words.len()).sum();
        report(
            "Transcribing",
            i + 1,
            total_chunks,
            format!(
                "Chunk {} complete · Cues {} · Timed words {timed} · {language} · {} · {:.2} s",
                i + 1,
                cues.len(),
                run.accelerator,
                chunk_start.elapsed().as_secs_f64()
            ),
        );
    }

    if config.enable_repetition_removal {
        let before = transcript.segments.len();
        transcript.segments = remove_repetitions(transcript.segments, 1);
        report(
            "Transcribing",
            total_chunks,
            total_chunks,
            format!(
                "Repetition filter · Cues {before} → {}",
                transcript.segments.len()
            ),
        );
    }

    // Apply max_words_per_line directly to transcript cues BEFORE diarization & translation
    // so both the Subtitle Editor and translators receive properly sized cues instead of
    // multi-sentence walls of text.
    if max_words_per_line > 0 && !transcript.segments.is_empty() {
        let before = transcript.segments.len();
        transcript.segments = apply_batch_word_limit(transcript.segments, max_words_per_line);
        if transcript.segments.len() != before {
            report(
                "Transcribing",
                total_chunks,
                total_chunks,
                format!(
                    "Split cues to max {max_words_per_line} words · Cues {before} → {}",
                    transcript.segments.len()
                ),
            );
        }
    }

    // Assign speakers per finalized cue for Voiceprint/Auto modes using each cue's actual
    // PCM slice so back-and-forth speakers inside long VAD chunks separate cleanly.
    // Classic mode already tagged each chunk during recognition.
    if asr_profile.enable_diarization && !transcript.segments.is_empty() {
        if diar_method != DiarizationMethod::Classic {
            assign_batch_speakers(
                &mut transcript,
                &processed_pcm,
                &mut diarizer,
                &turn_change_starts_ms,
            );
        }
        report(
            "Transcribing",
            total_chunks,
            total_chunks,
            format!(
                "Speaker identification complete ({}) · {} speaker{}",
                diar_method.short_label(),
                transcript.speakers.len(),
                if transcript.speakers.len() == 1 {
                    ""
                } else {
                    "s"
                }
            ),
        );
    }

    if config.enable_translate
        && translator_profile.kind != TranslatorKind::WhisperNativeToEnglish
        && !transcript.segments.is_empty()
    {
        let texts: Vec<String> = transcript.segments.iter().map(|s| s.text.clone()).collect();
        let effective_tl_cfg = config_with_translator_profile(
            &config.translation_settings(&config.paths()),
            translator_profile,
        );
        let prompt = (!translator_profile.system_template.trim().is_empty())
            .then_some(translator_profile.system_template.as_str());
        let source = if config.source_language == "auto"
            && matches!(
                translator_profile.kind,
                TranslatorKind::Argos | TranslatorKind::LocalOnnxNmt
            ) {
            run.detected_language.as_deref().unwrap_or("auto")
        } else {
            &config.source_language
        };
        let count = texts.len();
        report(
            "Translating",
            0,
            count,
            format!(
                "{} · {source} → {} · Cues {count}",
                translator_profile.kind.label(),
                config.target_language
            ),
        );
        let intermediate = report.clone();
        let translated = translate_texts_with_progress(
            &translator_profile.kind,
            &effective_tl_cfg,
            &texts,
            source,
            &config.target_language,
            prompt,
            progress_tx.as_ref().map(|_| {
                Box::new(move |done: usize| {
                    if done < count {
                        intermediate(
                            "Translating",
                            done,
                            count,
                            format!("Translated {done} · Remaining {}", count - done),
                        );
                    }
                }) as st_translate::TranslationProgress
            }),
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
        report(
            "Translating",
            count,
            count,
            format!("Matched translations to cues · {count}/{count}"),
        );
    }

    run.elapsed_ms = started.elapsed().as_millis() as u64;
    transcript.record_batch_run(run);
    let export_root = config.paths().exports_dir;
    let run_export_dir = export_run_dir(&export_root, &title);
    let opts = ExportOptions {
        use_translated: false,
        bilingual: config.enable_translate,
        include_speaker_labels: asr_profile.enable_diarization
            && asr_profile.diarization.include_labels_in_export,
        max_chars_per_cue: None,
        max_words_per_line,
    };
    let mut exported_paths = Vec::new();
    let formats = config.export_formats.len();
    if formats > 0 {
        let folder_name = run_export_dir
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("exports");
        report(
            "Exporting",
            0,
            formats,
            format!(
                "Writing subtitles → {folder_name} · Cues {} · Formats {formats}",
                transcript.segments.len()
            ),
        );
    }
    for fmt in &config.export_formats {
        if cancel.is_cancelled() {
            return Err(AsrError::Inference("Cancelled".into()));
        }
        let p = export_transcript_to_file(&transcript, &run_export_dir, &title, *fmt, &opts)
            .map_err(|e| AsrError::Inference(format!("Export failed: {e}")))?;
        exported_paths.push(p);
        report(
            "Exporting",
            exported_paths.len(),
            formats,
            format!("Saved {}", fmt.extension().to_uppercase()),
        );
    }

    Ok(BatchFileResult {
        transcript,
        decoded_audio,
        exported_paths,
        helper_warnings: helpers.warnings,
    })
}

/// Split overly long ASR segments to respect `max_words_per_line` inside the saved
/// transcript itself (preserving word timings and punctuation breaks).
fn apply_batch_word_limit(
    segments: Vec<st_core::Segment>,
    max_words_per_line: usize,
) -> Vec<st_core::Segment> {
    if max_words_per_line == 0 || segments.is_empty() {
        return segments;
    }
    let limits = st_core::regroup::Limits {
        words: max_words_per_line,
        duration_ms: u64::MAX / 2,
        join_gap_ms: None,
    };
    limits.preview(&segments).cues
}

/// Assigns speaker IDs per finalized cue from each cue's corresponding 16 kHz PCM window.
fn assign_batch_speakers(
    transcript: &mut Transcript,
    pcm_16khz: &[f32],
    diarizer: &mut OnlineSpeakerClusterer,
    turn_change_starts_ms: &std::collections::HashSet<u64>,
) {
    let total_samples = pcm_16khz.len();
    for i in 0..transcript.segments.len() {
        let (start_ms, end_ms) = (
            transcript.segments[i].start_ms,
            transcript.segments[i].end_ms,
        );
        let s_idx = ((start_ms as usize) * 16).min(total_samples);
        let e_idx = ((end_ms as usize) * 16).min(total_samples);
        let (slice_start, slice_end) = if e_idx.saturating_sub(s_idx) >= 6_400 {
            (s_idx, e_idx)
        } else {
            let mid = (s_idx + e_idx) / 2;
            let a = mid.saturating_sub(4_000);
            let b = (a + 8_000).min(total_samples);
            (a, b)
        };
        let audio_slice = &pcm_16khz[slice_start..slice_end];
        let changed = turn_change_starts_ms
            .iter()
            .any(|&ts| start_ms.abs_diff(ts) <= 350);
        let sig = OnlineSpeakerClusterer::quick_acoustic_signature(audio_slice);
        let sp_id = diarizer.assign_turn(&sig, changed);
        transcript.ensure_speaker(&sp_id);
        transcript.segments[i].speaker_id = Some(sp_id);
    }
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

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn progress_measures_decoded_media_before_a_missing_model_error() {
        let root = std::env::temp_dir().join(uuid::Uuid::new_v4().to_string());
        std::fs::create_dir_all(&root).unwrap();
        let wav = root.join("input.wav");
        let mut writer = hound::WavWriter::create(
            &wav,
            hound::WavSpec {
                channels: 1,
                sample_rate: 16_000,
                bits_per_sample: 16,
                sample_format: hound::SampleFormat::Int,
            },
        )
        .unwrap();
        for _ in 0..16_000 {
            writer.write_sample(0_i16).unwrap();
        }
        writer.finalize().unwrap();
        let registry = ModelRegistry::load(root.join("models.json"), root.clone());
        let asr: AsrEngineProfile = serde_json::from_value(serde_json::json!({
            "id": "test", "name": "test", "backend": "whisper_cpp", "model_id": "missing",
            "api_key": "private"
        }))
        .unwrap();
        let (tx, mut rx) = mpsc::unbounded_channel();
        let result = process_media_file(
            &wav,
            &asr,
            st_core::ProfileStore::default().active_translator(),
            &AppConfig::default(),
            &registry,
            &[],
            CancellationToken::new(),
            Some(tx),
            "private",
            10,
        )
        .await;
        std::fs::remove_dir_all(&root).unwrap();
        assert!(matches!(result, Err(AsrError::ModelNotInstalled(_))));
        let start = rx.try_recv().unwrap();
        let ready = rx.try_recv().unwrap();
        assert_eq!(start.stage, "Decoding");
        assert_eq!(start.total_chunks, 0);
        assert!(ready.detail.contains("16000 samples"));
        assert!(!ready.detail.contains("private"));
        assert!(ready.elapsed >= start.elapsed);
        assert!(rx.is_closed() && rx.is_empty());
    }

    #[test]
    fn batch_word_limit_and_per_cue_diarization_split_and_identify_speakers() {
        let long = st_core::Segment::new(
            0,
            4000,
            "one two three four five six seven eight nine ten eleven twelve",
        );
        let split = apply_batch_word_limit(vec![long], 5);
        assert!(split.len() >= 3, "expected >=3 cues for 12 words at max 5");
        assert!(
            split
                .iter()
                .all(|seg| seg.text.split_whitespace().count() <= 5),
            "every cue must respect max_words_per_line=5: {split:?}"
        );

        // Two distinct synthetic voices across a 4-second PCM buffer (first 2s low, last 2s high).
        let mut pcm = Vec::with_capacity(16_000 * 4);
        for i in 0..(16_000 * 2) {
            let t = i as f32 / 16_000.0;
            pcm.push(
                ((2.0 * std::f32::consts::PI * 110.0 * t).sin()
                    + 0.7 * (2.0 * std::f32::consts::PI * 520.0 * t).sin())
                    * 0.25,
            );
        }
        for i in 0..(16_000 * 2) {
            let t = i as f32 / 16_000.0;
            pcm.push(
                ((2.0 * std::f32::consts::PI * 235.0 * t).sin()
                    + 0.7 * (2.0 * std::f32::consts::PI * 1950.0 * t).sin())
                    * 0.25,
            );
        }
        let mut tr = Transcript::new("Two Speakers", "en");
        tr.segments = split;
        let mut diarizer = OnlineSpeakerClusterer::new(0.82, 6);
        assign_batch_speakers(&mut tr, &pcm, &mut diarizer, &Default::default());
        assert!(
            tr.speakers.len() >= 2,
            "expected at least 2 speakers detected, got {:?}",
            tr.speakers
        );
        assert_ne!(
            tr.segments.first().unwrap().speaker_id,
            tr.segments.last().unwrap().speaker_id
        );
    }
}

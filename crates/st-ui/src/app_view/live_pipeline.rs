use super::*;

pub(crate) fn enqueue_speech(
    queue: &mut std::collections::VecDeque<st_audio::CapturedSegment>,
    chunk: st_audio::CapturedSegment,
) {
    // Only the tail can contain previews. Preserve finalized order, and both input lanes.
    for i in (0..queue.len()).rev() {
        if !queue[i].is_partial {
            break;
        }
        if queue[i].input_source == chunk.input_source {
            queue.remove(i);
            break;
        }
    }
    if chunk.is_partial {
        queue.push_back(chunk);
    } else {
        let pos = queue
            .iter()
            .rposition(|c| !c.is_partial)
            .map_or(0, |i| i + 1);
        queue.insert(pos, chunk);
    }
}

/// Keep all finalized utterances and only the newest pending prediction per input.
pub(crate) fn pending_speech(
    first: st_audio::CapturedSegment,
    rx: &mut tokio::sync::mpsc::UnboundedReceiver<st_audio::CapturedSegment>,
) -> impl Iterator<Item = st_audio::CapturedSegment> + use<> {
    let mut queue = std::collections::VecDeque::new();
    for chunk in std::iter::once(first).chain(std::iter::from_fn(|| rx.try_recv().ok())) {
        enqueue_speech(&mut queue, chunk);
    }
    queue.into_iter()
}

/// Runs a fast rolling hypothesis transcription on an in-progress utterance BEFORE silence ends it,
/// updating `live_partial_text` (and `live_partial_translated` for native Whisper-to-EN) smoothly
/// without duplicating history entries or triggering TTS/S2S early.
pub(super) async fn process_live_partial(
    state: &Arc<Mutex<AppState>>,
    captured: st_audio::CapturedSegment,
    cancel: &CancellationToken,
) {
    let (
        spec,
        registry,
        api_key,
        asr_profile,
        tl_kind,
        enable_translate,
        source_lang,
        hal_packs,
        use_filter,
        text_proc_cfg,
        rt_dir,
        rt_mode,
        idle_timeout,
        reset,
    ) = {
        let mut s = state.lock();
        if cancel.is_cancelled() || !s.is_recording || s.is_paused || !s.config.true_live_streaming
        {
            return;
        }
        let Some(mut asr_prof) = s.profiles.active_asr().cloned() else {
            return;
        };
        asr_prof.params.word_timestamps = false;
        let active_tl_id = s.profiles.active_translator_profile_id.clone();
        let (tl_kind_resolved, _) = s.resolve_translator_by_id(&active_tl_id);
        let Some(mut model) = s.registry.get(&asr_prof.model_id) else {
            return;
        };
        if !asr_prof.base_url.is_empty() {
            if let ModelSource::CloudApi {
                ref mut base_url,
                ref mut remote_model_name,
                ..
            } = model.spec.source
            {
                *base_url = asr_prof.base_url.trim_end_matches('/').to_string();
                if !asr_prof.remote_model.is_empty() {
                    *remote_model_name = asr_prof.remote_model.clone();
                }
            }
        }
        let key = if !asr_prof.api_key.is_empty() {
            Some(asr_prof.api_key.clone())
        } else {
            match &model.spec.source {
                ModelSource::CloudApi {
                    api_key_setting, ..
                } => s
                    .config
                    .translator
                    .cloud_api_keys
                    .get(api_key_setting)
                    .cloned(),
                _ => None,
            }
        };
        let src_lang = resolve_language_key(
            &s.config.language_key_overrides,
            asr_prof.backend.short_tag(),
            &active_tl_id,
            &s.config.source_language,
        );
        s.live_stage = Some("Live predicting...".into());
        s.notify_ui();
        (
            model.spec,
            s.registry.clone(),
            key,
            asr_prof,
            tl_kind_resolved,
            s.config.enable_translate,
            src_lang,
            s.hallucination_packs.clone(),
            s.config.enable_hallucination_filter,
            s.config.text_processing.clone(),
            s.paths.runtimes_dir.clone(),
            s.config.runtime_resolution_mode,
            s.config.performance.asr_idle_timeout(),
            s.diarizer_reset_gen
                .load(std::sync::atomic::Ordering::Relaxed),
        )
    };

    let whisper_tr = enable_translate && tl_kind == TranslatorKind::WhisperNativeToEnglish;
    let req = AsrRequest {
        source_language: source_lang.clone(),
        translate_to_english: whisper_tr,
        time_offset_ms: captured.start_ms,
        params: asr_profile.params,
        runtime_dir: Some(rt_dir),
        runtime_mode: rt_mode,
        idle_timeout,
    };

    if let Ok(out) = transcribe_with_spec(
        &spec,
        &registry,
        api_key.as_deref(),
        &captured.pcm_16khz,
        &req,
    )
    .await
    {
        let mut combined: Vec<String> = Vec::new();
        let lang = out.detected_language.as_deref().unwrap_or(&source_lang);
        for seg in out.segments {
            let clean = st_core::apply_text_processing(&seg.text, &text_proc_cfg);
            if clean.is_empty() {
                continue;
            }
            if use_filter
                && is_hallucination_in_packs(
                    &hal_packs,
                    &asr_profile.hallucination_pack_ids,
                    lang,
                    &clean,
                )
            {
                continue;
            }
            combined.push(clean);
        }
        let text = combined.join(" ");
        let mut s = state.lock();
        if cancel.is_cancelled()
            || !s.is_recording
            || s.is_paused
            || !s.config.true_live_streaming
            || reset
                != s.diarizer_reset_gen
                    .load(std::sync::atomic::Ordering::Relaxed)
            || s.profiles
                .active_asr()
                .is_none_or(|a| a.model_id != spec.id)
        {
            return;
        }
        s.live_last_inference_ms = Some(out.inference_ms);
        if text.is_empty() {
            s.partial(captured.input_source, None, whisper_tr);
            s.live_stage = Some("Listening...".into());
        } else {
            if whisper_tr {
                if !s.config.enable_translate {
                    return;
                }
                s.partial(captured.input_source, Some(text), true);
            } else {
                s.predict_translation(Arc::downgrade(state), captured.input_source, text, cancel);
            }
            s.live_stage = Some(format!("Streaming · {} ms", out.inference_ms));
        }
        s.notify_ui();
    }
}

pub(super) async fn process_live_segment(
    state: &Arc<Mutex<AppState>>,
    diarizer: &mut OnlineSpeakerClusterer,
    captured: st_audio::CapturedSegment,
    cancel: &CancellationToken,
    helpers: &mut st_asr::helpers::SpeechHelpers,
    changed: bool,
    outputs: &super::live_outputs::LiveOutputs,
) {
    let dictation = {
        let mut s = state.lock();
        if cancel.is_cancelled() {
            return;
        }
        s.finish_prediction(captured.input_source);
        s.dictation.clone()
    };
    let initial_destination = dictation.destination_at_start().await;
    let (
        spec,
        registry,
        api_key,
        asr_profile,
        tl_profile,
        tl_cfg,
        source_lang,
        target_lang,
        enable_translate,
        s2s_cfg,
        speech_output,
        hal_packs,
        use_filter,
        use_dedupe,
        text_proc_cfg,
        rt_dir,
        rt_mode,
        idle_timeout,
    ) = {
        let mut s = state.lock();
        if cancel.is_cancelled() {
            return;
        }
        let Some(mut asr_prof) = s.profiles.active_asr().cloned() else {
            return;
        };
        // Apply session-only runtime overrides (never modifies saved profile!)
        asr_prof.enable_vad = s.effective_vad();
        asr_prof.enable_forced_alignment = s.effective_word_alignment();
        asr_prof.enable_diarization = s.effective_diarization();
        asr_prof.params.word_timestamps = asr_prof.enable_forced_alignment;
        let active_tl_id = s.profiles.active_translator_profile_id.clone();
        let (tl_kind_resolved, mut tl_prof) = s.resolve_translator_by_id(&active_tl_id);
        tl_prof.kind = tl_kind_resolved;

        let Some(mut model) = s.registry.get(&asr_prof.model_id) else {
            return;
        };
        if !asr_prof.base_url.is_empty() {
            if let ModelSource::CloudApi {
                ref mut base_url,
                ref mut remote_model_name,
                ..
            } = model.spec.source
            {
                *base_url = asr_prof.base_url.trim_end_matches('/').to_string();
                if !asr_prof.remote_model.is_empty() {
                    *remote_model_name = asr_prof.remote_model.clone();
                }
            }
        }
        let key = if !asr_prof.api_key.is_empty() {
            Some(asr_prof.api_key.clone())
        } else {
            match &model.spec.source {
                ModelSource::CloudApi {
                    api_key_setting, ..
                } => s
                    .config
                    .translator
                    .cloud_api_keys
                    .get(api_key_setting)
                    .cloned(),
                _ => None,
            }
        };

        s.live_queue_depth += 1;
        s.live_stage = Some("Transcribing speech...".into());
        s.notify_ui();
        let effective_tl_cfg = build_translator_config_from_profile(
            &s.config.translation_settings(&s.paths),
            &tl_prof,
        );
        let src_lang = resolve_language_key(
            &s.config.language_key_overrides,
            asr_prof.backend.short_tag(),
            &active_tl_id,
            &s.config.source_language,
        );
        let tgt_lang = resolve_language_key(
            &s.config.language_key_overrides,
            asr_prof.backend.short_tag(),
            &active_tl_id,
            &s.config.target_language,
        );

        (
            model.spec,
            s.registry.clone(),
            key,
            asr_prof,
            tl_prof,
            effective_tl_cfg,
            src_lang,
            tgt_lang,
            s.config.enable_translate,
            s.config.s2s.clone(),
            s.config
                .s2s
                .enabled
                .then(|| pages::s2s::SpeechOutput::selected(&s))
                .flatten(),
            s.hallucination_packs.clone(),
            s.config.enable_hallucination_filter,
            s.config.enable_repetition_removal,
            s.config.text_processing.clone(),
            s.paths.runtimes_dir.clone(),
            s.config.runtime_resolution_mode,
            s.config.performance.asr_idle_timeout(),
        )
    };

    let speaker_id = if asr_profile.enable_diarization {
        let sig = OnlineSpeakerClusterer::signature_for_method(
            asr_profile.diarization.method,
            &captured.pcm_16khz,
        );
        let id = diarizer.assign_turn(&sig, changed);
        Some(match captured.input_source {
            Some(AudioCaptureMode::Microphone) => format!("mic-{id}"),
            Some(AudioCaptureMode::SystemLoopback) => format!("system-{id}"),
            _ => id,
        })
    } else {
        None
    };

    let req = AsrRequest {
        source_language: source_lang.clone(),
        translate_to_english: enable_translate
            && tl_profile.kind == TranslatorKind::WhisperNativeToEnglish,
        time_offset_ms: captured.start_ms,
        params: asr_profile.params.clone(),
        runtime_dir: Some(rt_dir),
        runtime_mode: rt_mode,
        idle_timeout,
    };

    match transcribe_with_spec(
        &spec,
        &registry,
        api_key.as_deref(),
        &captured.pcm_16khz,
        &req,
    )
    .await
    {
        Ok(out) => {
            let mut segments = out.segments;
            for seg in &mut segments {
                seg.text = st_core::apply_text_processing(&seg.text, &text_proc_cfg);
            }
            segments.retain(|seg| !seg.text.is_empty());
            if use_filter {
                let lang = out.detected_language.as_deref().unwrap_or(&source_lang);
                segments.retain(|seg| {
                    !is_hallucination_in_packs(
                        &hal_packs,
                        &asr_profile.hallucination_pack_ids,
                        lang,
                        &seg.text,
                    )
                });
            }
            if use_dedupe {
                segments = remove_repetitions(segments, 1);
            }
            if segments.is_empty() {
                let mut s = state.lock();
                if cancel.is_cancelled() {
                    return;
                }
                s.partial(captured.input_source, None, req.translate_to_english);
                s.live_queue_depth = s.live_queue_depth.saturating_sub(1);
                s.live_last_inference_ms = Some(out.inference_ms);
                if s.is_recording {
                    s.live_stage = Some("Listening...".into());
                }
                s.notify_ui();
                return;
            }

            if asr_profile.enable_forced_alignment
                && (asr_profile.helpers.wav2vec2 || asr_profile.helpers.mms)
            {
                helpers.align(
                    &mut segments,
                    &captured.pcm_16khz,
                    captured.start_ms,
                    out.detected_language.as_deref().unwrap_or(&source_lang),
                    req.translate_to_english,
                );
            }
            let pending = enable_translate && !req.translate_to_english;
            let mut history_ids = Vec::with_capacity(segments.len());
            let session;
            {
                let mut s = state.lock();
                if cancel.is_cancelled() {
                    return;
                }
                if pending && let Some(last) = segments.last() {
                    s.hold_prediction(captured.input_source, last.id);
                }
                s.partial(captured.input_source, None, req.translate_to_english);
                s.live_last_inference_ms = Some(out.inference_ms);
                s.live_queue_depth = s.live_queue_depth.saturating_sub(1);
                s.live_stage = if s.is_recording {
                    Some(format!("Listening · Last chunk {} ms", out.inference_ms))
                } else {
                    None
                };
                if matches!(
                    spec.runtime,
                    st_core::ModelRuntime::WhisperCpp
                        | st_core::ModelRuntime::RustAsr(st_core::RustEngine::Trit)
                ) && !req.translate_to_english
                {
                    s.recommendation_data.live.record(
                        &spec.id,
                        &out.accelerator,
                        &req.source_language,
                        out.audio_duration_ms,
                        out.inference_ms,
                    );
                }
                s.telemetry.record_inference(
                    spec.display_name.clone(),
                    out.accelerator,
                    out.audio_duration_ms,
                    out.inference_ms,
                );
                s.telemetry_snapshot = s.telemetry.snapshot();

                session = s.active_history_session_id.clone().unwrap_or_default();
                for seg in &mut segments {
                    seg.input_source = captured.input_source;
                    if let Some(ref sid) = speaker_id {
                        s.live_transcript.ensure_speaker(sid);
                        seg.speaker_id = Some(sid.clone());
                        for word in &mut seg.words {
                            word.speaker_id = Some(sid.clone());
                        }
                    }
                    let speaker_lbl = s.live_transcript.segment_label(seg);
                    if !pending {
                        super::live_outputs::broadcast(&s, seg);
                    }
                    let to_col = if enable_translate {
                        target_lang.to_uppercase()
                    } else {
                        String::new()
                    };
                    let tl_col = if enable_translate {
                        tl_profile.dropdown_label()
                    } else {
                        "ASR Only".into()
                    };
                    let id = s.record_history_entry_in_session(
                        &session,
                        &speaker_lbl,
                        &source_lang.to_uppercase(),
                        &to_col,
                        &asr_profile.dropdown_label(),
                        &tl_col,
                        &seg.text,
                        seg.translated_text.as_deref().unwrap_or(""),
                    );

                    history_ids.push(id);
                    if seg.input_source.is_some() {
                        let lines = &mut s.live_transcript.segments;
                        let index = lines.partition_point(|prev| prev.start_ms <= seg.start_ms);
                        lines.insert(index, seg.clone());
                    } else {
                        s.live_transcript.segments.push(seg.clone());
                    }
                }
                s.play_sound(if req.translate_to_english {
                    "translation_complete"
                } else {
                    "transcription_complete"
                });
                s.notify_ui();
            }

            let native = req.translate_to_english;
            let source_voice = if native {
                "en".to_owned()
            } else {
                out.detected_language.unwrap_or_else(|| source_lang.clone())
            };
            let source_lang = if source_lang == "auto"
                && matches!(
                    tl_profile.kind,
                    TranslatorKind::Argos | TranslatorKind::LocalOnnxNmt
                ) {
                source_voice.clone()
            } else {
                source_lang
            };
            let mut speech = s2s_cfg.enabled.then_some(super::live_outputs::Speech {
                cfg: s2s_cfg,
                output: speech_output,
                source_voice,
            });
            if !pending
                || matches!(
                    speech.as_ref().map(|job| job.cfg.speak_source),
                    Some(st_core::S2sSpeakSource::Original)
                )
            {
                if let Some(job) = speech.take() {
                    outputs
                        .playback
                        .enqueue_speech(state, job, &segments, &target_lang);
                }
            }
            let ticket = dictation.ticket();
            if let Some(ticket) = ticket
                && (!pending || !dictation.wants_translation())
            {
                crate::dictation::deliver(
                    state,
                    ticket,
                    initial_destination,
                    dictation.text(&segments, native, enable_translate),
                )
                .await;
            }
            if pending {
                let st = state.clone();
                let token = cancel.clone();
                let playback = outputs.playback.clone();
                outputs.translations.submit(state, async move {
                    {
                        let mut s = st.lock();
                        if token.is_cancelled()
                            || s.active_history_session_id.as_deref() != Some(session.as_str())
                        {
                            return;
                        }
                        s.live_translating = true;
                        s.notify_ui();
                    }
                    let texts: Vec<_> = segments.iter().map(|seg| seg.text.clone()).collect();
                    let prompt = (!tl_profile.system_template.is_empty())
                        .then_some(tl_profile.system_template.as_str());
                    let translated = translate_texts(
                        &tl_profile.kind,
                        &tl_cfg,
                        &texts,
                        &source_lang,
                        &target_lang,
                        prompt,
                    )
                    .await;
                    {
                        let mut s = st.lock();
                        if token.is_cancelled()
                            || s.active_history_session_id.as_deref().unwrap_or_default() != session
                        {
                            return;
                        }
                        s.live_translating = false;
                        let local_error = match &translated {
                            Err(st_translate::TranslateError::Offline(message)) => {
                                Some(message.clone())
                            }
                            _ => None,
                        };
                        if !super::live_outputs::apply_translation(
                            &mut s,
                            &session,
                            &mut segments,
                            &history_ids,
                            translated.ok(),
                        ) {
                            return;
                        }
                        if let Some(message) = local_error {
                            s.set_notice(InfoSeverity::Error, message);
                        }
                    }
                    if let Some(ticket) = ticket
                        && dictation.wants_translation()
                    {
                        crate::dictation::deliver(
                            &st,
                            ticket,
                            initial_destination,
                            dictation.text(&segments, false, true),
                        )
                        .await;
                    }
                    if let Some(job) = speech {
                        playback.enqueue_speech(&st, job, &segments, &target_lang);
                    }
                });
            }
        }
        Err(e) => {
            let mut s = state.lock();
            if cancel.is_cancelled() {
                return;
            }
            s.live_queue_depth = s.live_queue_depth.saturating_sub(1);
            if s.is_recording {
                s.partial(captured.input_source, None, req.translate_to_english);
                s.live_stage = Some("Listening (last chunk failed)".into());
            }
            s.set_notice(InfoSeverity::Warning, format!("ASR: {e}"));
        }
    }
}

#[cfg(test)]
mod tests;

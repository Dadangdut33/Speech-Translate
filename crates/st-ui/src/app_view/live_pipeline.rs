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
            s.partial(captured.input_source, Some(text), whisper_tr);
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
) {
    let dictation = state.lock().dictation.clone();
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
        s.live_queue_depth += 1;
        s.live_stage = Some("Transcribing speech...".into());
        s.notify_ui();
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

        let effective_tl_cfg = build_translator_config_from_profile(&s.config.translator, &tl_prof);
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
            pages::s2s::SpeechOutput::selected(&s),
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
        let sig = OnlineSpeakerClusterer::quick_acoustic_signature(&captured.pcm_16khz);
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
            if enable_translate && tl_profile.kind != TranslatorKind::WhisperNativeToEnglish {
                {
                    let mut s = state.lock();
                    if cancel.is_cancelled() {
                        return;
                    }
                    s.live_stage =
                        Some(format!("Translating -> {}...", target_lang.to_uppercase()));
                    s.notify_ui();
                }
                let texts: Vec<String> = segments.iter().map(|s| s.text.clone()).collect();
                let prompt = if tl_profile.system_template.is_empty() {
                    None
                } else {
                    Some(tl_profile.system_template.as_str())
                };
                if let Ok(translated) = translate_texts(
                    &tl_profile.kind,
                    &tl_cfg,
                    &texts,
                    &source_lang,
                    &target_lang,
                    prompt,
                )
                .await
                {
                    for (seg, tl) in segments.iter_mut().zip(translated.into_iter()) {
                        seg.translated_text = Some(tl);
                    }
                }
            }

            let dictation_output = dictation.ticket().map(|ticket| {
                (
                    ticket,
                    dictation.text(&segments, req.translate_to_english, enable_translate),
                )
            });
            let mut speak_batch = Vec::new();
            let mut speaking_translation = false;
            {
                let mut s = state.lock();
                if cancel.is_cancelled() {
                    return;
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

                for mut seg in segments {
                    seg.input_source = captured.input_source;
                    if let Some(ref sid) = speaker_id {
                        s.live_transcript.ensure_speaker(sid);
                        seg.speaker_id = Some(sid.clone());
                        for word in &mut seg.words {
                            word.speaker_id = Some(sid.clone());
                        }
                    }
                    let speaker_lbl = s.live_transcript.segment_label(&seg);
                    let broadcast_line = seg
                        .translated_text
                        .clone()
                        .unwrap_or_else(|| seg.text.clone());
                    let caption = match seg.input_label() {
                        Some(input) => format!("{input} · {broadcast_line}"),
                        None => broadcast_line.clone(),
                    };
                    let _ = s.subtitle_broadcast.send(caption);
                    if s2s_cfg.enabled {
                        let speak_text = match s2s_cfg.speak_source {
                            st_core::S2sSpeakSource::Original => seg.text.clone(),
                            st_core::S2sSpeakSource::Translated => {
                                if enable_translate {
                                    speaking_translation |= seg
                                        .translated_text
                                        .as_deref()
                                        .is_some_and(|s| !s.trim().is_empty());
                                    seg.translated_text
                                        .clone()
                                        .filter(|x| !x.trim().is_empty())
                                        .unwrap_or_else(|| seg.text.clone())
                                } else {
                                    seg.text.clone()
                                }
                            }
                        };
                        if !speak_text.trim().is_empty() {
                            speak_batch.push(speak_text);
                        }
                    }

                    // Persist utterance linked to active History Session
                    let hist_sid = s.active_history_session_id.clone().unwrap_or_default();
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
                    s.record_history_entry_in_session(
                        &hist_sid,
                        &speaker_lbl,
                        &source_lang.to_uppercase(),
                        &to_col,
                        &asr_profile.dropdown_label(),
                        &tl_col,
                        &seg.text,
                        seg.translated_text.as_deref().unwrap_or(""),
                    );

                    if seg.input_source.is_some() {
                        let lines = &mut s.live_transcript.segments;
                        let index = lines.partition_point(|prev| prev.start_ms <= seg.start_ms);
                        lines.insert(index, seg);
                    } else {
                        s.live_transcript.segments.push(seg);
                    }
                }
                s.play_sound(if enable_translate {
                    "translation_complete"
                } else {
                    "transcription_complete"
                });
                s.notify_ui();
            }

            if let Some((ticket, text)) = dictation_output {
                crate::dictation::deliver(state, ticket, initial_destination, text).await;
            }
            if s2s_cfg.enabled && !speak_batch.is_empty() {
                if let Some(output) = speech_output {
                    let language = if req.translate_to_english {
                        "en"
                    } else if speaking_translation {
                        &target_lang
                    } else {
                        out.detected_language.as_deref().unwrap_or(&source_lang)
                    };
                    let output = output.with_language(language);
                    let combined = speak_batch.join(" ");
                    let dest_name = s2s_cfg
                        .output_device
                        .clone()
                        .unwrap_or_else(|| "System Default Output".into());
                    {
                        let mut s = state.lock();
                        if cancel.is_cancelled() {
                            return;
                        }
                        s.last_s2s_status =
                            format!("Speaking via {} → {dest_name}", output.voice());
                        s.last_s2s_spoken = Some(combined.clone());
                        s.notify_ui();
                    }
                    let res = tokio::select! {
                        _ = cancel.cancelled() => return,
                        res = output.speak(&combined, s2s_cfg.speed, s2s_cfg.output_device) => res,
                    };
                    let mut s = state.lock();
                    if cancel.is_cancelled() {
                        return;
                    }
                    s.last_s2s_status = match res {
                        Ok(_) => format!("Spoke to {dest_name}"),
                        Err(e) => format!("TTS error: {e}"),
                    };
                    s.notify_ui();
                } else {
                    let mut s = state.lock();
                    if cancel.is_cancelled() {
                        return;
                    }
                    s.last_s2s_status =
                        "No TTS voice model ready — configure in Settings -> TTS / S2S".into();
                    s.notify_ui();
                }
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

//! Regression tests for AppConfig defaults, base_dir path derivation, per-method language
//! catalogs, and real `base_hallucination_filter.json` seeding & custom tag filtering.

use st_core::{
    AppConfig, AppPaths, HallucinationFilterPack, LanguageCache, ModelKind, ModelRuntime,
    ModelSource, ModelSpec, Quantization, TranslatorKind, is_hallucination_in_packs,
    languages_for_asr_model, languages_for_asr_runtime, languages_for_translator,
};
use std::path::PathBuf;

#[test]
fn app_defaults_and_base_dir_subpaths_follow_base_dir() {
    let cfg = AppConfig::default();
    assert!(
        cfg.close_to_tray,
        "close_to_tray must be enabled by default"
    );
    assert!(cfg.check_updates_on_start);
    assert!(cfg.show_changelog_after_update);
    assert_eq!(cfg.last_changelog_version, None);
    assert!(cfg.warm_local_translation);
    assert!(cfg.argos_version.is_empty());
    let mut old = serde_json::to_value(&cfg).unwrap();
    old.as_object_mut()
        .unwrap()
        .remove("warm_local_translation");
    old.as_object_mut().unwrap().remove("argos_version");
    old.as_object_mut()
        .unwrap()
        .remove("show_changelog_after_update");
    old.as_object_mut()
        .unwrap()
        .remove("last_changelog_version");
    let mut migrated = serde_json::from_value::<AppConfig>(old).unwrap();
    assert!(migrated.warm_local_translation);
    assert!(migrated.show_changelog_after_update);
    assert_eq!(migrated.last_changelog_version, None);
    assert!(migrated.argos_version.is_empty());
    migrated.argos_version = "1.9.6".into();
    let saved = serde_json::to_value(&migrated).unwrap();
    assert_eq!(
        serde_json::from_value::<AppConfig>(saved)
            .unwrap()
            .argos_version,
        "1.9.6"
    );

    let custom_base = PathBuf::from("D:/SpeechTranslateCustomBase");
    let paths = AppPaths::resolve_from_base(custom_base.clone(), None, None);
    assert_eq!(paths.base_dir, custom_base);
    assert_eq!(paths.models_dir, custom_base.join("models"));
    assert_eq!(paths.runtimes_dir, custom_base.join("runtimes"));
    assert_eq!(paths.hallucinations_dir, custom_base.join("hallucinations"));
    assert_eq!(paths.cache_dir, custom_base.join("cache"));
}

#[test]
fn language_catalogs_differ_by_asr_model_and_translator() {
    let cache = LanguageCache::default();

    let en_spec = ModelSpec {
        id: "whisper-small-en".into(),
        display_name: "Whisper Small EN".into(),
        description: "English-only test model".into(),
        kind: ModelKind::Asr,
        runtime: ModelRuntime::WhisperCpp,
        quantization: Quantization::Q5_1,
        source: ModelSource::LocalPath { path: ".".into() },
        sha256: None,
        original_url: None,
        size_mb: 190,
        vram_mb: 450,
        languages: vec!["en".into()],
        supports_translate_to_en: false,
        supports_word_timestamps: true,
        supports_streaming: false,
        params: Default::default(),
        is_user_defined: false,
        is_modified: false,
        tags: Vec::new(),
    };
    let multi_spec = ModelSpec {
        id: "whisper-large-v3-turbo".into(),
        languages: vec!["multilingual".into()],
        ..en_spec.clone()
    };

    let en_only = languages_for_asr_model(&en_spec, &cache);
    let multi = languages_for_asr_model(&multi_spec, &cache);
    assert!(
        en_only.len() <= 3,
        "English-only model must not list 99 languages"
    );
    assert!(
        multi.len() > 40,
        "Multilingual whisper must list broad language set"
    );

    let sensevoice = languages_for_asr_runtime(&ModelRuntime::OnnxSenseVoice, &cache);
    assert!(!sensevoice.is_empty());

    let deepl_langs = languages_for_translator(&TranslatorKind::DeepL, &cache);
    let google_langs = languages_for_translator(&TranslatorKind::Google, &cache);
    assert_ne!(
        deepl_langs.len(),
        google_langs.len(),
        "DeepL and Google must expose distinct per-translator language lists"
    );
}

#[test]
fn source_languages_follow_the_checkpoint_and_cache_revision() {
    use st_core::{
        RustEngine,
        lang_cache::{ModelLanguages, model_language_source},
    };
    let root = std::env::temp_dir().join(uuid::Uuid::new_v4().to_string());
    let path = root.join("languages.json");
    let mut cache = LanguageCache::default();
    let mut spec = ModelSpec {
        id: "whisper-small-q5_1".into(),
        display_name: "test".into(),
        description: String::new(),
        kind: ModelKind::Asr,
        runtime: ModelRuntime::WhisperCpp,
        quantization: Quantization::Q5_1,
        source: ModelSource::LocalPath { path: ".".into() },
        sha256: None,
        original_url: None,
        size_mb: 0,
        vram_mb: 0,
        languages: vec!["multilingual".into()],
        supports_translate_to_en: false,
        supports_word_timestamps: false,
        supports_streaming: false,
        params: Default::default(),
        is_user_defined: false,
        is_modified: false,
        tags: vec![],
    };
    let langs = languages_for_asr_model(&spec, &cache);
    assert_eq!(langs.len(), 100); // 99 plus Auto
    assert!(
        !langs
            .iter()
            .any(|l| matches!(l.code.as_str(), "yue" | "zh-TW"))
    );
    spec.id = "whisper-large-v3-turbo-q5_0".into();
    assert!(
        languages_for_asr_model(&spec, &cache)
            .iter()
            .any(|l| l.code == "yue")
    );
    spec.id = "custom-model".into();
    spec.languages = vec!["fil".into(), "en".into()];
    spec.runtime = ModelRuntime::RustAsr(RustEngine::Trit);
    spec.source = ModelSource::HuggingFace {
        repo_id: "owner/test".into(),
        revision: "main".into(),
        files: vec![],
    };
    assert!(
        languages_for_asr_model(&spec, &cache)
            .iter()
            .any(|l| l.name == "Filipino")
    );
    cache.asr_models.insert(
        spec.id.clone(),
        ModelLanguages {
            source: model_language_source(&spec).unwrap(),
            checked: chrono::Utc::now(),
            languages: cache.for_provider("en_only").to_vec(),
        },
    );
    cache.save(&path).unwrap();
    let loaded = LanguageCache::load_or_default(&path);
    assert_eq!(languages_for_asr_model(&spec, &loaded).len(), 1);
    if let ModelSource::HuggingFace { revision, .. } = &mut spec.source {
        *revision = "v2".into();
    }
    assert_eq!(languages_for_asr_model(&spec, &loaded).len(), 3);
    spec.languages.clear();
    assert_eq!(languages_for_asr_model(&spec, &loaded)[0].code, "auto");
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn base_hallucination_filter_pack_seeds_real_phrases_and_filters_accurately() {
    let packs = HallucinationFilterPack::default_packs();
    assert_eq!(
        packs.len(),
        1,
        "Default packs should contain strictly the Base Filter pack"
    );
    let base = &packs[0];
    assert_eq!(base.id, "base-filter");
    assert!(
        base.rules.len() > 200,
        "Base filter must contain full embedded JSON phrases"
    );

    let active_ids = vec!["base-filter".to_string()];
    assert!(is_hallucination_in_packs(
        &packs,
        &active_ids,
        "en",
        "Thanks for watching!",
    ));
    assert!(!is_hallucination_in_packs(
        &packs,
        &active_ids,
        "en",
        "Let's review the architecture diagram together.",
    ));
}

#[test]
fn completion_sounds_and_overlay_defaults_preserve_saved_choices() {
    use st_core::{OverlayStyleKey, SubtitleTextAlign};

    let mut config = AppConfig::default();
    let completion = ["transcription_complete", "translation_complete"];
    for id in completion {
        let cue = config
            .sound
            .actions
            .iter_mut()
            .find(|a| a.id == id)
            .unwrap();
        assert!(!cue.enabled);
        cue.enabled = true;
    }
    assert!(
        config
            .sound
            .actions
            .iter()
            .any(|a| a.id == "capture_start" && a.enabled)
    );

    let modes = [
        OverlayStyleKey::Combined,
        OverlayStyleKey::SeparateSource,
        OverlayStyleKey::SeparateTranslated,
    ];
    for mode in modes {
        let appearance = config.overlay.appearance_for(mode);
        assert_eq!(appearance.max_words_per_line, 10);
        assert_eq!(appearance.max_visible_lines, 3);
        assert_eq!(appearance.subtitle_text_align, SubtitleTextAlign::Left);
        assert!(!appearance.subtitle_center_align);
        config.overlay.update_appearance(mode, |a| {
            a.max_words_per_line = 0;
            a.max_visible_lines = 4;
            a.subtitle_text_align = SubtitleTextAlign::Center;
            a.subtitle_center_align = true;
        });
    }

    let mut restored: AppConfig =
        serde_json::from_value(serde_json::to_value(&config).unwrap()).unwrap();
    assert_eq!(restored.sound, config.sound);
    for mode in modes {
        assert_eq!(
            restored.overlay.appearance_for(mode),
            config.overlay.appearance_for(mode)
        );
        restored.overlay.reset_appearance(mode);
        assert_eq!(
            restored.overlay.appearance_for(mode),
            AppConfig::default().overlay.appearance_for(mode)
        );
    }
}

#[test]
fn old_sound_mapping_gains_batch_cues_without_resetting_customizations() {
    let mut config = st_core::AppConfig::default();
    config
        .sound
        .actions
        .retain(|cue| !cue.id.starts_with("batch_"));
    config.sound.actions[0].custom_path = "custom.wav".into();
    let restored: st_core::AppConfig =
        serde_json::from_value(serde_json::to_value(config).unwrap()).unwrap();
    assert_eq!(restored.sound.actions[0].custom_path, "custom.wav");
    assert_eq!(
        restored
            .sound
            .actions
            .iter()
            .filter(|cue| cue.id.starts_with("batch_"))
            .count(),
        3
    );
}

#[test]
fn legacy_capture_settings_and_explicit_filter_opt_out_round_trip() {
    use st_core::config::{PreviewQuality, PreviewRate, VideoPreviewConfig};

    let mut legacy = serde_json::to_value(AppConfig::default()).unwrap();
    legacy
        .as_object_mut()
        .unwrap()
        .remove("confirm_transcription");
    legacy.as_object_mut().unwrap().remove("video_preview");
    let mut cfg: AppConfig = serde_json::from_value(legacy).unwrap();
    assert!(cfg.confirm_transcription);
    assert_eq!(cfg.video_preview, VideoPreviewConfig::default());
    cfg.confirm_transcription = false;
    assert!(cfg.ui_font_family.is_empty());
    cfg.ui_font_family = "Noto Sans".into();
    cfg.capture_mode = st_core::AudioCaptureMode::Both;
    cfg.video_preview.quality = PreviewQuality::High;
    cfg.video_preview.rate = PreviewRate::Ten;
    let saved: AppConfig = serde_json::from_value(serde_json::to_value(&cfg).unwrap()).unwrap();
    assert_eq!(saved.video_preview, cfg.video_preview);
    assert_eq!(saved.ui_font_family, "Noto Sans");
    assert_eq!(saved.capture_mode, st_core::AudioCaptureMode::Both);
    assert!(!saved.confirm_transcription);

    let mut profiles = st_core::ProfileStore::default();
    assert!(profiles.asr_profiles.is_empty());
    profiles.add_asr_profile(st_core::AsrEngineProfile {
        id: "test-whisper".into(),
        name: "Test Whisper".into(),
        backend: st_core::AsrBackendTab::WhisperCpp,
        model_id: st_core::AsrBackendTab::WhisperCpp.default_model().into(),
        base_url: String::new(),
        api_key: String::new(),
        remote_model: String::new(),
        params: st_core::ModelInferenceParams::default(),
        enable_vad: true,
        helpers: Default::default(),
        enable_forced_alignment: false,
        enable_diarization: false,
        diarization: st_core::DiarizationConfig::default(),
        preprocessing: st_core::VoicePreprocessingConfig::default(),
        hallucination_pack_ids: vec!["base-filter".into()],
        verified: false,
        runtime_pack_id: "whisper-cpu".into(),
    });
    profiles.asr_profiles[0].hallucination_pack_ids.clear();
    let saved: st_core::ProfileStore =
        serde_json::from_value(serde_json::to_value(profiles).unwrap()).unwrap();
    assert!(saved.asr_profiles[0].hallucination_pack_ids.is_empty());
}

#[test]
fn speech_profiles_default_empty_and_allow_adding_per_tab() {
    let mut store = st_core::ProfileStore::default();
    assert!(store.asr_profiles.is_empty());
    assert!(store.active_asr().is_none());
    for tab in st_core::AsrBackendTab::SPEECH_ENGINES {
        store.add_asr_profile(st_core::AsrEngineProfile {
            id: format!("local-{}", tab.short_tag().to_ascii_lowercase()),
            name: tab.label().into(),
            backend: tab,
            model_id: tab.default_model().into(),
            base_url: String::new(),
            api_key: String::new(),
            remote_model: String::new(),
            params: st_core::ModelInferenceParams {
                device: st_core::ComputeDevice::Cpu,
                ..Default::default()
            },
            enable_vad: true,
            helpers: Default::default(),
            enable_forced_alignment: false,
            enable_diarization: false,
            diarization: st_core::DiarizationConfig::default(),
            preprocessing: st_core::VoicePreprocessingConfig::default(),
            hallucination_pack_ids: vec!["base-filter".into()],
            verified: false,
            runtime_pack_id: st_core::AsrEngineProfile::inferred_runtime_pack_id(
                tab,
                &st_core::ComputeDevice::Cpu,
            ),
        });
    }
    for tab in st_core::AsrBackendTab::SPEECH_ENGINES {
        let profiles: Vec<_> = store
            .asr_profiles
            .iter()
            .filter(|p| p.backend == tab)
            .collect();
        assert_eq!(profiles.len(), 1);
        assert_eq!(profiles[0].model_id, tab.default_model());
    }
}

#[test]
fn performance_defaults_to_30_minutes_and_respects_asr_unloading() {
    let default_policy = st_core::PerformancePolicy::default();
    assert_eq!(default_policy.idle_timeout_mins, 30);

    let mut policy = st_core::PerformancePolicy {
        idle_timeout_mins: 3,
        ..Default::default()
    };
    assert_eq!(
        policy.asr_idle_timeout(),
        Some(std::time::Duration::from_secs(180))
    );
    policy.auto_unload_asr = false;
    assert_eq!(policy.asr_idle_timeout(), None);
    policy.auto_unload_asr = true;
    policy.idle_timeout_mins = 0;
    assert_eq!(policy.asr_idle_timeout(), None);
}

#[test]
fn appearance_and_animation_settings_defaults_and_round_trip() {
    use st_core::{AnimationPreset, MaxFpsPolicy, SmoothScrollCurve, WindowBackdrop};

    let mut cfg = AppConfig::default();
    assert_eq!(cfg.theme_skin, "default");
    assert!(!cfg.use_custom_accent);
    assert!(cfg.custom_window_frame);
    assert_eq!(cfg.window_backdrop, WindowBackdrop::Mica);
    assert!(!cfg.animations.reduce_motion);
    assert_eq!(cfg.animations.max_fps, MaxFpsPolicy::FollowMonitor);
    assert!(cfg.animations.smooth_scrolling);
    assert_eq!(
        cfg.animations.smooth_scroll_mode,
        SmoothScrollCurve::Quadratic
    );

    cfg.window_backdrop = WindowBackdrop::Acrylic;
    cfg.theme_skin = "catppuccin".into();
    cfg.use_custom_accent = true;
    cfg.accent_color_hex = "#6366F1".into();
    cfg.custom_window_frame = false;
    cfg.animations.reduce_motion = true;
    cfg.animations.max_fps = MaxFpsPolicy::Custom(144);
    cfg.animations.smooth_scroll_mode = SmoothScrollCurve::Cosine;
    assert_eq!(cfg.animations.duration_ms(200.0), 0.0);

    let saved: AppConfig = serde_json::from_value(serde_json::to_value(&cfg).unwrap()).unwrap();
    assert_eq!(saved.window_backdrop, WindowBackdrop::Acrylic);
    assert_eq!(saved.theme_skin, "catppuccin");
    assert!(saved.use_custom_accent);
    assert!(!saved.custom_window_frame);
    assert!(saved.animations.reduce_motion);
    assert_eq!(saved.animations.max_fps, MaxFpsPolicy::Custom(144));
    assert_eq!(
        saved.animations.smooth_scroll_mode,
        SmoothScrollCurve::Cosine
    );
    assert_eq!(saved.animations.preset, AnimationPreset::Standard);
}

#[test]
fn speaker_diarization_settings_are_independent_per_asr_profile() {
    use st_core::{AsrBackendTab, AsrEngineProfile, DiarizationConfig, ProfileStore};

    let mut store = ProfileStore::default();
    store.add_asr_profile(AsrEngineProfile {
        id: "prof-meeting".into(),
        name: "Meeting".into(),
        backend: AsrBackendTab::WhisperCpp,
        model_id: AsrBackendTab::WhisperCpp.default_model().into(),
        base_url: String::new(),
        api_key: String::new(),
        remote_model: String::new(),
        params: Default::default(),
        enable_vad: true,
        helpers: Default::default(),
        enable_forced_alignment: false,
        enable_diarization: true,
        diarization: DiarizationConfig {
            method: st_core::DiarizationMethod::Voiceprint,
            max_speakers: 14,
            similarity_threshold: 0.74,
            include_labels_in_export: true,
        },
        preprocessing: Default::default(),
        hallucination_pack_ids: vec!["base-filter".into()],
        verified: false,
        runtime_pack_id: "whisper-cpu".into(),
    });
    store.add_asr_profile(AsrEngineProfile {
        id: "prof-interview".into(),
        name: "Interview".into(),
        backend: AsrBackendTab::OnnxLocal,
        model_id: AsrBackendTab::OnnxLocal.default_model().into(),
        base_url: String::new(),
        api_key: String::new(),
        remote_model: String::new(),
        params: Default::default(),
        enable_vad: true,
        helpers: Default::default(),
        enable_forced_alignment: false,
        enable_diarization: true,
        diarization: DiarizationConfig {
            method: st_core::DiarizationMethod::Classic,
            max_speakers: 2,
            similarity_threshold: 0.91,
            include_labels_in_export: false,
        },
        preprocessing: Default::default(),
        hallucination_pack_ids: vec!["base-filter".into()],
        verified: false,
        runtime_pack_id: "sherpa-cpu".into(),
    });

    let mut legacy = serde_json::to_value(&store.asr_profiles[0]).unwrap();
    legacy.as_object_mut().unwrap().remove("helpers");
    let migrated: AsrEngineProfile = serde_json::from_value(legacy).unwrap();
    assert_eq!(migrated.helpers, Default::default());
    store
        .asr_profiles
        .iter_mut()
        .find(|p| p.id == "prof-meeting")
        .unwrap()
        .helpers
        .silero = true;
    let roundtrip: ProfileStore =
        serde_json::from_value(serde_json::to_value(&store).unwrap()).unwrap();
    let meeting = roundtrip
        .asr_profiles
        .iter()
        .find(|p| p.id == "prof-meeting")
        .unwrap();
    let interview = roundtrip
        .asr_profiles
        .iter()
        .find(|p| p.id == "prof-interview")
        .unwrap();

    assert!(meeting.helpers.silero && !interview.helpers.silero);
    assert_eq!(
        meeting.diarization.method,
        st_core::DiarizationMethod::Voiceprint
    );
    assert_eq!(meeting.diarization.max_speakers, 14);
    assert!((meeting.diarization.similarity_threshold - 0.74).abs() < 1e-6);
    assert!(meeting.diarization.include_labels_in_export);

    assert_eq!(
        interview.diarization.method,
        st_core::DiarizationMethod::Classic
    );
    assert_eq!(interview.diarization.max_speakers, 2);
    assert!((interview.diarization.similarity_threshold - 0.91).abs() < 1e-6);
    assert!(!interview.diarization.include_labels_in_export);

    // Existing saved profiles lacking `method` migrate cleanly to `DiarizationMethod::Auto`.
    let legacy_diar: DiarizationConfig = serde_json::from_str(
        r#"{"max_speakers":4,"similarity_threshold":0.8,"include_labels_in_export":true}"#,
    )
    .unwrap();
    assert_eq!(legacy_diar.method, st_core::DiarizationMethod::Auto);
}

#[test]
fn setup_log_automation_defaults_on_for_existing_configs_and_remembers_opt_out() {
    use st_core::config::StatusBarConfig;
    let mut cfg: StatusBarConfig = serde_json::from_str(r#"{"refresh_interval_secs":30}"#).unwrap();
    assert!(cfg.auto_show_setup_log);
    cfg.auto_show_setup_log = false;
    let saved = serde_json::to_string(&cfg).unwrap();
    assert_eq!(
        serde_json::from_str::<StatusBarConfig>(&saved).unwrap(),
        cfg
    );
}

#[test]
fn desktop_console_is_opt_in_for_new_and_existing_configs() {
    assert!(!AppConfig::default().logging.show_console);
    let mut legacy = serde_json::to_value(AppConfig::default()).unwrap();
    legacy["logging"] = serde_json::json!({"write_to_disk":false});
    let mut config: AppConfig = serde_json::from_value(legacy).unwrap();
    assert!(!config.logging.show_console);
    config.logging.show_console = true;
    let saved: AppConfig = serde_json::from_value(serde_json::to_value(config).unwrap()).unwrap();
    assert!(saved.logging.show_console);
    assert!(!saved.logging.write_to_disk);
}

#[test]
fn live_translation_previews_are_opt_in_and_preserve_custom_intervals() {
    let mut legacy = serde_json::to_value(AppConfig::default()).unwrap();
    legacy
        .as_object_mut()
        .unwrap()
        .remove("translate_predictions");
    let mut cfg: AppConfig = serde_json::from_value(legacy).unwrap();
    assert!(!cfg.translate_predictions);
    assert_eq!(cfg.streaming_interval_ms, 850);
    cfg.translate_predictions = true;
    cfg.streaming_interval_ms = 173;
    let saved: AppConfig = serde_json::from_value(serde_json::to_value(cfg).unwrap()).unwrap();
    assert!(saved.translate_predictions);
    assert_eq!(saved.streaming_interval_ms, 173);
    assert_eq!(st_core::config::stream_interval_ms(0), 100);
    assert_eq!(st_core::config::stream_interval_ms(u32::MAX), 2500);
}

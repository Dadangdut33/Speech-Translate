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
    profiles.asr_profiles[0].hallucination_pack_ids.clear();
    let saved: st_core::ProfileStore =
        serde_json::from_value(serde_json::to_value(profiles).unwrap()).unwrap();
    assert!(saved.asr_profiles[0].hallucination_pack_ids.is_empty());
}

#[test]
fn old_engine_profiles_keep_identity_and_move_to_the_right_tabs() {
    use st_core::{AsrBackendTab, ProfileStore};
    let dir = std::env::temp_dir().join(format!("st-migrate-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("profiles.json");
    let mut old = ProfileStore::default();
    old.asr_profiles.retain(|p| p.backend.engine().is_none());
    let mut saved = serde_json::to_value(old).unwrap();
    let mut profile = saved["asr_profiles"][0].clone();
    profile["backend"] = "rust_local".into();
    profile["id"] = "custom".into();
    profile["model_id"] = "trit-canary".into();
    profile["name"] = "Interview".into();
    saved["active_asr_profile_id"] = "custom".into();
    saved["asr_profiles"].as_array_mut().unwrap().push(profile);
    std::fs::write(&file, saved.to_string()).unwrap();
    let migrated = ProfileStore::load_or_create(&file);
    assert_eq!(migrated.active_asr().backend, AsrBackendTab::Trit);
    assert_eq!(migrated.active_asr().name, "Interview");
    for tab in AsrBackendTab::SPEECH_ENGINES {
        assert_eq!(
            migrated
                .asr_profiles
                .iter()
                .filter(|p| p.backend == tab)
                .count(),
            1
        );
    }
    std::fs::remove_dir_all(dir).unwrap();
}

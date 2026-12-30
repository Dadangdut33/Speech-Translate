//! Portable JSON settings backup and selective restore (with credentials excluded by default).
use crate::config::AppConfig;
use crate::custom_tasks::{CustomTask, OverlayToolbarItem};
use crate::filter::HallucinationFilterPack;
use crate::profile::ProfileStore;
use chrono::Utc;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub const BACKUP_SCHEMA_VERSION: u32 = 1;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum BackupSection {
    GeneralAppearance,
    AudioVad,
    TranscriptionFilters,
    SpeechAsrOverrides,
    TranslationProxy,
    TtsSound,
    HotkeysCustomTasks,
    OverlaysToolbarIpc,
}

impl BackupSection {
    pub const ALL: [Self; 8] = [
        Self::GeneralAppearance,
        Self::AudioVad,
        Self::TranscriptionFilters,
        Self::SpeechAsrOverrides,
        Self::TranslationProxy,
        Self::TtsSound,
        Self::HotkeysCustomTasks,
        Self::OverlaysToolbarIpc,
    ];

    pub fn id(self) -> &'static str {
        match self {
            Self::GeneralAppearance => "general_appearance",
            Self::AudioVad => "audio_vad",
            Self::TranscriptionFilters => "transcription_filters",
            Self::SpeechAsrOverrides => "speech_asr_overrides",
            Self::TranslationProxy => "translation_proxy",
            Self::TtsSound => "tts_sound",
            Self::HotkeysCustomTasks => "hotkeys_custom_tasks",
            Self::OverlaysToolbarIpc => "overlays_toolbar_ipc",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::GeneralAppearance => "General, Appearance & System",
            Self::AudioVad => "Audio & VAD",
            Self::TranscriptionFilters => "Transcription & Filters",
            Self::SpeechAsrOverrides => "STT / ASR & Key Overrides",
            Self::TranslationProxy => "Translation & Proxy",
            Self::TtsSound => "TTS / S2S & Sound",
            Self::HotkeysCustomTasks => "Hotkeys & Custom Tasks",
            Self::OverlaysToolbarIpc => "Overlays, Toolbar & IPC",
        }
    }

    pub fn description(self) -> &'static str {
        match self {
            Self::GeneralAppearance => {
                "General, Startup, Appearance, Animations, Performance & Logging"
            }
            Self::AudioVad => {
                "Capture mode, mic & system audio devices, noise suppression, AGC & VAD"
            }
            Self::TranscriptionFilters => {
                "Live output, max utterances/words, diarization, exports & filter packs"
            }
            Self::SpeechAsrOverrides => {
                "Speech engine profiles, active model & language key overrides"
            }
            Self::TranslationProxy => {
                "Translator profiles, DeepL/LLM/Libre/NMT, languages & proxies"
            }
            Self::TtsSound => "TTS engine/voice choices, Speech-to-Speech & sound feedback",
            Self::HotkeysCustomTasks => "Global shortcuts & custom task pipelines",
            Self::OverlaysToolbarIpc => "Subtitle overlays, overlay toolbar & OBS/IPC bridge",
        }
    }

    pub fn from_id(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|s| s.id() == id)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SettingsBackup {
    #[serde(default = "default_schema")]
    pub schema_version: u32,
    #[serde(default)]
    pub app_version: String,
    #[serde(default)]
    pub exported_at: String,
    #[serde(default)]
    pub includes_credentials: bool,
    #[serde(default)]
    pub sections: BTreeMap<String, serde_json::Value>,
}

fn default_schema() -> u32 {
    BACKUP_SCHEMA_VERSION
}

/// Current live snapshot passed into backup export/import operations.
pub struct BackupSource<'a> {
    pub app_version: &'a str,
    pub config: &'a AppConfig,
    pub profiles: &'a ProfileStore,
    pub hallucination_packs: &'a [HallucinationFilterPack],
    pub overlay_toolbar: &'a [OverlayToolbarItem],
    pub custom_tasks: &'a [CustomTask],
}

/// Mutable target receiving selected backup sections.
pub struct BackupTarget<'a> {
    pub config: &'a mut AppConfig,
    pub profiles: &'a mut ProfileStore,
    pub hallucination_packs: &'a mut Vec<HallucinationFilterPack>,
    pub overlay_toolbar: &'a mut Vec<OverlayToolbarItem>,
    pub custom_tasks: &'a mut Vec<CustomTask>,
}

fn strip_proxy_credentials(raw: &str) -> String {
    raw.lines()
        .map(|line| {
            let trimmed = line.trim();
            if let Some((scheme, rest)) = trimmed.split_once("://")
                && let Some((_, host)) = rest.rsplit_once('@')
            {
                format!("{scheme}://{host}")
            } else {
                line.to_owned()
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn to_value<T: Serialize + ?Sized>(v: &T) -> serde_json::Value {
    serde_json::to_value(v).unwrap_or(serde_json::Value::Null)
}

fn copy_field(dst: &mut serde_json::Value, src: &serde_json::Value, key: &str) {
    if let (Some(d), Some(s)) = (dst.as_object_mut(), src.as_object())
        && let Some(val) = s.get(key)
    {
        d.insert(key.to_owned(), val.clone());
    }
}

fn take_field<T: for<'de> Deserialize<'de>>(val: &serde_json::Value, key: &str) -> Option<T> {
    val.get(key)
        .and_then(|v| serde_json::from_value(v.clone()).ok())
}

pub fn export_backup(
    src: &BackupSource<'_>,
    selected: &[BackupSection],
    include_credentials: bool,
) -> SettingsBackup {
    let mut cfg = src.config.clone();
    let mut profiles = src.profiles.clone();
    if !include_credentials {
        cfg.translator.deepl_api_key.clear();
        cfg.translator.yandex_api_key.clear();
        cfg.translator.libre_api_key.clear();
        cfg.translator.llm.api_key.clear();
        cfg.translator.cloud_api_keys.clear();
        for col in &mut cfg.proxy.collections {
            col.http_proxies = strip_proxy_credentials(&col.http_proxies);
            col.https_proxies = strip_proxy_credentials(&col.https_proxies);
        }
        for p in &mut profiles.asr_profiles {
            p.api_key.clear();
        }
        for p in &mut profiles.translator_profiles {
            p.api_key.clear();
        }
    }
    let cfg_json = to_value(&cfg);
    let mut sections = BTreeMap::new();

    for &sec in selected {
        let mut obj = serde_json::Value::Object(serde_json::Map::new());
        match sec {
            BackupSection::GeneralAppearance => {
                for key in [
                    "theme",
                    "theme_skin",
                    "ui_font_family",
                    "accent_color_hex",
                    "use_custom_accent",
                    "window_backdrop",
                    "custom_window_frame",
                    "close_to_tray",
                    "minimize_to_tray",
                    "notify_on_minimize_to_tray",
                    "check_updates_on_start",
                    "show_changelog_after_update",
                    "show_language_flags",
                    "show_language_codes",
                    "confirm_transcription",
                    "auto_pip_quick_control",
                    "remember_window_size",
                    "initial_window_width",
                    "initial_window_height",
                    "animations",
                    "performance",
                    "runtime_resolution_mode",
                    "logging",
                    "admin",
                    "system_integration",
                    "huggingface_mirror",
                ] {
                    copy_field(&mut obj, &cfg_json, key);
                }
            }
            BackupSection::AudioVad => {
                for key in [
                    "capture_mode",
                    "merge_both_inputs",
                    "audio",
                    "audio_meter_expanded",
                ] {
                    copy_field(&mut obj, &cfg_json, key);
                }
            }
            BackupSection::TranscriptionFilters => {
                for key in [
                    "enable_transcribe",
                    "true_live_streaming",
                    "translate_predictions",
                    "streaming_interval_ms",
                    "main_max_visible_segments",
                    "main_max_words_per_line",
                    "text_processing",
                    "export_formats",
                    "transcribe_split_ratio",
                    "video_preview",
                    "enable_hallucination_filter",
                    "enable_repetition_removal",
                ] {
                    copy_field(&mut obj, &cfg_json, key);
                }
                if let Some(map) = obj.as_object_mut() {
                    map.insert(
                        "hallucination_packs".into(),
                        to_value(src.hallucination_packs),
                    );
                }
            }
            BackupSection::SpeechAsrOverrides => {
                if let Some(map) = obj.as_object_mut() {
                    map.insert(
                        "active_asr_profile_id".into(),
                        to_value(&profiles.active_asr_profile_id),
                    );
                    map.insert("asr_profiles".into(), to_value(&profiles.asr_profiles));
                }
                copy_field(&mut obj, &cfg_json, "language_key_overrides");
            }
            BackupSection::TranslationProxy => {
                if let Some(map) = obj.as_object_mut() {
                    map.insert(
                        "active_translator_profile_id".into(),
                        to_value(&profiles.active_translator_profile_id),
                    );
                    map.insert(
                        "translator_profiles".into(),
                        to_value(&profiles.translator_profiles),
                    );
                    map.insert(
                        "deepl_pool_mode".into(),
                        to_value(&profiles.deepl_pool_mode),
                    );
                    map.insert(
                        "deepl_auto_switch".into(),
                        to_value(&profiles.deepl_auto_switch),
                    );
                }
                for key in [
                    "enable_translate",
                    "source_language",
                    "target_language",
                    "translator",
                    "nmt_offline",
                    "proxy",
                ] {
                    copy_field(&mut obj, &cfg_json, key);
                }
            }
            BackupSection::TtsSound => {
                for key in ["sound", "s2s", "tts_studio"] {
                    copy_field(&mut obj, &cfg_json, key);
                }
                if let Some(map) = obj.as_object_mut() {
                    map.insert(
                        "active_tts_profile_id".into(),
                        to_value(&profiles.active_tts_profile_id),
                    );
                    map.insert("tts_profiles".into(), to_value(&profiles.tts_profiles));
                }
            }
            BackupSection::HotkeysCustomTasks => {
                copy_field(&mut obj, &cfg_json, "shortcuts");
                if let Some(map) = obj.as_object_mut() {
                    map.insert("custom_tasks".into(), to_value(src.custom_tasks));
                }
            }
            BackupSection::OverlaysToolbarIpc => {
                for key in [
                    "overlay_mode",
                    "open_subtitles_on_capture",
                    "open_subtitles_on_launch",
                    "overlay",
                    "ipc",
                    "quick_control_always_on_top",
                ] {
                    copy_field(&mut obj, &cfg_json, key);
                }
                if let Some(map) = obj.as_object_mut() {
                    map.insert("overlay_toolbar".into(), to_value(src.overlay_toolbar));
                }
            }
        }
        sections.insert(sec.id().into(), obj);
    }

    SettingsBackup {
        schema_version: BACKUP_SCHEMA_VERSION,
        app_version: src.app_version.into(),
        exported_at: Utc::now().to_rfc3339(),
        includes_credentials: include_credentials,
        sections,
    }
}

pub fn available_sections(backup: &SettingsBackup) -> Vec<BackupSection> {
    BackupSection::ALL
        .into_iter()
        .filter(|s| backup.sections.contains_key(s.id()))
        .collect()
}

pub fn apply_backup(
    backup: &SettingsBackup,
    dst: &mut BackupTarget<'_>,
    selected: &[BackupSection],
    import_credentials: bool,
) -> usize {
    let keep_creds = import_credentials && backup.includes_credentials;
    let mut cfg_json = to_value(&*dst.config);
    let mut applied = 0usize;

    for &sec in selected {
        let Some(payload) = backup.sections.get(sec.id()) else {
            continue;
        };
        let Some(obj) = payload.as_object() else {
            continue;
        };
        applied += 1;
        match sec {
            BackupSection::GeneralAppearance | BackupSection::AudioVad => {
                if let Some(target) = cfg_json.as_object_mut() {
                    for (k, v) in obj {
                        target.insert(k.clone(), v.clone());
                    }
                }
            }
            BackupSection::TranscriptionFilters => {
                if let Some(target) = cfg_json.as_object_mut() {
                    for (k, v) in obj {
                        if k != "hallucination_packs" {
                            target.insert(k.clone(), v.clone());
                        }
                    }
                }
                if let Some(packs) =
                    take_field::<Vec<HallucinationFilterPack>>(payload, "hallucination_packs")
                    && !packs.is_empty()
                {
                    *dst.hallucination_packs = packs;
                }
            }
            BackupSection::SpeechAsrOverrides => {
                if let Some(target) = cfg_json.as_object_mut()
                    && let Some(v) = obj.get("language_key_overrides")
                {
                    target.insert("language_key_overrides".into(), v.clone());
                }
                if let Some(mut incoming) =
                    take_field::<Vec<crate::profile::AsrEngineProfile>>(payload, "asr_profiles")
                {
                    if !keep_creds {
                        let existing: BTreeMap<_, _> = dst
                            .profiles
                            .asr_profiles
                            .iter()
                            .map(|p| (p.id.clone(), p.api_key.clone()))
                            .collect();
                        for p in &mut incoming {
                            if let Some(key) = existing.get(&p.id) {
                                p.api_key = key.clone();
                            }
                        }
                    }
                    dst.profiles.asr_profiles = incoming;
                    if let Some(active) = take_field::<String>(payload, "active_asr_profile_id")
                        && dst.profiles.asr_profiles.iter().any(|p| p.id == active)
                    {
                        dst.profiles.active_asr_profile_id = active;
                    } else {
                        dst.profiles.active_asr_profile_id = dst
                            .profiles
                            .asr_profiles
                            .first()
                            .map(|p| p.id.clone())
                            .unwrap_or_default();
                    }
                }
            }
            BackupSection::TranslationProxy => {
                if let Some(target) = cfg_json.as_object_mut() {
                    for k in [
                        "enable_translate",
                        "source_language",
                        "target_language",
                        "nmt_offline",
                    ] {
                        if let Some(v) = obj.get(k) {
                            target.insert(k.into(), v.clone());
                        }
                    }
                    if let Some(mut tl) = obj.get("translator").cloned() {
                        if !keep_creds
                            && let Some(tl_obj) = tl.as_object_mut()
                            && let Some(old_tl) =
                                target.get("translator").and_then(|v| v.as_object())
                        {
                            for secret in [
                                "deepl_api_key",
                                "yandex_api_key",
                                "libre_api_key",
                                "cloud_api_keys",
                            ] {
                                if let Some(val) = old_tl.get(secret) {
                                    tl_obj.insert(secret.into(), val.clone());
                                }
                            }
                            if let (Some(llm_new), Some(llm_old)) = (
                                tl_obj.get_mut("llm").and_then(|v| v.as_object_mut()),
                                old_tl.get("llm").and_then(|v| v.as_object()),
                            ) && let Some(val) = llm_old.get("api_key")
                            {
                                llm_new.insert("api_key".into(), val.clone());
                            }
                        }
                        target.insert("translator".into(), tl);
                    }
                    if let Some(prx) = obj.get("proxy").cloned() {
                        if keep_creds {
                            target.insert("proxy".into(), prx);
                        } else if let Ok(mut parsed) =
                            serde_json::from_value::<crate::config::ProxySettings>(prx)
                        {
                            // Keep existing saved proxy credentials if URLs omitted them.
                            let old_cols: BTreeMap<_, _> = dst
                                .config
                                .proxy
                                .collections
                                .iter()
                                .map(|c| (c.id.clone(), c.clone()))
                                .collect();
                            for col in &mut parsed.collections {
                                if let Some(old) = old_cols.get(&col.id) {
                                    if !col.http_proxies.contains('@')
                                        && old.http_proxies.contains('@')
                                    {
                                        col.http_proxies = old.http_proxies.clone();
                                    }
                                    if !col.https_proxies.contains('@')
                                        && old.https_proxies.contains('@')
                                    {
                                        col.https_proxies = old.https_proxies.clone();
                                    }
                                }
                            }
                            target.insert("proxy".into(), to_value(&parsed));
                        }
                    }
                }
                if let Some(mut incoming) = take_field::<Vec<crate::profile::TranslatorProfile>>(
                    payload,
                    "translator_profiles",
                ) && !incoming.is_empty()
                {
                    if !keep_creds {
                        let existing: BTreeMap<_, _> = dst
                            .profiles
                            .translator_profiles
                            .iter()
                            .map(|p| (p.id.clone(), p.api_key.clone()))
                            .collect();
                        for p in &mut incoming {
                            if let Some(key) = existing.get(&p.id) {
                                p.api_key = key.clone();
                            }
                        }
                    }
                    dst.profiles.translator_profiles = incoming;
                    if let Some(active) =
                        take_field::<String>(payload, "active_translator_profile_id")
                        && dst
                            .profiles
                            .translator_profiles
                            .iter()
                            .any(|p| p.id == active)
                    {
                        dst.profiles.active_translator_profile_id = active;
                    } else {
                        dst.profiles.active_translator_profile_id =
                            dst.profiles.translator_profiles[0].id.clone();
                    }
                }
                if let Some(mode) = take_field::<String>(payload, "deepl_pool_mode") {
                    dst.profiles.deepl_pool_mode = mode;
                }
                if let Some(auto) = take_field::<bool>(payload, "deepl_auto_switch") {
                    dst.profiles.deepl_auto_switch = auto;
                }
            }
            BackupSection::HotkeysCustomTasks => {
                if let Some(target) = cfg_json.as_object_mut()
                    && let Some(v) = obj.get("shortcuts")
                {
                    target.insert("shortcuts".into(), v.clone());
                }
                if let Some(tasks) = take_field::<Vec<CustomTask>>(payload, "custom_tasks") {
                    *dst.custom_tasks = tasks;
                }
            }
            BackupSection::OverlaysToolbarIpc => {
                if let Some(target) = cfg_json.as_object_mut() {
                    for k in [
                        "overlay_mode",
                        "open_subtitles_on_capture",
                        "open_subtitles_on_launch",
                        "overlay",
                        "ipc",
                        "quick_control_always_on_top",
                    ] {
                        if let Some(v) = obj.get(k) {
                            target.insert(k.into(), v.clone());
                        }
                    }
                }
                if let Some(mut items) =
                    take_field::<Vec<OverlayToolbarItem>>(payload, "overlay_toolbar")
                    && !items.is_empty()
                {
                    OverlayToolbarItem::group_rows(&mut items);
                    *dst.overlay_toolbar = items;
                }
            }
            BackupSection::TtsSound => {
                if let Some(target) = cfg_json.as_object_mut() {
                    for k in ["sound", "s2s", "tts_studio"] {
                        if let Some(v) = obj.get(k) {
                            target.insert(k.into(), v.clone());
                        }
                    }
                }
                if let Some(incoming) =
                    take_field::<Vec<crate::profile::TtsProfile>>(payload, "tts_profiles")
                    && !incoming.is_empty()
                {
                    dst.profiles.tts_profiles = incoming;
                    if let Some(active) = take_field::<String>(payload, "active_tts_profile_id")
                        && dst.profiles.tts_profiles.iter().any(|p| p.id == active)
                    {
                        dst.profiles.active_tts_profile_id = active;
                    } else {
                        dst.profiles.active_tts_profile_id =
                            dst.profiles.tts_profiles[0].id.clone();
                    }
                }
            }
        }
    }

    if let Ok(rebuilt) = serde_json::from_value::<AppConfig>(cfg_json) {
        *dst.config = rebuilt;
    }
    applied
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn backup_strips_secrets_by_default_and_restores_selected_sections() {
        let mut cfg = AppConfig::default();
        cfg.translator.deepl_api_key = "secret-deepl:fx".into();
        cfg.translator
            .cloud_api_keys
            .insert("openai_api_key".into(), "sk-secret".into());
        cfg.source_language = "ja".into();
        cfg.target_language = "id".into();
        cfg.theme = crate::config::ThemeMode::Light;
        let mut profiles = ProfileStore::default();
        profiles.translator_profiles[0].api_key = "prof-secret".into();

        let src = BackupSource {
            app_version: "2.0.0",
            config: &cfg,
            profiles: &profiles,
            hallucination_packs: &[],
            overlay_toolbar: &[],
            custom_tasks: &[],
        };
        let safe = export_backup(&src, &BackupSection::ALL, false);
        let serialized = serde_json::to_string(&safe).unwrap();
        assert!(!serialized.contains("secret-deepl:fx"));
        assert!(!serialized.contains("sk-secret"));
        assert!(!serialized.contains("prof-secret"));
        assert_eq!(available_sections(&safe).len(), BackupSection::ALL.len());

        let mut dst_cfg = AppConfig::default();
        dst_cfg.translator.deepl_api_key = "keep-local".into();
        dst_cfg.theme = crate::config::ThemeMode::Dark;
        let mut dst_profiles = ProfileStore::default();
        let mut packs = Vec::new();
        let mut tb = Vec::new();
        let mut tasks = Vec::new();
        let mut dst = BackupTarget {
            config: &mut dst_cfg,
            profiles: &mut dst_profiles,
            hallucination_packs: &mut packs,
            overlay_toolbar: &mut tb,
            custom_tasks: &mut tasks,
        };
        let count = apply_backup(&safe, &mut dst, &[BackupSection::TranslationProxy], false);
        assert_eq!(count, 1);
        assert_eq!(dst_cfg.source_language, "ja");
        assert_eq!(dst_cfg.target_language, "id");
        assert_eq!(dst_cfg.translator.deepl_api_key, "keep-local");
        assert_eq!(dst_cfg.theme, crate::config::ThemeMode::Dark);
    }
}

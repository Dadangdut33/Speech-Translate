//! Metadata-only refresh of language choices. Never fetch weights or audio.
use crate::app_view::SpeechTranslateApp;
use crate::state::InfoSeverity;
use serde_json::Value;
use st_core::lang_cache::{ModelLanguages, model_language_source};
use st_core::{LanguageEntry, ModelSpec};
use std::time::Duration;

fn parse(data: &Value) -> Option<Vec<LanguageEntry>> {
    if let Some(languages) = st_core::languages_from_model_metadata(data) {
        return Some(with_auto_detect(languages));
    }
    let mut raw = vec![];
    if let Some(map) = data["lang_to_id"].as_object() {
        for (token, id) in map {
            id.as_u64()?;
            raw.push(token.strip_prefix("<|")?.strip_suffix("|>")?);
        }
    } else {
        let value = data
            .get("support_languages")
            .unwrap_or(&data["cardData"]["language"]);
        if let Some(value) = value.as_str() {
            raw.push(value);
        } else {
            for item in value.as_array()? {
                raw.push(item.as_str()?);
            }
        }
    }
    if raw.is_empty() || raw.len() > 512 {
        return None;
    }
    let labels = st_core::builtin_languages();
    let mut list = vec![];
    for tag in raw {
        if tag.eq_ignore_ascii_case("auto") || tag == "mul" || tag == "und" {
            continue;
        }
        let entry = if let Some(found) = labels
            .iter()
            .find(|l| l.code.eq_ignore_ascii_case(tag) || l.name.eq_ignore_ascii_case(tag))
        {
            found.clone()
        } else {
            let code = st_core::lang_cache::normalized_language_code(tag)?;
            LanguageEntry {
                name: code.to_ascii_uppercase(),
                code,
            }
        };
        if !list.contains(&entry) {
            list.push(entry);
        }
    }
    if list.is_empty() {
        return None;
    }
    list.sort_by(|a, b| a.name.cmp(&b.name));
    if list.len() > 1 {
        list.insert(
            0,
            LanguageEntry {
                code: "auto".into(),
                name: "Auto Detect".into(),
            },
        );
    }
    Some(list)
}

fn with_auto_detect(mut languages: Vec<LanguageEntry>) -> Vec<LanguageEntry> {
    if languages.len() > 1 && !languages.iter().any(|entry| entry.code == "auto") {
        languages.insert(
            0,
            LanguageEntry {
                code: "auto".into(),
                name: "Auto Detect".into(),
            },
        );
    }
    languages
}

async fn fetch_json(client: &reqwest::Client, url: &str) -> Option<Value> {
    let mut resp = client.get(url).send().await.ok()?.error_for_status().ok()?;
    let mut bytes = Vec::new();
    while let Some(chunk) = resp.chunk().await.ok()? {
        if bytes.len() + chunk.len() > 1_048_576 {
            return None;
        }
        bytes.extend_from_slice(&chunk);
    }
    serde_json::from_slice(&bytes).ok()
}

async fn fetch(spec: Option<&ModelSpec>, proxy: Option<String>) -> Option<ModelLanguages> {
    let spec = spec?;
    let source = model_language_source(spec)?;
    let mut client = reqwest::Client::builder()
        .user_agent("SpeechTranslate/2")
        .timeout(Duration::from_secs(12));
    if let Some(proxy) = proxy.filter(|p| !p.is_empty()) {
        client = client.proxy(reqwest::Proxy::all(proxy).ok()?);
    }
    let client = client.build().ok()?;
    let data = fetch_json(&client, &source).await?;
    let (resolved_source, languages) = if let Some(list) = parse(&data) {
        (source, list)
    } else if let Some(base_url) = st_core::lang_cache::base_model_language_source(&data)
        && let Some(base_data) = fetch_json(&client, &base_url).await
        && let Some(list) = parse(&base_data)
    {
        (base_url, list)
    } else {
        return None;
    };
    Some(ModelLanguages {
        source: resolved_source,
        checked: chrono::Utc::now(),
        languages,
    })
}

pub(crate) async fn replace_cache_file(
    tmp: std::path::PathBuf,
    target: std::path::PathBuf,
) -> std::io::Result<()> {
    #[cfg(target_os = "windows")]
    {
        tokio::task::spawn_blocking(move || {
            use std::os::windows::ffi::OsStrExt;
            use windows_sys::Win32::Storage::FileSystem::{MOVEFILE_REPLACE_EXISTING, MoveFileExW};
            let source: Vec<u16> = tmp.as_os_str().encode_wide().chain(Some(0)).collect();
            let destination: Vec<u16> = target.as_os_str().encode_wide().chain(Some(0)).collect();
            // SAFETY: both paths are NUL-terminated UTF-16 buffers that remain alive for the call.
            let moved = unsafe {
                MoveFileExW(
                    source.as_ptr(),
                    destination.as_ptr(),
                    MOVEFILE_REPLACE_EXISTING,
                )
            };
            if moved == 0 {
                Err(std::io::Error::last_os_error())
            } else {
                Ok(())
            }
        })
        .await
        .map_err(std::io::Error::other)?
    }
    #[cfg(not(target_os = "windows"))]
    {
        tokio::fs::rename(tmp, target).await
    }
}

pub fn refresh(app: &SpeechTranslateApp, model_id: Option<String>, web: bool) {
    if !app.catalog_online {
        return;
    }
    let state = app.state.clone();
    let (runtime, dir, spec, proxy, cfg) = {
        let mut s = state.lock();
        if s.language_refresh {
            return;
        }
        s.language_refresh = true;
        s.set_notice(InfoSeverity::Info, "Checking language lists…");
        s.notify_ui();
        (
            s.tokio_rt.clone(),
            s.paths.cache_dir.clone(),
            model_id.and_then(|id| s.registry.spec(&id).cloned()),
            s.config
                .proxy
                .first_proxy_url(&s.config.proxy.asr_downloads),
            s.config.translator.clone(),
        )
    };
    runtime.spawn(async move {
        let translators = async {
            let mut lists = vec![];
            if web && let Ok(client) = st_translate::build_client(&cfg) {
                let fetch = |name: &'static str| {
                    st_translate::try_fetch_dynamic_languages(&client, &cfg, name)
                };
                let (google, bing, lingva, simply, deepl, libre) = tokio::join!(
                    fetch("google"),
                    fetch("bing"),
                    fetch("lingva"),
                    fetch("simply_translate"),
                    fetch("deepl"),
                    fetch("libre")
                );
                for (name, result) in [
                    ("google", google),
                    ("bing", bing),
                    ("lingva", lingva),
                    ("simply_translate", simply),
                    ("deepl", deepl),
                    ("libre", libre),
                ] {
                    if let Some(entries) = result {
                        lists.push((name, entries));
                    }
                }
            }
            lists
        };
        let (refreshed, lists) = tokio::join!(fetch(spec.as_ref(), proxy), translators);
        let mut updates = vec![];
        let cache = {
            let mut s = state.lock();
            if s.paths.cache_dir != dir {
                s.language_refresh = false;
                s.notify_ui();
                return;
            }
            if let (Some(spec), Some(record)) = (&spec, refreshed)
                && s.registry.spec(&spec.id) == Some(spec)
                && !s.lang_cache.has_manual_model_languages(&spec.id)
            {
                let count = record.languages.iter().filter(|v| v.code != "auto").count();
                updates.push(format!("{} · {count} languages", spec.display_name));
                s.lang_cache.asr_models.insert(spec.id.clone(), record);
                s.model_lang_page = 0;
                if s.profiles
                    .active_asr()
                    .is_some_and(|a| a.model_id == spec.id)
                    && !s.is_recording
                {
                    s.ensure_source_language();
                }
            }
            if !lists.is_empty() {
                updates.push(format!("{} translator lists", lists.len()));
                for (provider, languages) in lists {
                    if provider == "google" {
                        s.lang_cache.update_provider("default", languages.clone());
                    }
                    if provider == "deepl" {
                        s.lang_cache.update_provider("deepl", languages.clone());
                    }
                    let key = if provider == "libre" {
                        "libre".to_owned()
                    } else {
                        format!("web:{provider}")
                    };
                    s.lang_cache.update_provider(key, languages);
                }
            }
            s.lang_cache.clone()
        };
        let (level, message) = if updates.is_empty() {
            (
                InfoSeverity::Warning,
                "No language metadata available. Kept existing choices.".to_string(),
            )
        } else {
            // The cache is written only here. Readers always see a complete file.
            let tmp = dir.join("languages.json.tmp");
            let saved = if let Ok(data) = serde_json::to_vec_pretty(&cache) {
                tokio::fs::create_dir_all(&dir).await.is_ok()
                    && tokio::fs::write(&tmp, data).await.is_ok()
                    && replace_cache_file(tmp, dir.join("languages.json"))
                        .await
                        .is_ok()
            } else {
                false
            };
            if saved {
                (
                    InfoSeverity::Success,
                    format!("Updated {}", updates.join(" and ")),
                )
            } else {
                (
                    InfoSeverity::Warning,
                    "Language choices updated for this session. Could not write the cache."
                        .to_string(),
                )
            }
        };
        let mut s = state.lock();
        s.language_refresh = false;
        s.set_notice(level, message);
        s.notify_ui();
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[tokio::test]
    async fn profile_change_and_swap_respect_active_language_set() {
        let root = std::env::temp_dir().join(uuid::Uuid::new_v4().to_string());
        let state =
            crate::AppState::init_in_dir(tokio::runtime::Handle::current(), Some(root.clone()));
        {
            let mut s = state.lock();
            s.profiles.add_asr_profile(st_core::AsrEngineProfile {
                id: "test-trit".into(),
                name: "Test Trit".into(),
                backend: st_core::AsrBackendTab::Trit,
                model_id: "trit-moonshine".into(),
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
                runtime_pack_id: "trit".into(),
            });
            s.config.source_language = "fr".into();
            s.ensure_source_language();
            assert_eq!(s.config.source_language, "en");
            s.config.target_language = "fr".into();
            s.swap_languages();
            assert_eq!(s.config.source_language, "en");
            if let Some(p) = s.profiles.active_asr_mut() {
                p.model_id = "trit-qwen-06".into();
            }
            s.swap_languages();
            assert_eq!(s.config.source_language, "fr");
            assert_eq!(s.config.target_language, "en");
        }
        drop(state);
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn checkpoint_metadata_accepts_only_language_tokens() {
        let languages = parse(&json!({"lang_to_id":{"<|en|>":50259,"<|yue|>":50358}})).unwrap();
        assert_eq!(languages[0].code, "auto");
        assert!(languages.iter().any(|l| l.code == "yue"));
        let listed =
            parse(&json!({"support_languages":["English","Filipino","Chinese","English"]}))
                .unwrap();
        assert_eq!(listed.len(), 4);
        assert!(listed.iter().any(|l| l.code == "fil"));
        assert_eq!(
            parse(&json!({"cardData":{"language":"fr"}})).unwrap()[0].code,
            "fr"
        );
        assert_eq!(
            parse(&json!({"cardData":{"language":["pt-br"]}})).unwrap()[0].code,
            "pt-BR"
        );
        assert!(parse(&json!({"cardData":{"language":["mul"]}})).is_none());
        assert!(parse(&json!({"lang_to_id":{"<|en|>":1,"<|abc>":4}})).is_none());
        assert!(parse(&json!({"cardData":{"language":["en","header\ninjection"]}})).is_none());
    }

    #[tokio::test]
    async fn cache_replacement_updates_an_existing_file() {
        let root = std::env::temp_dir().join(format!("st-language-cache-{}", uuid::Uuid::new_v4()));
        tokio::fs::create_dir_all(&root).await.unwrap();
        let tmp = root.join("languages.json.tmp");
        let target = root.join("languages.json");
        tokio::fs::write(&tmp, br#"{"revision":2}"#).await.unwrap();
        tokio::fs::write(&target, br#"{"revision":1}"#)
            .await
            .unwrap();

        replace_cache_file(tmp.clone(), target.clone())
            .await
            .unwrap();

        assert_eq!(
            tokio::fs::read(&target).await.unwrap(),
            br#"{"revision":2}"#
        );
        assert!(!tmp.exists());
        tokio::fs::remove_dir_all(root).await.unwrap();
    }
}

use st_core::TranslatorConfig;
use std::time::Duration;

/// Dynamically fetches the supported languages list from live web/API endpoints where available
/// (LibreTranslate/Argos, DeepL, Bing/Microsoft, Lingva, SimplyTranslate, Apertium, etc.) with
/// graceful fallback to the per-engine catalog so callers can persist it in `LanguageCache`.
pub async fn fetch_dynamic_languages(
    client: &reqwest::Client,
    cfg: &TranslatorConfig,
    provider: &str,
) -> Vec<st_core::LanguageEntry> {
    if let Some(languages) = try_fetch_dynamic_languages(client, cfg, provider).await {
        return languages;
    }
    let p = provider.trim().to_lowercase();
    let cache = st_core::LanguageCache::default();
    st_core::languages_for_translator(&st_core::TranslatorKind::WebFree { provider: p }, &cache)
}

/// Refresh only the requested provider. Failure must leave cached results intact.
pub async fn try_fetch_dynamic_languages(
    client: &reqwest::Client,
    cfg: &TranslatorConfig,
    provider: &str,
) -> Option<Vec<st_core::LanguageEntry>> {
    let p = provider.trim().to_lowercase();
    if p == "libre" || p == "libretranslate" || p == "argos" {
        let base = if p == "argos" {
            "https://translate.argosopentech.com"
        } else {
            cfg.libre_url.trim_end_matches('/')
        };
        let url = format!("{base}/languages");
        if let Ok(resp) = client
            .get(&url)
            .timeout(Duration::from_secs(6))
            .send()
            .await
        {
            if let Ok(arr) = resp.json::<Vec<serde_json::Value>>().await {
                let mut out = vec![st_core::LanguageEntry {
                    code: "auto".into(),
                    name: "Auto Detect".into(),
                }];
                for item in arr {
                    if let (Some(c), Some(n)) = (
                        item.get("code").and_then(|v| v.as_str()),
                        item.get("name").and_then(|v| v.as_str()),
                    ) {
                        out.push(st_core::LanguageEntry {
                            code: c.to_string(),
                            name: n.to_string(),
                        });
                    }
                }
                if out.len() > 2 {
                    return Some(out);
                }
            }
        }
    }
    if p == "lingva" {
        if let Ok(resp) = client
            .get("https://lingva.ml/api/v1/languages")
            .timeout(Duration::from_secs(6))
            .send()
            .await
        {
            if let Ok(json) = resp.json::<serde_json::Value>().await {
                if let Some(arr) = json.get("languages").and_then(|v| v.as_array()) {
                    let mut out = vec![st_core::LanguageEntry {
                        code: "auto".into(),
                        name: "Auto Detect".into(),
                    }];
                    for item in arr {
                        if let (Some(c), Some(n)) = (
                            item.get("code").and_then(|v| v.as_str()),
                            item.get("name").and_then(|v| v.as_str()),
                        ) {
                            if !c.eq_ignore_ascii_case("auto") {
                                out.push(st_core::LanguageEntry {
                                    code: c.to_string(),
                                    name: n.to_string(),
                                });
                            }
                        }
                    }
                    if out.len() > 5 {
                        return Some(out);
                    }
                }
            }
        }
    }
    if p == "simply_translate" {
        if let Ok(resp) = client
            .get("https://simplytranslate.org/api/languages?engine=google")
            .timeout(Duration::from_secs(6))
            .send()
            .await
        {
            if let Ok(map) = resp
                .json::<serde_json::Map<String, serde_json::Value>>()
                .await
            {
                let mut out = vec![st_core::LanguageEntry {
                    code: "auto".into(),
                    name: "Auto Detect".into(),
                }];
                for (code, val) in map {
                    if let Some(name) = val.as_str() {
                        if !code.eq_ignore_ascii_case("auto") {
                            out.push(st_core::LanguageEntry {
                                code,
                                name: name.to_string(),
                            });
                        }
                    }
                }
                out[1..].sort_by(|a, b| a.name.cmp(&b.name));
                if out.len() > 5 {
                    return Some(out);
                }
            }
        }
    }
    if p == "libre" && !cfg.libre_url.trim().is_empty() {
        let base = cfg.libre_url.trim().trim_end_matches('/');
        if let Ok(resp) = client
            .get(format!("{base}/languages"))
            .timeout(Duration::from_secs(6))
            .send()
            .await
            && let Ok(arr) = resp.json::<Vec<serde_json::Value>>().await
        {
            let mut out = vec![st_core::LanguageEntry {
                code: "auto".into(),
                name: "Auto Detect".into(),
            }];
            for item in arr {
                if let (Some(c), Some(n)) = (
                    item.get("code").and_then(|v| v.as_str()),
                    item.get("name").and_then(|v| v.as_str()),
                ) {
                    out.push(st_core::LanguageEntry {
                        code: c.to_owned(),
                        name: n.to_owned(),
                    });
                }
            }
            if out.len() > 2 {
                return Some(out);
            }
        }
    }
    if p == "deepl" && !cfg.deepl_api_key.trim().is_empty() {
        let ep = if cfg.deepl_use_pro || !cfg.deepl_api_key.trim().ends_with(":fx") {
            "https://api.deepl.com/v2/languages?type=target"
        } else {
            "https://api-free.deepl.com/v2/languages?type=target"
        };
        if let Ok(resp) = client
            .get(ep)
            .header(
                "Authorization",
                format!("DeepL-Auth-Key {}", cfg.deepl_api_key.trim()),
            )
            .timeout(Duration::from_secs(6))
            .send()
            .await
        {
            if let Ok(arr) = resp.json::<Vec<serde_json::Value>>().await {
                let mut out = vec![st_core::LanguageEntry {
                    code: "auto".into(),
                    name: "Auto Detect".into(),
                }];
                for item in arr {
                    if let (Some(c), Some(n)) = (
                        item.get("language").and_then(|v| v.as_str()),
                        item.get("name").and_then(|v| v.as_str()),
                    ) {
                        out.push(st_core::LanguageEntry {
                            code: c.to_lowercase(),
                            name: n.to_string(),
                        });
                    }
                }
                if out.len() > 2 {
                    return Some(out);
                }
            }
        }
    }
    if p == "google" || p == "default" {
        let data = client
            .get("https://translate.googleapis.com/translate_a/l?client=gtx&hl=en")
            .timeout(Duration::from_secs(6))
            .send()
            .await
            .ok()?
            .error_for_status()
            .ok()?
            .json::<serde_json::Value>()
            .await
            .ok()?;
        let mut languages = vec![st_core::LanguageEntry {
            code: "auto".into(),
            name: "Auto Detect".into(),
        }];
        for (code, name) in data["tl"].as_object()? {
            languages.push(st_core::LanguageEntry {
                code: code.clone(),
                name: name.as_str()?.to_owned(),
            });
        }
        languages[1..].sort_by(|a, b| a.name.cmp(&b.name));
        return (languages.len() > 10).then_some(languages);
    }
    if p == "bing" {
        if let Ok(resp) = client
            .get("https://api.cognitive.microsofttranslator.com/languages?api-version=3.0&scope=translation")
            .timeout(Duration::from_secs(6))
            .send()
            .await
        {
            if let Ok(json) = resp.json::<serde_json::Value>().await {
                if let Some(map) = json.get("translation").and_then(|v| v.as_object()) {
                    let mut out = vec![st_core::LanguageEntry {
                        code: "auto".into(),
                        name: "Auto Detect".into(),
                    }];
                    for (code, info) in map {
                        let name = info
                            .get("name")
                            .and_then(|v| v.as_str())
                            .unwrap_or(code.as_str());
                        out.push(st_core::LanguageEntry {
                            code: code.clone(),
                            name: name.to_string(),
                        });
                    }
                    out[1..].sort_by(|a, b| a.name.cmp(&b.name));
                    if out.len() > 10 {
                        return Some(out);
                    }
                }
            }
        }
    }
    None
}

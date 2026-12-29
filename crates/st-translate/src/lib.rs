pub mod argos;
mod local_languages;
mod nmt;
pub mod web_free;

pub use web_free::{
    FREE_WEB_PROVIDERS, FreeWebProviderInfo, ProviderProbeResult, fetch_dynamic_languages,
    probe_free_provider, provider_display_name, translate_free_web, try_fetch_dynamic_languages,
};

use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use st_core::{TranslatorConfig, TranslatorKind};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum TranslateError {
    #[error("Missing API key for {0}. Configure it in Settings -> Translation.")]
    MissingApiKey(String),
    #[error("Unsupported translation engine in text API path: {0}")]
    UnsupportedEngine(String),
    #[error("{0}")]
    Offline(String),
    #[error("HTTP error ({status}): {body}")]
    HttpStatus { status: u16, body: String },
    #[error("Network error: {0}")]
    Network(#[from] reqwest::Error),
    #[error("Parse error: {0}")]
    Parse(String),
}

#[async_trait]
pub trait Translator: Send + Sync {
    async fn translate_batch(
        &self,
        texts: &[String],
        source_lang: &str,
        target_lang: &str,
    ) -> Result<Vec<String>, TranslateError>;
}

/// Called by the background idle sampler, outside the app state lock.
pub fn unload_idle(timeout: std::time::Duration) {
    argos::unload_idle(timeout);
    nmt::unload_idle(timeout);
}

/// Load the same cached engine used by live requests, without translating dummy
/// text or sending a request to any external translation service.
pub async fn warm_local_translation(
    kind: &TranslatorKind,
    cfg: &TranslatorConfig,
    from: &str,
    to: &str,
) -> Result<(), String> {
    let Some((paths, options, mode)) = &cfg.offline else {
        return Err("Local translation requires the app's model and runtime folders.".into());
    };
    match kind {
        TranslatorKind::LocalOnnxNmt => {
            nmt::translate(paths, options, *mode, &[], from, to, None).await?
        }
        TranslatorKind::Argos => argos::translate(paths, &[], from, to, None).await?,
        _ => return Ok(()),
    };
    Ok(())
}

/// Shared batch, live, and preview dispatch. Offline engines bypass all web providers.
pub async fn translate_texts(
    kind: &TranslatorKind,
    cfg: &TranslatorConfig,
    texts: &[String],
    source_lang: &str,
    target_lang: &str,
    custom_llm_prompt: Option<&str>,
) -> Result<Vec<String>, TranslateError> {
    translate_texts_with_progress(
        kind,
        cfg,
        texts,
        source_lang,
        target_lang,
        custom_llm_prompt,
        None,
    )
    .await
}

/// Reports completed cue counts for incremental engines. Providers that accept
/// one contextual request only report completion via the returned result.
pub type TranslationProgress = Box<dyn Fn(usize) + Send + Sync>;

pub async fn translate_texts_with_progress(
    kind: &TranslatorKind,
    cfg: &TranslatorConfig,
    texts: &[String],
    source_lang: &str,
    target_lang: &str,
    custom_llm_prompt: Option<&str>,
    progress: Option<TranslationProgress>,
) -> Result<Vec<String>, TranslateError> {
    if texts.is_empty() {
        return Ok(Vec::new());
    }
    if matches!(kind, TranslatorKind::LocalOnnxNmt | TranslatorKind::Argos) {
        let (paths, options, mode) = cfg.offline.as_ref().ok_or_else(|| {
            TranslateError::Offline(
                "Local translation needs the app's model and runtime folders.".into(),
            )
        })?;
        let result = if kind == &TranslatorKind::Argos {
            argos::translate(paths, texts, source_lang, target_lang, progress).await
        } else {
            nmt::translate(
                paths,
                options,
                *mode,
                texts,
                source_lang,
                target_lang,
                progress,
            )
            .await
        };
        return result.map_err(TranslateError::Offline);
    }
    let client = build_client(cfg)?;

    match kind {
        TranslatorKind::WebFree { provider } => {
            translate_free_web(&client, cfg, provider, texts, source_lang, target_lang).await
        }
        TranslatorKind::Google => {
            translate_free_web(&client, cfg, "google", texts, source_lang, target_lang).await
        }
        TranslatorKind::MicrosoftBing => {
            translate_free_web(&client, cfg, "bing", texts, source_lang, target_lang).await
        }
        TranslatorKind::MyMemory => {
            translate_free_web(&client, cfg, "mymemory", texts, source_lang, target_lang).await
        }
        TranslatorKind::DeepL => {
            if cfg.deepl_api_key.trim().is_empty() {
                // Zero-key convenience: fall back to DeepL Web when no API key is configured.
                translate_free_web(&client, cfg, "deepl_web", texts, source_lang, target_lang).await
            } else {
                translate_deepl(&client, cfg, texts, source_lang, target_lang).await
            }
        }
        TranslatorKind::Yandex => {
            if cfg.yandex_api_key.trim().is_empty() {
                translate_free_web(&client, cfg, "yandex_web", texts, source_lang, target_lang)
                    .await
            } else {
                translate_yandex(&client, cfg, texts, source_lang, target_lang).await
            }
        }
        TranslatorKind::LibreTranslate => {
            translate_libre(&client, cfg, texts, source_lang, target_lang, progress).await
        }
        TranslatorKind::LlmOpenAiCompat => {
            translate_llm(
                &client,
                cfg,
                texts,
                source_lang,
                target_lang,
                custom_llm_prompt,
            )
            .await
        }
        TranslatorKind::WhisperNativeToEnglish => Err(TranslateError::UnsupportedEngine(
            "WhisperDirect translates directly during ASR inference (set target = English)".into(),
        )),
        TranslatorKind::LocalOnnxNmt | TranslatorKind::Argos => {
            unreachable!("handled locally above")
        }
    }
}

pub fn build_client(cfg: &TranslatorConfig) -> Result<reqwest::Client, TranslateError> {
    let mut builder = reqwest::Client::builder()
        .user_agent("Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/126.0.0.0 Safari/537.36")
        .timeout(std::time::Duration::from_secs(20));
    if cfg.enable_proxy && !cfg.http_proxy.trim().is_empty() {
        if let Ok(proxy) = reqwest::Proxy::all(cfg.http_proxy.trim()) {
            builder = builder.proxy(proxy);
        }
    }
    Ok(builder.build()?)
}

async fn translate_deepl(
    client: &reqwest::Client,
    cfg: &TranslatorConfig,
    texts: &[String],
    source_lang: &str,
    target_lang: &str,
) -> Result<Vec<String>, TranslateError> {
    let key = cfg.deepl_api_key.trim();
    if key.is_empty() {
        return Err(TranslateError::MissingApiKey("DeepL".into()));
    }
    let endpoint = if cfg.deepl_use_pro || !key.ends_with(":fx") {
        "https://api.deepl.com/v2/translate"
    } else {
        "https://api-free.deepl.com/v2/translate"
    };

    #[derive(Serialize)]
    struct DeepLReq<'a> {
        text: &'a [String],
        #[serde(skip_serializing_if = "Option::is_none")]
        source_lang: Option<String>,
        target_lang: String,
    }
    #[derive(Deserialize)]
    struct DeepLResp {
        translations: Vec<DeepLItem>,
    }
    #[derive(Deserialize)]
    struct DeepLItem {
        text: String,
    }

    let payload = DeepLReq {
        text: texts,
        source_lang: if source_lang == "auto" || source_lang.is_empty() {
            None
        } else {
            Some(source_lang.to_uppercase())
        },
        target_lang: target_lang.to_uppercase(),
    };

    let resp = client
        .post(endpoint)
        .header("Authorization", format!("DeepL-Auth-Key {key}"))
        .json(&payload)
        .send()
        .await?;
    let status = resp.status();
    let body = resp.text().await?;
    if !status.is_success() {
        return Err(TranslateError::HttpStatus {
            status: status.as_u16(),
            body,
        });
    }
    let parsed: DeepLResp =
        serde_json::from_str(&body).map_err(|e| TranslateError::Parse(e.to_string()))?;
    Ok(parsed.translations.into_iter().map(|t| t.text).collect())
}

async fn translate_yandex(
    client: &reqwest::Client,
    cfg: &TranslatorConfig,
    texts: &[String],
    source_lang: &str,
    target_lang: &str,
) -> Result<Vec<String>, TranslateError> {
    let key = cfg.yandex_api_key.trim();
    if key.is_empty() {
        return Err(TranslateError::MissingApiKey("Yandex Translate".into()));
    }

    #[derive(Serialize)]
    #[serde(rename_all = "camelCase")]
    struct YandexReq<'a> {
        #[serde(skip_serializing_if = "Option::is_none")]
        folder_id: Option<&'a str>,
        #[serde(skip_serializing_if = "Option::is_none")]
        source_language_code: Option<&'a str>,
        target_language_code: &'a str,
        texts: &'a [String],
    }
    #[derive(Deserialize)]
    struct YandexResp {
        translations: Vec<YandexItem>,
    }
    #[derive(Deserialize)]
    struct YandexItem {
        text: String,
    }

    let payload = YandexReq {
        folder_id: (!cfg.yandex_folder_id.trim().is_empty()).then_some(cfg.yandex_folder_id.trim()),
        source_language_code: (source_lang != "auto" && !source_lang.is_empty())
            .then_some(source_lang),
        target_language_code: target_lang,
        texts,
    };

    let resp = client
        .post("https://translate.api.cloud.yandex.net/translate/v2/translate")
        .header("Authorization", format!("Api-Key {key}"))
        .json(&payload)
        .send()
        .await?;
    let status = resp.status();
    let body = resp.text().await?;
    if !status.is_success() {
        return Err(TranslateError::HttpStatus {
            status: status.as_u16(),
            body,
        });
    }
    let parsed: YandexResp =
        serde_json::from_str(&body).map_err(|e| TranslateError::Parse(e.to_string()))?;
    Ok(parsed.translations.into_iter().map(|t| t.text).collect())
}

async fn translate_libre(
    client: &reqwest::Client,
    cfg: &TranslatorConfig,
    texts: &[String],
    source_lang: &str,
    target_lang: &str,
    progress: Option<TranslationProgress>,
) -> Result<Vec<String>, TranslateError> {
    let url = format!("{}/translate", cfg.libre_url.trim_end_matches('/'));
    let mut results = Vec::with_capacity(texts.len());
    for text in texts {
        let mut body = serde_json::json!({
            "q": text,
            "source": if source_lang.is_empty() { "auto" } else { source_lang },
            "target": target_lang,
            "format": "text"
        });
        if !cfg.libre_api_key.trim().is_empty() {
            body["api_key"] = serde_json::Value::String(cfg.libre_api_key.clone());
        }
        let resp = client.post(&url).json(&body).send().await?;
        let status = resp.status();
        let raw = resp.text().await?;
        if !status.is_success() {
            return Err(TranslateError::HttpStatus {
                status: status.as_u16(),
                body: raw,
            });
        }
        let parsed: serde_json::Value =
            serde_json::from_str(&raw).map_err(|e| TranslateError::Parse(e.to_string()))?;
        let translated = parsed
            .get("translatedText")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        results.push(translated);
        if let Some(report) = &progress {
            report(results.len());
        }
    }
    Ok(results)
}

async fn translate_llm(
    client: &reqwest::Client,
    cfg: &TranslatorConfig,
    texts: &[String],
    source_lang: &str,
    target_lang: &str,
    custom_prompt: Option<&str>,
) -> Result<Vec<String>, TranslateError> {
    let llm = &cfg.llm;
    let endpoint = format!("{}/chat/completions", llm.base_url.trim_end_matches('/'));
    let sys_prompt = custom_prompt.unwrap_or(&llm.system_prompt);
    let joined = texts.join("\n");
    let user_msg = format!(
        "Translate from '{source_lang}' to '{target_lang}'. Preserve line count ({} lines) exactly:\n{joined}",
        texts.len()
    );

    let payload = serde_json::json!({
        "model": llm.model,
        "temperature": 0.2,
        "messages": [
            {"role": "system", "content": sys_prompt},
            {"role": "user", "content": user_msg}
        ]
    });

    let mut req = client.post(&endpoint).json(&payload);
    if !llm.api_key.trim().is_empty() {
        req = req.bearer_auth(llm.api_key.trim());
    }
    let resp = req.send().await?;
    let status = resp.status();
    let raw = resp.text().await?;
    if !status.is_success() {
        return Err(TranslateError::HttpStatus {
            status: status.as_u16(),
            body: raw,
        });
    }
    let json: serde_json::Value =
        serde_json::from_str(&raw).map_err(|e| TranslateError::Parse(e.to_string()))?;
    let content = json
        .pointer("/choices/0/message/content")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim();

    let lines: Vec<String> = content.lines().map(|l| l.trim().to_string()).collect();
    if lines.len() == texts.len() {
        Ok(lines)
    } else {
        Ok(vec![content.to_string()])
    }
}

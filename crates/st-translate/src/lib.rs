use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use st_core::{TranslatorConfig, TranslatorKind};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum TranslateError {
    #[error("Missing API key for {0}. Add it in Settings → Translation.")]
    MissingApiKey(String),
    #[error("Unsupported translation engine in text API path: {0}")]
    UnsupportedEngine(String),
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

/// Unified async translator supporting Google, DeepL (#74, #86), Yandex (#74),
/// LibreTranslate, MyMemory, and context-aware OpenAI-compatible LLMs (OpenAI/Gemini/Claude/Ollama).
pub async fn translate_texts(
    kind: &TranslatorKind,
    cfg: &TranslatorConfig,
    texts: &[String],
    source_lang: &str,
    target_lang: &str,
    custom_llm_prompt: Option<&str>,
) -> Result<Vec<String>, TranslateError> {
    if texts.is_empty() {
        return Ok(Vec::new());
    }
    let client = build_client(cfg)?;

    match kind {
        TranslatorKind::Google => translate_google(&client, texts, source_lang, target_lang).await,
        TranslatorKind::DeepL => translate_deepl(&client, cfg, texts, source_lang, target_lang).await,
        TranslatorKind::Yandex => translate_yandex(&client, cfg, texts, source_lang, target_lang).await,
        TranslatorKind::LibreTranslate => translate_libre(&client, cfg, texts, source_lang, target_lang).await,
        TranslatorKind::MyMemory => translate_mymemory(&client, texts, source_lang, target_lang).await,
        TranslatorKind::LlmOpenAiCompat => {
            translate_llm(&client, cfg, texts, source_lang, target_lang, custom_llm_prompt).await
        }
        TranslatorKind::MicrosoftBing => translate_google(&client, texts, source_lang, target_lang).await,
        TranslatorKind::WhisperNativeToEnglish => Err(TranslateError::UnsupportedEngine(
            "WhisperDirect translates directly during ASR inference (set target = English)".into(),
        )),
        TranslatorKind::LocalOnnxNmt => Err(TranslateError::UnsupportedEngine(
            "Offline ONNX NMT requires downloading an NLLB/Opus-MT model in Model Hub".into(),
        )),
    }
}

fn build_client(cfg: &TranslatorConfig) -> Result<reqwest::Client, TranslateError> {
    let mut builder = reqwest::Client::builder()
        .user_agent("Speech-Translate/2.0")
        .timeout(std::time::Duration::from_secs(20));
    if cfg.enable_proxy && !cfg.http_proxy.trim().is_empty() {
        if let Ok(proxy) = reqwest::Proxy::all(cfg.http_proxy.trim()) {
            builder = builder.proxy(proxy);
        }
    }
    Ok(builder.build()?)
}

async fn translate_google(
    client: &reqwest::Client,
    texts: &[String],
    source_lang: &str,
    target_lang: &str,
) -> Result<Vec<String>, TranslateError> {
    let sl = if source_lang.is_empty() || source_lang == "auto" {
        "auto"
    } else {
        source_lang
    };
    let mut results = Vec::with_capacity(texts.len());
    for text in texts {
        if text.trim().is_empty() {
            results.push(String::new());
            continue;
        }
        let url = format!(
            "https://translate.googleapis.com/translate_a/single?client=gtx&sl={}&tl={}&dt=t&q={}",
            urlencoding::encode(sl),
            urlencoding::encode(target_lang),
            urlencoding::encode(text)
        );
        let resp = client.get(&url).send().await?;
        let status = resp.status();
        let body = resp.text().await?;
        if !status.is_success() {
            return Err(TranslateError::HttpStatus {
                status: status.as_u16(),
                body,
            });
        }
        let json: serde_json::Value =
            serde_json::from_str(&body).map_err(|e| TranslateError::Parse(e.to_string()))?;
        let mut joined = String::new();
        if let Some(arr) = json.get(0).and_then(|v| v.as_array()) {
            for item in arr {
                if let Some(seg) = item.get(0).and_then(|v| v.as_str()) {
                    joined.push_str(seg);
                }
            }
        }
        results.push(joined);
    }
    Ok(results)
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
        source_language_code: (source_lang != "auto" && !source_lang.is_empty()).then_some(source_lang),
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
    }
    Ok(results)
}

async fn translate_mymemory(
    client: &reqwest::Client,
    texts: &[String],
    source_lang: &str,
    target_lang: &str,
) -> Result<Vec<String>, TranslateError> {
    let sl = if source_lang == "auto" || source_lang.is_empty() {
        "en"
    } else {
        source_lang
    };
    let pair = format!("{sl}|{target_lang}");
    let mut results = Vec::with_capacity(texts.len());
    for text in texts {
        let url = format!(
            "https://api.mymemory.translated.net/get?q={}&langpair={}",
            urlencoding::encode(text),
            urlencoding::encode(&pair)
        );
        let resp = client.get(&url).send().await?;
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
        let tl = json
            .pointer("/responseData/translatedText")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        results.push(tl);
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

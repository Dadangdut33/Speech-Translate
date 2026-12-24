use super::norm_lang;
use crate::TranslateError;
use std::time::Duration;

/// 1. Google Translate GTX public web interface (no key).
pub async fn web_google(
    client: &reqwest::Client,
    texts: &[String],
    source_lang: &str,
    target_lang: &str,
) -> Result<Vec<String>, TranslateError> {
    let sl = norm_lang(source_lang);
    let tl = norm_lang(target_lang);
    let mut results = Vec::with_capacity(texts.len());
    for text in texts {
        if text.trim().is_empty() {
            results.push(String::new());
            continue;
        }
        let url = format!(
            "https://translate.googleapis.com/translate_a/single?client=gtx&sl={}&tl={}&dt=t&q={}",
            urlencoding::encode(&sl),
            urlencoding::encode(&tl),
            urlencoding::encode(text)
        );
        let resp = client
            .get(&url)
            .timeout(Duration::from_secs(12))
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

/// 2. Microsoft / Bing Edge free cognitive translator (bootstraps short-lived free JWT token).
pub(super) async fn web_bing_edge(
    client: &reqwest::Client,
    texts: &[String],
    source_lang: &str,
    target_lang: &str,
) -> Result<Vec<String>, TranslateError> {
    let token_resp = client
        .get("https://edge.microsoft.com/translate/auth")
        .timeout(Duration::from_secs(10))
        .send()
        .await?;
    if !token_resp.status().is_success() {
        return Err(TranslateError::HttpStatus {
            status: token_resp.status().as_u16(),
            body: "Failed to fetch Edge Translator token".into(),
        });
    }
    let jwt = token_resp.text().await?;
    let tl = match norm_lang(target_lang).as_str() {
        "zh" => "zh-Hans".to_string(),
        other => other.to_string(),
    };
    let sl = norm_lang(source_lang);
    let url = if sl == "auto" {
        format!(
            "https://api-edge.cognitive.microsofttranslator.com/translate?api-version=3.0&to={}",
            urlencoding::encode(&tl)
        )
    } else {
        format!(
            "https://api-edge.cognitive.microsofttranslator.com/translate?api-version=3.0&from={}&to={}",
            urlencoding::encode(&sl),
            urlencoding::encode(&tl)
        )
    };
    let body: Vec<serde_json::Value> = texts
        .iter()
        .map(|t| serde_json::json!({ "Text": t }))
        .collect();
    let resp = client
        .post(&url)
        .bearer_auth(jwt.trim())
        .json(&body)
        .timeout(Duration::from_secs(12))
        .send()
        .await?;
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
    let mut out = Vec::with_capacity(texts.len());
    if let Some(arr) = parsed.as_array() {
        for item in arr {
            let txt = item
                .pointer("/translations/0/text")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            out.push(txt);
        }
    }
    if out.len() != texts.len() {
        return Err(TranslateError::Parse("Bing response count mismatch".into()));
    }
    Ok(out)
}

/// 3. DeepL Free Web JSON-RPC endpoint (no API key).
pub(super) async fn web_deepl_rpc(
    client: &reqwest::Client,
    texts: &[String],
    source_lang: &str,
    target_lang: &str,
) -> Result<Vec<String>, TranslateError> {
    let sl = norm_lang(source_lang);
    let src_code = if sl == "auto" {
        "auto".to_string()
    } else {
        sl.to_uppercase()
    };
    let tgt_code = target_lang.trim().to_uppercase();
    let mut results = Vec::with_capacity(texts.len());
    let base_ts = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(1_700_000_000_000);

    for (idx, text) in texts.iter().enumerate() {
        if text.trim().is_empty() {
            results.push(String::new());
            continue;
        }
        let i_count = text.chars().filter(|&c| c == 'i').count() as u64 + 1;
        let ts = base_ts - (base_ts % i_count) + i_count;
        let payload = serde_json::json!({
            "jsonrpc": "2.0",
            "method": "LMT_handle_texts",
            "id": 100_000 + idx,
            "params": {
                "texts": [{ "text": text, "requestAlternatives": 0 }],
                "splitting": "newlines",
                "lang": {
                    "source_lang_user_selected": src_code,
                    "target_lang": tgt_code
                },
                "timestamp": ts
            }
        });
        let resp = client
            .post("https://www2.deepl.com/jsonrpc")
            .header("Content-Type", "application/json")
            .header("Referer", "https://www.deepl.com/")
            .json(&payload)
            .timeout(Duration::from_secs(12))
            .send()
            .await?;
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
            .pointer("/result/texts/0/text")
            .and_then(|v| v.as_str())
            .ok_or_else(|| TranslateError::Parse("DeepL Web returned empty text".into()))?;
        results.push(tl.to_string());
    }
    Ok(results)
}

/// 4. Yandex Web free translation endpoint.
pub(super) async fn web_yandex_free(
    client: &reqwest::Client,
    texts: &[String],
    source_lang: &str,
    target_lang: &str,
) -> Result<Vec<String>, TranslateError> {
    let sl = norm_lang(source_lang);
    let lang_param = if sl == "auto" {
        target_lang.to_lowercase()
    } else {
        format!("{}-{}", sl, target_lang.to_lowercase())
    };
    let mut results = Vec::with_capacity(texts.len());
    for text in texts {
        if text.trim().is_empty() {
            results.push(String::new());
            continue;
        }
        let url = format!(
            "https://translate.yandex.net/api/v1/tr.json/translate?srv=android&lang={}",
            urlencoding::encode(&lang_param)
        );
        let resp = client
            .post(&url)
            .form(&[("text", text.as_str())])
            .timeout(Duration::from_secs(10))
            .send()
            .await?;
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
            .pointer("/text/0")
            .and_then(|v| v.as_str())
            .ok_or_else(|| TranslateError::Parse("Yandex Web parse failed".into()))?;
        results.push(tl.to_string());
    }
    Ok(results)
}

/// 5. MyMemory free public API.
pub async fn web_mymemory(
    client: &reqwest::Client,
    texts: &[String],
    source_lang: &str,
    target_lang: &str,
) -> Result<Vec<String>, TranslateError> {
    let sl = {
        let s = norm_lang(source_lang);
        if s == "auto" { "en".to_string() } else { s }
    };
    let pair = format!("{sl}|{}", norm_lang(target_lang));
    let mut results = Vec::with_capacity(texts.len());
    for text in texts {
        if text.trim().is_empty() {
            results.push(String::new());
            continue;
        }
        let url = format!(
            "https://api.mymemory.translated.net/get?q={}&langpair={}",
            urlencoding::encode(text),
            urlencoding::encode(&pair)
        );
        let resp = client
            .get(&url)
            .timeout(Duration::from_secs(12))
            .send()
            .await?;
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

/// 6. Lingva Translate (multi-instance privacy-respecting free Google proxy).
pub(super) async fn web_lingva(
    client: &reqwest::Client,
    texts: &[String],
    source_lang: &str,
    target_lang: &str,
) -> Result<Vec<String>, TranslateError> {
    const INSTANCES: &[&str] = &[
        "https://lingva.ml",
        "https://lingva.lunar.icu",
        "https://translate.plausibility.cloud",
    ];
    let sl = norm_lang(source_lang);
    let tl = norm_lang(target_lang);
    let mut last_err = TranslateError::Parse("No Lingva instance responded".into());
    for base in INSTANCES {
        let mut results = Vec::with_capacity(texts.len());
        let mut ok_all = true;
        for text in texts {
            let url = format!(
                "{base}/api/v1/{}/{}/{}",
                urlencoding::encode(&sl),
                urlencoding::encode(&tl),
                urlencoding::encode(text)
            );
            match client
                .get(&url)
                .timeout(Duration::from_secs(8))
                .send()
                .await
            {
                Ok(resp) if resp.status().is_success() => {
                    if let Ok(raw) = resp.text().await {
                        if let Ok(json) = serde_json::from_str::<serde_json::Value>(&raw) {
                            if let Some(t) = json.get("translation").and_then(|v| v.as_str()) {
                                results.push(t.to_string());
                                continue;
                            }
                        }
                    }
                    ok_all = false;
                    break;
                }
                Ok(resp) => {
                    last_err = TranslateError::HttpStatus {
                        status: resp.status().as_u16(),
                        body: format!("Lingva {base} error"),
                    };
                    ok_all = false;
                    break;
                }
                Err(e) => {
                    last_err = TranslateError::Network(e);
                    ok_all = false;
                    break;
                }
            }
        }
        if ok_all {
            return Ok(results);
        }
    }
    Err(last_err)
}

/// 7. SimplyTranslate public web interface.
pub(super) async fn web_simply_translate(
    client: &reqwest::Client,
    texts: &[String],
    source_lang: &str,
    target_lang: &str,
) -> Result<Vec<String>, TranslateError> {
    let sl = norm_lang(source_lang);
    let tl = norm_lang(target_lang);
    let mut results = Vec::with_capacity(texts.len());
    for text in texts {
        let url = format!(
            "https://simplytranslate.org/api/translate/?engine=google&from={}&to={}&text={}",
            urlencoding::encode(&sl),
            urlencoding::encode(&tl),
            urlencoding::encode(text)
        );
        let resp = client
            .get(&url)
            .timeout(Duration::from_secs(10))
            .send()
            .await?;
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
        let tl_txt = json
            .get("translated-text")
            .and_then(|v| v.as_str())
            .ok_or_else(|| TranslateError::Parse("SimplyTranslate parse error".into()))?;
        results.push(tl_txt.to_string());
    }
    Ok(results)
}

/// 8. Reverso free web translation API.
pub(super) async fn web_reverso(
    client: &reqwest::Client,
    texts: &[String],
    source_lang: &str,
    target_lang: &str,
) -> Result<Vec<String>, TranslateError> {
    let map_rev = |c: &str| match c {
        "en" => "eng",
        "ja" => "jpn",
        "zh" => "chi",
        "ko" => "kor",
        "es" => "spa",
        "fr" => "fra",
        "de" => "ger",
        "ru" => "rus",
        "pt" => "por",
        "it" => "ita",
        "nl" => "dut",
        "ar" => "ara",
        "pl" => "pol",
        "tr" => "tur",
        "uk" => "ukr",
        _ => "eng",
    };
    let from = map_rev(&norm_lang(source_lang));
    let to = map_rev(&norm_lang(target_lang));
    let mut results = Vec::with_capacity(texts.len());
    for text in texts {
        let payload = serde_json::json!({
            "format": "text",
            "from": from,
            "to": to,
            "input": text,
            "options": { "sentenceSplitter": true, "origin": "translation.web", "contextResults": false, "languageDetection": source_lang == "auto" }
        });
        let resp = client
            .post("https://api.reverso.net/translate/v1/translation")
            .header("Origin", "https://www.reverso.net")
            .header("Referer", "https://www.reverso.net/")
            .json(&payload)
            .timeout(Duration::from_secs(10))
            .send()
            .await?;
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
        let joined = json
            .get("translation")
            .and_then(|v| v.as_array())
            .map(|a| {
                a.iter()
                    .filter_map(|x| x.as_str())
                    .collect::<Vec<_>>()
                    .join(" ")
            })
            .unwrap_or_default();
        if joined.is_empty() {
            return Err(TranslateError::Parse(
                "Reverso returned empty result".into(),
            ));
        }
        results.push(joined);
    }
    Ok(results)
}

/// 9. Tencent TranSmart free public JSON API.
pub(super) async fn web_qq_transmart(
    client: &reqwest::Client,
    texts: &[String],
    source_lang: &str,
    target_lang: &str,
) -> Result<Vec<String>, TranslateError> {
    let sl = norm_lang(source_lang);
    let payload = serde_json::json!({
        "header": { "fn": "auto_translation", "client_key": "browser-chrome-120.0.0-Windows-10" },
        "type": "plain",
        "model_category": "normal",
        "source": { "lang": sl, "text_list": texts },
        "target": { "lang": norm_lang(target_lang) }
    });
    let resp = client
        .post("https://transmart.qq.com/api/imt")
        .json(&payload)
        .timeout(Duration::from_secs(10))
        .send()
        .await?;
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
    let list = json
        .get("auto_translation")
        .and_then(|v| v.as_array())
        .ok_or_else(|| TranslateError::Parse("TranSmart parse failed".into()))?;
    Ok(list
        .iter()
        .map(|v| v.as_str().unwrap_or("").to_string())
        .collect())
}

/// 10. NetEase Youdao free web endpoint.
pub(super) async fn web_youdao_free(
    client: &reqwest::Client,
    texts: &[String],
    source_lang: &str,
    target_lang: &str,
) -> Result<Vec<String>, TranslateError> {
    let sl = norm_lang(source_lang).to_uppercase();
    let tl = norm_lang(target_lang).to_uppercase();
    let pair = if sl == "AUTO" {
        "AUTO".to_string()
    } else {
        format!("{sl}2{tl}")
    };
    let mut results = Vec::with_capacity(texts.len());
    for text in texts {
        let url = format!(
            "https://fanyi.youdao.com/translate?&doctype=json&type={}&i={}",
            urlencoding::encode(&pair),
            urlencoding::encode(text)
        );
        let resp = client
            .get(&url)
            .timeout(Duration::from_secs(10))
            .send()
            .await?;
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
        let tl_txt = json
            .pointer("/translateResult/0/0/tgt")
            .and_then(|v| v.as_str())
            .ok_or_else(|| TranslateError::Parse("Youdao parse failed".into()))?;
        results.push(tl_txt.to_string());
    }
    Ok(results)
}

/// 11. Kingsoft Iciba free web endpoint.
pub(super) async fn web_iciba_free(
    client: &reqwest::Client,
    texts: &[String],
    source_lang: &str,
    target_lang: &str,
) -> Result<Vec<String>, TranslateError> {
    let mut results = Vec::with_capacity(texts.len());
    for text in texts {
        let resp = client
            .post("https://fy.iciba.com/ajax.php?a=fy")
            .form(&[
                ("f", norm_lang(source_lang).as_str()),
                ("t", norm_lang(target_lang).as_str()),
                ("w", text.as_str()),
            ])
            .timeout(Duration::from_secs(10))
            .send()
            .await?;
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
        let tl_txt = json
            .pointer("/content/out")
            .and_then(|v| v.as_str())
            .ok_or_else(|| TranslateError::Parse("Iciba parse failed".into()))?;
        results.push(tl_txt.to_string());
    }
    Ok(results)
}

/// 12. Apertium open-source RBMT free API.
pub(super) async fn web_apertium(
    client: &reqwest::Client,
    texts: &[String],
    source_lang: &str,
    target_lang: &str,
) -> Result<Vec<String>, TranslateError> {
    let pair = format!("{}|{}", norm_lang(source_lang), norm_lang(target_lang));
    let mut results = Vec::with_capacity(texts.len());
    for text in texts {
        let url = format!(
            "https://apertium.org/apy/translate?langpair={}&q={}",
            urlencoding::encode(&pair),
            urlencoding::encode(text)
        );
        let resp = client
            .get(&url)
            .timeout(Duration::from_secs(10))
            .send()
            .await?;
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
        let tl_txt = json
            .pointer("/responseData/translatedText")
            .and_then(|v| v.as_str())
            .ok_or_else(|| TranslateError::Parse("Apertium parse failed".into()))?;
        results.push(tl_txt.to_string());
    }
    Ok(results)
}

/// 13. Public Argos / LibreTranslate mirror.
pub(super) async fn web_public_libre(
    client: &reqwest::Client,
    texts: &[String],
    source_lang: &str,
    target_lang: &str,
) -> Result<Vec<String>, TranslateError> {
    let mut results = Vec::with_capacity(texts.len());
    for text in texts {
        let body = serde_json::json!({
            "q": text,
            "source": norm_lang(source_lang),
            "target": norm_lang(target_lang),
            "format": "text"
        });
        let resp = client
            .post("https://translate.argosopentech.com/translate")
            .json(&body)
            .timeout(Duration::from_secs(10))
            .send()
            .await?;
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
        let tl_txt = json
            .get("translatedText")
            .and_then(|v| v.as_str())
            .ok_or_else(|| TranslateError::Parse("Argos parse failed".into()))?;
        results.push(tl_txt.to_string());
    }
    Ok(results)
}

/// 14. ModernMT free web demo endpoint.
pub(super) async fn web_modernmt(
    client: &reqwest::Client,
    texts: &[String],
    source_lang: &str,
    target_lang: &str,
) -> Result<Vec<String>, TranslateError> {
    let mut results = Vec::with_capacity(texts.len());
    for text in texts {
        let payload = serde_json::json!({
            "q": text,
            "source": norm_lang(source_lang),
            "target": norm_lang(target_lang),
            "ts": 0
        });
        let resp = client
            .post("https://webapi.modernmt.com/translate")
            .json(&payload)
            .timeout(Duration::from_secs(10))
            .send()
            .await?;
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
        let tl_txt = json
            .pointer("/data/translation")
            .and_then(|v| v.as_str())
            .ok_or_else(|| TranslateError::Parse("ModernMT parse failed".into()))?;
        results.push(tl_txt.to_string());
    }
    Ok(results)
}

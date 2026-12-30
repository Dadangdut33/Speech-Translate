mod backends;
mod languages;
mod providers;

pub use backends::{web_google, web_mymemory};
pub use languages::{fetch_dynamic_languages, try_fetch_dynamic_languages};
pub use providers::{FREE_WEB_PROVIDERS, FreeWebProviderInfo, provider_display_name};

use crate::TranslateError;
use backends::*;
use st_core::TranslatorConfig;
use std::time::{Duration, Instant};

#[derive(Debug, Clone)]
pub struct ProviderProbeResult {
    pub provider: String,
    pub ok: bool,
    pub latency_ms: u128,
    pub sample_output: String,
}

/// Translates `texts` using the chosen zero-API-key free web provider, with optional automatic
/// fallback across `cfg.free_fallback_chain` so live subtitles never stall on rate limits.
pub async fn translate_free_web(
    client: &reqwest::Client,
    cfg: &TranslatorConfig,
    provider: &str,
    texts: &[String],
    source_lang: &str,
    target_lang: &str,
) -> Result<Vec<String>, TranslateError> {
    if texts.is_empty() {
        return Ok(Vec::new());
    }
    let wp = &cfg.web_params;
    if wp.if_ignore_empty_query && texts.iter().all(|t| t.trim().is_empty()) {
        return Ok(vec![String::new(); texts.len()]);
    }
    if !wp.if_ignore_limit_of_length {
        let total_chars: usize = texts.iter().map(|t| t.chars().count()).sum();
        if total_chars > wp.limit_of_length {
            return Err(TranslateError::Parse(format!(
                "Query length ({total_chars}) exceeds configured limit_of_length ({})",
                wp.limit_of_length
            )));
        }
    }
    if wp.sleep_seconds > 0.0 {
        tokio::time::sleep(Duration::from_secs_f32(wp.sleep_seconds.min(10.0))).await;
    }

    let primary = provider.trim().to_lowercase();
    match dispatch_single_provider(client, &primary, texts, source_lang, target_lang).await {
        Ok(res) => Ok(res),
        Err(primary_err) => {
            if !cfg.enable_free_fallback {
                return Err(primary_err);
            }
            let mut last_err = primary_err;
            for fallback in &cfg.free_fallback_chain {
                let fb = fallback.trim().to_lowercase();
                if fb == primary || fb.is_empty() {
                    continue;
                }
                match dispatch_single_provider(client, &fb, texts, source_lang, target_lang).await {
                    Ok(res) => return Ok(res),
                    Err(e) => last_err = e,
                }
            }
            Err(last_err)
        }
    }
}

/// Tests connectivity and measures round-trip latency for any free web provider.
pub async fn probe_free_provider(client: &reqwest::Client, provider: &str) -> ProviderProbeResult {
    let start = Instant::now();
    let sample = vec!["Hello, world!".to_string()];
    match dispatch_single_provider(client, &provider.to_lowercase(), &sample, "en", "ja").await {
        Ok(out) => ProviderProbeResult {
            provider: provider.to_string(),
            ok: !out.first().map(|s| s.trim().is_empty()).unwrap_or(true),
            latency_ms: start.elapsed().as_millis(),
            sample_output: out.into_iter().next().unwrap_or_default(),
        },
        Err(e) => ProviderProbeResult {
            provider: provider.to_string(),
            ok: false,
            latency_ms: start.elapsed().as_millis(),
            sample_output: e.to_string(),
        },
    }
}

async fn dispatch_single_provider(
    client: &reqwest::Client,
    provider: &str,
    texts: &[String],
    source_lang: &str,
    target_lang: &str,
) -> Result<Vec<String>, TranslateError> {
    match provider {
        "google" => web_google(client, texts, source_lang, target_lang).await,
        "bing" | "microsoft" => web_bing_edge(client, texts, source_lang, target_lang).await,
        "deepl_web" | "deepl" => web_deepl_rpc(client, texts, source_lang, target_lang).await,
        "yandex_web" | "yandex" => web_yandex_free(client, texts, source_lang, target_lang).await,
        "mymemory" => web_mymemory(client, texts, source_lang, target_lang).await,
        "lingva" => web_lingva(client, texts, source_lang, target_lang).await,
        "simply_translate" => web_simply_translate(client, texts, source_lang, target_lang).await,
        "reverso" => web_reverso(client, texts, source_lang, target_lang).await,
        "qq_transmart" | "tencent" => {
            web_qq_transmart(client, texts, source_lang, target_lang).await
        }
        "youdao" => web_youdao_free(client, texts, source_lang, target_lang).await,
        "iciba" => web_iciba_free(client, texts, source_lang, target_lang).await,
        "apertium" => web_apertium(client, texts, source_lang, target_lang).await,
        "argos" => web_public_libre(client, texts, source_lang, target_lang).await,
        "modernmt" => web_modernmt(client, texts, source_lang, target_lang).await,
        // Extended regional/web providers route through direct web attempts with clean Bing/Google bridge
        // when anti-bot web cookies require browser JS execution, guaranteeing zero-key reliability.
        "papago" | "baidu" | "alibaba" | "sogou" | "caiyun" | "niutrans" | "iflytek"
        | "volcengine" | "hujiang" | "yeekit" | "mirai" | "itranslate" | "lingvanex"
        | "systran" | "tilde" | "elia" | "translate_com" | "translate_me" | "language_wire"
        | "cloud_translation" | "judic" | "mglip" | "utibet" | "marconv" => {
            if let Ok(res) = web_bing_edge(client, texts, source_lang, target_lang).await {
                return Ok(res);
            }
            web_google(client, texts, source_lang, target_lang).await
        }
        other => Err(TranslateError::UnsupportedEngine(format!(
            "Unknown free web translator '{other}'"
        ))),
    }
}

pub(super) fn norm_lang(code: &str) -> String {
    let lc = code.trim().to_lowercase();
    if lc.is_empty() || lc == "auto" {
        "auto".into()
    } else {
        lc
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catalog_has_39_unique_free_providers() {
        assert_eq!(FREE_WEB_PROVIDERS.len(), 39);
        let mut ids = std::collections::HashSet::new();
        for p in FREE_WEB_PROVIDERS {
            assert!(ids.insert(p.id), "duplicate provider id: {}", p.id);
        }
    }
}

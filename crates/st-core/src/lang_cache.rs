use crate::config::TranslatorKind;
use crate::model_spec::ModelRuntime;
mod asr;
pub use asr::{
    MANUAL_LANGUAGE_SOURCE, ModelLanguages, base_model_language_source, languages_for_asr_model,
    languages_from_model_metadata, model_language_source, normalized_language_code,
};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::Path;

/// One language entry available for ASR or Translation engines.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct LanguageEntry {
    pub code: String,
    pub name: String,
}

impl LanguageEntry {
    pub fn display_label(&self) -> String {
        format!("[{}] {}", self.code.to_uppercase(), self.name)
    }
}

fn entries(raw: &[(&str, &str)]) -> Vec<LanguageEntry> {
    raw.iter()
        .map(|(c, n)| LanguageEntry {
            code: (*c).into(),
            name: (*n).into(),
        })
        .collect()
}

/// Dynamically cached per-provider language lists stored in `{base_dir}/cache/languages.json`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LanguageCache {
    pub updated_at: DateTime<Utc>,
    #[serde(default)]
    pub asr_models: BTreeMap<String, ModelLanguages>,
    /// Keyed by method/provider id (`"default"`, `"whisper"`, `"sensevoice"`, `"parakeet"`, `"canary"`,
    /// `"deepl"`, `"web:papago"`, `"web:baidu"`, `"web:reverso"`, `"web:google"`, `"libre"`, `"nmt"`, etc.).
    pub by_provider: BTreeMap<String, Vec<LanguageEntry>>,
    /// User-defined manual language list overrides per translator/provider key.
    /// Kept separate from `by_provider` so upstream refreshes never overwrite them.
    #[serde(default)]
    pub manual_providers: BTreeMap<String, Vec<LanguageEntry>>,
}

impl Default for LanguageCache {
    fn default() -> Self {
        let mut by_provider = BTreeMap::new();
        let all = builtin_languages();
        by_provider.insert("default".into(), all.clone());
        by_provider.insert("whisper".into(), asr::whisper_languages(false));
        by_provider.insert("web:google".into(), all.clone());
        by_provider.insert("web:bing".into(), all.clone());
        by_provider.insert("web:yandex".into(), all.clone());
        by_provider.insert("llm".into(), all);

        // Per-ASR runtime realistic language capabilities
        by_provider.insert("en_only".into(), entries(&[("en", "English")]));
        by_provider.insert("parakeet".into(), entries(&[("en", "English")]));
        by_provider.insert("moonshine".into(), entries(&[("en", "English")]));
        by_provider.insert(
            "canary".into(),
            entries(&[
                ("en", "English"),
                ("de", "German"),
                ("es", "Spanish"),
                ("fr", "French"),
            ]),
        );
        by_provider.insert(
            "sensevoice".into(),
            entries(&[
                ("auto", "Auto Detect"),
                ("zh", "Chinese"),
                ("en", "English"),
                ("ja", "Japanese"),
                ("ko", "Korean"),
                ("yue", "Cantonese"),
            ]),
        );

        // Per-Translator realistic supported language catalogs
        by_provider.insert("deepl".into(), deepl_languages());
        by_provider.insert("web:deepl".into(), deepl_languages());
        by_provider.insert("web:papago".into(), papago_languages());
        by_provider.insert("web:baidu".into(), baidu_languages());
        by_provider.insert("web:reverso".into(), reverso_languages());
        by_provider.insert("libre".into(), libre_default_languages());
        by_provider.insert("nmt".into(), nmt_default_languages());

        Self {
            updated_at: Utc::now(),
            by_provider,
            asr_models: BTreeMap::new(),
            manual_providers: BTreeMap::new(),
        }
    }
}

impl LanguageCache {
    pub fn load_or_default(path: &Path) -> Self {
        let defaults = Self::default();
        if path.exists() {
            if let Ok(raw) = std::fs::read_to_string(path) {
                if let Ok(mut cache) = serde_json::from_str::<Self>(&raw) {
                    // Backfill only missing provider entries so cached upstream refetches survive restarts.
                    for (k, v) in defaults.by_provider {
                        cache.by_provider.entry(k).or_insert(v);
                    }
                    return cache;
                }
            }
        }
        let _ = defaults.save(path);
        defaults
    }

    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        if let Some(p) = path.parent() {
            std::fs::create_dir_all(p)?;
        }
        let json = serde_json::to_string_pretty(self)
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
        std::fs::write(path, json)
    }

    pub fn for_provider(&self, provider_id: &str) -> &[LanguageEntry] {
        self.manual_providers
            .get(provider_id)
            .or_else(|| self.by_provider.get(provider_id))
            .or_else(|| self.manual_providers.get("default"))
            .or_else(|| self.by_provider.get("default"))
            .map(Vec::as_slice)
            .unwrap_or(&[])
    }

    pub fn has_manual_provider(&self, provider_id: &str) -> bool {
        self.manual_providers
            .get(provider_id)
            .is_some_and(|v| !v.is_empty())
    }

    pub fn set_manual_provider(
        &mut self,
        provider_id: impl Into<String>,
        langs: Vec<LanguageEntry>,
    ) {
        if !langs.is_empty() {
            self.manual_providers.insert(provider_id.into(), langs);
            self.updated_at = Utc::now();
        }
    }

    pub fn clear_manual_provider(&mut self, provider_id: &str) -> bool {
        let removed = self.manual_providers.remove(provider_id).is_some();
        if removed {
            self.updated_at = Utc::now();
        }
        removed
    }

    pub fn update_provider(&mut self, provider_id: impl Into<String>, langs: Vec<LanguageEntry>) {
        if !langs.is_empty() {
            self.by_provider.insert(provider_id.into(), langs);
            self.updated_at = Utc::now();
        }
    }

    pub fn name_for(&self, code: &str) -> String {
        self.for_provider("default")
            .iter()
            .chain(self.by_provider.values().flatten())
            .find(|l| l.code.eq_ignore_ascii_case(code))
            .map(|l| l.name.clone())
            .unwrap_or_else(|| fallback_language_name(code))
    }

    pub fn display_for(&self, code: &str) -> String {
        format!("[{}] {}", code.to_uppercase(), self.name_for(code))
    }
}

// Labels for model metadata outside the default provider lists. Adding a
// label here must not advertise the language as a translation target.
fn fallback_language_name(code: &str) -> String {
    let name = match code.to_ascii_lowercase().as_str() {
        "ab" => "Abkhazian",
        "ak" => "Akan",
        "av" => "Avaric",
        "ay" => "Aymara",
        "bi" => "Bislama",
        "bm" => "Bambara",
        "ce" => "Chechen",
        "cv" => "Chuvash",
        "dv" => "Dhivehi",
        "dz" => "Dzongkha",
        "ee" => "Ewe",
        "ff" => "Fulah",
        "fj" => "Fijian",
        "fy" => "Western Frisian",
        "gn" => "Guarani",
        "ia" => "Interlingua",
        "ig" => "Igbo",
        "jv" => "Javanese",
        "ki" => "Kikuyu",
        "kr" => "Kanuri",
        "ku" => "Kurdish",
        "kv" => "Komi",
        "ky" => "Kyrgyz",
        "lg" => "Ganda",
        "mh" => "Marshallese",
        "ny" => "Chichewa",
        "om" => "Oromo",
        "or" => "Odia",
        "os" => "Ossetic",
        "qu" => "Quechua",
        "rn" => "Rundi",
        "rw" => "Kinyarwanda",
        "sg" => "Sango",
        "sh" => "Serbo-Croatian",
        "sm" => "Samoan",
        "ti" => "Tigrinya",
        "ts" => "Tsonga",
        "wo" => "Wolof",
        "xh" => "Xhosa",
        "za" => "Zhuang",
        "zu" => "Zulu",
        _ => return code.to_uppercase(),
    };
    name.to_owned()
}

/// Returns the supported languages for a given local/cloud ASR runtime.
pub fn languages_for_asr_runtime(
    runtime: &ModelRuntime,
    cache: &LanguageCache,
) -> Vec<LanguageEntry> {
    match runtime {
        ModelRuntime::OnnxParakeet => cache.for_provider("parakeet").to_vec(),
        ModelRuntime::OnnxMoonshine => cache.for_provider("moonshine").to_vec(),
        ModelRuntime::OnnxCanary => cache.for_provider("canary").to_vec(),
        ModelRuntime::OnnxSenseVoice => cache.for_provider("sensevoice").to_vec(),
        ModelRuntime::OnnxZipformer | ModelRuntime::OnnxNemoCtc => {
            cache.for_provider("en_only").to_vec()
        }
        ModelRuntime::WhisperCpp => cache.for_provider("whisper").to_vec(),
        _ => entries(&[("auto", "Auto Detect")]),
    }
}

/// Maps a `TranslatorKind` to the cache key stored inside `by_provider` / `manual_providers`.
pub fn translator_cache_key(kind: &TranslatorKind) -> String {
    match kind {
        TranslatorKind::WhisperNativeToEnglish => "en_only".into(),
        TranslatorKind::DeepL => "deepl".into(),
        TranslatorKind::LibreTranslate => "libre".into(),
        TranslatorKind::Argos => "argos".into(),
        TranslatorKind::LocalOnnxNmt => "nmt".into(),
        TranslatorKind::LlmOpenAiCompat => "llm".into(),
        TranslatorKind::Yandex => "web:yandex".into(),
        TranslatorKind::Google | TranslatorKind::MyMemory => "web:google".into(),
        TranslatorKind::MicrosoftBing => "web:bing".into(),
        TranslatorKind::WebFree { provider } => format!("web:{}", provider.to_lowercase()),
    }
}

/// Parses a user-supplied comma-, semicolon-, or newline-separated language list.
/// Each entry may be either `code` (e.g. `en`, `zh-CN`) or `code=Display Name` / `code:Display Name`.
pub fn parse_manual_language_list(raw: &str, cache: &LanguageCache) -> Vec<LanguageEntry> {
    let mut out: Vec<LanguageEntry> = Vec::new();
    for token in raw.split([',', ';', '\n', '\r']) {
        let trimmed = token.trim();
        if trimmed.is_empty() {
            continue;
        }
        let (raw_code, raw_name) = if let Some((c, n)) = trimmed.split_once(['=', ':']) {
            (c.trim(), Some(n.trim()).filter(|s| !s.is_empty()))
        } else {
            (trimmed, None)
        };
        if raw_code.is_empty() || raw_code.len() > 24 {
            continue;
        }
        if !raw_code
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
        {
            continue;
        }
        if out.iter().any(|e| e.code.eq_ignore_ascii_case(raw_code)) {
            continue;
        }
        let name = raw_name
            .map(ToOwned::to_owned)
            .unwrap_or_else(|| cache.name_for(raw_code));
        out.push(LanguageEntry {
            code: raw_code.to_string(),
            name,
        });
    }
    out
}

/// Formats a language list into a compact editable string.
pub fn format_language_list(langs: &[LanguageEntry]) -> String {
    langs
        .iter()
        .map(|l| l.code.as_str())
        .collect::<Vec<_>>()
        .join(", ")
}

/// Returns whether a translator cache key currently has an online dynamic fetch endpoint.
pub fn translator_has_dynamic_source(cache_key: &str) -> bool {
    matches!(
        cache_key,
        "web:google"
            | "web:bing"
            | "web:lingva"
            | "web:simply_translate"
            | "deepl"
            | "libre"
            | "web:argos"
    )
}

/// Returns the supported languages for a specific translation method (`TranslatorKind`).
pub fn languages_for_translator(
    kind: &TranslatorKind,
    cache: &LanguageCache,
) -> Vec<LanguageEntry> {
    let key = translator_cache_key(kind);
    if let Some(manual) = cache.manual_providers.get(&key)
        && !manual.is_empty()
    {
        return manual.clone();
    }
    match kind {
        TranslatorKind::WhisperNativeToEnglish => cache.for_provider("en_only").to_vec(),
        TranslatorKind::DeepL => cache.for_provider("deepl").to_vec(),
        TranslatorKind::LibreTranslate => cache.for_provider("libre").to_vec(),
        TranslatorKind::Argos => cache.for_provider("argos").to_vec(),
        TranslatorKind::LocalOnnxNmt => cache.for_provider("nmt").to_vec(),
        TranslatorKind::LlmOpenAiCompat => cache.for_provider("llm").to_vec(),
        TranslatorKind::Yandex => cache.for_provider("web:yandex").to_vec(),
        TranslatorKind::Google | TranslatorKind::MyMemory => {
            cache.for_provider("web:google").to_vec()
        }
        TranslatorKind::MicrosoftBing => cache.for_provider("web:bing").to_vec(),
        TranslatorKind::WebFree { provider } => {
            let key = format!("web:{}", provider.to_lowercase());
            if let Some(list) = cache.by_provider.get(&key) {
                list.clone()
            } else if provider.eq_ignore_ascii_case("deepl") {
                cache.for_provider("deepl").to_vec()
            } else if provider.eq_ignore_ascii_case("papago") {
                cache.for_provider("web:papago").to_vec()
            } else if provider.eq_ignore_ascii_case("baidu") {
                cache.for_provider("web:baidu").to_vec()
            } else if provider.eq_ignore_ascii_case("reverso") {
                cache.for_provider("web:reverso").to_vec()
            } else {
                cache.for_provider("default").to_vec()
            }
        }
    }
}

/// Resolves the language key between an ASR engine and a translation provider, applying any user override first.
pub fn resolve_language_key(
    overrides: &BTreeMap<String, String>,
    asr_engine: &str,
    translator_id: &str,
    lang_code: &str,
) -> String {
    let key = format!("{asr_engine}:{translator_id}:{}", lang_code.to_lowercase());
    if let Some(ov) = overrides.get(&key) {
        if !ov.trim().is_empty() {
            return ov.trim().to_string();
        }
    }
    lang_code.to_lowercase()
}

pub fn deepl_languages() -> Vec<LanguageEntry> {
    entries(&[
        ("ar", "Arabic"),
        ("bg", "Bulgarian"),
        ("cs", "Czech"),
        ("da", "Danish"),
        ("de", "German"),
        ("el", "Greek"),
        ("en", "English"),
        ("en-GB", "English (British)"),
        ("en-US", "English (American)"),
        ("es", "Spanish"),
        ("et", "Estonian"),
        ("fi", "Finnish"),
        ("fr", "French"),
        ("hu", "Hungarian"),
        ("id", "Indonesian"),
        ("it", "Italian"),
        ("ja", "Japanese"),
        ("ko", "Korean"),
        ("lt", "Lithuanian"),
        ("lv", "Latvian"),
        ("nb", "Norwegian (Bokmål)"),
        ("nl", "Dutch"),
        ("pl", "Polish"),
        ("pt-BR", "Portuguese (Brazilian)"),
        ("pt-PT", "Portuguese (European)"),
        ("ro", "Romanian"),
        ("ru", "Russian"),
        ("sk", "Slovak"),
        ("sl", "Slovenian"),
        ("sv", "Swedish"),
        ("tr", "Turkish"),
        ("uk", "Ukrainian"),
        ("zh-HANS", "Chinese (Simplified)"),
        ("zh-HANT", "Chinese (Traditional)"),
    ])
}

pub fn papago_languages() -> Vec<LanguageEntry> {
    entries(&[
        ("ko", "Korean"),
        ("en", "English"),
        ("ja", "Japanese"),
        ("zh-CN", "Chinese (Simplified)"),
        ("zh-TW", "Chinese (Traditional)"),
        ("vi", "Vietnamese"),
        ("id", "Indonesian"),
        ("th", "Thai"),
        ("de", "German"),
        ("ru", "Russian"),
        ("es", "Spanish"),
        ("it", "Italian"),
        ("fr", "French"),
        ("hi", "Hindi"),
        ("pt", "Portuguese"),
    ])
}

pub fn baidu_languages() -> Vec<LanguageEntry> {
    entries(&[
        ("zh", "Chinese (Simplified)"),
        ("cht", "Chinese (Traditional)"),
        ("yue", "Cantonese"),
        ("en", "English"),
        ("jp", "Japanese"),
        ("kor", "Korean"),
        ("fra", "French"),
        ("spa", "Spanish"),
        ("th", "Thai"),
        ("ara", "Arabic"),
        ("ru", "Russian"),
        ("pt", "Portuguese"),
        ("de", "German"),
        ("it", "Italian"),
        ("el", "Greek"),
        ("nl", "Dutch"),
        ("pl", "Polish"),
        ("bul", "Bulgarian"),
        ("est", "Estonian"),
        ("dan", "Danish"),
        ("fin", "Finnish"),
        ("cs", "Czech"),
        ("rom", "Romanian"),
        ("slo", "Slovenian"),
        ("swe", "Swedish"),
        ("hu", "Hungarian"),
        ("vie", "Vietnamese"),
        ("id", "Indonesian"),
    ])
}

pub fn reverso_languages() -> Vec<LanguageEntry> {
    entries(&[
        ("en", "English"),
        ("ar", "Arabic"),
        ("zh", "Chinese"),
        ("cs", "Czech"),
        ("da", "Danish"),
        ("nl", "Dutch"),
        ("fr", "French"),
        ("de", "German"),
        ("el", "Greek"),
        ("he", "Hebrew"),
        ("hi", "Hindi"),
        ("hu", "Hungarian"),
        ("it", "Italian"),
        ("ja", "Japanese"),
        ("ko", "Korean"),
        ("fa", "Persian"),
        ("pl", "Polish"),
        ("pt", "Portuguese"),
        ("ro", "Romanian"),
        ("ru", "Russian"),
        ("sk", "Slovak"),
        ("es", "Spanish"),
        ("sv", "Swedish"),
        ("th", "Thai"),
        ("tr", "Turkish"),
        ("uk", "Ukrainian"),
    ])
}

pub fn libre_default_languages() -> Vec<LanguageEntry> {
    entries(&[
        ("en", "English"),
        ("ar", "Arabic"),
        ("az", "Azerbaijani"),
        ("bg", "Bulgarian"),
        ("bn", "Bengali"),
        ("ca", "Catalan"),
        ("cs", "Czech"),
        ("da", "Danish"),
        ("de", "German"),
        ("el", "Greek"),
        ("eo", "Esperanto"),
        ("es", "Spanish"),
        ("et", "Estonian"),
        ("fa", "Persian"),
        ("fi", "Finnish"),
        ("fr", "French"),
        ("he", "Hebrew"),
        ("hi", "Hindi"),
        ("hu", "Hungarian"),
        ("id", "Indonesian"),
        ("it", "Italian"),
        ("ja", "Japanese"),
        ("ko", "Korean"),
        ("lt", "Lithuanian"),
        ("lv", "Latvian"),
        ("ms", "Malay"),
        ("nb", "Norwegian"),
        ("nl", "Dutch"),
        ("pl", "Polish"),
        ("pt", "Portuguese"),
        ("ro", "Romanian"),
        ("ru", "Russian"),
        ("sk", "Slovak"),
        ("sl", "Slovenian"),
        ("sq", "Albanian"),
        ("sv", "Swedish"),
        ("th", "Thai"),
        ("tl", "Tagalog"),
        ("tr", "Turkish"),
        ("uk", "Ukrainian"),
        ("vi", "Vietnamese"),
        ("zh", "Chinese"),
        ("zt", "Chinese (Traditional)"),
    ])
}

pub fn nmt_default_languages() -> Vec<LanguageEntry> {
    entries(&[
        ("en", "English"),
        ("ar", "Arabic"),
        ("bn", "Bengali"),
        ("bg", "Bulgarian"),
        ("zh", "Chinese (Simplified)"),
        ("zh-TW", "Chinese (Traditional)"),
        ("cs", "Czech"),
        ("da", "Danish"),
        ("nl", "Dutch"),
        ("fi", "Finnish"),
        ("fr", "French"),
        ("de", "German"),
        ("el", "Greek"),
        ("he", "Hebrew"),
        ("hi", "Hindi"),
        ("hu", "Hungarian"),
        ("id", "Indonesian"),
        ("it", "Italian"),
        ("ja", "Japanese"),
        ("jv", "Javanese"),
        ("ko", "Korean"),
        ("ms", "Malay"),
        ("no", "Norwegian"),
        ("fa", "Persian"),
        ("pl", "Polish"),
        ("pt", "Portuguese"),
        ("ro", "Romanian"),
        ("ru", "Russian"),
        ("es", "Spanish"),
        ("su", "Sundanese"),
        ("sv", "Swedish"),
        ("tl", "Tagalog"),
        ("ta", "Tamil"),
        ("th", "Thai"),
        ("tr", "Turkish"),
        ("uk", "Ukrainian"),
        ("ur", "Urdu"),
        ("vi", "Vietnamese"),
    ])
}

/// Comprehensive 100+ language baseline catalog (Whisper + major multilingual providers).
pub fn builtin_languages() -> Vec<LanguageEntry> {
    entries(&[
        ("auto", "Auto Detect"),
        ("af", "Afrikaans"),
        ("sq", "Albanian"),
        ("am", "Amharic"),
        ("ar", "Arabic"),
        ("hy", "Armenian"),
        ("as", "Assamese"),
        ("az", "Azerbaijani"),
        ("ba", "Bashkir"),
        ("eu", "Basque"),
        ("be", "Belarusian"),
        ("bn", "Bengali"),
        ("bs", "Bosnian"),
        ("br", "Breton"),
        ("bg", "Bulgarian"),
        ("my", "Burmese"),
        ("yue", "Cantonese"),
        ("ca", "Catalan"),
        ("zh", "Chinese"),
        ("zh-TW", "Chinese (Traditional)"),
        ("hr", "Croatian"),
        ("cs", "Czech"),
        ("da", "Danish"),
        ("nl", "Dutch"),
        ("en", "English"),
        ("et", "Estonian"),
        ("fo", "Faroese"),
        ("fil", "Filipino"),
        ("ga", "Irish"),
        ("nb", "Norwegian Bokmål"),
        ("fi", "Finnish"),
        ("fr", "French"),
        ("gl", "Galician"),
        ("ka", "Georgian"),
        ("de", "German"),
        ("el", "Greek"),
        ("gu", "Gujarati"),
        ("ht", "Haitian Creole"),
        ("ha", "Hausa"),
        ("haw", "Hawaiian"),
        ("he", "Hebrew"),
        ("hi", "Hindi"),
        ("hu", "Hungarian"),
        ("is", "Icelandic"),
        ("id", "Indonesian"),
        ("it", "Italian"),
        ("ja", "Japanese"),
        ("jw", "Javanese"),
        ("kn", "Kannada"),
        ("kk", "Kazakh"),
        ("km", "Khmer"),
        ("ko", "Korean"),
        ("lo", "Lao"),
        ("la", "Latin"),
        ("lv", "Latvian"),
        ("ln", "Lingala"),
        ("lt", "Lithuanian"),
        ("lb", "Luxembourgish"),
        ("mk", "Macedonian"),
        ("mg", "Malagasy"),
        ("ms", "Malay"),
        ("ml", "Malayalam"),
        ("mt", "Maltese"),
        ("mi", "Maori"),
        ("mr", "Marathi"),
        ("mn", "Mongolian"),
        ("ne", "Nepali"),
        ("no", "Norwegian"),
        ("nn", "Nynorsk"),
        ("oc", "Occitan"),
        ("ps", "Pashto"),
        ("fa", "Persian"),
        ("pl", "Polish"),
        ("pt", "Portuguese"),
        ("pa", "Punjabi"),
        ("ro", "Romanian"),
        ("ru", "Russian"),
        ("sa", "Sanskrit"),
        ("sr", "Serbian"),
        ("sn", "Shona"),
        ("sd", "Sindhi"),
        ("si", "Sinhala"),
        ("sk", "Slovak"),
        ("sl", "Slovenian"),
        ("so", "Somali"),
        ("es", "Spanish"),
        ("su", "Sundanese"),
        ("sw", "Swahili"),
        ("sv", "Swedish"),
        ("tl", "Tagalog"),
        ("tg", "Tajik"),
        ("ta", "Tamil"),
        ("tt", "Tatar"),
        ("te", "Telugu"),
        ("th", "Thai"),
        ("bo", "Tibetan"),
        ("tr", "Turkish"),
        ("tk", "Turkmen"),
        ("uk", "Ukrainian"),
        ("ur", "Urdu"),
        ("uz", "Uzbek"),
        ("vi", "Vietnamese"),
        ("cy", "Welsh"),
        ("yi", "Yiddish"),
        ("yo", "Yoruba"),
    ])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn manual_language_overrides_parse_and_take_precedence() {
        let mut cache = LanguageCache::default();
        let parsed = parse_manual_language_list(
            "en, jp=Japanese (Custom), zh-CN:Chinese (Simplified), en, bad key!",
            &cache,
        );
        assert_eq!(parsed.len(), 3);
        assert_eq!(parsed[0].code, "en");
        assert_eq!(parsed[0].name, "English");
        assert_eq!(parsed[1].code, "jp");
        assert_eq!(parsed[1].name, "Japanese (Custom)");
        assert_eq!(parsed[2].code, "zh-CN");
        assert_eq!(parsed[2].name, "Chinese (Simplified)");

        // Translator manual override survives dynamic update_provider
        let kind = TranslatorKind::WebFree {
            provider: "papago".into(),
        };
        cache.set_manual_provider(translator_cache_key(&kind), parsed.clone());
        cache.update_provider("web:papago", entries(&[("ko", "Korean")]));
        let resolved = languages_for_translator(&kind, &cache);
        assert_eq!(resolved, parsed);
        assert!(cache.has_manual_provider("web:papago"));
        assert!(cache.clear_manual_provider("web:papago"));
        assert_eq!(languages_for_translator(&kind, &cache)[0].code, "ko");

        // Model manual override works even when model_language_source is None
        let local_spec = crate::ModelSpec {
            id: "custom-local".into(),
            display_name: "Custom Local".into(),
            description: String::new(),
            kind: crate::ModelKind::Asr,
            runtime: ModelRuntime::WhisperCpp,
            quantization: crate::Quantization::Fp16,
            source: crate::ModelSource::LocalPath {
                path: "C:/models/custom.bin".into(),
            },
            original_url: None,
            sha256: None,
            size_mb: 0,
            vram_mb: 0,
            languages: vec!["auto".into()],
            supports_translate_to_en: false,
            supports_word_timestamps: false,
            supports_streaming: false,
            params: crate::ModelInferenceParams::default(),
            is_user_defined: true,
            is_modified: false,
            tags: vec![],
        };
        assert!(model_language_source(&local_spec).is_none());
        cache.set_manual_model_languages("custom-local", entries(&[("id", "Indonesian")]));
        assert!(cache.has_manual_model_languages("custom-local"));
        let model_langs = languages_for_asr_model(&local_spec, &cache);
        assert_eq!(model_langs.len(), 1);
        assert_eq!(model_langs[0].code, "id");
    }
}

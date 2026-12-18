use crate::model_spec::ModelRuntime;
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

/// Dynamically cached per-provider language lists stored in `{base_dir}/cache/languages.json`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LanguageCache {
    pub updated_at: DateTime<Utc>,
    /// Keyed by provider/engine id (`"default"`, `"google"`, `"deepl"`, `"libre"`, `"whisper"`, `"sensevoice"`, `"parakeet"`, etc.).
    pub by_provider: BTreeMap<String, Vec<LanguageEntry>>,
}

impl Default for LanguageCache {
    fn default() -> Self {
        let mut by_provider = BTreeMap::new();
        let all = builtin_languages();
        by_provider.insert("default".into(), all.clone());
        by_provider.insert("whisper".into(), all);
        by_provider.insert(
            "parakeet".into(),
            vec![LanguageEntry { code: "en".into(), name: "English".into() }],
        );
        by_provider.insert(
            "moonshine".into(),
            vec![LanguageEntry { code: "en".into(), name: "English".into() }],
        );
        by_provider.insert(
            "sensevoice".into(),
            vec![
                LanguageEntry { code: "auto".into(), name: "Auto Detect".into() },
                LanguageEntry { code: "zh".into(), name: "Chinese".into() },
                LanguageEntry { code: "en".into(), name: "English".into() },
                LanguageEntry { code: "ja".into(), name: "Japanese".into() },
                LanguageEntry { code: "ko".into(), name: "Korean".into() },
                LanguageEntry { code: "yue".into(), name: "Cantonese".into() },
            ],
        );
        Self {
            updated_at: Utc::now(),
            by_provider,
        }
    }
}

impl LanguageCache {
    pub fn load_or_default(path: &Path) -> Self {
        if path.exists() {
            if let Ok(raw) = std::fs::read_to_string(path) {
                if let Ok(cache) = serde_json::from_str::<Self>(&raw) {
                    if !cache.by_provider.is_empty() {
                        return cache;
                    }
                }
            }
        }
        let c = Self::default();
        let _ = c.save(path);
        c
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
        self.by_provider
            .get(provider_id)
            .or_else(|| self.by_provider.get("default"))
            .map(Vec::as_slice)
            .unwrap_or(&[])
    }

    pub fn update_provider(&mut self, provider_id: impl Into<String>, langs: Vec<LanguageEntry>) {
        if !langs.is_empty() {
            self.by_provider.insert(provider_id.into(), langs);
            self.updated_at = Utc::now();
        }
    }

    pub fn display_for(&self, code: &str) -> String {
        for list in self.by_provider.values() {
            if let Some(entry) = list.iter().find(|l| l.code.eq_ignore_ascii_case(code)) {
                return entry.display_label();
            }
        }
        format!("[{}] {}", code.to_uppercase(), code)
    }
}

/// Returns the supported languages for a given local/cloud ASR runtime (displayed in Settings -> Speech & ASR).
pub fn languages_for_asr_runtime(runtime: &ModelRuntime, cache: &LanguageCache) -> Vec<LanguageEntry> {
    match runtime {
        ModelRuntime::OnnxParakeet => cache.for_provider("parakeet").to_vec(),
        ModelRuntime::OnnxMoonshine => cache.for_provider("moonshine").to_vec(),
        ModelRuntime::OnnxSenseVoice => cache.for_provider("sensevoice").to_vec(),
        _ => cache.for_provider("whisper").to_vec(),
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

/// Comprehensive 100+ language baseline catalog (Whisper + major translation providers).
pub fn builtin_languages() -> Vec<LanguageEntry> {
    const RAW: &[(&str, &str)] = &[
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
    ];
    RAW.iter()
        .map(|(c, n)| LanguageEntry {
            code: (*c).into(),
            name: (*n).into(),
        })
        .collect()
}

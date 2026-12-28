//! Language names are labels only. A translator's language list never determines
//! the source languages offered for a speech checkpoint.
use super::{LanguageCache, LanguageEntry, builtin_languages, entries};
use crate::model_spec::{ModelRuntime, ModelSource, ModelSpec};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

pub const MANUAL_LANGUAGE_SOURCE: &str = "manual";

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ModelLanguages {
    pub source: String,
    pub checked: DateTime<Utc>,
    pub languages: Vec<LanguageEntry>,
}

impl ModelLanguages {
    pub fn is_manual(&self) -> bool {
        self.source == MANUAL_LANGUAGE_SOURCE
    }
}

// The 99 tokens in openai/whisper-small's generation_config.json. Large-v3
// introduced the 100th (yue). This set excludes translator-only aliases.
const WHISPER: &str = "af am ar as az ba be bg bn bo br bs ca cs cy da de el en es et eu fa fi fo fr gl gu ha haw he hi hr ht hu hy id is it ja jw ka kk km kn ko la lb ln lo lt lv mg mi mk ml mn mr ms mt my ne nl nn no oc pa pl ps pt ro ru sa sd si sk sl sn so sq sr su sv sw ta te tg th tk tl tr tt uk ur uz vi yi yo zh";

pub(super) fn whisper_languages(cantonese: bool) -> Vec<LanguageEntry> {
    builtin_languages()
        .into_iter()
        .filter(|entry| {
            entry.code == "auto"
                || (cantonese && entry.code == "yue")
                || WHISPER
                    .split_ascii_whitespace()
                    .any(|code| entry.code == code)
        })
        .collect()
}

fn whisper_checkpoint(spec: &ModelSpec) -> Option<&str> {
    let id = spec.id.as_str();
    if spec.is_user_defined {
        return None;
    }
    let suffix = id
        .strip_prefix("whisper-")
        .or_else(|| id.strip_prefix("trit-whisper-"))
        .or_else(|| id.strip_prefix("cloud-groq-whisper-"))
        .or_else(|| matches!(id, "trit-whisper").then_some("tiny"))?;
    let name = suffix.split("-q").next()?;
    let name = if name == "large-v1" { "large" } else { name };
    matches!(
        name,
        "tiny"
            | "base"
            | "small"
            | "medium"
            | "large"
            | "large-v1"
            | "large-v2"
            | "large-v3"
            | "large-v3-turbo"
    )
    .then_some(name)
}

/// A model-level endpoint. A GGML repository can contain English and multilingual
/// weights together, so never assign its repository-wide language tags to all files.
pub fn model_language_source(spec: &ModelSpec) -> Option<String> {
    if spec.id.starts_with("whisper-distil-large-v3") {
        return Some(
            "https://huggingface.co/distil-whisper/distil-large-v3/raw/main/generation_config.json"
                .into(),
        );
    }
    if let Some(name) = whisper_checkpoint(spec) {
        return Some(format!(
            "https://huggingface.co/openai/whisper-{name}/raw/main/generation_config.json"
        ));
    }
    let ModelSource::HuggingFace {
        repo_id, revision, ..
    } = &spec.source
    else {
        return None;
    };
    let valid = |s: &str| {
        !matches!(s, "" | "." | "..")
            && s.bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.' | b'_'))
    };
    if repo_id.split('/').count() != 2 || !repo_id.split('/').all(valid) || !valid(revision) {
        return None;
    }
    if matches!(
        repo_id.as_str(),
        "Qwen/Qwen3-ASR-0.6B" | "Qwen/Qwen3-ASR-1.7B"
    ) {
        return Some(format!(
            "https://huggingface.co/{repo_id}/raw/{revision}/config.json"
        ));
    }
    if matches!(spec.runtime, ModelRuntime::WhisperCpp) || repo_id.starts_with("openai/whisper-") {
        return None;
    }
    Some(format!(
        "https://huggingface.co/api/models/{repo_id}/revision/{revision}?expand=cardData"
    ))
}

/// Resolves a quantized or converted HF repository's upstream `base_model` card endpoint
/// when the converted repo itself omits `cardData.language`.
pub fn base_model_language_source(data: &serde_json::Value) -> Option<String> {
    let valid = |s: &str| {
        !matches!(s, "" | "." | "..")
            && s.bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.' | b'_'))
    };
    let candidate = match &data["cardData"]["base_model"] {
        serde_json::Value::String(s) => Some(s.as_str()),
        serde_json::Value::Array(arr) => arr.iter().find_map(serde_json::Value::as_str),
        _ => None,
    }
    .or_else(|| {
        data["tags"].as_array()?.iter().find_map(|v| {
            let tag = v.as_str()?.strip_prefix("base_model:")?;
            let repo = tag
                .strip_prefix("quantized:")
                .or_else(|| tag.strip_prefix("finetune:"))
                .unwrap_or(tag);
            (repo.split('/').count() == 2).then_some(repo)
        })
    })?;
    let mut parts = candidate.split('/');
    let (owner, name) = (parts.next()?, parts.next()?);
    if parts.next().is_some() || !valid(owner) || !valid(name) {
        return None;
    }
    Some(format!(
        "https://huggingface.co/api/models/{owner}/{name}?expand=cardData"
    ))
}

/// Parse supported language declarations from the selected checkpoint's metadata.
pub fn languages_from_model_metadata(data: &serde_json::Value) -> Option<Vec<LanguageEntry>> {
    let values = data.get("support_languages")?.as_array()?;
    let mut languages = values
        .iter()
        .map(serde_json::Value::as_str)
        .collect::<Option<Vec<_>>>()?
        .into_iter()
        .map(|tag| {
            builtin_languages()
                .into_iter()
                .find(|entry| {
                    entry.name.eq_ignore_ascii_case(tag) || entry.code.eq_ignore_ascii_case(tag)
                })
                .or_else(|| {
                    let code = normalized_language_code(tag)?;
                    Some(LanguageEntry {
                        name: super::fallback_language_name(&code),
                        code,
                    })
                })
        })
        .collect::<Option<Vec<_>>>()?;
    languages.sort_by(|a, b| a.name.cmp(&b.name));
    languages.dedup_by(|a, b| a.code == b.code);
    (!languages.is_empty()).then_some(languages)
}

impl LanguageCache {
    pub fn cached_model_languages(&self, spec: &ModelSpec) -> Option<&ModelLanguages> {
        let record = self.asr_models.get(&spec.id)?;
        if record.is_manual() && !record.languages.is_empty() {
            return Some(record);
        }
        (record.source == model_language_source(spec)? && !record.languages.is_empty())
            .then_some(record)
    }

    pub fn has_manual_model_languages(&self, model_id: &str) -> bool {
        self.asr_models
            .get(model_id)
            .is_some_and(ModelLanguages::is_manual)
    }

    pub fn set_manual_model_languages(
        &mut self,
        model_id: impl Into<String>,
        languages: Vec<LanguageEntry>,
    ) {
        if !languages.is_empty() {
            self.asr_models.insert(
                model_id.into(),
                ModelLanguages {
                    source: MANUAL_LANGUAGE_SOURCE.into(),
                    checked: Utc::now(),
                    languages,
                },
            );
            self.updated_at = Utc::now();
        }
    }

    pub fn clear_model_languages(&mut self, model_id: &str) -> bool {
        let removed = self.asr_models.remove(model_id).is_some();
        if removed {
            self.updated_at = Utc::now();
        }
        removed
    }
}

/// Accept language codes and common BCP 47 region/script qualifiers. Capability
/// markers such as "multilingual" are not themselves selectable languages.
pub fn normalized_language_code(tag: &str) -> Option<String> {
    let mut parts = tag.split('-');
    let base = parts.next()?.to_ascii_lowercase();
    if !(2..=3).contains(&base.len())
        || !base.bytes().all(|b| b.is_ascii_alphabetic())
        || matches!(base.as_str(), "und" | "mul" | "zxx")
    {
        return None;
    }
    let mut code = base;
    if let Some(suffix) = parts.next() {
        if parts.next().is_some() || !suffix.bytes().all(|b| b.is_ascii_alphabetic()) {
            return None;
        }
        match suffix.len() {
            2 => code.push_str(&format!("-{}", suffix.to_ascii_uppercase())),
            4 => code.push_str(&format!(
                "-{}{}",
                suffix[..1].to_ascii_uppercase(),
                suffix[1..].to_ascii_lowercase()
            )),
            _ => return None,
        }
    }
    Some(code)
}

pub fn languages_for_asr_model(spec: &ModelSpec, cache: &LanguageCache) -> Vec<LanguageEntry> {
    if let Some(saved) = cache.cached_model_languages(spec) {
        // Older and refreshed model cards can contain only ISO codes.
        // Resolve those placeholders without changing user-defined labels.
        let mut languages = saved.languages.clone();
        if !saved.is_manual() {
            for entry in &mut languages {
                if entry.name.eq_ignore_ascii_case(&entry.code) {
                    entry.name = cache.name_for(&entry.code);
                }
            }
            languages.sort_by(|a, b| (a.code != "auto", &a.name).cmp(&(b.code != "auto", &b.name)));
        }
        return languages;
    }
    let mut codes = spec
        .languages
        .iter()
        .filter(|tag| !matches!(tag.as_str(), "multilingual" | "universal"))
        .filter_map(|tag| normalized_language_code(tag))
        .collect::<Vec<_>>();
    codes.sort();
    codes.dedup();
    if !codes.is_empty() {
        let mut list = codes
            .into_iter()
            .map(|code| LanguageEntry {
                name: cache.name_for(&code),
                code,
            })
            .collect::<Vec<_>>();
        list.sort_by(|a, b| a.name.cmp(&b.name));
        if spec.runtime != crate::ModelRuntime::OnnxCanary
            && (list.len() > 1 || spec.languages.iter().any(|c| c == "auto"))
        {
            list.insert(
                0,
                LanguageEntry {
                    code: "auto".into(),
                    name: "Auto Detect".into(),
                },
            );
        }
        return list;
    }
    if spec.languages.iter().any(|c| c == "multilingual") {
        let template = spec
            .tags
            .iter()
            .find_map(|t| t.strip_prefix("template:"))
            .unwrap_or(&spec.id);
        if matches!(spec.runtime, ModelRuntime::WhisperCpp) || template.contains("whisper") {
            let mut list = cache.for_provider("whisper").to_vec();
            if template.contains("large-v3") {
                list.extend(entries(&[("yue", "Cantonese")]));
            }
            return list;
        }
    }
    entries(&[("auto", "Auto Detect")])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn malformed_language_metadata_is_rejected_whole() {
        assert!(
            languages_from_model_metadata(&serde_json::json!({"support_languages":["en", 5]}))
                .is_none()
        );
    }
}

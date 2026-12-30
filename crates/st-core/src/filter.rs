use crate::transcript::Segment;
use regex::Regex;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::Path;

/// Embedded curated Whisper hallucination filter list shipped with Speech-Translate.
pub const BASE_HALLUCINATION_FILTER_JSON: &str =
    include_str!("../../../assets/base_hallucination_filter.json");

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum HallucinationMatchMode {
    #[default]
    Fuzzy,
    Exact,
    Contains,
    Regex,
}

impl HallucinationMatchMode {
    pub fn label(&self) -> &'static str {
        match self {
            Self::Fuzzy => "Fuzzy",
            Self::Exact => "Exact",
            Self::Contains => "Contains",
            Self::Regex => "Regex",
        }
    }

    pub fn cycle(&self) -> Self {
        match self {
            Self::Fuzzy => Self::Exact,
            Self::Exact => Self::Contains,
            Self::Contains => Self::Regex,
            Self::Regex => Self::Fuzzy,
        }
    }
}

/// One individual hallucination suppression rule inside a `HallucinationFilterPack`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct HallucinationRule {
    pub id: String,
    /// Language name or code (`"english"`, `"en"`, `"japanese"`, `"*"` for all languages).
    pub language: String,
    pub pattern: String,
    #[serde(default)]
    pub match_mode: HallucinationMatchMode,
    #[serde(default = "default_rule_enabled")]
    pub enabled: bool,
}

fn default_rule_enabled() -> bool {
    true
}

/// A named, user-modifiable filter list with optional customizable tags.
/// By default, ships with the real `Whisper Hallucination Filters` parsed from `assets/base_hallucination_filter.json`.
/// Users can edit rules, add/remove tags, create additional custom filters, and assign one or more
/// filters to any ASR model / profile.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct HallucinationFilterPack {
    pub id: String,
    pub name: String,
    pub description: String,
    /// Customizable user tags (e.g. `["base", "whisper"]`).
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default = "default_rule_enabled")]
    pub enabled: bool,
    #[serde(default)]
    pub builtin: bool,
    #[serde(default)]
    pub case_sensitive: bool,
    #[serde(default = "default_similarity")]
    pub similarity_threshold: f32,
    #[serde(default = "default_punct")]
    pub ignore_punctuations: String,
    pub rules: Vec<HallucinationRule>,
}

fn default_similarity() -> f32 {
    0.84
}
fn default_punct() -> String {
    "\"',.?!~-…♪♫[]()".into()
}

impl HallucinationFilterPack {
    /// Builds the default `Whisper Hallucination Filters` directly from `assets/base_hallucination_filter.json`.
    pub fn default_base_pack() -> Self {
        let mut rules = Vec::new();
        if let Ok(map) =
            serde_json::from_str::<HashMap<String, Vec<String>>>(BASE_HALLUCINATION_FILTER_JSON)
        {
            let mut langs: Vec<String> = map.keys().cloned().collect();
            langs.sort();
            let mut idx = 1usize;
            for lang in langs {
                if let Some(phrases) = map.get(&lang) {
                    for phrase in phrases {
                        let trimmed = phrase.trim();
                        if trimmed.is_empty() {
                            continue;
                        }
                        rules.push(HallucinationRule {
                            id: format!("base-{idx}"),
                            language: lang.clone(),
                            pattern: trimmed.to_string(),
                            match_mode: HallucinationMatchMode::Fuzzy,
                            enabled: true,
                        });
                        idx += 1;
                    }
                }
            }
        }
        Self {
            id: "base-filter".into(),
            name: "Whisper Hallucination Filters".into(),
            description:
                "Built-in base hallucination filter loaded from base_hallucination_filter.json."
                    .into(),
            tags: vec!["base".into()],
            enabled: true,
            builtin: true,
            case_sensitive: false,
            similarity_threshold: 0.84,
            ignore_punctuations: default_punct(),
            rules,
        }
    }

    pub fn default_packs() -> Vec<Self> {
        vec![Self::default_base_pack()]
    }

    /// Unique sorted list of languages present in this pack.
    pub fn languages(&self) -> Vec<String> {
        let mut set: std::collections::BTreeSet<String> =
            self.rules.iter().map(|r| r.language.clone()).collect();
        set.remove("");
        set.into_iter().collect()
    }

    pub fn matches(&self, lang: &str, text: &str) -> bool {
        if !self.enabled {
            return false;
        }
        let cfg = HallucinationFilterConfig {
            enabled: true,
            case_sensitive: self.case_sensitive,
            ignore_punctuations: self.ignore_punctuations.clone(),
            exact_match: false,
            similarity_threshold: self.similarity_threshold,
        };
        let norm_text = normalize(text, &cfg);
        if norm_text.is_empty() {
            return true;
        }
        let lang_aliases = language_match_aliases(lang);

        for rule in &self.rules {
            if !rule.enabled || rule.pattern.trim().is_empty() {
                continue;
            }
            let rlang = rule.language.trim().to_lowercase();
            let lang_matches =
                rlang == "*" || rlang == "auto" || lang_aliases.iter().any(|a| a == &rlang);
            if !lang_matches {
                continue;
            }
            match rule.match_mode {
                HallucinationMatchMode::Regex => {
                    let pat = if self.case_sensitive {
                        rule.pattern.clone()
                    } else {
                        format!("(?i){}", rule.pattern)
                    };
                    if let Ok(re) = Regex::new(&pat) {
                        if re.is_match(text.trim()) {
                            return true;
                        }
                    }
                }
                HallucinationMatchMode::Exact => {
                    let norm_pat = normalize(&rule.pattern, &cfg);
                    if !norm_pat.is_empty() && norm_text == norm_pat {
                        return true;
                    }
                }
                HallucinationMatchMode::Contains => {
                    let norm_pat = normalize(&rule.pattern, &cfg);
                    if !norm_pat.is_empty() && norm_text.contains(&norm_pat) {
                        return true;
                    }
                }
                HallucinationMatchMode::Fuzzy => {
                    let norm_pat = normalize(&rule.pattern, &cfg);
                    if !norm_pat.is_empty()
                        && normalized_similarity(&norm_text, &norm_pat) >= self.similarity_threshold
                    {
                        return true;
                    }
                }
            }
        }
        false
    }

    pub fn export_to_file(&self, path: &Path) -> std::io::Result<()> {
        if let Some(p) = path.parent() {
            std::fs::create_dir_all(p)?;
        }
        let json = serde_json::to_string_pretty(self)
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
        std::fs::write(path, json)
    }

    /// Supports importing either our full `HallucinationFilterPack` JSON OR a legacy
    /// `base_hallucination_filter.json` `{ "english": [...], "japanese": [...] }` dictionary!
    pub fn import_from_file(path: &Path) -> std::io::Result<Self> {
        let raw = std::fs::read_to_string(path)?;
        if let Ok(pack) = serde_json::from_str::<Self>(&raw) {
            return Ok(pack);
        }
        if let Ok(map) = serde_json::from_str::<HashMap<String, Vec<String>>>(&raw) {
            let stem = path
                .file_stem()
                .map(|s| s.to_string_lossy().to_string())
                .unwrap_or_else(|| "Imported Filter".into());
            let mut rules = Vec::new();
            let mut idx = 1usize;
            let mut langs: Vec<String> = map.keys().cloned().collect();
            langs.sort();
            for lang in langs {
                if let Some(phrases) = map.get(&lang) {
                    for p in phrases {
                        if !p.trim().is_empty() {
                            rules.push(HallucinationRule {
                                id: format!("imp-{idx}"),
                                language: lang.clone(),
                                pattern: p.trim().to_string(),
                                match_mode: HallucinationMatchMode::Fuzzy,
                                enabled: true,
                            });
                            idx += 1;
                        }
                    }
                }
            }
            return Ok(Self {
                id: format!("import-{}", stem.to_lowercase().replace(' ', "-")),
                name: stem,
                description: format!("Imported from {}", path.display()),
                tags: vec!["imported".into()],
                enabled: true,
                builtin: false,
                case_sensitive: false,
                similarity_threshold: 0.84,
                ignore_punctuations: default_punct(),
                rules,
            });
        }
        Err(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            "File is neither a FilterPack JSON nor a language->phrases JSON map",
        ))
    }
}

/// Maps short ISO codes (like `"en"`, `"ja"`, `"id"`) to full language names used in `base_hallucination_filter.json`.
fn language_match_aliases(code: &str) -> Vec<String> {
    let lc = code.trim().to_lowercase();
    if lc.is_empty() || lc == "auto" {
        return vec!["auto".into(), "english".into(), "en".into()];
    }
    let mut out = vec![lc.clone()];
    let mapped = match lc.as_str() {
        "en" => Some("english"),
        "ja" => Some("japanese"),
        "id" => Some("indonesian"),
        "zh" => Some("chinese"),
        "ko" => Some("korean"),
        "es" => Some("spanish"),
        "fr" => Some("french"),
        "de" => Some("german"),
        "ru" => Some("russian"),
        "pt" => Some("portuguese"),
        "it" => Some("italian"),
        "nl" => Some("dutch"),
        "ar" => Some("arabic"),
        "hi" => Some("hindi"),
        "vi" => Some("vietnamese"),
        "th" => Some("thai"),
        "tr" => Some("turkish"),
        "pl" => Some("polish"),
        "uk" => Some("ukrainian"),
        "af" => Some("afrikaans"),
        "sq" => Some("albanian"),
        "am" => Some("amharic"),
        "hy" => Some("armenian"),
        "az" => Some("azerbaijani"),
        "bn" => Some("bengali"),
        "bs" => Some("bosnian"),
        "bg" => Some("bulgarian"),
        "ca" => Some("catalan"),
        "hr" => Some("croatian"),
        "cs" => Some("czech"),
        "da" => Some("danish"),
        "fi" => Some("finnish"),
        "el" => Some("greek"),
        "he" => Some("hebrew"),
        "hu" => Some("hungarian"),
        "ms" => Some("malay"),
        "no" => Some("norwegian"),
        "fa" => Some("persian"),
        "ro" => Some("romanian"),
        "sr" => Some("serbian"),
        "sk" => Some("slovak"),
        "sv" => Some("swedish"),
        "tl" => Some("tagalog"),
        "ta" => Some("tamil"),
        "ur" => Some("urdu"),
        _ => None,
    };
    if let Some(m) = mapped {
        out.push(m.into());
    }
    out
}

/// Evaluates whether `text` should be suppressed by any of the active filter packs assigned to an ASR profile.
pub fn is_hallucination_in_packs(
    packs: &[HallucinationFilterPack],
    active_pack_ids: &[String],
    lang: &str,
    text: &str,
) -> bool {
    if text.trim().is_empty() {
        return true;
    }
    for pack in packs {
        if !active_pack_ids.iter().any(|id| id == &pack.id) {
            continue;
        }
        if pack.matches(lang, text) {
            return true;
        }
    }
    false
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HallucinationFilterConfig {
    pub enabled: bool,
    pub case_sensitive: bool,
    pub ignore_punctuations: String,
    pub exact_match: bool,
    pub similarity_threshold: f32,
}

impl Default for HallucinationFilterConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            case_sensitive: false,
            ignore_punctuations: "\"',.?!~-…".into(),
            exact_match: false,
            similarity_threshold: 0.82,
        }
    }
}

/// Legacy single-map hallucination filter backed by the real `base_hallucination_filter.json`.
#[derive(Debug, Clone, Default)]
pub struct HallucinationFilter {
    phrases_by_lang: HashMap<String, Vec<String>>,
}

impl HallucinationFilter {
    pub fn from_json(raw: &str) -> Result<Self, serde_json::Error> {
        let phrases_by_lang: HashMap<String, Vec<String>> = serde_json::from_str(raw)?;
        Ok(Self { phrases_by_lang })
    }

    pub fn default_builtin() -> Self {
        Self::from_json(BASE_HALLUCINATION_FILTER_JSON).unwrap_or_default()
    }

    pub fn is_hallucination(
        &self,
        lang: &str,
        text: &str,
        cfg: &HallucinationFilterConfig,
    ) -> bool {
        if !cfg.enabled {
            return false;
        }
        let norm_text = normalize(text, cfg);
        if norm_text.is_empty() {
            return true;
        }
        for alias in language_match_aliases(lang) {
            if let Some(phrases) = self.phrases_by_lang.get(&alias) {
                for phrase in phrases {
                    let norm_phrase = normalize(phrase, cfg);
                    if norm_phrase.is_empty() {
                        continue;
                    }
                    if cfg.exact_match {
                        if norm_text == norm_phrase {
                            return true;
                        }
                    } else if normalized_similarity(&norm_text, &norm_phrase)
                        >= cfg.similarity_threshold
                    {
                        return true;
                    }
                }
            }
        }
        false
    }
}

fn normalize(input: &str, cfg: &HallucinationFilterConfig) -> String {
    let filtered: String = input
        .chars()
        .filter(|c| !cfg.ignore_punctuations.contains(*c))
        .collect();
    let trimmed = filtered.trim();
    if cfg.case_sensitive {
        trimmed.to_string()
    } else {
        trimmed.to_lowercase()
    }
}

fn normalized_similarity(a: &str, b: &str) -> f32 {
    if a == b {
        return 1.0;
    }
    let a_chars: Vec<char> = a.chars().collect();
    let b_chars: Vec<char> = b.chars().collect();
    let max_len = a_chars.len().max(b_chars.len());
    if max_len == 0 {
        return 1.0;
    }
    let mut prev: Vec<usize> = (0..=b_chars.len()).collect();
    let mut curr = vec![0usize; b_chars.len() + 1];
    for (i, &ca) in a_chars.iter().enumerate() {
        curr[0] = i + 1;
        for (j, &cb) in b_chars.iter().enumerate() {
            let cost = usize::from(ca != cb);
            curr[j + 1] = (prev[j + 1] + 1).min(curr[j] + 1).min(prev[j] + cost);
        }
        std::mem::swap(&mut prev, &mut curr);
    }
    let dist = prev[b_chars.len()];
    1.0 - (dist as f32 / max_len as f32)
}

/// Native Rust n-gram repetition deduper that removes looped phrases and duplicate consecutive segments.
pub fn remove_repetitions(segments: Vec<Segment>, max_consecutive_repeats: usize) -> Vec<Segment> {
    let limit = max_consecutive_repeats.max(1);
    let mut out: Vec<Segment> = Vec::with_capacity(segments.len());

    for mut seg in segments {
        seg.text = dedupe_text_ngrams(&seg.text, limit);
        if seg.text.trim().is_empty() {
            continue;
        }
        if let Some(last) = out.last_mut() {
            if last.text.trim().eq_ignore_ascii_case(seg.text.trim())
                && last.speaker_id == seg.speaker_id
                && seg.start_ms.saturating_sub(last.end_ms) < 500
            {
                last.end_ms = last.end_ms.max(seg.end_ms);
                continue;
            }
        }
        out.push(seg);
    }
    out
}

fn dedupe_text_ngrams(text: &str, max_repeats: usize) -> String {
    let tokens: Vec<&str> = text.split_whitespace().collect();
    if tokens.len() < 4 {
        return text.trim().to_string();
    }
    let mut result: Vec<&str> = Vec::with_capacity(tokens.len());
    let mut i = 0;
    while i < tokens.len() {
        let mut collapsed = false;
        let max_n = ((tokens.len() - i) / 2).min(8);
        for n in (1..=max_n).rev() {
            let pattern = &tokens[i..i + n];
            let mut count = 1;
            while i + (count + 1) * n <= tokens.len()
                && tokens[i + count * n..i + (count + 1) * n]
                    .iter()
                    .zip(pattern.iter())
                    .all(|(a, b)| a.eq_ignore_ascii_case(b))
            {
                count += 1;
            }
            if count > max_repeats {
                for _ in 0..max_repeats {
                    result.extend_from_slice(pattern);
                }
                i += count * n;
                collapsed = true;
                break;
            }
        }
        if !collapsed {
            result.push(tokens[i]);
            i += 1;
        }
    }
    result.join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dedupes_whisper_loops_and_duplicate_segments() {
        let segs = vec![
            Segment::new(0, 1000, "hello world hello world hello world"),
            Segment::new(1100, 2000, "Hello world"),
            Segment::new(2500, 3500, "next sentence"),
        ];
        let cleaned = remove_repetitions(segs, 1);
        assert_eq!(cleaned.len(), 2);
        assert_eq!(cleaned[0].text, "hello world");
        assert_eq!(cleaned[0].end_ms, 2000);
        assert_eq!(cleaned[1].text, "next sentence");
    }

    #[test]
    fn loads_real_base_hallucination_filter_json() {
        let packs = HallucinationFilterPack::default_packs();
        assert_eq!(packs.len(), 1);
        assert_eq!(packs[0].id, "base-filter");
        assert!(
            packs[0].rules.len() > 200,
            "expected full base_hallucination_filter.json rules"
        );
        assert!(packs[0].languages().len() > 30);
        let active = vec!["base-filter".into()];
        assert!(is_hallucination_in_packs(&packs, &active, "af", "[Muziek]"));
        assert!(!is_hallucination_in_packs(&packs, &[], "af", "[Muziek]"));
        assert!(!is_hallucination_in_packs(
            &packs,
            &active,
            "en",
            "Let's deploy the Rust build."
        ));
    }
}

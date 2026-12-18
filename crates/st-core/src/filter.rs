use crate::transcript::Segment;
use regex::Regex;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::Path;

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
    /// ISO language code (`"en"`, `"ja"`, `"id"`, etc.) or `"*"` for all languages.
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

/// A named, user-modifiable pack of hallucination suppression rules.
/// Multiple packs can be assigned to each ASR model / profile independently.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct HallucinationFilterPack {
    pub id: String,
    pub name: String,
    pub description: String,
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
    pub fn default_packs() -> Vec<Self> {
        vec![
            Self {
                id: "global-whisper".into(),
                name: "Global Whisper Silence Artifacts".into(),
                description: "Common Whisper silence and music hallucination artifacts across all languages.".into(),
                enabled: true,
                builtin: true,
                case_sensitive: false,
                similarity_threshold: 0.84,
                ignore_punctuations: default_punct(),
                rules: vec![
                    HallucinationRule {
                        id: "gw-1".into(),
                        language: "*".into(),
                        pattern: "thank you".into(),
                        match_mode: HallucinationMatchMode::Exact,
                        enabled: true,
                    },
                    HallucinationRule {
                        id: "gw-2".into(),
                        language: "*".into(),
                        pattern: "you".into(),
                        match_mode: HallucinationMatchMode::Exact,
                        enabled: true,
                    },
                    HallucinationRule {
                        id: "gw-3".into(),
                        language: "*".into(),
                        pattern: r"^[\[\(]?(music|applause|laughter|silence|blank_audio)[\]\)]?$".into(),
                        match_mode: HallucinationMatchMode::Regex,
                        enabled: true,
                    },
                    HallucinationRule {
                        id: "gw-4".into(),
                        language: "*".into(),
                        pattern: "mbc".into(),
                        match_mode: HallucinationMatchMode::Exact,
                        enabled: true,
                    },
                ],
            },
            Self {
                id: "en-broadcast".into(),
                name: "English YouTube & Broadcast".into(),
                description: "English outro, caption credit, and subscribe hallucinations from training data.".into(),
                enabled: true,
                builtin: true,
                case_sensitive: false,
                similarity_threshold: 0.82,
                ignore_punctuations: default_punct(),
                rules: vec![
                    HallucinationRule {
                        id: "en-1".into(),
                        language: "en".into(),
                        pattern: "thank you for watching".into(),
                        match_mode: HallucinationMatchMode::Fuzzy,
                        enabled: true,
                    },
                    HallucinationRule {
                        id: "en-2".into(),
                        language: "en".into(),
                        pattern: "thanks for watching".into(),
                        match_mode: HallucinationMatchMode::Fuzzy,
                        enabled: true,
                    },
                    HallucinationRule {
                        id: "en-3".into(),
                        language: "en".into(),
                        pattern: "please subscribe".into(),
                        match_mode: HallucinationMatchMode::Contains,
                        enabled: true,
                    },
                    HallucinationRule {
                        id: "en-4".into(),
                        language: "en".into(),
                        pattern: "subtitles by".into(),
                        match_mode: HallucinationMatchMode::Contains,
                        enabled: true,
                    },
                    HallucinationRule {
                        id: "en-5".into(),
                        language: "en".into(),
                        pattern: "amara.org".into(),
                        match_mode: HallucinationMatchMode::Contains,
                        enabled: true,
                    },
                ],
            },
            Self {
                id: "ja-stream".into(),
                name: "Japanese Stream & Anime".into(),
                description: "Common Japanese caption credit and silence hallucinations.".into(),
                enabled: true,
                builtin: true,
                case_sensitive: false,
                similarity_threshold: 0.85,
                ignore_punctuations: default_punct(),
                rules: vec![
                    HallucinationRule {
                        id: "ja-1".into(),
                        language: "ja".into(),
                        pattern: "ご視聴ありがとうございました".into(),
                        match_mode: HallucinationMatchMode::Fuzzy,
                        enabled: true,
                    },
                    HallucinationRule {
                        id: "ja-2".into(),
                        language: "ja".into(),
                        pattern: "チャンネル登録よろしくお願いします".into(),
                        match_mode: HallucinationMatchMode::Contains,
                        enabled: true,
                    },
                    HallucinationRule {
                        id: "ja-3".into(),
                        language: "ja".into(),
                        pattern: "字幕".into(),
                        match_mode: HallucinationMatchMode::Exact,
                        enabled: true,
                    },
                ],
            },
            Self {
                id: "custom-user".into(),
                name: "Custom User Filter".into(),
                description: "Your own custom phrases and regex rules.".into(),
                enabled: true,
                builtin: false,
                case_sensitive: false,
                similarity_threshold: 0.84,
                ignore_punctuations: default_punct(),
                rules: Vec::new(),
            },
        ]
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
        let lang_lc = lang.to_lowercase();

        for rule in &self.rules {
            if !rule.enabled || rule.pattern.trim().is_empty() {
                continue;
            }
            let rlang = rule.language.trim().to_lowercase();
            if rlang != "*" && rlang != "auto" && !lang_lc.starts_with(&rlang) && lang_lc != "auto" {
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

    pub fn import_from_file(path: &Path) -> std::io::Result<Self> {
        let raw = std::fs::read_to_string(path)?;
        serde_json::from_str(&raw)
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))
    }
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
        if !active_pack_ids.is_empty() && !active_pack_ids.iter().any(|id| id == &pack.id) {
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

/// Legacy single-map hallucination filter kept for backward compatibility.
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
        let mut map = HashMap::new();
        map.insert(
            "en".into(),
            vec![
                "thank you".into(),
                "thank you for watching".into(),
                "thanks for watching".into(),
                "please subscribe".into(),
                "subtitles by".into(),
                "you".into(),
            ],
        );
        Self {
            phrases_by_lang: map,
        }
    }

    pub fn is_hallucination(&self, lang: &str, text: &str, cfg: &HallucinationFilterConfig) -> bool {
        if !cfg.enabled {
            return false;
        }
        let norm_text = normalize(text, cfg);
        if norm_text.is_empty() {
            return true;
        }
        let key = lang.to_lowercase();
        let candidates = self
            .phrases_by_lang
            .get(&key)
            .or_else(|| self.phrases_by_lang.get("english"))
            .or_else(|| self.phrases_by_lang.get("en"));

        let Some(phrases) = candidates else {
            return false;
        };

        for phrase in phrases {
            let norm_phrase = normalize(phrase, cfg);
            if norm_phrase.is_empty() {
                continue;
            }
            if cfg.exact_match {
                if norm_text == norm_phrase {
                    return true;
                }
            } else if normalized_similarity(&norm_text, &norm_phrase) >= cfg.similarity_threshold {
                return true;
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

/// Normalized Levenshtein similarity in `0.0..=1.0`.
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
    fn filters_common_hallucinations_and_multi_packs() {
        let packs = HallucinationFilterPack::default_packs();
        let active = vec!["global-whisper".into(), "en-broadcast".into(), "ja-stream".into()];
        assert!(is_hallucination_in_packs(&packs, &active, "en", "Thank you for watching!"));
        assert!(is_hallucination_in_packs(&packs, &active, "en", "[Music]"));
        assert!(is_hallucination_in_packs(&packs, &active, "ja", "ご視聴ありがとうございました"));
        assert!(!is_hallucination_in_packs(&packs, &active, "en", "Let's deploy the Rust build."));
    }
}

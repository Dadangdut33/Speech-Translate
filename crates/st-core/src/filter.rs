use crate::transcript::Segment;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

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

/// Filters common Whisper/ASR silence hallucinations (e.g. "Thank you for watching.").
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

/// Native Rust n-gram repetition deduper — eliminates v1's Python TypeError crash (#83)
/// and removes looped phrases (#89).
pub fn remove_repetitions(segments: Vec<Segment>, max_consecutive_repeats: usize) -> Vec<Segment> {
    let limit = max_consecutive_repeats.max(1);
    let mut out: Vec<Segment> = Vec::with_capacity(segments.len());

    for mut seg in segments {
        seg.text = dedupe_text_ngrams(&seg.text, limit);
        if seg.text.trim().is_empty() {
            continue;
        }
        // Collapse consecutive identical segments produced by decoding loops.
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
    fn filters_common_hallucinations() {
        let f = HallucinationFilter::default_builtin();
        let cfg = HallucinationFilterConfig::default();
        assert!(f.is_hallucination("en", "Thank you for watching!", &cfg));
        assert!(!f.is_hallucination("en", "Let's deploy the Rust build.", &cfg));
    }
}

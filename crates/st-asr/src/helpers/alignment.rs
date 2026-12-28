//! English CTC forced alignment. Retain the recognizer's original text and
//! timings whenever the target cannot be represented by the model vocabulary.
use ort::{environment::Environment, session::Session, value::Tensor};
use st_core::{Segment, Word};
use std::{collections::HashMap, path::Path};

pub(super) struct Aligner {
    session: Session,
    vocab: HashMap<String, usize>,
}

pub(super) fn english(lang: &str) -> bool {
    let primary = lang.trim().split(['-', '_']).next().unwrap_or_default();
    primary.eq_ignore_ascii_case("en") || primary.eq_ignore_ascii_case("english")
}

impl Aligner {
    pub(super) fn load(env: &Environment, path: &Path) -> Result<Self, String> {
        let bytes = std::fs::read(path.with_file_name("vocab.json"))
            .map_err(|e| format!("Missing vocab.json: {e}"))?;
        let vocab: HashMap<String, usize> =
            serde_json::from_slice(&bytes).map_err(|e| format!("Invalid vocabulary: {e}"))?;
        if vocab.len() != 32
            || vocab.get("<pad>") != Some(&0)
            || !vocab.contains_key("|")
            || vocab.values().any(|&id| id >= 32)
        {
            return Err("Expected the English 960h CTC vocabulary".into());
        }
        Ok(Self {
            session: super::session(env, path)?,
            vocab,
        })
    }

    pub(super) fn align(
        &mut self,
        segment: &mut Segment,
        pcm: &[f32],
        offset: u64,
    ) -> Result<(), String> {
        let sample = |ms: u64| {
            ms.saturating_sub(offset)
                .saturating_mul(16)
                .min(pcm.len() as u64) as usize
        };
        let start = sample(segment.start_ms);
        let end = sample(segment.end_ms);
        let Some(slice) = pcm.get(start..end) else {
            return Ok(());
        };
        // Bound attention and backtracking memory for malformed or unusually long cues.
        if !(1600..=480000).contains(&slice.len()) {
            return Ok(());
        }
        let mut target = Vec::new();
        let mut spans = Vec::new();
        for token in segment.text.split_whitespace() {
            if !target.is_empty() {
                target.push(self.vocab["|"]);
            }
            let begin = target.len();
            for c in token.chars() {
                let c = if c == '’' {
                    '\''
                } else {
                    c.to_ascii_uppercase()
                };
                if c.is_alphanumeric() || c == '\'' {
                    let Some(&id) = self.vocab.get(&c.to_string()) else {
                        return Ok(());
                    };
                    target.push(id);
                }
            }
            if begin == target.len() {
                return Ok(());
            }
            spans.push((token, begin..target.len()));
        }
        if target.is_empty() || target.len() > slice.len() / 320 {
            return Ok(());
        }
        let mean = slice.iter().sum::<f32>() / slice.len() as f32;
        let variance = slice.iter().map(|x| (x - mean).powi(2)).sum::<f32>() / slice.len() as f32;
        let scale = (variance + 1e-7).sqrt();
        let normalized = slice.iter().map(|x| (x - mean) / scale).collect::<Vec<_>>();
        let input =
            Tensor::from_array(([1, slice.len()], normalized)).map_err(|e| e.to_string())?;
        let outputs = self
            .session
            .run(ort::inputs!["input_values"=>input])
            .map_err(|e| e.to_string())?;
        let (shape, logits) = outputs
            .get("logits")
            .ok_or("Missing CTC logits")?
            .try_extract_tensor::<f32>()
            .map_err(|e| e.to_string())?;
        if shape.last() != Some(&32) || logits.is_empty() {
            return Err("Unexpected CTC output shape".into());
        }
        let Some(path) = viterbi(logits, 32, &target) else {
            return Ok(());
        };
        let mut words = Vec::new();
        for (word, span) in spans {
            let tokens = &path[span];
            let confidence = tokens.iter().map(|v| v.prob).sum::<f32>() / tokens.len() as f32;
            let start_ms = segment.start_ms + tokens[0].first as u64 * 20;
            let end_ms = (segment.start_ms + tokens[tokens.len() - 1].last as u64 * 20 + 25)
                .min(segment.end_ms);
            if end_ms <= start_ms {
                return Ok(());
            }
            words.push(Word {
                word: word.into(),
                start_ms,
                end_ms,
                probability: confidence,
                speaker_id: segment.speaker_id.clone(),
            });
        }
        // Do not replace existing metadata on a poor match (e.g. hallucination).
        if words.iter().map(|w| w.probability).sum::<f32>() >= 0.25 * words.len() as f32 {
            segment.words = words;
        }
        Ok(())
    }
}

#[derive(Default, Clone)]
struct Token {
    first: usize,
    last: usize,
    prob: f32,
}

/// Even states emit CTC blank, odd states emit the target labels. A skip
/// across a blank is only valid when the two labels differ.
fn viterbi(logits: &[f32], width: usize, labels: &[usize]) -> Option<Vec<Token>> {
    let frames = logits.len() / width;
    if labels.is_empty() || labels.len() > frames || frames > 1500 {
        return None;
    }
    let states = labels.len() * 2 + 1;
    let mut trace = vec![0u8; frames * states];
    let mut prev = vec![f32::NEG_INFINITY; states];
    prev[0] = 0.;
    let mut next = prev.clone();
    for (t, scores) in logits.chunks_exact(width).enumerate() {
        for s in 0..states {
            let label = if s % 2 == 0 { 0 } else { labels[s / 2] };
            let mut from = s;
            if s >= 1 && prev[s - 1] > prev[from] {
                from = s - 1;
            }
            if s >= 3 && s % 2 == 1 && label != labels[s / 2 - 1] && prev[s - 2] > prev[from] {
                from = s - 2;
            }
            next[s] = prev[from] + scores[label];
            trace[t * states + s] = (s - from) as u8;
        }
        std::mem::swap(&mut prev, &mut next);
    }
    let mut s = states - 1;
    if prev[s - 1] > prev[s] {
        s -= 1;
    }
    if !prev[s].is_finite() {
        return None;
    }
    let mut tokens = vec![Token::default(); labels.len()];
    for t in (0..frames).rev() {
        if s % 2 == 1 {
            let token = &mut tokens[s / 2];
            token.first = t;
            token.last = token.last.max(t);
            let scores = &logits[t * width..(t + 1) * width];
            let logit = scores[labels[s / 2]];
            let p = 1. / scores.iter().map(|v| (v - logit).exp()).sum::<f32>();
            token.prob = token.prob.max(p);
        }
        s -= trace[t * states + s] as usize;
    }
    Some(tokens)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn repeated_characters_need_a_blank_and_silence_is_excluded() {
        let scores = [0, 1, 1, 0, 1, 2, 0]
            .into_iter()
            .flat_map(|id| (0..3).map(move |x| if x == id { 10. } else { 0. }))
            .collect::<Vec<_>>();
        let path = viterbi(&scores, 3, &[1, 1, 2]).unwrap();
        assert_eq!(
            (path[0].first, path[0].last, path[1].first, path[2].first),
            (1, 2, 4, 5)
        );
        assert!(viterbi(&scores[..6], 3, &[1, 1]).is_none());
        assert!(english("en-GB") && english("English") && !english("auto") && !english("nl"));
    }
}

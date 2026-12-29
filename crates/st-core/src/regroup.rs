//! Reflow a subtitle track without decoding media or changing the original wording.
use crate::Segment;
use unicode_segmentation::UnicodeSegmentation;
use uuid::Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Limits {
    pub words: usize,
    pub duration_ms: u64,
    /// Only combine neighboring cues when the pause is at most this long.
    pub join_gap_ms: Option<u64>,
}

#[derive(Debug, Default)]
pub struct Preview {
    pub cues: Vec<Segment>,
    pub splits: usize,
    pub joins: usize,
    pub locked: usize,
    pub estimated: usize,
    pub bilingual: usize,
    pub first_change: Option<usize>,
}

impl Limits {
    pub fn preview(self, cues: &[Segment]) -> Preview {
        let mut out = Preview::default();
        for cue in cues {
            let base = out.cues.len();
            if cue.text_locked || cue.translation_locked {
                out.locked += 1;
                out.cues.push(cue.clone());
                continue;
            }
            let mut parts = self.split(cue, &mut out);
            if parts.len() > 1 {
                out.splits += parts.len() - 1;
                out.first_change.get_or_insert(base);
            }
            if let Some(last) = out.cues.last_mut()
                && self.can_join(last, &parts[0])
            {
                let first = parts.remove(0);
                join(last, first);
                out.joins += 1;
                out.first_change.get_or_insert(base - 1);
            }
            out.cues.extend(parts);
        }
        out
    }

    fn can_join(self, a: &Segment, b: &Segment) -> bool {
        let Some(gap) = self.join_gap_ms else {
            return false;
        };
        !a.text_locked
            && !a.translation_locked
            && a.speaker_id == b.speaker_id
            && a.input_source == b.input_source
            && a.style == b.style
            && a.translated_text.is_some() == b.translated_text.is_some()
            && a.duration_ms() > 0
            && b.duration_ms() > 0
            && a.end_ms <= b.start_ms
            && b.start_ms - a.end_ms <= gap
            && b.end_ms - a.start_ms <= self.duration_ms
            && !a.text.trim().is_empty()
            && !b.text.trim().is_empty()
            && !a
                .text
                .trim_end()
                .ends_with(['.', '!', '?', '。', '！', '？'])
            && units(&a.text).len() + units(&b.text).len() <= self.words
    }

    fn split(self, cue: &Segment, out: &mut Preview) -> Vec<Segment> {
        let starts = units(&cue.text);
        let n = starts.len();
        let limit = self.words.max(1);
        let duration = self.duration_ms.max(100);
        if n < 2 || cue.duration_ms() < 200 || (n <= limit && cue.duration_ms() <= duration) {
            return vec![cue.clone()];
        }
        let translation = cue.translated_text.as_deref().unwrap_or_default();
        let translated = units(translation);
        let aligned = word_boundaries(cue, &starts);
        let time = |i: usize| {
            if i == 0 {
                cue.start_ms
            } else if i == n {
                cue.end_ms
            } else if let Some(ref indices) = aligned {
                cue.words[indices[i]].start_ms
            } else {
                cue.start_ms + ((cue.duration_ms() as u128 * i as u128) / n as u128) as u64
            }
        };
        let mut cuts = vec![0];
        let mut i = 0;
        while i < n {
            let mut j = i + 1;
            while j < n && j - i < limit && time(j + 1) - time(i) <= duration {
                j += 1;
            }
            if j == n {
                break;
            }
            // Favor clause endings near the target. Do not create a tiny trailing flash.
            // Balance the last two groups when a greedy cut would leave
            // a very short fragment (e.g. eleven words with a limit of ten).
            let balanced = i + (n - i).div_ceil(2);
            let target =
                if balanced < j && n - balanced <= limit && cue.end_ms - time(balanced) <= duration
                {
                    balanced
                } else {
                    j
                };
            let earliest = i + ((target - i) * 2).div_ceil(3);
            j = (earliest..=j)
                .rev()
                .find(|&k| {
                    cue.text[..starts[k]]
                        .trim_end()
                        .ends_with(['.', ',', '!', '?', ':', ';', '。', '，', '！', '？', '、'])
                })
                .unwrap_or(target);
            while j < n && time(j) - time(i) < 100 {
                j += 1;
            }
            if cue.end_ms - time(j) < 100 {
                break;
            }
            cuts.push(j);
            i = j;
        }
        if cuts.len() == 1 {
            return vec![cue.clone()];
        }
        cuts.push(n);
        out.estimated += usize::from(aligned.is_none());
        out.bilingual += usize::from(!translation.trim().is_empty());
        let offset = |i: usize| starts.get(i).copied().unwrap_or(cue.text.len());
        let tl_offset = |i: usize| {
            if i == 0 {
                return 0;
            }
            let index = (i * translated.len() + n / 2) / n;
            translated.get(index).copied().unwrap_or(translation.len())
        };
        let word_index = |i: usize| {
            if i == 0 {
                0
            } else if i == n {
                cue.words.len()
            } else if let Some(ref indices) = aligned {
                indices[i]
            } else {
                cue.words.partition_point(|w| w.start_ms < time(i))
            }
        };
        // Avoid cloning the whole word list once per output cue.
        let mut template = cue.clone();
        template.text = String::new();
        template.translated_text = None;
        template.words = Vec::new();
        cuts.windows(2)
            .map(|pair| {
                let (from, to) = (pair[0], pair[1]);
                let tl = translation[tl_offset(from)..tl_offset(to)].trim();
                Segment {
                    id: if from == 0 { cue.id } else { Uuid::new_v4() },
                    start_ms: time(from),
                    end_ms: time(to),
                    text: cue.text[offset(from)..offset(to)].trim().to_owned(),
                    translated_text: (!tl.is_empty()).then(|| tl.to_owned()),
                    words: cue.words[word_index(from)..word_index(to)].to_vec(),
                    ..template.clone()
                }
            })
            .collect()
    }
}

// Keep punctuation with its word. In scripts that don't separate words with
// spaces use grapheme boundaries so combining marks stay with their base.
fn units(text: &str) -> Vec<usize> {
    let mut starts = Vec::new();
    let mut space = true;
    let mut ideographic = false;
    for (idx, g) in text.grapheme_indices(true) {
        let Some(ch) = g.chars().next() else { continue };
        if ch.is_whitespace() {
            space = true;
            continue;
        }
        let cjk = matches!(ch, '\u{3040}'..='\u{30ff}' | '\u{3400}'..='\u{9fff}' | '\u{20000}'..='\u{323af}' | '\u{0e00}'..='\u{0eff}' | '\u{1000}'..='\u{109f}' | '\u{1780}'..='\u{17ff}');
        if (space || cjk || ideographic) && (ch.is_alphanumeric() || starts.is_empty()) {
            starts.push(if starts.is_empty() { 0 } else { idx });
            space = false;
        }
        ideographic = cjk;
    }
    starts
}

// Only trust word timings if token text still agrees after editing. ASR
// tokens may contain leading spaces or separate punctuation tokens.
fn word_boundaries(cue: &Segment, starts: &[usize]) -> Option<Vec<usize>> {
    if cue.words.is_empty()
        || cue
            .words
            .iter()
            .any(|w| w.start_ms < cue.start_ms || w.end_ms > cue.end_ms || w.start_ms > w.end_ms)
        || cue.words.windows(2).any(|w| w[0].end_ms > w[1].start_ms)
    {
        return None;
    }
    let normalize = |s: &str| {
        s.chars()
            .filter(|c| c.is_alphanumeric())
            .flat_map(char::to_lowercase)
            .collect::<String>()
    };
    let mut pos = 0;
    let mut indices = Vec::with_capacity(starts.len());
    for (i, &start) in starts.iter().enumerate() {
        let expected =
            normalize(&cue.text[start..starts.get(i + 1).copied().unwrap_or(cue.text.len())]);
        if expected.is_empty() {
            return None;
        }
        while normalize(&cue.words.get(pos)?.word).is_empty() {
            pos += 1;
        }
        indices.push(pos);
        let mut actual = String::new();
        while actual.len() < expected.len() {
            actual.push_str(&normalize(&cue.words.get(pos)?.word));
            pos += 1;
        }
        if actual != expected {
            return None;
        }
    }
    cue.words[pos..]
        .iter()
        .all(|w| normalize(&w.word).is_empty())
        .then_some(indices)
}

fn join(a: &mut Segment, b: Segment) {
    let first = a.duration_ms() as f32;
    let second = b.duration_ms() as f32;
    a.confidence = (a.confidence * first + b.confidence * second) / (first + second);
    a.end_ms = b.end_ms;
    a.words.extend(b.words);
    a.text.push(' ');
    a.text.push_str(&b.text);
    if let (Some(left), Some(right)) = (&mut a.translated_text, b.translated_text) {
        left.push(' ');
        left.push_str(&right);
    }
}

#[cfg(test)]
mod tests;

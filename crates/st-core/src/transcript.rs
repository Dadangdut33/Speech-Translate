use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// A speaker discovered by diarization or assigned manually in the Subtitle Editor.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Speaker {
    pub id: String,
    pub display_name: String,
    /// Hex RGB color used for badges, live subtitles, and ASS styles (e.g. "#4CC2FF").
    pub color_hex: String,
}

impl Speaker {
    pub const DEFAULT_PALETTE: &'static [&'static str] = &[
        "#4CC2FF", // Fluent Sky
        "#6CCB5F", // Fluent Mint
        "#FCE100", // Amber
        "#FF99A4", // Rose
        "#C58AF9", // Lavender
        "#FFB900", // Gold
        "#00B7C3", // Teal
        "#F7630C", // Orange
    ];

    pub fn auto(index: usize) -> Self {
        let color = Self::DEFAULT_PALETTE[index % Self::DEFAULT_PALETTE.len()];
        Self {
            id: format!("SPEAKER_{index:02}"),
            display_name: format!("Speaker {}", index + 1),
            color_hex: color.to_string(),
        }
    }
}

/// Word-level timing & confidence produced by Whisper, ONNX ASR, or CTC/wav2vec2 forced alignment.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Word {
    pub word: String,
    pub start_ms: u64,
    pub end_ms: u64,
    /// Confidence probability in `0.0..=1.0`.
    pub probability: f32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub speaker_id: Option<String>,
}

/// Presentation overrides for a cue on the 1920 × 1080 ASS script canvas.
/// The alignment values follow ASS (numeric keypad positions).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct CueStyle {
    pub font: String,
    pub size: u16,
    pub alignment: u8,
    pub color: u32,
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    pub outline: u8,
    #[serde(default)]
    pub outline_color: u32,
    #[serde(default)]
    pub shadow_color: u32,
    pub shadow: u8,
}

impl Default for CueStyle {
    fn default() -> Self {
        Self {
            font: "Segoe UI".into(),
            size: 48,
            alignment: 2,
            color: 0xffffff,
            bold: false,
            italic: false,
            underline: false,
            outline: 3,
            outline_color: 0,
            shadow_color: 0,
            shadow: 1,
        }
    }
}

/// A single timed subtitle / transcription segment with optional translation and speaker tag.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Segment {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub style: Option<CueStyle>,
    pub id: Uuid,
    pub start_ms: u64,
    pub end_ms: u64,
    pub text: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub translated_text: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub speaker_id: Option<String>,
    /// Only set for separately recognized inputs in a dual-input session.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub input_source: Option<crate::AudioCaptureMode>,
    /// Mean confidence (`0.0..=1.0`) for visual confidence colorization.
    #[serde(default = "default_confidence")]
    pub confidence: f32,
    #[serde(default)]
    pub words: Vec<Word>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub text_locked: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub translation_locked: bool,
}

fn default_confidence() -> f32 {
    1.0
}

impl Segment {
    pub fn input_label(&self) -> Option<&'static str> {
        match self.input_source? {
            crate::AudioCaptureMode::Microphone => Some("Mic"),
            crate::AudioCaptureMode::SystemLoopback => Some("Speaker"),
            crate::AudioCaptureMode::Both => None,
        }
    }

    pub fn new(start_ms: u64, end_ms: u64, text: impl Into<String>) -> Self {
        Self {
            id: Uuid::new_v4(),
            style: None,
            start_ms,
            end_ms: end_ms.max(start_ms),
            text: text.into(),
            translated_text: None,
            speaker_id: None,
            input_source: None,
            confidence: 1.0,
            words: Vec::new(),
            text_locked: false,
            translation_locked: false,
        }
    }

    pub fn duration_ms(&self) -> u64 {
        self.end_ms.saturating_sub(self.start_ms)
    }

    /// Characters per second (reading speed metric shown in the Subtitle Editor).
    pub fn chars_per_second(&self) -> f32 {
        let secs = self.duration_ms() as f32 / 1000.0;
        if secs <= 0.001 {
            return 0.0;
        }
        self.text.chars().count() as f32 / secs
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SubtitleTrack {
    #[serde(default = "translation_track")]
    pub translation_name: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub segments: Vec<Segment>,
}

fn translation_track() -> String {
    "Translation".into()
}

fn main_track() -> String {
    "Original".into()
}

/// Canonical transcript document shared across Live Studio, Batch Files, Subtitle Editor, and IPC.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Transcript {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub batch_run: Option<BatchRun>,
    #[serde(default = "main_track")]
    pub track_name: String,
    /// Canonical position of the editable track among the ordered inactive tracks.
    #[serde(default)]
    pub active_track_index: usize,
    #[serde(default = "translation_track")]
    pub translation_name: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub other_tracks: Vec<SubtitleTrack>,
    pub schema_version: u32,
    pub id: Uuid,
    pub title: String,
    pub created_at: DateTime<Utc>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub media_path: Option<String>,
    pub source_language: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target_language: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub asr_model_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub translator_id: Option<String>,
    #[serde(default)]
    pub speakers: Vec<Speaker>,
    #[serde(default)]
    pub segments: Vec<Segment>,
}

/// Reproducible, non-secret job settings and observed processing details.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct BatchRun {
    pub asr_profile: String,
    pub model: String,
    pub translator_profile: Option<String>,
    pub language: String,
    pub target: Option<String>,
    pub detected_language: Option<String>,
    pub vad: bool,
    pub align: bool,
    pub diarize: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub diarization_method: Option<crate::DiarizationMethod>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub diarization_max_speakers: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub diarization_sensitivity_pct: Option<u8>,
    pub speaker_labels: bool,
    pub max_words_per_line: usize,
    pub formats: Vec<crate::ExportFormat>,
    pub accelerator: String,
    pub elapsed_ms: u64,
    pub finished_at: String,
    pub size_bytes: u64,
    pub chunks: usize,
}

impl Default for Transcript {
    fn default() -> Self {
        Self::new("Untitled Session", "auto")
    }
}

impl Transcript {
    pub const CURRENT_SCHEMA: u32 = 2;

    pub fn new(title: impl Into<String>, source_language: impl Into<String>) -> Self {
        Self {
            batch_run: None,
            track_name: main_track(),
            active_track_index: 0,
            translation_name: translation_track(),
            other_tracks: Vec::new(),
            schema_version: Self::CURRENT_SCHEMA,
            id: Uuid::new_v4(),
            title: title.into(),
            created_at: Utc::now(),
            media_path: None,
            source_language: source_language.into(),
            target_language: None,
            asr_model_id: None,
            translator_id: None,
            speakers: Vec::new(),
            segments: Vec::new(),
        }
    }

    pub fn record_batch_run(&mut self, mut run: BatchRun) {
        run.finished_at = Utc::now().to_rfc3339();
        self.batch_run = Some(run);
    }

    pub fn track_index(&self) -> usize {
        self.active_track_index.min(self.other_tracks.len())
    }

    pub fn activate_track(&mut self, index: usize) {
        if index >= self.other_tracks.len() {
            return;
        }
        let old = self.track_index();
        let track = self.other_tracks.remove(index);
        self.other_tracks.insert(
            old - usize::from(index < old),
            SubtitleTrack {
                name: std::mem::replace(&mut self.track_name, track.name),
                translation_name: std::mem::replace(
                    &mut self.translation_name,
                    track.translation_name,
                ),
                segments: std::mem::replace(&mut self.segments, track.segments),
            },
        );
        self.active_track_index = index + usize::from(index >= old);
    }

    pub fn remove_active_track(&mut self) {
        if self.other_tracks.is_empty() {
            return;
        }
        let next = self.track_index().min(self.other_tracks.len() - 1);
        let track = self.other_tracks.remove(next);
        self.track_name = track.name;
        self.translation_name = track.translation_name;
        self.segments = track.segments;
        self.active_track_index = next;
    }

    pub fn add_track(&mut self, name: String, segments: Vec<Segment>) {
        self.other_tracks.push(SubtitleTrack {
            name,
            segments,
            translation_name: translation_track(),
        });
        self.activate_track(self.other_tracks.len() - 1);
    }

    pub fn timeline_end(&self) -> u64 {
        self.segments
            .iter()
            .chain(self.other_tracks.iter().flat_map(|t| t.segments.iter()))
            .map(|s| s.end_ms)
            .max()
            .unwrap_or(0)
    }

    pub fn speaker_display_name(&self, speaker_id: &str) -> String {
        self.speakers
            .iter()
            .find(|s| s.id == speaker_id)
            .map(|s| s.display_name.clone())
            .unwrap_or_else(|| speaker_id.to_string())
    }

    pub fn segment_label(&self, seg: &Segment) -> String {
        let speaker = seg
            .speaker_id
            .as_deref()
            .map(|id| self.speaker_display_name(id));
        match (seg.input_label(), speaker) {
            (Some(input), Some(name)) => format!("{input} · {name}"),
            (Some(input), None) => input.to_owned(),
            (None, name) => name.unwrap_or_default(),
        }
    }

    pub fn ensure_speaker(&mut self, speaker_id: &str) -> &Speaker {
        if let Some(pos) = self.speakers.iter().position(|s| s.id == speaker_id) {
            return &self.speakers[pos];
        }
        let idx = self.speakers.len();
        let mut sp = Speaker::auto(idx);
        sp.id = speaker_id.to_string();
        self.speakers.push(sp);
        self.speakers.last().expect("speaker just pushed")
    }

    pub fn rename_speaker(&mut self, speaker_id: &str, new_name: impl Into<String>) -> bool {
        if let Some(sp) = self.speakers.iter_mut().find(|s| s.id == speaker_id) {
            sp.display_name = new_name.into();
            return true;
        }
        false
    }

    /// Shift all segment & word timestamps by `delta_ms` (clamped at 0).
    pub fn shift_all(&mut self, delta_ms: i64) {
        for seg in &mut self.segments {
            seg.start_ms = shift_ts(seg.start_ms, delta_ms);
            seg.end_ms = shift_ts(seg.end_ms, delta_ms).max(seg.start_ms);
            for w in &mut seg.words {
                w.start_ms = shift_ts(w.start_ms, delta_ms);
                w.end_ms = shift_ts(w.end_ms, delta_ms).max(w.start_ms);
            }
        }
    }

    /// Split segment at `index` into two segments at `split_at_ms`.
    pub fn split_segment(&mut self, index: usize, split_at_ms: u64) -> bool {
        let Some(seg) = self.segments.get(index).cloned() else {
            return false;
        };
        if split_at_ms <= seg.start_ms || split_at_ms >= seg.end_ms {
            return false;
        }

        let words_text: Vec<&str> = seg.text.split_whitespace().collect();
        let mid_word = (words_text.len() / 2).max(1);
        let (left_text, right_text) = if words_text.len() >= 2 {
            (
                words_text[..mid_word].join(" "),
                words_text[mid_word..].join(" "),
            )
        } else {
            (seg.text.clone(), String::new())
        };

        let (left_words, right_words): (Vec<Word>, Vec<Word>) =
            seg.words.into_iter().partition(|w| w.end_ms <= split_at_ms);

        let left = Segment {
            style: seg.style.clone(),
            id: seg.id,
            start_ms: seg.start_ms,
            end_ms: split_at_ms,
            text: left_text,
            translated_text: seg.translated_text.clone(),
            speaker_id: seg.speaker_id.clone(),
            input_source: seg.input_source,
            confidence: seg.confidence,
            words: left_words,
            text_locked: seg.text_locked,
            translation_locked: seg.translation_locked,
        };
        let right = Segment {
            style: seg.style,
            id: Uuid::new_v4(),
            start_ms: split_at_ms,
            end_ms: seg.end_ms,
            text: right_text,
            translated_text: None,
            speaker_id: seg.speaker_id,
            input_source: seg.input_source,
            confidence: seg.confidence,
            words: right_words,
            text_locked: seg.text_locked,
            translation_locked: false,
        };

        self.segments[index] = left;
        self.segments.insert(index + 1, right);
        true
    }

    /// Merge segment at `index` with segment at `index + 1`.
    pub fn merge_with_next(&mut self, index: usize) -> bool {
        if index + 1 >= self.segments.len() {
            return false;
        }
        let next = self.segments.remove(index + 1);
        let cur = &mut self.segments[index];
        cur.end_ms = cur.end_ms.max(next.end_ms);
        if !next.text.trim().is_empty() {
            if !cur.text.is_empty() {
                cur.text.push(' ');
            }
            cur.text.push_str(next.text.trim());
        }
        if let Some(next_tl) = next.translated_text {
            let entry = cur.translated_text.get_or_insert_with(String::new);
            if !entry.is_empty() && !next_tl.trim().is_empty() {
                entry.push(' ');
            }
            entry.push_str(next_tl.trim());
        }
        cur.confidence = (cur.confidence + next.confidence) * 0.5;
        cur.words.extend(next.words);
        cur.text_locked = cur.text_locked || next.text_locked;
        cur.translation_locked = cur.translation_locked || next.translation_locked;
        true
    }

    /// Merge a newly reprocessed `incoming` transcript over `existing` while preserving
    /// every cue's locked transcription (`text_locked`) and/or locked translation (`translation_locked`),
    /// plus existing inactive tracks and metadata.
    pub fn merge_preserving_locks(existing: &Transcript, incoming: &Transcript) -> Transcript {
        let mut out = incoming.clone();
        out.id = existing.id;
        out.track_name = existing.track_name.clone();
        out.translation_name = existing.translation_name.clone();
        out.other_tracks = existing.other_tracks.clone();
        out.active_track_index = existing.active_track_index;

        let locked_existing: Vec<&Segment> = existing
            .segments
            .iter()
            .filter(|s| s.text_locked || s.translation_locked)
            .collect();
        if locked_existing.is_empty() {
            return out;
        }

        let overlap_ms = |a: &Segment, b: &Segment| -> u64 {
            let start = a.start_ms.max(b.start_ms);
            let end = a.end_ms.min(b.end_ms);
            end.saturating_sub(start)
        };

        let mut consumed = vec![false; out.segments.len()];
        let mut dropped = vec![false; out.segments.len()];
        let mut extras: Vec<Segment> = Vec::new();

        for old in locked_existing {
            // Match by identical UUID first, otherwise highest temporal overlap.
            let best_idx = out
                .segments
                .iter()
                .enumerate()
                .find(|(i, s)| !consumed[*i] && !dropped[*i] && s.id == old.id)
                .map(|(i, _)| i)
                .or_else(|| {
                    out.segments
                        .iter()
                        .enumerate()
                        .filter(|(i, _)| !consumed[*i] && !dropped[*i])
                        .map(|(i, s)| (i, overlap_ms(old, s)))
                        .filter(|(_, ov)| *ov > 0)
                        .max_by_key(|(_, ov)| *ov)
                        .map(|(i, _)| i)
                });

            if let Some(idx) = best_idx {
                consumed[idx] = true;
                let target = &mut out.segments[idx];
                if old.text_locked {
                    target.text = old.text.clone();
                    target.start_ms = old.start_ms;
                    target.end_ms = old.end_ms;
                    target.words = old.words.clone();
                    target.text_locked = true;
                }
                if old.translation_locked {
                    target.translated_text = old.translated_text.clone();
                    target.translation_locked = true;
                }
                if old.style.is_some() {
                    target.style = old.style.clone();
                }
                if old.text_locked && old.speaker_id.is_some() {
                    target.speaker_id = old.speaker_id.clone();
                }
                // Drop extra unlocked incoming cues whose midpoint falls inside a text-locked span
                // so reprocessing doesn't duplicate a locked phrase that ASR split into multiple cues.
                if old.text_locked {
                    for (j, cand) in out.segments.iter().enumerate() {
                        if !consumed[j] && !dropped[j] {
                            let mid = (cand.start_ms + cand.end_ms) / 2;
                            if mid >= old.start_ms && mid <= old.end_ms && overlap_ms(old, cand) > 0
                            {
                                dropped[j] = true;
                            }
                        }
                    }
                }
            } else {
                // No overlapping incoming cue (e.g. VAD skipped this span) — keep locked cue intact.
                extras.push(old.clone());
            }
        }

        // Preserve any speakers referenced by retained locked cues.
        for sp in &existing.speakers {
            if !out.speakers.iter().any(|x| x.id == sp.id) {
                out.speakers.push(sp.clone());
            }
        }

        let mut kept: Vec<Segment> = out
            .segments
            .into_iter()
            .enumerate()
            .filter_map(|(i, seg)| (!dropped[i]).then_some(seg))
            .collect();
        kept.extend(extras);
        out.segments = kept;
        out.sort_by_time();
        out
    }

    /// Sort segments chronologically by `start_ms`.
    pub fn sort_by_time(&mut self) {
        self.segments.sort_by_key(|s| (s.start_ms, s.end_ms));
    }

    /// Full plain-text concatenation.
    pub fn full_text(&self) -> String {
        self.segments
            .iter()
            .map(|s| s.text.trim())
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join("\n")
    }

    /// Load either a v2 Transcript JSON or a legacy v1 `StableTsResultDict` JSON.
    pub fn from_json_compat(raw: &str) -> Result<Self, serde_json::Error> {
        if let Ok(v2) = serde_json::from_str::<Transcript>(raw) {
            return Ok(v2);
        }
        #[derive(Deserialize)]
        struct V1Word {
            word: String,
            start: f64,
            end: f64,
            #[serde(default = "default_confidence")]
            probability: f32,
        }
        #[derive(Deserialize)]
        struct V1Segment {
            start: f64,
            end: f64,
            text: String,
            #[serde(default)]
            words: Vec<V1Word>,
        }
        #[derive(Deserialize)]
        struct V1Result {
            #[serde(default)]
            language: String,
            #[serde(default)]
            segments: Vec<V1Segment>,
        }
        let v1: V1Result = serde_json::from_str(raw)?;
        let mut t = Transcript::new(
            "Imported v1 Result",
            if v1.language.is_empty() {
                "auto"
            } else {
                &v1.language
            },
        );
        for seg in v1.segments {
            let mut s = Segment::new(
                (seg.start.max(0.0) * 1000.0) as u64,
                (seg.end.max(0.0) * 1000.0) as u64,
                seg.text.trim().to_string(),
            );
            s.words = seg
                .words
                .into_iter()
                .map(|w| Word {
                    word: w.word.trim().to_string(),
                    start_ms: (w.start.max(0.0) * 1000.0) as u64,
                    end_ms: (w.end.max(0.0) * 1000.0) as u64,
                    probability: w.probability,
                    speaker_id: None,
                })
                .collect();
            if !s.words.is_empty() {
                s.confidence =
                    s.words.iter().map(|w| w.probability).sum::<f32>() / s.words.len() as f32;
            }
            t.segments.push(s);
        }
        Ok(t)
    }
}

fn shift_ts(ts: u64, delta: i64) -> u64 {
    if delta >= 0 {
        ts.saturating_add(delta as u64)
    } else {
        ts.saturating_sub(delta.unsigned_abs())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn split_merge_and_shift_work() {
        let mut t = Transcript::new("Test", "en");
        t.segments
            .push(Segment::new(1000, 5000, "Hello world from rust"));
        assert!(t.split_segment(0, 3000));
        assert_eq!(t.segments.len(), 2);
        assert_eq!(t.segments[0].text, "Hello world");
        assert_eq!(t.segments[1].text, "from rust");
        t.shift_all(-500);
        assert_eq!(t.segments[0].start_ms, 500);
        assert_eq!(t.segments[1].end_ms, 4500);
        assert!(t.merge_with_next(0));
        assert_eq!(t.segments.len(), 1);
        assert_eq!(t.segments[0].text, "Hello world from rust");
    }

    #[test]
    fn loads_v1_json_compat() {
        let v1 = r#"{"language":"english","segments":[{"start":0.5,"end":2.0,"text":" Hi there","words":[{"word":" Hi","start":0.5,"end":1.0,"probability":0.9}]}]}"#;
        let t = Transcript::from_json_compat(v1).unwrap();
        assert_eq!(t.source_language, "english");
        assert_eq!(t.segments.len(), 1);
        assert_eq!(t.segments[0].start_ms, 500);
        assert_eq!(t.segments[0].words.len(), 1);
    }

    #[test]
    fn merge_preserving_locks_keeps_locked_text_translation_and_skipped_cues() {
        let mut old = Transcript::new("Video", "en");
        let mut c1 = Segment::new(0, 2000, "Fixed original");
        c1.translated_text = Some("Fixed translation".into());
        c1.text_locked = true;
        c1.translation_locked = true;

        let mut c2 = Segment::new(3000, 5000, "Old original");
        c2.translated_text = Some("Locked TL only".into());
        c2.translation_locked = true;

        let mut c3 = Segment::new(6000, 7000, "Unlocked old");
        c3.translated_text = Some("Old TL".into());

        let mut c4 = Segment::new(9000, 10000, "VAD skipped locked");
        c4.text_locked = true;

        old.segments = vec![c1, c2, c3, c4];
        old.add_track("Extra".into(), vec![Segment::new(0, 500, "Note")]);
        old.activate_track(0);

        let mut incoming = Transcript::new("Video", "en");
        // Split replacement over c1 should merge cleanly without duplicate
        let mut n1a = Segment::new(0, 1000, "Raw part A");
        n1a.translated_text = Some("Raw TL A".into());
        let mut n1b = Segment::new(1000, 2000, "Raw part B");
        n1b.translated_text = Some("Raw TL B".into());
        let mut n2 = Segment::new(3000, 5000, "Better original");
        n2.translated_text = Some("New TL ignored".into());
        let mut n3 = Segment::new(6000, 7000, "Better unlocked");
        n3.translated_text = Some("Better TL".into());
        incoming.segments = vec![n1a, n1b, n2, n3];

        let merged = Transcript::merge_preserving_locks(&old, &incoming);
        assert_eq!(merged.id, old.id);
        assert_eq!(merged.other_tracks.len(), 1);
        assert_eq!(merged.segments.len(), 4);
        assert_eq!(merged.segments[0].text, "Fixed original");
        assert_eq!(
            merged.segments[0].translated_text.as_deref(),
            Some("Fixed translation")
        );
        assert!(merged.segments[0].text_locked && merged.segments[0].translation_locked);
        assert_eq!(merged.segments[1].text, "Better original");
        assert_eq!(
            merged.segments[1].translated_text.as_deref(),
            Some("Locked TL only")
        );
        assert!(!merged.segments[1].text_locked && merged.segments[1].translation_locked);
        assert_eq!(merged.segments[2].text, "Better unlocked");
        assert_eq!(
            merged.segments[2].translated_text.as_deref(),
            Some("Better TL")
        );
        assert_eq!(merged.segments[3].text, "VAD skipped locked");
        assert!(merged.segments[3].text_locked);
    }
}

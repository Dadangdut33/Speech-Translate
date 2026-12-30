use crate::transcript::{Segment, Transcript};
use serde::{Deserialize, Serialize};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Hash)]
#[serde(rename_all = "lowercase")]
pub enum ExportFormat {
    Srt,
    Vtt,
    Ass,
    Lrc,
    Txt,
    Csv,
    Tsv,
    Json,
}

impl ExportFormat {
    pub fn extension(&self) -> &'static str {
        match self {
            Self::Srt => "srt",
            Self::Vtt => "vtt",
            Self::Ass => "ass",
            Self::Lrc => "lrc",
            Self::Txt => "txt",
            Self::Csv => "csv",
            Self::Tsv => "tsv",
            Self::Json => "json",
        }
    }

    pub fn all() -> &'static [ExportFormat] {
        &[
            Self::Srt,
            Self::Vtt,
            Self::Ass,
            Self::Lrc,
            Self::Txt,
            Self::Csv,
            Self::Tsv,
            Self::Json,
        ]
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExportOptions {
    pub use_translated: bool,
    pub bilingual: bool,
    pub include_speaker_labels: bool,
    pub max_chars_per_cue: Option<usize>,
    #[serde(default)]
    pub max_words_per_line: usize,
}

impl Default for ExportOptions {
    fn default() -> Self {
        Self {
            use_translated: false,
            bilingual: false,
            include_speaker_labels: true,
            max_chars_per_cue: None,
            max_words_per_line: 0,
        }
    }
}

/// A zero limit preserves the source exactly. Explicit line breaks remain hard breaks.
pub fn wrap_words(text: &str, limit: usize) -> String {
    if limit == 0 {
        return text.to_owned();
    }
    let mut result = String::with_capacity(text.len());
    for (line_no, line) in text.split('\n').enumerate() {
        if line_no > 0 {
            result.push('\n');
        }
        for (index, word) in line.split_whitespace().enumerate() {
            if index > 0 {
                result.push(if index % limit == 0 { '\n' } else { ' ' });
            }
            result.push_str(word);
        }
    }
    result
}

pub fn export_transcript(
    transcript: &Transcript,
    format: ExportFormat,
    opts: &ExportOptions,
) -> Result<String, serde_json::Error> {
    let mut working = if let Some(max_c) = opts.max_chars_per_cue {
        let mut cloned = transcript.clone();
        cloned.segments = split_long_segments(&cloned.segments, max_c);
        cloned
    } else {
        transcript.clone()
    };

    if opts.max_words_per_line > 0 {
        for seg in &mut working.segments {
            seg.text = wrap_words(&seg.text, opts.max_words_per_line);
            if let Some(tl) = &mut seg.translated_text {
                *tl = wrap_words(tl, opts.max_words_per_line);
            }
        }
    }
    match format {
        ExportFormat::Json => serde_json::to_string_pretty(&working),
        ExportFormat::Srt => Ok(render_srt(&working, opts)),
        ExportFormat::Vtt => Ok(render_vtt(&working, opts)),
        ExportFormat::Ass => Ok(render_ass(&working, opts)),
        ExportFormat::Lrc => Ok(render_lrc(&working, opts)),
        ExportFormat::Txt => Ok(render_txt(&working, opts)),
        ExportFormat::Csv => Ok(render_delimited(&working, opts, ',')),
        ExportFormat::Tsv => Ok(render_delimited(&working, opts, '\t')),
    }
}

/// Maximum characters kept for the shortened video/project name prefix in folderized exports.
pub const DEFAULT_EXPORT_SLUG_LEN: usize = 32;

/// Turns a video or project title into a compact, cross-platform filesystem-safe folder prefix.
pub fn short_export_slug(name: &str, max_chars: usize) -> String {
    let limit = max_chars.max(8);
    let mut cleaned = String::with_capacity(name.len().min(limit + 8));
    let mut prev_sep = true;
    for ch in name.chars() {
        if ch.is_alphanumeric() {
            cleaned.push(ch);
            prev_sep = false;
        } else if ch == '-' && !prev_sep {
            cleaned.push('-');
            prev_sep = true;
        } else if !prev_sep {
            cleaned.push('_');
            prev_sep = true;
        }
    }
    let mut slug = cleaned.trim_matches(['_', '-']).to_string();
    if slug.chars().count() > limit {
        let mut chars = slug.chars();
        let truncated: String = chars.by_ref().take(limit).collect();
        let next_is_sep = matches!(chars.next(), Some('_' | '-'));
        // Prefer cutting at a separator boundary when the limit lands mid-word and keeps >= half.
        let min_keep = (limit / 2).max(8);
        if !next_is_sep
            && let Some(byte_pos) = truncated.rfind(['_', '-'])
            && truncated[..byte_pos].chars().count() >= min_keep
        {
            slug = truncated[..byte_pos].to_string();
        } else {
            slug = truncated;
        }
        slug = slug.trim_matches(['_', '-']).to_string();
    }
    if slug.is_empty() {
        return "export".into();
    }
    let upper = slug.to_ascii_uppercase();
    let is_windows_reserved = matches!(
        upper.as_str(),
        "CON"
            | "PRN"
            | "AUX"
            | "NUL"
            | "COM1"
            | "COM2"
            | "COM3"
            | "COM4"
            | "COM5"
            | "COM6"
            | "COM7"
            | "COM8"
            | "COM9"
            | "LPT1"
            | "LPT2"
            | "LPT3"
            | "LPT4"
            | "LPT5"
            | "LPT6"
            | "LPT7"
            | "LPT8"
            | "LPT9"
    );
    if is_windows_reserved {
        format!("export_{slug}")
    } else {
        slug
    }
}

/// Returns `true` when `folder_name` matches the `{slug}_{YYYYMMDD_HHMMSS}[_{N}]` export bundle pattern.
pub fn is_export_run_folder_name(folder_name: &str) -> bool {
    let mut core = folder_name;
    // Strip optional deduplication suffix (`_2`, `_3`, ...).
    if let Some((head, tail)) = core.rsplit_once('_')
        && !tail.is_empty()
        && tail.len() <= 4
        && tail.bytes().all(|b| b.is_ascii_digit())
    {
        // Only strip if the remaining head still ends with `_YYYYMMDD_HHMMSS`.
        if has_timestamp_suffix(head) {
            core = head;
        }
    }
    has_timestamp_suffix(core)
}

fn has_timestamp_suffix(s: &str) -> bool {
    let Some((prefix, hms)) = s.rsplit_once('_') else {
        return false;
    };
    if hms.len() != 6 || !hms.bytes().all(|b| b.is_ascii_digit()) {
        return false;
    }
    let Some((slug, ymd)) = prefix.rsplit_once('_') else {
        return false;
    };
    !slug.is_empty() && ymd.len() == 8 && ymd.bytes().all(|b| b.is_ascii_digit())
}

/// Builds a unique folderized export destination `{base_dir}/{shorter_name}_{exported_at}/`
/// using an explicit timestamp string (format `YYYYMMDD_HHMMSS`).
pub fn export_run_dir_at(base_dir: &Path, name: &str, exported_at: &str) -> PathBuf {
    let slug = short_export_slug(name, DEFAULT_EXPORT_SLUG_LEN);
    let base_name = format!("{slug}_{exported_at}");
    let mut candidate = base_dir.join(&base_name);
    let mut counter = 2usize;
    while candidate.exists() {
        candidate = base_dir.join(format!("{base_name}_{counter}"));
        counter += 1;
    }
    candidate
}

/// Builds a unique folderized export destination `{base_dir}/{shorter_name}_{YYYYMMDD_HHMMSS}/`
/// using the current local timestamp so every export run stays neatly grouped in its own folder.
pub fn export_run_dir(base_dir: &Path, name: &str) -> PathBuf {
    let exported_at = chrono::Local::now().format("%Y%m%d_%H%M%S").to_string();
    export_run_dir_at(base_dir, name, &exported_at)
}

/// Resolves the root exports folder for an already-exported file path.
/// If the file lives inside a folderized `{slug}_{YYYYMMDD_HHMMSS}` run directory, returns its
/// parent so subsequent re-exports or reprocessing never nest timestamp folders inside one another.
pub fn export_base_dir_for_file(file_path: &Path) -> Option<PathBuf> {
    let parent = file_path.parent()?;
    if parent
        .file_name()
        .and_then(|n| n.to_str())
        .is_some_and(is_export_run_folder_name)
    {
        return parent
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .map(Path::to_path_buf)
            .or_else(|| Some(parent.to_path_buf()));
    }
    Some(parent.to_path_buf())
}

/// Atomic file writer — prevents partial files and handles duplicate naming cleanly.
pub fn export_transcript_to_file(
    transcript: &Transcript,
    dir: &Path,
    stem: &str,
    format: ExportFormat,
    opts: &ExportOptions,
) -> std::io::Result<PathBuf> {
    std::fs::create_dir_all(dir)?;
    let content = export_transcript(transcript, format, opts)
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;

    let ext = format.extension();
    let mut target = dir.join(format!("{stem}.{ext}"));
    let mut counter = 2usize;
    while target.exists() {
        target = dir.join(format!("{stem} ({counter}).{ext}"));
        counter += 1;
    }

    let tmp = target.with_extension(format!("{ext}.tmp"));
    std::fs::write(&tmp, content.as_bytes())?;
    std::fs::rename(&tmp, &target)?;
    Ok(target)
}

fn segment_display_text(transcript: &Transcript, seg: &Segment, opts: &ExportOptions) -> String {
    let prefix = if opts.include_speaker_labels {
        let label = transcript.segment_label(seg);
        if label.is_empty() {
            String::new()
        } else {
            format!("[{label}] ")
        }
    } else {
        String::new()
    };

    if opts.bilingual {
        match &seg.translated_text {
            Some(tl) if !tl.trim().is_empty() => {
                format!("{prefix}{}\n{}", seg.text.trim(), tl.trim())
            }
            _ => format!("{prefix}{}", seg.text.trim()),
        }
    } else if opts.use_translated {
        let body = seg
            .translated_text
            .as_deref()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or(&seg.text);
        format!("{prefix}{}", body.trim())
    } else {
        format!("{prefix}{}", seg.text.trim())
    }
}

fn render_srt(transcript: &Transcript, opts: &ExportOptions) -> String {
    let mut out = String::new();
    for (idx, seg) in transcript.segments.iter().enumerate() {
        let text = segment_display_text(transcript, seg, opts);
        if text.trim().is_empty() {
            continue;
        }
        let _ = writeln!(
            out,
            "{}\n{} --> {}\n{}\n",
            idx + 1,
            fmt_srt_ts(seg.start_ms),
            fmt_srt_ts(seg.end_ms),
            text
        );
    }
    out
}

fn render_vtt(transcript: &Transcript, opts: &ExportOptions) -> String {
    let mut out = String::from("WEBVTT\n\n");
    for seg in &transcript.segments {
        let text = segment_display_text(transcript, seg, opts);
        if text.trim().is_empty() {
            continue;
        }
        let mut text = text
            .replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;");
        let mut position = String::new();
        if let Some(style) = &seg.style {
            for (on, tag) in [
                (style.bold, "b"),
                (style.italic, "i"),
                (style.underline, "u"),
            ] {
                if on {
                    text = format!("<{tag}>{text}</{tag}>");
                }
            }
            let n = usize::from(style.alignment.clamp(1, 9) - 1);
            let align = ["left", "center", "right"][n % 3];
            let line = ["95%,end", "50%,center", "5%,start"][n / 3];
            position = format!(" line:{line} align:{align}");
        }
        let _ = writeln!(
            out,
            "{} --> {}{position}\n{}\n",
            fmt_vtt_ts(seg.start_ms),
            fmt_vtt_ts(seg.end_ms),
            text
        );
    }
    out
}

fn render_lrc(transcript: &Transcript, opts: &ExportOptions) -> String {
    let mut out = String::new();
    let _ = writeln!(out, "[ti:{}]", transcript.title);
    let _ = writeln!(out, "[by:Speech-Translate v2]");
    for seg in &transcript.segments {
        let text = segment_display_text(transcript, seg, opts);
        if text.trim().is_empty() {
            continue;
        }
        if opts.max_words_per_line > 0 {
            for line in text.lines() {
                let _ = writeln!(out, "[{}]{}", fmt_lrc_ts(seg.start_ms), line);
            }
        } else {
            let _ = writeln!(
                out,
                "[{}]{}",
                fmt_lrc_ts(seg.start_ms),
                text.replace('\n', " / ")
            );
        }
    }
    out
}

fn render_ass(transcript: &Transcript, opts: &ExportOptions) -> String {
    render_ass_inner(transcript, opts, false)
}

/// Render an ASS script tuned for burning subtitles directly into a video with FFmpeg.
/// When `include_other_tracks` is true, every track in `transcript` (in canonical track order)
/// is emitted as its own ASS layer/style so simultaneous cues stack cleanly instead of overwriting.
pub fn export_burn_in_ass(
    transcript: &Transcript,
    opts: &ExportOptions,
    include_other_tracks: bool,
) -> String {
    let mut working = if let Some(max_c) = opts.max_chars_per_cue {
        let mut cloned = transcript.clone();
        cloned.segments = split_long_segments(&cloned.segments, max_c);
        if include_other_tracks {
            for track in &mut cloned.other_tracks {
                track.segments = split_long_segments(&track.segments, max_c);
            }
        }
        cloned
    } else {
        transcript.clone()
    };

    if opts.max_words_per_line > 0 {
        for seg in &mut working.segments {
            seg.text = wrap_words(&seg.text, opts.max_words_per_line);
            if let Some(tl) = &mut seg.translated_text {
                *tl = wrap_words(tl, opts.max_words_per_line);
            }
        }
        if include_other_tracks {
            for track in &mut working.other_tracks {
                for seg in &mut track.segments {
                    seg.text = wrap_words(&seg.text, opts.max_words_per_line);
                    if let Some(tl) = &mut seg.translated_text {
                        *tl = wrap_words(tl, opts.max_words_per_line);
                    }
                }
            }
        }
    }

    render_ass_inner(&working, opts, include_other_tracks)
}

fn ass_override_tags(c: &crate::transcript::CueStyle) -> String {
    let font: String = c
        .font
        .chars()
        .filter(|ch| !ch.is_control() && !matches!(ch, '{' | '}' | '\\'))
        .take(100)
        .collect();
    let bgr = (c.color & 0xffffff).swap_bytes() >> 8;
    let outline = (c.outline_color & 0xffffff).swap_bytes() >> 8;
    let shadow = (c.shadow_color & 0xffffff).swap_bytes() >> 8;
    format!(
        r"{{\fn{}\fs{}\an{}\1c&H{bgr:06X}&\3c&H{outline:06X}&\4c&H{shadow:06X}&\b{}\i{}\u{}\bord{}\shad{}}}",
        font.trim(),
        c.size.clamp(8, 240),
        c.alignment.clamp(1, 9),
        c.bold as u8,
        c.italic as u8,
        c.underline as u8,
        c.outline.min(16),
        c.shadow.min(16)
    )
}

fn render_ass_inner(
    transcript: &Transcript,
    opts: &ExportOptions,
    include_other_tracks: bool,
) -> String {
    let mut out = String::from(
        "[Script Info]\nScriptType: v4.00+\nPlayResX: 1920\nPlayResY: 1080\nScaledBorderAndShadow: yes\n\n\
         [V4+ Styles]\nFormat: Name, Fontname, Fontsize, PrimaryColour, SecondaryColour, OutlineColour, BackColour, Bold, Italic, Underline, StrikeOut, ScaleX, ScaleY, Spacing, Angle, BorderStyle, Outline, Shadow, Alignment, MarginL, MarginR, MarginV, Encoding\n\
         Style: Default,Segoe UI,48,&H00FFFFFF,&H000000FF,&H00000000,&H80000000,0,0,0,0,100,100,0,0,1,3,1,2,30,30,40,1\n",
    );
    for sp in &transcript.speakers {
        let bgr = hex_rgb_to_ass_bgr(&sp.color_hex);
        let _ = writeln!(
            out,
            "Style: {},Segoe UI,48,&H00{bgr},&H000000FF,&H00000000,&H80000000,0,0,0,0,100,100,0,0,1,3,1,2,30,30,40,1",
            sp.id
        );
    }
    if include_other_tracks {
        // Distinct neutral/accent styles so additional tracks stay visually distinguishable when burned in.
        const TRACK_COLORS_BGR: &[&str] = &["FFFFFF", "FAD5A7", "59BDF5", "B68EF4", "F8BD38"];
        for idx in 0..=transcript.other_tracks.len() {
            let bgr = TRACK_COLORS_BGR[idx % TRACK_COLORS_BGR.len()];
            let margin_v = 40 + (idx as u32) * 14;
            let _ = writeln!(
                out,
                "Style: Track{idx},Segoe UI,46,&H00{bgr},&H000000FF,&H00000000,&H80000000,0,0,0,0,100,100,0,0,1,3,1,2,30,30,{margin_v},1",
            );
        }
    }
    out.push_str("\n[Events]\nFormat: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text\n");

    let mut write_segments = |segments: &[Segment], track_style: Option<&str>| {
        for seg in segments {
            let style = seg
                .speaker_id
                .as_deref()
                .or(track_style)
                .unwrap_or("Default");
            let name = seg
                .speaker_id
                .as_deref()
                .map(|id| transcript.speaker_display_name(id))
                .unwrap_or_default();
            let mut text = segment_display_text(transcript, seg, opts).replace('\n', "\\N");
            if text.trim().is_empty() {
                continue;
            }
            if let Some(c) = &seg.style {
                text.insert_str(0, &ass_override_tags(c));
            }
            let _ = writeln!(
                out,
                "Dialogue: 0,{},{},{},{},0,0,0,,{}",
                fmt_ass_ts(seg.start_ms),
                fmt_ass_ts(seg.end_ms),
                style,
                name,
                text
            );
        }
    };

    if !include_other_tracks || transcript.other_tracks.is_empty() {
        write_segments(&transcript.segments, None);
    } else {
        let active = transcript.track_index();
        for pos in 0..=transcript.other_tracks.len() {
            let style_name = format!("Track{pos}");
            let segs = if pos == active {
                &transcript.segments
            } else {
                let i = pos.saturating_sub(usize::from(pos > active));
                &transcript.other_tracks[i].segments
            };
            write_segments(segs, Some(&style_name));
        }
    }
    out
}

fn render_txt(transcript: &Transcript, opts: &ExportOptions) -> String {
    transcript
        .segments
        .iter()
        .map(|seg| segment_display_text(transcript, seg, opts))
        .filter(|s| !s.trim().is_empty())
        .collect::<Vec<_>>()
        .join("\n")
}

fn render_delimited(transcript: &Transcript, _opts: &ExportOptions, sep: char) -> String {
    let mut out = format!("start_ms{sep}end_ms{sep}speaker{sep}text{sep}translated\n");
    for seg in &transcript.segments {
        let sp = transcript.segment_label(seg);
        let text = escape_delimited(seg.text.trim(), sep);
        let tl = escape_delimited(seg.translated_text.as_deref().unwrap_or("").trim(), sep);
        let _ = writeln!(
            out,
            "{}{sep}{}{sep}{}{sep}{}{sep}{}",
            seg.start_ms,
            seg.end_ms,
            escape_delimited(&sp, sep),
            text,
            tl
        );
    }
    out
}

fn escape_delimited(s: &str, sep: char) -> String {
    if s.contains(sep) || s.contains('"') || s.contains('\n') {
        format!("\"{}\"", s.replace('"', "\"\""))
    } else {
        s.to_string()
    }
}

pub fn fmt_srt_ts(ms: u64) -> String {
    let h = ms / 3_600_000;
    let m = (ms % 3_600_000) / 60_000;
    let s = (ms % 60_000) / 1000;
    let rem = ms % 1000;
    format!("{h:02}:{m:02}:{s:02},{rem:03}")
}

pub fn fmt_vtt_ts(ms: u64) -> String {
    fmt_srt_ts(ms).replace(',', ".")
}

pub fn fmt_lrc_ts(ms: u64) -> String {
    let m = ms / 60_000;
    let s = (ms % 60_000) / 1000;
    let cs = (ms % 1000) / 10;
    format!("{m:02}:{s:02}.{cs:02}")
}

pub fn fmt_ass_ts(ms: u64) -> String {
    let h = ms / 3_600_000;
    let m = (ms % 3_600_000) / 60_000;
    let s = (ms % 60_000) / 1000;
    let cs = (ms % 1000) / 10;
    format!("{h}:{m:02}:{s:02}.{cs:02}")
}

fn hex_rgb_to_ass_bgr(hex: &str) -> String {
    let clean = hex.trim_start_matches('#');
    if clean.len() == 6 {
        format!("{}{}{}", &clean[4..6], &clean[2..4], &clean[0..2])
    } else {
        "FFFFFF".into()
    }
}

/// Split segments exceeding `max_chars` proportionally across time.
pub fn split_long_segments(segments: &[Segment], max_chars: usize) -> Vec<Segment> {
    if max_chars < 10 {
        return segments.to_vec();
    }
    let mut out = Vec::with_capacity(segments.len());
    for seg in segments {
        if seg.text.chars().count() <= max_chars {
            out.push(seg.clone());
            continue;
        }
        let words: Vec<&str> = seg.text.split_whitespace().collect();
        let mut chunks: Vec<String> = Vec::new();
        let mut current = String::new();
        for w in words {
            if !current.is_empty() && current.chars().count() + 1 + w.chars().count() > max_chars {
                chunks.push(current);
                current = w.to_string();
            } else {
                if !current.is_empty() {
                    current.push(' ');
                }
                current.push_str(w);
            }
        }
        if !current.is_empty() {
            chunks.push(current);
        }
        let total_chars: usize = chunks
            .iter()
            .map(|c| c.chars().count())
            .sum::<usize>()
            .max(1);
        let dur = seg.duration_ms();
        let mut cursor = seg.start_ms;
        for (i, chunk) in chunks.iter().enumerate() {
            let share = (dur as f64 * (chunk.chars().count() as f64 / total_chars as f64)) as u64;
            let end = if i + 1 == chunks.len() {
                seg.end_ms
            } else {
                (cursor + share).min(seg.end_ms)
            };
            let mut sub = Segment::new(cursor, end, chunk.clone());
            sub.speaker_id = seg.speaker_id.clone();
            sub.confidence = seg.confidence;
            sub.style = seg.style.clone();
            out.push(sub);
            cursor = end;
        }
    }
    out
}

/// Parse an `.srt` file into a `Transcript` for the Subtitle Editor.
pub fn import_srt(raw: &str, title: impl Into<String>) -> Transcript {
    let mut t = Transcript::new(title, "auto");
    let normalized = raw.replace("\r\n", "\n");
    for block in normalized.split("\n\n") {
        let lines: Vec<&str> = block
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty())
            .collect();
        if lines.len() < 2 {
            continue;
        }
        let (ts_line, text_start) = if lines[0].contains("-->") {
            (lines[0], 1)
        } else if lines.len() >= 3 && lines[1].contains("-->") {
            (lines[1], 2)
        } else {
            continue;
        };
        if let Some((start_ms, end_ms)) = parse_ts_range(ts_line) {
            let text = lines[text_start..].join("\n");
            t.segments.push(Segment::new(start_ms, end_ms, text));
        }
    }
    t
}

/// Parse a `.vtt` file into a `Transcript` for the Subtitle Editor.
pub fn import_vtt(raw: &str, title: impl Into<String>) -> Transcript {
    let stripped = raw
        .trim_start_matches('\u{feff}')
        .trim_start_matches("WEBVTT");
    let mut tr = import_srt(stripped, title);
    let normalized = stripped.replace("\r\n", "\n");
    let timings = normalized.split("\n\n").filter_map(|block| {
        block
            .lines()
            .take(2)
            .find(|line| parse_ts_range(line).is_some())
    });
    for (seg, timing) in tr.segments.iter_mut().zip(timings) {
        let mut style = crate::transcript::CueStyle::default();
        let mut styled = false;
        for setting in timing.split_whitespace() {
            if let Some(align) = setting.strip_prefix("align:") {
                let row = if timing.contains("line:5%,start") {
                    6
                } else if timing.contains("line:50%,center") {
                    3
                } else {
                    0
                };
                style.alignment = row
                    + match align {
                        "left" | "start" => 1,
                        "right" | "end" => 3,
                        _ => 2,
                    };
                styled = true;
            }
        }
        for _ in 0..3 {
            for (tag, flag) in [
                ("b", &mut style.bold),
                ("i", &mut style.italic),
                ("u", &mut style.underline),
            ] {
                if let Some(inner) = seg
                    .text
                    .strip_prefix(&format!("<{tag}>"))
                    .and_then(|v| v.strip_suffix(&format!("</{tag}>")))
                {
                    seg.text = inner.to_owned();
                    *flag = true;
                    styled = true;
                }
            }
        }
        seg.text = seg
            .text
            .replace("&lt;", "<")
            .replace("&gt;", ">")
            .replace("&amp;", "&");
        seg.style = styled.then_some(style);
    }
    tr
}

fn parse_ts_range(line: &str) -> Option<(u64, u64)> {
    let mut parts = line.split("-->");
    let left = parse_ts(parts.next()?.trim())?;
    let right_token = parts.next()?.trim().split_whitespace().next()?;
    let right = parse_ts(right_token)?;
    Some((left, right))
}

fn parse_ts(token: &str) -> Option<u64> {
    let clean = token.replace(',', ".");
    let mut parts = clean.split(':');
    let a: u64 = parts.next()?.parse().ok()?;
    let b: u64 = parts.next()?.parse().ok()?;
    let (h, m, sec_str) = match parts.next() {
        Some(c) => (a, b, c),
        None => (0, a, clean.split(':').nth(1)?),
    };
    let mut sp = sec_str.split('.');
    let s: u64 = sp.next()?.parse().ok()?;
    let ms_str = sp.next().unwrap_or("0");
    let ms_padded = format!("{ms_str:0<3}");
    let ms: u64 = ms_padded[..3].parse().ok()?;
    Some(h * 3_600_000 + m * 60_000 + s * 1000 + ms)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn word_limit_keeps_manual_breaks_and_unmodified_project() {
        let mut tr = Transcript::new("Demo", "en");
        let mut seg = Segment::new(0, 1000, "one two three\nfour five");
        seg.translated_text = Some("uno dos tres".into());
        tr.segments.push(seg);
        let opts = ExportOptions {
            max_words_per_line: 2,
            bilingual: true,
            ..Default::default()
        };
        for fmt in [ExportFormat::Srt, ExportFormat::Vtt, ExportFormat::Txt] {
            let out = export_transcript(&tr, fmt, &opts).unwrap();
            assert!(out.contains("one two\nthree\nfour five\nuno dos\ntres"));
        }
        assert_eq!(tr.segments[0].text, "one two three\nfour five");
        assert_eq!(wrap_words("a  b\n c", 0), "a  b\n c");
        assert_eq!(wrap_words("一 二 三", 1), "一\n二\n三");
    }

    #[test]
    fn split_input_and_speaker_labels_follow_export_preference() {
        let mut t = Transcript::new("Demo", "en");
        let mut seg = Segment::new(0, 2500, "Hello");
        seg.input_source = Some(crate::AudioCaptureMode::Microphone);
        let mut opts = ExportOptions::default();
        assert_eq!(segment_display_text(&t, &seg, &opts), "[Mic] Hello");
        seg.speaker_id = Some("mic-1".to_owned());
        t.ensure_speaker("mic-1");
        t.rename_speaker("mic-1", "Alex");
        assert_eq!(segment_display_text(&t, &seg, &opts), "[Mic · Alex] Hello");
        opts.include_speaker_labels = false;
        assert_eq!(segment_display_text(&t, &seg, &opts), "Hello");
    }

    #[test]
    fn cue_style_survives_split_and_project_roundtrip() {
        let mut t = Transcript::new("Demo", "en");
        let mut seg = Segment::new(0, 2000, "One two");
        seg.style = Some(crate::transcript::CueStyle {
            alignment: 9,
            color: 0xfe9032,
            outline_color: 0x112233,
            shadow_color: 0xff00aa,
            bold: true,
            ..Default::default()
        });
        t.segments.push(seg);
        assert!(t.split_segment(0, 900));
        let opts = ExportOptions::default();
        let json = export_transcript(&t, ExportFormat::Json, &opts).unwrap();
        let restored = Transcript::from_json_compat(&json).unwrap();
        let vtt = export_transcript(&restored, ExportFormat::Vtt, &opts).unwrap();
        assert!(vtt.contains("line:5%,start align:right"));
        assert!(vtt.contains("<b>"));
        let imported = import_vtt(&vtt, "Demo");
        let style = imported.segments[0].style.as_ref().unwrap();
        assert!(style.bold);
        assert_eq!(style.alignment, 9);
        assert_eq!(imported.segments[0].text, restored.segments[0].text);
        let ass = export_transcript(&restored, ExportFormat::Ass, &opts).unwrap();
        assert_eq!(
            ass.matches(
                r"{\fnSegoe UI\fs48\an9\1c&H3290FE&\3c&H332211&\4c&HAA00FF&\b1\i0\u0\bord3\shad1}"
            )
            .count(),
            2
        );
        assert!(
            !export_transcript(&restored, ExportFormat::Srt, &opts)
                .unwrap()
                .contains(r"\fn")
        );
    }

    #[test]
    fn srt_vtt_lrc_roundtrip() {
        let mut t = Transcript::new("Demo", "en");
        t.ensure_speaker("SPEAKER_00");
        let mut seg = Segment::new(1_250, 4_500, "Hello world");
        seg.speaker_id = Some("SPEAKER_00".into());
        seg.translated_text = Some("Halo dunia".into());
        t.segments.push(seg);

        let opts = ExportOptions::default();
        let srt = export_transcript(&t, ExportFormat::Srt, &opts).unwrap();
        assert!(srt.contains("00:00:01,250 --> 00:00:04,500"));
        assert!(srt.contains("[Speaker 1] Hello world"));

        let lrc = export_transcript(&t, ExportFormat::Lrc, &opts).unwrap();
        assert!(lrc.contains("[00:01.25][Speaker 1] Hello world"));

        let parsed = import_srt(&srt, "Parsed");
        assert_eq!(parsed.segments.len(), 1);
        assert_eq!(parsed.segments[0].start_ms, 1_250);
    }

    #[test]
    fn burn_in_ass_includes_other_tracks_with_distinct_styles() {
        let mut t = Transcript::new("Multi", "en");
        let mut seg = Segment::new(0, 2000, "Primary line");
        seg.translated_text = Some("Baris utama".into());
        t.segments.push(seg);
        t.add_track(
            "Commentary".into(),
            vec![Segment::new(500, 2500, "Side note")],
        );
        t.activate_track(0);

        let opts = ExportOptions {
            bilingual: true,
            include_speaker_labels: false,
            ..Default::default()
        };
        let single = export_burn_in_ass(&t, &opts, false);
        assert!(single.contains("Primary line\\NBaris utama"));
        assert!(!single.contains("Side note"));

        let multi = export_burn_in_ass(&t, &opts, true);
        assert!(multi.contains("Style: Track0,"));
        assert!(multi.contains("Style: Track1,"));
        assert!(multi.contains("Primary line\\NBaris utama"));
        assert!(multi.contains("Side note"));
    }

    #[test]
    fn export_run_dir_shortens_names_deduplicates_and_unwraps_root() {
        assert_eq!(
            short_export_slug(
                "These two men claim to have been scammed after buying a vehicle (1080p)",
                DEFAULT_EXPORT_SLUG_LEN
            ),
            "These_two_men_claim_to_have_been"
        );
        assert_eq!(short_export_slug("   :::   ", 32), "export");
        assert_eq!(short_export_slug("CON", 32), "export_CON");
        assert_eq!(
            short_export_slug("日本語 テスト 動画", 32),
            "日本語_テスト_動画"
        );

        let root = std::env::temp_dir().join(format!("st-export-dir-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&root).unwrap();
        let first = export_run_dir_at(&root, "My Demo Video: Part 1", "20261230_094512");
        assert_eq!(
            first.file_name().unwrap().to_str().unwrap(),
            "My_Demo_Video_Part_1_20261230_094512"
        );
        std::fs::create_dir_all(&first).unwrap();
        let second = export_run_dir_at(&root, "My Demo Video: Part 1", "20261230_094512");
        assert_eq!(
            second.file_name().unwrap().to_str().unwrap(),
            "My_Demo_Video_Part_1_20261230_094512_2"
        );

        assert!(is_export_run_folder_name("My_Demo_20261230_094512"));
        assert!(is_export_run_folder_name("My_Demo_20261230_094512_2"));
        assert!(!is_export_run_folder_name("exports"));
        assert_eq!(
            export_base_dir_for_file(&first.join("My Demo Video.srt")).as_deref(),
            Some(root.as_path())
        );
        assert_eq!(
            export_base_dir_for_file(&second.join("My Demo Video.srt")).as_deref(),
            Some(root.as_path())
        );
        assert_eq!(
            export_base_dir_for_file(&root.join("flat_export.srt")).as_deref(),
            Some(root.as_path())
        );

        let _ = std::fs::remove_dir_all(&root);
    }
}

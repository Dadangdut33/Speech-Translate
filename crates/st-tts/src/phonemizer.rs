//! Hybrid IPA phonemizer for Kokoro-ONNX and Piper-TTS:
//! 1. Uses app-managed or system `espeak-ng` for high-accuracy IPA phonemization across 120+
//!    languages while preserving clause punctuation (`.` `,` `!` `?` `;` `:`) and honoring each
//!    model's exact `espeak.voice` code.
//! 2. Automatically falls back to a built-in pure-Rust IPA grapheme-to-phoneme engine
//!    (English, Dutch, German, French, Spanish, Italian, Portuguese, Indonesian, Japanese,
//!    Korean, Chinese, Cyrillic, Greek, and Devanagari) when `espeak-ng` is unavailable or
//!    for Japanese (`ja`) where `espeak-ng` lacks Kanji/OpenJTalk support.
mod european;
mod scripts;

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PhonemizerBackend {
    /// Prefer eSpeak NG when installed (managed or system), falling back to built-in Rust G2P.
    #[default]
    Auto,
    /// Require eSpeak NG (fails cleanly with setup hint if not installed).
    EspeakNg,
    /// Always use the built-in pure-Rust offline phonemizer.
    Builtin,
}

impl PhonemizerBackend {
    pub fn from_str_id(id: &str) -> Self {
        match id.trim().to_ascii_lowercase().as_str() {
            "espeak" | "espeak-ng" | "espeak_ng" => Self::EspeakNg,
            "builtin" | "rust" | "offline" => Self::Builtin,
            _ => Self::Auto,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::EspeakNg => "espeak",
            Self::Builtin => "builtin",
        }
    }
}

/// Configurable phonemizer routing options passed from TTS settings into Kokoro & Piper.
#[derive(Debug, Clone, Default)]
pub struct PhonemizerOptions {
    pub backend: PhonemizerBackend,
    /// Optional explicit/app-managed `espeak-ng` binary path.
    pub espeak_bin: Option<PathBuf>,
    /// Optional parent directory containing `espeak-ng-data/` (passed via `--path` and `ESPEAK_DATA_PATH`).
    pub espeak_data_parent: Option<PathBuf>,
    /// Use only the application runtime snapshot or explicit path when set.
    pub restrict_to_selected: bool,
}

/// Infer the parent folder containing `espeak-ng-data/` near `exe`.
pub fn infer_espeak_data_parent(exe: &Path) -> Option<PathBuf> {
    let parent = exe.parent()?;
    if parent.join("espeak-ng-data").is_dir() {
        return Some(parent.to_path_buf());
    }
    if let Some(grand) = parent.parent() {
        if grand.join("espeak-ng-data").is_dir() {
            return Some(grand.to_path_buf());
        }
        if grand.join("share").join("espeak-ng-data").is_dir() {
            return Some(grand.join("share"));
        }
    }
    None
}

/// Find a system-installed `espeak-ng` executable without spawning a subprocess.
pub fn find_system_espeak_ng() -> Option<(PathBuf, Option<PathBuf>)> {
    let exe_name = if cfg!(windows) {
        "espeak-ng.exe"
    } else {
        "espeak-ng"
    };
    if let Ok(path_var) = std::env::var("PATH") {
        for dir in std::env::split_paths(&path_var) {
            let cand = dir.join(exe_name);
            if cand.is_file() {
                let data = infer_espeak_data_parent(&cand);
                return Some((cand, data));
            }
        }
    }
    let extra_candidates: &[&str] = {
        #[cfg(target_os = "windows")]
        {
            &[
                r"C:\Program Files\eSpeak NG\espeak-ng.exe",
                r"C:\Program Files (x86)\eSpeak NG\espeak-ng.exe",
            ]
        }
        #[cfg(target_os = "macos")]
        {
            &["/opt/homebrew/bin/espeak-ng", "/usr/local/bin/espeak-ng"]
        }
        #[cfg(all(not(target_os = "windows"), not(target_os = "macos")))]
        {
            &["/usr/bin/espeak-ng", "/usr/local/bin/espeak-ng"]
        }
    };
    for raw in extra_candidates {
        let p = PathBuf::from(raw);
        if p.is_file() {
            let data = infer_espeak_data_parent(&p);
            return Some((p, data));
        }
    }
    None
}

/// Resolve the active `espeak-ng` binary and optional portable data directory for `opts`.
pub fn resolve_espeak_ng(opts: &PhonemizerOptions) -> Option<(PathBuf, Option<PathBuf>)> {
    if let Some(ref bin) = opts.espeak_bin
        && bin.is_file()
    {
        let data = opts
            .espeak_data_parent
            .clone()
            .filter(|d| d.is_dir())
            .or_else(|| infer_espeak_data_parent(bin));
        return Some((bin.clone(), data));
    }
    if opts.restrict_to_selected || opts.espeak_bin.is_some() {
        None
    } else {
        find_system_espeak_ng()
    }
}

pub fn espeak_ng_available() -> bool {
    find_system_espeak_ng().is_some()
}

pub fn espeak_ng_available_for(opts: &PhonemizerOptions) -> bool {
    resolve_espeak_ng(opts).is_some()
}

/// Normalize a language name or BCP-47 / eSpeak voice code into a valid `espeak-ng -v` voice.
/// Crucially, preserves ANY valid eSpeak language/dialect code (e.g. `nl`, `sv`, `da`, `nb`,
/// `fi`, `cs`, `sk`, `ro`, `hu`, `fa`, `ka`, `kk`, `lb`, `ne`, `sw`, `cy`, `is`, `es-419`,
/// `en-gb-x-rp`) instead of collapsing unknown languages to `"en-us"`.
pub fn normalize_espeak_voice(lang_hint: &str) -> String {
    let trimmed = lang_hint.trim();
    if trimmed.is_empty() {
        return "en-us".into();
    }
    let lower = trimmed.to_ascii_lowercase();
    if lower == "en-gb"
        || lower == "en_gb"
        || lower.contains("british")
        || lower.contains("(uk)")
        || lower.contains("english uk")
    {
        return "en-gb".into();
    }
    if lower == "en-us" || lower == "en_us" || lower == "en" || lower.contains("english") {
        return "en-us".into();
    }
    if lower == "ja"
        || lower == "jp"
        || lower.starts_with("ja-")
        || lower.starts_with("ja_")
        || lower.contains("japan")
    {
        return "ja".into();
    }
    if lower == "zh"
        || lower == "zh-cn"
        || lower == "zh_cn"
        || lower == "cmn"
        || lower.contains("chinese")
        || lower.contains("mandarin")
    {
        return "cmn".into();
    }
    if lower == "yue" || lower == "zh-hk" || lower == "zh_hk" || lower.contains("cantonese") {
        return "yue".into();
    }
    if lower == "fr" || lower == "fr-fr" || lower == "fr_fr" || lower.contains("french") {
        return "fr-fr".into();
    }
    if lower == "pt" || lower == "pt-br" || lower == "pt_br" || lower.contains("portuguese") {
        return "pt-br".into();
    }
    if lower == "pt-pt" || lower == "pt_pt" {
        return "pt".into();
    }
    if lower.contains("spanish") {
        return "es".into();
    }
    if lower.contains("german") {
        return "de".into();
    }
    if lower.contains("italian") {
        return "it".into();
    }
    if lower.contains("dutch") {
        return "nl".into();
    }
    if lower.contains("russian") {
        return "ru".into();
    }
    if lower.contains("ukrainian") {
        return "uk".into();
    }
    if lower.contains("indonesian") {
        return "id".into();
    }
    if lower.contains("hindi") {
        return "hi".into();
    }
    if lower.contains("korean") {
        return "ko".into();
    }
    if lower.contains("arabic") {
        return "ar".into();
    }
    if lower.contains("polish") {
        return "pl".into();
    }
    if lower.contains("turkish") {
        return "tr".into();
    }
    if lower.contains("vietnamese") {
        return "vi".into();
    }
    if lower.contains("greek") {
        return "el".into();
    }
    if lower.contains("swedish") {
        return "sv".into();
    }
    if lower.contains("norwegian") {
        return "nb".into();
    }
    if lower.contains("danish") {
        return "da".into();
    }
    if lower.contains("finnish") {
        return "fi".into();
    }
    if lower.contains("czech") {
        return "cs".into();
    }
    if lower.contains("romanian") {
        return "ro".into();
    }
    if lower.contains("hungarian") {
        return "hu".into();
    }
    if lower.contains("persian") || lower.contains("farsi") {
        return "fa".into();
    }
    if lower.contains("hebrew") {
        return "he".into();
    }
    if lower.contains("thai") {
        return "th".into();
    }
    if lower.contains("bengali") {
        return "bn".into();
    }
    if lower.contains("tamil") {
        return "ta".into();
    }
    if lower.contains("swahili") {
        return "sw".into();
    }

    // Preserve any valid BCP-47 / eSpeak voice code verbatim (e.g. `nl`, `sv`, `da`, `es-419`,
    // `en-gb-x-rp`, `de-de`, `pl`, `vi`, `fa`, `ka`, `kk`, `lb`, `ne`, `sr`, `sl`, `sk`, `cy`).
    let normalized = lower.replace('_', "-");
    if (2..=20).contains(&normalized.len())
        && normalized
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-')
        && normalized
            .bytes()
            .next()
            .is_some_and(|b| b.is_ascii_alphabetic())
    {
        // Strip redundant identical region suffix like `de-de` -> `de`, `nl-nl` -> `nl`
        // while keeping distinct dialect variants like `en-gb`, `en-us`, `fr-fr`, `pt-br`, `es-419`.
        if let Some((lang, reg)) = normalized.split_once('-')
            && lang == reg
            && !matches!(lang, "fr")
        {
            return lang.to_string();
        }
        return normalized;
    }

    "en-us".into()
}

/// Convert input text into standard eSpeak IPA (suitable for Piper-TTS).
pub fn text_to_ipa(text: &str, lang_hint: &str) -> String {
    text_to_ipa_with_options(text, lang_hint, &PhonemizerOptions::default())
}

/// Convert input text into standard eSpeak IPA with explicit phonemizer options.
pub fn text_to_ipa_with_options(text: &str, lang_hint: &str, opts: &PhonemizerOptions) -> String {
    text_to_raw_ipa_with_options(text, lang_hint, opts, false).replace('^', "")
}

/// Convert input text into Kokoro-82M v1.0 Misaki phoneme tokens (applies the official
/// `hexgrad/misaki` eSpeak-to-Misaki diphthong & affricate mapping).
pub fn text_to_kokoro_phonemes(text: &str, lang_hint: &str) -> String {
    text_to_kokoro_phonemes_with_options(text, lang_hint, &PhonemizerOptions::default())
}

/// Convert input text into Kokoro-82M v1.0 Misaki phoneme tokens with explicit phonemizer options.
pub fn text_to_kokoro_phonemes_with_options(
    text: &str,
    lang_hint: &str,
    opts: &PhonemizerOptions,
) -> String {
    let voice = normalize_espeak_voice(lang_hint);
    let raw = text_to_raw_ipa_with_options(text, lang_hint, opts, true);
    european::ipa_to_kokoro_misaki(&raw, &voice)
}

/// Split text into `(clause_text, trailing_punctuation)` pairs so `espeak-ng` preserves
/// `.`, `,`, `!`, `?`, `;`, `:`, `—`, `…` (which `espeak-ng --ipa` otherwise strips!).
fn split_clauses_preserving_punct(text: &str) -> Vec<(String, String)> {
    let mut clauses = Vec::new();
    let mut cur_text = String::new();
    let mut cur_punct = String::new();

    let flush = |ct: &mut String, cp: &mut String, out: &mut Vec<(String, String)>| {
        let t = ct.trim().to_string();
        let p = cp.clone();
        if !t.is_empty() || !p.is_empty() {
            out.push((t, p));
        }
        ct.clear();
        cp.clear();
    };

    let mut chars = text.chars().peekable();
    while let Some(ch) = chars.next() {
        if matches!(ch, '.' | ',' | ':')
            && cur_text.ends_with(char::is_numeric)
            && chars.peek().is_some_and(|c| c.is_numeric())
        {
            cur_text.push(ch);
            continue;
        }
        let mapped_punct = match ch {
            '.' | ',' | '!' | '?' | ';' | ':' | '—' | '…' => Some(ch),
            '。' | '．' => Some('.'),
            '、' | '，' => Some(','),
            '！' => Some('!'),
            '？' => Some('?'),
            '；' => Some(';'),
            '：' => Some(':'),
            _ => None,
        };
        if let Some(p) = mapped_punct {
            cur_punct.push(p);
        } else {
            if !cur_punct.is_empty() {
                flush(&mut cur_text, &mut cur_punct, &mut clauses);
            }
            if ch == '\n' || ch == '\r' {
                if !cur_text.ends_with(' ') {
                    cur_text.push(' ');
                }
            } else {
                cur_text.push(ch);
            }
        }
    }
    flush(&mut cur_text, &mut cur_punct, &mut clauses);
    clauses
}

fn text_to_raw_ipa_with_options(
    text: &str,
    lang_hint: &str,
    opts: &PhonemizerOptions,
    for_kokoro: bool,
) -> String {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    // Piper metadata carries an eSpeak voice, not a user language name.
    // Keep distinct identifiers such as pt (Portugal) and pt-br (Brazil).
    let voice = if !for_kokoro && lang_hint == "pt" {
        "pt".to_owned()
    } else {
        normalize_espeak_voice(lang_hint)
    };

    // Japanese (`ja`) and Kokoro Mandarin (`cmn`): `espeak-ng -v ja` mispronounces kana
    // (e.g. `こんにちは` -> `konnitɕiha`) and lacks Kanji G2P; Kokoro Mandarin expects
    // tonal arrows rather than eSpeak tone numbers. Use our dedicated script G2P in Auto mode.
    let prefer_builtin_for_script = voice == "ja"
        || scripts::has_japanese_kana(trimmed)
        || (for_kokoro && (voice == "cmn" || voice == "yue"));

    if opts.backend != PhonemizerBackend::Builtin
        && (!prefer_builtin_for_script || opts.backend == PhonemizerBackend::EspeakNg)
        && let Some((bin, data_parent)) = resolve_espeak_ng(opts)
        && let Some(ipa) =
            run_espeak_ng_preserving_punct(trimmed, &voice, &bin, data_parent.as_deref())
        && !ipa.trim().is_empty()
    {
        return ipa;
    }

    if opts.backend == PhonemizerBackend::EspeakNg {
        tracing::warn!(%voice, "eSpeak NG failed or is unavailable");
        return String::new();
    }

    fallback_g2p_to_ipa(trimmed, &voice)
}

fn run_espeak_ng_preserving_punct(
    text: &str,
    voice: &str,
    bin: &Path,
    data_parent: Option<&Path>,
) -> Option<String> {
    let clauses = split_clauses_preserving_punct(text);
    if clauses.is_empty() {
        return None;
    }
    let non_empty_indices: Vec<usize> = clauses
        .iter()
        .enumerate()
        .filter_map(|(i, (t, _))| (!t.is_empty()).then_some(i))
        .collect();
    if non_empty_indices.is_empty() {
        let punct_only: String = clauses.iter().map(|(_, p)| p.as_str()).collect();
        return Some(punct_only);
    }

    let stdin_payload: String = non_empty_indices
        .iter()
        .map(|&i| clauses[i].0.as_str())
        .collect::<Vec<_>>()
        .join("\n")
        + "\n";

    let raw = run_espeak_ng_raw(&stdin_payload, voice, bin, data_parent)?;
    let lines: Vec<&str> = raw
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect();

    if lines.len() == non_empty_indices.len() {
        let mut line_iter = lines.into_iter();
        let mut out = String::with_capacity(raw.len() + 16);
        for (i, (clause_text, punct)) in clauses.iter().enumerate() {
            if !clause_text.is_empty()
                && let Some(ipa_line) = line_iter.next()
            {
                if !out.is_empty() && !out.ends_with(' ') {
                    out.push(' ');
                }
                out.push_str(ipa_line);
            }
            if !punct.is_empty() {
                out.push_str(punct);
                if i + 1 < clauses.len() {
                    out.push(' ');
                }
            }
        }
        return Some(out.trim().to_string());
    }

    // Fallback if espeak wrapped a long clause onto multiple lines: join and keep final punct
    let mut joined = lines.join(" ");
    if let Some((_, last_p)) = clauses.last()
        && !last_p.is_empty()
    {
        joined.push_str(last_p);
    }
    Some(joined.trim().to_string())
}

fn run_espeak_ng_raw(
    stdin_text: &str,
    voice: &str,
    bin: &Path,
    data_parent: Option<&Path>,
) -> Option<String> {
    let mut cmd = Command::new(bin);
    // `--tie=^` preserves diphthong/affricate boundaries (`a^ɪ`, `t^ʃ`) matching misaki/piper.
    cmd.args(["-q", "--ipa", "--tie=^"]);
    if let Some(dir) = data_parent {
        cmd.arg(format!("--path={}", dir.display()));
        cmd.env("ESPEAK_DATA_PATH", dir);
    }
    // Without --stdin, eSpeak reads one clause per line. --stdin merges the lines.
    cmd.args(["-v", voice, "-b", "1"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    let mut child = cmd.spawn().ok()?;
    // Drain stdout while writing large texts to avoid a full pipe on either side.
    let mut stdin = child.stdin.take()?;
    let out = std::thread::scope(|scope| {
        let writer = scope.spawn(move || stdin.write_all(stdin_text.as_bytes()));
        let out = child.wait_with_output().ok()?;
        writer.join().ok()?.ok()?;
        Some(out)
    })?;
    if !out.status.success() {
        return None;
    }
    let raw = String::from_utf8_lossy(&out.stdout);
    Some(raw.replace(['\u{feff}', '\u{200d}'], ""))
}

/// Pure-Rust IPA grapheme-to-phoneme fallback when `espeak-ng` is not installed on the system.
fn fallback_g2p_to_ipa(text: &str, voice: &str) -> String {
    let text_has_kana = scripts::has_japanese_kana(text);
    let mut out = String::with_capacity(text.len() * 2);
    let mut latin_word = String::new();
    let mut non_latin_chunk = String::new();

    let flush_latin = |buf: &mut String, dest: &mut String| {
        if buf.is_empty() {
            return;
        }
        let lower = buf.to_lowercase();
        let ipa = european::word_to_ipa(&lower, voice);
        if !ipa.is_empty() {
            if !dest.is_empty() && !dest.ends_with(' ') {
                dest.push(' ');
            }
            dest.push_str(&ipa);
        }
        buf.clear();
    };

    let flush_non_latin = |buf: &mut String, dest: &mut String| {
        if buf.is_empty() {
            return;
        }
        let ipa = scripts::convert_non_latin_chunk(buf, voice, text_has_kana);
        if !ipa.is_empty() {
            if !dest.is_empty() && !dest.ends_with(' ') {
                dest.push(' ');
            }
            dest.push_str(&ipa);
        }
        buf.clear();
    };

    for ch in text.chars() {
        if scripts::is_non_latin_script(ch) {
            flush_latin(&mut latin_word, &mut out);
            non_latin_chunk.push(ch);
        } else if ch.is_alphabetic() || ch == '\'' {
            flush_non_latin(&mut non_latin_chunk, &mut out);
            latin_word.push(ch);
        } else if ch.is_ascii_digit() {
            flush_latin(&mut latin_word, &mut out);
            flush_non_latin(&mut non_latin_chunk, &mut out);
            let spoken = match ch {
                '0' => "zˈɪɹoʊ",
                '1' => "wˈʌn",
                '2' => "tˈuː",
                '3' => "θɹˈiː",
                '4' => "fˈɔːɹ",
                '5' => "fˈaɪv",
                '6' => "sˈɪks",
                '7' => "sˈɛvən",
                '8' => "ˈeɪt",
                '9' => "nˈaɪn",
                _ => "",
            };
            if !out.is_empty() && !out.ends_with(' ') {
                out.push(' ');
            }
            out.push_str(spoken);
        } else if let Some(punct) = scripts::normalize_fullwidth_punct(ch) {
            flush_latin(&mut latin_word, &mut out);
            if punct == 'ー' {
                non_latin_chunk.push('ー');
            } else {
                flush_non_latin(&mut non_latin_chunk, &mut out);
                if punct == ' ' {
                    if !out.is_empty() && !out.ends_with(' ') {
                        out.push(' ');
                    }
                } else {
                    out.push(punct);
                }
            }
        } else {
            flush_latin(&mut latin_word, &mut out);
            flush_non_latin(&mut non_latin_chunk, &mut out);
            match ch {
                '.' | ',' | '!' | '?' | ';' | ':' | '—' | '…' => out.push(ch),
                '-' | '/' => {
                    if !out.ends_with(' ') {
                        out.push(' ');
                    }
                }
                c if c.is_whitespace() && !out.is_empty() && !out.ends_with(' ') => {
                    out.push(' ');
                }
                _ => {}
            }
        }
    }
    flush_latin(&mut latin_word, &mut out);
    flush_non_latin(&mut non_latin_chunk, &mut out);
    out.trim().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalize_espeak_voice_preserves_all_world_language_codes() {
        assert_eq!(normalize_espeak_voice("en-us"), "en-us");
        assert_eq!(normalize_espeak_voice("en_GB"), "en-gb");
        assert_eq!(normalize_espeak_voice("uk"), "uk");
        assert_eq!(normalize_espeak_voice("nl"), "nl");
        assert_eq!(normalize_espeak_voice("nl_NL"), "nl");
        assert_eq!(normalize_espeak_voice("sv"), "sv");
        assert_eq!(normalize_espeak_voice("da"), "da");
        assert_eq!(normalize_espeak_voice("fi"), "fi");
        assert_eq!(normalize_espeak_voice("cs"), "cs");
        assert_eq!(normalize_espeak_voice("hu"), "hu");
        assert_eq!(normalize_espeak_voice("ro"), "ro");
        assert_eq!(normalize_espeak_voice("sw"), "sw");
        assert_eq!(normalize_espeak_voice("fa"), "fa");
        assert_eq!(normalize_espeak_voice("es-419"), "es-419");
        assert_eq!(normalize_espeak_voice("en-gb-x-rp"), "en-gb-x-rp");
    }

    #[test]
    fn strict_mode_honors_runtime_resolution_without_system_fallback() {
        let mut opts = PhonemizerOptions {
            backend: PhonemizerBackend::EspeakNg,
            restrict_to_selected: true,
            ..Default::default()
        };
        assert_eq!(resolve_espeak_ng(&opts), None);
        assert!(text_to_ipa_with_options("Hallo", "nl", &opts).is_empty());
        opts.backend = PhonemizerBackend::Auto;
        assert!(!text_to_ipa_with_options("Hallo", "nl", &opts).is_empty());
    }

    #[test]
    fn split_clauses_preserves_punctuation_boundaries() {
        let clauses = split_clauses_preserving_punct("Hello! This is nice, right? Yes.");
        assert_eq!(
            split_clauses_preserving_punct("3.14, 1,25 at 10:00.").len(),
            2
        );
        assert_eq!(clauses.len(), 4);
        assert_eq!(clauses[0], ("Hello".into(), "!".into()));
        assert_eq!(clauses[1], ("This is nice".into(), ",".into()));
        assert_eq!(clauses[2], ("right".into(), "?".into()));
        assert_eq!(clauses[3], ("Yes".into(), ".".into()));
    }

    #[test]
    fn fallback_g2p_produces_readable_ipa_and_kokoro_misaki_tokens() {
        let ipa = fallback_g2p_to_ipa("Hello! This is what my voice sounds like.", "en-us");
        assert!(ipa.contains("həˈloʊ"));
        assert!(ipa.contains("vɔɪs"));
        assert!(ipa.contains('!'));
        assert!(ipa.contains('.'));

        // Kokoro Misaki mapping converts English diphthongs to A/I/O/W/Y and strips US `ː`
        let kokoro = european::ipa_to_kokoro_misaki(&ipa, "en-us");
        assert!(kokoro.contains("həˈlO"), "got: {kokoro}");
        assert!(kokoro.contains("mI"), "got: {kokoro}");
        assert!(kokoro.contains("vYs"), "got: {kokoro}");
        assert!(kokoro.contains("sWndz"), "got: {kokoro}");
        assert!(kokoro.contains("lIk"), "got: {kokoro}");
    }

    #[test]
    fn fallback_g2p_handles_dutch_german_and_french_phonetics() {
        let nl = fallback_g2p_to_ipa("Hallo! Zo klinkt mijn stem. Hoe gaat het vandaag?", "nl");
        assert!(nl.contains("ɦˈɑloː"), "got: {nl}");
        assert!(nl.contains("mˈɛin"), "got: {nl}");
        assert!(nl.contains("ɣˈaːt"), "got: {nl}");
        assert!(nl.contains("vɑndˈaːx"), "got: {nl}");

        let de = fallback_g2p_to_ipa("Hallo! So klingt meine Stimme.", "de");
        assert!(de.contains("ʃtˈɪmə"), "got: {de}");

        let fr = fallback_g2p_to_ipa("Bonjour! Voici ma voix.", "fr-fr");
        assert!(fr.contains("bɔ̃ʒˈuʁ"), "got: {fr}");
        assert!(fr.contains("vwˈa"), "got: {fr}");
    }

    #[test]
    fn fallback_g2p_handles_japanese_chinese_korean_and_cyrillic() {
        let ja = fallback_g2p_to_ipa(
            "こんにちは。私の声はこのように聞こえます。いかがですか？",
            "ja",
        );
        assert!(ja.contains("koɴɲitɕiwa"), "got: {ja}");
        assert!(ja.contains("wataɕi"), "got: {ja}");
        assert!(ja.contains('?'), "got: {ja}");

        let zh = fallback_g2p_to_ipa("你好！这是我的声音。", "cmn");
        assert!(zh.contains("ni") && zh.contains("xaʊ"), "got: {zh}");

        let ko = fallback_g2p_to_ipa("안녕하세요.", "ko");
        assert!(ko.contains("an") && ko.contains("ha"), "got: {ko}");

        let ru = fallback_g2p_to_ipa("Здравствуйте!", "ru");
        assert!(ru.contains("zdr"), "got: {ru}");
    }
}

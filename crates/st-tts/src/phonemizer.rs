//! Hybrid IPA phonemizer for Kokoro-ONNX and Piper-TTS:
//! 1. Uses system `espeak-ng` (if available on PATH or standard OS install directories) for
//!    high-accuracy multi-language IPA phonemization across 100+ languages.
//! 2. Automatically falls back to a built-in pure-Rust IPA grapheme-to-phoneme engine
//!    (English, Dutch, German, French, Spanish, Italian, Portuguese, Indonesian, Japanese,
//!    Korean, Chinese, Cyrillic, Greek, and Devanagari) so local ONNX TTS works out of the box.
mod european;
mod scripts;

use std::io::Write;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::OnceLock;

static ESPEAK_BIN: OnceLock<Option<PathBuf>> = OnceLock::new();

pub fn espeak_ng_available() -> bool {
    find_espeak_ng().is_some()
}

fn find_espeak_ng() -> Option<&'static PathBuf> {
    ESPEAK_BIN
        .get_or_init(|| {
            let candidates: Vec<PathBuf> = {
                #[cfg(target_os = "windows")]
                {
                    vec![
                        PathBuf::from("espeak-ng.exe"),
                        PathBuf::from(r"C:\Program Files\eSpeak NG\espeak-ng.exe"),
                        PathBuf::from(r"C:\Program Files (x86)\eSpeak NG\espeak-ng.exe"),
                    ]
                }
                #[cfg(target_os = "macos")]
                {
                    vec![
                        PathBuf::from("espeak-ng"),
                        PathBuf::from("/opt/homebrew/bin/espeak-ng"),
                        PathBuf::from("/usr/local/bin/espeak-ng"),
                    ]
                }
                #[cfg(all(not(target_os = "windows"), not(target_os = "macos")))]
                {
                    vec![
                        PathBuf::from("espeak-ng"),
                        PathBuf::from("/usr/bin/espeak-ng"),
                        PathBuf::from("/usr/local/bin/espeak-ng"),
                    ]
                }
            };
            for bin in candidates {
                let mut cmd = Command::new(&bin);
                cmd.arg("--version")
                    .stdin(Stdio::null())
                    .stdout(Stdio::null())
                    .stderr(Stdio::null());
                #[cfg(windows)]
                {
                    use std::os::windows::process::CommandExt;
                    cmd.creation_flags(0x0800_0000);
                }
                if cmd.status().is_ok_and(|s| s.success()) {
                    return Some(bin);
                }
            }
            None
        })
        .as_ref()
}

/// Normalize a language tag (like `"English (US)"`, `"en_US"`, `"ja"`) into an `espeak-ng` voice.
pub fn normalize_espeak_voice(lang_hint: &str) -> &'static str {
    let lower = lang_hint.trim().to_ascii_lowercase();
    if lower == "en-gb"
        || lower == "en_gb"
        || lower.contains("british")
        || lower.contains("(uk)")
        || lower.contains("english uk")
    {
        "en-gb"
    } else if lower.starts_with("en") || lower.contains("english") {
        "en-us"
    } else if lower.starts_with("ja") || lower.contains("japan") {
        "ja"
    } else if lower.starts_with("zh") || lower.contains("chinese") || lower.contains("mandarin") {
        "cmn"
    } else if lower.starts_with("es") || lower.contains("spanish") {
        "es"
    } else if lower.starts_with("fr") || lower.contains("french") {
        "fr-fr"
    } else if lower.starts_with("de") || lower.contains("german") {
        "de"
    } else if lower.starts_with("it") || lower.contains("italian") {
        "it"
    } else if lower.starts_with("pt") || lower.contains("portuguese") {
        "pt-br"
    } else if lower.starts_with("nl") || lower.contains("dutch") {
        "nl"
    } else if lower.starts_with("ru") || lower.contains("russian") {
        "ru"
    } else if lower.starts_with("uk") || lower.contains("ukrainian") {
        "uk"
    } else if lower.starts_with("id") || lower.contains("indonesian") {
        "id"
    } else if lower.starts_with("hi") || lower.contains("hindi") {
        "hi"
    } else if lower.starts_with("ko") || lower.contains("korean") {
        "ko"
    } else if lower.starts_with("ar") || lower.contains("arabic") {
        "ar"
    } else if lower.starts_with("pl") || lower.contains("polish") {
        "pl"
    } else if lower.starts_with("tr") || lower.contains("turkish") {
        "tr"
    } else if lower.starts_with("vi") || lower.contains("vietnamese") {
        "vi"
    } else if lower.starts_with("el") || lower.contains("greek") {
        "el"
    } else {
        "en-us"
    }
}

/// Convert input text into standard eSpeak IPA (suitable for Piper-TTS).
pub fn text_to_ipa(text: &str, lang_hint: &str) -> String {
    text_to_raw_ipa(text, lang_hint).replace('^', "")
}

/// Convert input text into Kokoro-82M v1.0 Misaki phoneme tokens (applies the official
/// `hexgrad/misaki` eSpeak-to-Misaki diphthong & affricate mapping).
pub fn text_to_kokoro_phonemes(text: &str, lang_hint: &str) -> String {
    let voice = normalize_espeak_voice(lang_hint);
    let raw = text_to_raw_ipa(text, lang_hint);
    european::ipa_to_kokoro_misaki(&raw, voice)
}

fn text_to_raw_ipa(text: &str, lang_hint: &str) -> String {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    let voice = normalize_espeak_voice(lang_hint);
    if let Some(ipa) = run_espeak_ng(trimmed, voice)
        && !ipa.trim().is_empty()
    {
        return ipa;
    }
    fallback_g2p_to_ipa(trimmed, voice)
}

fn run_espeak_ng(text: &str, voice: &str) -> Option<String> {
    let bin = find_espeak_ng()?;
    let mut cmd = Command::new(bin);
    // `--tie=^` preserves diphthong/affricate boundaries (e.g. `a^ɪ`, `t^ʃ`) matching misaki/piper.
    cmd.args(["-q", "--ipa", "--tie=^", "-v", voice, "--stdin"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    let mut child = cmd.spawn().ok()?;
    if let Some(mut stdin) = child.stdin.take() {
        let _ = stdin.write_all(text.as_bytes());
    }
    let out = child.wait_with_output().ok()?;
    if !out.status.success() {
        return None;
    }
    let raw = String::from_utf8_lossy(&out.stdout);
    let cleaned = raw
        .replace(['\u{feff}', '\u{200d}'], "")
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect::<Vec<_>>()
        .join(" ");
    Some(cleaned)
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

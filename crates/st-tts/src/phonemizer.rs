//! Hybrid IPA phonemizer for Kokoro-ONNX and Piper-TTS:
//! 1. Uses system `espeak-ng` (if available on PATH or standard OS install directories) for
//!    high-accuracy multi-language IPA phonemization across 40+ languages.
//! 2. Automatically falls back to a built-in pure-Rust IPA grapheme-to-phoneme engine so
//!    local ONNX TTS works out of the box with zero external binary installs.
use std::io::Write;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::OnceLock;

static ESPEAK_BIN: OnceLock<Option<PathBuf>> = OnceLock::new();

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
    if lower.contains("uk") || lower == "en-gb" || lower == "en_gb" {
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
    } else {
        "en-us"
    }
}

/// Convert input text into an IPA phoneme string suitable for Kokoro-ONNX or Piper-TTS.
pub fn text_to_ipa(text: &str, lang_hint: &str) -> String {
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
    cmd.args(["-q", "--ipa=3", "-v", voice, "--stdin"])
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
    // espeak-ng uses `_` as a phoneme separator with `--ipa=3` and emits `\r\n` between clauses.
    let cleaned = raw
        .replace(['\u{feff}', '\u{200d}', '_'], "")
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect::<Vec<_>>()
        .join(" ");
    Some(cleaned)
}

/// Pure-Rust IPA grapheme-to-phoneme fallback when `espeak-ng` is not installed on the system.
fn fallback_g2p_to_ipa(text: &str, voice: &str) -> String {
    let english = voice.starts_with("en");
    let mut out = String::with_capacity(text.len() * 2);
    let mut word = String::new();

    let flush_word = |buf: &mut String, dest: &mut String| {
        if buf.is_empty() {
            return;
        }
        let lower = buf.to_ascii_lowercase();
        if english {
            dest.push_str(&english_word_to_ipa(&lower));
        } else {
            dest.push_str(&latin_word_to_ipa(&lower, voice));
        }
        buf.clear();
    };

    for ch in text.chars() {
        if ch.is_alphabetic() || ch == '\'' {
            word.push(ch);
        } else if ch.is_ascii_digit() {
            flush_word(&mut word, &mut out);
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
        } else {
            flush_word(&mut word, &mut out);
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
    flush_word(&mut word, &mut out);
    out.trim().to_string()
}

fn english_word_to_ipa(word: &str) -> String {
    if let Some(known) = ENGLISH_LEXICON
        .iter()
        .find_map(|&(w, ipa)| (w == word).then_some(ipa))
    {
        return known.to_string();
    }
    let chars: Vec<char> = word.chars().filter(|&c| c != '\'').collect();
    if chars.is_empty() {
        return String::new();
    }
    let mut out = String::with_capacity(chars.len() * 2);
    let mut i = 0usize;
    let n = chars.len();
    while i < n {
        let rest: String = chars[i..].iter().collect();
        if rest == "tion" || rest == "sion" {
            out.push_str("ʃən");
            break;
        }
        if rest == "ing" && i > 0 {
            out.push_str("ɪŋ");
            break;
        }
        if rest == "ight" {
            out.push_str("aɪt");
            break;
        }
        if rest == "ough" {
            out.push_str("oʊ");
            break;
        }
        if i + 1 < n {
            let pair = (chars[i], chars[i + 1]);
            let matched = match pair {
                ('t', 'h') => Some("ð"),
                ('s', 'h') => Some("ʃ"),
                ('c', 'h') => Some("ʧ"),
                ('p', 'h') => Some("f"),
                ('w', 'h') => Some("w"),
                ('n', 'g') => Some("ŋ"),
                ('c', 'k') => Some("k"),
                ('q', 'u') => Some("kw"),
                ('e', 'e') | ('e', 'a') => Some("iː"),
                ('o', 'o') => Some("uː"),
                ('o', 'u') | ('o', 'w') => Some("aʊ"),
                ('a', 'i') | ('a', 'y') => Some("eɪ"),
                ('o', 'i') | ('o', 'y') => Some("ɔɪ"),
                ('a', 'u') | ('a', 'w') => Some("ɔː"),
                ('a', 'r') => Some("ɑːɹ"),
                ('o', 'r') => Some("ɔːɹ"),
                ('e', 'r') | ('i', 'r') | ('u', 'r') => Some("ɜːɹ"),
                _ => None,
            };
            if let Some(sym) = matched {
                out.push_str(sym);
                i += 2;
                continue;
            }
        }
        let ch = chars[i];
        // Silent trailing 'e' on multi-letter English words (e.g. "voice", "translate", "like")
        if ch == 'e' && i + 1 == n && n > 2 {
            i += 1;
            continue;
        }
        let next = chars.get(i + 1).copied();
        let sym = match ch {
            'a' => {
                if i + 2 == n && chars[n - 1] == 'e' {
                    "eɪ"
                } else {
                    "æ"
                }
            }
            'b' => "b",
            'c' => match next {
                Some('e' | 'i' | 'y') => "s",
                _ => "k",
            },
            'd' => "d",
            'e' => "ɛ",
            'f' => "f",
            'g' => match next {
                Some('e' | 'i' | 'y') => "ʤ",
                _ => "ɡ",
            },
            'h' => "h",
            'i' => {
                if i + 2 == n && chars[n - 1] == 'e' {
                    "aɪ"
                } else {
                    "ɪ"
                }
            }
            'j' => "ʤ",
            'k' => "k",
            'l' => "l",
            'm' => "m",
            'n' => "n",
            'o' => {
                if i + 2 == n && chars[n - 1] == 'e' {
                    "oʊ"
                } else {
                    "ɑ"
                }
            }
            'p' => "p",
            'q' => "k",
            'r' => "ɹ",
            's' => "s",
            't' => "t",
            'u' => {
                if i + 2 == n && chars[n - 1] == 'e' {
                    "juː"
                } else {
                    "ʌ"
                }
            }
            'v' => "v",
            'w' => "w",
            'x' => "ks",
            'y' => {
                if i == 0 {
                    "j"
                } else {
                    "i"
                }
            }
            'z' => "z",
            _ => "",
        };
        out.push_str(sym);
        i += 1;
    }
    out
}

fn latin_word_to_ipa(word: &str, voice: &str) -> String {
    let mut out = String::with_capacity(word.len() * 2);
    let chars: Vec<char> = word.chars().collect();
    let mut i = 0usize;
    while i < chars.len() {
        let c = chars[i];
        let next = chars.get(i + 1).copied();
        if let Some(n) = next {
            let digraph = match (c, n) {
                ('c', 'h') if voice.starts_with("fr") => Some("ʃ"),
                ('c', 'h') if voice.starts_with("de") => Some("x"),
                ('c', 'h') => Some("ʧ"),
                ('s', 'h') => Some("ʃ"),
                ('l', 'l') if voice.starts_with("es") => Some("ʝ"),
                ('n', 'y') | ('g', 'n') => Some("ɲ"),
                ('n', 'g') => Some("ŋ"),
                ('q', 'u') => Some("k"),
                _ => None,
            };
            if let Some(sym) = digraph {
                out.push_str(sym);
                i += 2;
                continue;
            }
        }
        let sym = match c {
            'a' | 'á' | 'à' | 'â' | 'ä' => "a",
            'e' | 'é' | 'è' | 'ê' | 'ë' => "e",
            'i' | 'í' | 'ì' | 'î' | 'ï' => "i",
            'o' | 'ó' | 'ò' | 'ô' | 'ö' => "o",
            'u' | 'ú' | 'ù' | 'û' | 'ü' => "u",
            'ñ' => "ɲ",
            'ç' => "s",
            'ß' => "s",
            'b' => "b",
            'c' => match next {
                Some('e' | 'i') => "s",
                _ => "k",
            },
            'd' => "d",
            'f' => "f",
            'g' => "ɡ",
            'h' => {
                if voice.starts_with("es") || voice.starts_with("fr") || voice.starts_with("it") {
                    ""
                } else {
                    "h"
                }
            }
            'j' => {
                if voice.starts_with("es") {
                    "x"
                } else if voice.starts_with("fr") || voice.starts_with("pt") {
                    "ʒ"
                } else {
                    "j"
                }
            }
            'k' => "k",
            'l' => "l",
            'm' => "m",
            'n' => "n",
            'p' => "p",
            'q' => "k",
            'r' => "ɾ",
            's' => "s",
            't' => "t",
            'v' => "v",
            'w' => "w",
            'x' => "ks",
            'y' => "j",
            'z' => "z",
            _ => "",
        };
        out.push_str(sym);
        i += 1;
    }
    out
}

const ENGLISH_LEXICON: &[(&str, &str)] = &[
    ("a", "ə"),
    ("about", "əˈbaʊt"),
    ("all", "ɔːl"),
    ("am", "æm"),
    ("an", "æn"),
    ("and", "ænd"),
    ("any", "ˈɛni"),
    ("are", "ɑːɹ"),
    ("as", "æz"),
    ("at", "æt"),
    ("audio", "ˈɔːdioʊ"),
    ("be", "biː"),
    ("been", "bɪn"),
    ("but", "bʌt"),
    ("by", "baɪ"),
    ("can", "kæn"),
    ("check", "ʧɛk"),
    ("clear", "klɪɹ"),
    ("come", "kʌm"),
    ("could", "kʊd"),
    ("day", "deɪ"),
    ("do", "duː"),
    ("does", "dʌz"),
    ("doing", "ˈduːɪŋ"),
    ("done", "dʌn"),
    ("down", "daʊn"),
    ("english", "ˈɪŋɡlɪʃ"),
    ("example", "ɪɡˈzæmpəl"),
    ("fast", "fæst"),
    ("for", "fɔːɹ"),
    ("from", "fɹʌm"),
    ("get", "ɡɛt"),
    ("give", "ɡɪv"),
    ("go", "ɡoʊ"),
    ("good", "ɡʊd"),
    ("great", "ɡɹeɪt"),
    ("has", "hæz"),
    ("have", "hæv"),
    ("he", "hiː"),
    ("hear", "hɪɹ"),
    ("hello", "həˈloʊ"),
    ("her", "hɜːɹ"),
    ("here", "hɪɹ"),
    ("hi", "haɪ"),
    ("him", "hɪm"),
    ("his", "hɪz"),
    ("how", "haʊ"),
    ("i", "aɪ"),
    ("i'm", "aɪm"),
    ("if", "ɪf"),
    ("in", "ɪn"),
    ("into", "ˈɪntuː"),
    ("is", "ɪz"),
    ("it", "ɪt"),
    ("it's", "ɪts"),
    ("just", "ʤʌst"),
    ("know", "noʊ"),
    ("language", "ˈlæŋɡwɪʤ"),
    ("like", "laɪk"),
    ("listen", "ˈlɪsən"),
    ("live", "laɪv"),
    ("local", "ˈloʊkəl"),
    ("look", "lʊk"),
    ("make", "meɪk"),
    ("me", "miː"),
    ("model", "ˈmɑːdəl"),
    ("more", "mɔːɹ"),
    ("my", "maɪ"),
    ("name", "neɪm"),
    ("new", "nuː"),
    ("nice", "naɪs"),
    ("no", "noʊ"),
    ("not", "nɑːt"),
    ("now", "naʊ"),
    ("of", "ʌv"),
    ("ok", "oʊˈkeɪ"),
    ("okay", "oʊˈkeɪ"),
    ("on", "ɑːn"),
    ("one", "wʌn"),
    ("only", "ˈoʊnli"),
    ("or", "ɔːɹ"),
    ("other", "ˈʌðɚ"),
    ("our", "aʊɚ"),
    ("out", "aʊt"),
    ("over", "ˈoʊvɚ"),
    ("people", "ˈpiːpəl"),
    ("please", "pliːz"),
    ("preview", "ˈpɹiːvjuː"),
    ("ready", "ˈɹɛdi"),
    ("real", "ɹiːl"),
    ("right", "ɹaɪt"),
    ("say", "seɪ"),
    ("see", "siː"),
    ("sentence", "ˈsɛntəns"),
    ("she", "ʃiː"),
    ("should", "ʃʊd"),
    ("so", "soʊ"),
    ("some", "sʌm"),
    ("sound", "saʊnd"),
    ("sounds", "saʊndz"),
    ("speak", "spiːk"),
    ("speech", "spiːʧ"),
    ("speed", "spiːd"),
    ("subtitle", "ˈsʌbtaɪtəl"),
    ("subtitles", "ˈsʌbtaɪtəlz"),
    ("take", "teɪk"),
    ("test", "tɛst"),
    ("testing", "ˈtɛstɪŋ"),
    ("text", "tɛkst"),
    ("than", "ðæn"),
    ("thank", "θæŋk"),
    ("thanks", "θæŋks"),
    ("that", "ðæt"),
    ("the", "ðə"),
    ("their", "ðɛɹ"),
    ("them", "ðɛm"),
    ("then", "ðɛn"),
    ("there", "ðɛɹ"),
    ("these", "ðiːz"),
    ("they", "ðeɪ"),
    ("thing", "θɪŋ"),
    ("think", "θɪŋk"),
    ("this", "ðɪs"),
    ("those", "ðoʊz"),
    ("time", "taɪm"),
    ("to", "tuː"),
    ("today", "təˈdeɪ"),
    ("translate", "tɹænzˈleɪt"),
    ("translation", "tɹænzˈleɪʃən"),
    ("try", "tɹaɪ"),
    ("two", "tuː"),
    ("up", "ʌp"),
    ("us", "ʌs"),
    ("use", "juːz"),
    ("very", "ˈvɛɹi"),
    ("voice", "vɔɪs"),
    ("want", "wɑːnt"),
    ("was", "wʌz"),
    ("way", "weɪ"),
    ("we", "wiː"),
    ("welcome", "ˈwɛlkəm"),
    ("well", "wɛl"),
    ("were", "wɜːɹ"),
    ("what", "wʌt"),
    ("when", "wɛn"),
    ("where", "wɛɹ"),
    ("which", "wɪʧ"),
    ("who", "huː"),
    ("why", "waɪ"),
    ("will", "wɪl"),
    ("with", "wɪð"),
    ("word", "wɜːɹd"),
    ("words", "wɜːɹdz"),
    ("work", "wɜːɹk"),
    ("working", "ˈwɜːɹkɪŋ"),
    ("world", "wɜːɹld"),
    ("would", "wʊd"),
    ("yes", "jɛs"),
    ("you", "juː"),
    ("you're", "jʊɹ"),
    ("your", "jʊɹ"),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fallback_g2p_produces_readable_ipa() {
        let ipa = fallback_g2p_to_ipa("Hello! This is what my voice sounds like.", "en-us");
        assert!(ipa.contains("həˈloʊ"));
        assert!(ipa.contains("vɔɪs"));
        assert!(ipa.contains('!'));
        assert!(ipa.contains('.'));
    }
}

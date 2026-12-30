//! Language-aware pure-Rust grapheme-to-phoneme (G2P) rules for European & Latin-script
//! languages (English, Dutch, German, French, Spanish, Italian, Portuguese, Indonesian)
//! used when system `espeak-ng` is not installed.

pub(super) fn word_to_ipa(word: &str, voice: &str) -> String {
    if voice.starts_with("en") {
        english_word_to_ipa(word)
    } else if voice.starts_with("nl") {
        dutch_word_to_ipa(word)
    } else if voice.starts_with("de") {
        german_word_to_ipa(word)
    } else if voice.starts_with("fr") {
        french_word_to_ipa(word)
    } else {
        romance_or_other_word_to_ipa(word, voice)
    }
}

/// Convert standard eSpeak-style IPA into the official Kokoro-82M v1.0 Misaki phoneme
/// alphabet (`hexgrad/misaki/misaki/espeak.py`). Without this mapping, English diphthongs
/// (`aɪ`, `aʊ`, `eɪ`, `oʊ`, `ɔɪ`), syllabic consonants, and affricates are mispronounced.
pub(super) fn ipa_to_kokoro_misaki(ipa: &str, voice: &str) -> String {
    let mut ps = ipa.to_string();
    let is_en = voice.starts_with("en");
    let is_gb = voice.eq_ignore_ascii_case("en-gb");

    // Normalize French/Portuguese precomposed nasal vowels into vowel + U+0303 (Kokoro token 17)
    // before English-specific stripping.
    if !is_en {
        for &(pre, nfd) in &[
            ("ã", "a\u{0303}"),
            ("õ", "o\u{0303}"),
            ("ẽ", "e\u{0303}"),
            ("ĩ", "i\u{0303}"),
            ("ũ", "u\u{0303}"),
        ] {
            if ps.contains(pre) {
                ps = ps.replace(pre, nfd);
            }
        }
    }

    // Longest-first diphthongs & affricates (handles both espeak `--tie=^` and untied IPA).
    const SHARED_E2M: &[(&str, &str)] = &[
        ("ʔˌn\u{0329}", "tᵊn"),
        ("ʔn\u{0329}", "tᵊn"),
        ("ʔn", "tᵊn"),
        ("a^ɪ", "I"),
        ("aɪ", "I"),
        ("a^ʊ", "W"),
        ("aʊ", "W"),
        ("e^ɪ", "A"),
        ("eɪ", "A"),
        ("ɔ^ɪ", "Y"),
        ("ɔɪ", "Y"),
        ("d^ʒ", "ʤ"),
        ("dʒ", "ʤ"),
        ("t^ʃ", "ʧ"),
        ("tʃ", "ʧ"),
        ("t^s", "ʦ"),
        ("d^z", "ʣ"),
        ("ə^l", "ᵊl"),
    ];
    for &(old, new) in SHARED_E2M {
        if ps.contains(old) {
            ps = ps.replace(old, new);
        }
    }

    if is_en {
        if is_gb {
            ps = ps
                .replace("e^ə", "ɛː")
                .replace("eə", "ɛː")
                .replace("iə", "ɪə")
                .replace("ə^ʊ", "Q")
                .replace("əʊ", "Q")
                .replace("o^ʊ", "Q")
                .replace("oʊ", "Q");
        } else {
            ps = ps
                .replace("o^ʊ", "O")
                .replace("oʊ", "O")
                .replace("ə^ʊ", "O")
                .replace("əʊ", "O")
                .replace("ɜː^ɹ", "ɜɹ")
                .replace("ɜːɹ", "ɜɹ")
                .replace("ɜː", "ɜɹ")
                .replace("ɑː^ɹ", "ɑɹ")
                .replace("ɔː^ɹ", "ɔɹ")
                .replace("ɪə", "iə");
        }
        // Official hexgrad/misaki `FROM_ESPEAKS` English cleanup
        for &(old, new) in &[
            ("ʲO", "jO"),
            ("ʲQ", "jQ"),
            ("ʲo", "jo"),
            ("ʲə", "jə"),
            ("ʲ", ""),
            ("ɚ", "əɹ"),
            ("r", "ɹ"),
            ("ɐ", "ə"),
            ("ɬ", "l"),
            ("x", "k"),
            ("ç", "k"),
            ("\u{0303}", ""),
        ] {
            if ps.contains(old) {
                ps = ps.replace(old, new);
            }
        }
        // Syllabic consonant diacritic `(\S)\u{0329}` -> `ᵊ\1` (matches misaki `from_espeak`)
        if ps.contains('\u{0329}') {
            let mut rebuilt = String::with_capacity(ps.len() + 8);
            let chars: Vec<char> = ps.chars().collect();
            let mut idx = 0;
            while idx < chars.len() {
                if idx + 1 < chars.len()
                    && chars[idx + 1] == '\u{0329}'
                    && !chars[idx].is_whitespace()
                {
                    rebuilt.push('ᵊ');
                    rebuilt.push(chars[idx]);
                    idx += 2;
                } else if chars[idx] == '\u{0329}' {
                    idx += 1;
                } else {
                    rebuilt.push(chars[idx]);
                    idx += 1;
                }
            }
            ps = rebuilt;
        }
        // Standalone `e` in English eSpeak output maps to Misaki `A`
        ps = ps.replace('e', "A");
        if !is_gb {
            ps = ps.replace('ː', "").replace('ɾ', "T").replace('ʔ', "t");
        }
        ps = ps.replace('-', "");
    } else {
        // Non-English Kokoro languages (French, Spanish, Italian, Portuguese, Hindi, Chinese, Japanese)
        ps = ps
            .replace("o^ʊ", "O")
            .replace("ə^ʊ", "Q")
            .replace("s^s", "S")
            .replace('-', "");
    }

    ps.replace('^', "")
}

/// Dutch (`nl`) G2P rules with high-frequency lexicon, vowel digraphs (`ij/ei`, `ui`, `eu`,
/// `oe`, `ie`, `ou/au`, `aa/ee/oo/uu`), guttural `g/ch/sch`, and final-obstruent devoicing.
fn dutch_word_to_ipa(word: &str) -> String {
    if let Some(known) = DUTCH_LEXICON
        .iter()
        .find_map(|&(w, ipa)| (w == word).then_some(ipa))
    {
        return known.to_string();
    }
    let chars: Vec<char> = word.chars().filter(|&c| c != '\'').collect();
    let n = chars.len();
    if n == 0 {
        return String::new();
    }
    let mut out = String::with_capacity(n * 2);
    let mut i = 0usize;
    let is_vowel = |c: char| matches!(c, 'a' | 'e' | 'i' | 'o' | 'u' | 'y' | 'é' | 'ë' | 'ï');

    while i < n {
        // Trigraphs
        if i + 2 < n {
            let tri = (chars[i], chars[i + 1], chars[i + 2]);
            let matched = match tri {
                ('s', 'c', 'h') => Some("sx"),
                ('a', 'a', 'i') => Some("aːj"),
                ('o', 'o', 'i') => Some("oːj"),
                ('o', 'e', 'i') => Some("uj"),
                ('e', 'e', 'u') => Some("eːw"),
                ('i', 'e', 'u') => Some("iw"),
                _ => None,
            };
            if let Some(sym) = matched {
                out.push_str(sym);
                i += 3;
                continue;
            }
        }
        // Digraphs
        if i + 1 < n {
            let pair = (chars[i], chars[i + 1]);
            let matched = match pair {
                ('i', 'j') | ('e', 'i') => Some("ɛi"),
                ('u', 'i') => Some("œy"),
                ('e', 'u') => Some("øː"),
                ('o', 'e') => Some("u"),
                ('i', 'e') => Some("i"),
                ('o', 'u') | ('a', 'u') => Some("ʌu"),
                ('a', 'a') => Some("aː"),
                ('e', 'e') => Some("eː"),
                ('o', 'o') => Some("oː"),
                ('u', 'u') => Some("yː"),
                ('c', 'h') => Some("x"),
                ('n', 'g') => Some("ŋ"),
                ('n', 'k') => Some("ŋk"),
                ('s', 'j') => Some("ʃ"),
                ('t', 'j') => Some("tj"),
                ('q', 'u') => Some("kʋ"),
                ('p', 'h') => Some("f"),
                // Geminate consonants simplify in Dutch
                (a, b) if a == b && !is_vowel(a) => {
                    i += 1;
                    continue;
                }
                _ => None,
            };
            if let Some(sym) = matched {
                out.push_str(sym);
                i += 2;
                continue;
            }
        }

        let ch = chars[i];
        let at_end = i + 1 == n;
        let next = chars.get(i + 1).copied();
        let next2 = chars.get(i + 2).copied();
        // Open syllable heuristic: single consonant followed by another vowel -> long vowel
        let open_syl = next.is_some_and(|c| !is_vowel(c)) && next2.is_some_and(is_vowel);

        let sym = match ch {
            'a' => {
                if open_syl || at_end {
                    "aː"
                } else {
                    "ɑ"
                }
            }
            'e' => {
                if at_end && n > 2 {
                    "ə"
                } else if i + 2 == n && chars[i + 1] == 'n' && n > 3 {
                    "ə"
                } else if open_syl {
                    "eː"
                } else {
                    "ɛ"
                }
            }
            'é' | 'è' | 'ë' => "eː",
            'i' => {
                if at_end || open_syl {
                    "i"
                } else {
                    "ɪ"
                }
            }
            'ï' => "i",
            'o' => {
                if open_syl || at_end {
                    "oː"
                } else {
                    "ɔ"
                }
            }
            'u' => {
                if open_syl || at_end {
                    "y"
                } else {
                    "ʏ"
                }
            }
            'b' => {
                if at_end {
                    "p"
                } else {
                    "b"
                }
            }
            'c' => match next {
                Some('e' | 'i' | 'y') => "s",
                _ => "k",
            },
            'd' => {
                if at_end {
                    "t"
                } else {
                    "d"
                }
            }
            'f' => "f",
            'g' => {
                if at_end {
                    "x"
                } else {
                    "ɣ"
                }
            }
            'h' => "ɦ",
            'j' => "j",
            'k' => "k",
            'l' => "l",
            'm' => "m",
            'n' => "n",
            'p' => "p",
            'q' => "k",
            'r' => "r",
            's' => "s",
            't' => "t",
            'v' => {
                if at_end {
                    "f"
                } else {
                    "v"
                }
            }
            'w' => "ʋ",
            'x' => "ks",
            'y' => "i",
            'z' => {
                if at_end {
                    "s"
                } else {
                    "z"
                }
            }
            _ => "",
        };
        out.push_str(sym);
        i += 1;
    }
    out
}

/// German (`de`) G2P rules (`sch`, `ch`, `ei/ai`, `eu/äu`, `ie`, `z->ts`, `w->v`, `v->f`, `j->j`).
fn german_word_to_ipa(word: &str) -> String {
    if let Some(known) = GERMAN_LEXICON
        .iter()
        .find_map(|&(w, ipa)| (w == word).then_some(ipa))
    {
        return known.to_string();
    }
    let chars: Vec<char> = word.chars().filter(|&c| c != '\'').collect();
    let n = chars.len();
    let mut out = String::with_capacity(n * 2);
    let mut i = 0usize;
    while i < n {
        if i + 2 < n && chars[i] == 's' && chars[i + 1] == 'c' && chars[i + 2] == 'h' {
            out.push('ʃ');
            i += 3;
            continue;
        }
        if i + 1 < n {
            let matched = match (chars[i], chars[i + 1]) {
                ('e', 'i') | ('a', 'i') => Some("aɪ"),
                ('e', 'u') | ('ä', 'u') => Some("ɔʏ"),
                ('a', 'u') => Some("aʊ"),
                ('i', 'e') => Some("iː"),
                ('c', 'h') => Some("x"),
                ('c', 'k') => Some("k"),
                ('n', 'g') => Some("ŋ"),
                ('p', 'f') => Some("pf"),
                ('p', 'h') => Some("f"),
                ('q', 'u') => Some("kv"),
                ('t', 'z') => Some("ts"),
                ('s', 'p') if i == 0 => Some("ʃp"),
                ('s', 't') if i == 0 => Some("ʃt"),
                ('e', 'r') if i + 2 == n => Some("ɐ"),
                _ => None,
            };
            if let Some(sym) = matched {
                out.push_str(sym);
                i += 2;
                continue;
            }
        }
        let c = chars[i];
        let at_end = i + 1 == n;
        let next = chars.get(i + 1).copied();
        let sym = match c {
            'a' => "a",
            'ä' => "ɛ",
            'e' => {
                if at_end && n > 2 {
                    "ə"
                } else {
                    "e"
                }
            }
            'i' => "ɪ",
            'o' => "o",
            'ö' => "ø",
            'u' => "u",
            'ü' => "y",
            'ß' => "s",
            'b' => {
                if at_end {
                    "p"
                } else {
                    "b"
                }
            }
            'd' => {
                if at_end {
                    "t"
                } else {
                    "d"
                }
            }
            'f' | 'v' => "f",
            'g' => {
                if at_end {
                    "k"
                } else {
                    "ɡ"
                }
            }
            'h' => {
                if i == 0 {
                    "h"
                } else {
                    "ː"
                }
            }
            'j' => "j",
            'k' | 'c' | 'q' => "k",
            'l' => "l",
            'm' => "m",
            'n' => "n",
            'p' => "p",
            'r' => "ʁ",
            's' => {
                if i == 0 && next.is_some_and(|x| "aeiouäöü".contains(x)) {
                    "z"
                } else {
                    "s"
                }
            }
            't' => "t",
            'w' => "v",
            'x' => "ks",
            'y' => "y",
            'z' => "ts",
            _ => "",
        };
        out.push_str(sym);
        i += 1;
    }
    out
}

/// French (`fr`) G2P rules (nasal vowels, `ou`, `au/eau`, `oi`, `ai/ei`, `ch`, `gn`, silent finals).
fn french_word_to_ipa(word: &str) -> String {
    if let Some(known) = FRENCH_LEXICON
        .iter()
        .find_map(|&(w, ipa)| (w == word).then_some(ipa))
    {
        return known.to_string();
    }
    let chars: Vec<char> = word.chars().filter(|&c| c != '\'').collect();
    let n = chars.len();
    let mut out = String::with_capacity(n * 2);
    let mut i = 0usize;
    let is_v = |c: char| "aeiouyéèêëàâîïôùûü".contains(c);
    while i < n {
        if i + 2 < n && chars[i] == 'e' && chars[i + 1] == 'a' && chars[i + 2] == 'u' {
            out.push('o');
            i += 3;
            continue;
        }
        if i + 1 < n {
            let next2_is_v = chars.get(i + 2).copied().is_some_and(is_v);
            let matched = match (chars[i], chars[i + 1]) {
                ('o', 'u') | ('o', 'ù') => Some("u"),
                ('o', 'i') => Some("wa"),
                ('a', 'u') => Some("o"),
                ('a', 'i') | ('e', 'i') => Some("ɛ"),
                ('e', 'u') | ('œ', 'u') => Some("ø"),
                ('c', 'h') => Some("ʃ"),
                ('g', 'n') => Some("ɲ"),
                ('p', 'h') => Some("f"),
                ('q', 'u') => Some("k"),
                ('o', 'n') | ('o', 'm') if !next2_is_v => Some("ɔ̃"),
                ('a', 'n') | ('a', 'm') | ('e', 'n') | ('e', 'm') if !next2_is_v => Some("ɑ̃"),
                ('i', 'n') | ('i', 'm') | ('u', 'n') if !next2_is_v => Some("ɛ̃"),
                ('e', 'r') if i + 2 == n => Some("e"),
                ('e', 'z') if i + 2 == n => Some("e"),
                _ => None,
            };
            if let Some(sym) = matched {
                out.push_str(sym);
                i += 2;
                continue;
            }
        }
        let c = chars[i];
        let at_end = i + 1 == n;
        let next = chars.get(i + 1).copied();
        if at_end && n > 2 && matches!(c, 'e' | 's' | 't' | 'd' | 'p' | 'x' | 'z') {
            i += 1;
            continue;
        }
        let sym = match c {
            'a' | 'à' | 'â' => "a",
            'e' => "ə",
            'é' => "e",
            'è' | 'ê' | 'ë' => "ɛ",
            'i' | 'î' | 'ï' | 'y' => "i",
            'o' | 'ô' => "o",
            'u' | 'ù' | 'û' => "y",
            'ç' => "s",
            'b' => "b",
            'c' => match next {
                Some('e' | 'é' | 'è' | 'i' | 'y') => "s",
                _ => "k",
            },
            'd' => "d",
            'f' => "f",
            'g' => match next {
                Some('e' | 'é' | 'è' | 'i' | 'y') => "ʒ",
                _ => "ɡ",
            },
            'h' => "",
            'j' => "ʒ",
            'k' | 'q' => "k",
            'l' => "l",
            'm' => "m",
            'n' => "n",
            'p' => "p",
            'r' => "ʁ",
            's' => "s",
            't' => "t",
            'v' | 'w' => "v",
            'x' => "ks",
            'z' => "z",
            _ => "",
        };
        out.push_str(sym);
        i += 1;
    }
    out
}

fn romance_or_other_word_to_ipa(word: &str, voice: &str) -> String {
    let mut out = String::with_capacity(word.len() * 2);
    let chars: Vec<char> = word.chars().collect();
    let mut i = 0usize;
    while i < chars.len() {
        let c = chars[i];
        let next = chars.get(i + 1).copied();
        if let Some(n) = next {
            let digraph = match (c, n) {
                ('c', 'h') if voice.starts_with("pt") => Some("ʃ"),
                ('c', 'h') if voice.starts_with("it") => Some("k"),
                ('c', 'h') => Some("ʧ"),
                ('g', 'h') if voice.starts_with("it") => Some("ɡ"),
                ('s', 'h') | ('s', 'y') => Some("ʃ"),
                ('l', 'l') if voice.starts_with("es") => Some("ʝ"),
                ('l', 'h') | ('g', 'l') => Some("ʎ"),
                ('n', 'y') | ('n', 'h') | ('g', 'n') => Some("ɲ"),
                ('n', 'g') => Some("ŋ"),
                ('q', 'u') => Some("k"),
                ('r', 'r') => Some("r"),
                _ => None,
            };
            if let Some(sym) = digraph {
                out.push_str(sym);
                i += 2;
                continue;
            }
        }
        let sym = match c {
            'a' | 'á' | 'à' | 'â' | 'ä' | 'ã' => "a",
            'e' | 'é' | 'è' | 'ê' | 'ë' => "e",
            'i' | 'í' | 'ì' | 'î' | 'ï' => "i",
            'o' | 'ó' | 'ò' | 'ô' | 'ö' | 'õ' => "o",
            'u' | 'ú' | 'ù' | 'û' | 'ü' => "u",
            'ñ' => "ɲ",
            'ç' => "s",
            'ß' => "s",
            'b' => "b",
            'c' => {
                if voice.starts_with("id") {
                    "ʧ"
                } else if voice.starts_with("it") && matches!(next, Some('e' | 'i')) {
                    "ʧ"
                } else if matches!(next, Some('e' | 'i')) {
                    "s"
                } else {
                    "k"
                }
            }
            'd' => "d",
            'f' => "f",
            'g' => {
                if voice.starts_with("it") && matches!(next, Some('e' | 'i')) {
                    "ʤ"
                } else if voice.starts_with("es") && matches!(next, Some('e' | 'i')) {
                    "x"
                } else {
                    "ɡ"
                }
            }
            'h' => {
                if voice.starts_with("es") || voice.starts_with("it") || voice.starts_with("pt") {
                    ""
                } else {
                    "h"
                }
            }
            'j' => {
                if voice.starts_with("es") {
                    "x"
                } else if voice.starts_with("pt") {
                    "ʒ"
                } else if voice.starts_with("id") {
                    "ʤ"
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
    let mut out = String::with_capacity(chars.len() * 2 + 2);
    let mut i = 0usize;
    let n = chars.len();
    let mut stressed = false;
    let is_v = |c: char| matches!(c, 'a' | 'e' | 'i' | 'o' | 'u' | 'y');

    while i < n {
        let rest: String = chars[i..].iter().collect();
        if rest == "tion" || rest == "sion" {
            out.push_str("ʃən");
            break;
        }
        if rest == "ture" {
            out.push_str("ʧɚ");
            break;
        }
        if rest == "sure" {
            out.push_str("ʒɚ");
            break;
        }
        if rest == "ough" {
            out.push_str("oʊ");
            break;
        }
        if rest == "ould" {
            out.push_str("ʊd");
            break;
        }
        if rest == "ight" {
            out.push_str("aɪt");
            break;
        }
        if rest == "ing" && i > 0 {
            out.push_str("ɪŋ");
            break;
        }
        if rest == "ment" && i > 1 {
            out.push_str("mənt");
            break;
        }
        if rest == "ness" && i > 1 {
            out.push_str("nəs");
            break;
        }
        if rest == "ful" && i > 1 {
            out.push_str("fəl");
            break;
        }
        if rest == "less" && i > 1 {
            out.push_str("ləs");
            break;
        }
        if rest == "ble" && i > 1 {
            out.push_str("bəl");
            break;
        }
        if rest == "ly" && i > 1 {
            out.push_str("li");
            break;
        }
        if rest == "ed" && i > 2 {
            let prev = chars[i - 1];
            if prev == 't' || prev == 'd' {
                out.push_str("ɪd");
            } else if matches!(prev, 'p' | 'k' | 'f' | 's' | 'ʃ' | 'ʧ') {
                out.push('t');
            } else {
                out.push('d');
            }
            break;
        }
        if i + 2 < n && chars[i] == 'i' && chars[i + 1] == 'g' && chars[i + 2] == 'h' {
            if !stressed {
                out.push('ˈ');
                stressed = true;
            }
            out.push_str("aɪ");
            i += 3;
            continue;
        }
        if i + 1 < n {
            let pair = (chars[i], chars[i + 1]);
            // Silent consonant clusters
            if i == 0 && matches!(pair, ('k', 'n') | ('g', 'n')) {
                out.push('n');
                i += 2;
                continue;
            }
            if i == 0 && pair == ('w', 'r') {
                out.push('ɹ');
                i += 2;
                continue;
            }
            if i + 2 == n && pair == ('m', 'b') {
                out.push('m');
                i += 2;
                continue;
            }
            if pair == ('g', 'h') {
                i += 2;
                continue;
            }
            let matched = match pair {
                ('t', 'h') => Some((false, "θ")),
                ('s', 'h') => Some((false, "ʃ")),
                ('c', 'h') => Some((false, "ʧ")),
                ('p', 'h') => Some((false, "f")),
                ('w', 'h') => Some((false, "w")),
                ('n', 'g') => Some((false, "ŋ")),
                ('c', 'k') => Some((false, "k")),
                ('q', 'u') => Some((false, "kw")),
                ('e', 'e') | ('e', 'a') => Some((true, "iː")),
                ('i', 'e') => Some((true, "iː")),
                ('o', 'o') => Some((true, "uː")),
                ('o', 'a') => Some((true, "oʊ")),
                ('o', 'u') | ('o', 'w') => Some((true, "aʊ")),
                ('a', 'i') | ('a', 'y') => Some((true, "eɪ")),
                ('o', 'i') | ('o', 'y') => Some((true, "ɔɪ")),
                ('a', 'u') | ('a', 'w') => Some((true, "ɔː")),
                ('e', 'w') | ('u', 'e') => Some((true, "uː")),
                ('a', 'r') => Some((true, "ɑːɹ")),
                ('o', 'r') => Some((true, "ɔːɹ")),
                ('e', 'r') | ('i', 'r') | ('u', 'r') => Some((true, "ɜːɹ")),
                // Double consonant collapses to single phoneme
                (a, b) if a == b && !is_v(a) => {
                    i += 1;
                    continue;
                }
                _ => None,
            };
            if let Some((is_vowel_pair, sym)) = matched {
                if is_vowel_pair && !stressed {
                    out.push('ˈ');
                    stressed = true;
                }
                out.push_str(sym);
                i += 2;
                continue;
            }
        }
        let ch = chars[i];
        if ch == 'e' && i + 1 == n && n > 2 {
            i += 1;
            continue;
        }
        let next = chars.get(i + 1).copied();
        let next2 = chars.get(i + 2).copied();
        let magic_e = i + 2 < n && !is_v(chars[i + 1]) && chars[i + 2] == 'e' && i + 3 == n;
        let open_syl = next.is_some_and(|c| !is_v(c)) && next2.is_some_and(is_v);
        if is_v(ch) && !stressed {
            out.push('ˈ');
            stressed = true;
        }
        let sym = match ch {
            'a' => {
                if magic_e || open_syl {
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
            'e' => {
                if magic_e {
                    "iː"
                } else {
                    "ɛ"
                }
            }
            'f' => "f",
            'g' => match next {
                Some('e' | 'i' | 'y') => "ʤ",
                _ => "ɡ",
            },
            'h' => "h",
            'i' => {
                if magic_e {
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
                if magic_e || i + 1 == n {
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
                if magic_e || open_syl {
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

const DUTCH_LEXICON: &[(&str, &str)] = &[
    ("hallo", "ɦˈɑloː"),
    ("zo", "zˈoː"),
    ("klinkt", "klˈɪŋkt"),
    ("mijn", "mˈɛin"),
    ("stem", "stˈɛm"),
    ("hoe", "ɦˈu"),
    ("gaat", "ɣˈaːt"),
    ("het", "ɦət"),
    ("vandaag", "vɑndˈaːx"),
    ("goed", "ɣˈut"),
    ("dank", "dˈɑŋk"),
    ("wel", "ʋˈɛl"),
    ("de", "də"),
    ("een", "ən"),
    ("van", "vɑn"),
    ("ik", "ɪk"),
    ("je", "jə"),
    ("jij", "jˈɛi"),
    ("wij", "ʋˈɛi"),
    ("we", "ʋə"),
    ("zijn", "zˈɛin"),
    ("met", "mɛt"),
    ("voor", "vˈoːr"),
    ("niet", "nˈit"),
    ("op", "ɔp"),
    ("aan", "aːn"),
    ("dit", "dɪt"),
    ("dat", "dɑt"),
    ("maar", "maːr"),
    ("ook", "oːk"),
    ("als", "ɑls"),
    ("uit", "œyt"),
    ("kan", "kɑn"),
    ("worden", "ʋˈɔrdə"),
    ("nederlands", "nˈeːdərlɑnts"),
    ("spraak", "sprˈaːk"),
    ("vertaling", "vərtˈaːlɪŋ"),
    ("test", "tˈɛst"),
    ("voorbeeld", "vˈoːrbeːlt"),
];

const GERMAN_LEXICON: &[(&str, &str)] = &[
    ("hallo", "hˈalo"),
    ("so", "zˈoː"),
    ("klingt", "klˈɪŋt"),
    ("meine", "mˈaɪnə"),
    ("stimme", "ʃtˈɪmə"),
    ("wie", "vˈiː"),
    ("geht", "ɡˈeːt"),
    ("es", "ɛs"),
    ("ihnen", "ˈiːnən"),
    ("heute", "hˈɔʏtə"),
    ("guten", "ɡˈuːtən"),
    ("tag", "tˈaːk"),
    ("danke", "dˈaŋkə"),
    ("bitte", "bˈɪtə"),
    ("ich", "ɪç"),
    ("nicht", "nɪçt"),
    ("und", "ʊnt"),
    ("der", "deːɐ"),
    ("die", "diː"),
    ("das", "das"),
];

const FRENCH_LEXICON: &[(&str, &str)] = &[
    ("bonjour", "bɔ̃ʒˈuʁ"),
    ("voici", "vwasˈi"),
    ("un", "œ̃"),
    ("exemple", "ɛɡzˈɑ̃pl"),
    ("de", "də"),
    ("ma", "ma"),
    ("voix", "vwˈa"),
    ("comment", "kɔmˈɑ̃"),
    ("allez", "alˈe"),
    ("vous", "vˈu"),
    ("aujourd'hui", "oʒuʁdɥˈi"),
    ("merci", "mɛʁsˈi"),
    ("oui", "wˈi"),
    ("non", "nˈɔ̃"),
    ("je", "ʒə"),
    ("suis", "sɥˈi"),
    ("est", "ɛ"),
    ("les", "le"),
    ("des", "de"),
];

const ENGLISH_LEXICON: &[(&str, &str)] = &[
    ("a", "ə"),
    ("about", "əˈbaʊt"),
    ("after", "ˈæftɚ"),
    ("again", "əˈɡɛn"),
    ("all", "ɔːl"),
    ("also", "ˈɔːlsoʊ"),
    ("always", "ˈɔːlweɪz"),
    ("am", "æm"),
    ("an", "æn"),
    ("and", "ænd"),
    ("another", "əˈnʌðɚ"),
    ("any", "ˈɛni"),
    ("are", "ɑːɹ"),
    ("as", "æz"),
    ("at", "æt"),
    ("audio", "ˈɔːdioʊ"),
    ("back", "bæk"),
    ("be", "biː"),
    ("because", "bɪˈkɔːz"),
    ("been", "bɪn"),
    ("before", "bɪˈfɔːɹ"),
    ("better", "ˈbɛtɚ"),
    ("both", "boʊθ"),
    ("but", "bʌt"),
    ("by", "baɪ"),
    ("call", "kɔːl"),
    ("can", "kæn"),
    ("change", "ʧeɪnʤ"),
    ("check", "ʧɛk"),
    ("choose", "ʧuːz"),
    ("clear", "klɪɹ"),
    ("close", "kloʊz"),
    ("come", "kʌm"),
    ("could", "kʊd"),
    ("day", "deɪ"),
    ("default", "dɪˈfɔːlt"),
    ("device", "dɪˈvaɪs"),
    ("different", "ˈdɪfɹənt"),
    ("do", "duː"),
    ("does", "dʌz"),
    ("doing", "ˈduːɪŋ"),
    ("done", "dʌn"),
    ("down", "daʊn"),
    ("download", "ˈdaʊnloʊd"),
    ("each", "iːʧ"),
    ("engine", "ˈɛnʤɪn"),
    ("english", "ˈɪŋɡlɪʃ"),
    ("enough", "ɪˈnʌf"),
    ("even", "ˈiːvən"),
    ("every", "ˈɛvɹi"),
    ("example", "ɪɡˈzæmpəl"),
    ("fast", "fæst"),
    ("file", "faɪl"),
    ("find", "faɪnd"),
    ("first", "fɜːɹst"),
    ("for", "fɔːɹ"),
    ("from", "fɹʌm"),
    ("get", "ɡɛt"),
    ("give", "ɡɪv"),
    ("go", "ɡoʊ"),
    ("going", "ˈɡoʊɪŋ"),
    ("good", "ɡʊd"),
    ("great", "ɡɹeɪt"),
    ("has", "hæz"),
    ("have", "hæv"),
    ("he", "hiː"),
    ("hear", "hɪɹ"),
    ("hello", "həˈloʊ"),
    ("help", "hɛlp"),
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
    ("keep", "kiːp"),
    ("know", "noʊ"),
    ("language", "ˈlæŋɡwɪʤ"),
    ("languages", "ˈlæŋɡwɪʤɪz"),
    ("last", "læst"),
    ("like", "laɪk"),
    ("line", "laɪn"),
    ("listen", "ˈlɪsən"),
    ("little", "ˈlɪtəl"),
    ("live", "laɪv"),
    ("local", "ˈloʊkəl"),
    ("long", "lɔːŋ"),
    ("look", "lʊk"),
    ("make", "meɪk"),
    ("many", "ˈmɛni"),
    ("may", "meɪ"),
    ("me", "miː"),
    ("microphone", "ˈmaɪkɹəfoʊn"),
    ("model", "ˈmɑːdəl"),
    ("models", "ˈmɑːdəlz"),
    ("more", "mɔːɹ"),
    ("most", "moʊst"),
    ("much", "mʌʧ"),
    ("music", "ˈmjuːzɪk"),
    ("my", "maɪ"),
    ("name", "neɪm"),
    ("need", "niːd"),
    ("never", "ˈnɛvɚ"),
    ("new", "nuː"),
    ("next", "nɛkst"),
    ("nice", "naɪs"),
    ("no", "noʊ"),
    ("not", "nɑːt"),
    ("now", "naʊ"),
    ("number", "ˈnʌmbɚ"),
    ("of", "ʌv"),
    ("off", "ɔːf"),
    ("ok", "oʊˈkeɪ"),
    ("okay", "oʊˈkeɪ"),
    ("on", "ɑːn"),
    ("one", "wʌn"),
    ("only", "ˈoʊnli"),
    ("open", "ˈoʊpən"),
    ("or", "ɔːɹ"),
    ("other", "ˈʌðɚ"),
    ("our", "aʊɚ"),
    ("out", "aʊt"),
    ("over", "ˈoʊvɚ"),
    ("own", "oʊn"),
    ("part", "pɑːɹt"),
    ("pause", "pɔːz"),
    ("people", "ˈpiːpəl"),
    ("place", "pleɪs"),
    ("play", "pleɪ"),
    ("please", "pliːz"),
    ("preview", "ˈpɹiːvjuː"),
    ("profile", "ˈpɹoʊfaɪl"),
    ("quick", "kwɪk"),
    ("read", "ɹiːd"),
    ("ready", "ˈɹɛdi"),
    ("real", "ɹiːl"),
    ("really", "ˈɹɪli"),
    ("record", "ɹɪˈkɔːɹd"),
    ("right", "ɹaɪt"),
    ("run", "ɹʌn"),
    ("same", "seɪm"),
    ("save", "seɪv"),
    ("say", "seɪ"),
    ("see", "siː"),
    ("select", "səˈlɛkt"),
    ("sentence", "ˈsɛntəns"),
    ("setting", "ˈsɛtɪŋ"),
    ("settings", "ˈsɛtɪŋz"),
    ("she", "ʃiː"),
    ("short", "ʃɔːɹt"),
    ("should", "ʃʊd"),
    ("show", "ʃoʊ"),
    ("so", "soʊ"),
    ("some", "sʌm"),
    ("something", "ˈsʌmθɪŋ"),
    ("sound", "saʊnd"),
    ("sounds", "saʊndz"),
    ("speak", "spiːk"),
    ("speaker", "ˈspiːkɚ"),
    ("speaking", "ˈspiːkɪŋ"),
    ("speech", "spiːʧ"),
    ("speed", "spiːd"),
    ("start", "stɑːɹt"),
    ("still", "stɪl"),
    ("stop", "stɑːp"),
    ("subtitle", "ˈsʌbtaɪtəl"),
    ("subtitles", "ˈsʌbtaɪtəlz"),
    ("such", "sʌʧ"),
    ("system", "ˈsɪstəm"),
    ("take", "teɪk"),
    ("talk", "tɔːk"),
    ("tell", "tɛl"),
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
    ("through", "θɹuː"),
    ("time", "taɪm"),
    ("to", "tuː"),
    ("today", "təˈdeɪ"),
    ("together", "təˈɡɛðɚ"),
    ("too", "tuː"),
    ("translate", "tɹænzˈleɪt"),
    ("translation", "tɹænzˈleɪʃən"),
    ("try", "tɹaɪ"),
    ("two", "tuː"),
    ("under", "ˈʌndɚ"),
    ("up", "ʌp"),
    ("us", "ʌs"),
    ("use", "juːz"),
    ("using", "ˈjuːzɪŋ"),
    ("very", "ˈvɛɹi"),
    ("video", "ˈvɪdioʊ"),
    ("voice", "vɔɪs"),
    ("voices", "ˈvɔɪsɪz"),
    ("wait", "weɪt"),
    ("want", "wɑːnt"),
    ("was", "wʌz"),
    ("water", "ˈwɔːtɚ"),
    ("way", "weɪ"),
    ("we", "wiː"),
    ("welcome", "ˈwɛlkəm"),
    ("well", "wɛl"),
    ("were", "wɜːɹ"),
    ("what", "wʌt"),
    ("when", "wɛn"),
    ("where", "wɛɹ"),
    ("which", "wɪʧ"),
    ("while", "waɪl"),
    ("who", "huː"),
    ("why", "waɪ"),
    ("will", "wɪl"),
    ("window", "ˈwɪndoʊ"),
    ("with", "wɪð"),
    ("without", "wɪˈðaʊt"),
    ("word", "wɜːɹd"),
    ("words", "wɜːɹdz"),
    ("work", "wɜːɹk"),
    ("working", "ˈwɜːɹkɪŋ"),
    ("world", "wɜːɹld"),
    ("would", "wʊd"),
    ("write", "ɹaɪt"),
    ("year", "jɪɹ"),
    ("yes", "jɛs"),
    ("you", "juː"),
    ("you're", "jʊɹ"),
    ("your", "jʊɹ"),
];

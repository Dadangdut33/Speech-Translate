//! Multi-script pure-Rust grapheme-to-phoneme (G2P) fallback for Japanese (Hiragana, Katakana,
//! Kanji), Korean (Hangul), Chinese (Mandarin), Cyrillic (Russian/Ukrainian/Bulgarian), Greek,
//! and Devanagari (Hindi) when `espeak-ng` is not installed on the system.

pub(super) fn is_non_latin_script(ch: char) -> bool {
    let cp = ch as u32;
    matches!(
        cp,
        0x3040..=0x30FF // Hiragana & Katakana
        | 0x31F0..=0x31FF // Katakana Phonetic Extensions
        | 0x4E00..=0x9FFF // CJK Unified Ideographs
        | 0x3400..=0x4DBF // CJK Extension A
        | 0xAC00..=0xD7A3 // Hangul Syllables
        | 0x0400..=0x04FF // Cyrillic
        | 0x0370..=0x03FF // Greek
        | 0x0900..=0x097F // Devanagari
    )
}

pub(super) fn normalize_fullwidth_punct(ch: char) -> Option<char> {
    match ch {
        '。' | '．' => Some('.'),
        '、' | '，' => Some(','),
        '？' => Some('?'),
        '！' => Some('!'),
        '：' => Some(':'),
        '；' => Some(';'),
        '　' | '「' | '」' | '『' | '』' | '（' | '）' | '【' | '】' => Some(' '),
        '〜' | '～' => Some('ー'),
        _ => None,
    }
}

pub(super) fn has_japanese_kana(text: &str) -> bool {
    text.chars()
        .any(|c| matches!(c as u32, 0x3040..=0x30FF | 0x31F0..=0x31FF))
}

/// Convert a contiguous slice of non-Latin text (Japanese, Chinese, Korean, Cyrillic, Greek,
/// or Devanagari) into IPA symbols shared by Kokoro-82M and Piper VITS vocabularies.
pub(super) fn convert_non_latin_chunk(chunk: &str, voice: &str, text_has_kana: bool) -> String {
    let first_cp = chunk.chars().next().map(|c| c as u32).unwrap_or(0);
    if matches!(first_cp, 0xAC00..=0xD7A3) {
        return hangul_to_ipa(chunk);
    }
    if matches!(first_cp, 0x0400..=0x04FF) {
        return cyrillic_to_ipa(chunk);
    }
    if matches!(first_cp, 0x0370..=0x03FF) {
        return greek_to_ipa(chunk);
    }
    if matches!(first_cp, 0x0900..=0x097F) {
        return devanagari_to_ipa(chunk);
    }
    if voice.starts_with("ja") || text_has_kana || matches!(first_cp, 0x3040..=0x30FF) {
        return japanese_to_ipa(chunk);
    }
    chinese_to_ipa(chunk)
}

/// Convert Japanese text (Kanji + Hiragana + Katakana) into IPA (`a i ɯ e o`, `ɕ`, `ʑ`, `ɴ`, `ʔ`, `ɾ`, `ɸ`, `ɡ`, `ː`).
pub(super) fn japanese_to_ipa(text: &str) -> String {
    // Step 1: Convert known Kanji/compound words to Hiragana readings via greedy longest-match.
    let mut kana = String::with_capacity(text.len() * 2);
    let mut rest = text;
    while !rest.is_empty() {
        let mut matched = false;
        for &(surface, reading) in JA_KANJI_LEXICON {
            if let Some(after) = rest.strip_prefix(surface) {
                kana.push_str(reading);
                rest = after;
                matched = true;
                break;
            }
        }
        if !matched {
            let mut chars = rest.chars();
            if let Some(ch) = chars.next() {
                // Convert Katakana (0x30A1..=0x30F6) to Hiragana (0x3041..=0x3096) for unified G2P.
                let cp = ch as u32;
                if (0x30A1..=0x30F6).contains(&cp) {
                    if let Some(hira) = char::from_u32(cp - 0x60) {
                        kana.push(hira);
                    }
                } else {
                    kana.push(ch);
                }
                rest = chars.as_str();
            }
        }
    }

    // Step 2: Map Hiragana + digraphs (yōon) + geminate (っ) + long vowel (ー) to IPA.
    let chars: Vec<char> = kana.chars().collect();
    let n = chars.len();
    let mut out = String::with_capacity(n * 3);
    let mut i = 0usize;
    while i < n {
        let ch = chars[i];
        if ch == 'っ' {
            out.push('ʔ');
            i += 1;
            continue;
        }
        if ch == 'ー' {
            out.push('ː');
            i += 1;
            continue;
        }
        if i + 1 < n {
            let pair = (ch, chars[i + 1]);
            if let Some(ipa) = kana_digraph_ipa(pair) {
                out.push_str(ipa);
                i += 2;
                continue;
            }
        }
        if let Some(ipa) = kana_single_ipa(ch) {
            out.push_str(ipa);
        } else if let Some(p) = normalize_fullwidth_punct(ch) {
            out.push(p);
        } else if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
        }
        i += 1;
    }
    out
}

fn kana_digraph_ipa(pair: (char, char)) -> Option<&'static str> {
    Some(match pair {
        ('き', 'ゃ') => "kʲa",
        ('き', 'ゅ') => "kʲɯ",
        ('き', 'ょ') => "kʲo",
        ('ぎ', 'ゃ') => "ɡʲa",
        ('ぎ', 'ゅ') => "ɡʲɯ",
        ('ぎ', 'ょ') => "ɡʲo",
        ('し', 'ゃ') => "ɕa",
        ('し', 'ゅ') => "ɕɯ",
        ('し', 'ょ') => "ɕo",
        ('し', 'ぇ') => "ɕe",
        ('じ', 'ゃ') | ('ぢ', 'ゃ') => "ʑa",
        ('じ', 'ゅ') | ('ぢ', 'ゅ') => "ʑɯ",
        ('じ', 'ょ') | ('ぢ', 'ょ') => "ʑo",
        ('じ', 'ぇ') => "ʑe",
        ('ち', 'ゃ') => "tɕa",
        ('ち', 'ゅ') => "tɕɯ",
        ('ち', 'ょ') => "tɕo",
        ('ち', 'ぇ') => "tɕe",
        ('に', 'ゃ') => "ɲa",
        ('に', 'ゅ') => "ɲɯ",
        ('に', 'ょ') => "ɲo",
        ('ひ', 'ゃ') => "ça",
        ('ひ', 'ゅ') => "çɯ",
        ('ひ', 'ょ') => "ço",
        ('び', 'ゃ') => "bʲa",
        ('び', 'ゅ') => "bʲɯ",
        ('び', 'ょ') => "bʲo",
        ('ぴ', 'ゃ') => "pʲa",
        ('ぴ', 'ゅ') => "pʲɯ",
        ('ぴ', 'ょ') => "pʲo",
        ('み', 'ゃ') => "mʲa",
        ('み', 'ゅ') => "mʲɯ",
        ('み', 'ょ') => "mʲo",
        ('り', 'ゃ') => "ɾʲa",
        ('り', 'ゅ') => "ɾʲɯ",
        ('り', 'ょ') => "ɾʲo",
        ('ふ', 'ぁ') => "ɸa",
        ('ふ', 'ぃ') => "ɸi",
        ('ふ', 'ぇ') => "ɸe",
        ('ふ', 'ぉ') => "ɸo",
        ('て', 'ぃ') => "ti",
        ('で', 'ぃ') => "di",
        ('と', 'ぅ') => "tɯ",
        ('ど', 'ぅ') => "dɯ",
        ('う', 'ぃ') => "wi",
        ('う', 'ぇ') => "we",
        ('う', 'ぉ') => "wo",
        ('ゔ', 'ぁ') => "va",
        ('ゔ', 'ぃ') => "vi",
        ('ゔ', 'ぇ') => "ve",
        ('ゔ', 'ぉ') => "vo",
        _ => return None,
    })
}

fn kana_single_ipa(ch: char) -> Option<&'static str> {
    Some(match ch {
        'あ' | 'ぁ' => "a",
        'い' | 'ぃ' => "i",
        'う' | 'ぅ' => "ɯ",
        'え' | 'ぇ' => "e",
        'お' | 'ぉ' => "o",
        'か' => "ka",
        'き' => "ki",
        'く' => "kɯ",
        'け' => "ke",
        'こ' => "ko",
        'が' => "ɡa",
        'ぎ' => "ɡi",
        'ぐ' => "ɡɯ",
        'げ' => "ɡe",
        'ご' => "ɡo",
        'さ' => "sa",
        'し' => "ɕi",
        'す' => "sɯ",
        'せ' => "se",
        'そ' => "so",
        'ざ' => "za",
        'じ' | 'ぢ' => "ʑi",
        'ず' | 'づ' => "zɯ",
        'ぜ' => "ze",
        'ぞ' => "zo",
        'た' => "ta",
        'ち' => "tɕi",
        'つ' => "tsɯ",
        'て' => "te",
        'と' => "to",
        'だ' => "da",
        'で' => "de",
        'ど' => "do",
        'な' => "na",
        'に' => "ɲi",
        'ぬ' => "nɯ",
        'ね' => "ne",
        'の' => "no",
        'は' => "ha",
        'ひ' => "çi",
        'ふ' => "ɸɯ",
        'へ' => "he",
        'ほ' => "ho",
        'ば' => "ba",
        'び' => "bi",
        'ぶ' => "bɯ",
        'べ' => "be",
        'ぼ' => "bo",
        'ぱ' => "pa",
        'ぴ' => "pi",
        'ぷ' => "pɯ",
        'ぺ' => "pe",
        'ぽ' => "po",
        'ま' => "ma",
        'み' => "mi",
        'む' => "mɯ",
        'め' => "me",
        'も' => "mo",
        'や' | 'ゃ' => "ja",
        'ゆ' | 'ゅ' => "jɯ",
        'よ' | 'ょ' => "jo",
        'ら' => "ɾa",
        'り' => "ɾi",
        'る' => "ɾɯ",
        'れ' => "ɾe",
        'ろ' => "ɾo",
        'わ' | 'ゎ' => "wa",
        'ゐ' => "i",
        'ゑ' => "e",
        'を' => "o",
        'ん' => "ɴ",
        'ゔ' => "vɯ",
        _ => return None,
    })
}

/// Ordered longest-first Japanese reading table covering common words, particles, and kanji
/// so zero-dependency Japanese G2P reads natural sentences accurately without `espeak-ng`.
const JA_KANJI_LEXICON: &[(&str, &str)] = &[
    // Common greetings & preset phrases (particle は -> わ where appropriate)
    ("こんにちは", "こんにちわ"),
    ("こんばんは", "こんばんわ"),
    ("私の声は", "わたしのこえわ"),
    ("聞こえます", "きこえます"),
    ("聞こえる", "きこえる"),
    ("おはようございます", "おはようございます"),
    ("ありがとう", "ありがとう"),
    ("よろしく", "よろしく"),
    ("日本語", "にほんご"),
    ("英語", "えいご"),
    ("中国語", "ちゅうごくご"),
    ("韓国語", "かんこくご"),
    ("音声", "おんせい"),
    ("翻訳", "ほんやく"),
    ("字幕", "じまく"),
    ("認識", "にんしき"),
    ("設定", "せってい"),
    ("確認", "かくにん"),
    ("開始", "かいし"),
    ("停止", "ていし"),
    ("完了", "かんりょう"),
    ("成功", "せいこう"),
    ("失敗", "しっぱい"),
    ("今日", "きょう"),
    ("明日", "あした"),
    ("昨日", "きのう"),
    ("元気", "げんき"),
    ("天気", "てんき"),
    ("時間", "じかん"),
    ("世界", "せかい"),
    ("言葉", "ことば"),
    ("文章", "ぶんしょう"),
    ("文字", "もじ"),
    ("画面", "がめん"),
    ("音楽", "おんがく"),
    ("映画", "えいが"),
    ("動画", "どうが"),
    ("写真", "しゃしん"),
    ("電話", "でんわ"),
    ("仕事", "しごと"),
    ("会社", "かいしゃ"),
    ("学校", "がっこう"),
    ("先生", "せんせい"),
    ("学生", "がくせい"),
    ("友達", "ともだち"),
    ("家族", "かぞく"),
    ("名前", "なまえ"),
    ("場所", "ばしょ"),
    ("意味", "いみ"),
    ("理由", "りゆう"),
    ("方法", "ほうほう"),
    ("問題", "もんだい"),
    ("質問", "しつもん"),
    ("答え", "こたえ"),
    ("必要", "ひつよう"),
    ("可能", "かのう"),
    ("大丈夫", "だいじょうぶ"),
    ("本当", "ほんとう"),
    ("一緒", "いっしょ"),
    ("一番", "いちばん"),
    ("少し", "すこし"),
    ("全部", "ぜんぶ"),
    ("毎日", "まいにち"),
    ("今回", "こんかい"),
    ("最初", "さいしょ"),
    ("最後", "さいご"),
    ("現在", "げんざい"),
    ("自動", "じどう"),
    ("手動", "しゅどう"),
    ("変更", "へんこう"),
    ("保存", "ほぞん"),
    ("削除", "さくじょ"),
    ("追加", "ついか"),
    ("選択", "せんたく"),
    ("再生", "さいせい"),
    ("録音", "ろくおん"),
    // High-frequency single kanji readings
    ("私", "わたし"),
    ("僕", "ぼく"),
    ("声", "こえ"),
    ("音", "おと"),
    ("聞", "き"),
    ("話", "はな"),
    ("言", "い"),
    ("思", "おも"),
    ("見", "み"),
    ("行", "い"),
    ("来", "く"),
    ("使", "つか"),
    ("作", "つく"),
    ("読", "よ"),
    ("書", "か"),
    ("知", "し"),
    ("分", "わ"),
    ("好", "す"),
    ("悪", "わる"),
    ("良", "よ"),
    ("大", "おお"),
    ("小", "ちい"),
    ("新", "あたら"),
    ("古", "ふる"),
    ("高", "たか"),
    ("安", "やす"),
    ("長", "なが"),
    ("短", "みじか"),
    ("多", "おお"),
    ("少", "すく"),
    ("早", "はや"),
    ("遅", "おそ"),
    ("近", "ちか"),
    ("遠", "とお"),
    ("強", "つよ"),
    ("弱", "よわ"),
    ("人", "ひと"),
    ("今", "いま"),
    ("日", "ひ"),
    ("年", "ねん"),
    ("月", "つき"),
    ("時", "じ"),
    ("間", "あいだ"),
    ("前", "まえ"),
    ("後", "あと"),
    ("中", "なか"),
    ("上", "うえ"),
    ("下", "した"),
    ("左", "ひだり"),
    ("右", "みぎ"),
    ("外", "そと"),
    ("内", "うち"),
    ("手", "て"),
    ("目", "め"),
    ("口", "くち"),
    ("心", "こころ"),
    ("気", "き"),
    ("体", "からだ"),
    ("水", "みず"),
    ("火", "ひ"),
    ("山", "やま"),
    ("川", "かわ"),
    ("空", "そら"),
    ("雨", "あめ"),
    ("風", "かぜ"),
    ("花", "はな"),
    ("木", "き"),
    ("車", "くるま"),
    ("駅", "えき"),
    ("家", "いえ"),
    ("店", "みせ"),
    ("道", "みち"),
    ("国", "くに"),
    ("町", "まち"),
    ("朝", "あさ"),
    ("昼", "ひる"),
    ("夜", "よる"),
    ("春", "はる"),
    ("夏", "なつ"),
    ("秋", "あき"),
    ("冬", "ふゆ"),
    ("食", "た"),
    ("飲", "の"),
    ("買", "か"),
    ("売", "う"),
    ("開", "あ"),
    ("閉", "し"),
    ("入", "はい"),
    ("出", "で"),
    ("立", "た"),
    ("座", "すわ"),
    ("走", "はし"),
    ("歩", "ある"),
    ("待", "ま"),
    ("持", "も"),
    ("取", "と"),
    ("送", "おく"),
    ("届", "とど"),
    ("始", "はじ"),
    ("終", "お"),
    ("続", "つづ"),
    ("変", "か"),
    ("動", "うご"),
    ("止", "と"),
    ("休", "やす"),
    ("働", "はたら"),
    ("遊", "あそ"),
    ("学", "まな"),
    ("教", "おし"),
    ("考", "かんが"),
    ("覚", "おぼ"),
    ("忘", "わす"),
    ("笑", "わら"),
    ("泣", "な"),
    ("怒", "おこ"),
    ("喜", "よろこ"),
    ("一", "いち"),
    ("二", "に"),
    ("三", "さん"),
    ("四", "よん"),
    ("五", "ご"),
    ("六", "ろく"),
    ("七", "なな"),
    ("八", "はち"),
    ("九", "きゅう"),
    ("十", "じゅう"),
    ("百", "ひゃく"),
    ("千", "せん"),
    ("万", "まん"),
    ("語", "ご"),
    ("本", "ほん"),
    ("文", "ぶん"),
    ("字", "じ"),
    ("名", "な"),
    ("方", "かた"),
    ("物", "もの"),
    ("事", "こと"),
    ("所", "ところ"),
    ("度", "ど"),
    ("回", "かい"),
    ("番", "ばん"),
    ("様", "さま"),
    ("的", "てき"),
    ("感", "かん"),
    ("通", "とお"),
    ("合", "あ"),
    ("切", "き"),
    ("付", "つ"),
    ("置", "お"),
    ("戻", "もど"),
    ("進", "すす"),
    ("選", "えら"),
    ("決", "き"),
    ("試", "ため"),
    ("調", "しら"),
    ("探", "さが"),
    ("助", "たす"),
    ("守", "まも"),
];

/// Algorithmic decomposition of all 11,172 Korean Hangul syllables (`U+AC00..=U+D7A3`) to IPA.
fn hangul_to_ipa(text: &str) -> String {
    const LEADS: [&str; 19] = [
        "k", "k", "n", "t", "t", "ɾ", "m", "p", "p", "s", "s", "", "tɕ", "tɕ", "tɕʰ", "kʰ", "tʰ",
        "pʰ", "h",
    ];
    const VOWELS: [&str; 21] = [
        "a", "ɛ", "ja", "jɛ", "ʌ", "e", "jʌ", "je", "o", "wa", "wɛ", "we", "jo", "u", "wʌ", "we",
        "wi", "ju", "ɯ", "ɯi", "i",
    ];
    const TAILS: [&str; 28] = [
        "", "k", "k", "k", "n", "n", "n", "t", "l", "k", "m", "l", "l", "l", "l", "l", "m", "p",
        "p", "t", "t", "ŋ", "t", "t", "k", "t", "p", "t",
    ];

    let mut out = String::with_capacity(text.len() * 3);
    for ch in text.chars() {
        let cp = ch as u32;
        if (0xAC00..=0xD7A3).contains(&cp) {
            let s = (cp - 0xAC00) as usize;
            let lead = s / 588;
            let vowel = (s % 588) / 28;
            let tail = s % 28;
            out.push_str(LEADS[lead]);
            out.push_str(VOWELS[vowel]);
            out.push_str(TAILS[tail]);
        } else if let Some(p) = normalize_fullwidth_punct(ch) {
            out.push(p);
        }
    }
    out
}

fn cyrillic_to_ipa(text: &str) -> String {
    let mut out = String::with_capacity(text.len() * 2);
    for ch in text.chars().flat_map(char::to_lowercase) {
        let sym = match ch {
            'а' => "a",
            'б' => "b",
            'в' => "v",
            'г' => "ɡ",
            'ґ' => "ɡ",
            'д' => "d",
            'е' | 'є' => "je",
            'ё' => "jo",
            'ж' => "ʒ",
            'з' => "z",
            'и' | 'і' => "i",
            'ї' => "ji",
            'й' => "j",
            'к' => "k",
            'л' => "l",
            'м' => "m",
            'н' => "n",
            'о' => "o",
            'п' => "p",
            'р' => "r",
            'с' => "s",
            'т' => "t",
            'у' => "u",
            'ф' => "f",
            'х' => "x",
            'ц' => "ts",
            'ч' => "tɕ",
            'ш' => "ʂ",
            'щ' => "ɕ",
            'ы' => "ɨ",
            'э' => "ɛ",
            'ю' => "ju",
            'я' => "ja",
            'ь' => "ʲ",
            _ => "",
        };
        out.push_str(sym);
    }
    out
}

fn greek_to_ipa(text: &str) -> String {
    let mut out = String::with_capacity(text.len() * 2);
    for ch in text.chars().flat_map(char::to_lowercase) {
        let sym = match ch {
            'α' | 'ά' => "a",
            'β' => "v",
            'γ' => "ɣ",
            'δ' => "ð",
            'ε' | 'έ' => "e",
            'ζ' => "z",
            'η' | 'ή' | 'ι' | 'ί' | 'ϊ' | 'υ' | 'ύ' | 'ϋ' => "i",
            'θ' => "θ",
            'κ' => "k",
            'λ' => "l",
            'μ' => "m",
            'ν' => "n",
            'ξ' => "ks",
            'ο' | 'ό' | 'ω' | 'ώ' => "o",
            'π' => "p",
            'ρ' => "ɾ",
            'σ' | 'ς' => "s",
            'τ' => "t",
            'φ' => "f",
            'χ' => "x",
            'ψ' => "ps",
            _ => "",
        };
        out.push_str(sym);
    }
    out
}

fn devanagari_to_ipa(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let n = chars.len();
    let mut out = String::with_capacity(n * 2);
    let mut i = 0usize;
    while i < n {
        let ch = chars[i];
        let next = chars.get(i + 1).copied();
        let vowel = match ch {
            'अ' => Some("ə"),
            'आ' => Some("ɑː"),
            'इ' => Some("ɪ"),
            'ई' => Some("iː"),
            'उ' => Some("ʊ"),
            'ऊ' => Some("uː"),
            'ए' => Some("eː"),
            'ऐ' => Some("ɛː"),
            'ओ' => Some("oː"),
            'औ' => Some("ɔː"),
            'ं' | 'ँ' => Some("n"),
            '।' => Some("."),
            _ => None,
        };
        if let Some(v) = vowel {
            out.push_str(v);
            i += 1;
            continue;
        }
        let cons = match ch {
            'क' => Some("k"),
            'ख' => Some("kʰ"),
            'ग' => Some("ɡ"),
            'घ' => Some("ɡʰ"),
            'च' => Some("tɕ"),
            'छ' => Some("tɕʰ"),
            'ज' => Some("dʑ"),
            'झ' => Some("dʑʰ"),
            'ट' => Some("ʈ"),
            'ठ' => Some("ʈʰ"),
            'ड' => Some("ɖ"),
            'ढ' => Some("ɖʰ"),
            'ण' | 'न' => Some("n"),
            'त' => Some("t"),
            'थ' => Some("tʰ"),
            'द' => Some("d"),
            'ध' => Some("dʰ"),
            'प' => Some("p"),
            'फ' => Some("pʰ"),
            'ब' => Some("b"),
            'भ' => Some("bʰ"),
            'म' => Some("m"),
            'य' => Some("j"),
            'र' => Some("ɾ"),
            'ल' => Some("l"),
            'व' => Some("v"),
            'श' | 'ष' => Some("ʃ"),
            'स' => Some("s"),
            'ह' => Some("h"),
            _ => None,
        };
        if let Some(c) = cons {
            out.push_str(c);
            // Skip nukta if present
            let matra = match next {
                Some('़') => {
                    i += 1;
                    chars.get(i + 1).copied()
                }
                other => other,
            };
            match matra {
                Some('्') => {
                    i += 2;
                }
                Some(m) if let Some(mv) = devanagari_matra(m) => {
                    out.push_str(mv);
                    i += 2;
                }
                _ => {
                    // Inherent schwa vowel unless end of word
                    if next.is_some_and(|nx| !nx.is_whitespace() && nx != '।') {
                        out.push('ə');
                    }
                    i += 1;
                }
            }
            continue;
        }
        i += 1;
    }
    out
}

fn devanagari_matra(ch: char) -> Option<&'static str> {
    Some(match ch {
        'ा' => "ɑː",
        'ि' => "ɪ",
        'ी' => "iː",
        'ु' => "ʊ",
        'ू' => "uː",
        'े' => "eː",
        'ै' => "ɛː",
        'ो' => "oː",
        'ौ' => "ɔː",
        _ => return None,
    })
}

/// Curated Mandarin Chinese Hanzi -> IPA fallback covering common characters and presets.
fn chinese_to_ipa(text: &str) -> String {
    let mut out = String::with_capacity(text.len() * 3);
    for ch in text.chars() {
        let ipa = match ch {
            '你' => "ni",
            '好' => "xaʊ",
            '我' => "wo",
            '的' => "tə",
            '这' => "tʂə",
            '是' => "ʂɨ",
            '声' => "ʂəŋ",
            '音' => "in",
            '觉' => "tɕɥe",
            '得' => "tə",
            '听' => "tʰiŋ",
            '起' => "tɕʰi",
            '来' => "laɪ",
            '怎' => "tsən",
            '么' => "mə",
            '样' => "jaŋ",
            '今' => "tɕin",
            '天' => "tʰjɛn",
            '过' => "kwo",
            '呢' => "nə",
            '吗' => "ma",
            '个' => "kə",
            '人' => "ɻən",
            '大' => "ta",
            '小' => "ɕjaʊ",
            '中' => "tʂʊŋ",
            '国' => "kwo",
            '文' => "wən",
            '话' => "xwa",
            '说' => "ʂwo",
            '看' => "kʰan",
            '想' => "ɕjaŋ",
            '要' => "jaʊ",
            '有' => "joʊ",
            '没' => "meɪ",
            '不' => "pu",
            '在' => "tsaɪ",
            '和' => "xə",
            '了' => "lə",
            '很' => "xən",
            '也' => "jɛ",
            '都' => "toʊ",
            '会' => "xweɪ",
            '可' => "kʰə",
            '以' => "i",
            '请' => "tɕʰiŋ",
            '谢' => "ɕjɛ",
            '对' => "tweɪ",
            '欢' => "xwan",
            '迎' => "jiŋ",
            '测' => "tsʰə",
            '试' => "ʂɨ",
            '语' => "y",
            '言' => "jɛn",
            '翻' => "fan",
            '译' => "i",
            '字' => "tsɨ",
            '幕' => "mu",
            '一' => "i",
            '二' => "ɚ",
            '三' => "san",
            '四' => "sɨ",
            '五' => "wu",
            '六' => "ljoʊ",
            '七' => "tɕʰi",
            '八' => "pa",
            '九' => "tɕjoʊ",
            '十' => "ʂɨ",
            '係' => "xɐɪ",
            '點' => "tjɛn",
            '呀' => "ja",
            _ => {
                if let Some(p) = normalize_fullwidth_punct(ch) {
                    out.push(p);
                }
                continue;
            }
        };
        if !out.is_empty() && !out.ends_with(' ') {
            out.push(' ');
        }
        out.push_str(ipa);
    }
    out
}

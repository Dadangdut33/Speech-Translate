use icu_segmenter::WordSegmenter;
use uroman::{Uroman, rom_format};

/// MMS has a romanized lowercase alphabet with no word delimiter. Keep
/// original spans for output, using ICU dictionaries for unspaced scripts.
pub(super) fn pieces<'a>(
    text: &'a str,
    language: &str,
    multilingual: bool,
) -> Vec<(&'a str, String)> {
    if !multilingual {
        return text
            .split_whitespace()
            .map(|token| {
                let letters = token
                    .chars()
                    .map(|c| {
                        if c == '’' {
                            '\''
                        } else {
                            c.to_ascii_uppercase()
                        }
                    })
                    .filter(|c| c.is_alphanumeric() || *c == '\'')
                    .collect();
                (token, letters)
            })
            .collect();
    }
    let lang = language
        .split(['-', '_'])
        .next()
        .unwrap_or_default()
        .to_ascii_lowercase();
    let code = match lang.as_str() {
        "ja" | "japanese" => Some("jpn"),
        "zh" | "chinese" => Some("zho"),
        "ko" | "korean" => Some("kor"),
        "ar" => Some("ara"),
        "hi" => Some("hin"),
        "vi" => Some("vie"),
        "uk" => Some("ukr"),
        "ru" => Some("rus"),
        x if x.len() == 3 => Some(x),
        _ => None,
    };
    let romanizer = Uroman::new();
    let mut result = Vec::new();
    let segmenter = WordSegmenter::new_auto(Default::default());
    for part in text.split_whitespace() {
        let mut encode = |token: &'a str| {
            let roman = romanizer
                .romanize_string::<rom_format::Str>(token, code)
                .to_string();
            let letters = roman
                .chars()
                .map(|c| c.to_ascii_lowercase())
                .filter(|c| c.is_alphanumeric() || *c == '\'')
                .collect();
            result.push((token, letters));
        };
        if part
            .chars()
            .any(|c| matches!(c, 'ぁ'..='ヿ'|'㐀'..='鿿'|'ก'..='໿'|'က'..='႟'|'ក'..='៿'|'𠀀'..='𯨟'))
        {
            let mut start = 0;
            for (end, kind) in segmenter.segment_str(part).iter_with_word_type() {
                if kind.is_word_like() {
                    encode(&part[start..end]);
                }
                start = end;
            }
        } else {
            encode(part);
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn preserves_original_accents_and_script() {
        let words = pieces("École déjà!", "fr", true);
        assert_eq!(words, [("École", "ecole".into()), ("déjà!", "deja".into())]);
        let han = pieces("你好世界", "zh", true);
        assert_eq!(
            han.iter().map(|(word, _)| *word).collect::<String>(),
            "你好世界"
        );
        let ja = pieces("こんにちは世界", "ja", true);
        assert_eq!(ja[0].0, "こんにちは");
        assert_eq!(ja[1].0, "世界");
        assert!(han.iter().all(|(_, s)| !s.is_empty() && s.is_ascii()));
        assert_eq!(
            pieces("Hello world!", "en", false)[1],
            ("world!", "WORLD".into())
        );
    }
}

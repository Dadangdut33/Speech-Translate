use super::PiperVoiceMeta;

/// Convert IPA (or raw NFD text for `phoneme_type == "text"`) into Piper VITS token IDs.
/// Supports:
/// - Multi-character `phoneme_id_map` keys / Piper 1.5.0 `vowel_clusters` (`aɪ`, `aʊ`, `ɔɪ`, `eɪ`, `oʊ`)
/// - Unicode NFD decomposition (`ç` -> `c\u{0327}`, nasal tildes `\u{0303}`, etc.)
/// - `phoneme_counts`-aware fallback remapping so untrained zero-count embeddings are never sent
pub(super) fn ipa_to_piper_ids(ipa: &str, meta: &PiperVoiceMeta) -> Vec<i64> {
    let pad = meta
        .phoneme_id_map
        .get("_")
        .and_then(|v| v.first())
        .copied()
        .unwrap_or(0);
    let bos = meta
        .phoneme_id_map
        .get("^")
        .and_then(|v| v.first())
        .copied()
        .unwrap_or(1);
    let eos = meta
        .phoneme_id_map
        .get("$")
        .and_then(|v| v.first())
        .copied()
        .unwrap_or(2);

    // Only merge configured clusters. A shared vocabulary may contain
    // symbols that a particular voice never used during training.
    let mut multi_keys: Vec<String> = meta
        .vowel_clusters
        .iter()
        .map(|parts| parts.concat())
        .filter(|k| {
            k.chars().count() > 1 && meta.phoneme_id_map.contains_key(k) && meta.is_trained(k)
        })
        .collect();
    multi_keys.sort_by(|a, b| b.len().cmp(&a.len()).then_with(|| a.cmp(b)));

    let normalized = icu_normalizer::DecomposingNormalizerBorrowed::new_nfd().normalize(ipa);
    let mut phoneme_ids = Vec::<i64>::with_capacity(normalized.len() * 2 + 4);
    phoneme_ids.push(bos);
    if meta.pad_after_bos {
        phoneme_ids.push(pad);
    }

    let push_trained = |sym: &str, dest: &mut Vec<i64>| -> bool {
        if let Some(ids) = meta.phoneme_id_map.get(sym)
            && meta.is_trained(sym)
        {
            dest.extend_from_slice(ids);
            dest.push(pad);
            true
        } else {
            false
        }
    };
    let push_first_trained = |alts: &[&str], dest: &mut Vec<i64>| -> bool {
        for &alt in alts {
            if push_trained(alt, dest) {
                return true;
            }
        }
        false
    };

    let mut rest: &str = &normalized;
    while !rest.is_empty() {
        // 1. Longest-first multi-character phoneme key match (e.g. Piper 1.5.0 `aɪ`, `aʊ`, `eɪ`, `oʊ`, `ɔɪ`).
        let mut matched_multi = false;
        for key in &multi_keys {
            if let Some(after) = rest.strip_prefix(key.as_str()) {
                if let Some(ids) = meta.phoneme_id_map.get(key.as_str()) {
                    phoneme_ids.extend_from_slice(ids);
                    phoneme_ids.push(pad);
                }
                rest = after;
                matched_multi = true;
                break;
            }
        }
        if matched_multi {
            continue;
        }

        let mut chars = rest.chars();
        let Some(ch) = chars.next() else {
            break;
        };
        rest = chars.as_str();

        let mut buf = [0u8; 4];
        let key = ch.encode_utf8(&mut buf);

        // 2. Direct trained single-char match.
        if push_trained(key, &mut phoneme_ids) {
            continue;
        }

        // 3. Trained-phoneme-aware remapping (never emits untrained zero-count embeddings when a
        // trained equivalent exists in `phoneme_counts`).
        match ch {
            // Japanese Piper models (`ja_JP-kokoro-medium` etc.) use `#` for word boundaries instead of space.
            ' ' => {
                let _ = push_first_trained(&["#", ","], &mut phoneme_ids);
            }
            '!' => {
                let _ = push_first_trained(&[".", "?"], &mut phoneme_ids);
            }
            'ʥ' => {
                let _ = push_first_trained(&["d"], &mut phoneme_ids);
                let _ = push_first_trained(&["ʑ", "ʒ"], &mut phoneme_ids);
            }
            'ʨ' => {
                let _ = push_first_trained(&["t"], &mut phoneme_ids);
                let _ = push_first_trained(&["ɕ", "ʃ"], &mut phoneme_ids);
            }
            'ʦ' => {
                let _ = push_first_trained(&["t"], &mut phoneme_ids);
                let _ = push_first_trained(&["s"], &mut phoneme_ids);
            }
            'ʧ' => {
                let _ = push_first_trained(&["t"], &mut phoneme_ids);
                let _ = push_first_trained(&["ʃ", "ɕ"], &mut phoneme_ids);
            }
            'ʤ' => {
                let _ = push_first_trained(&["d"], &mut phoneme_ids);
                let _ = push_first_trained(&["ʒ", "ʑ"], &mut phoneme_ids);
            }
            'ɡ' => {
                let _ = push_first_trained(&["g"], &mut phoneme_ids);
            }
            'g' => {
                let _ = push_first_trained(&["ɡ"], &mut phoneme_ids);
            }
            'ʁ' => {
                let _ = push_first_trained(&["r", "ɾ", "ɹ", "ʀ"], &mut phoneme_ids);
            }
            'r' => {
                let _ = push_first_trained(&["ɹ", "ɾ", "ʁ"], &mut phoneme_ids);
            }
            'ɹ' => {
                let _ = push_first_trained(&["r", "ɾ", "ʁ"], &mut phoneme_ids);
            }
            'ɾ' => {
                let _ = push_first_trained(&["r", "ɹ"], &mut phoneme_ids);
            }
            'ɦ' => {
                let _ = push_first_trained(&["h"], &mut phoneme_ids);
            }
            'h' => {
                let _ = push_first_trained(&["ɦ"], &mut phoneme_ids);
            }
            'ɲ' => {
                let _ = push_first_trained(&["n"], &mut phoneme_ids);
                let _ = push_first_trained(&["ʲ"], &mut phoneme_ids);
            }
            'ɕ' => {
                let _ = push_first_trained(&["ʃ", "s"], &mut phoneme_ids);
            }
            'ʑ' => {
                let _ = push_first_trained(&["ʒ", "z"], &mut phoneme_ids);
            }
            'ɯ' => {
                let _ = push_first_trained(&["u", "ʊ"], &mut phoneme_ids);
            }
            'ɴ' => {
                let _ = push_first_trained(&["n", "ŋ"], &mut phoneme_ids);
            }
            'ɸ' => {
                let _ = push_first_trained(&["f", "h"], &mut phoneme_ids);
            }
            'a' => {
                let _ = push_first_trained(&["ɑ", "æ", "ʌ"], &mut phoneme_ids);
            }
            'e' => {
                let _ = push_first_trained(&["ɛ", "ə"], &mut phoneme_ids);
            }
            'o' => {
                let _ = push_first_trained(&["ɔ", "oʊ", "ə"], &mut phoneme_ids);
            }
            'ø' => {
                let _ = push_first_trained(&["œ", "ə", "e"], &mut phoneme_ids);
            }
            'ʏ' => {
                let _ = push_first_trained(&["ɪ", "ʊ", "y"], &mut phoneme_ids);
            }
            'ɐ' => {
                let _ = push_first_trained(&["ə", "ɑ", "ʌ"], &mut phoneme_ids);
            }
            'ᵻ' => {
                let _ = push_first_trained(&["ɪ", "ə"], &mut phoneme_ids);
            }
            _ => {}
        }
    }
    if phoneme_ids.len() <= 1 + usize::from(meta.pad_after_bos) {
        return Vec::new();
    }
    phoneme_ids.push(eos);
    phoneme_ids
}

//! Local Piper VITS ONNX neural TTS synthesis powered by dynamic ONNX Runtime (`ort`).
//! Reads each voice's companion `.onnx.json` (`phoneme_type`, `phoneme_id_map`, `vowel_clusters`,
//! `phoneme_counts`, `audio.sample_rate`, `inference` scales, and multi-speaker `speaker_id_map`)
//! so both Piper 1.2.x and Piper 1.5.x (`vowel_clusters` + NFD) voices synthesize accurately.
use crate::onnx_runtime::with_cached_session;
use crate::phonemizer::{PhonemizerBackend, PhonemizerOptions, text_to_ipa_with_options};
use crate::{SynthesizedAudio, TtsError, play_speech};
use ort::value::{DynValue, Tensor};
use serde::Deserialize;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Deserialize)]
struct RawPiperAudio {
    #[serde(default = "default_sample_rate")]
    sample_rate: u32,
}

fn default_sample_rate() -> u32 {
    22_050
}

#[derive(Debug, Clone, Deserialize)]
struct RawPiperInference {
    #[serde(default = "default_noise_scale")]
    noise_scale: f32,
    #[serde(default = "default_length_scale")]
    length_scale: f32,
    #[serde(default = "default_noise_w")]
    noise_w: f32,
}

fn default_noise_scale() -> f32 {
    0.667
}
fn default_length_scale() -> f32 {
    1.0
}
fn default_noise_w() -> f32 {
    0.8
}

impl Default for RawPiperInference {
    fn default() -> Self {
        Self {
            noise_scale: default_noise_scale(),
            length_scale: default_length_scale(),
            noise_w: default_noise_w(),
        }
    }
}

#[derive(Debug, Clone, Default, Deserialize)]
struct RawPiperEspeak {
    #[serde(default)]
    voice: String,
}

fn default_phoneme_type() -> String {
    "espeak".into()
}

#[derive(Debug, Clone, Deserialize)]
struct RawPiperConfig {
    #[serde(default = "default_raw_audio")]
    audio: RawPiperAudio,
    #[serde(default)]
    inference: RawPiperInference,
    #[serde(default)]
    espeak: RawPiperEspeak,
    #[serde(default = "default_phoneme_type")]
    phoneme_type: String,
    #[serde(default = "default_num_speakers")]
    num_speakers: usize,
    #[serde(default)]
    speaker_id_map: BTreeMap<String, i64>,
    #[serde(default)]
    phoneme_id_map: BTreeMap<String, Vec<i64>>,
    #[serde(default)]
    piper_version: String,
    #[serde(default)]
    phoneme_counts: BTreeMap<String, u64>,
    #[serde(default)]
    vowel_clusters: Vec<Vec<String>>,
}

fn default_raw_audio() -> RawPiperAudio {
    RawPiperAudio {
        sample_rate: default_sample_rate(),
    }
}

fn default_num_speakers() -> usize {
    1
}

/// Parsed metadata from a Piper voice's `.onnx.json` config file.
#[derive(Debug, Clone)]
pub struct PiperVoiceMeta {
    pub sample_rate: u32,
    pub noise_scale: f32,
    pub length_scale: f32,
    pub noise_w: f32,
    pub espeak_voice: String,
    pub phoneme_type: String,
    pub num_speakers: usize,
    pub speaker_id_map: BTreeMap<String, i64>,
    pub phoneme_id_map: BTreeMap<String, Vec<i64>>,
    pub pad_after_bos: bool,
    pub phoneme_counts: BTreeMap<String, u64>,
    pub vowel_clusters: Vec<Vec<String>>,
}

impl PiperVoiceMeta {
    /// Locate and parse the `.onnx.json` companion file for `model_path`.
    pub fn load_for_onnx(model_path: &Path) -> Option<Self> {
        let json_path = find_piper_config_json(model_path)?;
        let raw = std::fs::read_to_string(&json_path).ok()?;
        let parsed: RawPiperConfig = serde_json::from_str(&raw).ok()?;
        Some(Self {
            sample_rate: parsed.audio.sample_rate.max(8_000),
            noise_scale: parsed.inference.noise_scale,
            length_scale: parsed.inference.length_scale,
            noise_w: parsed.inference.noise_w,
            espeak_voice: parsed.espeak.voice,
            phoneme_type: parsed.phoneme_type,
            num_speakers: parsed.num_speakers.max(1),
            speaker_id_map: parsed.speaker_id_map,
            phoneme_id_map: parsed.phoneme_id_map,
            // Piper 1.3+ inserts a pad after BOS. Preserve the original 1.2 format.
            pad_after_bos: parsed
                .piper_version
                .trim_start_matches('v')
                .split_once('.')
                .and_then(|(major, rest)| {
                    Some((
                        major.parse::<u32>().ok()?,
                        rest.split('.').next()?.parse::<u32>().ok()?,
                    ))
                })
                .is_some_and(|version| version >= (1, 3))
                || !parsed.vowel_clusters.is_empty(),
            phoneme_counts: parsed.phoneme_counts,
            vowel_clusters: parsed.vowel_clusters,
        })
    }

    /// Return ordered speaker labels if this is a multi-speaker Piper model.
    pub fn speaker_names(&self) -> Vec<String> {
        if self.num_speakers <= 1 {
            return Vec::new();
        }
        if !self.speaker_id_map.is_empty() {
            let mut pairs: Vec<(i64, String)> = self
                .speaker_id_map
                .iter()
                .map(|(k, &v)| (v, k.clone()))
                .collect();
            pairs.sort_by_key(|(id, _)| *id);
            return pairs.into_iter().map(|(_, name)| name).collect();
        }
        (0..self.num_speakers)
            .map(|i| format!("Speaker {i}"))
            .collect()
    }

    pub fn resolve_speaker_id(&self, speaker: Option<&str>) -> i64 {
        let Some(name) = speaker.map(str::trim).filter(|s| !s.is_empty()) else {
            return 0;
        };
        if let Some(&id) = self.speaker_id_map.get(name) {
            return id;
        }
        if let Some(num) = name
            .strip_prefix("Speaker ")
            .and_then(|s| s.parse::<i64>().ok())
        {
            return num.clamp(0, (self.num_speakers.saturating_sub(1)) as i64);
        }
        name.parse::<i64>().unwrap_or(0)
    }

    /// Whether a phoneme symbol was actually observed during training (if `phoneme_counts` is
    /// present in `.onnx.json`, zero-count symbols have untrained embeddings and must be remapped).
    pub fn is_trained(&self, sym: &str) -> bool {
        self.phoneme_counts.is_empty() || self.phoneme_counts.get(sym).copied().unwrap_or(0) > 0
    }
}

pub fn find_piper_config_json(model_path: &Path) -> Option<PathBuf> {
    let direct = PathBuf::from(format!("{}.json", model_path.display()));
    if direct.is_file() {
        return Some(direct);
    }
    let dir = model_path.parent()?;
    let mut configs = std::fs::read_dir(dir).ok()?.flatten().filter_map(|entry| {
        let p = entry.path();
        p.file_name()
            .and_then(|n| n.to_str())
            .is_some_and(|n| n.ends_with(".onnx.json"))
            .then_some(p)
    });
    let only = configs.next()?;
    configs.next().is_none().then_some(only)
}

#[derive(Clone)]
pub struct PiperTts {
    pub onnx_dylib: Option<PathBuf>,
    pub model_path: Option<PathBuf>,
    pub speaker: Option<String>,
    pub use_model_defaults: bool,
    pub length_scale: f32,
    pub noise_scale: f32,
    pub noise_w: f32,
    pub sentence_silence_ms: u32,
    pub prefer_gpu: bool,
    pub phonemizer: PhonemizerOptions,
}

impl PiperTts {
    pub fn validate(&self) -> Result<(), TtsError> {
        if self.onnx_dylib.as_ref().is_none_or(|p| !p.is_file()) {
            return Err(TtsError::Synthesis(
                "Install ONNX Runtime in Settings -> TTS / S2S first.".into(),
            ));
        }
        let Some(model_path) = self.model_path.as_ref().filter(|p| p.is_file()) else {
            return Err(TtsError::ModelNotInstalled(
                "Download the selected Piper voice in Models & Weights first.".into(),
            ));
        };
        if find_piper_config_json(model_path).is_none() {
            return Err(TtsError::Synthesis(
                "Missing companion .onnx.json configuration file for this Piper voice.".into(),
            ));
        }
        Ok(())
    }

    pub async fn speak(
        &self,
        text: &str,
        speed: f32,
        output_device: Option<String>,
    ) -> Result<(), TtsError> {
        let audio = self.synthesize(text, speed).await?;
        play_speech(audio, output_device).await
    }

    pub async fn synthesize(&self, text: &str, speed: f32) -> Result<SynthesizedAudio, TtsError> {
        self.validate()?;
        let trimmed = text.trim();
        if trimmed.is_empty() {
            return Err(TtsError::Synthesis("Enter text to speak.".into()));
        }
        let engine = self.clone();
        let text_owned = trimmed.to_owned();
        tokio::task::spawn_blocking(move || synthesize_sync(&engine, &text_owned, speed))
            .await
            .map_err(|e| TtsError::Synthesis(e.to_string()))?
    }
}

fn split_piper_sentences(text: &str) -> Vec<String> {
    let mut sentences = Vec::new();
    let mut cur = String::new();
    let mut chars = text.chars().peekable();
    while let Some(ch) = chars.next() {
        let numeric = ch == '.'
            && cur.ends_with(char::is_numeric)
            && chars.peek().is_some_and(|c| c.is_numeric());
        cur.push(ch);
        if numeric
            || (matches!(ch, '.' | '?' | '!') && matches!(chars.peek(), Some('.' | '?' | '!')))
        {
            continue;
        }
        if matches!(ch, '.' | '!' | '?' | '。' | '！' | '？' | '\n') {
            let trimmed = cur.trim();
            if !trimmed.is_empty() {
                sentences.push(trimmed.to_string());
            }
            cur.clear();
        }
    }
    let tail = cur.trim();
    if !tail.is_empty() {
        sentences.push(tail.to_string());
    }
    if sentences.is_empty() && !text.trim().is_empty() {
        sentences.push(text.trim().to_string());
    }
    sentences
}

mod tokens;
use tokens::ipa_to_piper_ids;

fn synthesize_sync(
    engine: &PiperTts,
    text: &str,
    speed: f32,
) -> Result<SynthesizedAudio, TtsError> {
    let (Some(dylib), Some(model_path)) = (&engine.onnx_dylib, &engine.model_path) else {
        return Err(TtsError::ModelNotInstalled("Piper".into()));
    };
    let speaker = engine.speaker.as_deref();
    let phonemizer = &engine.phonemizer;
    let prefer_gpu = engine.prefer_gpu;
    let sentence_silence_ms = engine.sentence_silence_ms.min(1500);
    let meta = PiperVoiceMeta::load_for_onnx(model_path).ok_or_else(|| {
        TtsError::Synthesis("Failed to parse Piper .onnx.json configuration.".into())
    })?;

    let ptype = meta.phoneme_type.trim().to_ascii_lowercase();
    if !matches!(ptype.as_str(), "espeak" | "text" | "japanese") {
        return Err(TtsError::Synthesis(format!(
            "This Piper model requires the unsupported '{ptype}' phonemizer. Choose an eSpeak, text or Japanese model."
        )));
    }
    let lang_hint = if meta.espeak_voice.is_empty() {
        if ptype == "japanese" { "ja" } else { "en-us" }
    } else {
        &meta.espeak_voice
    };

    if ptype == "espeak"
        && phonemizer.backend == PhonemizerBackend::EspeakNg
        && !crate::phonemizer::espeak_ng_available_for(phonemizer)
    {
        return Err(TtsError::Synthesis(
            "eSpeak NG phonemizer is selected, but espeak-ng was not found. Install the eSpeak NG runtime pack above or switch Phonemizer to Auto.".into(),
        ));
    }

    // Synthesize sentence-by-sentence just like official rhasspy/piper for clean prosody & timing.
    let sentences = split_piper_sentences(text);
    let mut sentence_ids: Vec<Vec<i64>> = Vec::with_capacity(sentences.len());
    for sent in &sentences {
        let phonemes = if ptype == "text" {
            // Text-codepoint Piper models (e.g. Swahili/Nepali) take raw NFD characters directly.
            sent.clone()
        } else if ptype == "japanese" {
            let mut ja_opts = phonemizer.clone();
            if ja_opts.backend == PhonemizerBackend::Auto {
                ja_opts.backend = PhonemizerBackend::Builtin;
            }
            text_to_ipa_with_options(sent, "ja", &ja_opts)
        } else {
            text_to_ipa_with_options(sent, lang_hint, phonemizer)
        };
        if phonemes.trim().is_empty() && sent.chars().any(char::is_alphanumeric) {
            return Err(TtsError::Synthesis(format!(
                "No pronunciation for '{lang_hint}'. Check the selected eSpeak NG binary, language and data files."
            )));
        }
        let ids = ipa_to_piper_ids(&phonemes, &meta);
        tracing::debug!(
            target: "st_tts::piper",
            lang_hint,
            phoneme_type = %meta.phoneme_type,
            espeak_ng = crate::phonemizer::espeak_ng_available_for(phonemizer),
            symbol_count = phonemes.chars().count(),
            token_count = ids.len(),
            "Prepared Piper phoneme sequence"
        );
        if ids.len() > 2 && phonemes.chars().any(char::is_alphanumeric) {
            sentence_ids.push(ids);
        }
    }

    if sentence_ids.is_empty() {
        tracing::warn!(
            target: "st_tts::piper",
            model = %model_path.display(),
            lang_hint,
            phoneme_type = %meta.phoneme_type,
            espeak_ng = crate::phonemizer::espeak_ng_available_for(phonemizer),
            "Piper phonemizer produced zero matching vocabulary tokens"
        );
        return Err(TtsError::Synthesis(format!(
            "No speakable phonemes matched this Piper voice's vocabulary (lang='{lang_hint}', espeak-ng={}).",
            if crate::phonemizer::espeak_ng_available_for(phonemizer) {
                "installed"
            } else {
                "not installed"
            }
        )));
    }

    let (length, noise, noise_w) = if engine.use_model_defaults {
        (meta.length_scale, meta.noise_scale, meta.noise_w)
    } else {
        (engine.length_scale, engine.noise_scale, engine.noise_w)
    };
    let scales = vec![
        noise.clamp(0.0, 1.5),
        (length / speed.clamp(0.5, 2.0)).clamp(0.25, 3.0),
        noise_w.clamp(0.0, 1.5),
    ];
    let speaker_id = meta.resolve_speaker_id(speaker);
    let pause_samples = (meta.sample_rate as usize * sentence_silence_ms as usize) / 1000;
    let total_sents = sentence_ids.len();

    let pcm_mono = with_cached_session(dylib, model_path, prefer_gpu, |session| {
        let has_sid = session.inputs().iter().any(|o| o.name() == "sid");
        let input_name = session
            .inputs()
            .iter()
            .find(|o| o.name() == "input" || o.name() == "input_ids")
            .map(|o| o.name().to_string())
            .unwrap_or_else(|| "input".to_string());

        let mut out_pcm = Vec::<f32>::new();
        for (idx, phoneme_ids) in sentence_ids.into_iter().enumerate() {
            let seq_len = phoneme_ids.len();
            let input_tensor: DynValue = Tensor::from_array((vec![1usize, seq_len], phoneme_ids))
                .map_err(|e| TtsError::Synthesis(format!("Piper input tensor error: {e}")))?
                .into_dyn();
            let len_tensor: DynValue = Tensor::from_array((vec![1usize], vec![seq_len as i64]))
                .map_err(|e| TtsError::Synthesis(format!("Piper input_lengths tensor error: {e}")))?
                .into_dyn();
            let scales_tensor: DynValue = Tensor::from_array((vec![3usize], scales.clone()))
                .map_err(|e| TtsError::Synthesis(format!("Piper scales tensor error: {e}")))?
                .into_dyn();

            let mut feed: Vec<(String, DynValue)> = vec![
                (input_name.clone(), input_tensor),
                ("input_lengths".to_string(), len_tensor),
                ("scales".to_string(), scales_tensor),
            ];
            if has_sid || meta.num_speakers > 1 {
                let sid_tensor: DynValue = Tensor::from_array((vec![1usize], vec![speaker_id]))
                    .map_err(|e| TtsError::Synthesis(format!("Piper sid tensor error: {e}")))?
                    .into_dyn();
                feed.push(("sid".to_string(), sid_tensor));
            }

            let outputs = session
                .run(feed)
                .map_err(|e| TtsError::Synthesis(format!("Piper ONNX inference failed: {e}")))?;
            let (_, samples) = outputs[0]
                .try_extract_tensor::<f32>()
                .map_err(|e| TtsError::Synthesis(format!("Piper audio output error: {e}")))?;
            out_pcm.extend_from_slice(samples);
            if idx + 1 < total_sents && pause_samples > 0 {
                out_pcm.resize(out_pcm.len() + pause_samples, 0.0);
            }
        }
        Ok(out_pcm)
    })?;

    Ok(SynthesizedAudio {
        pcm_mono,
        sample_rate: meta.sample_rate,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preserve_numbers_and_group_sentence_punctuation() {
        assert_eq!(
            split_piper_sentences("3.14?! Yes... 本当？"),
            ["3.14?!", "Yes...", "本当？"]
        );
    }

    #[test]
    fn piper_1_5_matches_multi_char_vowel_clusters_and_avoids_untrained_tokens() {
        let mut id_map = BTreeMap::new();
        id_map.insert("_".into(), vec![0]);
        id_map.insert("^".into(), vec![1]);
        id_map.insert("$".into(), vec![2]);
        id_map.insert(" ".into(), vec![3]);
        id_map.insert("a".into(), vec![14]);
        id_map.insert("e".into(), vec![18]);
        id_map.insert("h".into(), vec![20]);
        id_map.insert("l".into(), vec![24]);
        id_map.insert("m".into(), vec![25]);
        id_map.insert("o".into(), vec![27]);
        id_map.insert("r".into(), vec![30]);
        id_map.insert("ə".into(), vec![59]);
        id_map.insert("ɪ".into(), vec![74]);
        id_map.insert("ɹ".into(), vec![88]);
        id_map.insert("ʊ".into(), vec![100]);
        id_map.insert("ˈ".into(), vec![120]);
        id_map.insert("aɪ".into(), vec![161]);
        id_map.insert("oʊ".into(), vec![165]);

        // Mirror real en_US-amy-medium.onnx.json: `a`, `e`, `o`, `r` have count 0!
        let mut counts = BTreeMap::new();
        for k in [" ", "h", "l", "m", "ə", "ɪ", "ɹ", "ʊ", "ˈ", "aɪ", "oʊ"] {
            counts.insert(k.to_string(), 100);
        }

        let meta = PiperVoiceMeta {
            sample_rate: 22_050,
            noise_scale: 0.5,
            length_scale: 1.0,
            noise_w: 0.333,
            espeak_voice: "en-us".into(),
            phoneme_type: "espeak".into(),
            num_speakers: 1,
            speaker_id_map: BTreeMap::new(),
            phoneme_id_map: id_map,
            pad_after_bos: true,
            phoneme_counts: counts,
            vowel_clusters: vec![vec!["a".into(), "ɪ".into()], vec!["o".into(), "ʊ".into()]],
        };

        let ids = ipa_to_piper_ids("həlˈoʊ maɪ r", &meta);
        assert_eq!(&ids[..4], &[1, 0, 20, 0]);
        assert!(ipa_to_piper_ids("☃", &meta).is_empty());
        assert!(
            ids.contains(&165),
            "must match oʊ cluster token 165: {ids:?}"
        );
        assert!(
            ids.contains(&161),
            "must match aɪ cluster token 161: {ids:?}"
        );
        assert!(
            ids.contains(&88),
            "untrained 'r' must remap to trained 'ɹ' (88): {ids:?}"
        );
        assert!(
            !ids.contains(&14),
            "must never emit untrained 'a' (14): {ids:?}"
        );
        assert!(
            !ids.contains(&27),
            "must never emit untrained 'o' (27): {ids:?}"
        );
        assert!(
            !ids.contains(&30),
            "must never emit untrained 'r' (30): {ids:?}"
        );
    }

    #[test]
    fn piper_nfd_decomposes_cedilla_and_remaps_german_r() {
        let mut id_map = BTreeMap::new();
        id_map.insert("_".into(), vec![0]);
        id_map.insert("^".into(), vec![1]);
        id_map.insert("$".into(), vec![2]);
        id_map.insert("c".into(), vec![16]);
        id_map.insert("r".into(), vec![30]);
        id_map.insert("ç".into(), vec![40]);
        id_map.insert("ʁ".into(), vec![94]);
        id_map.insert("\u{0327}".into(), vec![140]);

        let mut counts = BTreeMap::new();
        counts.insert("c".into(), 8648);
        counts.insert("\u{0327}".into(), 8648);
        counts.insert("r".into(), 13098);

        let meta = PiperVoiceMeta {
            sample_rate: 22_050,
            noise_scale: 0.5,
            length_scale: 1.0,
            noise_w: 0.333,
            espeak_voice: "de".into(),
            phoneme_type: "espeak".into(),
            num_speakers: 1,
            speaker_id_map: BTreeMap::new(),
            phoneme_id_map: id_map,
            pad_after_bos: true,
            phoneme_counts: counts,
            vowel_clusters: Vec::new(),
        };

        let ids = ipa_to_piper_ids("çʁ", &meta);
        assert!(
            ids.contains(&16) && ids.contains(&140),
            "ç must NFD-decompose to c + combining cedilla: {ids:?}"
        );
        assert!(
            ids.contains(&30),
            "untrained ʁ must remap to trained r (30): {ids:?}"
        );
        assert!(!ids.contains(&40) && !ids.contains(&94));
    }

    #[test]
    fn japanese_text_maps_against_piper_ja_kokoro_vocab() {
        let ipa = crate::phonemizer::text_to_ipa(
            "こんにちは。私の声はこのように聞こえます。いかがですか？",
            "ja",
        );
        let ja_vocab = [
            "a", "b", "d", "e", "h", "i", "j", "k", "m", "n", "o", "p", "s", "t", "v", "w", "z",
            "ɕ", "ɡ", "ɯ", "ɴ", "ɸ", "ɾ", "ʑ", "ʔ", "ʲ", ".", ",", "?", "!", " ",
        ];
        let matched = ipa
            .chars()
            .filter(|ch| {
                let mut buf = [0u8; 4];
                let sym: &str = ch.encode_utf8(&mut buf);
                ja_vocab.contains(&sym)
            })
            .count();
        assert!(
            matched >= 25,
            "expected >=25 matched Japanese Piper phonemes, got {matched} from ipa={ipa}"
        );
    }
}

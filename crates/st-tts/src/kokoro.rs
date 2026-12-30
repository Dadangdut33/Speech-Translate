//! Local Kokoro-82M ONNX neural TTS synthesis powered by dynamic ONNX Runtime (`ort`).
//! Uses official Kokoro v1.0 IPA token IDs, auto-cached `voices/<id>.bin` style embeddings
//! (`[N, 1, 256]` float32), and outputs 24 kHz mono PCM directly to `st_audio`.
use crate::onnx_runtime::with_cached_session;
use crate::phonemizer::{
    PhonemizerBackend, PhonemizerOptions, espeak_ng_available_for,
    text_to_kokoro_phonemes_with_options,
};
use crate::{SynthesizedAudio, TtsError, play_speech};
use ort::value::{DynValue, Tensor};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::Duration;

pub const SAMPLE_RATE: u32 = 24_000;
const STYLE_DIM: usize = 256;
const MAX_TOKENS_PER_CHUNK: usize = 480;
const DEFAULT_VOICE_REPO: &str = "onnx-community/Kokoro-82M-v1.0-ONNX";

/// Complete list of official Kokoro-82M v1.0 voice embeddings from `onnx-community/Kokoro-82M-v1.0-ONNX`.
pub const KOKORO_DEFAULT_VOICES: &[&str] = &[
    "af_heart",
    "af_alloy",
    "af_aoede",
    "af_bella",
    "af_jessica",
    "af_kore",
    "af_nicole",
    "af_nova",
    "af_river",
    "af_sarah",
    "af_sky",
    "am_adam",
    "am_echo",
    "am_eric",
    "am_fenrir",
    "am_liam",
    "am_michael",
    "am_onyx",
    "am_puck",
    "am_santa",
    "bf_alice",
    "bf_emma",
    "bf_isabella",
    "bf_lily",
    "bm_daniel",
    "bm_fable",
    "bm_george",
    "bm_lewis",
    "ef_dora",
    "em_alex",
    "em_santa",
    "ff_siwis",
    "hf_alpha",
    "hf_beta",
    "hm_omega",
    "hm_psi",
    "if_sara",
    "im_nicola",
    "jf_alpha",
    "jf_gongitsune",
    "jf_nezumi",
    "jf_tebukuro",
    "jm_kumo",
    "pf_dora",
    "pm_alex",
    "pm_santa",
    "zf_xiaobei",
    "zf_xiaoni",
    "zf_xiaoxiao",
    "zf_xiaoyi",
    "zm_yunjian",
    "zm_yunxi",
    "zm_yunxia",
    "zm_yunyang",
];

/// Extract the bare voice ID (e.g. `"af_heart"`) from either `"af_heart"` or `"af_heart (English US Female)"`.
pub fn kokoro_voice_id(raw: &str) -> &str {
    raw.split_whitespace().next().unwrap_or("af_heart").trim()
}

/// Infer the phonemizer language code from a Kokoro voice prefix (`af_`->`en-us`, `bf_`->`en-gb`, `jf_`->`ja`, etc.).
pub fn kokoro_voice_lang(voice_id: &str) -> &'static str {
    let id = kokoro_voice_id(voice_id);
    match id.chars().next() {
        Some('a') => "en-us",
        Some('b') => "en-gb",
        Some('e') => "es",
        Some('f') => "fr",
        Some('h') => "hi",
        Some('i') => "it",
        Some('j') => "ja",
        Some('p') => "pt",
        Some('z') => "zh",
        _ => "en-us",
    }
}

/// Only switch speakers for languages with a matching Kokoro v1 voice.
fn matching_voice(current: &str, language: &str) -> Option<&'static str> {
    if !KOKORO_DEFAULT_VOICES.contains(&current) {
        return None;
    }
    let lang = crate::phonemizer::normalize_espeak_voice(language);
    let target = match lang.split('-').next()? {
        "en" if lang.starts_with("en-gb") => "bf_emma",
        "en" => "af_heart",
        "ja" => "jf_alpha",
        "zh" | "cmn" => "zf_xiaobei",
        "es" => "ef_dora",
        "fr" => "ff_siwis",
        "it" => "if_sara",
        "pt" => "pf_dora",
        "hi" => "hf_alpha",
        _ => return None,
    };
    let same_language =
        kokoro_voice_lang(current).split('-').next() == kokoro_voice_lang(target).split('-').next();
    let explicit_accent = matches!(
        language.to_ascii_lowercase().as_str(),
        "en-us" | "en_us" | "en-gb" | "en_gb"
    );
    (!same_language || (explicit_accent && kokoro_voice_lang(current) != lang)).then_some(target)
}

/// Format a Kokoro voice ID with a readable language/gender label (e.g. `"af_heart (English US Female)"`).
pub fn kokoro_voice_label(voice_id: &str) -> String {
    let id = kokoro_voice_id(voice_id);
    let mut chars = id.chars();
    let lang = match chars.next() {
        Some('a') => "English US",
        Some('b') => "English UK",
        Some('e') => "Spanish",
        Some('f') => "French",
        Some('h') => "Hindi",
        Some('i') => "Italian",
        Some('j') => "Japanese",
        Some('p') => "Portuguese",
        Some('z') => "Chinese",
        _ => return id.to_string(),
    };
    let gender = match chars.next() {
        Some('f') => "Female",
        Some('m') => "Male",
        _ => return id.to_string(),
    };
    format!("{id} ({lang} {gender})")
}

/// Dynamically determine the available Kokoro voices for the currently selected model:
/// 1. Prefer voices discovered directly from that model's Hugging Face repo or local `voices/` directory.
/// 2. Otherwise filter the official 54 Kokoro v1.0 voices to match the selected model's languages.
pub fn voices_for_kokoro_model(
    discovered_voices: Option<&[String]>,
    model_languages: &[String],
    local_voices_dir: Option<&Path>,
) -> Vec<String> {
    let mut list: Vec<String> = Vec::new();
    if let Some(dir) = local_voices_dir
        && let Ok(entries) = std::fs::read_dir(dir)
    {
        for entry in entries.flatten() {
            let p = entry.path();
            if p.extension().is_some_and(|e| e.eq_ignore_ascii_case("bin"))
                && let Some(stem) = p.file_stem().and_then(|s| s.to_str())
                && !stem.is_empty()
                && !list.iter().any(|v| v == stem)
            {
                list.push(stem.to_string());
            }
        }
    }
    if let Some(discovered) = discovered_voices {
        for v in discovered {
            let id = kokoro_voice_id(v);
            if !id.is_empty() && !list.iter().any(|x| x == id) {
                list.push(id.to_string());
            }
        }
    }
    if !list.is_empty() {
        // Filter legacy v0.19 voice file `af.bin` (no underscore) when official v1.0 voices exist,
        // so alphabetical sorting never selects the mismatched v0.19 embedding over `af_heart`.
        if list.iter().any(|v| v == "af_heart") {
            list.retain(|v| v != "af");
        }
        list.sort();
        return list;
    }

    let is_multi = model_languages.is_empty()
        || model_languages
            .iter()
            .any(|l| l == "auto" || l == "multilingual" || l == "universal")
        || model_languages.len() >= 4;
    if is_multi {
        return KOKORO_DEFAULT_VOICES
            .iter()
            .map(|&s| s.to_string())
            .collect();
    }
    let filtered: Vec<String> = KOKORO_DEFAULT_VOICES
        .iter()
        .filter(|&&v| {
            let vl = kokoro_voice_lang(v);
            let vl_base = vl.split('-').next().unwrap_or(vl);
            model_languages
                .iter()
                .any(|ml| ml.eq_ignore_ascii_case(vl_base) || ml.eq_ignore_ascii_case(vl))
        })
        .map(|&s| s.to_string())
        .collect();
    if filtered.is_empty() {
        KOKORO_DEFAULT_VOICES
            .iter()
            .map(|&s| s.to_string())
            .collect()
    } else {
        filtered
    }
}

pub struct KokoroTts {
    pub onnx_dylib: Option<PathBuf>,
    pub model_path: Option<PathBuf>,
    pub voices_cache_dir: PathBuf,
    pub voice_repo_id: Option<String>,
    pub hf_mirror: String,
    pub proxy: Option<String>,
    pub voice: String,
    pub phonemizer_lang: String,
    pub auto_match_voice: bool,
    pub prefer_gpu: bool,
    pub phonemizer: PhonemizerOptions,
}

impl KokoroTts {
    pub fn validate(&self) -> Result<(), TtsError> {
        if self.onnx_dylib.as_ref().is_none_or(|p| !p.is_file()) {
            return Err(TtsError::Synthesis(
                "Install ONNX Runtime in Settings -> TTS / S2S first.".into(),
            ));
        }
        if self.model_path.as_ref().is_none_or(|p| !p.is_file()) {
            return Err(TtsError::ModelNotInstalled(
                "Download the selected Kokoro-ONNX model in Models & Weights first.".into(),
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

        let mut voice_id = kokoro_voice_id(&self.voice).to_string();
        if voice_id == "af" && self.voice_repo_id.as_deref() == Some(DEFAULT_VOICE_REPO) {
            voice_id = "af_heart".to_string();
        }
        let explicit_lang = (!self.phonemizer_lang.starts_with("Automatic")
            && !self.phonemizer_lang.trim().is_empty())
        .then(|| self.phonemizer_lang.trim().to_string());
        if self.auto_match_voice
            && let Some(ref lang) = explicit_lang
            && let Some(target) = matching_voice(&voice_id, lang)
        {
            voice_id = target.to_owned();
        }
        let voice_bin = self.ensure_voice_bin(&voice_id).await?;
        let dylib = self.onnx_dylib.clone().unwrap();
        let model_path = self.model_path.clone().unwrap();
        let prefer_gpu = self.prefer_gpu;
        let lang_hint = explicit_lang.unwrap_or_else(|| kokoro_voice_lang(&voice_id).to_string());
        let phonemizer = self.phonemizer.clone();
        let text_owned = trimmed.to_string();
        let clamped_speed = speed.clamp(0.5, 2.0);

        tokio::task::spawn_blocking(move || {
            synthesize_sync(
                &dylib,
                &model_path,
                &voice_bin,
                &text_owned,
                &lang_hint,
                clamped_speed,
                prefer_gpu,
                &phonemizer,
            )
        })
        .await
        .map_err(|e| TtsError::Synthesis(e.to_string()))?
    }

    async fn ensure_voice_bin(&self, voice_id: &str) -> Result<PathBuf, TtsError> {
        // 1. Check next to the model file (e.g. `<model_dir>/voices/<voice>.bin`)
        if let Some(model_dir) = self.model_path.as_ref().and_then(|p| p.parent()) {
            let sibling = model_dir.join("voices").join(format!("{voice_id}.bin"));
            if sibling.is_file() {
                return Ok(sibling);
            }
        }
        // 2. Check shared cache (`<models_dir>/tts/kokoro-voices/<voice>.bin`)
        let cached = self.voices_cache_dir.join(format!("{voice_id}.bin"));
        if cached.is_file()
            && std::fs::metadata(&cached).is_ok_and(|m| m.len() >= (STYLE_DIM * 4) as u64)
        {
            return Ok(cached);
        }

        tokio::fs::create_dir_all(&self.voices_cache_dir)
            .await
            .map_err(|e| {
                TtsError::Synthesis(format!("Cannot create Kokoro voices cache folder: {e}"))
            })?;

        let base = if self.hf_mirror.trim().is_empty() {
            "https://huggingface.co"
        } else {
            self.hf_mirror.trim().trim_end_matches('/')
        };
        let mut repos = Vec::new();
        if let Some(repo) = self
            .voice_repo_id
            .as_deref()
            .filter(|r| !r.trim().is_empty())
        {
            repos.push(repo.to_string());
        }
        if !repos.iter().any(|r| r == DEFAULT_VOICE_REPO) {
            repos.push(DEFAULT_VOICE_REPO.to_string());
        }

        let mut builder = reqwest::Client::builder()
            .user_agent("SpeechTranslate/2")
            .timeout(Duration::from_secs(30));
        if let Some(p) = self.proxy.as_deref().filter(|p| !p.trim().is_empty()) {
            let proxy = reqwest::Proxy::all(p)
                .map_err(|e| TtsError::Synthesis(format!("Invalid proxy URL: {e}")))?;
            builder = builder.proxy(proxy);
        }
        let client = builder
            .build()
            .map_err(|e| TtsError::Synthesis(format!("HTTP client error: {e}")))?;

        let mut last_err = String::new();
        for repo in repos {
            let url = format!("{base}/{repo}/resolve/main/voices/{voice_id}.bin");
            match client.get(&url).send().await {
                Ok(resp) if resp.status().is_success() => {
                    let bytes = resp.bytes().await?;
                    if bytes.len() >= STYLE_DIM * 4 {
                        let tmp = cached.with_extension("bin.part");
                        tokio::fs::write(&tmp, &bytes).await.map_err(|e| {
                            TtsError::Synthesis(format!("Cannot write Kokoro voice file: {e}"))
                        })?;
                        let _ = tokio::fs::rename(&tmp, &cached).await;
                        return Ok(cached);
                    }
                    last_err = format!("Voice file '{voice_id}.bin' was unexpectedly empty.");
                }
                Ok(resp) => {
                    last_err = format!("HTTP {} fetching voices/{voice_id}.bin", resp.status());
                }
                Err(err) => {
                    last_err = err.to_string();
                }
            }
        }
        Err(TtsError::Synthesis(format!(
            "Could not download Kokoro voice embedding '{voice_id}.bin': {last_err}"
        )))
    }
}

fn load_kokoro_vocab(model_path: &Path) -> HashMap<char, i64> {
    // Allow custom Kokoro models to override vocabulary with a sibling `tokenizer.json`.
    if let Some(dir) = model_path.parent() {
        let tok_path = dir.join("tokenizer.json");
        if let Ok(raw) = std::fs::read_to_string(&tok_path)
            && let Ok(val) = serde_json::from_str::<serde_json::Value>(&raw)
            && let Some(vocab) = val["model"]["vocab"].as_object()
        {
            let mut map = HashMap::with_capacity(vocab.len());
            for (k, v) in vocab {
                let mut chars = k.chars();
                if let (Some(ch), None, Some(id)) = (chars.next(), chars.next(), v.as_i64()) {
                    map.insert(ch, id);
                }
            }
            if !map.is_empty() {
                return map;
            }
        }
    }
    OFFICIAL_KOKORO_VOCAB.iter().copied().collect()
}

fn load_voice_style_rows(voice_bin: &Path) -> Result<Vec<f32>, TtsError> {
    let bytes = std::fs::read(voice_bin).map_err(|e| {
        TtsError::Synthesis(format!(
            "Failed reading Kokoro voice embedding {}: {e}",
            voice_bin.display()
        ))
    })?;
    if bytes.len() < STYLE_DIM * 4 || bytes.len() % 4 != 0 {
        return Err(TtsError::Synthesis(format!(
            "Invalid Kokoro voice embedding file: {}",
            voice_bin.display()
        )));
    }
    let floats: Vec<f32> = bytes
        .as_chunks::<4>()
        .0
        .iter()
        .map(|&c| f32::from_le_bytes(c))
        .collect();
    Ok(floats)
}

#[allow(clippy::too_many_arguments)]
fn synthesize_sync(
    dylib: &Path,
    model_path: &Path,
    voice_bin: &Path,
    text: &str,
    lang_hint: &str,
    speed: f32,
    prefer_gpu: bool,
    phonemizer: &PhonemizerOptions,
) -> Result<SynthesizedAudio, TtsError> {
    let vocab = load_kokoro_vocab(model_path);
    let style_floats = load_voice_style_rows(voice_bin)?;
    let num_rows = style_floats.len() / STYLE_DIM;
    if num_rows == 0 {
        return Err(TtsError::Synthesis("Empty Kokoro voice embedding.".into()));
    }

    let voice_stem = voice_bin
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    let effective_lang = if (voice_stem.starts_with("bf_") || voice_stem.starts_with("bm_"))
        && (lang_hint.eq_ignore_ascii_case("en") || lang_hint.eq_ignore_ascii_case("en-us"))
    {
        "en-gb"
    } else {
        lang_hint
    };
    if phonemizer.backend == PhonemizerBackend::EspeakNg && !espeak_ng_available_for(phonemizer) {
        return Err(TtsError::Synthesis(
            "eSpeak NG phonemizer is selected, but espeak-ng was not found. Install the eSpeak NG runtime pack above or switch Phonemizer to Auto.".into(),
        ));
    }
    let ipa = text_to_kokoro_phonemes_with_options(text, effective_lang, phonemizer);
    tracing::debug!(
        target: "st_tts::kokoro",
        voice = %voice_stem,
        effective_lang,
        espeak_ng = espeak_ng_available_for(phonemizer),
        symbol_count = ipa.chars().count(),
        "Prepared Kokoro phoneme sequence"
    );
    let mut all_tokens: Vec<i64> = Vec::with_capacity(ipa.len());
    for ch in ipa.chars() {
        if let Some(&id) = vocab.get(&ch) {
            all_tokens.push(id);
        } else {
            // Map closely related IPA glyphs (e.g. Japanese ʑ -> ʥ/ʒ, ASCII g -> ɡ) when needed.
            let mapped = match ch {
                'ʑ' => vocab.get(&'ʥ').or_else(|| vocab.get(&'ʒ')).copied(),
                'g' => vocab.get(&'ɡ').copied(),
                'r' => vocab.get(&'ɾ').or_else(|| vocab.get(&'ɹ')).copied(),
                _ => None,
            };
            if let Some(id) = mapped {
                all_tokens.push(id);
            }
        }
    }
    if all_tokens.is_empty() || !ipa.chars().any(char::is_alphanumeric) {
        tracing::warn!(
            target: "st_tts::kokoro",
            lang_hint,
            espeak_ng = espeak_ng_available_for(phonemizer),
            ipa_len = ipa.len(),
            "Kokoro phonemizer produced zero vocabulary tokens"
        );
        return Err(TtsError::Synthesis(format!(
            "No speakable phonemes produced for the input text (lang='{lang_hint}', espeak-ng={}).",
            if espeak_ng_available_for(phonemizer) {
                "installed"
            } else {
                "not installed"
            }
        )));
    }

    let mut pcm_mono = Vec::<f32>::new();
    let chunks: Vec<&[i64]> = all_tokens.chunks(MAX_TOKENS_PER_CHUNK).collect();
    let pause_samples = (SAMPLE_RATE as usize) / 10; // 100ms pause between long chunks

    with_cached_session(dylib, model_path, prefer_gpu, |session| {
        let input_names: Vec<String> = session
            .inputs()
            .iter()
            .map(|o| o.name().to_string())
            .collect();
        let tokens_name = input_names
            .iter()
            .find(|n| n.as_str() == "input_ids" || n.as_str() == "tokens")
            .cloned()
            .unwrap_or_else(|| "input_ids".to_string());
        let style_name = input_names
            .iter()
            .find(|n| n.as_str() == "style")
            .cloned()
            .unwrap_or_else(|| "style".to_string());
        let speed_name = input_names.iter().find(|n| n.as_str() == "speed").cloned();

        for (idx, chunk) in chunks.iter().enumerate() {
            let row_idx = chunk.len().min(num_rows.saturating_sub(1));
            let row_start = row_idx * STYLE_DIM;
            let style_vec = style_floats[row_start..row_start + STYLE_DIM].to_vec();

            let mut padded = Vec::with_capacity(chunk.len() + 2);
            padded.push(0i64);
            padded.extend_from_slice(chunk);
            padded.push(0i64);
            let seq_len = padded.len();

            let tokens_tensor: DynValue = Tensor::from_array((vec![1usize, seq_len], padded))
                .map_err(|e| TtsError::Synthesis(format!("Kokoro input_ids tensor error: {e}")))?
                .into_dyn();
            let style_tensor: DynValue = Tensor::from_array((vec![1usize, STYLE_DIM], style_vec))
                .map_err(|e| TtsError::Synthesis(format!("Kokoro style tensor error: {e}")))?
                .into_dyn();

            let mut feed: Vec<(String, DynValue)> = vec![
                (tokens_name.clone(), tokens_tensor),
                (style_name.clone(), style_tensor),
            ];
            if let Some(ref s_name) = speed_name {
                let speed_tensor: DynValue = Tensor::from_array((vec![1usize], vec![speed]))
                    .map_err(|e| TtsError::Synthesis(format!("Kokoro speed tensor error: {e}")))?
                    .into_dyn();
                feed.push((s_name.clone(), speed_tensor));
            }

            let outputs = session
                .run(feed)
                .map_err(|e| TtsError::Synthesis(format!("Kokoro ONNX inference failed: {e}")))?;
            let (_, samples) = outputs[0]
                .try_extract_tensor::<f32>()
                .map_err(|e| TtsError::Synthesis(format!("Kokoro audio output error: {e}")))?;
            pcm_mono.extend_from_slice(samples);
            if idx + 1 < chunks.len() {
                pcm_mono.resize(pcm_mono.len() + pause_samples, 0.0);
            }
        }
        Ok(())
    })?;

    Ok(SynthesizedAudio {
        pcm_mono,
        sample_rate: SAMPLE_RATE,
    })
}

/// Official Kokoro-82M v1.0 IPA token vocabulary (`onnx-community/Kokoro-82M-v1.0-ONNX/tokenizer.json`).
const OFFICIAL_KOKORO_VOCAB: &[(char, i64)] = &[
    ('$', 0),
    (';', 1),
    (':', 2),
    (',', 3),
    ('.', 4),
    ('!', 5),
    ('?', 6),
    ('—', 9),
    ('…', 10),
    ('"', 11),
    ('(', 12),
    (')', 13),
    ('“', 14),
    ('”', 15),
    (' ', 16),
    ('\u{0303}', 17),
    ('ʣ', 18),
    ('ʥ', 19),
    ('ʦ', 20),
    ('ʨ', 21),
    ('ᵝ', 22),
    ('ꭧ', 23),
    ('A', 24),
    ('I', 25),
    ('O', 31),
    ('Q', 33),
    ('S', 35),
    ('T', 36),
    ('W', 39),
    ('Y', 41),
    ('ᵊ', 42),
    ('a', 43),
    ('b', 44),
    ('c', 45),
    ('d', 46),
    ('e', 47),
    ('f', 48),
    ('h', 50),
    ('i', 51),
    ('j', 52),
    ('k', 53),
    ('l', 54),
    ('m', 55),
    ('n', 56),
    ('o', 57),
    ('p', 58),
    ('q', 59),
    ('r', 60),
    ('s', 61),
    ('t', 62),
    ('u', 63),
    ('v', 64),
    ('w', 65),
    ('x', 66),
    ('y', 67),
    ('z', 68),
    ('ɑ', 69),
    ('ɐ', 70),
    ('ɒ', 71),
    ('æ', 72),
    ('β', 75),
    ('ɔ', 76),
    ('ɕ', 77),
    ('ç', 78),
    ('ɖ', 80),
    ('ð', 81),
    ('ʤ', 82),
    ('ə', 83),
    ('ɚ', 85),
    ('ɛ', 86),
    ('ɜ', 87),
    ('ɟ', 90),
    ('ɡ', 92),
    ('ɥ', 99),
    ('ɨ', 101),
    ('ɪ', 102),
    ('ʝ', 103),
    ('ɯ', 110),
    ('ɰ', 111),
    ('ŋ', 112),
    ('ɳ', 113),
    ('ɲ', 114),
    ('ɴ', 115),
    ('ø', 116),
    ('ɸ', 118),
    ('θ', 119),
    ('œ', 120),
    ('ɹ', 123),
    ('ɾ', 125),
    ('ɻ', 126),
    ('ʁ', 128),
    ('ɽ', 129),
    ('ʂ', 130),
    ('ʃ', 131),
    ('ʈ', 132),
    ('ʧ', 133),
    ('ʊ', 135),
    ('ʋ', 136),
    ('ʌ', 138),
    ('ɣ', 139),
    ('ɤ', 140),
    ('χ', 142),
    ('ʎ', 143),
    ('ʒ', 147),
    ('ʔ', 148),
    ('ˈ', 156),
    ('ˌ', 157),
    ('ː', 158),
    ('ʰ', 162),
    ('ʲ', 164),
    ('↓', 169),
    ('→', 171),
    ('↗', 172),
    ('↘', 173),
    ('ᵻ', 177),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn auto_match_preserves_custom_voices_and_matches_supported_languages() {
        for lang in ["en", "en-GB", "ja", "fr", "es", "it", "pt", "hi", "zh"] {
            let speaker = if lang == "ja" { "af_heart" } else { "jf_alpha" };
            let target = matching_voice(speaker, lang).unwrap();
            assert!(KOKORO_DEFAULT_VOICES.contains(&target));
            assert!(
                lang.to_ascii_lowercase()
                    .starts_with(kokoro_voice_lang(target).split('-').next().unwrap())
            );
        }
        assert_eq!(matching_voice("bf_emma", "en"), None);
        assert_eq!(matching_voice("jf_alpha", "nl"), None);
        assert_eq!(matching_voice("custom", "fr"), None);
        assert_eq!(matching_voice("af_heart", "en-GB"), Some("bf_emma"));
    }

    #[test]
    fn kokoro_voice_filtering_follows_selected_model_languages() {
        let zh = voices_for_kokoro_model(None, &["zh".into()], None);
        assert!(!zh.is_empty());
        assert!(zh.iter().all(|v| v.starts_with('z')));

        let custom = vec!["de_martin".to_string()];
        let discovered = voices_for_kokoro_model(Some(&custom), &["de".into()], None);
        assert_eq!(discovered, vec!["de_martin"]);
    }

    #[test]
    fn japanese_text_maps_to_non_empty_kokoro_vocab_tokens() {
        let vocab: HashMap<char, i64> = OFFICIAL_KOKORO_VOCAB.iter().copied().collect();
        let ipa = crate::phonemizer::text_to_kokoro_phonemes(
            "こんにちは。私の声はこのように聞こえます。いかがですか？",
            "ja",
        );
        let tokens: Vec<i64> = ipa
            .chars()
            .filter_map(|ch| {
                vocab.get(&ch).copied().or_else(|| match ch {
                    'ʑ' => vocab.get(&'ʥ').or_else(|| vocab.get(&'ʒ')).copied(),
                    'g' => vocab.get(&'ɡ').copied(),
                    _ => None,
                })
            })
            .collect();
        assert!(
            tokens.len() >= 20,
            "expected Japanese sentence to yield >=20 Kokoro tokens, got {} from ipa={ipa}",
            tokens.len()
        );
    }

    #[test]
    fn english_text_uses_kokoro_misaki_diphthong_tokens() {
        let vocab: HashMap<char, i64> = OFFICIAL_KOKORO_VOCAB.iter().copied().collect();
        let phonemes = crate::phonemizer::text_to_kokoro_phonemes(
            "Hello! This is how my voice sounds today.",
            "en-us",
        );
        assert!(
            phonemes.contains('O') && phonemes.contains('I') && phonemes.contains('W'),
            "expected Kokoro Misaki diphthong symbols (O/I/W) in '{phonemes}'"
        );
        assert!(
            !phonemes.contains('ː'),
            "US English Misaki should strip length marks: '{phonemes}'"
        );
        let tokens: Vec<i64> = phonemes
            .chars()
            .filter_map(|ch| vocab.get(&ch).copied())
            .collect();
        assert!(tokens.len() >= 20);
    }
}

//! Local Piper VITS ONNX neural TTS synthesis powered by dynamic ONNX Runtime (`ort`).
//! Reads each voice's companion `.onnx.json` (`phoneme_id_map`, `audio.sample_rate`,
//! `inference` scales, and optional multi-speaker `speaker_id_map`).
use crate::onnx_runtime::with_cached_session;
use crate::phonemizer::text_to_ipa;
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

#[derive(Debug, Clone, Deserialize)]
struct RawPiperConfig {
    #[serde(default = "default_raw_audio")]
    audio: RawPiperAudio,
    #[serde(default)]
    inference: RawPiperInference,
    #[serde(default)]
    espeak: RawPiperEspeak,
    #[serde(default = "default_num_speakers")]
    num_speakers: usize,
    #[serde(default)]
    speaker_id_map: BTreeMap<String, i64>,
    #[serde(default)]
    phoneme_id_map: BTreeMap<String, Vec<i64>>,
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
    pub num_speakers: usize,
    pub speaker_id_map: BTreeMap<String, i64>,
    pub phoneme_id_map: BTreeMap<String, Vec<i64>>,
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
            num_speakers: parsed.num_speakers.max(1),
            speaker_id_map: parsed.speaker_id_map,
            phoneme_id_map: parsed.phoneme_id_map,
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
}

pub fn find_piper_config_json(model_path: &Path) -> Option<PathBuf> {
    let direct = PathBuf::from(format!("{}.json", model_path.display()));
    if direct.is_file() {
        return Some(direct);
    }
    let dir = model_path.parent()?;
    std::fs::read_dir(dir).ok()?.flatten().find_map(|entry| {
        let p = entry.path();
        p.file_name()
            .and_then(|n| n.to_str())
            .is_some_and(|n| n.ends_with(".onnx.json"))
            .then_some(p)
    })
}

pub struct PiperTts {
    pub onnx_dylib: Option<PathBuf>,
    pub model_path: Option<PathBuf>,
    pub speaker: Option<String>,
    pub length_scale: f32,
    pub noise_scale: f32,
    pub prefer_gpu: bool,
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
        let dylib = self.onnx_dylib.clone().unwrap();
        let model_path = self.model_path.clone().unwrap();
        let speaker = self.speaker.clone();
        let length_scale = self.length_scale.clamp(0.4, 2.5);
        let noise_scale = self.noise_scale.clamp(0.0, 1.5);
        let speed = speed.clamp(0.5, 2.0);
        let prefer_gpu = self.prefer_gpu;
        let text_owned = trimmed.to_string();

        tokio::task::spawn_blocking(move || {
            synthesize_sync(
                &dylib,
                &model_path,
                speaker.as_deref(),
                &text_owned,
                length_scale,
                noise_scale,
                speed,
                prefer_gpu,
            )
        })
        .await
        .map_err(|e| TtsError::Synthesis(e.to_string()))?
    }
}

#[allow(clippy::too_many_arguments)]
fn synthesize_sync(
    dylib: &Path,
    model_path: &Path,
    speaker: Option<&str>,
    text: &str,
    length_scale: f32,
    noise_scale: f32,
    speed: f32,
    prefer_gpu: bool,
) -> Result<SynthesizedAudio, TtsError> {
    let meta = PiperVoiceMeta::load_for_onnx(model_path).ok_or_else(|| {
        TtsError::Synthesis("Failed to parse Piper .onnx.json configuration.".into())
    })?;

    let lang_hint = if meta.espeak_voice.is_empty() {
        "en-us"
    } else {
        &meta.espeak_voice
    };
    let ipa = text_to_ipa(text, lang_hint);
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

    let mut phoneme_ids = Vec::<i64>::with_capacity(ipa.len() * 2 + 4);
    phoneme_ids.push(bos);
    phoneme_ids.push(pad);
    for ch in ipa.chars() {
        let key = ch.to_string();
        if let Some(ids) = meta.phoneme_id_map.get(&key) {
            phoneme_ids.extend_from_slice(ids);
            phoneme_ids.push(pad);
        }
    }
    phoneme_ids.push(eos);

    if phoneme_ids.len() <= 3 {
        return Err(TtsError::Synthesis(
            "No speakable phonemes matched this Piper voice's vocabulary.".into(),
        ));
    }

    let seq_len = phoneme_ids.len();
    let effective_length_scale = (length_scale / speed).clamp(0.25, 3.0);
    let scales = vec![noise_scale, effective_length_scale, meta.noise_w];
    let speaker_id = meta.resolve_speaker_id(speaker);

    let pcm_mono = with_cached_session(dylib, model_path, prefer_gpu, |session| {
        let has_sid = session.inputs().iter().any(|o| o.name() == "sid");
        let input_name = session
            .inputs()
            .iter()
            .find(|o| o.name() == "input" || o.name() == "input_ids")
            .map(|o| o.name().to_string())
            .unwrap_or_else(|| "input".to_string());

        let input_tensor: DynValue = Tensor::from_array((vec![1usize, seq_len], phoneme_ids))
            .map_err(|e| TtsError::Synthesis(format!("Piper input tensor error: {e}")))?
            .into_dyn();
        let len_tensor: DynValue = Tensor::from_array((vec![1usize], vec![seq_len as i64]))
            .map_err(|e| TtsError::Synthesis(format!("Piper input_lengths tensor error: {e}")))?
            .into_dyn();
        let scales_tensor: DynValue = Tensor::from_array((vec![3usize], scales))
            .map_err(|e| TtsError::Synthesis(format!("Piper scales tensor error: {e}")))?
            .into_dyn();

        let mut feed: Vec<(String, DynValue)> = vec![
            (input_name, input_tensor),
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
        Ok(samples.to_vec())
    })?;

    Ok(SynthesizedAudio {
        pcm_mono,
        sample_rate: meta.sample_rate,
    })
}

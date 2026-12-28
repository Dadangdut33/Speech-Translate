//! Live Hugging Face catalog refresh & discovery for local TTS engines
//! (Kokoro-ONNX, Piper-TTS, and Kyutai Pocket TTS).
//! Read metadata only from fixed catalog endpoints and never modify user custom models.
use super::{card_languages, segment};
use crate::registry::ModelRegistry;
use futures::StreamExt;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use st_core::{ModelRuntime, ModelSource, Quantization, TtsBackendTab};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::{Path, PathBuf},
    time::Duration,
};

const PIPER_VOICES_JSON: &str = "https://huggingface.co/rhasspy/piper-voices/raw/main/voices.json";
const HF_KOKORO_SEARCH: &str =
    "https://huggingface.co/api/models?search=kokoro+onnx&sort=likes&direction=-1&limit=80";
const HF_PIPER_SEARCH: &str =
    "https://huggingface.co/api/models?search=piper+onnx&sort=likes&direction=-1&limit=40";
const HF_POCKET_SEARCH: &str =
    "https://huggingface.co/api/models?search=pocket-tts&sort=likes&direction=-1&limit=50";

#[derive(Clone, Default, Serialize, Deserialize)]
pub struct TtsListing {
    pub timestamp: i64,
    #[serde(default)]
    sizes: BTreeMap<String, BTreeMap<String, u64>>,
    #[serde(default)]
    languages: BTreeMap<String, Vec<String>>,
    /// Per-repo or per-model voice / speaker names discovered from Hugging Face metadata.
    #[serde(default)]
    voices: BTreeMap<String, Vec<String>>,
    #[serde(default)]
    discovered: Vec<TtsDiscoveredModel>,
}

#[derive(Clone, Deserialize, Serialize)]
pub struct TtsDiscoveredModel {
    pub id: String,
    pub repo_id: String,
    pub display_name: String,
    pub description: String,
    pub runtime: ModelRuntime,
    pub quantization: Quantization,
    pub files: Vec<String>,
    pub size_mb: u32,
    #[serde(default)]
    pub languages: Vec<String>,
    #[serde(default)]
    pub speakers: Vec<String>,
    #[serde(default)]
    pub original_url: Option<String>,
    #[serde(default)]
    pub extra_tags: Vec<String>,
    #[serde(default)]
    pub likes: u32,
}

pub fn tts_file(dir: &Path, tab: TtsBackendTab) -> PathBuf {
    dir.join(format!("tts-catalog-{}.json", tab.engine_id()))
}

fn safe_rel_path(path: &str) -> bool {
    !path.is_empty() && path.len() < 240 && path.split('/').all(segment)
}

fn infer_quant_from_name(name: &str) -> Quantization {
    let lower = name.to_ascii_lowercase();
    if lower.contains("q8f16") {
        Quantization::Custom("Q8F16".into())
    } else if lower.contains("q4f16") {
        Quantization::Custom("Q4F16".into())
    } else if lower.contains("uint8f16") {
        Quantization::Custom("UINT8F16".into())
    } else if lower.contains("uint8") {
        Quantization::Custom("UINT8".into())
    } else if lower.contains("q4") {
        Quantization::Q4_0
    } else if lower.contains("int8") || lower.contains("quantized") || lower.contains("q8") {
        Quantization::Int8
    } else if lower.contains("fp16") || lower.contains("f16") {
        Quantization::Fp16
    } else {
        Quantization::Fp32
    }
}

fn title_case_word(word: &str) -> String {
    let mut chars = word.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
        None => String::new(),
    }
}

fn slugify(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut prev_dash = false;
    for ch in raw.chars() {
        if ch.is_ascii_alphanumeric() || ch == '_' {
            out.push(ch.to_ascii_lowercase());
            prev_dash = false;
        } else if !prev_dash {
            out.push('-');
            prev_dash = true;
        }
    }
    out.trim_matches('-').to_string()
}

fn pocket_lang_code(lang_id: &str) -> String {
    match lang_id.split('_').next().unwrap_or(lang_id) {
        "english" => "en".into(),
        "french" => "fr".into(),
        "german" => "de".into(),
        "spanish" => "es".into(),
        "italian" => "it".into(),
        "dutch" => "nl".into(),
        "portuguese" => "pt".into(),
        other => {
            st_core::lang_cache::normalized_language_code(other).unwrap_or_else(|| "auto".into())
        }
    }
}

fn humanize_pocket_lang(lang_id: &str) -> String {
    let parts: Vec<&str> = lang_id.split('_').filter(|p| !p.is_empty()).collect();
    let Some((first, rest)) = parts.split_first() else {
        return format!("Pocket TTS · {lang_id}");
    };
    let head = title_case_word(first);
    if rest.is_empty() {
        format!("Pocket TTS · {head}")
    } else {
        let suffix = rest
            .iter()
            .map(|p| match *p {
                "24l" => "24 layers".to_string(),
                "refl" => "Refl".to_string(),
                "wer" => "WER".to_string(),
                "rl" => "RL".to_string(),
                other => other.to_string(),
            })
            .collect::<Vec<_>>()
            .join(" ");
        format!("Pocket TTS · {head} ({suffix})")
    }
}

pub(crate) fn parse_piper_voices_json(
    json: &Value,
) -> (BTreeMap<String, u64>, Vec<TtsDiscoveredModel>) {
    let mut sizes = BTreeMap::new();
    let mut discovered = Vec::new();
    let Some(map) = json.as_object() else {
        return (sizes, discovered);
    };
    for (voice_key, entry) in map {
        if !segment(voice_key) {
            continue;
        }
        let Some(files_obj) = entry["files"].as_object() else {
            continue;
        };
        let mut onnx_path = None;
        let mut json_path = None;
        let mut total_bytes = 0u64;
        for (rel, meta) in files_obj {
            if !safe_rel_path(rel) {
                continue;
            }
            let sz = meta["size_bytes"].as_u64().unwrap_or(0);
            if sz > 0 {
                sizes.insert(rel.clone(), sz);
            }
            if rel.ends_with(".onnx") {
                onnx_path = Some(rel.clone());
                total_bytes = total_bytes.saturating_add(sz);
            } else if rel.ends_with(".onnx.json") {
                json_path = Some(rel.clone());
                total_bytes = total_bytes.saturating_add(sz);
            }
        }
        let Some(onnx) = onnx_path else {
            continue;
        };
        let mut files = vec![onnx.clone()];
        if let Some(cfg) = json_path {
            files.push(cfg);
        }
        let lang_obj = &entry["language"];
        let lang_family = lang_obj["family"]
            .as_str()
            .and_then(st_core::lang_cache::normalized_language_code)
            .or_else(|| {
                lang_obj["code"]
                    .as_str()
                    .and_then(|c| c.split(['_', '-']).next())
                    .and_then(st_core::lang_cache::normalized_language_code)
            });
        let lang_name = lang_obj["name_english"]
            .as_str()
            .unwrap_or_else(|| lang_obj["code"].as_str().unwrap_or("Voice"));
        let region = lang_obj["region"].as_str().unwrap_or_default();
        let speaker = entry["name"].as_str().unwrap_or(voice_key);
        let quality = entry["quality"].as_str().unwrap_or("medium");
        let speaker_lbl = title_case_word(speaker);
        let display_name = if region.is_empty() {
            format!("Piper VITS • {lang_name} ({speaker_lbl} · {quality})")
        } else {
            format!("Piper VITS • {lang_name} {region} ({speaker_lbl} · {quality})")
        };
        let num_speakers = entry["num_speakers"].as_u64().unwrap_or(1);
        let speakers: Vec<String> = if num_speakers > 1 {
            if let Some(smap) = entry["speaker_id_map"].as_object() {
                let mut pairs: Vec<(i64, String)> = smap
                    .iter()
                    .filter_map(|(k, v)| Some((v.as_i64()?, k.clone())))
                    .collect();
                pairs.sort_by_key(|(id, _)| *id);
                pairs.into_iter().map(|(_, name)| name).collect()
            } else {
                (0..num_speakers.min(256))
                    .map(|i| format!("Speaker {i}"))
                    .collect()
            }
        } else {
            Vec::new()
        };
        let description = if num_speakers > 1 {
            format!("Official Piper VITS voice ({quality}, {num_speakers} speakers)")
        } else {
            format!("Official Piper VITS voice ({quality} quality)")
        };
        let size_mb = u32::try_from(total_bytes.div_ceil(1_000_000)).unwrap_or(0);
        discovered.push(TtsDiscoveredModel {
            id: format!("piper-hf-{}", slugify(voice_key)),
            repo_id: "rhasspy/piper-voices".into(),
            display_name,
            description,
            runtime: ModelRuntime::OnnxPiperTts,
            quantization: Quantization::Fp32,
            files,
            size_mb,
            languages: lang_family.into_iter().collect(),
            speakers,
            original_url: Some(format!(
                "https://huggingface.co/rhasspy/piper-voices/blob/main/{onnx}"
            )),
            extra_tags: vec!["piper".into(), format!("piper-voice:{voice_key}")],
            likes: 100,
        });
    }
    discovered.sort_by(|a, b| a.display_name.cmp(&b.display_name));
    (sizes, discovered)
}

pub(crate) fn parse_kokoro_official_files(
    files: &BTreeMap<String, u64>,
) -> Vec<TtsDiscoveredModel> {
    let mut out = Vec::new();
    for (rfilename, &bytes) in files {
        if !rfilename.ends_with(".onnx") || !safe_rel_path(rfilename) {
            continue;
        }
        let stem = Path::new(rfilename)
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("model");
        let quant = infer_quant_from_name(stem);
        let variant_tag = quant.label();
        let size_mb = u32::try_from(bytes.div_ceil(1_000_000)).unwrap_or(0);
        out.push(TtsDiscoveredModel {
            id: format!("kokoro-hf-{}", slugify(stem)),
            repo_id: "onnx-community/Kokoro-82M-v1.0-ONNX".into(),
            display_name: format!("Kokoro-82M Neural TTS ({variant_tag})"),
            description: format!("Official Kokoro v1.0 ONNX checkpoint ({rfilename})."),
            runtime: ModelRuntime::OnnxKokoroTts,
            quantization: quant,
            files: vec![rfilename.clone()],
            size_mb,
            languages: vec![
                "en".into(),
                "ja".into(),
                "zh".into(),
                "es".into(),
                "fr".into(),
            ],
            speakers: Vec::new(),
            original_url: Some(format!(
                "https://huggingface.co/onnx-community/Kokoro-82M-v1.0-ONNX/blob/main/{rfilename}"
            )),
            extra_tags: vec!["kokoro".into()],
            likes: 500,
        });
    }
    out
}

fn parse_kokoro_community_repo(
    repo_id: &str,
    json: &Value,
    likes: u32,
) -> Option<(BTreeMap<String, u64>, Vec<String>, TtsDiscoveredModel)> {
    if repo_id.split('/').count() != 2 || !repo_id.split('/').all(segment) {
        return None;
    }
    let siblings = json["siblings"].as_array()?;
    let sizes = siblings
        .iter()
        .filter_map(|f| Some((f["rfilename"].as_str()?.to_owned(), f["size"].as_u64()?)))
        .collect::<BTreeMap<_, _>>();
    // Pick the best single ONNX model file (> 5 MB to skip tiny helper graphs).
    let mut onnx_candidates: Vec<(&String, u64)> = sizes
        .iter()
        .filter(|(name, sz)| {
            name.to_ascii_lowercase().ends_with(".onnx") && safe_rel_path(name) && **sz >= 5_000_000
        })
        .map(|(n, &s)| (n, s))
        .collect();
    if onnx_candidates.is_empty() {
        return None;
    }
    onnx_candidates.sort_by_key(|(name, sz)| {
        let lower = name.to_ascii_lowercase();
        let rank = if lower.contains("quantized") || lower.contains("int8") {
            0
        } else if lower.contains("fp16") {
            1
        } else {
            2
        };
        (rank, *sz)
    });
    let best_file = onnx_candidates[0].0.clone();
    let best_size = onnx_candidates[0].1;
    let quant = infer_quant_from_name(&best_file);
    let langs = card_languages(json);
    let leaf = repo_id.rsplit('/').next().unwrap_or(repo_id);
    let size_mb = u32::try_from(best_size.div_ceil(1_000_000)).unwrap_or(0);
    Some((
        sizes,
        langs.clone(),
        TtsDiscoveredModel {
            id: format!("kokoro-hf-{}", slugify(repo_id)),
            repo_id: repo_id.to_owned(),
            display_name: format!("Kokoro · {leaf}"),
            description: format!("Hugging Face Kokoro ONNX checkpoint ({best_file})."),
            runtime: ModelRuntime::OnnxKokoroTts,
            quantization: quant,
            files: vec![best_file],
            size_mb,
            languages: langs,
            speakers: Vec::new(),
            original_url: Some(format!("https://huggingface.co/{repo_id}")),
            extra_tags: vec!["kokoro".into()],
            likes,
        },
    ))
}

fn parse_piper_community_repo(
    repo_id: &str,
    json: &Value,
    likes: u32,
) -> Option<(BTreeMap<String, u64>, Vec<String>, TtsDiscoveredModel)> {
    if repo_id.split('/').count() != 2 || !repo_id.split('/').all(segment) {
        return None;
    }
    let siblings = json["siblings"].as_array()?;
    let sizes = siblings
        .iter()
        .filter_map(|f| Some((f["rfilename"].as_str()?.to_owned(), f["size"].as_u64()?)))
        .collect::<BTreeMap<_, _>>();
    let (onnx_file, onnx_sz) = sizes
        .iter()
        .find(|(name, sz)| {
            name.to_ascii_lowercase().ends_with(".onnx")
                && safe_rel_path(name)
                && **sz >= 5_000_000
                && sizes.contains_key(&format!("{name}.json"))
        })
        .map(|(n, &s)| (n.clone(), s))?;
    let paired = format!("{onnx_file}.json");
    let cfg_sz = sizes.get(&paired).copied().unwrap_or(0);
    let files = vec![onnx_file.clone(), paired];
    let total = onnx_sz.saturating_add(cfg_sz);
    let quant = infer_quant_from_name(&onnx_file);
    let langs = card_languages(json);
    let leaf = repo_id.rsplit('/').next().unwrap_or(repo_id);
    let size_mb = u32::try_from(total.div_ceil(1_000_000)).unwrap_or(0);
    Some((
        sizes,
        langs.clone(),
        TtsDiscoveredModel {
            id: format!("piper-hf-{}", slugify(repo_id)),
            repo_id: repo_id.to_owned(),
            display_name: format!("Piper · {leaf}"),
            description: format!("Community Piper ONNX voice from {repo_id}."),
            runtime: ModelRuntime::OnnxPiperTts,
            quantization: quant,
            files,
            size_mb,
            languages: langs,
            speakers: Vec::new(),
            original_url: Some(format!("https://huggingface.co/{repo_id}")),
            extra_tags: vec!["piper".into()],
            likes,
        },
    ))
}

pub(crate) fn parse_pocket_official_files(
    files: &BTreeMap<String, u64>,
) -> Vec<TtsDiscoveredModel> {
    let mut out = Vec::new();
    for (rfilename, &bytes) in files {
        let Some(rest) = rfilename.strip_prefix("languages/") else {
            continue;
        };
        let Some(lang_id) = rest.strip_suffix("/model.safetensors") else {
            continue;
        };
        if !segment(lang_id) {
            continue;
        }
        let size_mb = u32::try_from(bytes.div_ceil(1_000_000)).unwrap_or(0);
        let lang_code = pocket_lang_code(lang_id);
        out.push(TtsDiscoveredModel {
            id: format!("pocket-{lang_id}"),
            repo_id: "kyutai/pocket-tts-without-voice-cloning".into(),
            display_name: humanize_pocket_lang(lang_id),
            description: "Kyutai Pocket TTS checkpoint on Hugging Face (CPU).".into(),
            runtime: ModelRuntime::PocketTts,
            quantization: Quantization::Fp32,
            files: vec![rfilename.clone()],
            size_mb,
            languages: vec![lang_code],
            speakers: Vec::new(),
            original_url: Some(format!(
                "https://huggingface.co/kyutai/pocket-tts-without-voice-cloning/tree/main/languages/{lang_id}"
            )),
            extra_tags: vec!["pocket".into(), format!("pocket-lang:{lang_id}")],
            likes: 500,
        });
    }
    out.sort_by(|a, b| a.display_name.cmp(&b.display_name));
    out
}

fn is_incompatible_pocket_repo(repo_id: &str) -> bool {
    let lower = repo_id.to_ascii_lowercase();
    lower == "kyutai/pocket-tts"
        || [
            "onnx",
            "coreml",
            "gguf",
            "mlx",
            "litert",
            "tflite",
            "executorch",
            "webgpu",
            "tensorrt",
        ]
        .iter()
        .any(|bad| lower.contains(bad))
}

fn is_pocket_audio_voice(name: &str) -> bool {
    let l = name.to_ascii_lowercase();
    (l.ends_with(".wav")
        || l.ends_with(".mp3")
        || l.ends_with(".flac")
        || l.ends_with(".safetensors"))
        && safe_rel_path(name)
}

fn discover_pocket_repo_voices(repo_id: &str, sizes: &BTreeMap<String, u64>) -> Vec<String> {
    let mut primary = Vec::new();
    let mut secondary = Vec::new();
    for (name, &sz) in sizes {
        if !is_pocket_audio_voice(name) {
            continue;
        }
        let lower = name.to_ascii_lowercase();
        // Never treat large model weights as voice prompt files!
        if lower.ends_with(".safetensors") && sz >= 5_000_000 {
            continue;
        }
        if lower.starts_with("voices/") || lower.starts_with("samples/voices/") {
            primary.push(format!("hf://{repo_id}/{name}"));
        } else if !name.contains('/')
            && (lower.starts_with("reference.")
                || lower.starts_with("prompt.")
                || lower.starts_with("voice."))
        {
            secondary.push(format!("hf://{repo_id}/{name}"));
        } else if lower.starts_with("samples/prompt") {
            secondary.push(format!("hf://{repo_id}/{name}"));
        }
    }
    primary.sort();
    secondary.sort();
    let mut out = if !primary.is_empty() {
        primary
    } else {
        secondary
    };
    out.truncate(32);
    out
}

fn parse_pocket_community_repo(
    repo_id: &str,
    json: &Value,
    likes: u32,
) -> Option<(
    BTreeMap<String, u64>,
    Vec<String>,
    Vec<String>,
    Vec<TtsDiscoveredModel>,
)> {
    if repo_id.split('/').count() != 2 || !repo_id.split('/').all(segment) {
        return None;
    }
    if is_incompatible_pocket_repo(repo_id) {
        return None;
    }
    let siblings = json["siblings"].as_array()?;
    let sizes = siblings
        .iter()
        .filter_map(|f| Some((f["rfilename"].as_str()?.to_owned(), f["size"].as_u64()?)))
        .collect::<BTreeMap<_, _>>();
    // Collect root-level model YAML configs (skip CI / hidden folders).
    let mut yaml_files: Vec<String> = sizes
        .keys()
        .filter(|name| {
            let l = name.to_ascii_lowercase();
            (l.ends_with(".yaml") || l.ends_with(".yml"))
                && !name.contains('/')
                && !l.starts_with("docker")
                && !l.starts_with("mkdocs")
                && safe_rel_path(name)
        })
        .cloned()
        .collect();
    if yaml_files.is_empty() {
        return None;
    }
    // Require at least one real safetensors checkpoint (>= 5 MB); pocket-tts Rust CLI does not load .pt files.
    let weight_candidates: Vec<(String, u64)> = sizes
        .iter()
        .filter(|(name, sz)| {
            let l = name.to_ascii_lowercase();
            l.ends_with(".safetensors")
                && !l.contains("embedding")
                && safe_rel_path(name)
                && **sz >= 5_000_000
        })
        .map(|(n, &s)| (n.clone(), s))
        .collect();
    if weight_candidates.is_empty() {
        return None;
    }
    // Prefer faster / 6-layer / default YAML first so the primary ID stays stable.
    yaml_files.sort_by_key(|name| {
        let l = name.to_ascii_lowercase();
        let rank = if l.contains("24l") || l.contains("slow") {
            2
        } else if l == "config.yaml" || l == "model.yaml" || l.contains("6l") || l.contains("fast")
        {
            0
        } else {
            1
        };
        (rank, name.clone())
    });
    let tokenizer_file = sizes
        .iter()
        .find(|(name, _)| {
            let l = name.to_ascii_lowercase();
            !name.contains('/')
                && l.ends_with(".model")
                && (l.contains("tokenizer") || l.contains("bpe") || l.contains("spm"))
                && safe_rel_path(name)
        })
        .map(|(n, &s)| (n.clone(), s));

    let langs = card_languages(json);
    let voices = discover_pocket_repo_voices(repo_id, &sizes);
    let leaf = repo_id.rsplit('/').next().unwrap_or(repo_id);
    let multi_yaml = yaml_files.len() > 1;
    let mut models = Vec::new();

    for (idx, yaml_file) in yaml_files.iter().enumerate() {
        let stem = Path::new(yaml_file)
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("config");
        let stem_lower = stem.to_ascii_lowercase();
        // Match the weight file that corresponds to this YAML (e.g. japanese_24l.yaml -> japanese_24l/model.safetensors).
        let matched_weight = weight_candidates
            .iter()
            .find(|(w, _)| {
                let wl = w.to_ascii_lowercase();
                if stem_lower.contains("24l") {
                    wl.contains("24l")
                } else if stem_lower.contains("6l") {
                    wl.contains("6l")
                } else if stem_lower.contains("fast") {
                    wl.contains("fast")
                } else if stem_lower.contains("slow") {
                    wl.contains("slow")
                } else {
                    wl.starts_with(&format!("{stem_lower}/"))
                        || !wl.contains("24l") && !wl.contains("slow")
                }
            })
            .or_else(|| weight_candidates.first())
            .cloned();

        let mut files = vec![yaml_file.clone()];
        let mut total = sizes.get(yaml_file).copied().unwrap_or(0);
        if let Some((wf, wsz)) = matched_weight {
            files.push(wf);
            total = total.saturating_add(wsz);
        }
        if let Some((ref tf, tsz)) = tokenizer_file {
            files.push(tf.clone());
            total = total.saturating_add(tsz);
        }
        let id = if idx == 0 {
            format!("pocket-hf-{}", slugify(repo_id))
        } else {
            format!("pocket-hf-{}-{}", slugify(repo_id), slugify(stem))
        };
        let display_name = if multi_yaml && idx > 0 {
            format!("Pocket TTS · {leaf} ({stem})")
        } else {
            format!("Pocket TTS · {leaf}")
        };
        let size_mb = u32::try_from(total.div_ceil(1_000_000)).unwrap_or(0);
        models.push(TtsDiscoveredModel {
            id,
            repo_id: repo_id.to_owned(),
            display_name,
            description: format!(
                "Community Pocket TTS config ({yaml_file}) & weights from {repo_id}."
            ),
            runtime: ModelRuntime::PocketTts,
            quantization: Quantization::Fp32,
            files,
            size_mb,
            languages: langs.clone(),
            speakers: voices.clone(),
            original_url: Some(format!("https://huggingface.co/{repo_id}")),
            extra_tags: vec!["pocket".into()],
            likes,
        });
    }
    Some((sizes, langs, voices, models))
}

pub async fn refresh_tts(
    reg: &ModelRegistry,
    tab: TtsBackendTab,
    proxy: Option<String>,
) -> Result<TtsListing, String> {
    if !matches!(
        tab,
        TtsBackendTab::Kokoro | TtsBackendTab::Piper | TtsBackendTab::Pocket
    ) {
        return Err("No downloadable catalog for this TTS engine.".into());
    }
    let mut builder = reqwest::Client::builder()
        .user_agent("SpeechTranslate/2")
        .timeout(Duration::from_secs(20));
    if let Some(p) = proxy.filter(|p| !p.is_empty()) {
        builder = builder.proxy(reqwest::Proxy::all(p).map_err(|_| "Invalid model proxy")?);
    }
    let client = builder.build().map_err(|_| "Cannot open catalog client")?;
    let mut listing = TtsListing::default();

    match tab {
        TtsBackendTab::Piper => {
            if let Ok(resp) = client.get(PIPER_VOICES_JSON).send().await
                && let Ok(resp) = resp.error_for_status()
                && let Ok(json) = resp.json::<Value>().await
            {
                let (sizes, voices) = parse_piper_voices_json(&json);
                if !sizes.is_empty() {
                    listing.sizes.insert("rhasspy/piper-voices".into(), sizes);
                }
                listing.discovered.extend(voices);
            }
            // Also search community Piper ONNX repos on Hugging Face Hub
            let mut extra_repos = BTreeMap::<String, u32>::new();
            if let Ok(resp) = client.get(HF_PIPER_SEARCH).send().await
                && let Ok(resp) = resp.error_for_status()
                && let Ok(items) = resp.json::<Vec<Value>>().await
            {
                for item in items.into_iter().take(40) {
                    let Some(id) = item["id"].as_str() else {
                        continue;
                    };
                    if id.eq_ignore_ascii_case("rhasspy/piper-voices")
                        || id.split('/').count() != 2
                        || !id.split('/').all(segment)
                    {
                        continue;
                    }
                    let likes = item["likes"].as_u64().unwrap_or(0) as u32;
                    extra_repos.insert(id.to_owned(), likes);
                }
            }
            let mut fetch = futures::stream::iter(extra_repos.into_iter().take(24))
                .map(|(repo, likes)| {
                    let client = client.clone();
                    async move {
                        let json = client
                            .get(format!(
                                "https://huggingface.co/api/models/{repo}?blobs=true"
                            ))
                            .send()
                            .await
                            .ok()?
                            .error_for_status()
                            .ok()?
                            .json::<Value>()
                            .await
                            .ok()?;
                        parse_piper_community_repo(&repo, &json, likes)
                    }
                })
                .buffer_unordered(8);
            while let Some(res) = fetch.next().await {
                if let Some((sizes, langs, model)) = res {
                    listing.sizes.insert(model.repo_id.clone(), sizes);
                    if !langs.is_empty() {
                        listing.languages.insert(model.repo_id.clone(), langs);
                    }
                    listing.discovered.push(model);
                }
            }
        }
        TtsBackendTab::Kokoro => {
            let mut repos = reg
                .tts_templates(tab)
                .filter_map(|m| match &m.source {
                    ModelSource::HuggingFace {
                        repo_id, revision, ..
                    } if revision == "main" => Some(repo_id.clone()),
                    _ => None,
                })
                .collect::<BTreeSet<_>>();
            repos.insert("onnx-community/Kokoro-82M-v1.0-ONNX".into());

            let mut discovered_likes = BTreeMap::<String, u32>::new();
            if let Ok(resp) = client.get(HF_KOKORO_SEARCH).send().await
                && let Ok(resp) = resp.error_for_status()
                && let Ok(items) = resp.json::<Vec<Value>>().await
            {
                for item in items.into_iter().take(80) {
                    let Some(id) = item["id"].as_str() else {
                        continue;
                    };
                    if id.split('/').count() != 2 || !id.split('/').all(segment) {
                        continue;
                    }
                    let lower = id.to_ascii_lowercase();
                    if !lower.contains("kokoro") {
                        continue;
                    }
                    let likes = item["likes"].as_u64().unwrap_or(0) as u32;
                    discovered_likes.insert(id.to_owned(), likes);
                    if repos.len() < 48 {
                        repos.insert(id.to_owned());
                    }
                }
            }

            let mut fetch = futures::stream::iter(repos)
                .map(|repo| {
                    let client = client.clone();
                    let likes = discovered_likes.get(&repo).copied().unwrap_or(0);
                    async move {
                        let json = client
                            .get(format!(
                                "https://huggingface.co/api/models/{repo}?blobs=true"
                            ))
                            .send()
                            .await
                            .ok()?
                            .error_for_status()
                            .ok()?
                            .json::<Value>()
                            .await
                            .ok()?;
                        if repo.eq_ignore_ascii_case("onnx-community/Kokoro-82M-v1.0-ONNX") {
                            let files = json["siblings"]
                                .as_array()?
                                .iter()
                                .filter_map(|f| {
                                    Some((f["rfilename"].as_str()?.to_owned(), f["size"].as_u64()?))
                                })
                                .collect::<BTreeMap<_, _>>();
                            let variants = parse_kokoro_official_files(&files);
                            return Some((repo, files, Vec::new(), variants));
                        }
                        parse_kokoro_community_repo(&repo, &json, likes)
                            .map(|(sizes, langs, model)| (repo, sizes, langs, vec![model]))
                    }
                })
                .buffer_unordered(8);

            while let Some(res) = fetch.next().await {
                if let Some((repo, files, langs, models)) = res {
                    let repo_voices: Vec<String> = files
                        .keys()
                        .filter_map(|f| {
                            let rest = f.strip_prefix("voices/")?;
                            let stem = rest.strip_suffix(".bin")?;
                            (!stem.contains('/') && segment(stem)).then(|| stem.to_string())
                        })
                        .collect();
                    if !repo_voices.is_empty() {
                        listing.voices.insert(repo.clone(), repo_voices);
                    }
                    if !files.is_empty() {
                        listing.sizes.insert(repo.clone(), files);
                    }
                    if !langs.is_empty() {
                        listing.languages.insert(repo, langs);
                    }
                    listing.discovered.extend(models);
                }
            }
            listing.discovered.sort_by(|a, b| {
                b.likes
                    .cmp(&a.likes)
                    .then_with(|| a.display_name.cmp(&b.display_name))
            });
        }
        TtsBackendTab::Pocket => {
            let mut repos = BTreeSet::new();
            repos.insert("kyutai/pocket-tts-without-voice-cloning".to_string());
            let mut discovered_likes = BTreeMap::<String, u32>::new();
            if let Ok(resp) = client.get(HF_POCKET_SEARCH).send().await
                && let Ok(resp) = resp.error_for_status()
                && let Ok(items) = resp.json::<Vec<Value>>().await
            {
                for item in items.into_iter().take(50) {
                    let Some(id) = item["id"].as_str() else {
                        continue;
                    };
                    if id.split('/').count() != 2 || !id.split('/').all(segment) {
                        continue;
                    }
                    if is_incompatible_pocket_repo(id) {
                        continue;
                    }
                    let likes = item["likes"].as_u64().unwrap_or(0) as u32;
                    discovered_likes.insert(id.to_owned(), likes);
                    if repos.len() < 36 {
                        repos.insert(id.to_owned());
                    }
                }
            }

            let mut fetch = futures::stream::iter(repos)
                .map(|repo| {
                    let client = client.clone();
                    let likes = discovered_likes.get(&repo).copied().unwrap_or(0);
                    async move {
                        let json = client
                            .get(format!(
                                "https://huggingface.co/api/models/{repo}?blobs=true"
                            ))
                            .send()
                            .await
                            .ok()?
                            .error_for_status()
                            .ok()?
                            .json::<Value>()
                            .await
                            .ok()?;
                        if repo.eq_ignore_ascii_case("kyutai/pocket-tts-without-voice-cloning") {
                            let files = json["siblings"]
                                .as_array()?
                                .iter()
                                .filter_map(|f| {
                                    Some((f["rfilename"].as_str()?.to_owned(), f["size"].as_u64()?))
                                })
                                .collect::<BTreeMap<_, _>>();
                            let models = parse_pocket_official_files(&files);
                            return Some((repo, files, Vec::new(), Vec::new(), models));
                        }
                        parse_pocket_community_repo(&repo, &json, likes).map(
                            |(sizes, langs, voices, models)| (repo, sizes, langs, voices, models),
                        )
                    }
                })
                .buffer_unordered(8);

            while let Some(res) = fetch.next().await {
                if let Some((repo, files, langs, repo_voices, models)) = res {
                    if !repo_voices.is_empty() {
                        listing.voices.insert(repo.clone(), repo_voices);
                    }
                    if !files.is_empty() {
                        listing.sizes.insert(repo.clone(), files);
                    }
                    if !langs.is_empty() {
                        listing.languages.insert(repo, langs);
                    }
                    listing.discovered.extend(models);
                }
            }
            listing.discovered.sort_by(|a, b| {
                b.likes
                    .cmp(&a.likes)
                    .then_with(|| a.display_name.cmp(&b.display_name))
            });
        }
        _ => {}
    }

    if listing.sizes.is_empty() && listing.discovered.is_empty() {
        return Err("No TTS model metadata available. Keeping the existing list.".into());
    }
    listing.timestamp = chrono::Utc::now().timestamp();
    Ok(listing)
}

impl TtsListing {
    pub fn merge_previous(&mut self, old: Self) {
        for (repo, files) in old.sizes {
            self.sizes.entry(repo).or_insert(files);
        }
        for (repo, langs) in old.languages {
            self.languages.entry(repo).or_insert(langs);
        }
        for (k, v) in old.voices {
            self.voices.entry(k).or_insert(v);
        }
        if self.discovered.is_empty() {
            self.discovered = old.discovered;
        }
    }

    pub fn apply(&self, reg: &mut ModelRegistry, tab: TtsBackendTab) {
        let mut models = reg.tts_templates(tab).cloned().collect::<Vec<_>>();
        let Some(base) = models
            .iter()
            .find(|m| m.id == tab.default_model_id())
            .or_else(|| models.first())
            .cloned()
        else {
            return;
        };

        for item in &self.discovered {
            let runtime_matches = match tab {
                TtsBackendTab::Kokoro => item.runtime == ModelRuntime::OnnxKokoroTts,
                TtsBackendTab::Piper => item.runtime == ModelRuntime::OnnxPiperTts,
                TtsBackendTab::Pocket => item.runtime == ModelRuntime::PocketTts,
                _ => false,
            };
            if !runtime_matches
                || item.repo_id.split('/').count() != 2
                || !item.repo_id.split('/').all(segment)
                || item.files.is_empty()
                || !item.files.iter().all(|f| safe_rel_path(f))
            {
                continue;
            }
            // Skip duplicates matching an existing built-in or previously added entry by ID or (repo, files)
            if models.iter().any(|m| {
                m.id == item.id
                    || matches!(
                        &m.source,
                        ModelSource::HuggingFace { repo_id, files, .. }
                            if repo_id.eq_ignore_ascii_case(&item.repo_id) && files == &item.files
                    )
            }) {
                continue;
            }
            let mut spec = base.clone();
            spec.id = item.id.clone();
            spec.display_name = item.display_name.clone();
            spec.description = item.description.clone();
            spec.runtime = item.runtime.clone();
            spec.quantization = item.quantization.clone();
            spec.source = ModelSource::HuggingFace {
                repo_id: item.repo_id.clone(),
                revision: "main".into(),
                files: item.files.clone(),
            };
            spec.original_url = item
                .original_url
                .clone()
                .or_else(|| Some(format!("https://huggingface.co/{}", item.repo_id)));
            spec.size_mb = item.size_mb;
            spec.vram_mb = if item.runtime == ModelRuntime::PocketTts {
                0
            } else {
                base.vram_mb
            };
            spec.languages = if item.languages.is_empty() {
                vec!["auto".into()]
            } else {
                item.languages.clone()
            };
            spec.is_user_defined = false;
            spec.is_modified = false;
            let mut tags = vec!["tts".into(), "hf-discovered".into()];
            for extra in &item.extra_tags {
                if !tags.contains(extra) {
                    tags.push(extra.clone());
                }
            }
            spec.tags = tags;
            models.push(spec);
        }

        for (key, voices) in &self.voices {
            if !voices.is_empty() {
                reg.set_tts_voices(key.clone(), voices.clone());
            }
        }
        for item in &self.discovered {
            if !item.speakers.is_empty() {
                reg.set_tts_voices(item.id.clone(), item.speakers.clone());
            }
        }
        for mut spec in models {
            if let ModelSource::HuggingFace { repo_id, files, .. } = &spec.source {
                if let Some(sizes) = self.sizes.get(repo_id)
                    && let Some(total) = files
                        .iter()
                        .try_fold(0u64, |sum, file| sum.checked_add(*sizes.get(file)?))
                    && let Ok(mb) = u32::try_from(total.div_ceil(1_000_000))
                {
                    spec.size_mb = mb;
                }
                let needs_langs =
                    spec.languages.is_empty() || spec.languages.iter().all(|l| l == "auto");
                if needs_langs
                    && let Some(langs) = self.languages.get(repo_id)
                    && !langs.is_empty()
                {
                    spec.languages = langs.clone();
                }
            }
            reg.merge_default(spec);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn piper_voices_json_discovery_updates_sizes_and_keeps_templates_clean() {
        let root = std::env::temp_dir().join(uuid::Uuid::new_v4().to_string());
        std::fs::create_dir_all(&root).unwrap();
        let mut reg = ModelRegistry::load(root.join("user.json"), root.join("models"));
        let before_templates = reg.tts_templates(TtsBackendTab::Piper).count();

        let payload = serde_json::json!({
            "en_US-lessac-medium": {
                "key": "en_US-lessac-medium",
                "name": "lessac",
                "quality": "medium",
                "num_speakers": 1,
                "language": { "code": "en_US", "family": "en", "region": "US", "name_english": "English" },
                "files": {
                    "en/en_US/lessac/medium/en_US-lessac-medium.onnx": { "size_bytes": 63_201_294 },
                    "en/en_US/lessac/medium/en_US-lessac-medium.onnx.json": { "size_bytes": 4_882 }
                }
            },
            "id_ID-news_tts-medium": {
                "key": "id_ID-news_tts-medium",
                "name": "news_tts",
                "quality": "medium",
                "num_speakers": 1,
                "language": { "code": "id_ID", "family": "id", "region": "ID", "name_english": "Indonesian" },
                "files": {
                    "id/id_ID/news_tts/medium/id_ID-news_tts-medium.onnx": { "size_bytes": 62_000_000 },
                    "id/id_ID/news_tts/medium/id_ID-news_tts-medium.onnx.json": { "size_bytes": 4_900 }
                }
            }
        });
        let (sizes, discovered) = parse_piper_voices_json(&payload);
        let listing = TtsListing {
            timestamp: 100,
            sizes: BTreeMap::from([("rhasspy/piper-voices".into(), sizes)]),
            languages: BTreeMap::new(),
            voices: BTreeMap::new(),
            discovered,
        };
        listing.apply(&mut reg, TtsBackendTab::Piper);

        assert_eq!(reg.get("piper-en-us-lessac").unwrap().spec.size_mb, 64);
        let added = reg.get("piper-hf-id_id-news_tts-medium").unwrap().spec;
        assert_eq!(added.size_mb, 63);
        assert_eq!(added.languages, ["id"]);
        assert!(added.tags.iter().any(|t| t == "hf-discovered"));
        assert!(!added.tags.iter().any(|t| t == "recommended"));
        assert_eq!(
            reg.tts_templates(TtsBackendTab::Piper).count(),
            before_templates
        );
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn kokoro_and_pocket_official_discovery_adds_extra_variants_without_duplicates() {
        let root = std::env::temp_dir().join(uuid::Uuid::new_v4().to_string());
        std::fs::create_dir_all(&root).unwrap();
        let mut reg = ModelRegistry::load(root.join("user.json"), root.join("models"));

        let kokoro_files = BTreeMap::from([
            ("onnx/model_quantized.onnx".to_string(), 92_361_116u64),
            ("onnx/model_q8f16.onnx".to_string(), 86_033_585u64),
        ]);
        let kokoro_listing = TtsListing {
            timestamp: 100,
            sizes: BTreeMap::from([(
                "onnx-community/Kokoro-82M-v1.0-ONNX".into(),
                kokoro_files.clone(),
            )]),
            languages: BTreeMap::new(),
            voices: BTreeMap::new(),
            discovered: parse_kokoro_official_files(&kokoro_files),
        };
        kokoro_listing.apply(&mut reg, TtsBackendTab::Kokoro);
        assert_eq!(reg.get("kokoro-82m-onnx").unwrap().spec.size_mb, 93);
        assert!(reg.get("kokoro-hf-model_quantized").is_none());
        let q8f16 = reg.get("kokoro-hf-model_q8f16").unwrap().spec;
        assert_eq!(q8f16.size_mb, 87);
        assert!(q8f16.tags.iter().any(|t| t == "hf-discovered"));

        let pocket_files = BTreeMap::from([
            (
                "languages/english/model.safetensors".to_string(),
                219_029_196u64,
            ),
            (
                "languages/english_2026-09/model.safetensors".to_string(),
                219_029_196u64,
            ),
        ]);
        let pocket_listing = TtsListing {
            timestamp: 100,
            sizes: BTreeMap::from([(
                "kyutai/pocket-tts-without-voice-cloning".into(),
                pocket_files.clone(),
            )]),
            languages: BTreeMap::new(),
            voices: BTreeMap::new(),
            discovered: parse_pocket_official_files(&pocket_files),
        };
        pocket_listing.apply(&mut reg, TtsBackendTab::Pocket);
        assert_eq!(reg.get("pocket-english").unwrap().spec.size_mb, 220);
        let extra = reg.get("pocket-english_2026-09").unwrap().spec;
        assert_eq!(extra.size_mb, 220);
        assert!(extra.tags.iter().any(|t| t == "hf-discovered"));
        assert!(
            extra
                .tags
                .iter()
                .any(|t| t == "pocket-lang:english_2026-09")
        );

        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn pocket_community_repo_discovers_multi_yaml_tokenizer_and_voices_and_skips_incompatible() {
        let ja_json = serde_json::json!({
            "cardData": { "language": ["ja"] },
            "siblings": [
                { "rfilename": "japanese.yaml", "size": 3200 },
                { "rfilename": "japanese/model.safetensors", "size": 219_000_000 },
                { "rfilename": "japanese_24l.yaml", "size": 3400 },
                { "rfilename": "japanese_24l/model.safetensors", "size": 1_300_000_000u64 },
                { "rfilename": "tokenizer.model", "size": 98_000 },
                { "rfilename": "voices/female_01.wav", "size": 400_000 },
                { "rfilename": "voices/male_01.wav", "size": 420_000 }
            ]
        });
        let (_sizes, langs, voices, models) =
            parse_pocket_community_repo("takuma104/pocket-tts-ja", &ja_json, 42).unwrap();
        assert_eq!(langs, ["ja"]);
        assert_eq!(
            voices,
            [
                "hf://takuma104/pocket-tts-ja/voices/female_01.wav",
                "hf://takuma104/pocket-tts-ja/voices/male_01.wav"
            ]
        );
        assert_eq!(models.len(), 2);
        assert_eq!(models[0].id, "pocket-hf-takuma104-pocket-tts-ja");
        assert!(models[0].files.contains(&"japanese.yaml".to_string()));
        assert!(
            models[0]
                .files
                .contains(&"japanese/model.safetensors".to_string())
        );
        assert!(models[0].files.contains(&"tokenizer.model".to_string()));
        assert_eq!(
            models[1].id,
            "pocket-hf-takuma104-pocket-tts-ja-japanese_24l"
        );
        assert!(
            models[1]
                .files
                .contains(&"japanese_24l/model.safetensors".to_string())
        );

        // Incompatible runtimes & .pt-only repos are rejected
        assert!(parse_pocket_community_repo("cstr/pocket-tts-GGUF", &ja_json, 9).is_none());
        assert!(parse_pocket_community_repo("mlx-community/pocket-tts", &ja_json, 7).is_none());
        let pt_only = serde_json::json!({
            "siblings": [
                { "rfilename": "config.yaml", "size": 3000 },
                { "rfilename": "checkpoint.pt", "size": 300_000_000 }
            ]
        });
        assert!(parse_pocket_community_repo("someone/pocket-tts-pt", &pt_only, 1).is_none());
    }
}

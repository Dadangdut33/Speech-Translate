//! Read data only from fixed catalog endpoints. Never execute the CLI examples
//! in the upstream manifest or replace a user's custom models and overrides.
mod tts;
pub use tts::{TtsDiscoveredModel, TtsListing, refresh_tts, tts_file};

use crate::registry::ModelRegistry;
use futures::StreamExt;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use st_core::{AsrBackendTab as Tab, ModelRuntime, ModelSource, Quantization};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
    time::Duration,
};

const TRIT: &str = "https://raw.githubusercontent.com/Hi9841/trit/main/site/catalog.json";
const HF_SHERPA_SEARCH: &str = "https://huggingface.co/api/models?author=csukuangfj&search=sherpa-onnx&sort=likes&direction=-1&limit=500";

#[derive(Clone, Default, Serialize, Deserialize)]
pub struct Listing {
    pub timestamp: i64,
    #[serde(default)]
    sizes: BTreeMap<String, BTreeMap<String, u64>>,
    #[serde(default)]
    languages: BTreeMap<String, Vec<String>>,
    #[serde(default)]
    hf_models: Vec<HfDiscoveredModel>,
    #[serde(default)]
    trit: Vec<Remote>,
}

#[derive(Clone, Deserialize, Serialize)]
pub struct HfDiscoveredModel {
    pub repo_id: String,
    pub display_name: String,
    pub runtime: ModelRuntime,
    pub files: Vec<String>,
    pub size_mb: u32,
    #[serde(default)]
    pub languages: Vec<String>,
    #[serde(default)]
    pub likes: u32,
}

#[derive(Clone, Deserialize, Serialize)]
struct Remote {
    name: String,
    repo: String,
    download: String,
    mb: u32,
    speech_to_text: bool,
}

fn card_languages(json: &Value) -> Vec<String> {
    let raw = &json["cardData"]["language"];
    let mut out = Vec::new();
    let mut push = |tag: &str| {
        if let Some(code) = st_core::lang_cache::normalized_language_code(tag)
            && !out.contains(&code)
        {
            out.push(code);
        }
    };
    if let Some(single) = raw.as_str() {
        push(single);
    } else if let Some(arr) = raw.as_array() {
        for item in arr.iter().take(200) {
            if let Some(tag) = item.as_str() {
                push(tag);
            }
        }
    }
    out
}

fn humanize_sherpa_repo(repo_id: &str) -> String {
    let leaf = repo_id.rsplit('/').next().unwrap_or(repo_id);
    let trimmed = leaf
        .strip_prefix("sherpa-onnx-nemo-")
        .or_else(|| leaf.strip_prefix("sherpa-onnx-"))
        .unwrap_or(leaf);
    trimmed
        .split('-')
        .filter(|part| !part.is_empty())
        .map(|part| match part.to_ascii_lowercase().as_str() {
            "int8" => "INT8".into(),
            "fp16" => "FP16".into(),
            "tdt" => "TDT".into(),
            "ctc" => "CTC".into(),
            "en" => "EN".into(),
            "zh" => "ZH".into(),
            "ja" => "JA".into(),
            "ko" => "KO".into(),
            "yue" => "YUE".into(),
            "de" => "DE".into(),
            "fr" => "FR".into(),
            "es" => "ES".into(),
            "ru" => "RU".into(),
            "vi" => "VI".into(),
            other => {
                let mut chars = other.chars();
                match chars.next() {
                    Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
                    None => String::new(),
                }
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

fn sherpa_model_from_hf(
    repo_id: &str,
    json: &Value,
    likes: u32,
) -> Option<(BTreeMap<String, u64>, Vec<String>, HfDiscoveredModel)> {
    if repo_id.split('/').count() != 2 || !repo_id.split('/').all(segment) {
        return None;
    }
    let siblings = json["siblings"].as_array()?;
    let sizes = siblings
        .iter()
        .filter_map(|f| Some((f["rfilename"].as_str()?.to_owned(), f["size"].as_u64()?)))
        .collect::<BTreeMap<_, _>>();
    if sizes.is_empty() {
        return None;
    }
    let available: Vec<String> = sizes.keys().cloned().collect();
    let (runtime, files) = crate::sherpa::infer_template_and_files(repo_id, &available)?;
    let total = files
        .iter()
        .try_fold(0u64, |sum, file| sum.checked_add(*sizes.get(file)?))?;
    let size_mb = u32::try_from(total.div_ceil(1_000_000)).unwrap_or(0);
    let languages = card_languages(json);
    Some((
        sizes,
        languages.clone(),
        HfDiscoveredModel {
            repo_id: repo_id.to_owned(),
            display_name: humanize_sherpa_repo(repo_id),
            runtime,
            files,
            size_mb,
            languages,
            likes,
        },
    ))
}

fn segment(s: &str) -> bool {
    !matches!(s, "" | "." | "..")
        && s.len() < 180
        && s.bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"-_.".contains(&c))
}

fn trit_files(entry: &Remote) -> Option<Vec<String>> {
    let mut parts = entry.download.split_ascii_whitespace();
    if !entry.speech_to_text
        || !segment(&entry.name)
        || entry.repo.split('/').count() != 2
        || !entry.repo.split('/').all(segment)
        || parts.next() != Some("hf")
        || parts.next() != Some("download")
        || parts.next() != Some(&entry.repo)
    {
        return None;
    }
    let files = parts
        .take_while(|s| *s != "--local-dir")
        .map(String::from)
        .collect::<Vec<_>>();
    if files.len() > 32
        || !files.iter().all(|f| segment(f))
        || !files
            .iter()
            .any(|f| f.ends_with(".safetensors") || f.ends_with(".gguf") || f.ends_with(".nemo"))
    {
        return None;
    }
    Some(files)
}

pub fn file(dir: &Path, tab: Tab) -> std::path::PathBuf {
    dir.join(format!("speech-catalog-{}.json", tab.default_model()))
}

pub async fn refresh(
    reg: &ModelRegistry,
    tab: Tab,
    proxy: Option<String>,
) -> Result<Listing, String> {
    let mut builder = reqwest::Client::builder()
        .user_agent("SpeechTranslate/2")
        .timeout(Duration::from_secs(15));
    if let Some(p) = proxy.filter(|p| !p.is_empty()) {
        builder = builder.proxy(reqwest::Proxy::all(p).map_err(|_| "Invalid model proxy")?);
    }
    let client = builder.build().map_err(|_| "Cannot open catalog client")?;
    let mut listing = Listing::default();
    if tab == Tab::Trit {
        let data = client
            .get(TRIT)
            .send()
            .await
            .map_err(|_| "Trit catalog unreachable")?
            .error_for_status()
            .map_err(|_| "Trit catalog unavailable")?
            .json::<Value>()
            .await
            .map_err(|_| "Invalid Trit listing")?;
        listing.trit = data["models"]
            .as_array()
            .ok_or("Missing model list")?
            .iter()
            .take(500)
            .filter_map(|v| serde_json::from_value(v.clone()).ok())
            .filter(|r| trit_files(r).is_some())
            .collect();
        if listing.trit.is_empty() {
            return Err("Empty speech catalog".into());
        }
        let known_repos: BTreeSet<String> = reg
            .templates(tab)
            .filter_map(|m| {
                let has_lang = m.languages.iter().any(|l| l != "auto");
                if !has_lang {
                    return None;
                }
                match &m.source {
                    ModelSource::HuggingFace { repo_id, .. } => Some(repo_id.to_ascii_lowercase()),
                    _ => None,
                }
            })
            .collect();
        let lang_repos: Vec<String> = listing
            .trit
            .iter()
            .map(|r| r.repo.clone())
            .filter(|r| !known_repos.contains(&r.to_ascii_lowercase()))
            .collect::<BTreeSet<_>>()
            .into_iter()
            .take(150)
            .collect();
        let mut fetch_langs = futures::stream::iter(lang_repos)
            .map(|repo| {
                let client = client.clone();
                async move {
                    let json = client
                        .get(format!(
                            "https://huggingface.co/api/models/{repo}?expand=cardData"
                        ))
                        .send()
                        .await
                        .ok()?
                        .error_for_status()
                        .ok()?
                        .json::<Value>()
                        .await
                        .ok()?;
                    let langs = card_languages(&json);
                    (!langs.is_empty()).then_some((repo, langs))
                }
            })
            .buffer_unordered(8);
        while let Some(result) = fetch_langs.next().await {
            if let Some((repo, langs)) = result {
                listing.languages.insert(repo, langs);
            }
        }
    } else {
        let mut repos = reg
            .templates(tab)
            .filter_map(|m| match &m.source {
                ModelSource::HuggingFace {
                    repo_id, revision, ..
                } if revision == "main" => Some(repo_id.clone()),
                _ => None,
            })
            .collect::<BTreeSet<_>>();
        let mut discovered_likes = BTreeMap::<String, u32>::new();
        if tab == Tab::OnnxLocal {
            if let Ok(resp) = client.get(HF_SHERPA_SEARCH).send().await
                && let Ok(resp) = resp.error_for_status()
                && let Ok(items) = resp.json::<Vec<Value>>().await
            {
                for item in items.into_iter().take(500) {
                    let Some(id) = item["id"].as_str() else {
                        continue;
                    };
                    if id.split('/').count() != 2 || !id.split('/').all(segment) {
                        continue;
                    }
                    let lower = id.to_ascii_lowercase();
                    if [
                        "streaming",
                        "kws",
                        "tts",
                        "punct",
                        "vad",
                        "diar",
                        "apk",
                        "libs",
                        "wheels",
                        "cmake",
                        "speaker",
                        "audio-tag",
                        "funasr-nano",
                        "source-models",
                    ]
                    .iter()
                    .any(|skip| lower.contains(skip))
                    {
                        continue;
                    }
                    let is_supported = lower.contains("parakeet")
                        || lower.contains("canary")
                        || lower.contains("sense-voice")
                        || lower.contains("moonshine")
                        || lower.contains("zipformer")
                        || lower.contains("nemo-ctc")
                        || lower.contains("paraformer");
                    if !is_supported {
                        continue;
                    }
                    let likes = item["likes"].as_u64().unwrap_or(0) as u32;
                    discovered_likes.insert(id.to_owned(), likes);
                    if repos.len() < 150 {
                        repos.insert(id.to_owned());
                    }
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
                    if tab == Tab::OnnxLocal
                        && let Some((sizes, langs, model)) =
                            sherpa_model_from_hf(&repo, &json, likes)
                    {
                        return Some((repo, sizes, langs, Some(model)));
                    }
                    let files = json["siblings"]
                        .as_array()?
                        .iter()
                        .filter_map(|f| {
                            Some((f["rfilename"].as_str()?.to_owned(), f["size"].as_u64()?))
                        })
                        .collect::<BTreeMap<_, _>>();
                    let langs = card_languages(&json);
                    (!files.is_empty()).then_some((repo, files, langs, None))
                }
            })
            .buffer_unordered(8);
        while let Some(result) = fetch.next().await {
            if let Some((repo, files, langs, hf_model)) = result {
                listing.sizes.insert(repo.clone(), files);
                if !langs.is_empty() {
                    listing.languages.insert(repo, langs);
                }
                if let Some(model) = hf_model {
                    listing.hf_models.push(model);
                }
            }
        }
        listing.hf_models.sort_by(|a, b| {
            b.likes
                .cmp(&a.likes)
                .then_with(|| a.repo_id.cmp(&b.repo_id))
        });
        if listing.sizes.is_empty() {
            return Err("No model metadata available. Keeping the existing list.".into());
        }
    }
    listing.timestamp = chrono::Utc::now().timestamp();
    Ok(listing)
}

impl Listing {
    pub fn merge_previous(&mut self, old: Self) {
        for (repo, files) in old.sizes {
            self.sizes.entry(repo).or_insert(files);
        }
        for (repo, langs) in old.languages {
            self.languages.entry(repo).or_insert(langs);
        }
        if self.hf_models.is_empty() {
            self.hf_models = old.hf_models;
        }
    }

    pub fn apply(&self, reg: &mut ModelRegistry, tab: Tab) {
        let mut models = reg.templates(tab).cloned().collect::<Vec<_>>();
        let Some(base) = models.iter().find(|m| m.id == tab.default_model()).cloned() else {
            return;
        };
        if tab == Tab::OnnxLocal {
            for item in &self.hf_models {
                if !item.runtime.is_onnx_asr()
                    || item.repo_id.split('/').count() != 2
                    || !item.repo_id.split('/').all(segment)
                    || crate::sherpa::graphs(&item.runtime, &item.files).is_err()
                {
                    continue;
                }
                let slug = item
                    .repo_id
                    .rsplit('/')
                    .next()
                    .unwrap_or(&item.repo_id)
                    .trim_start_matches("sherpa-onnx-")
                    .to_ascii_lowercase();
                let id = format!("onnx-hf-{slug}");
                if models.iter().any(|m| {
                    m.id == id
                        || matches!(
                            &m.source,
                            ModelSource::HuggingFace { repo_id, .. }
                                if repo_id.eq_ignore_ascii_case(&item.repo_id)
                        )
                }) {
                    continue;
                }
                let mut spec = base.clone();
                spec.id = id;
                spec.display_name = item.display_name.clone();
                spec.description = if item.languages.is_empty() {
                    "Sherpa ONNX · Hugging Face".into()
                } else {
                    format!("Sherpa ONNX · {}", item.languages.join(" ").to_uppercase())
                };
                spec.runtime = item.runtime.clone();
                spec.quantization = if item.files.iter().any(|f| f.contains(".int8.")) {
                    Quantization::Int8
                } else if item.files.iter().any(|f| f.contains(".fp16.")) {
                    Quantization::Fp16
                } else {
                    Quantization::Fp32
                };
                spec.source = ModelSource::HuggingFace {
                    repo_id: item.repo_id.clone(),
                    revision: "main".into(),
                    files: item.files.clone(),
                };
                spec.original_url = Some(format!("https://huggingface.co/{}", item.repo_id));
                spec.size_mb = item.size_mb;
                spec.vram_mb = 0;
                spec.languages = if item.languages.is_empty() {
                    vec!["auto".into()]
                } else {
                    item.languages.clone()
                };
                spec.supports_translate_to_en = item.runtime == ModelRuntime::OnnxCanary;
                spec.is_user_defined = false;
                spec.is_modified = false;
                spec.tags = vec!["sherpa-onnx".into(), "hf-discovered".into()];
                models.push(spec);
            }
        }
        if tab == Tab::Trit {
            for item in &self.trit {
                let Some(files) = trit_files(item) else {
                    continue;
                };
                let name = match item.name.as_str() {
                    "parakeet-redux" => "parakeet",
                    "canary-1b-v2" => "canary",
                    "moonshine-tiny" => "moonshine",
                    "whisper-tiny" => "whisper",
                    "qwen3-asr-0.6b" => "qwen-06",
                    other => other,
                };
                let id = format!("trit-{name}");
                if models.iter().any(|m|m.id==id || matches!(&m.source,ModelSource::HuggingFace{repo_id,files:f,..} if repo_id.eq_ignore_ascii_case(&item.repo) && f==&files)){continue;}
                let mut spec = base.clone();
                spec.id = id;
                spec.display_name = format!("Trit · {}", item.name);
                spec.languages = vec!["auto".into()];
                spec.original_url = Some(format!("https://huggingface.co/{}", item.repo));
                spec.tags = vec!["trit".into()];
                spec.size_mb = item.mb;
                spec.quantization = Quantization::Custom("Catalog".into());
                spec.source = ModelSource::HuggingFace {
                    repo_id: item.repo.clone(),
                    revision: "main".into(),
                    files,
                };
                models.push(spec);
            }
        }
        if tab == Tab::WhisperCpp
            && let Some(files) = self.sizes.get("ggerganov/whisper.cpp")
        {
            for filename in files.keys() {
                let Some(model) = filename
                    .strip_prefix("ggml-")
                    .and_then(|s| s.strip_suffix(".bin"))
                else {
                    continue;
                };
                if !segment(model)
                    || !["tiny", "base", "small", "medium", "large"]
                        .iter()
                        .any(|prefix| model.starts_with(prefix))
                {
                    continue;
                }
                let id = format!("whisper-{model}");
                if !models.iter().any(|m| m.id == id) {
                    let mut spec = base.clone();
                    spec.id = id;
                    spec.display_name = format!("Whisper {model}");
                    spec.description = "From the whisper.cpp catalog".into();
                    spec.original_url = Some(format!(
                        "https://huggingface.co/ggerganov/whisper.cpp/blob/main/{filename}"
                    ));
                    spec.tags = vec!["whisper".into()];
                    spec.vram_mb = 0;
                    spec.sha256 = None;
                    spec.quantization = Quantization::Custom("GGML".into());
                    spec.supports_translate_to_en =
                        !model.contains(".en") && !model.contains("turbo");
                    if model.contains(".en") {
                        spec.languages = vec!["en".into()];
                    }
                    spec.source = ModelSource::HuggingFace {
                        repo_id: "ggerganov/whisper.cpp".into(),
                        revision: "main".into(),
                        files: vec![filename.clone()],
                    };
                    models.push(spec);
                }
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
    fn offline_cache_extends_defaults_and_keeps_user_models() {
        let root = std::env::temp_dir().join(uuid::Uuid::new_v4().to_string());
        std::fs::create_dir_all(&root).unwrap();
        let tab = Tab::WhisperCpp;
        let mut reg = ModelRegistry::load(root.join("user.json"), root.join("models"));
        let mut custom = reg.templates(tab).next().unwrap().clone();
        custom.id = "custom-offline".into();
        reg.add_custom_model(custom).unwrap();
        let mut listing = Listing::default();
        listing
            .sizes
            .entry("ggerganov/whisper.cpp".into())
            .or_default()
            .insert("ggml-base-test.bin".into(), 15_000_001);
        let path = file(&root, tab);
        std::fs::write(&path, serde_json::to_vec(&listing).unwrap()).unwrap();
        let saved: Listing = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
        saved.apply(&mut reg, tab);
        assert_eq!(reg.get("whisper-base-test").unwrap().spec.size_mb, 16);
        assert!(reg.is_custom("custom-offline"));
        assert!(reg.get(tab.default_model()).is_some());
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn hf_onnx_discovery_caches_languages_and_keeps_templates_clean() {
        let root = std::env::temp_dir().join(uuid::Uuid::new_v4().to_string());
        std::fs::create_dir_all(&root).unwrap();
        let tab = Tab::OnnxLocal;
        let mut reg = ModelRegistry::load(root.join("user.json"), root.join("models"));
        let before_templates = reg.templates(tab).count();
        let payload = serde_json::json!({
            "cardData": { "language": ["en", "fr", "mul"] },
            "siblings": [
                { "rfilename": "encoder.onnx", "size": 20_000_000 },
                { "rfilename": "encoder.int8.onnx", "size": 10_000_000 },
                { "rfilename": "decoder.int8.onnx", "size": 2_000_000 },
                { "rfilename": "joiner.int8.onnx", "size": 1_000_000 },
                { "rfilename": "tokens.txt", "size": 50_000 }
            ]
        });
        let (sizes, langs, model) = sherpa_model_from_hf(
            "csukuangfj/sherpa-onnx-nemo-parakeet-demo-int8",
            &payload,
            9,
        )
        .unwrap();
        assert_eq!(langs, ["en", "fr"]);
        assert_eq!(model.size_mb, 14);
        assert_eq!(
            model.files,
            [
                "encoder.int8.onnx",
                "decoder.int8.onnx",
                "joiner.int8.onnx",
                "tokens.txt"
            ]
        );
        let listing = Listing {
            timestamp: 100,
            sizes: BTreeMap::from([(model.repo_id.clone(), sizes)]),
            languages: BTreeMap::from([(model.repo_id.clone(), langs)]),
            hf_models: vec![model],
            trit: vec![],
        };
        let path = file(&root, tab);
        std::fs::write(&path, serde_json::to_vec(&listing).unwrap()).unwrap();
        let saved: Listing = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
        saved.apply(&mut reg, tab);
        let added = reg.get("onnx-hf-nemo-parakeet-demo-int8").unwrap().spec;
        assert_eq!(added.size_mb, 14);
        assert_eq!(added.languages, ["en", "fr"]);
        assert!(added.tags.iter().any(|t| t == "hf-discovered"));
        assert!(!added.tags.iter().any(|t| t == "recommended"));
        assert_eq!(reg.templates(tab).count(), before_templates);
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn never_executes_manifest_or_accepts_paths() {
        let mut item = Remote {
            name: "test".into(),
            repo: "org/test".into(),
            download: "hf download org/test weights.gguf --local-dir cache".into(),
            mb: 42,
            speech_to_text: true,
        };
        assert_eq!(trit_files(&item).unwrap(), ["weights.gguf"]);
        for text in [
            "hf download org/test ../weights.gguf",
            "hf download org/test weights.gguf && cmd",
            "hf download wrong/test weights.gguf",
        ] {
            item.download = text.into();
            assert!(trit_files(&item).is_none());
        }
    }
}

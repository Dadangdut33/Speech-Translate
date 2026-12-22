//! Read data only from fixed catalog endpoints. Never execute the CLI examples
//! in the upstream manifest or replace a user's custom models and overrides.
use crate::registry::ModelRegistry;
use futures::StreamExt;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use st_core::{AsrBackendTab as Tab, ModelSource, Quantization};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
    time::Duration,
};

const TRIT: &str = "https://raw.githubusercontent.com/Hi9841/trit/main/site/catalog.json";
#[derive(Clone, Default, Serialize, Deserialize)]
pub struct Listing {
    pub timestamp: i64,
    sizes: BTreeMap<String, BTreeMap<String, u64>>,
    trit: Vec<Remote>,
}

#[derive(Clone, Deserialize, Serialize)]
struct Remote {
    name: String,
    repo: String,
    download: String,
    mb: u32,
    speech_to_text: bool,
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
    } else {
        let repos = reg
            .templates(tab)
            .filter_map(|m| match &m.source {
                ModelSource::HuggingFace {
                    repo_id, revision, ..
                } if revision == "main" => Some(repo_id.clone()),
                _ => None,
            })
            .collect::<BTreeSet<_>>();
        let mut fetch = futures::stream::iter(repos)
            .map(|repo| {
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
                    let files = json["siblings"]
                        .as_array()?
                        .iter()
                        .filter_map(|f| {
                            Some((f["rfilename"].as_str()?.to_owned(), f["size"].as_u64()?))
                        })
                        .collect::<BTreeMap<_, _>>();
                    (!files.is_empty()).then_some((repo, files))
                }
            })
            .buffer_unordered(3);
        while let Some(result) = fetch.next().await {
            if let Some((repo, files)) = result {
                listing.sizes.insert(repo, files);
            }
        }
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
    }

    pub fn apply(&self, reg: &mut ModelRegistry, tab: Tab) {
        let mut models = reg.templates(tab).cloned().collect::<Vec<_>>();
        let Some(base) = models.iter().find(|m| m.id == tab.default_model()).cloned() else {
            return;
        };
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
            if let ModelSource::HuggingFace { repo_id, files, .. } = &spec.source
                && let Some(sizes) = self.sizes.get(repo_id)
                && let Some(total) = files
                    .iter()
                    .try_fold(0u64, |sum, file| sum.checked_add(*sizes.get(file)?))
                && let Ok(mb) = u32::try_from(total.div_ceil(1_000_000))
            {
                spec.size_mb = mb;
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

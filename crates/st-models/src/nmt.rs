//! Verified split encoder/decoder exports. Keep model IDs, downloads and the picker together.
use st_core::{
    ModelInferenceParams, ModelKind, ModelRuntime, ModelSource, ModelSpec, Quantization,
};

pub const NLLB: &str = "onnx-nllb-200-distilled-600m";
pub const M2M: &str = "onnx-m2m100-418m-int8";
pub const FILES: [&str; 4] = [
    "onnx/encoder_model_quantized.onnx",
    "onnx/decoder_model_quantized.onnx",
    "tokenizer.json",
    "config.json",
];

use std::path::{Path, PathBuf};

pub fn directory(root: &Path, spec: &ModelSpec) -> PathBuf {
    match &spec.source {
        ModelSource::LocalPath { path } => PathBuf::from(path),
        _ => root.join(spec.storage_subdir()),
    }
}

pub fn graph_path(dir: &Path, name: &str) -> PathBuf {
    let flat = dir.join(name);
    if flat.is_file() {
        flat
    } else {
        dir.join("onnx").join(name)
    }
}

pub fn missing_file(dir: &Path) -> Option<&'static str> {
    FILES
        .into_iter()
        .find(|name| match name.strip_prefix("onnx/") {
            Some(graph) => !graph_path(dir, graph).is_file(),
            None => !dir.join(name).is_file(),
        })
}

pub struct Model {
    pub id: &'static str,
    pub name: &'static str,
    pub pair: Option<(&'static str, &'static str)>,
    repo: &'static str,
    pub mb: u32,
}

pub const MODELS: &[Model] = &[
    Model {
        id: NLLB,
        name: "NLLB-200 Distilled 600M",
        pair: None,
        repo: "nllb-200-distilled-600M",
        mb: 906,
    },
    Model {
        id: M2M,
        name: "M2M-100 418M",
        pair: None,
        repo: "m2m100_418M",
        mb: 635,
    },
    Model {
        id: "onnx-opus-mt-ja-en",
        name: "Opus-MT Japanese → English",
        pair: Some(("ja", "en")),
        repo: "opus-mt-ja-en",
        mb: 114,
    },
    Model {
        id: "onnx-opus-mt-en-id",
        name: "Opus-MT English → Indonesian",
        pair: Some(("en", "id")),
        repo: "opus-mt-en-id",
        mb: 107,
    },
    Model {
        id: "onnx-opus-mt-en-de",
        name: "Opus-MT English → German",
        pair: Some(("en", "de")),
        repo: "opus-mt-en-de",
        mb: 111,
    },
    Model {
        id: "onnx-opus-mt-en-fr",
        name: "Opus-MT English → French",
        pair: Some(("en", "fr")),
        repo: "opus-mt-en-fr",
        mb: 112,
    },
];

pub(crate) fn models() -> impl Iterator<Item = ModelSpec> {
    MODELS.iter().map(|m| ModelSpec {
        id: m.id.into(),
        display_name: format!("{} (ONNX INT8)", m.name),
        description: "Offline neural translation with ONNX Runtime.".into(),
        kind: ModelKind::TranslationNmt,
        runtime: ModelRuntime::OnnxNmt,
        quantization: Quantization::Int8,
        source: ModelSource::HuggingFace {
            repo_id: format!("Xenova/{}", m.repo),
            revision: "main".into(),
            files: FILES.iter().map(|f| f.to_string()).collect(),
        },
        sha256: None,
        original_url: None,
        size_mb: m.mb,
        vram_mb: 0,
        languages: m
            .pair
            .map(|(a, b)| vec![a.into(), b.into()])
            .unwrap_or_else(|| vec!["multilingual".into()]),
        supports_translate_to_en: m.pair.is_none_or(|(_, b)| b == "en"),
        supports_word_timestamps: false,
        supports_streaming: false,
        params: ModelInferenceParams::default(),
        is_user_defined: false,
        is_modified: false,
        tags: vec!["offline".into(), "translation".into()],
    })
}

/// Custom checkpoints use a built-in template for tokenizer and language direction.
pub fn template(spec: &ModelSpec) -> &str {
    spec.tags
        .iter()
        .find_map(|t| t.strip_prefix("template:"))
        .unwrap_or(&spec.id)
}
pub fn pair(spec: &ModelSpec) -> Option<(&str, &str)> {
    match spec.languages.as_slice() {
        [from, to] => Some((from, to)),
        _ => None,
    }
}

pub fn repository_files(files: &[String]) -> Result<Vec<String>, String> {
    FILES
        .iter()
        .map(|name| {
            let leaf = name.rsplit('/').next().unwrap_or(name);
            files
                .iter()
                .find(|file| file.as_str() == *name)
                .or_else(|| {
                    files
                        .iter()
                        .find(|file| file.rsplit('/').next() == Some(leaf))
                })
                .cloned()
                .ok_or_else(|| format!("Missing {name}. Use a split, quantized ONNX export."))
        })
        .collect()
}

fn opus(repo: &str) -> Option<ModelSpec> {
    let suffix = repo.strip_prefix("Xenova/opus-mt-")?;
    let (a, b) = suffix.split_once('-')?;
    let langs = st_core::lang_cache::nmt_default_languages();
    let name = |code: &str| {
        langs
            .iter()
            .find(|l| l.code == code)
            .map(|l| l.name.as_str())
    };
    let mut spec = models().find(|m| m.id == "onnx-opus-mt-ja-en")?;
    spec.id = format!("onnx-opus-mt-{suffix}");
    spec.display_name = format!("Opus-MT {} → {} (ONNX INT8)", name(a)?, name(b)?);
    spec.languages = vec![a.into(), b.into()];
    spec.supports_translate_to_en = b == "en";
    spec.size_mb = 0;
    spec.tags.push("hf-discovered".into());
    if let ModelSource::HuggingFace { repo_id, .. } = &mut spec.source {
        *repo_id = repo.into();
    }
    Some(spec)
}

/// Reconstruct discovered directions even after clearing the cached listing.
pub fn resolve(paths: &st_core::AppPaths, id: &str) -> Option<ModelSpec> {
    if let Some(spec) = models().find(|m| m.id == id) {
        return Some(spec);
    }
    if let Some(repo) = id.strip_prefix("onnx-opus-mt-") {
        return opus(&format!("Xenova/opus-mt-{repo}"));
    }
    let registry = crate::ModelRegistry::load(paths.user_models_file(), paths.models_dir.clone());
    registry
        .spec(id)
        .filter(|m| m.runtime == ModelRuntime::OnnxNmt)
        .cloned()
}

#[derive(Default, serde::Serialize, serde::Deserialize)]
pub struct Listing(std::collections::BTreeSet<String>);

impl Listing {
    pub fn apply(&self, registry: &mut crate::ModelRegistry) {
        for model in self.0.iter().filter_map(|repo| opus(repo)) {
            registry.merge_default(model);
        }
    }
    /// Restore user-selected and installed models even when the network cache was cleared.
    pub async fn restore(dir: &Path, models_dir: &Path, profiles: Vec<String>) -> Self {
        let mut listing = Self::cached(dir).await;
        let mut ids = profiles;
        if let Ok(mut entries) = tokio::fs::read_dir(models_dir.join("nmt")).await {
            while let Ok(Some(entry)) = entries.next_entry().await {
                ids.push(entry.file_name().to_string_lossy().into_owned());
            }
        }
        for id in ids {
            if let Some(suffix) = id.strip_prefix("onnx-opus-mt-") {
                let repo = format!("Xenova/opus-mt-{suffix}");
                if opus(&repo).is_some() {
                    listing.0.insert(repo);
                }
            }
        }
        listing
    }

    async fn cached(dir: &Path) -> Self {
        let bytes = tokio::fs::read(dir.join("nmt-listing.json"))
            .await
            .unwrap_or_default();
        serde_json::from_slice(&bytes).unwrap_or_default()
    }
    pub async fn refresh(dir: &Path, proxy: Option<String>) -> Result<Self, String> {
        let mut builder = reqwest::Client::builder().timeout(std::time::Duration::from_secs(25));
        if let Some(url) = proxy {
            builder = builder
                .proxy(reqwest::Proxy::all(url).map_err(|_| "Invalid proxy for model listings.")?);
        }
        let client = builder
            .build()
            .map_err(|_| "Could not create download client.")?;
        const CATALOG: &str =
            "https://huggingface.co/api/models?author=Xenova&search=opus-mt-&full=true&limit=500";
        let entries: Vec<serde_json::Value> = client
            .get(CATALOG)
            .send()
            .await
            .and_then(|r| r.error_for_status())
            .map_err(|e| format!("Could not refresh Hugging Face models. {e}"))?
            .json()
            .await
            .map_err(|_| "Invalid model listing.")?;
        let mut listing = Self::cached(dir).await;
        let mut found = false;
        for entry in entries {
            let Some(repo) = entry["id"].as_str() else {
                continue;
            };
            let Some(files) = entry["siblings"].as_array() else {
                continue;
            };
            if FILES
                .iter()
                .all(|name| files.iter().any(|s| s["rfilename"] == *name))
                && opus(repo).is_some()
            {
                listing.0.insert(repo.to_owned());
                found = true;
            }
        }
        if !found {
            return Err(
                "No compatible split Opus-MT exports found. Kept the existing list.".into(),
            );
        }
        let bytes = serde_json::to_vec(&listing).map_err(|e| e.to_string())?;
        tokio::fs::create_dir_all(dir)
            .await
            .map_err(|e| e.to_string())?;
        tokio::fs::write(dir.join("nmt-listing.json"), bytes)
            .await
            .map_err(|e| e.to_string())?;
        Ok(listing)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn custom_models_require_both_graphs_and_keep_the_template() {
        let root = std::env::temp_dir().join(uuid::Uuid::new_v4().to_string());
        let paths = st_core::AppPaths::resolve_from_base(root.clone(), None, None);
        let folder = root.join("external");
        let local = folder.to_string_lossy();
        std::fs::create_dir_all(folder.join("onnx")).unwrap();
        let mut registry =
            crate::ModelRegistry::load(paths.user_models_file(), paths.models_dir.clone());
        let base = registry.spec(M2M).unwrap();
        let add = |path: &str, files: &str| {
            crate::custom::custom_model(base, "Model", path, files, "", "")
        };
        assert!(add(&local, "").is_err());
        assert!(add("example/model", "onnx/encoder_model_quantized.onnx").is_err());
        assert!(add("example/model", "").is_ok());
        for file in FILES {
            std::fs::write(folder.join(file), b"stub").unwrap();
        }
        let spec = add(&local, "").unwrap();
        let id = spec.id.clone();
        registry.add_custom_model(spec).unwrap();
        let resolved = resolve(&paths, &id).unwrap();
        assert_eq!(template(&resolved), M2M);
        assert_eq!(directory(&paths.models_dir, &resolved), folder);
        assert!(missing_file(&folder).is_none());
        registry.delete_custom_model(&id, true).unwrap();
        assert!(folder.join("config.json").is_file());
        std::fs::remove_dir_all(root).unwrap();
    }

    #[tokio::test]
    async fn discovered_pairs_survive_cache_loss_without_duplicating_builtins() {
        let root = std::env::temp_dir().join(uuid::Uuid::new_v4().to_string());
        let paths = st_core::AppPaths::resolve_from_base(root.clone(), None, None);
        let id = "onnx-opus-mt-nl-en";
        let mut registry =
            crate::ModelRegistry::load(paths.user_models_file(), paths.models_dir.clone());
        let listing = Listing::restore(
            &paths.cache_dir,
            &paths.models_dir,
            vec![
                id.into(),
                "onnx-opus-mt-ja-en".into(),
                "onnx-opus-mt-mul-en".into(),
            ],
        )
        .await;
        listing.apply(&mut registry);
        listing.apply(&mut registry);
        assert_eq!(registry.nmt_specs().count(), MODELS.len() + 1);
        let spec = resolve(&paths, id).unwrap();
        assert_eq!(pair(&spec), Some(("nl", "en")));
        assert_eq!(registry.spec(id).unwrap().source, spec.source);
        assert!(registry.spec("onnx-opus-mt-mul-en").is_none());
    }
}

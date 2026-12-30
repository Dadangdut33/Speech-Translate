//! Search the Hub by supported family. Cache only validated model identities,
//! never arbitrary paths or download URLs returned by a listing.
use super::*;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

#[derive(Default, Serialize, Deserialize)]
pub struct Listing {
    pub timestamp: i64,
    ids: BTreeSet<String>,
}

#[derive(Deserialize)]
struct Entry {
    id: String,
    #[serde(default)]
    siblings: Vec<File>,
    #[serde(default)]
    gated: serde_json::Value,
    #[serde(default)]
    private: bool,
}

#[derive(Deserialize)]
struct File {
    rfilename: String,
}

impl Entry {
    fn compatible(&self) -> Option<ModelSpec> {
        if self.private || !(self.gated.is_null() || self.gated == false) {
            return None;
        }
        let has = |name: &str| self.siblings.iter().any(|f| f.rfilename == name);
        let flat = !FILES.iter().all(|file| has(file));
        if flat
            && !FILES
                .iter()
                .all(|file| has(file.trim_start_matches("onnx/")))
        {
            return None;
        }
        // The downloader installs four self-contained files, without external tensors.
        if self
            .siblings
            .iter()
            .any(|f| f.rfilename.contains("_quantized.onnx_data"))
        {
            return None;
        }
        model(&self.id, flat)
    }
}

/// Keep existing Xenova IDs and encode other repository names reversibly for
/// offline use after cache loss. Hub names cannot contain a double hyphen.
fn model(repo: &str, flat: bool) -> Option<ModelSpec> {
    let (author, name) = repo.split_once('/')?;
    if [author, name].iter().any(|part| {
        part.is_empty()
            || part.len() > 96
            || part.contains("--")
            || part.contains("..")
            || part.starts_with(['.', '-'])
            || part.ends_with(['.', '-'])
            || !part
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
    }) {
        return None;
    }
    let lower = name.to_ascii_lowercase();
    let base = lower.strip_prefix("onnx-").unwrap_or(&lower);
    let mut spec = if let Some(suffix) = base.strip_prefix("opus-mt-") {
        let suffix = suffix.strip_suffix("-onnx").unwrap_or(suffix);
        let (a, b) = suffix.split_once('-')?;
        static LANGUAGES: std::sync::LazyLock<Vec<st_core::LanguageEntry>> =
            std::sync::LazyLock::new(|| {
                let mut languages = st_core::lang_cache::nmt_default_languages();
                languages.extend(st_core::lang_cache::builtin_languages());
                languages
            });
        let languages = &*LANGUAGES;
        let language = |code: &str| {
            languages
                .iter()
                .find(|l| l.code == code && code != "auto")
                .map(|l| l.name.as_str())
        };
        let mut spec = models().find(|m| m.id == "onnx-opus-mt-ja-en")?;
        spec.id = format!("onnx-opus-mt-{suffix}");
        spec.display_name = format!("Opus-MT {} → {}", language(a)?, language(b)?);
        spec.languages = vec![a.into(), b.into()];
        spec.supports_translate_to_en = b == "en";
        spec
    } else {
        let template = if base.starts_with("nllb-200-") {
            NLLB
        } else if base.starts_with("m2m100") || base.starts_with("m2m-100") {
            M2M
        } else {
            return None;
        };
        let mut spec = models().find(|m| m.id == template)?;
        spec.tags.push(format!("template:{template}"));
        spec.display_name = name.to_owned();
        spec
    };
    let original = matches!(&spec.source, ModelSource::HuggingFace {repo_id,..} if repo_id==repo);
    let legacy_opus = author == "Xenova" && spec.id == format!("onnx-{name}");
    if flat || !(original || legacy_opus) {
        let prefix = if flat { "onnx-hf-flat" } else { "onnx-hf-repo" };
        spec.id = format!("{prefix}-{author}--{name}");
        spec.display_name.push_str(&format!(" · {author}"));
    }
    spec.size_mb = 0;
    spec.tags.push("hf-discovered".into());
    if let ModelSource::HuggingFace { repo_id, files, .. } = &mut spec.source {
        *repo_id = repo.to_owned();
        if flat {
            for file in files {
                *file = file.trim_start_matches("onnx/").to_owned();
            }
        }
    }
    Some(spec)
}

pub(super) fn from_id(id: &str) -> Option<ModelSpec> {
    if let Some(suffix) = id.strip_prefix("onnx-opus-mt-") {
        return model(&format!("Xenova/opus-mt-{suffix}"), false);
    }
    let flat = id.starts_with("onnx-hf-flat-");
    let parts = id.strip_prefix(if flat {
        "onnx-hf-flat-"
    } else {
        "onnx-hf-repo-"
    })?;
    let (owner, name) = parts.split_once("--")?;
    model(&format!("{owner}/{name}"), flat).filter(|s| s.id == id)
}

impl Listing {
    pub fn apply(&self, registry: &mut crate::ModelRegistry) {
        for spec in self.ids.iter().filter_map(|id| from_id(id)) {
            registry.merge_default(spec);
        }
    }

    pub async fn restore(dir: &Path, models_dir: &Path, mut profiles: Vec<String>) -> Self {
        let mut listing = Self::cached(dir).await;
        if let Ok(mut entries) = tokio::fs::read_dir(models_dir.join("nmt")).await {
            while let Ok(Some(entry)) = entries.next_entry().await {
                profiles.push(entry.file_name().to_string_lossy().into_owned());
            }
        }
        listing
            .ids
            .extend(profiles.into_iter().filter(|id| from_id(id).is_some()));
        listing
    }

    async fn cached(dir: &Path) -> Self {
        let Ok(bytes) = tokio::fs::read(dir.join("nmt-listing.json")).await else {
            return Self::default();
        };
        serde_json::from_slice(&bytes).unwrap_or_else(|_| {
            let old: Vec<String> = serde_json::from_slice(&bytes).unwrap_or_default();
            Self {
                timestamp: 0,
                ids: old
                    .iter()
                    .filter_map(|repo| model(repo, false).map(|m| m.id))
                    .collect(),
            }
        })
    }

    /// Match the speech catalog refresh interval when the settings tab opens.
    pub async fn recent(dir: &Path) -> Option<Self> {
        let cached = Self::cached(dir).await;
        (!cached.ids.is_empty()
            && (0..86_400).contains(&(chrono::Utc::now().timestamp() - cached.timestamp)))
        .then_some(cached)
    }

    pub async fn refresh(dir: &Path, proxy: Option<String>) -> Result<Self, String> {
        let mut builder = reqwest::Client::builder().timeout(std::time::Duration::from_secs(35));
        if let Some(url) = proxy {
            builder = builder
                .proxy(reqwest::Proxy::all(url).map_err(|_| "Invalid proxy for model listings.")?);
        }
        let client = builder
            .build()
            .map_err(|_| "Could not create download client.")?;
        let mut listing = Self::cached(dir).await;
        let searches = ["opus-mt-", "nllb-200", "m2m100", "m2m-100"];
        let results =
            futures::future::join_all(searches.iter().map(|term| search(&client, term))).await;
        let mut found = BTreeSet::new();
        for result in results {
            found.extend(result?);
        }
        if found.is_empty() {
            return Err("No compatible split INT8 models found. Kept the existing list.".into());
        }
        listing.ids.extend(found);
        listing.timestamp = chrono::Utc::now().timestamp();
        let bytes = serde_json::to_vec(&listing).map_err(|e| e.to_string())?;
        tokio::fs::create_dir_all(dir)
            .await
            .map_err(|e| e.to_string())?;
        let tmp = dir.join("nmt-listing.tmp");
        tokio::fs::write(&tmp, bytes)
            .await
            .map_err(|e| e.to_string())?;
        tokio::fs::rename(tmp, dir.join("nmt-listing.json"))
            .await
            .map_err(|e| e.to_string())?;
        Ok(listing)
    }
}

async fn search(client: &reqwest::Client, term: &str) -> Result<BTreeSet<String>, String> {
    let mut url =
        format!("https://huggingface.co/api/models?search={term}&filter=onnx&full=true&limit=500");
    let mut ids = BTreeSet::new();
    let mut seen = BTreeSet::new();
    while seen.insert(url.clone()) {
        let response = client
            .get(&url)
            .send()
            .await
            .and_then(|r| r.error_for_status())
            .map_err(|e| format!("Could not refresh Hugging Face models. {}", e.without_url()))?;
        let next = response
            .headers()
            .get(reqwest::header::LINK)
            .and_then(|h| h.to_str().ok())
            .and_then(next_link);
        let entries = response
            .json::<Vec<Entry>>()
            .await
            .map_err(|_| "Invalid Hugging Face model listing.")?;
        ids.extend(entries.iter().filter_map(|e| e.compatible().map(|s| s.id)));
        let Some(next) = next else { break };
        url = next;
    }
    Ok(ids)
}

fn next_link(header: &str) -> Option<String> {
    header.split(',').find_map(|link| {
        let (url, rel) = link.trim().strip_prefix('<')?.split_once('>')?;
        (rel.contains("rel=\"next\"") && url.starts_with("https://huggingface.co/api/models?"))
            .then(|| url.to_owned())
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    fn fixture(id: &str) -> Entry {
        Entry {
            id: id.into(),
            private: false,
            gated: serde_json::Value::Bool(false),
            siblings: FILES
                .iter()
                .map(|name| File {
                    rfilename: name.to_string(),
                })
                .collect(),
        }
    }

    #[test]
    fn split_exports_round_trip_without_a_network_cache() {
        let mut entry = fixture("onnx-community/opus-mt-en-es");
        let spec = entry.compatible().unwrap();
        assert_eq!(pair(&spec), Some(("en", "es")));
        assert_eq!(from_id(&spec.id).unwrap().source, spec.source);
        assert_ne!(spec.id, model("Xenova/opus-mt-en-es", false).unwrap().id);
        entry.siblings.pop();
        assert!(entry.compatible().is_none());
        for (name, family) in [
            ("community/nllb-200-distilled-600M", NLLB),
            ("community/m2m100-onnx", M2M),
        ] {
            let mut entry = fixture(name);
            for file in &mut entry.siblings {
                file.rfilename = file.rfilename.trim_start_matches("onnx/").to_string();
            }
            let spec = entry.compatible().unwrap();
            let restored = from_id(&spec.id).unwrap();
            assert_eq!(template(&restored), family);
            assert_eq!(restored.source, spec.source);
            assert!(pair(&restored).is_none());
            entry.gated = serde_json::Value::String("auto".into());
            assert!(entry.compatible().is_none());
        }
        assert!(fixture("somebody/opus-mt-en-mul").compatible().is_none());
        assert!(fixture("../opus-mt-en-es").compatible().is_none());
    }

    #[tokio::test]
    async fn legacy_cache_and_catalog_pagination() {
        let dir = std::env::temp_dir().join(uuid::Uuid::new_v4().to_string());
        tokio::fs::create_dir_all(&dir).await.unwrap();
        let file = dir.join("nmt-listing.json");
        tokio::fs::write(&file, br#"["Xenova/opus-mt-en-es"]"#)
            .await
            .unwrap();
        let mut cache = Listing::cached(&dir).await;
        assert!(cache.ids.contains("onnx-opus-mt-en-es"));
        assert!(Listing::recent(&dir).await.is_none());
        cache.timestamp = chrono::Utc::now().timestamp();
        tokio::fs::write(&file, serde_json::to_vec(&cache).unwrap())
            .await
            .unwrap();
        assert!(Listing::recent(&dir).await.is_some());
        tokio::fs::remove_dir_all(&dir).await.unwrap();
        assert_eq!(
            next_link(r#"<https://huggingface.co/api/models?cursor=2>; rel="next""#).as_deref(),
            Some("https://huggingface.co/api/models?cursor=2")
        );
        assert!(next_link(r#"<https://other.example/api/models?cursor=2>; rel="next""#).is_none());
    }
}

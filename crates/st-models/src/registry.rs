use crate::catalog::builtin_catalog;
use serde::{Deserialize, Serialize};
use st_core::{ModelKind, ModelSource, ModelSpec};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum RegistryError {
    #[error("Model '{0}' not found")]
    NotFound(String),
    #[error("Model ID '{0}' already exists")]
    AlreadyExists(String),
    #[error("IO error: {0}")]
    Io(#[from] std::io::Error),
    #[error("JSON error: {0}")]
    Json(#[from] serde_json::Error),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InstalledState {
    /// Cloud / API model — ready immediately (subject to API key if required).
    CloudReady,
    /// Local weights exist on disk at the resolved path.
    Installed { path: PathBuf, total_bytes: u64 },
    /// Local weights not yet downloaded.
    NotDownloaded,
    /// User-specified local path does not exist.
    MissingLocalFile { expected_path: PathBuf },
}

impl InstalledState {
    pub fn is_ready(&self) -> bool {
        matches!(self, Self::CloudReady | Self::Installed { .. })
    }

    pub fn badge_label(&self) -> String {
        match self {
            Self::CloudReady => "Cloud Ready".into(),
            Self::Installed { total_bytes, .. } => {
                let mb = *total_bytes as f64 / (1024.0 * 1024.0);
                format!("Installed ({mb:.1} MB)")
            }
            Self::NotDownloaded => "Not Downloaded".into(),
            Self::MissingLocalFile { .. } => "Missing File".into(),
        }
    }
}

#[derive(Debug, Clone)]
pub struct ModelWithStatus {
    pub spec: ModelSpec,
    pub state: InstalledState,
}

/// Transparent user overlay stored at `<config_dir>/user_models.json`.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct UserModelOverlay {
    /// Overrides for built-in models (keyed by model ID).
    #[serde(default)]
    overrides: BTreeMap<String, ModelSpec>,
    /// Completely custom models added by the user.
    #[serde(default)]
    custom_models: Vec<ModelSpec>,
    /// Built-in model IDs hidden by the user.
    #[serde(default)]
    hidden_builtins: BTreeSet<String>,
}

/// Transparent, user-editable Model Registry merging curated built-ins with `user_models.json`.
#[derive(Debug, Clone)]
pub struct ModelRegistry {
    builtins: std::sync::Arc<Vec<ModelSpec>>,
    overlay: UserModelOverlay,
    user_file: PathBuf,
    models_dir: PathBuf,
    /// Dynamically discovered TTS voices/speakers keyed by model ID or Hugging Face repo ID.
    tts_voices: BTreeMap<String, Vec<String>>,
}

impl ModelRegistry {
    pub fn load(user_file: PathBuf, models_dir: PathBuf) -> Self {
        let overlay = if user_file.exists() {
            std::fs::read_to_string(&user_file)
                .ok()
                .and_then(|raw| serde_json::from_str::<UserModelOverlay>(&raw).ok())
                .unwrap_or_default()
        } else {
            UserModelOverlay::default()
        };
        Self {
            builtins: std::sync::Arc::new(builtin_catalog()),
            overlay,
            user_file,
            models_dir,
            tts_voices: BTreeMap::new(),
        }
    }

    pub fn set_models_dir(&mut self, models_dir: PathBuf) {
        self.models_dir = models_dir;
    }

    pub fn models_dir(&self) -> &Path {
        &self.models_dir
    }

    pub fn user_file(&self) -> &Path {
        &self.user_file
    }

    pub fn save(&self) -> Result<(), RegistryError> {
        if let Some(parent) = self.user_file.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let json = serde_json::to_string_pretty(&self.overlay)?;
        std::fs::write(&self.user_file, json)?;
        Ok(())
    }

    /// Return all visible models (built-ins with user overrides applied + user custom models).
    pub fn list(&self, kind_filter: Option<ModelKind>) -> Vec<ModelWithStatus> {
        self.list_matching(|spec| kind_filter.is_none_or(|kind| spec.kind == kind))
    }

    /// Filter metadata before checking local files. Opening another engine's
    /// tab should never probe the entire Trit catalog.
    pub fn list_matching(&self, include: impl Fn(&ModelSpec) -> bool) -> Vec<ModelWithStatus> {
        self.builtins
            .iter()
            .filter(|item| !self.overlay.hidden_builtins.contains(&item.id))
            .map(|item| self.overlay.overrides.get(&item.id).unwrap_or(item))
            .chain(&self.overlay.custom_models)
            .filter(|spec| include(spec))
            .map(|spec| ModelWithStatus {
                state: self.installed_state(spec),
                spec: spec.clone(),
            })
            .collect()
    }

    pub(crate) fn merge_default(&mut self, spec: ModelSpec) {
        if self.overlay.custom_models.iter().any(|m| m.id == spec.id) {
            return;
        }
        let builtin = std::sync::Arc::make_mut(&mut self.builtins);
        if let Some(original) = builtin.iter_mut().find(|m| m.id == spec.id) {
            if original.runtime == spec.runtime {
                if spec.size_mb > 0 {
                    original.size_mb = spec.size_mb;
                }
                let needs_langs =
                    original.languages.is_empty() || original.languages.iter().all(|l| l == "auto");
                let has_langs =
                    !spec.languages.is_empty() && spec.languages.iter().any(|l| l != "auto");
                if needs_langs && has_langs {
                    original.languages = spec.languages;
                }
            }
        } else {
            builtin.push(spec);
        }
    }

    pub fn nmt_specs(&self) -> impl Iterator<Item = &ModelSpec> {
        self.builtins
            .iter()
            .filter(|m| !self.overlay.hidden_builtins.contains(&m.id))
            .map(|m| self.overlay.overrides.get(&m.id).unwrap_or(m))
            .chain(&self.overlay.custom_models)
            .filter(|m| m.runtime == st_core::ModelRuntime::OnnxNmt)
    }

    pub fn templates(&self, tab: st_core::AsrBackendTab) -> impl Iterator<Item = &ModelSpec> {
        self.builtins.iter().filter(move |spec| {
            spec.kind == ModelKind::Asr
                && !spec.tags.iter().any(|t| t == "hf-discovered")
                && match &spec.runtime {
                    st_core::ModelRuntime::RustAsr(e) => tab
                        .engine()
                        .is_some_and(|selected| selected.family() == e.family()),
                    st_core::ModelRuntime::WhisperCpp => tab == st_core::AsrBackendTab::WhisperCpp,
                    st_core::ModelRuntime::CloudOpenAi => false,
                    runtime => runtime.is_onnx_asr() && tab == st_core::AsrBackendTab::OnnxLocal,
                }
        })
    }

    pub fn tts_templates(&self, tab: st_core::TtsBackendTab) -> impl Iterator<Item = &ModelSpec> {
        self.builtins.iter().filter(move |spec| {
            spec.kind == ModelKind::Tts
                && !spec.tags.iter().any(|t| t == "hf-discovered")
                && match &spec.runtime {
                    st_core::ModelRuntime::PocketTts => tab == st_core::TtsBackendTab::Pocket,
                    st_core::ModelRuntime::OnnxKokoroTts => tab == st_core::TtsBackendTab::Kokoro,
                    st_core::ModelRuntime::OnnxPiperTts => tab == st_core::TtsBackendTab::Piper,
                    _ => false,
                }
        })
    }

    pub fn set_tts_voices(&mut self, key: String, voices: Vec<String>) {
        if !voices.is_empty() {
            self.tts_voices.insert(key, voices);
        }
    }

    pub fn discovered_tts_voices(&self, spec: &ModelSpec) -> Option<&[String]> {
        if let Some(v) = self.tts_voices.get(&spec.id) {
            return Some(v.as_slice());
        }
        if let ModelSource::HuggingFace { repo_id, .. } = &spec.source
            && let Some(v) = self.tts_voices.get(repo_id)
        {
            return Some(v.as_slice());
        }
        None
    }

    pub fn pocket_lang_key(spec: &ModelSpec) -> Option<&str> {
        spec.tags
            .iter()
            .find_map(|tag| tag.strip_prefix("pocket-lang:"))
    }

    fn pocket_hf_snapshots_dir(&self) -> PathBuf {
        self.models_dir
            .join("tts")
            .join("pocket-tts")
            .join("hub")
            .join("models--kyutai--pocket-tts-without-voice-cloning")
            .join("snapshots")
    }

    fn pocket_hf_cached_lang(&self, lang: &str) -> Option<(PathBuf, u64)> {
        let snaps = self.pocket_hf_snapshots_dir();
        let entries = std::fs::read_dir(&snaps).ok()?;
        let mut found_dir: Option<PathBuf> = None;
        let mut total = 0u64;
        for entry in entries.flatten() {
            let lang_dir = entry.path().join("languages").join(lang);
            let weights = lang_dir.join("model.safetensors");
            if let Ok(meta) = std::fs::metadata(&weights)
                && meta.is_file()
                && meta.len() > 0
            {
                total += dir_or_file_size(&lang_dir);
                if found_dir.is_none() {
                    found_dir = Some(lang_dir);
                }
            }
        }
        found_dir.map(|path| (path, total))
    }

    pub fn spec(&self, id: &str) -> Option<&ModelSpec> {
        // Profile pickers query individual IDs. Avoid probing every installed model
        // (including unrelated model directories) for each lookup.
        let builtin = self
            .builtins
            .iter()
            .find(|m| m.id == id && !self.overlay.hidden_builtins.contains(id))
            .map(|m| self.overlay.overrides.get(id).unwrap_or(m));
        builtin.or_else(|| self.overlay.custom_models.iter().find(|m| m.id == id))
    }

    pub fn get(&self, id: &str) -> Option<ModelWithStatus> {
        let spec = self.spec(id)?;
        Some(ModelWithStatus {
            spec: spec.clone(),
            state: self.installed_state(spec),
        })
    }

    /// Add a brand-new user-defined model (local file, HF repo, direct URL, or custom Cloud API).
    pub fn add_custom_model(&mut self, mut spec: ModelSpec) -> Result<(), RegistryError> {
        if self.get(&spec.id).is_some() {
            return Err(RegistryError::AlreadyExists(spec.id));
        }
        spec.is_user_defined = true;
        spec.is_modified = false;
        self.overlay.custom_models.push(spec);
        self.save()
    }

    /// Modify ANY model — either a custom model or overriding a built-in model transparently.
    pub fn update_model(&mut self, mut spec: ModelSpec) -> Result<(), RegistryError> {
        if let Some(existing) = self
            .overlay
            .custom_models
            .iter_mut()
            .find(|m| m.id == spec.id)
        {
            spec.is_user_defined = true;
            *existing = spec;
            return self.save();
        }
        if self.builtins.iter().any(|b| b.id == spec.id) {
            spec.is_user_defined = false;
            spec.is_modified = true;
            self.overlay.overrides.insert(spec.id.clone(), spec);
            return self.save();
        }
        Err(RegistryError::NotFound(spec.id))
    }

    /// Revert a modified built-in model back to its curated defaults.
    pub fn reset_builtin_model(&mut self, id: &str) -> Result<(), RegistryError> {
        self.overlay.overrides.remove(id);
        self.overlay.hidden_builtins.remove(id);
        self.save()
    }

    /// Remove a custom model (or hide a built-in model from the list).
    pub fn remove_model(&mut self, id: &str) -> Result<(), RegistryError> {
        if let Some(pos) = self.overlay.custom_models.iter().position(|m| m.id == id) {
            self.overlay.custom_models.remove(pos);
            return self.save();
        }
        if self.builtins.iter().any(|b| b.id == id) {
            self.overlay.hidden_builtins.insert(id.to_string());
            return self.save();
        }
        Err(RegistryError::NotFound(id.to_string()))
    }

    /// Return the underlying built-in spec if `id` corresponds to a curated model.
    pub fn is_custom(&self, id: &str) -> bool {
        self.overlay.custom_models.iter().any(|m| m.id == id)
    }

    /// Delete a custom model permanently (optionally deleting its downloaded local files).
    pub fn delete_custom_model(
        &mut self,
        id: &str,
        delete_files: bool,
    ) -> Result<(), RegistryError> {
        if delete_files {
            if let Some(m) = self
                .overlay
                .custom_models
                .iter()
                .find(|m| m.id == id)
                .cloned()
            {
                if !matches!(
                    m.source,
                    ModelSource::LocalPath { .. } | ModelSource::CloudApi { .. }
                ) {
                    let dir = self.model_dir_for(&m);
                    if dir.exists() {
                        let _ = std::fs::remove_dir_all(&dir);
                    }
                }
            }
        }
        if let Some(pos) = self.overlay.custom_models.iter().position(|m| m.id == id) {
            self.overlay.custom_models.remove(pos);
            return self.save();
        }
        Err(RegistryError::NotFound(id.to_string()))
    }

    /// Delete downloaded local weight files for a model (leaves Cloud or user-imported external paths untouched).
    pub fn delete_downloaded_files(&self, id: &str) -> Result<(), RegistryError> {
        let model = self
            .get(id)
            .ok_or_else(|| RegistryError::NotFound(id.to_string()))?;
        if matches!(
            model.spec.source,
            ModelSource::LocalPath { .. } | ModelSource::CloudApi { .. }
        ) {
            return Ok(());
        }
        if model.spec.runtime == st_core::ModelRuntime::PocketTts
            && let Some(lang) = Self::pocket_lang_key(&model.spec)
            && let Ok(entries) = std::fs::read_dir(self.pocket_hf_snapshots_dir())
        {
            for entry in entries.flatten() {
                let lang_dir = entry.path().join("languages").join(lang);
                if lang_dir.exists() {
                    let _ = std::fs::remove_dir_all(&lang_dir);
                }
            }
        }
        let dir = self.model_dir_for(&model.spec);
        if dir.exists() {
            std::fs::remove_dir_all(&dir)?;
        }
        Ok(())
    }

    /// Resolve the local storage directory for a downloadable model (`PathBuf`, fixing #80!).
    pub fn model_dir_for(&self, spec: &ModelSpec) -> PathBuf {
        self.models_dir.join(spec.storage_subdir())
    }

    /// Resolve the primary model file path on disk (for whisper.cpp `.bin` or single-file ONNX).
    pub fn primary_file_for(&self, spec: &ModelSpec) -> Option<PathBuf> {
        match &spec.source {
            ModelSource::LocalPath { path } => Some(PathBuf::from(path)),
            ModelSource::DirectUrl { filename, .. } => {
                Some(self.model_dir_for(spec).join(filename))
            }
            ModelSource::HuggingFace { files, .. } => files.first().map(|f| {
                let leaf = Path::new(f)
                    .file_name()
                    .map(|n| n.to_string_lossy().to_string())
                    .unwrap_or_else(|| f.clone());
                self.model_dir_for(spec).join(leaf)
            }),
            ModelSource::CloudApi { .. } => None,
        }
    }

    pub fn installed_state(&self, spec: &ModelSpec) -> InstalledState {
        if spec.runtime == st_core::ModelRuntime::OnnxNmt {
            let dir = crate::nmt::directory(&self.models_dir, spec);
            return if crate::nmt::missing_file(&dir).is_none() {
                InstalledState::Installed {
                    path: dir,
                    total_bytes: 0,
                }
            } else if matches!(spec.source, ModelSource::LocalPath { .. }) {
                InstalledState::MissingLocalFile { expected_path: dir }
            } else {
                InstalledState::NotDownloaded
            };
        }
        if spec.runtime == st_core::ModelRuntime::PocketTts
            && let Some(lang) = Self::pocket_lang_key(spec)
            && let Some((path, total_bytes)) = self.pocket_hf_cached_lang(lang)
        {
            return InstalledState::Installed { path, total_bytes };
        }
        match &spec.source {
            ModelSource::CloudApi { .. } => InstalledState::CloudReady,
            ModelSource::LocalPath { path } => {
                let p = PathBuf::from(path);
                if (spec.runtime.is_onnx_asr() && p.is_dir())
                    || (!spec.runtime.is_onnx_asr() && p.is_file())
                    || (matches!(spec.runtime, st_core::ModelRuntime::RustAsr(_)) && p.is_dir())
                {
                    let bytes = p
                        .metadata()
                        .ok()
                        .filter(|m| m.is_file())
                        .map_or(0, |m| m.len());
                    InstalledState::Installed {
                        path: p,
                        total_bytes: bytes,
                    }
                } else {
                    InstalledState::MissingLocalFile { expected_path: p }
                }
            }
            ModelSource::DirectUrl { filename, .. } => {
                let target = self.model_dir_for(spec).join(filename);
                if target.exists() {
                    InstalledState::Installed {
                        total_bytes: dir_or_file_size(&target),
                        path: target,
                    }
                } else {
                    InstalledState::NotDownloaded
                }
            }
            ModelSource::HuggingFace { files, .. } => {
                let dir = self.model_dir_for(spec);
                if files.is_empty() {
                    return InstalledState::NotDownloaded;
                }
                let mut total = 0u64;
                for f in files {
                    let leaf = Path::new(f)
                        .file_name()
                        .map(|n| n.to_string_lossy().to_string())
                        .unwrap_or_else(|| f.clone());
                    let p = dir.join(leaf);
                    if !p.exists() {
                        return InstalledState::NotDownloaded;
                    }
                    total += dir_or_file_size(&p);
                }
                InstalledState::Installed {
                    path: dir,
                    total_bytes: total,
                }
            }
        }
    }
}

/// Parsed representation of any user-entered model URL or HuggingFace repo ID.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ParsedModelUrl {
    /// Specific file on HuggingFace Hub (`.../blob/{rev}/{file}` or `.../resolve/{rev}/{file}`).
    HuggingFaceFile {
        repo_id: String,
        revision: String,
        file: String,
        original_url: String,
    },
    /// HuggingFace repository root (`owner/repo` or `https://huggingface.co/owner/repo`).
    HuggingFaceRepo {
        repo_id: String,
        original_url: String,
    },
    /// GitHub release asset / raw file / blob URL pointing to a concrete weight file.
    GitHubFile {
        repo_slug: String,
        download_url: String,
        filename: String,
        original_url: String,
    },
    /// GitHub repository URL (`https://github.com/owner/repo`).
    GitHubRepo {
        repo_slug: String,
        original_url: String,
    },
    /// Any other direct HTTP(S) download URL.
    DirectFile { url: String, filename: String },
}

/// Parses a HuggingFace blob/resolve/repo URL, bare `owner/repo` ID, GitHub URL, or direct weight link.
/// Preserves the exact `revision` and `file` path for `/blob/` and `/resolve/` URLs so fetching
/// `https://huggingface.co/ggerganov/whisper.cpp/blob/main/ggml-large-v2.bin` targets ONLY `ggml-large-v2.bin`!
pub fn parse_model_source_url(raw_input: &str) -> ParsedModelUrl {
    let raw = raw_input.trim();
    // Strip query string / fragment only when inspecting path segments, keep original_url intact.
    let no_frag = raw.split('#').next().unwrap_or(raw);
    let no_query = no_frag.split('?').next().unwrap_or(no_frag);

    if let Some(after_hf) = no_query.split("huggingface.co/").nth(1) {
        let parts: Vec<&str> = after_hf
            .trim_matches('/')
            .split('/')
            .filter(|p| !p.is_empty())
            .collect();
        if parts.len() >= 2 {
            let repo_id = format!("{}/{}", parts[0], parts[1]);
            // .../blob/<rev>/<path...> or .../resolve/<rev>/<path...> or .../raw/<rev>/<path...>
            if parts.len() >= 5 && matches!(parts[2], "blob" | "resolve" | "raw") {
                let revision = parts[3].to_string();
                let file = parts[4..].join("/");
                return ParsedModelUrl::HuggingFaceFile {
                    repo_id,
                    revision,
                    file,
                    original_url: raw.to_string(),
                };
            }
            return ParsedModelUrl::HuggingFaceRepo {
                repo_id,
                original_url: format!("https://huggingface.co/{}/{}", parts[0], parts[1]),
            };
        }
    }

    if let Some(after_gh) = no_query.split("github.com/").nth(1) {
        let parts: Vec<&str> = after_gh
            .trim_matches('/')
            .split('/')
            .filter(|p| !p.is_empty())
            .collect();
        if parts.len() >= 2 {
            let repo_slug = format!("{}/{}", parts[0], parts[1]);
            // Release download asset: /owner/repo/releases/download/tag/filename
            if parts.len() >= 6 && parts[2] == "releases" && parts[3] == "download" {
                let filename = parts.last().copied().unwrap_or("model.bin").to_string();
                return ParsedModelUrl::GitHubFile {
                    repo_slug,
                    download_url: raw.to_string(),
                    filename,
                    original_url: raw.to_string(),
                };
            }
            // GitHub blob / raw file: /owner/repo/blob/branch/path/to/file
            if parts.len() >= 5 && matches!(parts[2], "blob" | "raw") {
                let rev = parts[3];
                let path = parts[4..].join("/");
                let filename = parts.last().copied().unwrap_or("model.bin").to_string();
                let download_url = format!(
                    "https://raw.githubusercontent.com/{}/{rev}/{path}",
                    repo_slug
                );
                return ParsedModelUrl::GitHubFile {
                    repo_slug,
                    download_url,
                    filename,
                    original_url: raw.to_string(),
                };
            }
            return ParsedModelUrl::GitHubRepo {
                repo_slug,
                original_url: format!("https://github.com/{}/{}", parts[0], parts[1]),
            };
        }
    }

    if raw.starts_with("http://") || raw.starts_with("https://") {
        let filename = no_query
            .rsplit('/')
            .next()
            .filter(|s| !s.is_empty())
            .unwrap_or("model.bin")
            .to_string();
        return ParsedModelUrl::DirectFile {
            url: raw.to_string(),
            filename,
        };
    }

    // Bare HuggingFace repo ID (`owner/repo`)
    let clean = no_query.trim_matches('/');
    ParsedModelUrl::HuggingFaceRepo {
        repo_id: clean.to_string(),
        original_url: format!("https://huggingface.co/{clean}"),
    }
}

/// Derives a readable display name from a model weight filename (e.g. `ggml-large-v2.bin` -> `ggml-large-v2`).
pub fn humanize_model_filename(file: &str) -> String {
    let leaf = Path::new(file)
        .file_name()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| file.to_string());
    let stem = leaf
        .strip_suffix(".bin")
        .or_else(|| leaf.strip_suffix(".gguf"))
        .or_else(|| leaf.strip_suffix(".onnx"))
        .or_else(|| leaf.strip_suffix(".safetensors"))
        .or_else(|| leaf.strip_suffix(".pt"))
        .unwrap_or(&leaf);
    if stem.is_empty() {
        leaf
    } else {
        stem.to_string()
    }
}

fn dir_or_file_size(path: &Path) -> u64 {
    if path.is_file() {
        return std::fs::metadata(path).map(|m| m.len()).unwrap_or(0);
    }
    let mut total = 0;
    if let Ok(entries) = std::fs::read_dir(path) {
        for e in entries.flatten() {
            total += dir_or_file_size(&e.path());
        }
    }
    total
}

#[cfg(test)]
mod tests {
    use super::*;
    use st_core::{ModelInferenceParams, ModelRuntime, Quantization};

    #[test]
    fn supports_custom_models_and_builtin_overrides() {
        let tmp = std::env::temp_dir().join(format!("st-reg-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        let mut reg = ModelRegistry::load(tmp.join("user_models.json"), tmp.join("models"));

        let mut custom = ModelSpec {
            id: "my-custom-whisper".into(),
            display_name: "My Fine-Tuned Whisper".into(),
            description: "Custom local GGML weights".into(),
            kind: ModelKind::Asr,
            runtime: ModelRuntime::WhisperCpp,
            quantization: Quantization::Q5_0,
            source: ModelSource::LocalPath {
                path: tmp.join("custom.bin").to_string_lossy().to_string(),
            },
            sha256: None,
            original_url: None,
            size_mb: 120,
            vram_mb: 500,
            languages: vec!["id".into()],
            supports_translate_to_en: true,
            supports_word_timestamps: true,
            supports_streaming: false,
            params: ModelInferenceParams::default(),
            is_user_defined: true,
            is_modified: false,
            tags: vec!["custom".into()],
        };
        reg.add_custom_model(custom.clone()).unwrap();
        assert!(reg.get("my-custom-whisper").is_some());

        // Modify a built-in model transparently
        let mut small = reg.get("whisper-small-q5_1").unwrap().spec;
        small.params.beam_size = 5;
        reg.update_model(small).unwrap();

        // Reload from disk and verify persistence
        let reloaded = ModelRegistry::load(tmp.join("user_models.json"), tmp.join("models"));
        assert_eq!(
            reloaded
                .get("whisper-small-q5_1")
                .unwrap()
                .spec
                .params
                .beam_size,
            5
        );
        assert!(reloaded.get("whisper-small-q5_1").unwrap().spec.is_modified);
        custom.display_name = "Updated Custom".into();
        reg.update_model(custom.clone()).unwrap();
        assert_eq!(
            reg.get("my-custom-whisper").unwrap().spec.display_name,
            "Updated Custom"
        );
        reg.delete_custom_model("my-custom-whisper", false).unwrap();
        assert!(reg.get("my-custom-whisper").is_none());
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn parses_hf_blob_resolve_repo_and_github_urls_accurately() {
        let blob = parse_model_source_url(
            "https://huggingface.co/ggerganov/whisper.cpp/blob/main/ggml-large-v2.bin",
        );
        assert_eq!(
            blob,
            ParsedModelUrl::HuggingFaceFile {
                repo_id: "ggerganov/whisper.cpp".into(),
                revision: "main".into(),
                file: "ggml-large-v2.bin".into(),
                original_url:
                    "https://huggingface.co/ggerganov/whisper.cpp/blob/main/ggml-large-v2.bin"
                        .into(),
            }
        );

        let resolve = parse_model_source_url(
            "https://huggingface.co/csukuangfj/sherpa-onnx-sense-voice-zh-en-ja-ko-yue-2024-07-17/resolve/main/model.int8.onnx?download=true",
        );
        assert!(matches!(
            resolve,
            ParsedModelUrl::HuggingFaceFile {
                ref repo_id,
                ref file,
                ..
            } if repo_id == "csukuangfj/sherpa-onnx-sense-voice-zh-en-ja-ko-yue-2024-07-17"
                && file == "model.int8.onnx"
        ));

        let repo = parse_model_source_url("https://huggingface.co/nvidia/parakeet-tdt-0.6b-v2");
        assert!(matches!(
            repo,
            ParsedModelUrl::HuggingFaceRepo { ref repo_id, .. }
                if repo_id == "nvidia/parakeet-tdt-0.6b-v2"
        ));

        let gh_rel = parse_model_source_url(
            "https://github.com/org/repo/releases/download/v1.0/model-q5.bin",
        );
        assert!(matches!(
            gh_rel,
            ParsedModelUrl::GitHubFile { ref filename, .. } if filename == "model-q5.bin"
        ));

        assert_eq!(
            humanize_model_filename("ggml-large-v2.bin"),
            "ggml-large-v2"
        );
        assert_eq!(
            humanize_model_filename("sub/dir/model.int8.onnx"),
            "model.int8"
        );
    }
}

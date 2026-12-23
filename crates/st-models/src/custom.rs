//! Bind a custom checkpoint to a compatible model architecture on its own tab.
use crate::{ParsedModelUrl as Link, parse_model_source_url};
use st_core::{ModelRuntime, ModelSource, ModelSpec, Quantization, RustEngine};

fn safe_filename(name: &str) -> bool {
    !name.is_empty()
        && !name.contains(['\\', ':', '?', '#'])
        && name
            .split('/')
            .all(|s| !matches!(s, "" | "." | "..") && !s.chars().any(char::is_control))
}

pub fn custom_model(
    base: &ModelSpec,
    name: &str,
    url: &str,
    weights: &str,
    docs: &str,
    notes: &str,
) -> Result<ModelSpec, String> {
    let mut spec = base.clone();
    let mut files: Vec<_> = weights
        .split(',')
        .map(str::trim)
        .filter(|x| !x.is_empty())
        .map(str::to_owned)
        .collect();
    let source = if std::path::Path::new(url).is_absolute() {
        let path = std::path::Path::new(url);
        match base.runtime {
            ModelRuntime::RustAsr(_) if !path.is_dir() => {
                return Err("Select the folder containing the model files.".into());
            }
            ModelRuntime::RustAsr(_) => (),
            _ => {
                let ext = if matches!(base.runtime, ModelRuntime::WhisperCpp) {
                    "bin"
                } else {
                    "onnx"
                };
                if !path.is_file()
                    || !path
                        .extension()
                        .is_some_and(|e| e.eq_ignore_ascii_case(ext))
                {
                    return Err(format!("Select an existing .{ext} model file."));
                }
            }
        }
        ModelSource::LocalPath { path: url.into() }
    } else {
        match parse_model_source_url(url) {
            Link::HuggingFaceRepo { repo_id, .. } => {
                if files.is_empty()
                    && let ModelSource::HuggingFace {
                        files: defaults, ..
                    } = &base.source
                {
                    files = defaults.clone();
                }
                ModelSource::HuggingFace {
                    repo_id,
                    revision: "main".into(),
                    files: files.clone(),
                }
            }
            Link::HuggingFaceFile {
                repo_id,
                revision,
                file,
                ..
            } => {
                if files.is_empty() {
                    files.push(file);
                }
                ModelSource::HuggingFace {
                    repo_id,
                    revision,
                    files: files.clone(),
                }
            }
            Link::GitHubRepo { .. } => {
                return Err("Choose a specific GitHub release asset or file.".into());
            }
            Link::GitHubFile {
                download_url: url,
                filename,
                ..
            }
            | Link::DirectFile { url, filename } => {
                if !url.starts_with("https://") {
                    return Err(
                        "Use an HTTPS download link or a Hugging Face repository ID.".into(),
                    );
                }
                if files.is_empty() {
                    files.push(filename);
                }
                if files.len() != 1 || files[0].contains('/') {
                    return Err("Direct links must have one local filename.".into());
                }
                ModelSource::DirectUrl {
                    url,
                    filename: files[0].clone(),
                }
            }
        }
    };
    if !matches!(source, ModelSource::LocalPath { .. }) {
        let mut seen = std::collections::HashSet::new();
        if files.is_empty()
            || files.iter().any(|f| {
                !safe_filename(f)
                    || !seen.insert(f.rsplit('/').next().unwrap_or_default().to_lowercase())
            })
        {
            return Err("Use distinct filenames without relative paths or drive letters.".into());
        }
        let has = |ext: &str| files.iter().any(|f| f.to_lowercase().ends_with(ext));
        let valid = match base.runtime {
            ModelRuntime::WhisperCpp => files.len() == 1 && has(".bin"),
            ModelRuntime::RustAsr(RustEngine::Trit) if has(".gguf") || has(".nemo") => {
                files.len() == 1
            }
            // The upstream Qwen3-ASR crate needs only a tokenizer, config and
            // weights. Some compatible checkpoints already bundle tokenizer.json.
            ModelRuntime::RustAsr(RustEngine::QwenCandle)
                if files.iter().any(|f| f == "tokenizer.json") =>
            {
                let has_file = |name: &str| files.iter().any(|f| f == name);
                let indexed_shards: Vec<_> = files
                    .iter()
                    .filter_map(|file| {
                        let Some(stem) = file.strip_suffix(".safetensors") else {
                            return None;
                        };
                        let Some((prefix, total)) = stem.rsplit_once("-of-") else {
                            return None;
                        };
                        let Some((base, index)) = prefix.rsplit_once('-') else {
                            return None;
                        };
                        if base != "model"
                            || index.len() != total.len()
                            || index.is_empty()
                            || !index.bytes().all(|b| b.is_ascii_digit())
                            || !total.bytes().all(|b| b.is_ascii_digit())
                        {
                            return None;
                        }
                        Some((index.parse::<usize>().ok()?, total.parse::<usize>().ok()?))
                    })
                    .collect();
                let complete_indexed_shards = indexed_shards
                    .first()
                    .map(|(_, total)| {
                        *total > 0
                            && indexed_shards.len() == *total
                            && indexed_shards.iter().all(|(_, count)| count == total)
                            && (1..=*total).all(|index| {
                                indexed_shards.iter().any(|(found, _)| *found == index)
                            })
                    })
                    .unwrap_or(false);
                has_file("config.json")
                    && (has_file("model.safetensors")
                        || (has_file("model.safetensors.index.json") && complete_indexed_shards))
            }
            ModelRuntime::RustAsr(_) => {
                has(".safetensors")
                    && has("config.json")
                    && match &base.source {
                        ModelSource::HuggingFace {
                            files: required, ..
                        } => required.iter().all(|req| {
                            files
                                .iter()
                                .any(|f| f.rsplit('/').next() == Some(req.as_str()))
                        }),
                        _ => true,
                    }
            }
            _ => has(".onnx"),
        };
        if !valid {
            return Err("Files do not match this architecture. Choose the matching template and include its weights, tokenizer and configuration files.".into());
        }
    }
    if !docs.is_empty() && !docs.starts_with("https://") {
        return Err("Use HTTPS for the documentation link.".into());
    }
    let slug = name
        .to_lowercase()
        .chars()
        .map(|c| if c.is_alphanumeric() { c } else { '-' })
        .collect::<String>();
    if slug.trim_matches('-').is_empty() {
        return Err("Include a letter or number in the model name.".into());
    }
    let slug = slug.trim_matches('-');
    // Keep IDs distinct when the storage layer replaces non-ASCII characters.
    let suffix = if slug.is_ascii() {
        slug.to_owned()
    } else {
        format!("u_{}", hex::encode(slug.as_bytes()))
    };
    spec.id = format!("custom-{}-{suffix}", base.id);
    spec.display_name = name.into();
    spec.source = source;
    spec.description = notes.into();
    spec.original_url = (!docs.is_empty()).then(|| docs.into());
    spec.tags = vec!["custom".into(), format!("template:{}", base.id)];
    spec.sha256 = None;
    spec.size_mb = 0;
    spec.vram_mb = 0;
    spec.quantization = Quantization::Custom("Custom".into());
    spec.is_user_defined = true;
    spec.is_modified = false;
    Ok(spec)
}

#[cfg(test)]
mod tests {
    #[test]
    fn qwen_accepts_prepared_tokenizer_and_rejects_incomplete_shards() {
        let models = crate::catalog::builtin_catalog();
        let base = models
            .iter()
            .find(|m| m.id == st_core::AsrBackendTab::Qwen.default_model())
            .unwrap();
        let register =
            |files: &str| super::custom_model(base, "Prepared", "owner/repo", files, "", "");
        assert!(register("config.json,tokenizer.json,model.safetensors").is_ok());
        assert!(register("config.json,tokenizer.json,model.safetensors.index.json,model-00001-of-00002.safetensors").is_err());
        assert!(register("config.json,tokenizer.json,model.safetensors.index.json,model-00001-of-00003.safetensors,model-00002-of-00003.safetensors,model-00003-of-00003.safetensors").is_ok());
        assert!(register("config.json,tokenizer.json,model.safetensors.index.json,weights-00001-of-00003.safetensors").is_err());
    }

    #[test]
    fn same_name_different_engines() {
        use st_core::AsrBackendTab::*;
        let models = crate::builtin_catalog();
        let mut ids = std::collections::HashSet::new();
        for tab in [WhisperCpp, OnnxLocal, Trit, Kyutai, Candle, Qwen] {
            let base = models.iter().find(|m| m.id == tab.default_model()).unwrap();
            let item = super::custom_model(base, "Demo", "owner/repo", "", "", "").unwrap();
            assert!(ids.insert(item.id));
            assert_eq!(item.runtime, base.runtime);
            let local = |name: &str| {
                super::custom_model(base, name, "owner/repo", "", "", "")
                    .unwrap()
                    .storage_subdir()
            };
            assert_ne!(local("字幕"), local("音声"));
            assert!(
                super::custom_model(base, "Demo", "owner/repo", "../wrong.bin", "", "").is_err()
            );
        }
    }
}

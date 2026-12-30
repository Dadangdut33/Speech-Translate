use futures::StreamExt;
use reqwest::header::RANGE;
use sha2::{Digest, Sha256};
use st_core::{ModelSource, ModelSpec};
use std::path::{Path, PathBuf};
use thiserror::Error;
use tokio::io::AsyncWriteExt;
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;

#[derive(Debug, Error)]
pub enum DownloadError {
    #[error("Model '{0}' is not downloadable (Cloud API or LocalPath)")]
    NotDownloadable(String),
    #[error("Download cancelled")]
    Cancelled,
    #[error("HTTP error ({status}): {url}")]
    HttpStatus { status: u16, url: String },
    #[error("SHA-256 mismatch: expected {expected}, got {actual}")]
    ChecksumMismatch { expected: String, actual: String },
    #[error("Network error: {0}")]
    Reqwest(#[from] reqwest::Error),
    #[error("IO error: {0}")]
    Io(#[from] std::io::Error),
}

#[derive(Debug, Clone)]
pub struct DownloadProgress {
    pub model_id: String,
    pub filename: String,
    pub downloaded_bytes: u64,
    pub total_bytes: Option<u64>,
    pub file_index: usize,
    pub total_files: usize,
}

impl DownloadProgress {
    pub fn fraction(&self) -> f32 {
        match self.total_bytes {
            Some(total) if total > 0 => {
                (self.downloaded_bytes as f32 / total as f32).clamp(0.0, 1.0)
            }
            _ => 0.0,
        }
    }
}

#[derive(Debug, Clone)]
pub enum DownloadEvent {
    Progress(DownloadProgress),
    Completed { model_id: String, path: PathBuf },
    Failed { model_id: String, error: String },
    Cancelled { model_id: String },
}

/// Resumable, SHA-256 verified HTTP & HuggingFace model downloader (fixes #80 custom dir bug).
#[derive(Clone)]
pub struct ModelDownloader {
    client: reqwest::Client,
    hf_mirror: String,
}

impl ModelDownloader {
    pub fn new(hf_mirror: impl Into<String>) -> Self {
        let client = reqwest::Client::builder()
            .user_agent("Speech-Translate/2.0")
            .build()
            .unwrap_or_default();
        let mirror = hf_mirror.into();
        let hf_mirror = if mirror.trim().is_empty() {
            "https://huggingface.co".into()
        } else {
            mirror.trim_end_matches('/').to_string()
        };
        Self { client, hf_mirror }
    }

    /// Resolve `(url, destination_file_path)` pairs for a downloadable model spec.
    pub fn resolve_targets(
        &self,
        spec: &ModelSpec,
        dest_dir: &Path,
    ) -> Result<Vec<(String, PathBuf)>, DownloadError> {
        match &spec.source {
            ModelSource::HuggingFace {
                repo_id,
                revision,
                files,
            } => {
                let mut targets = Vec::with_capacity(files.len());
                for file in files {
                    let clean_file = file.trim_start_matches('/');
                    let url = format!(
                        "{}/{repo_id}/resolve/{revision}/{clean_file}",
                        self.hf_mirror
                    );
                    let leaf = Path::new(clean_file)
                        .file_name()
                        .map(|n| n.to_string_lossy().to_string())
                        .unwrap_or_else(|| clean_file.to_string());
                    targets.push((url, dest_dir.join(leaf)));
                }
                Ok(targets)
            }
            ModelSource::DirectUrl { url, filename } => {
                Ok(vec![(url.clone(), dest_dir.join(filename))])
            }
            ModelSource::LocalPath { .. } | ModelSource::CloudApi { .. } => {
                Err(DownloadError::NotDownloadable(spec.id.clone()))
            }
        }
    }

    pub async fn download_model(
        &self,
        spec: &ModelSpec,
        dest_dir: &Path,
        cancel: CancellationToken,
        tx: Option<mpsc::UnboundedSender<DownloadEvent>>,
    ) -> Result<PathBuf, DownloadError> {
        let targets = self.resolve_targets(spec, dest_dir)?;
        tokio::fs::create_dir_all(dest_dir).await?;
        let total_files = targets.len();

        for (idx, (url, dest_path)) in targets.iter().enumerate() {
            if cancel.is_cancelled() {
                if let Some(tx) = &tx {
                    let _ = tx.send(DownloadEvent::Cancelled {
                        model_id: spec.id.clone(),
                    });
                }
                return Err(DownloadError::Cancelled);
            }

            let part_path = dest_path.with_extension("part");
            let existing_bytes = tokio::fs::metadata(&part_path)
                .await
                .map(|m| m.len())
                .unwrap_or(0);

            let mut req = self.client.get(url);
            if existing_bytes > 0 {
                req = req.header(RANGE, format!("bytes={existing_bytes}-"));
            }

            let resp = req.send().await?;
            let status = resp.status();
            if !(status.is_success() || status.as_u16() == 206) {
                let err = DownloadError::HttpStatus {
                    status: status.as_u16(),
                    url: url.clone(),
                };
                if let Some(tx) = &tx {
                    let _ = tx.send(DownloadEvent::Failed {
                        model_id: spec.id.clone(),
                        error: err.to_string(),
                    });
                }
                return Err(err);
            }

            let resumed = status.as_u16() == 206 && existing_bytes > 0;
            let total_bytes = resp
                .content_length()
                .map(|len| if resumed { len + existing_bytes } else { len });

            let mut file = if resumed {
                tokio::fs::OpenOptions::new()
                    .append(true)
                    .create(true)
                    .open(&part_path)
                    .await?
            } else {
                tokio::fs::File::create(&part_path).await?
            };

            let mut downloaded = if resumed { existing_bytes } else { 0 };
            let filename = dest_path
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_default();

            let mut stream = resp.bytes_stream();
            while let Some(chunk_res) = stream.next().await {
                if cancel.is_cancelled() {
                    if let Some(tx) = &tx {
                        let _ = tx.send(DownloadEvent::Cancelled {
                            model_id: spec.id.clone(),
                        });
                    }
                    return Err(DownloadError::Cancelled);
                }
                let chunk = chunk_res?;
                file.write_all(&chunk).await?;
                downloaded += chunk.len() as u64;
                if let Some(tx) = &tx {
                    let _ = tx.send(DownloadEvent::Progress(DownloadProgress {
                        model_id: spec.id.clone(),
                        filename: filename.clone(),
                        downloaded_bytes: downloaded,
                        total_bytes,
                        file_index: idx + 1,
                        total_files,
                    }));
                }
            }
            file.flush().await?;
            drop(file);

            if total_files == 1 {
                if let Some(expected_sha) = &spec.sha256 {
                    let actual = sha256_file(&part_path).await?;
                    if !actual.eq_ignore_ascii_case(expected_sha.trim()) {
                        let _ = tokio::fs::remove_file(&part_path).await;
                        return Err(DownloadError::ChecksumMismatch {
                            expected: expected_sha.clone(),
                            actual,
                        });
                    }
                }
            }

            tokio::fs::rename(&part_path, dest_path).await?;
        }

        let result_path = if total_files == 1 {
            targets[0].1.clone()
        } else {
            dest_dir.to_path_buf()
        };
        if let Some(tx) = &tx {
            let _ = tx.send(DownloadEvent::Completed {
                model_id: spec.id.clone(),
                path: result_path.clone(),
            });
        }
        Ok(result_path)
    }
}

async fn sha256_file(path: &Path) -> std::io::Result<String> {
    let path = path.to_path_buf();
    tokio::task::spawn_blocking(move || {
        use std::io::Read as _;
        let mut file = std::fs::File::open(path)?;
        let mut hasher = Sha256::new();
        let mut buf = [0u8; 64 * 1024];
        loop {
            let n = file.read(&mut buf)?;
            if n == 0 {
                break;
            }
            hasher.update(&buf[..n]);
        }
        Ok(hex::encode(hasher.finalize()))
    })
    .await
    .map_err(|e| std::io::Error::new(std::io::ErrorKind::Other, e))?
}

use super::types::*;
use futures::StreamExt;
use st_core::RustEngine;
use std::time::Duration;

// Generic GPU archives switched to CUDA 13 in ORT 1.27. Use only the
// CUDA 12 / cuDNN 9 releases compatible with the bundled NVIDIA libraries.
fn legacy_cuda12_asset(name: &str, prefix: &str) -> bool {
    name.strip_prefix(prefix)
        .and_then(|v| v.strip_prefix("1."))
        .and_then(|v| v.split_once('.'))
        .and_then(|(minor, _)| minor.parse::<u32>().ok())
        .is_some_and(|minor| (19..27).contains(&minor))
}

/// Pure asset matcher selecting the right official GitHub release archive for OS/CPU architecture.
pub fn select_release_asset_for_platform(
    pack_id: RuntimePackId,
    assets: &[GitHubAsset],
    os: &str,
    arch: &str,
) -> Option<(String, String, u64)> {
    let matches_all = |name: &str, needles: &[&str]| -> bool {
        let lower = name.to_lowercase();
        needles.iter().all(|n| lower.contains(n))
    };

    let found = match (pack_id, os, arch) {
        (RuntimePackId::SherpaCpu, _, _) => {
            let suffix = match (os, arch) {
                ("windows", "x86_64") => "-win-x64-shared-MD-Release-no-tts.tar.bz2",
                ("windows", "aarch64") => "-win-arm64-shared-MD-Release-no-tts.tar.bz2",
                ("linux", "x86_64") => "-linux-x64-shared-no-tts.tar.bz2",
                ("linux", "aarch64") => "-linux-aarch64-shared-cpu.tar.bz2",
                ("macos", "aarch64") => "-osx-arm64-shared-no-tts.tar.bz2",
                ("macos", "x86_64") => "-osx-x64-shared-no-tts.tar.bz2",
                _ => return None,
            };
            assets.iter().find(|a| {
                a.name
                    .strip_prefix("sherpa-onnx-v")
                    .and_then(|n| n.strip_suffix(suffix))
                    .is_some_and(|v| v.bytes().all(|b| b.is_ascii_digit() || b == b'.'))
            })
        }
        (
            RuntimePackId::SherpaCuda12 | RuntimePackId::SherpaCuda13,
            "windows" | "linux",
            "x86_64",
        ) => {
            let cuda = if pack_id == RuntimePackId::SherpaCuda12 {
                "-cuda-12.x-cudnn-9.x-"
            } else {
                "-cuda-13.x-cudnn-9.x-"
            };
            let suffix = if os == "windows" {
                "-win-x64-cuda.tar.bz2"
            } else {
                "-linux-x64-gpu.tar.bz2"
            };
            assets.iter().find(|a| {
                a.name.starts_with("sherpa-onnx-v")
                    && a.name.contains(cuda)
                    && a.name.ends_with(suffix)
            })
        }
        (RuntimePackId::PocketTts, _, _) => {
            let suffix = match (os, arch) {
                ("windows", "x86_64") => "pc-windows-msvc.zip",
                ("linux", "x86_64" | "aarch64") => "unknown-linux-gnu.tar.gz",
                ("macos", "x86_64" | "aarch64") => "apple-darwin.tar.gz",
                _ => return None,
            };
            let target = format!("-{arch}-{suffix}");
            assets
                .iter()
                .find(|a| a.name.starts_with("pocket-tts-") && a.name.ends_with(&target))
        }
        (RuntimePackId::Speech(RustEngine::Kyutai), _, _) => return None,
        (RuntimePackId::Speech(RustEngine::Trit), _, _) => {
            let ext = if os == "windows" { "zip" } else { "tar.gz" };
            let suffix = format!("-{arch}-{os}.{ext}");
            assets
                .iter()
                .find(|a| a.name.starts_with("trit-v") && a.name.ends_with(&suffix))
        }
        (RuntimePackId::Speech(RustEngine::Qwen), _, _) => {
            let suffix = match (os, arch) {
                ("linux", "x86_64") => "-x86_64-unknown-linux-gnu.tar.gz",
                ("macos", "aarch64") => "-aarch64-apple-darwin.tar.gz",
                _ => return None,
            };
            assets
                .iter()
                .find(|a| a.name.starts_with("qwen-asr-") && a.name.ends_with(suffix))
        }
        (RuntimePackId::WhisperCpu, "windows", "x86_64") => assets.iter().find(|a| {
            let l = a.name.to_lowercase();
            l == "whisper-bin-x64.zip"
                || (l.starts_with("whisper-bin-")
                    && l.ends_with("x64.zip")
                    && !l.contains("cublas")
                    && !l.contains("cuda")
                    && !l.contains("vulkan")
                    && !l.contains("ubuntu")
                    && !l.contains("blas"))
        }),
        (RuntimePackId::WhisperCpu, "windows", "aarch64") => assets.iter().find(|a| {
            let l = a.name.to_lowercase();
            matches_all(&l, &["whisper-bin-win-cpu-arm64", ".zip"])
        }),
        (RuntimePackId::WhisperCpu, "linux", "x86_64") => assets.iter().find(|a| {
            let l = a.name.to_lowercase();
            matches_all(&l, &["whisper-bin-ubuntu-x64", ".tar.gz"])
        }),
        (RuntimePackId::WhisperCpu, "linux", "aarch64") => assets.iter().find(|a| {
            let l = a.name.to_lowercase();
            matches_all(&l, &["whisper-bin-ubuntu-arm64", ".tar.gz"])
        }),
        (RuntimePackId::WhisperCuda, "windows", "x86_64") => assets
            .iter()
            .find(|a| {
                matches_all(&a.name, &["cuda", "12", "x64", ".zip"])
                    || matches_all(&a.name, &["cublas", "12", "x64", ".zip"])
            })
            .or_else(|| {
                assets.iter().find(|a| {
                    matches_all(&a.name, &["cuda", "x64", ".zip"])
                        || matches_all(&a.name, &["cublas", "x64", ".zip"])
                })
            }),
        (RuntimePackId::WhisperCuda, "windows", "aarch64") => assets
            .iter()
            .find(|a| matches_all(&a.name, &["cuda", "arm64", ".zip"])),
        (RuntimePackId::WhisperVulkan, "windows", "x86_64") => assets.iter().find(|a| {
            matches_all(&a.name, &["vulkan", "x64", ".zip"])
                || matches_all(&a.name, &["vulkan", "win", ".zip"])
        }),
        (RuntimePackId::OnnxCpu, "windows", "x86_64") => assets.iter().find(|a| {
            let l = a.name.to_lowercase();
            l.starts_with("onnxruntime-win-x64-") && !l.contains("-gpu") && l.ends_with(".zip")
        }),
        (RuntimePackId::OnnxCpu, "windows", "aarch64") => assets.iter().find(|a| {
            let l = a.name.to_lowercase();
            l.starts_with("onnxruntime-win-arm64-") && !l.contains("-gpu") && l.ends_with(".zip")
        }),
        (RuntimePackId::OnnxGpu, "windows", "x86_64") => assets
            .iter()
            .find(|a| {
                let l = a.name.to_lowercase();
                l.starts_with("onnxruntime-win-x64-gpu_cuda12-") && l.ends_with(".zip")
            })
            .or_else(|| {
                assets.iter().find(|a| {
                    let l = a.name.to_lowercase();
                    legacy_cuda12_asset(&l, "onnxruntime-win-x64-gpu-") && l.ends_with(".zip")
                })
            }),
        (RuntimePackId::OnnxCpu, "linux", "x86_64") => assets.iter().find(|a| {
            let l = a.name.to_lowercase();
            l.starts_with("onnxruntime-linux-x64-")
                && !l.contains("-gpu")
                && (l.ends_with(".tgz") || l.ends_with(".tar.gz"))
        }),
        (RuntimePackId::OnnxGpu, "linux", "x86_64") => assets
            .iter()
            .find(|a| {
                let l = a.name.to_lowercase();
                l.starts_with("onnxruntime-linux-x64-gpu_cuda12-")
                    && (l.ends_with(".tgz") || l.ends_with(".tar.gz"))
            })
            .or_else(|| {
                assets.iter().find(|a| {
                    let l = a.name.to_lowercase();
                    legacy_cuda12_asset(&l, "onnxruntime-linux-x64-gpu-")
                        && (l.ends_with(".tgz") || l.ends_with(".tar.gz"))
                })
            }),
        (RuntimePackId::OnnxCpu, "linux", "aarch64") => assets.iter().find(|a| {
            let l = a.name.to_lowercase();
            l.starts_with("onnxruntime-linux-aarch64-")
                && !l.contains("-gpu")
                && (l.ends_with(".tgz") || l.ends_with(".tar.gz"))
        }),
        (RuntimePackId::OnnxCpu | RuntimePackId::OnnxGpu, "macos", "aarch64") => {
            assets.iter().find(|a| {
                let l = a.name.to_lowercase();
                l.starts_with("onnxruntime-osx-arm64-")
                    && (l.ends_with(".tgz") || l.ends_with(".tar.gz"))
            })
        }
        (RuntimePackId::OnnxCpu | RuntimePackId::OnnxGpu, "macos", "x86_64") => {
            assets.iter().find(|a| {
                let l = a.name.to_lowercase();
                l.starts_with("onnxruntime-osx-x86_64-")
                    && (l.ends_with(".tgz") || l.ends_with(".tar.gz"))
            })
        }
        (RuntimePackId::EspeakNg, "windows", "x86_64" | "aarch64") => assets
            .iter()
            .find(|a| a.name.eq_ignore_ascii_case("espeak-ng.msi")),
        _ => None,
    };

    found.map(|a| (a.name.clone(), a.browser_download_url.clone(), a.size))
}

/// Scans recent GitHub releases (newest first) skipping draft/empty/plugin-EP tags until a
/// matching prebuilt archive for `(pack_id, os, arch)` is found.
pub fn pick_latest_release_with_asset(
    pack_id: RuntimePackId,
    releases: &[GitHubRelease],
    os: &str,
    arch: &str,
) -> Option<(String, String, String, u64)> {
    for rel in releases {
        if rel.draft || rel.assets.is_empty() {
            continue;
        }
        let tag_lower = rel.tag_name.to_lowercase();
        if pack_id.backend() == "sherpa" && !tag_lower.starts_with('v') {
            continue;
        }
        if pack_id.backend() == "onnx" && tag_lower.starts_with("plugin-ep-") {
            continue;
        }
        if let Some((name, url, sz)) =
            select_release_asset_for_platform(pack_id, &rel.assets, os, arch)
        {
            return Some((rel.tag_name.clone(), name, url, sz));
        }
    }
    None
}

pub(crate) fn release_client(proxy_url: Option<String>) -> Result<reqwest::Client, String> {
    let mut client_builder = reqwest::Client::builder()
        .user_agent("SpeechTranslate-v2/2.0")
        .connect_timeout(Duration::from_secs(20));
    if let Some(p) = proxy_url
        .as_deref()
        .map(str::trim)
        .filter(|p| !p.is_empty())
    {
        let proxy = reqwest::Proxy::all(p).map_err(|_| "Invalid proxy URL".to_string())?;
        client_builder = client_builder.proxy(proxy);
    }
    let client = client_builder
        .build()
        .map_err(|e| format!("HTTP client error: {e}"))?;

    Ok(client)
}

// GitHub's shared, unauthenticated REST quota can run out independently of
// the public release pages. Only accept paths in this upstream repository.
pub(super) fn release_tags(html: &str, repo: &str) -> Vec<String> {
    let prefix = format!(r#"src="https://github.com/{repo}/releases/expanded_assets/"#);
    html.split(&prefix)
        .skip(1)
        .filter_map(|part| part.split_once('"').map(|pair| pair.0))
        .filter(|tag| safe_release_component(tag))
        .take(10)
        .map(str::to_owned)
        .collect()
}

fn safe_release_component(value: &str) -> bool {
    !matches!(value, "" | "." | "..")
        && value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._-+".contains(&b))
}

pub(super) fn page_release(repo: &str, tag: &str, html: &str) -> GitHubRelease {
    let path = format!("/{repo}/releases/download/{tag}/");
    let assets = html
        .split("</li>")
        .filter_map(|row| {
            let (_, link) = row.split_once(&format!(r#"href="{path}"#))?;
            let (name, rest) = link.split_once('"')?;
            if !safe_release_component(name) {
                return None;
            }
            let digest = rest.split_once("sha256:").and_then(|(_, value)| {
                let hash = value.get(..64)?;
                hash.bytes()
                    .all(|b| b.is_ascii_hexdigit())
                    .then(|| format!("sha256:{hash}"))
            });
            Some(GitHubAsset {
                name: name.into(),
                browser_download_url: format!("https://github.com{path}{name}"),
                digest,
                size: 0,
            })
        })
        .collect();
    GitHubRelease {
        tag_name: tag.into(),
        draft: false,
        assets,
    }
}

async fn release_html(client: &reqwest::Client, url: &str) -> Result<String, String> {
    client
        .get(url)
        .timeout(Duration::from_secs(12))
        .send()
        .await
        .and_then(reqwest::Response::error_for_status)
        .map_err(|e| format!("GitHub release page unavailable: {}", e.without_url()))?
        .text()
        .await
        .map_err(|_| "Could not read GitHub release page".to_owned())
}

async fn public_releases(
    client: &reqwest::Client,
    pack: RuntimePackId,
) -> Result<Vec<GitHubRelease>, String> {
    let repo = pack.release_repo();
    let page = pack.release_page_url();
    let html = release_html(client, page).await?;
    let tags = release_tags(&html, repo);
    if tags.is_empty() {
        return Err(format!("No release listings found for {repo}"));
    }
    // Keep newest-first ordering even when an older asset list arrives first.
    let mut requests = futures::stream::iter(tags)
        .map(|tag| async move {
            let html = release_html(client, &format!("{page}/expanded_assets/{tag}")).await?;
            Ok::<_, String>(page_release(repo, &tag, &html))
        })
        .buffered(3);
    let mut releases = Vec::new();
    while let Some(result) = requests.next().await {
        releases.push(result?);
    }
    Ok(releases)
}

pub(super) async fn query_releases(
    client: &reqwest::Client,
    pack_id: RuntimePackId,
) -> Result<Vec<GitHubRelease>, String> {
    let api_url = format!(
        "https://api.github.com/repos/{}/releases?per_page={}",
        pack_id.release_repo(),
        if pack_id.backend() == "sherpa" {
            10
        } else {
            100
        }
    );

    let resp = client
        .get(&api_url)
        .timeout(Duration::from_secs(30))
        .send()
        .await
        .map_err(|e| format!("Failed to query GitHub Releases: {e}"))?;
    if matches!(resp.status().as_u16(), 403 | 429) {
        return public_releases(client, pack_id).await;
    }
    if !resp.status().is_success() {
        return Err(format!(
            "GitHub Releases API returned HTTP {} for {}",
            resp.status(),
            pack_id.release_repo()
        ));
    }
    let releases: Vec<GitHubRelease> = resp
        .json()
        .await
        .map_err(|e| format!("Failed to parse GitHub releases JSON: {e}"))?;
    Ok(releases)
}

// Both the picker and installer use the same platform, archive and digest requirements.
pub(super) fn compatible_releases(
    pack: RuntimePackId,
    releases: &[GitHubRelease],
    os: &str,
    arch: &str,
) -> Vec<(String, String, String, u64)> {
    releases
        .iter()
        .filter_map(|rel| {
            let item = pick_latest_release_with_asset(pack, std::slice::from_ref(rel), os, arch)?;
            if (matches!(pack, RuntimePackId::Speech(_) | RuntimePackId::PocketTts)
                || pack.backend() == "sherpa")
                && !rel.assets.iter().any(|a| {
                    a.browser_download_url == item.2
                        && a.digest
                            .as_deref()
                            .and_then(|d| d.strip_prefix("sha256:"))
                            .is_some_and(|hash| {
                                hash.len() == 64 && hash.bytes().all(|c| c.is_ascii_hexdigit())
                            })
                })
            {
                return None;
            }
            Some(item)
        })
        .collect()
}

pub(super) fn select_version<'a>(
    items: &'a [(String, String, String, u64)],
    version: Option<&str>,
) -> Option<&'a (String, String, String, u64)> {
    items
        .iter()
        .find(|(tag, ..)| version.is_none_or(|wanted| wanted == tag))
}

pub async fn runtime_versions(
    pack: RuntimePackId,
    proxy_url: Option<String>,
) -> Result<Vec<(String, String)>, String> {
    let releases = query_releases(&release_client(proxy_url)?, pack).await?;
    Ok(compatible_releases(
        pack,
        &releases,
        std::env::consts::OS,
        std::env::consts::ARCH,
    )
    .into_iter()
    .map(|(tag, name, _, _)| (tag, name))
    .collect())
}

pub fn runtime_archive_url(input: &str) -> Result<reqwest::Url, String> {
    let url = reqwest::Url::parse(input.trim()).map_err(|_| "Enter an HTTPS archive URL.")?;
    if url.scheme() != "https"
        || url.host_str().is_none()
        || !url.username().is_empty()
        || url.password().is_some()
    {
        return Err("Use HTTPS without embedded credentials.".into());
    }
    let file = url.path().to_ascii_lowercase();
    if ![".zip", ".tar.gz", ".tgz", ".tar.bz2"]
        .iter()
        .any(|ext| file.ends_with(ext))
    {
        return Err("Use a direct .zip, .tar.bz2, .tar.gz or .tgz download link.".into());
    }
    Ok(url)
}

//! Stable releases available to the private Argos installation.
use super::*;
use serde::{Deserialize, Serialize};
use std::time::Duration;

const PYPI: &str = "https://pypi.org/pypi/argostranslate/json";
const UV_RELEASE: &str = "https://api.github.com/repos/astral-sh/uv/releases/latest";

/// Release numbers and pack metadata use both X.Y and X.Y.Z.
pub(super) fn number(version: &str) -> Option<[u32; 3]> {
    let mut parts = version.split('.');
    let mut result = [0; 3];
    for (i, value) in result.iter_mut().enumerate() {
        let Some(part) = parts.next() else {
            return (i == 2).then_some(result);
        };
        if !part.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        *value = part.parse().ok()?;
    }
    parts.next().is_none().then_some(result)
}

pub(super) fn supported(version: &str) -> bool {
    // Older wheels lack the Package.tokenizer API used by our cue worker.
    number(version).is_some_and(|v| v >= [1, 9, 0])
}

#[derive(Default, Clone, Debug, Serialize, Deserialize)]
pub struct Releases {
    pub argos: Vec<String>,
    pub uv: Option<String>,
}

impl Releases {
    pub fn latest(&self) -> Option<&str> {
        self.argos.first().map(String::as_str)
    }
    pub fn uv_update(&self, current: &str) -> bool {
        self.uv.as_deref().and_then(number) > number(current)
    }
}

async fn fetch(url: &str) -> Result<serde_json::Value, String> {
    reqwest::Client::builder()
        .user_agent("Speech-Translate")
        .timeout(Duration::from_secs(20))
        .build()
        .map_err(err)?
        .get(url)
        .send()
        .await
        .and_then(|r| r.error_for_status())
        .map_err(|e| e.without_url().to_string())?
        .json()
        .await
        .map_err(err)
}

fn argos_versions(json: &serde_json::Value) -> Result<Vec<String>, String> {
    let mut versions: Vec<_> = json["releases"]
        .as_object()
        .ok_or("Invalid Argos release list.")?
        .iter()
        .filter(|(v, files)| {
            supported(v)
                && files.as_array().is_some_and(|files| {
                    files.iter().any(|f| {
                        f["yanked"] != true
                            && f["filename"]
                                .as_str()
                                .is_some_and(|name| name.ends_with("py3-none-any.whl"))
                    })
                })
        })
        .map(|(v, _)| v.clone())
        .collect();
    versions.sort_by_key(|v| std::cmp::Reverse(number(v)));
    if versions.is_empty() {
        return Err("No stable Argos wheels found.".into());
    }
    Ok(versions)
}

pub(super) async fn latest_argos() -> Result<String, String> {
    Ok(argos_versions(&fetch(PYPI).await?)?.remove(0))
}

pub(super) struct UvRelease {
    pub version: String,
    pub sha256: String,
}

fn uv_asset(json: &serde_json::Value, file: &str) -> Result<UvRelease, String> {
    let version = json["tag_name"]
        .as_str()
        .filter(|v| number(v).is_some())
        .ok_or("Invalid uv release version.")?;
    let sha256 = json["assets"]
        .as_array()
        .and_then(|assets| assets.iter().find(|a| a["name"] == file))
        .and_then(|a| a["digest"].as_str())
        .and_then(|d| d.strip_prefix("sha256:"))
        .filter(|d| d.len() == 64 && d.bytes().all(|b| b.is_ascii_hexdigit()))
        .ok_or("No verified uv archive for this platform.")?;
    Ok(UvRelease {
        version: version.into(),
        sha256: sha256.to_ascii_lowercase(),
    })
}

pub(super) async fn latest_uv() -> Result<UvRelease, String> {
    let (file, _) = runtime::release()?;
    uv_asset(&fetch(UV_RELEASE).await?, file)
}

pub async fn cached_releases(paths: &AppPaths) -> Releases {
    let mut releases: Releases = tokio::fs::read(paths.cache_dir.join("argos/releases.json"))
        .await
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default();
    releases.argos.retain(|v| supported(v));
    releases.uv = releases.uv.filter(|v| number(v).is_some());
    releases
}

/// A GitHub outage should not prevent selecting an Argos wheel from PyPI.
pub async fn check_releases(paths: &AppPaths) -> (Releases, Vec<String>) {
    let mut releases = cached_releases(paths).await;
    let mut warnings = Vec::new();
    let (py, uv) = tokio::join!(fetch(PYPI), latest_uv());
    match py.and_then(|json| argos_versions(&json)) {
        Ok(list) => releases.argos = list,
        Err(e) => warnings.push(format!("Argos release check failed. {e}")),
    }
    match uv {
        Ok(info) => releases.uv = Some(info.version),
        Err(e) => warnings.push(format!("uv release check failed. {e}")),
    }
    let dir = paths.cache_dir.join("argos");
    if let Ok(bytes) = serde_json::to_vec(&releases)
        && tokio::fs::create_dir_all(&dir).await.is_ok()
    {
        let _ = tokio::fs::write(dir.join("releases.json"), bytes).await;
    }
    (releases, warnings)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn stable_wheels_only_sorted_numerically() {
        let wheel = serde_json::json!([{"filename":"argostranslate-py3-none-any.whl"}]);
        let data = serde_json::json!({"releases":{
            "1.8.3":wheel,"1.9.6":wheel,"1.11.0":wheel,"1.12.0rc1":wheel,"2.0.0":wheel,
            "1.11.1":[{"filename":"argostranslate-py3-none-any.whl","yanked":true}]
        }});
        assert_eq!(argos_versions(&data).unwrap(), ["2.0.0", "1.11.0", "1.9.6"]);
        assert_eq!(number("1.9"), number("1.9.0"));
        assert!(!supported("1.9.1 --extra-index-url"));
    }
    #[test]
    fn require_uv_platform_and_digest() {
        let data = serde_json::json!({"tag_name":"0.14.0","assets":[{"name":"file","digest":"sha256:abc"}]});
        assert!(uv_asset(&data, "file").is_err());
        assert!(uv_asset(&data, "other").is_err());
    }
}

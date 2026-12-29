//! Argos package management and a cancellable local, line-delimited worker.
mod packs;
mod runtime;
mod versions;

pub use packs::{Catalog, Pack, catalog};
pub use runtime::{install, install_version, update_uv};
use st_core::AppPaths;
use std::path::{Path, PathBuf};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
pub use versions::{Releases, cached_releases, check_releases};

pub type Progress<'a> = dyn Fn(&str, u64, Option<u64>) + Send + Sync + 'a;
const INDEX: &str = "https://raw.githubusercontent.com/argosopentech/argospm-index/main/index.json";
fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}
fn folder(p: &AppPaths) -> PathBuf {
    p.models_dir.join("argos")
}

fn valid(code: &str) -> bool {
    (2..=3).contains(&code.len()) && code.bytes().all(|b| b.is_ascii_lowercase())
}

fn pack_ready(dir: &Path) -> bool {
    dir.join("model/model.bin").is_file()
        && dir.join("metadata.json").is_file()
        && (dir.join("sentencepiece.model").is_file() || dir.join("bpe.model").is_file())
}

async fn download(url: &str, label: &str, progress: &Progress<'_>) -> Result<Vec<u8>, String> {
    progress(label, 0, None);
    let mut response = reqwest::Client::builder()
        .user_agent("Speech-Translate")
        .connect_timeout(std::time::Duration::from_secs(20))
        .read_timeout(std::time::Duration::from_secs(60))
        .build()
        .map_err(err)?
        .get(url)
        .send()
        .await
        .map_err(err)?
        .error_for_status()
        .map_err(err)?;
    let total = response.content_length();
    let mut bytes = Vec::new();
    let mut last = std::time::Instant::now();
    while let Some(chunk) = response.chunk().await.map_err(err)? {
        if bytes.len() + chunk.len() > 512 * 1024 * 1024 {
            return Err("Argos download exceeds 512 MB.".into());
        }
        bytes.extend_from_slice(&chunk);
        if last.elapsed().as_millis() >= 120 {
            progress(label, bytes.len() as u64, total);
            last = std::time::Instant::now();
        }
    }
    Ok(bytes)
}

pub async fn install_pack(
    paths: &AppPaths,
    pack: &Pack,
    progress: &Progress<'_>,
) -> Result<(), String> {
    install_pack_cancellable(
        paths,
        pack,
        progress,
        &tokio_util::sync::CancellationToken::new(),
    )
    .await
}

/// Cancel during network I/O. Once extraction starts, finish the atomic directory swap.
pub async fn install_pack_cancellable(
    paths: &AppPaths,
    pack: &Pack,
    progress: &Progress<'_>,
    cancel: &tokio_util::sync::CancellationToken,
) -> Result<(), String> {
    if cancel.is_cancelled() {
        return Err("Cancelled".into());
    }
    if !valid(&pack.from_code) || !valid(&pack.to_code) {
        return Err("Invalid Argos pair.".into());
    }
    let version = runtime::active_version(paths)
        .await
        .ok_or("Install Argos before downloading language packs.")?;
    if !pack.compatible_with(&version) {
        return Err(format!(
            "{} targets Argos {}. Update the runtime to use it.",
            pack.label(),
            pack.argos_version
        ));
    }
    let url = pack
        .links
        .iter()
        .find(|u| u.starts_with("https://"))
        .ok_or("Missing HTTPS package URL")?;
    let label = format!("Downloading {}", pack.label());
    let data = tokio::select! {
        biased;
        _ = cancel.cancelled() => return Err("Cancelled".into()),
        result = download(url, &label, progress) => result?,
    };
    progress("Extracting Argos language pack", 0, None);
    let dest = folder(paths).join(pack.id());
    let pair = pack.id();
    let mut worker = WORKER.lock().await;
    stop_worker(&mut worker).await;
    tokio::task::spawn_blocking(move || extract_pack(data, &dest, &pair, &version))
        .await
        .map_err(err)?
}

fn extract_pack(data: Vec<u8>, dest: &Path, pair: &str, version: &str) -> Result<(), String> {
    let mut archive = zip::ZipArchive::new(std::io::Cursor::new(data)).map_err(err)?;
    let staging = dest.with_extension("partial");
    if staging.exists() {
        std::fs::remove_dir_all(&staging).map_err(err)?;
    }
    let mut total = 0u64;
    for i in 0..archive.len() {
        let mut file = archive.by_index(i).map_err(err)?;
        if file.is_dir() {
            continue;
        }
        let name = file.enclosed_name().ok_or("Unsafe Argos package path")?;
        let mut parts = name.components();
        parts.next();
        let rel = parts.as_path();
        if rel.as_os_str().is_empty()
            || rel
                .components()
                .any(|p| !matches!(p, std::path::Component::Normal(_)))
        {
            return Err("Invalid Argos package layout".into());
        }
        if rel
            .components()
            .any(|c| c.as_os_str().to_string_lossy().contains([':', '\\']))
        {
            return Err("Invalid Argos package filename".into());
        }
        total = total.saturating_add(file.size());
        if total > 2 * 1024 * 1024 * 1024 {
            return Err("Argos package too large".into());
        }
        let out = staging.join(rel);
        std::fs::create_dir_all(out.parent().ok_or("Missing parent")?).map_err(err)?;
        std::io::copy(&mut file, &mut std::fs::File::create(out).map_err(err)?).map_err(err)?;
    }
    let metadata: Pack =
        serde_json::from_slice(&std::fs::read(staging.join("metadata.json")).map_err(err)?)
            .map_err(err)?;
    if metadata.id() != pair || !pack_ready(&staging) {
        return Err("Incomplete or mismatched Argos language pack.".into());
    }
    if !metadata.compatible_with(version) {
        return Err(format!(
            "Downloaded pack targets Argos {}. Your installed version is {version}.",
            metadata.argos_version
        ));
    }
    // Keep damaged installs recoverable if the new files cannot be moved.
    if dest.exists() {
        let backup = dest.with_extension(format!("old-{}", std::process::id()));
        std::fs::rename(dest, &backup).map_err(err)?;
        if let Err(e) = std::fs::rename(&staging, dest) {
            let _ = std::fs::rename(&backup, dest);
            return Err(err(e));
        }
        let _ = std::fs::remove_dir_all(backup);
        return Ok(());
    }
    std::fs::rename(staging, dest).map_err(err)
}

struct Worker {
    last_used: std::time::Instant,
    root: PathBuf,
    python: PathBuf,
    child: tokio::process::Child,
    output: BufReader<tokio::process::ChildStdout>,
}
static WORKER: tokio::sync::Mutex<Option<Worker>> = tokio::sync::Mutex::const_new(None);

async fn stop_worker(worker: &mut Option<Worker>) {
    if let Some(mut old) = worker.take() {
        // Close stdin and let the launcher and its Python child exit together.
        drop(old.child.stdin.take());
        if tokio::time::timeout(std::time::Duration::from_secs(5), old.child.wait())
            .await
            .is_err()
        {
            let _ = old.child.kill().await;
        }
    }
}

fn key(lang: &str) -> String {
    match lang {
        "zh-TW" => "zt",
        "no" => "nb",
        other => other,
    }
    .to_owned()
}

pub(super) async fn translate(
    paths: &AppPaths,
    texts: &[String],
    from: &str,
    to: &str,
    progress: Option<super::TranslationProgress>,
) -> Result<Vec<String>, String> {
    let root = folder(paths);
    let mut slot = WORKER.lock().await;
    let (version, python) = runtime::active(paths)
        .await
        .ok_or("Install the runtime in Settings → Translation → Argos Translate.")?;
    let route = if texts.is_empty() && (from.is_empty() || from == "auto") {
        // Start the Python worker now, choose packs once ASR supplies the language.
        Vec::new()
    } else {
        let from = key(&super::local_languages::source(from, texts)?);
        let to = key(&super::local_languages::code(to));
        if !valid(&from) || !valid(&to) {
            return Err("Choose valid Argos source and target languages.".into());
        }
        if from == to {
            return Ok(texts.to_vec());
        }
        let mut route = vec![format!("{from}-{to}")];
        if !packs::usable(&root, &route[0], &version).await {
            if from == "en" || to == "en" {
                return Err(format!(
                    "Install a compatible {from} → {to} language pack for Argos {version} in Settings → Translation → Argos Translate."
                ));
            }
            route = vec![format!("{from}-en"), format!("en-{to}")];
            if !packs::usable(&root, &route[0], &version).await
                || !packs::usable(&root, &route[1], &version).await
            {
                return Err(format!(
                    "Install a compatible {from} → {to} pack for Argos {version} in Settings → Translation → Argos Translate, or install both directions via English."
                ));
            }
        }
        route
    };
    // Take the child out of the cache. Cancelling a provisional translation kills
    // that process, so a final request never receives a stale response.
    let mut worker = if let Some(mut w) = slot.take()
        && w.root == root
        && w.python == python
        && matches!(w.child.try_wait(), Ok(None))
    {
        w
    } else {
        use std::process::Stdio;
        let mut child = runtime::command(&python, paths)
            .args([
                "-I",
                "-X",
                "utf8",
                "-u",
                "-c",
                include_str!("argos/worker.py"),
            ])
            .arg(&root)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(err)?;
        let output = BufReader::new(child.stdout.take().ok_or("Argos output unavailable")?);
        Worker {
            last_used: std::time::Instant::now(),
            root,
            python,
            child,
            output,
        }
    };
    // Keep a single language decision, route and cached worker for the entire
    // file. The worker translates independent cues in groups of up to 16.
    let result = if let Some(report) = progress.filter(|_| !texts.is_empty()) {
        let mut output = Vec::with_capacity(texts.len());
        for group in texts.chunks(16) {
            output.extend(request(&mut worker, group, &route).await?);
            report(output.len());
        }
        output
    } else {
        // An empty request warms the worker and loads the requested packs.
        request(&mut worker, texts, &route).await?
    };
    worker.last_used = std::time::Instant::now();
    *slot = Some(worker);
    Ok(result)
}

async fn request(
    worker: &mut Worker,
    texts: &[String],
    route: &[String],
) -> Result<Vec<String>, String> {
    let mut payload =
        serde_json::to_vec(&serde_json::json!({"texts":texts,"route":route})).map_err(err)?;
    payload.push(b'\n');
    worker
        .child
        .stdin
        .as_mut()
        .ok_or("Argos input unavailable")?
        .write_all(&payload)
        .await
        .map_err(err)?;
    let mut line = String::new();
    if worker.output.read_line(&mut line).await.map_err(err)? == 0 {
        return Err(
            "Argos worker stopped. Repair the runtime in Settings → Translation → Argos Translate."
                .into(),
        );
    }
    #[derive(serde::Deserialize)]
    struct Response {
        texts: Option<Vec<String>>,
        error: Option<String>,
    }
    let result: Response = serde_json::from_str(&line).map_err(err)?;
    let out = result
        .texts
        .ok_or_else(|| format!("Argos Translate: {}", result.error.unwrap_or_default()))?;
    if out.len() != texts.len() {
        return Err("Incomplete Argos output.".into());
    }
    Ok(out)
}

pub(super) fn unload_idle(timeout: std::time::Duration) {
    if let Ok(mut slot) = WORKER.try_lock()
        && slot
            .as_ref()
            .is_some_and(|s| s.last_used.elapsed() >= timeout)
    {
        *slot = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Cursor, Write};

    fn archive() -> Vec<u8> {
        let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
        for (file, bytes) in [
            (
                "metadata.json",
                r#"{"from_code":"en","to_code":"id","from_name":"English","to_name":"Indonesian","argos_version":"1.10"}"#,
            ),
            ("model/model.bin", "weights"),
            ("sentencepiece.model", "tokenizer"),
        ] {
            zip.start_file(
                format!("translate-en_id/{file}"),
                zip::write::SimpleFileOptions::default(),
            )
            .unwrap();
            zip.write_all(bytes.as_bytes()).unwrap();
        }
        zip.finish().unwrap().into_inner()
    }

    #[tokio::test]
    async fn local_packs_survive_cache_loss_and_support_repair() {
        let root = std::env::temp_dir().join(format!(
            "st-argos-test-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let paths = AppPaths::resolve_from_base(root.clone(), None, None);
        let dest = folder(&paths).join("en-id");
        let inspect = || catalog(&paths, false, &|_, _, _| panic!("unexpected download"));
        assert!(extract_pack(archive(), &dest, "id-en", "1.11.0").is_err());
        assert!(!dest.exists());
        extract_pack(archive(), &dest, "en-id", "1.11.0").unwrap();
        let list = inspect().await.unwrap();
        assert_eq!(list.packs.len(), 1);
        assert_eq!(list.packs[0].id(), "en-id");
        assert!(list.packs[0].installed);
        // A stale index must not allow an incompatible archive to replace a working pack.
        assert!(extract_pack(archive(), &dest, "en-id", "1.9.6").is_err());
        assert!(!packs::usable(&folder(&paths), "en-id", "1.9.6").await);
        assert!(packs::usable(&folder(&paths), "en-id", "1.10.0").await);
        std::fs::remove_file(dest.join("sentencepiece.model")).unwrap();
        assert!(inspect().await.unwrap().packs.is_empty());
        extract_pack(archive(), &dest, "en-id", "1.11.0").unwrap();
        assert!(inspect().await.unwrap().packs[0].installed);
        std::fs::remove_dir_all(root).unwrap();
    }

    #[tokio::test]
    async fn cancelled_pack_never_starts_downloading() {
        let paths = AppPaths::resolve_from_base(
            std::env::temp_dir().join(format!("st-cancelled-{}", std::process::id())),
            None,
            None,
        );
        let pack = Pack {
            from_code: "en".into(),
            to_code: "id".into(),
            from_name: "English".into(),
            to_name: "Indonesian".into(),
            links: vec!["https://example.invalid/test".into()],
            ..Default::default()
        };
        let token = tokio_util::sync::CancellationToken::new();
        token.cancel();
        let err = install_pack_cancellable(
            &paths,
            &pack,
            &|_, _, _| panic!("unexpected download"),
            &token,
        )
        .await
        .unwrap_err();
        assert_eq!(err, "Cancelled");
    }

    #[tokio::test]
    async fn local_dispatch_returns_setup_and_direction_errors() {
        use st_core::{AppConfig, TranslatorKind};
        let paths = AppPaths::resolve_from_base(
            std::env::temp_dir().join(format!("st-missing-{}", std::process::id())),
            None,
            None,
        );
        let mut config = AppConfig::default();
        config.nmt_offline.model_id = "onnx-opus-mt-en-id".into();
        let cfg = config.translation_settings(&paths);
        for (kind, message) in [
            (TranslatorKind::Argos, "Install the runtime"),
            (TranslatorKind::LocalOnnxNmt, "only translates en → id"),
        ] {
            let error =
                crate::translate_texts(&kind, &cfg, &["Hello".to_owned()], "en", "ja", None)
                    .await
                    .unwrap_err();
            assert!(matches!(error, crate::TranslateError::Offline(_)));
            assert!(error.to_string().contains(message), "{error}");
        }
    }
}

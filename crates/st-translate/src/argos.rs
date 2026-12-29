//! Argos package management and a cancellable local, line-delimited worker.
mod runtime;

pub use runtime::install;
use st_core::AppPaths;
use std::path::{Path, PathBuf};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};

pub type Progress<'a> = dyn Fn(&str, u64, Option<u64>) + Send + Sync + 'a;
const INDEX: &str = "https://raw.githubusercontent.com/argosopentech/argospm-index/main/index.json";
fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}
fn folder(p: &AppPaths) -> PathBuf {
    p.models_dir.join("argos")
}
fn python(p: &AppPaths) -> PathBuf {
    p.runtimes_dir.join(if cfg!(windows) {
        "argos/venv/Scripts/python.exe"
    } else {
        "argos/venv/bin/python"
    })
}

#[derive(Clone, Debug, serde::Deserialize)]
pub struct Pack {
    pub from_code: String,
    pub to_code: String,
    pub from_name: String,
    pub to_name: String,
    #[serde(default)]
    links: Vec<String>,
    #[serde(skip)]
    pub installed: bool,
}
impl Pack {
    pub fn id(&self) -> String {
        format!("{}-{}", self.from_code, self.to_code)
    }
    pub fn label(&self) -> String {
        format!("{} → {}", self.from_name, self.to_name)
    }
}

#[derive(Default, Clone)]
pub struct Catalog {
    pub ready: bool,
    pub packs: Vec<Pack>,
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

pub async fn catalog(
    paths: &AppPaths,
    refresh: bool,
    progress: &Progress<'_>,
) -> Result<Catalog, String> {
    let path = paths.cache_dir.join("argos/index.json");
    let bytes = if refresh {
        download(INDEX, "Refreshing Argos language packs", progress).await?
    } else {
        match tokio::fs::read(&path).await {
            Ok(data) => data,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => b"[]".to_vec(),
            Err(e) => return Err(err(e)),
        }
    };
    let mut packs: Vec<Pack> = match serde_json::from_slice(&bytes) {
        Ok(packs) => packs,
        Err(e) if refresh => return Err(err(e)),
        Err(_) => Vec::new(),
    };
    // One row and install destination per language direction, even if the index
    // lists multiple releases for the same pair.
    let mut pairs = std::collections::HashSet::new();
    packs.retain(|p| {
        valid(&p.from_code) && valid(&p.to_code) && !p.links.is_empty() && pairs.insert(p.id())
    });
    if refresh {
        tokio::fs::create_dir_all(paths.cache_dir.join("argos"))
            .await
            .map_err(err)?;
        tokio::fs::write(&path, bytes).await.map_err(err)?;
    }
    // Installed packs remain selectable offline after a cache reset or index change.
    if let Ok(mut dirs) = tokio::fs::read_dir(folder(paths)).await {
        while let Some(dir) = dirs.next_entry().await.map_err(err)? {
            let id = dir.file_name().to_string_lossy().into_owned();
            if !id
                .split_once('-')
                .is_some_and(|(a, b)| valid(a) && valid(b))
                || !pack_ready(&dir.path())
            {
                continue;
            }
            let Ok(meta) = tokio::fs::read(dir.path().join("metadata.json")).await else {
                continue;
            };
            let Ok(mut installed) = serde_json::from_slice::<Pack>(&meta) else {
                continue;
            };
            if installed.id() != id {
                continue;
            }
            if let Some(p) = packs.iter_mut().find(|p| p.id() == id) {
                p.installed = true;
            } else {
                installed.installed = true;
                packs.push(installed);
            }
        }
    }
    packs.sort_by_key(|p| (!p.installed, p.label()));
    Ok(Catalog {
        ready: python(paths).is_file() && paths.runtimes_dir.join("argos/ready").is_file(),
        packs,
    })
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
    if !valid(&pack.from_code) || !valid(&pack.to_code) {
        return Err("Invalid Argos pair.".into());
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
    tokio::task::spawn_blocking(move || extract_pack(data, &dest, &pair))
        .await
        .map_err(err)?
}

fn extract_pack(data: Vec<u8>, dest: &Path, pair: &str) -> Result<(), String> {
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
) -> Result<Vec<String>, String> {
    let root = folder(paths);
    let python = python(paths);
    if !python.is_file() || !paths.runtimes_dir.join("argos/ready").is_file() {
        return Err("Install the runtime in Settings → Translation → Argos Translate.".into());
    }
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
        if !pack_ready(&root.join(&route[0])) {
            if from == "en" || to == "en" {
                return Err(format!(
                    "Install the {from} → {to} language pack in Settings → Translation → Argos Translate."
                ));
            }
            route = vec![format!("{from}-en"), format!("en-{to}")];
            if !route.iter().all(|pair| pack_ready(&root.join(pair))) {
                return Err(format!(
                    "Install the {from} → {to} pack in Settings → Translation → Argos Translate, or install both directions via English."
                ));
            }
        }
        route
    };
    let mut slot = WORKER.lock().await;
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
    worker.last_used = std::time::Instant::now();
    *slot = Some(worker);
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
                r#"{"from_code":"en","to_code":"id","from_name":"English","to_name":"Indonesian"}"#,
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
        assert!(extract_pack(archive(), &dest, "id-en").is_err());
        assert!(!dest.exists());
        extract_pack(archive(), &dest, "en-id").unwrap();
        let list = inspect().await.unwrap();
        assert_eq!(list.packs.len(), 1);
        assert_eq!(list.packs[0].id(), "en-id");
        assert!(list.packs[0].installed);
        std::fs::remove_file(dest.join("sentencepiece.model")).unwrap();
        assert!(inspect().await.unwrap().packs.is_empty());
        extract_pack(archive(), &dest, "en-id").unwrap();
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
            installed: false,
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

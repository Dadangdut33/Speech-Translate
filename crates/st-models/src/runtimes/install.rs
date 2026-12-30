use super::assets::*;
use super::inspect::*;
use super::types::*;
use chrono::Utc;
use flate2::read::GzDecoder;
use futures::StreamExt;
use st_core::RustEngine;
use std::io;
use std::path::{Component, Path, PathBuf};
use std::time::{Duration, Instant};
use tar::Archive;
use tokio::io::AsyncWriteExt;
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;
use uuid::Uuid;

fn safe_join(dest_root: &Path, entry_path: &Path) -> Result<PathBuf, String> {
    let mut clean = PathBuf::new();
    for comp in entry_path.components() {
        match comp {
            Component::Normal(c) => clean.push(c),
            Component::CurDir => {}
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => {
                return Err(format!(
                    "Blocked unsafe archive path: {}",
                    entry_path.display()
                ));
            }
        }
    }
    Ok(dest_root.join(clean))
}

/// Count bytes while the decoder is working, even for a single large library.
/// Emit at most one update per percentage point, independent of read buffer size.
pub(crate) struct Extraction<'a> {
    cancel: &'a CancellationToken,
    report: &'a dyn Fn(u64, u64),
    total: u64,
    done: u64,
    percent: u64,
}

impl<'a> Extraction<'a> {
    pub(crate) fn new(
        total: u64,
        cancel: &'a CancellationToken,
        report: &'a dyn Fn(u64, u64),
    ) -> Self {
        report(0, total);
        Self {
            cancel,
            report,
            total,
            done: 0,
            percent: 0,
        }
    }

    pub(crate) fn track<'m, R: io::Read + 'm>(&'m mut self, reader: R) -> impl io::Read + 'm {
        struct Tracked<'m, 'a, R> {
            meter: &'m mut Extraction<'a>,
            reader: R,
        }
        impl<R: io::Read> io::Read for Tracked<'_, '_, R> {
            fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
                let m = &mut self.meter;
                if m.cancel.is_cancelled() {
                    return Err(io::Error::other("Cancelled"));
                }
                let n = self.reader.read(buf)?;
                m.done = m.done.saturating_add(n as u64);
                let percent = m.done.saturating_mul(100) / m.total.max(1);
                if percent > m.percent && percent < 100 {
                    m.percent = percent;
                    (m.report)(m.done, m.total);
                }
                Ok(n)
            }
        }
        Tracked {
            meter: self,
            reader,
        }
    }

    pub(crate) fn finish(self) {
        (self.report)(self.total, self.total);
    }
}

pub(super) fn extract_zip_archive(
    archive_path: &Path,
    dest_dir: &Path,
    cancel: &CancellationToken,
    report: &dyn Fn(u64, u64),
) -> Result<(), String> {
    let file = std::fs::File::open(archive_path)
        .map_err(|e| format!("Failed to open zip archive: {e}"))?;
    let mut zip = zip::ZipArchive::new(file).map_err(|e| format!("Invalid zip archive: {e}"))?;
    let mut total = 0u64;
    for i in 0..zip.len() {
        if cancel.is_cancelled() {
            return Err("Cancelled".into());
        }
        let entry = zip
            .by_index_raw(i)
            .map_err(|e| format!("Invalid ZIP entry {i}: {e}"))?;
        if !entry.is_dir() && entry.enclosed_name().is_some() {
            total = total
                .checked_add(entry.size())
                .ok_or("Invalid archive size")?;
        }
    }
    let mut meter = Extraction::new(total, cancel, report);
    for i in 0..zip.len() {
        let mut entry = zip
            .by_index(i)
            .map_err(|e| format!("Failed to read zip entry {i}: {e}"))?;
        let Some(raw_name) = entry.enclosed_name().map(|p| p.to_path_buf()) else {
            continue;
        };
        let out_path = safe_join(dest_dir, &raw_name)?;
        if entry.is_dir() {
            std::fs::create_dir_all(&out_path)
                .map_err(|e| format!("Failed to create dir '{}': {e}", out_path.display()))?;
        } else {
            if let Some(parent) = out_path.parent() {
                std::fs::create_dir_all(parent)
                    .map_err(|e| format!("Failed to create dir '{}': {e}", parent.display()))?;
            }
            let mut out = std::fs::File::create(&out_path)
                .map_err(|e| format!("Failed to create file '{}': {e}", out_path.display()))?;
            io::copy(&mut meter.track(&mut entry), &mut out)
                .map_err(|e| format!("Failed to extract '{}': {e}", out_path.display()))?;
            #[cfg(unix)]
            if let Some(mode) = entry.unix_mode() {
                use std::os::unix::fs::PermissionsExt;
                let _ = std::fs::set_permissions(&out_path, std::fs::Permissions::from_mode(mode));
            }
        }
    }
    meter.finish();
    Ok(())
}

pub(super) fn extract_tar_archive(
    archive_path: &Path,
    dest_dir: &Path,
    cancel: &CancellationToken,
    report: &dyn Fn(u64, u64),
) -> Result<(), String> {
    let file =
        std::fs::File::open(archive_path).map_err(|e| format!("Failed to open tarball: {e}"))?;
    // TAR has no directory of unpacked sizes. Track compressed input bytes in
    // one pass without decompressing the archive twice or losing Unix modes.
    let total = file.metadata().map_err(|err| err.to_string())?.len();
    let mut meter = Extraction::new(total, cancel, report);
    use std::io::BufRead;
    let mut reader = io::BufReader::new(meter.track(file));
    let dec: Box<dyn io::Read + '_> = if reader
        .fill_buf()
        .map_err(|e| e.to_string())?
        .starts_with(b"BZh")
    {
        Box::new(bzip2::read::BzDecoder::new(reader))
    } else {
        Box::new(GzDecoder::new(reader))
    };
    let mut archive = Archive::new(dec);
    let entries = archive
        .entries()
        .map_err(|e| format!("Failed to read tarball entries: {e}"))?;
    for entry_res in entries {
        let mut entry = entry_res.map_err(|e| format!("Tarball entry error: {e}"))?;
        let rel = entry
            .path()
            .map_err(|e| format!("Invalid tar entry path: {e}"))?
            .into_owned();
        let out_path = safe_join(dest_dir, &rel)?;
        if entry.header().entry_type().is_dir() {
            std::fs::create_dir_all(&out_path)
                .map_err(|e| format!("Failed to create dir '{}': {e}", out_path.display()))?;
        } else if entry.header().entry_type().is_file() {
            if let Some(parent) = out_path.parent() {
                std::fs::create_dir_all(parent)
                    .map_err(|e| format!("Failed to create dir '{}': {e}", parent.display()))?;
            }
            entry
                .unpack(&out_path)
                .map_err(|e| format!("Failed to unpack '{}': {e}", out_path.display()))?;
        }
    }
    drop(archive);
    meter.finish();
    Ok(())
}

/// Unpacks a Windows `.msi` package portably without admin privileges via `msiexec /a`
/// (used for official eSpeak NG Windows releases).
fn extract_msi_archive(
    archive_path: &Path,
    dest_dir: &Path,
    cancel: &CancellationToken,
    report: &dyn Fn(u64, u64),
) -> Result<(), String> {
    if cancel.is_cancelled() {
        return Err("Cancelled".into());
    }
    #[cfg(not(windows))]
    {
        let _ = (archive_path, dest_dir, report);
        Err("MSI extraction is only supported on Windows.".into())
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let total = std::fs::metadata(archive_path)
            .map(|m| m.len())
            .unwrap_or(1)
            .max(1);
        report(0, total);
        let abs_msi =
            std::fs::canonicalize(archive_path).unwrap_or_else(|_| archive_path.to_path_buf());
        let abs_dest = std::fs::canonicalize(dest_dir).unwrap_or_else(|_| dest_dir.to_path_buf());
        // Strip extended-length `\\?\` prefix because msiexec rejects it in TARGETDIR.
        let clean = |p: &Path| {
            let s = p.to_string_lossy();
            s.strip_prefix(r"\\?\").unwrap_or(&s).to_string()
        };
        let system_root =
            std::env::var_os("SystemRoot").ok_or("Missing Windows system directory")?;
        let status =
            std::process::Command::new(Path::new(&system_root).join("System32/msiexec.exe"))
                .args([
                    "/a",
                    &clean(&abs_msi),
                    "/qn",
                    &format!("TARGETDIR={}", clean(&abs_dest)),
                ])
                .creation_flags(CREATE_NO_WINDOW)
                .status()
                .map_err(|e| format!("Failed to run msiexec.exe: {e}"))?;
        if !status.success() {
            return Err(format!("msiexec administrative unpack failed ({status})."));
        }
        // Remove the redundant MSI copy that `msiexec /a` writes at the root of TARGETDIR.
        if let Ok(rd) = std::fs::read_dir(dest_dir) {
            for entry in rd.flatten() {
                let p = entry.path();
                if p.is_file()
                    && p.extension()
                        .is_some_and(|ext| ext.eq_ignore_ascii_case("msi"))
                {
                    let _ = std::fs::remove_file(&p);
                }
            }
        }
        report(total, total);
        Ok(())
    }
}

#[cfg(unix)]
fn ensure_executable(path: &Path) {
    use std::os::unix::fs::PermissionsExt;
    if let Ok(meta) = std::fs::metadata(path) {
        let mut perms = meta.permissions();
        perms.set_mode(perms.mode() | 0o755);
        let _ = std::fs::set_permissions(path, perms);
    }
}

/// Copies a directory tree recursively (used by `import_runtime_folder`).
fn copy_dir_recursive(src: &Path, dst: &Path) -> Result<(), String> {
    std::fs::create_dir_all(dst)
        .map_err(|e| format!("Failed to create dir '{}': {e}", dst.display()))?;
    for entry in std::fs::read_dir(src)
        .map_err(|e| format!("Failed to read folder '{}': {e}", src.display()))?
    {
        let entry = entry.map_err(|e| format!("Directory entry error: {e}"))?;
        let sp = entry.path();
        let dp = dst.join(entry.file_name());
        if entry.file_type().map_err(|e| e.to_string())?.is_symlink() {
            return Err("Import an unpacked folder without symbolic links.".into());
        }
        if sp.is_dir() {
            copy_dir_recursive(&sp, &dp)?;
        } else if sp.is_file() {
            std::fs::copy(&sp, &dp).map_err(|e| {
                format!(
                    "Failed to copy '{}' -> '{}': {e}",
                    sp.display(),
                    dp.display()
                )
            })?;
        }
    }
    Ok(())
}

/// Accept a trusted local ZIP or a standalone executable.
pub fn import_speech_file(
    engine: RustEngine,
    root: &Path,
    source: &Path,
) -> Result<RuntimeMarker, String> {
    import_speech_file_with_progress(engine, root, source, &CancellationToken::new(), |_| {})
}

pub fn import_speech_file_with_progress(
    engine: RustEngine,
    root: &Path,
    source: &Path,
    cancel: &CancellationToken,
    progress: impl Fn(RuntimeInstallProgress),
) -> Result<RuntimeMarker, String> {
    if source
        .extension()
        .is_none_or(|ext| !ext.eq_ignore_ascii_case("zip"))
    {
        return install_speech_binary(engine, root, source, "local-import", "local");
    }
    let temp = root.join(".tmp").join(format!("import-{}", Uuid::new_v4()));
    std::fs::create_dir_all(&temp).map_err(|e| e.to_string())?;
    let started = Instant::now();
    let name = source.file_name().and_then(|n| n.to_str()).unwrap_or("ZIP");
    let result = extract_zip_archive(source, &temp, cancel, &|done, total| {
        progress(RuntimeInstallProgress::extracting(
            engine.binary(),
            name,
            done,
            total,
            started.elapsed(),
        ));
    })
    .and_then(|_| {
        if cancel.is_cancelled() {
            return Err("Cancelled".into());
        }
        let primary = find_primary_file_in_dir(&temp, RuntimePackId::Speech(engine), 3)
            .ok_or_else(|| format!("The archive does not contain {}", engine.binary()))?;
        install_speech_binary(engine, root, &primary, "local-import", "local-archive")
    });
    let _ = std::fs::remove_dir_all(temp);
    result
}

/// Stage the complete pack before replacing the active directory. A failed update
/// must leave an existing working engine intact.
pub fn install_speech_binary(
    engine: RustEngine,
    root: &Path,
    source: &Path,
    version: &str,
    origin: &str,
) -> Result<RuntimeMarker, String> {
    use std::fs;
    if engine == RustEngine::Kyutai {
        return Err("Kyutai ships with Speech Translate and cannot be imported.".into());
    }
    let id = RuntimePackId::Speech(engine);
    let name = crate::rust_asr::binary_name(engine);
    if source.file_name() != Some(std::ffi::OsStr::new(&name))
        || !source.metadata().is_ok_and(|m| m.is_file() && m.len() > 0)
    {
        return Err(format!("Select a valid {name} executable."));
    }
    let dest = pack_dir(root, id);
    let tmp = root.join(".tmp");
    let stage = tmp.join(format!("pack-{}", Uuid::new_v4()));
    let backup = tmp.join(format!("old-{}", Uuid::new_v4()));
    let install = || -> Result<RuntimeMarker, String> {
        fs::create_dir_all(&stage).map_err(|e| e.to_string())?;
        let binary = stage.join(&name);
        // Only copy neighboring files from our own extracted archives.
        if source.starts_with(&tmp) && (origin == "local-archive" || origin.starts_with("https://"))
        {
            copy_dir_recursive(source.parent().ok_or("Missing archive folder")?, &stage)?;
        } else {
            fs::copy(source, &binary).map_err(|e| e.to_string())?;
        }
        #[cfg(unix)]
        ensure_executable(&binary);
        let marker = RuntimeMarker {
            pack_id: id.as_str().into(),
            version: version.into(),
            backend: id.backend().into(),
            device: version
                .strip_suffix(" build")
                .unwrap_or_else(|| id.device_label())
                .into(),
            installed_at: Utc::now().to_rfc3339(),
            source_url: origin.into(),
            primary_file: name.clone(),
            files: collect_relative_files(&stage, 128),
            size_bytes: dir_total_size_bytes(&stage),
        };
        write_marker(&stage, &marker)?;
        fs::create_dir_all(root.join("rust-asr")).map_err(|e| e.to_string())?;
        if dest.exists() {
            fs::rename(&dest, &backup).map_err(|e| {
                format!(
                    "Cannot update {}. Stop active jobs and retry. {e}",
                    engine.label()
                )
            })?;
        }
        if let Err(err) = fs::rename(&stage, &dest) {
            if backup.exists() {
                fs::rename(&backup, &dest)
                    .map_err(|e| format!("Restore {} manually. {e}", backup.display()))?;
            }
            return Err(err.to_string());
        }
        if backup.exists() {
            let _ = fs::remove_dir_all(&backup);
        }
        Ok(marker)
    };
    let result = install();
    if stage.exists() {
        let _ = fs::remove_dir_all(&stage);
    }
    result
}

/// Imports an already-downloaded/unpacked local folder into `{runtimes_dir}/{pack_subdir}` and writes `st-runtime.json`.
pub fn import_runtime_folder(
    pack_id: RuntimePackId,
    runtimes_dir: &Path,
    source_folder: &Path,
) -> Result<RuntimeMarker, String> {
    install_folder(
        pack_id,
        runtimes_dir,
        source_folder,
        "local-import",
        &source_folder.display().to_string(),
    )
}

pub(crate) fn install_folder(
    pack_id: RuntimePackId,
    runtimes_dir: &Path,
    source_folder: &Path,
    version: &str,
    origin: &str,
) -> Result<RuntimeMarker, String> {
    if !source_folder.is_dir() {
        return Err(format!(
            "Selected path is not a folder: {}",
            source_folder.display()
        ));
    }
    if let RuntimePackId::Speech(engine) = pack_id {
        let src = source_folder.join(crate::rust_asr::binary_name(engine));
        return install_speech_binary(engine, runtimes_dir, &src, "local-import", "local");
    }
    if find_primary_file_in_dir(source_folder, pack_id, 3).is_none() {
        let expected = match pack_id.backend() {
            "pocket-tts" => "pocket-tts executable",
            "whisper" => "whisper-cli executable",
            "espeak" => "espeak-ng executable",
            _ => "onnxruntime shared library (.dll / .so / .dylib)",
        };
        return Err(format!(
            "Could not find a {expected} inside '{}'.",
            source_folder.display()
        ));
    }

    use std::fs;
    fs::create_dir_all(runtimes_dir).map_err(|e| e.to_string())?;
    let root = fs::canonicalize(runtimes_dir).map_err(|e| e.to_string())?;
    let source = fs::canonicalize(source_folder).map_err(|e| e.to_string())?;
    let dest = pack_dir(&root, pack_id);
    if root.starts_with(&source) || source.starts_with(&dest) || dest.starts_with(&source) {
        return Err("Select a separate source folder outside the installed runtime.".into());
    }
    let stage = root.join(".tmp").join(format!("import-{}", Uuid::new_v4()));
    let result = copy_dir_recursive(&source, &stage)
        .and_then(|_| commit_runtime(pack_id, &stage, &dest, version, origin));
    if result.is_err() {
        let _ = fs::remove_dir_all(&stage);
    }
    result
}

// Validate the staged tree and write its marker before replacing the working copy.
fn commit_runtime(
    pack_id: RuntimePackId,
    stage: &Path,
    target: &Path,
    version: &str,
    origin: &str,
) -> Result<RuntimeMarker, String> {
    use std::fs;
    let primary_abs = find_primary_file_in_dir(stage, pack_id, 4)
        .ok_or_else(|| "Primary runtime file missing after import.".to_string())?;
    #[cfg(unix)]
    if matches!(
        pack_id.backend(),
        "whisper" | "pocket-tts" | "sherpa" | "espeak"
    ) {
        ensure_executable(&primary_abs);
    }

    let rel_primary = primary_abs
        .strip_prefix(stage)
        .map(|p| p.to_string_lossy().replace('\\', "/"))
        .unwrap_or_else(|_| {
            primary_abs
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_default()
        });
    let marker = RuntimeMarker {
        pack_id: pack_id.as_str().into(),
        version: version.into(),
        backend: pack_id.backend().into(),
        device: pack_id.device_label().into(),
        installed_at: Utc::now().to_rfc3339(),
        source_url: origin.into(),
        primary_file: rel_primary,
        files: collect_relative_files(stage, 128),
        size_bytes: dir_total_size_bytes(stage),
    };
    write_marker(stage, &marker)?;
    fs::create_dir_all(target.parent().ok_or("Invalid runtime path")?)
        .map_err(|e| e.to_string())?;
    let backup = stage.with_file_name(format!("previous-{}", Uuid::new_v4()));
    let replacing = target.exists();
    if replacing {
        fs::rename(target, &backup).map_err(|e| format!("Stop active jobs and retry. {e}"))?;
    }
    if let Err(err) = fs::rename(stage, target) {
        if replacing {
            fs::rename(&backup, target)
                .map_err(|e| format!("Restore {} manually. {e}", backup.display()))?;
        }
        return Err(err.to_string());
    }
    if replacing {
        let _ = fs::remove_dir_all(backup);
    }
    Ok(marker)
}

/// Safely removes an installed managed runtime pack directory and returns freed bytes.
pub fn uninstall_runtime_pack(pack_id: RuntimePackId, runtimes_dir: &Path) -> Result<u64, String> {
    let target = pack_dir(runtimes_dir, pack_id);
    if !target.exists() {
        return Ok(0);
    }
    if !target.starts_with(runtimes_dir) {
        return Err("Refusing to remove path outside configured runtimes directory.".into());
    }
    let freed = dir_total_size_bytes(&target);
    std::fs::remove_dir_all(&target)
        .map_err(|e| format!("Failed to remove '{}': {e}", target.display()))?;
    Ok(freed)
}

/// Downloads, extracts, verifies, and registers a managed runtime pack asynchronously.
pub async fn install_runtime_pack(
    pack_id: RuntimePackId,
    runtimes_dir: PathBuf,
    custom_url: Option<String>,
    proxy_url: Option<String>,
    cancel: CancellationToken,
    tx: mpsc::UnboundedSender<RuntimeInstallEvent>,
) -> Result<RuntimeMarker, String> {
    install_runtime_pack_version(
        pack_id,
        runtimes_dir,
        custom_url,
        proxy_url,
        cancel,
        tx,
        None,
    )
    .await
}

pub async fn install_runtime_pack_version(
    pack_id: RuntimePackId,
    runtimes_dir: PathBuf,
    custom_url: Option<String>,
    proxy_url: Option<String>,
    cancel: CancellationToken,
    tx: mpsc::UnboundedSender<RuntimeInstallEvent>,
    version: Option<String>,
) -> Result<RuntimeMarker, String> {
    let emit_log = |msg: String| {
        let _ = tx.send(RuntimeInstallEvent::Log(msg));
    };

    let client = release_client(proxy_url)?;
    if custom_url.is_some() && version.is_some() {
        return Err("Choose either a custom archive or a release version.".into());
    }
    let mut expected_digest = None;
    let (asset_name, download_url, version_tag, expected_size) = if let Some(url) =
        custom_url.filter(|u| !u.trim().is_empty())
    {
        let url = runtime_archive_url(&url)?;
        let fname = url.path().rsplit('/').next().unwrap_or_default().to_owned();
        emit_log(format!(
            "Importing archive from {}",
            url.origin().ascii_serialization()
        ));
        (fname, url.to_string(), "custom".to_string(), None)
    } else {
        emit_log(format!(
            "Checking releases from {}...",
            pack_id.release_repo()
        ));
        let releases = tokio::select! {
            _ = cancel.cancelled() => return Err("Cancelled".into()),
            result = query_releases(&client,pack_id) => result?,
        };
        let os = std::env::consts::OS;
        let arch = std::env::consts::ARCH;
        let candidates = compatible_releases(pack_id, &releases, os, arch);
        let Some((tag, name, url, sz)) = select_version(&candidates, version.as_deref()).cloned()
        else {
            if let Some(wanted) = version {
                return Err(format!(
                    "Release {wanted} is unavailable for {os}/{arch}. Select a different version."
                ));
            }
            return Err(format!(
                "No prebuilt {} archive found in recent {} releases for {}/{}. Use 'Import...' with a local folder or switch Runtime Resolution Mode to 'Auto (App then System)'.",
                pack_id.display_name(),
                pack_id.release_repo(),
                os,
                arch
            ));
        };
        // The 1.52.0 release predates GitHub asset digests. Only unpack this
        // pinned MSI or a newer official release with a published digest.
        if pack_id == RuntimePackId::EspeakNg && tag == "1.52.0" {
            expected_digest =
                Some("7f673c709ea5dd579d3b5ebb98688cc575328a6ab7438d2bc405b88cedaeafb9".to_owned());
        } else if matches!(
            pack_id,
            RuntimePackId::Speech(_) | RuntimePackId::PocketTts | RuntimePackId::EspeakNg
        ) || pack_id.backend() == "sherpa"
        {
            let digest = releases
                .iter()
                .flat_map(|r| &r.assets)
                .find(|asset| asset.browser_download_url == url)
                .and_then(|a| a.digest.as_deref())
                .and_then(|d| d.strip_prefix("sha256:"))
                .ok_or("Release asset has no SHA-256 digest. Import a verified local copy.")?;
            expected_digest = Some(digest.to_owned());
        }
        emit_log(format!(
            "Selected release asset {} ({}, {:.1} MB).",
            name,
            tag,
            sz as f64 / (1024.0 * 1024.0)
        ));
        (name, url, tag, if sz > 0 { Some(sz) } else { None })
    };

    if cancel.is_cancelled() {
        let _ = tx.send(RuntimeInstallEvent::Cancelled);
        return Err("Cancelled".into());
    }

    let tmp_dir = runtimes_dir.join(".tmp");
    std::fs::create_dir_all(&tmp_dir)
        .map_err(|e| format!("Failed to create temp dir '{}': {e}", tmp_dir.display()))?;
    let ext_suffix = if asset_name.to_lowercase().ends_with(".msi") {
        ".msi"
    } else {
        ""
    };
    let archive_path = tmp_dir.join(format!(
        "{}-{}{ext_suffix}",
        pack_id.as_str(),
        Uuid::new_v4()
    ));
    let resp = tokio::select! {
        _ = cancel.cancelled() => return Err("Cancelled".into()),
        res = client.get(&download_url).send() => res.map_err(|e| format!("Download request failed: {}",e.without_url()))?,
    };
    if version_tag == "custom" && resp.url().scheme() != "https" {
        return Err("Archive redirected to an insecure URL.".into());
    }
    let origin = if version_tag == "custom" {
        runtime_archive_url(&download_url)?
            .origin()
            .ascii_serialization()
    } else {
        download_url.clone()
    };
    if !resp.status().is_success() {
        return Err(format!("Download failed with HTTP {}", resp.status()));
    }
    let total_bytes = resp.content_length().or(expected_size);
    let mut out_file = tokio::fs::File::create(&archive_path)
        .await
        .map_err(|e| format!("Failed to create temp archive: {e}"))?;

    use sha2::{Digest, Sha256};
    let mut digest = Sha256::new();
    let mut stream = resp.bytes_stream();
    let mut downloaded: u64 = 0;
    let started = Instant::now();
    let mut last_emit = Instant::now() - Duration::from_secs(1);

    let _ = tx.send(RuntimeInstallEvent::Progress(RuntimeInstallProgress {
        pack_id: pack_id.as_str().into(),
        filename: asset_name.clone(),
        phase: RuntimeInstallPhase::Downloading,
        processed_bytes: 0,
        total_bytes,
        speed_bps: 0,
        elapsed_secs: 0,
        eta_secs: None,
    }));

    while let Some(chunk_res) = stream.next().await {
        if cancel.is_cancelled() {
            drop(out_file);
            let _ = std::fs::remove_file(&archive_path);
            emit_log("Runtime download cancelled.".into());
            let _ = tx.send(RuntimeInstallEvent::Cancelled);
            return Err("Cancelled".into());
        }
        let chunk = chunk_res.map_err(|e| {
            let _ = std::fs::remove_file(&archive_path);
            format!("Download stream error: {}", e.without_url())
        })?;
        if expected_digest.is_some() {
            digest.update(&chunk);
        }
        out_file.write_all(&chunk).await.map_err(|e| {
            let _ = std::fs::remove_file(&archive_path);
            format!("Disk write error: {e}")
        })?;
        downloaded = downloaded.saturating_add(chunk.len() as u64);
        if last_emit.elapsed() >= Duration::from_millis(120) {
            let elapsed = started.elapsed();
            let secs = elapsed.as_secs_f64().max(0.05);
            let speed_bps = (downloaded as f64 / secs) as u64;
            let eta_secs = total_bytes.and_then(|tot| {
                if speed_bps > 0 && tot > downloaded {
                    Some((tot - downloaded) / speed_bps)
                } else {
                    None
                }
            });
            let _ = tx.send(RuntimeInstallEvent::Progress(RuntimeInstallProgress {
                pack_id: pack_id.as_str().into(),
                filename: asset_name.clone(),
                phase: RuntimeInstallPhase::Downloading,
                processed_bytes: downloaded,
                total_bytes,
                speed_bps,
                elapsed_secs: elapsed.as_secs(),
                eta_secs,
            }));
            last_emit = Instant::now();
        }
    }
    out_file
        .flush()
        .await
        .map_err(|e| format!("Failed to flush archive: {e}"))?;
    drop(out_file);

    if expected_digest
        .is_some_and(|hash| !hash.eq_ignore_ascii_case(&hex::encode(digest.finalize())))
    {
        let _ = std::fs::remove_file(&archive_path);
        return Err("Runtime download failed SHA-256 verification.".into());
    }
    emit_log(format!(
        "Downloaded {:.1} MB. Extracting archive...",
        downloaded as f64 / (1024.0 * 1024.0)
    ));

    let dest = pack_dir(&runtimes_dir, pack_id);
    let staging = tmp_dir.join(format!("extract-{}", Uuid::new_v4()));
    let arch_clone = archive_path.clone();
    let stage_clone = staging.clone();
    let lower_name = asset_name.to_lowercase();

    let extract_tx = tx.clone();
    let extract_cancel = cancel.clone();
    let extract_res = tokio::task::spawn_blocking(move || -> Result<(), String> {
        let started = Instant::now();
        let report = |processed, total| {
            let _ = extract_tx.send(RuntimeInstallEvent::Progress(
                RuntimeInstallProgress::extracting(
                    pack_id.as_str(),
                    &asset_name,
                    processed,
                    total,
                    started.elapsed(),
                ),
            ));
        };
        std::fs::create_dir_all(&stage_clone)
            .map_err(|e| format!("Failed to create staging dir: {e}"))?;
        if lower_name.ends_with(".zip") {
            extract_zip_archive(&arch_clone, &stage_clone, &extract_cancel, &report)
        } else if lower_name.ends_with(".tgz")
            || lower_name.ends_with(".tar.gz")
            || lower_name.ends_with(".tar.bz2")
        {
            extract_tar_archive(&arch_clone, &stage_clone, &extract_cancel, &report)
        } else if lower_name.ends_with(".msi") {
            extract_msi_archive(&arch_clone, &stage_clone, &extract_cancel, &report)
        } else {
            Err(format!(
                "Unsupported archive format: {lower_name} (expected .zip, .tar.bz2, .tgz, .tar.gz, or .msi)"
            ))
        }
    })
    .await
    .map_err(|e| format!("Extraction task panicked: {e}"))?;

    let _ = std::fs::remove_file(&archive_path);
    if cancel.is_cancelled() {
        let _ = std::fs::remove_dir_all(&staging);
        let _ = tx.send(RuntimeInstallEvent::Cancelled);
        return Err("Cancelled".into());
    }
    if let Err(e) = extract_res {
        let _ = std::fs::remove_dir_all(&staging);
        return Err(e);
    }

    if let RuntimePackId::Speech(engine) = pack_id {
        let installed = if cancel.is_cancelled() {
            Err("Cancelled".into())
        } else {
            find_primary_file_in_dir(&staging, pack_id, 4)
                .ok_or_else(|| format!("Missing {} in downloaded archive", engine.binary()))
                .and_then(|src| {
                    install_speech_binary(engine, &runtimes_dir, &src, &version_tag, &origin)
                })
        };
        let _ = std::fs::remove_dir_all(staging);
        let marker = installed?;
        let _ = tx.send(RuntimeInstallEvent::Completed(marker.clone()));
        return Ok(marker);
    }
    if pack_id == RuntimePackId::OnnxGpu && super::onnx_cuda::SUPPORTED && version_tag != "custom" {
        emit_log("Installing private CUDA 12 and cuDNN 9 libraries for ONNX Runtime…".into());
        if let Err(e) = super::onnx_cuda::stage(&staging, client, &cancel, tx.clone()).await {
            let _ = tokio::fs::remove_dir_all(&staging).await;
            return Err(e);
        }
    }
    let installed = if cancel.is_cancelled() {
        Err("Cancelled".into())
    } else {
        commit_runtime(pack_id, &staging, &dest, &version_tag, &origin)
    };
    if installed.is_err() {
        let _ = std::fs::remove_dir_all(&staging);
    }
    let marker = installed?;
    emit_log(format!(
        "Installed {} ({}) into {}.",
        pack_id.display_name(),
        marker.version,
        dest.display()
    ));
    let _ = tx.send(RuntimeInstallEvent::Completed(marker.clone()));
    Ok(marker)
}

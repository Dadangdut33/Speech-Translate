//! Extract allowlisted NVIDIA libraries from pinned wheels without executing Python.
use crate::{RuntimeInstallPhase, RuntimeInstallProgress, runtimes::Extraction};
use sha2::{Digest, Sha256};
use std::{
    io,
    path::Path,
    sync::Arc,
    time::{Duration, Instant},
};
use tokio::{fs, io::AsyncWriteExt};
use tokio_util::sync::CancellationToken;

pub(crate) struct Package {
    pub(crate) url: &'static str,
    pub(crate) sha256: &'static str,
    pub(crate) size: u64,
    pub(crate) libraries: &'static [&'static str],
}

pub(crate) fn extract(
    path: &Path,
    package: &Package,
    dir: &Path,
    cancel: &CancellationToken,
    report: &dyn Fn(u64, u64),
) -> io::Result<()> {
    let mut zip = zip::ZipArchive::new(std::fs::File::open(path)?)?;
    let mut total = 0u64;
    let mut entries = Vec::new();
    for &name in package.libraries {
        let entry = zip
            .file_names()
            .filter_map(Result::ok)
            .find(|path| path.rsplit('/').next() == Some(name))
            .ok_or_else(|| io::Error::other(format!("Missing {name} in NVIDIA package")))?
            .into_owned();
        total = total
            .checked_add(zip.by_name(&entry)?.size())
            .ok_or_else(|| io::Error::other("Invalid library size"))?;
        entries.push((name, entry));
    }
    let mut meter = Extraction::new(total, cancel, report);
    for (name, entry) in entries {
        if cancel.is_cancelled() {
            return Err(io::Error::other("Cancelled"));
        }
        let input = zip.by_name(&entry)?;
        let mut out = std::fs::File::create_new(dir.join(name))?;
        io::copy(&mut meter.track(input), &mut out)?;
    }
    meter.finish();
    Ok(())
}

pub(crate) type Error = Box<dyn std::error::Error + Send + Sync>;

pub(crate) async fn download_libraries(
    pack_id: &'static str,
    packages: &'static [Package],
    names: &'static [&'static str],
    dir: &Path,
    client: reqwest::Client,
    cancel: &CancellationToken,
    progress: impl Fn(RuntimeInstallProgress) + Send + Sync + 'static,
) -> Result<(), Error> {
    let total = packages.iter().map(|p| p.size).sum();
    if packages.len() != names.len() {
        return Err("Missing NVIDIA package label".into());
    }
    let start = Instant::now();
    let progress = Arc::new(progress);
    let mut downloaded = 0;
    let mut last = 0;
    let report = |phase, filename: &str, downloaded: u64| {
        let elapsed = start.elapsed().as_secs();
        progress(RuntimeInstallProgress {
            pack_id: pack_id.into(),
            filename: filename.into(),
            phase,
            processed_bytes: downloaded,
            total_bytes: Some(total),
            speed_bps: downloaded / elapsed.max(1),
            elapsed_secs: elapsed,
            eta_secs: None,
        })
    };
    for (package, library) in packages.iter().zip(names.iter().copied()) {
        let file = dir.join("package.whl");
        let download = async {
            let mut res = client
                .get(package.url)
                .timeout(Duration::from_secs(1800))
                .send()
                .await?
                .error_for_status()?;
            let mut out = fs::File::create_new(&file).await?;
            let mut hash = Sha256::new();
            let mut received = 0;
            while let Some(bytes) = res.chunk().await? {
                received += bytes.len() as u64;
                if received > package.size {
                    return Err("NVIDIA download exceeds expected size".into());
                }
                hash.update(&bytes);
                out.write_all(&bytes).await?;
                downloaded += bytes.len() as u64;
                if downloaded - last >= 1024 * 1024 {
                    report(RuntimeInstallPhase::Downloading, library, downloaded);
                    last = downloaded;
                }
            }
            out.flush().await?;
            if received != package.size || hex::encode(hash.finalize()) != package.sha256 {
                return Err("NVIDIA package failed SHA-256 verification".into());
            }
            Ok::<_, Error>(())
        };
        tokio::select! {
            _ = cancel.cancelled() => return Err("Cancelled".into()),
            result = download => result?,
        }
        let (path, d, token) = (file.clone(), dir.to_owned(), cancel.clone());
        let updates = progress.clone();
        tokio::task::spawn_blocking(move || {
            let start = Instant::now();
            extract(&path, package, &d, &token, &|done, total| {
                updates(RuntimeInstallProgress::extracting(
                    pack_id,
                    library,
                    done,
                    total,
                    start.elapsed(),
                ));
            })
        })
        .await??;
        fs::remove_file(file).await?;
    }
    Ok(())
}

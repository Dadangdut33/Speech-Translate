//! Kyutai ships with the app. Only NVIDIA's redistributable libraries are downloaded.
//! The NVIDIA wheels are ZIP files. Never execute wheel code or run an installer.
use crate::{
    RuntimeAccelerator, RuntimeInstallPhase, RuntimeInstallProgress, runtimes::Extraction,
};
use sha2::{Digest, Sha256};
use std::sync::Arc;
use std::{
    io,
    path::{Path, PathBuf},
    process::Stdio,
    time::{Duration, Instant},
};
use tokio::{fs, io::AsyncWriteExt, process::Command};
use tokio_util::sync::CancellationToken;

pub const INSTALL_ID: &str = "kyutai-cuda";
pub const CUDA_PLATFORM: bool = cfg!(all(
    target_arch = "x86_64",
    any(windows, target_os = "linux")
));
pub const METAL_PLATFORM: bool = cfg!(all(target_os = "macos", target_arch = "aarch64"));

struct Package {
    url: &'static str,
    sha256: &'static str,
    size: u64,
    libraries: &'static [&'static str],
}

const WINDOWS: [Package; 2] = [
    Package {
        url: "https://files.pythonhosted.org/packages/84/f7/985e9bdbe3e0ac9298fcc8cfa51a392862a46a0ffaccbbd56939b62a9c83/nvidia_cublas_cu12-12.6.4.1-py3-none-win_amd64.whl",
        sha256: "9e4fa264f4d8a4eb0cdbd34beadc029f453b3bafae02401e999cf3d5a5af75f8",
        size: 434535301,
        libraries: &["cublas64_12.dll", "cublasLt64_12.dll"],
    },
    Package {
        url: "https://files.pythonhosted.org/packages/a9/a8/0cd0cec757bd4b4b4ef150fca62ec064db7d08a291dced835a0be7d2c147/nvidia_curand_cu12-10.3.7.77-py3-none-win_amd64.whl",
        sha256: "6d6d935ffba0f3d439b7cd968192ff068fafd9018dbf1b85b37261b13cfc9905",
        size: 55783873,
        libraries: &["curand64_10.dll"],
    },
];
const LINUX: [Package; 2] = [
    Package {
        url: "https://files.pythonhosted.org/packages/af/eb/ff4b8c503fa1f1796679dce648854d58751982426e4e4b37d6fce49d259c/nvidia_cublas_cu12-12.6.4.1-py3-none-manylinux2014_x86_64.manylinux_2_17_x86_64.whl",
        sha256: "08ed2686e9875d01b58e3cb379c6896df8e76c75e0d4a7f7dace3d7b6d9ef8eb",
        size: 393138322,
        libraries: &["libcublas.so.12", "libcublasLt.so.12"],
    },
    Package {
        url: "https://files.pythonhosted.org/packages/73/1b/44a01c4e70933637c93e6e1a8063d1e998b50213a6b65ac5a9169c47e98e/nvidia_curand_cu12-10.3.7.77-py3-none-manylinux2014_x86_64.manylinux_2_17_x86_64.whl",
        sha256: "a42cd1344297f70b9e39a1e4f467a4e1c10f1da54ff7a85c12197f6c652c8bdf",
        size: 56279010,
        libraries: &["libcurand.so.10"],
    },
];
const PACKAGES: &[Package] = if cfg!(windows) { &WINDOWS } else { &LINUX };
pub const DOWNLOAD_BYTES: u64 = PACKAGES[0].size + PACKAGES[1].size;

pub fn cuda_dir(root: &Path) -> PathBuf {
    root.join("kyutai").join("cuda-12.6.3")
}

/// Locates the bundled Kyutai worker binary (`st-kyutai` or `st-kyutai-cuda`).
///
/// Checks beside the running executable first (the packaged release layout). In debug builds
/// (`cargo run -p st-app`), also falls back to the workspace's `runtimes/kyutai/target/{release,debug}`
/// output so deleting AppData/runtimes in dev mode still detects locally built Kyutai workers.
pub fn locate_worker(cuda: bool) -> Option<PathBuf> {
    let name = if cuda { "st-kyutai-cuda" } else { "st-kyutai" };
    let exe_name = format!("{name}{}", std::env::consts::EXE_SUFFIX);
    let current = std::env::current_exe().ok()?;
    let sibling = current.with_file_name(&exe_name);
    if sibling.is_file() {
        return Some(sibling);
    }
    #[cfg(debug_assertions)]
    {
        // Only fall back to the workspace checkout when running the desktop binary in dev mode
        // (`cargo run -p st-app`), keeping `cargo test` binaries strictly isolated.
        if current.file_stem().and_then(|s| s.to_str()) == Some("speech-translate") {
            let mut dir = current.parent();
            for _ in 0..7 {
                let Some(root) = dir else { break };
                for profile in ["release", "debug"] {
                    let dev_bin = root
                        .join("runtimes")
                        .join("kyutai")
                        .join("target")
                        .join(profile)
                        .join(&exe_name);
                    if dev_bin.is_file() {
                        return Some(dev_bin);
                    }
                }
                dir = root.parent();
            }
        }
    }
    None
}

fn worker(cuda: bool) -> io::Result<PathBuf> {
    let name = if cuda { "st-kyutai-cuda" } else { "st-kyutai" };
    locate_worker(cuda).ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::NotFound,
            format!("Missing Kyutai worker binary ({name})"),
        )
    })
}

#[derive(Debug, Clone, Copy)]
pub struct Availability {
    pub cuda_worker: bool,
    pub cuda_installed: bool,
    pub gpu_ready: bool,
}

impl Availability {
    pub fn inspect(root: &Path) -> Self {
        let cuda_worker = CUDA_PLATFORM && locate_worker(true).is_some();
        let gpu_ready = if METAL_PLATFORM {
            locate_worker(false).is_some()
        } else {
            cuda_worker && complete(&cuda_dir(root))
        };
        Self {
            cuda_worker,
            cuda_installed: CUDA_PLATFORM
                && managed_files().any(|name| cuda_dir(root).join(name).is_file()),
            gpu_ready,
        }
    }
}

fn managed_files() -> impl Iterator<Item = &'static str> {
    std::iter::once("verified").chain(PACKAGES.iter().flat_map(|p| p.libraries.iter().copied()))
}

/// Only remove private libraries owned by this version. Keep other files and CUDA installations.
pub async fn uninstall(root: &Path) -> io::Result<()> {
    let dir = cuda_dir(root);
    for path in [root.join("kyutai"), dir.clone()] {
        let meta = match fs::symlink_metadata(&path).await {
            Ok(meta) => meta,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(()),
            Err(e) => return Err(e),
        };
        #[cfg(windows)]
        {
            use std::os::windows::fs::MetadataExt;
            if meta.file_attributes() & 0x400 != 0 {
                return Err(io::Error::other(
                    "Refusing to remove CUDA through a reparse point.",
                ));
            }
        }
        if !meta.is_dir() {
            return Err(io::Error::other(
                "Expected a regular Kyutai runtime directory.",
            ));
        }
    }
    for name in managed_files() {
        match fs::remove_file(dir.join(name)).await {
            Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e),
            _ => {}
        }
    }
    match fs::remove_dir(dir).await {
        Err(e) if e.kind() == io::ErrorKind::DirectoryNotEmpty => Ok(()),
        result => result,
    }
}

fn complete(dir: &Path) -> bool {
    dir.join("verified").is_file()
        && PACKAGES.iter().flat_map(|p| p.libraries).all(|name| {
            dir.join(name)
                .metadata()
                .is_ok_and(|m| m.is_file() && m.len() > 0)
        })
}

/// Prepend the private library path only for the GPU child, including the install probe.
pub fn command(device: &RuntimeAccelerator, libs: &Path) -> io::Result<Command> {
    let mode = match device {
        RuntimeAccelerator::Cuda if CUDA_PLATFORM => "cuda",
        RuntimeAccelerator::Metal if METAL_PLATFORM => "metal",
        RuntimeAccelerator::Cpu => "cpu",
        _ => return Err(io::Error::other("Unsupported Kyutai device")),
    };
    let mut command = Command::new(worker(mode == "cuda")?);
    command.arg(mode).kill_on_drop(true);
    #[cfg(windows)]
    command.creation_flags(0x08000000);
    if mode == "cuda" {
        let key = if cfg!(windows) {
            "PATH"
        } else {
            "LD_LIBRARY_PATH"
        };
        let old = std::env::var_os(key).unwrap_or_default();
        let paths = std::iter::once(libs.to_owned())
            .chain(std::env::split_paths(&old).filter(|p| p.is_absolute()));
        command.env(key, std::env::join_paths(paths).map_err(io::Error::other)?);
        command.current_dir(libs);
    }
    Ok(command)
}

fn extract(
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
            .find(|path| path.rsplit('/').next() == Some(name))
            .ok_or_else(|| io::Error::other(format!("Missing {name} in NVIDIA package")))?
            .to_owned();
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

type Error = Box<dyn std::error::Error + Send + Sync>;

async fn stage(
    dir: &Path,
    client: reqwest::Client,
    cancel: &CancellationToken,
    progress: impl Fn(RuntimeInstallProgress) + Send + Sync + 'static,
) -> Result<(), Error> {
    let start = Instant::now();
    let progress = Arc::new(progress);
    let mut downloaded = 0;
    let mut last = 0;
    let report = |phase, filename: &str, downloaded: u64| {
        let elapsed = start.elapsed().as_secs();
        progress(RuntimeInstallProgress {
            pack_id: INSTALL_ID.into(),
            filename: filename.into(),
            phase,
            processed_bytes: downloaded,
            total_bytes: Some(DOWNLOAD_BYTES),
            speed_bps: downloaded / elapsed.max(1),
            elapsed_secs: elapsed,
            eta_secs: None,
        })
    };
    for (package, library) in PACKAGES.iter().zip(["cuBLAS", "cuRAND"]) {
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
                    report(
                        RuntimeInstallPhase::Downloading,
                        "NVIDIA libraries",
                        downloaded,
                    );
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
            _=cancel.cancelled()=>return Err("Cancelled".into()),
            result=download=>result?,
        }
        let (path, d, token) = (file.clone(), dir.to_owned(), cancel.clone());
        let updates = progress.clone();
        tokio::task::spawn_blocking(move || {
            let start = Instant::now();
            extract(&path, package, &d, &token, &|done, total| {
                updates(RuntimeInstallProgress::extracting(
                    INSTALL_ID,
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
    report(
        RuntimeInstallPhase::Verifying,
        "Testing CUDA on this GPU",
        downloaded,
    );
    let mut probe = command(&RuntimeAccelerator::Cuda, dir)?;
    probe
        .arg("--probe")
        .stdin(Stdio::null())
        .stderr(Stdio::null());
    let status = tokio::time::timeout(Duration::from_secs(60), probe.status()).await??;
    if !status.success() {
        return Err(format!("Kyutai CUDA test failed ({status}). Check the NVIDIA driver and GPU support or choose CPU.").into());
    }
    fs::write(dir.join("verified"), b"12.6.3").await?;
    Ok(())
}

pub async fn install(
    root: &Path,
    proxy: Option<String>,
    cancel: &CancellationToken,
    progress: impl Fn(RuntimeInstallProgress) + Send + Sync + 'static,
) -> Result<(), Error> {
    if !Availability::inspect(root).cuda_worker {
        return Err("Missing bundled Kyutai CUDA worker".into());
    }
    let mut smi = Command::new("nvidia-smi");
    #[cfg(windows)]
    smi.creation_flags(0x08000000);
    let gpu = tokio::time::timeout(
        Duration::from_secs(10),
        smi.kill_on_drop(true)
            .args([
                "--query-gpu=compute_cap",
                "--format=csv,noheader",
                "-i",
                "0",
            ])
            .output(),
    )
    .await?
    .map_err(|_| "Install the NVIDIA driver before setting up CUDA.")?;
    if !gpu.status.success()
        || !String::from_utf8_lossy(&gpu.stdout)
            .trim()
            .parse::<f32>()
            .is_ok_and(|cap| cap >= 8.0)
    {
        return Err("Kyutai requires an NVIDIA GPU with compute capability 8.0 or newer and an up-to-date driver.".into());
    }
    let client = crate::runtimes::release_client(proxy)?;
    let dest = cuda_dir(root);
    if complete(&dest) {
        return Ok(());
    }
    let tmp = dest.with_file_name(format!(".install-{}", uuid::Uuid::new_v4()));
    fs::create_dir_all(&tmp).await?;
    let result = async {
        stage(&tmp, client, cancel, progress).await?;
        if cancel.is_cancelled() {
            return Err("Cancelled".into());
        }
        if dest.exists() {
            // Retain the previous incomplete directory if the new one cannot be activated.
            let old = dest.with_file_name(format!(".incomplete-{}", uuid::Uuid::new_v4()));
            fs::rename(&dest, &old).await?;
            if let Err(err) = fs::rename(&tmp, &dest).await {
                let _ = fs::rename(old, &dest).await;
                return Err(err.into());
            }
            let _ = fs::remove_dir_all(old).await;
        } else {
            fs::rename(&tmp, &dest).await?;
        }
        Ok::<_, Error>(())
    }
    .await;
    if result.is_err() {
        let _ = fs::remove_dir_all(tmp).await;
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn extracts_only_expected_libraries_and_honors_cancellation() -> Result<(), Error> {
        use std::io::Write;
        let root = std::env::temp_dir().join(uuid::Uuid::new_v4().to_string());
        std::fs::create_dir_all(&root)?;
        let file = root.join("test.whl");
        let mut zip = zip::ZipWriter::new(std::fs::File::create(&file)?);
        let package = &PACKAGES[1];
        let library = package.libraries[0];
        for name in [
            format!("nvidia/curand/lib/{library}"),
            "arbitrary.exe".into(),
        ] {
            zip.start_file(name, zip::write::SimpleFileOptions::default())?;
            zip.write_all(b"data")?;
        }
        zip.finish()?;
        let token = CancellationToken::new();
        token.cancel();
        assert!(extract(&file, package, &root, &token, &|_, _| {}).is_err());
        assert!(!root.join(library).exists());
        let updates = std::cell::RefCell::new(Vec::new());
        extract(
            &file,
            package,
            &root,
            &CancellationToken::new(),
            &|done, total| updates.borrow_mut().push((done, total)),
        )?;
        assert_eq!(updates.into_inner(), [(0, 4), (4, 4)]);
        assert_eq!(std::fs::read(root.join(library))?, b"data");
        assert!(!root.join("arbitrary.exe").exists());
        std::fs::remove_dir_all(root)?;
        Ok(())
    }

    #[tokio::test]
    async fn removal_preserves_unrelated_files_and_handles_partial_installs() -> io::Result<()> {
        let root = std::env::temp_dir().join(uuid::Uuid::new_v4().to_string());
        let dir = cuda_dir(&root);
        fs::create_dir_all(&dir).await?;
        for file in managed_files() {
            fs::write(dir.join(file), b"test").await?;
        }
        fs::write(dir.join("keep"), b"user").await?;
        uninstall(&root).await?;
        assert!(managed_files().all(|name| !dir.join(name).exists()));
        assert_eq!(fs::read(dir.join("keep")).await?, b"user");
        fs::remove_file(dir.join("keep")).await?;
        fs::write(dir.join(PACKAGES[0].libraries[0]), b"test").await?;
        uninstall(&root).await?;
        assert!(!dir.exists());
        fs::remove_dir_all(root).await
    }

    #[test]
    fn partial_installs_are_unavailable() {
        let root = std::env::temp_dir().join(uuid::Uuid::new_v4().to_string());
        let dir = cuda_dir(&root);
        std::fs::create_dir_all(&dir).unwrap();
        for name in PACKAGES.iter().flat_map(|p| p.libraries) {
            std::fs::write(dir.join(name), b"lib").unwrap();
        }
        assert!(!complete(&dir));
        std::fs::write(dir.join("verified"), b"12.6.3").unwrap();
        assert!(complete(&dir));
        std::fs::remove_file(dir.join(PACKAGES[0].libraries[0])).unwrap();
        assert!(!complete(&dir));
        std::fs::remove_dir_all(root).unwrap();
    }
}

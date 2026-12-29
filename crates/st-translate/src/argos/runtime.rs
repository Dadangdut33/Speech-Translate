//! Private Python and Argos packages, independent of PATH and LibreTranslate.
use super::*;
use sha2::{Digest, Sha256};
use std::io::{Cursor, Read};
use tokio::process::Command;

pub(super) fn release() -> Result<(&'static str, &'static str), String> {
    match (std::env::consts::OS, std::env::consts::ARCH) {
        ("windows", "x86_64") => Ok((
            "uv-x86_64-pc-windows-msvc.zip",
            "28cbe5d30907a774bfe27a517a39b494ec6f7d3816bda8bbf6f9645490449182",
        )),
        ("linux", "x86_64") => Ok((
            "uv-x86_64-unknown-linux-gnu.tar.gz",
            "c2def3db178ade63933fa15ffc96e882c196ce53e06173dcee05b36c5f6f68f5",
        )),
        ("macos", "aarch64") => Ok((
            "uv-aarch64-apple-darwin.tar.gz",
            "dc3bee4abbb3bac267a3985a23ea7617d19d41ff381dbaf560ba415ad65af68f",
        )),
        ("macos", "x86_64") => Ok((
            "uv-x86_64-apple-darwin.tar.gz",
            "f86836c637333c65bbc7902acc9c49888eef9fbd15dccbc1946b10e30b041073",
        )),
        _ => Err("No managed Argos runtime for this platform.".into()),
    }
}

fn extract(bytes: Vec<u8>, checksum: &str, path: &Path) -> Result<(), String> {
    if format!("{:x}", Sha256::digest(&bytes)) != checksum {
        return Err("Argos installer checksum mismatch.".into());
    }
    let mut exe = vec![];
    if cfg!(windows) {
        let mut archive = zip::ZipArchive::new(Cursor::new(bytes)).map_err(err)?;
        archive
            .by_name("uv.exe")
            .map_err(err)?
            .read_to_end(&mut exe)
            .map_err(err)?;
    } else {
        let mut archive = tar::Archive::new(flate2::read::GzDecoder::new(Cursor::new(bytes)));
        for entry in archive.entries().map_err(err)? {
            let mut entry = entry.map_err(err)?;
            if entry.path().map_err(err)?.ends_with("uv") {
                entry.read_to_end(&mut exe).map_err(err)?;
                break;
            }
        }
    }
    if exe.is_empty() {
        return Err("The Argos installer archive is incomplete.".into());
    }
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, exe).map_err(err)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o755)).map_err(err)?;
    }
    std::fs::rename(tmp, path).map_err(err)
}

pub(super) fn command(exe: &Path, paths: &AppPaths) -> Command {
    let mut cmd = Command::new(exe);
    #[cfg(windows)]
    cmd.creation_flags(0x08000000);
    cmd.kill_on_drop(true)
        .env("XDG_DATA_HOME", paths.runtimes_dir.join("argos/data"))
        .env("XDG_CONFIG_HOME", paths.runtimes_dir.join("argos/config"))
        .env("XDG_CACHE_HOME", paths.cache_dir.join("argos"))
        .env("ARGOS_PACKAGES_DIR", folder(paths))
        .env("ARGOS_TRANSLATE_PACKAGE_DIR", folder(paths));
    cmd
}

async fn run(cmd: &mut Command) -> Result<(), String> {
    let output = cmd.output().await.map_err(err)?;
    if output.status.success() {
        return Ok(());
    }
    let msg = String::from_utf8_lossy(&output.stderr);
    let details = msg
        .lines()
        .rev()
        .take(5)
        .filter(|line| !line.contains("://"))
        .collect::<Vec<_>>()
        .join(" ");
    Err(format!("Argos setup failed ({}). {details}", output.status))
}

pub(super) fn python_in(env: &Path) -> PathBuf {
    env.join(if cfg!(windows) {
        "Scripts/python.exe"
    } else {
        "bin/python"
    })
}

fn uv_path(paths: &AppPaths) -> PathBuf {
    paths
        .runtimes_dir
        .join("argos")
        .join(if cfg!(windows) { "uv.exe" } else { "uv" })
}

async fn probe(cmd: &mut Command) -> Option<String> {
    let out = tokio::time::timeout(std::time::Duration::from_secs(10), cmd.output())
        .await
        .ok()?
        .ok()?;
    out.status
        .success()
        .then(|| String::from_utf8_lossy(&out.stdout).trim().to_owned())
}

async fn probe_uv(exe: &Path, paths: &AppPaths) -> Option<String> {
    let text = probe(command(exe, paths).arg("--version")).await?;
    let version = text.strip_prefix("uv ")?.split_whitespace().next()?;
    versions::number(version)?;
    Some(version.into())
}

pub(super) async fn inspect(paths: &AppPaths) -> (Option<String>, Option<String>) {
    let uv = uv_path(paths);
    let slot = runtime_slot(paths).await.map_or("venv", |(_, slot)| slot);
    let python = python_in(&paths.runtimes_dir.join("argos").join(slot));
    let uv_probe = async {
        if uv.is_file() {
            probe_uv(&uv, paths).await
        } else {
            None
        }
    };
    let argos_probe = async {
        if !python.is_file() {
            return None;
        }
        probe(command(&python, paths).args([
            "-I",
            "-c",
            "from importlib.metadata import version; print(version('argostranslate'))",
        ]))
        .await
        .filter(|v| versions::supported(v))
    };
    tokio::join!(uv_probe, argos_probe)
}

// The original single-line marker refers to venv. A second slot lets Windows
// finish releasing DLLs without moving a live interpreter or overwriting it.
fn parse_marker(marker: &str) -> Option<(String, &'static str)> {
    let mut lines = marker.lines();
    let version = lines.next()?.trim();
    let slot = match lines.next() {
        None | Some("venv") => "venv",
        Some("venv-b") => "venv-b",
        _ => return None,
    };
    (lines.next().is_none() && versions::supported(version)).then(|| (version.to_owned(), slot))
}

async fn runtime_slot(paths: &AppPaths) -> Option<(String, &'static str)> {
    let marker = tokio::fs::read_to_string(paths.runtimes_dir.join("argos/ready"))
        .await
        .ok()?;
    parse_marker(&marker)
}

pub(super) async fn active(paths: &AppPaths) -> Option<(String, PathBuf)> {
    let (version, slot) = runtime_slot(paths).await?;
    let python = python_in(&paths.runtimes_dir.join("argos").join(slot));
    python.is_file().then_some((version, python))
}

pub(super) async fn active_version(paths: &AppPaths) -> Option<String> {
    active(paths).await.map(|(version, _)| version)
}

async fn install_uv(
    paths: &AppPaths,
    release_info: versions::UvRelease,
    progress: &Progress<'_>,
) -> Result<(), String> {
    let (file, _) = release()?;
    let version = release_info.version;
    let dir = paths.runtimes_dir.join("argos");
    tokio::fs::create_dir_all(&dir).await.map_err(err)?;
    let url = format!("https://github.com/astral-sh/uv/releases/download/{version}/{file}");
    let bytes = download(&url, &format!("Downloading uv {version}"), progress).await?;
    let staging = dir.join(if cfg!(windows) {
        "uv-next.exe"
    } else {
        "uv-next"
    });
    let dest = staging.clone();
    progress("Verifying uv archive", 0, None);
    tokio::task::spawn_blocking(move || extract(bytes, &release_info.sha256, &dest))
        .await
        .map_err(err)??;
    if probe_uv(&staging, paths).await.as_deref() != Some(version.as_str()) {
        let _ = tokio::fs::remove_file(staging).await;
        return Err(
            "Downloaded uv did not report the expected version. Kept the current installation."
                .into(),
        );
    }
    std::fs::rename(&staging, uv_path(paths))
        .map_err(|e| format!("Could not replace private uv. {e}"))?;
    progress(&format!("Installed private uv {version}"), 0, None);
    Ok(())
}

pub async fn update_uv(paths: &AppPaths, progress: &Progress<'_>) -> Result<(), String> {
    progress("Checking the latest stable uv release", 0, None);
    let latest = versions::latest_uv().await?;
    if let Some(current) = probe_uv(&uv_path(paths), paths).await
        && versions::number(&current) >= versions::number(&latest.version)
    {
        progress(&format!("Private uv {current} is up to date"), 0, None);
        return Ok(());
    }
    install_uv(paths, latest, progress).await
}

pub async fn install(paths: &AppPaths, progress: &Progress<'_>) -> Result<(), String> {
    install_version(paths, "", progress).await
}

pub async fn install_version(
    paths: &AppPaths,
    version: &str,
    progress: &Progress<'_>,
) -> Result<(), String> {
    let version = if version.is_empty() {
        progress(
            "Checking the latest stable Argos Translate release",
            0,
            None,
        );
        versions::latest_argos().await?
    } else if versions::supported(version) {
        version.to_owned()
    } else {
        return Err("Choose a stable Argos Translate release from 1.9.0 onward.".into());
    };
    let dir = paths.runtimes_dir.join("argos");
    tokio::fs::create_dir_all(&dir).await.map_err(err)?;
    let uv = uv_path(paths);
    if !uv.is_file() {
        let (_, checksum) = release()?;
        let release_info = match versions::latest_uv().await {
            Ok(info) => info,
            Err(_) => {
                progress(
                    "uv release list unavailable. Using the verified 0.9.18 installer.",
                    0,
                    None,
                );
                versions::UvRelease {
                    version: "0.9.18".into(),
                    sha256: checksum.into(),
                }
            }
        };
        install_uv(paths, release_info, progress).await?;
    }
    let current = probe_uv(&uv, paths)
        .await
        .ok_or("Private uv is unavailable. Use Update uv and try again.")?;
    progress(
        &format!("Preparing Argos Translate {version} with uv {current}"),
        0,
        None,
    );
    let slot = match runtime_slot(paths).await {
        Some((_, "venv")) => "venv-b",
        _ => "venv",
    };
    let staging = dir.join(slot);
    let python = python_in(&staging);
    let setup = || {
        let mut cmd = command(&uv, paths);
        cmd.env("UV_PYTHON_INSTALL_DIR", dir.join("python"))
            .env("UV_CACHE_DIR", paths.cache_dir.join("argos/uv"))
            .env("UV_NO_CONFIG", "1")
            .env("UV_LINK_MODE", "copy");
        cmd
    };
    progress("Preparing private Python 3.12", 0, None);
    run(setup()
        .args(["venv", "--clear", "--managed-python", "--python", "3.12"])
        .arg(&staging))
    .await?;
    progress("Installing CTranslate2 and tokenizers", 0, None);
    run(setup()
        .args(["pip", "install", "--python"])
        .arg(&python)
        .args([
            "ctranslate2>=4.5,<5",
            "sentencepiece>=0.2,<0.3",
            "sacremoses>=0.1,<0.2",
            "packaging>=24",
        ]))
    .await?;
    // The cue worker does not need PyTorch or document sentence segmentation.
    progress(&format!("Installing Argos Translate {version}"), 0, None);
    run(setup()
        .args(["pip", "install", "--python"])
        .arg(&python)
        .args(["--no-deps", "--only-binary", ":all:"])
        .arg(format!("argostranslate=={version}")))
    .await?;
    // Argos 1.10 imports spaCy from networking.py even for local package reads.
    if versions::number(&version) == Some([1, 10, 0]) {
        progress("Installing spaCy for Argos 1.10", 0, None);
        run(setup()
            .args(["pip", "install", "--python"])
            .arg(&python)
            .arg("spacy>=3.8,<4"))
        .await?;
    }
    progress("Verifying the translation worker", 0, None);
    run(command(&python, paths).args(["-I", "-c", include_str!("argos_verify.py"), &version]))
        .await?;

    // Finish any active request before retiring the old worker. No await during
    // the swap, so cancellation cannot leave a half-activated environment.
    let mut worker = WORKER.lock().await;
    stop_worker(&mut worker).await;
    let marker = dir.join("ready.new");
    std::fs::write(&marker, format!("{version}\n{slot}")).map_err(err)?;
    std::fs::rename(&marker, dir.join("ready"))
        .map_err(|e| format!("Could not activate Argos {version}. {e}"))?;
    drop(worker);
    progress(&format!("Activated Argos Translate {version}"), 0, None);
    Ok(())
}

#[test]
fn runtime_marker_accepts_legacy_and_only_managed_slots() {
    assert_eq!(parse_marker("1.11.0"), Some(("1.11.0".into(), "venv")));
    assert_eq!(
        parse_marker("1.9.3\nvenv-b"),
        Some(("1.9.3".into(), "venv-b"))
    );
    assert!(parse_marker("1.10.0\n../other").is_none());
}

//! Private Python and Argos packages, independent of PATH and LibreTranslate.
use super::*;
use sha2::{Digest, Sha256};
use std::io::{Cursor, Read};
use tokio::process::Command;

fn release() -> Result<(&'static str, &'static str), String> {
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

pub async fn install(paths: &AppPaths, progress: &Progress<'_>) -> Result<(), String> {
    let dir = paths.runtimes_dir.join("argos");
    tokio::fs::create_dir_all(&dir).await.map_err(err)?;
    let uv = dir.join(if cfg!(windows) { "uv.exe" } else { "uv" });
    if !uv.is_file() {
        let (file, checksum) = release()?;
        let url = format!("https://github.com/astral-sh/uv/releases/download/0.9.18/{file}");
        let bytes = download(&url, "Downloading Argos installer", progress).await?;
        let dest = uv.clone();
        tokio::task::spawn_blocking(move || extract(bytes, checksum, &dest))
            .await
            .map_err(err)??;
    }
    let python = python(paths);
    let env = dir.join("venv");
    let setup = || {
        let mut cmd = command(&uv, paths);
        cmd.env("UV_PYTHON_INSTALL_DIR", dir.join("python"))
            .env("UV_CACHE_DIR", paths.cache_dir.join("argos/uv"))
            .env("UV_NO_CONFIG", "1")
            .env("UV_LINK_MODE", "copy");
        cmd
    };
    progress("Preparing private Python 3.12", 0, None);
    if !python.is_file() {
        run(setup()
            .args(["venv", "--managed-python", "--python", "3.12"])
            .arg(&env))
        .await?;
    }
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
    // The package reader and tokenizer run on existing cues. Avoid installing
    // PyTorch and spaCy for document sentence segmentation or downloading data at inference.
    progress("Verifying Argos Translate", 0, None);
    run(setup()
        .args(["pip", "install", "--python"])
        .arg(&python)
        .args(["--no-deps", "argostranslate==1.11.0"]))
    .await?;
    run(command(&python, paths).args([
        "-I",
        "-c",
        "from argostranslate.package import Package; import ctranslate2, sentencepiece, sacremoses",
    ]))
    .await?;
    tokio::fs::write(dir.join("ready"), "1.11.0")
        .await
        .map_err(err)
}

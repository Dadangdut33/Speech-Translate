//! Combine a Sherpa speech decoder with a separately selected Microsoft ORT library.
//! Never change the app's DLL search path or replace files in either runtime pack.
use super::{AsrError, Command, Path, Provider};
use st_core::RuntimeResolutionMode;
use st_models::sherpa::DECODERS;

pub(super) async fn command(
    root: &Path,
    mode: RuntimeResolutionMode,
    provider: Provider,
    library: &Path,
    scratch: &Path,
) -> Result<Command, AsrError> {
    let decoder = decoder(root, mode)?;
    let library = std::path::absolute(library)?;
    let directory = library
        .parent()
        .ok_or_else(|| AsrError::Inference("Missing ONNX library folder.".into()))?;
    let decoder = std::path::absolute(decoder)?;
    let gpu = provider == Provider::SharedGpu;
    let mut cmd = prepare(&decoder, &library, directory, scratch, gpu).await?;
    search_path(&mut cmd, directory)?;
    Ok(cmd)
}

pub(super) fn decoder(root: &Path, mode: RuntimeResolutionMode) -> Result<String, AsrError> {
    DECODERS.iter().find_map(|&pack| {
        st_models::verify_runtime_pack(pack, root, mode, false, false).primary_file
    }).ok_or_else(|| AsrError::Inference(
        "Install Sherpa ONNX (CPU) for speech decoding in Settings → STT / ASR → ONNX. The selected ONNX Runtime runs inference.".into()
    ))
}

pub(super) fn search_path(cmd: &mut Command, directory: &Path) -> Result<(), AsrError> {
    let search = if cfg!(windows) {
        "PATH"
    } else if cfg!(target_os = "macos") {
        "DYLD_LIBRARY_PATH"
    } else {
        "LD_LIBRARY_PATH"
    };
    let old = std::env::var_os(search);
    let paths =
        std::iter::once(directory.to_owned()).chain(old.iter().flat_map(std::env::split_paths));
    cmd.env(
        search,
        std::env::join_paths(paths).map_err(|e| AsrError::Inference(e.to_string()))?,
    );
    Ok(())
}

#[cfg(windows)]
async fn prepare(
    decoder: &Path,
    library: &Path,
    directory: &Path,
    scratch: &Path,
    gpu: bool,
) -> Result<Command, AsrError> {
    // Windows searches the executable directory and System32 before PATH.
    // Keep the decoder and the chosen ORT provider DLLs together. The large
    // CUDA dependencies stay in their original directory on the child's PATH.
    async fn link(src: &Path, dest: &Path) -> Result<(), AsrError> {
        if tokio::fs::hard_link(src, dest).await.is_err() {
            tokio::fs::copy(src, dest).await.map_err(|e| {
                AsrError::Inference(format!(
                    "Could not prepare {} for speech recognition. {e}",
                    src.display()
                ))
            })?;
        }
        Ok(())
    }
    let exe = scratch.join("sherpa-onnx-offline.exe");
    link(decoder, &exe).await?;
    link(library, &scratch.join("onnxruntime.dll")).await?;
    if gpu {
        for file in [
            "onnxruntime_providers_shared.dll",
            "onnxruntime_providers_cuda.dll",
        ] {
            link(&directory.join(file), &scratch.join(file)).await?;
        }
    }
    Ok(Command::new(exe))
}

#[cfg(not(windows))]
async fn prepare(
    decoder: &Path,
    library: &Path,
    directory: &Path,
    _scratch: &Path,
    gpu: bool,
) -> Result<Command, AsrError> {
    if gpu && !directory.join("libonnxruntime_providers_cuda.so").is_file() {
        return Err(AsrError::Inference(
            "Missing CUDA provider. Repair ONNX Runtime (GPU).".into(),
        ));
    }
    let mut cmd = Command::new(decoder);
    // Resolve the chosen library before Sherpa's own rpath. The loader also
    // needs the directory for sibling provider libraries and CUDA dependencies.
    #[cfg(target_os = "macos")]
    cmd.env("DYLD_INSERT_LIBRARIES", library);
    #[cfg(not(target_os = "macos"))]
    {
        // LD_PRELOAD splits on spaces. Use a local alias for paths containing
        // separators so a user's installation path can never turn into a list.
        let alias = _scratch.join("selected-ort.so");
        std::os::unix::fs::symlink(library, &alias)?;
        cmd.env("LD_PRELOAD", "./selected-ort.so");
    }
    Ok(cmd)
}

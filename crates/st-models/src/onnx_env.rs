//! Keep one ONNX environment alive across ASR, translation and TTS sessions.
use crate::runtimes::onnx_cuda;
use ort::environment::Environment;
use std::{
    path::{Path, PathBuf},
    sync::Mutex,
};

static ENV: Mutex<Option<(PathBuf, Environment)>> = Mutex::new(None);
static CUDA_LIBS: Mutex<Option<PathBuf>> = Mutex::new(None);

/// Load private dependencies from absolute paths before ORT tries to resolve CUDA.
pub fn onnx_gpu_environment(library: &Path) -> Result<Environment, String> {
    if onnx_cuda::SUPPORTED {
        let folder = library.parent().ok_or("Invalid ONNX Runtime location.")?;
        if !folder.join(onnx_cuda::PROVIDER).is_file() {
            return Err("CUDA provider missing. Install or repair ONNX Runtime (GPU) in Settings → Translation → Offline NMT.".into());
        }
        let mut loaded = CUDA_LIBS
            .lock()
            .map_err(|_| "Failed to initialize CUDA libraries.")?;
        if let Some(dir) = loaded.as_ref()
            && dir != folder
        {
            return Err("The GPU runtime location changed. Restart Speech Translate to load the new runtime.".into());
        }
        if loaded.is_none() {
            if let Some(file) = onnx_cuda::missing(library) {
                // Imported/system installations may intentionally use system CUDA.
                if onnx_cuda::managed_library(library) {
                    return Err(format!(
                        "Missing {file}. Repair ONNX Runtime (GPU) in Settings → Translation → Offline NMT to install NVIDIA libraries."
                    ));
                }
            } else {
                for name in onnx_cuda::PACKAGES.iter().flat_map(|p| p.libraries.iter()) {
                    ort::util::preload_dylib(folder.join(name)).map_err(|e| {
                        format!("Could not load {name} from {}. Repair ONNX Runtime (GPU) and check the NVIDIA driver. {e}",folder.display())
                    })?;
                }
                *loaded = Some(folder.to_owned());
            }
        }
    }
    let env = onnx_environment(library)?;
    if ENV
        .lock()
        .map_err(|_| "ONNX initialization failed")?
        .as_ref()
        .is_some_and(|(path, _)| path != library)
    {
        return Err("A different ONNX runtime is already loaded. Restart Speech Translate to enable the GPU runtime.".into());
    }
    Ok(env)
}

pub fn onnx_environment(library: &Path) -> Result<Environment, String> {
    let mut guard = ENV.lock().map_err(|_| "ONNX initialization failed")?;
    if let Some((_, env)) = &*guard {
        return Ok(env.clone());
    }
    let env = ort::init_from(library)
        .map_err(|e| format!("Cannot load ONNX Runtime at {}: {e}", library.display()))?
        .with_name("speech-translate")
        .build()
        .map_err(|e| format!("Cannot start ONNX Runtime: {e}"))?;
    tracing::info!(path = %library.display(), "Initialized ONNX Runtime");
    *guard = Some((library.to_owned(), env.clone()));
    Ok(env)
}

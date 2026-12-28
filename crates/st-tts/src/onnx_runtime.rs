//! Dynamic ONNX Runtime (`ort`) loader and session cache shared by local ONNX TTS engines
//! (Kokoro-ONNX and Piper-TTS). Loads the app-managed `onnxruntime` shared library at runtime.
use crate::TtsError;
use ort::environment::Environment;
use ort::ep;
use ort::session::Session;
use parking_lot::Mutex;
use std::path::{Path, PathBuf};

struct CachedSession {
    model_path: PathBuf,
    prefer_gpu: bool,
    session: Session,
}

static ORT_ENV: Mutex<Option<(PathBuf, Environment)>> = Mutex::new(None);
static TTS_SESSION: Mutex<Option<CachedSession>> = Mutex::new(None);

/// Ensure ONNX Runtime is dynamically initialized from `dylib_path` and kept alive for the process.
pub fn ensure_ort_initialized(dylib_path: &Path) -> Result<Environment, TtsError> {
    if !dylib_path.is_file() {
        return Err(TtsError::Synthesis(format!(
            "ONNX Runtime library not found at {}. Install ONNX Runtime in Settings -> TTS / S2S.",
            dylib_path.display()
        )));
    }
    let mut env_guard = ORT_ENV.lock();
    if let Some((_, env)) = env_guard.as_ref() {
        return Ok(env.clone());
    }
    let env = ort::init_from(dylib_path)
        .map_err(|e| {
            TtsError::Synthesis(format!(
                "Failed to load ONNX Runtime from {}: {e}",
                dylib_path.display()
            ))
        })?
        .with_name("speech-translate-tts")
        .build()
        .map_err(|e| TtsError::Synthesis(format!("Failed to initialize ONNX Runtime: {e}")))?;
    tracing::info!(
        path = %dylib_path.display(),
        "Initialized ONNX Runtime for local TTS"
    );
    *env_guard = Some((dylib_path.to_path_buf(), env.clone()));
    Ok(env)
}

/// Clear any cached ONNX TTS session (e.g. when switching runtimes or unloading models).
pub fn clear_cached_session() {
    *TTS_SESSION.lock() = None;
}

/// Execute `f` with a cached `ort::session::Session` loaded from `model_path`.
pub fn with_cached_session<F, R>(
    dylib_path: &Path,
    model_path: &Path,
    prefer_gpu: bool,
    f: F,
) -> Result<R, TtsError>
where
    F: FnOnce(&mut Session) -> Result<R, TtsError>,
{
    let env = ensure_ort_initialized(dylib_path)?;
    if !model_path.is_file() {
        return Err(TtsError::ModelNotInstalled(
            model_path.display().to_string(),
        ));
    }

    let mut guard = TTS_SESSION.lock();
    let needs_reload = match guard.as_ref() {
        Some(cached) => cached.model_path != model_path || cached.prefer_gpu != prefer_gpu,
        None => true,
    };

    if needs_reload {
        *guard = None;
        let session = build_session(&env, model_path, prefer_gpu)?;
        *guard = Some(CachedSession {
            model_path: model_path.to_path_buf(),
            prefer_gpu,
            session,
        });
    }

    let cached = guard
        .as_mut()
        .ok_or_else(|| TtsError::Synthesis("ONNX TTS session unavailable".into()))?;
    f(&mut cached.session)
}

fn build_session(
    env: &Environment,
    model_path: &Path,
    prefer_gpu: bool,
) -> Result<Session, TtsError> {
    if prefer_gpu {
        let gpu_attempt: Result<Session, String> = (|| {
            let builder = Session::builder(env).map_err(|e| e.to_string())?;
            #[cfg(target_os = "macos")]
            let mut builder = builder
                .with_execution_providers([
                    ep::CoreML::default().build(),
                    ep::CPU::default().build(),
                ])
                .map_err(|e| e.to_string())?;
            #[cfg(not(target_os = "macos"))]
            let mut builder = builder
                .with_execution_providers([ep::CUDA::default().build(), ep::CPU::default().build()])
                .map_err(|e| e.to_string())?;
            builder
                .commit_from_file(model_path)
                .map_err(|e| e.to_string())
        })();
        match gpu_attempt {
            Ok(session) => return Ok(session),
            Err(err) => {
                tracing::warn!(
                    model = %model_path.display(),
                    %err,
                    "GPU execution provider unavailable for ONNX TTS; falling back to CPU"
                );
            }
        }
    }

    Session::builder(env)
        .map_err(|e| TtsError::Synthesis(format!("ONNX session builder failed: {e}")))?
        .with_execution_providers([ep::CPU::default().build()])
        .map_err(|e| TtsError::Synthesis(format!("ONNX CPU provider setup failed: {e}")))?
        .commit_from_file(model_path)
        .map_err(|e| {
            TtsError::Synthesis(format!(
                "Failed to load ONNX model {}: {e}",
                model_path.display()
            ))
        })
}

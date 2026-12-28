//! ort permits one environment per process. Keep it alive across ASR and TTS
//! sessions, including when the last model has been unloaded.
use ort::environment::Environment;
use std::{path::Path, sync::Mutex};

static ENV: Mutex<Option<Environment>> = Mutex::new(None);

pub fn onnx_environment(library: &Path) -> Result<Environment, String> {
    let mut guard = ENV.lock().map_err(|_| "ONNX initialization failed")?;
    if let Some(env) = &*guard {
        return Ok(env.clone());
    }
    let env = ort::init_from(library)
        .map_err(|e| format!("Cannot load ONNX Runtime at {}: {e}", library.display()))?
        .with_name("speech-translate")
        .build()
        .map_err(|e| format!("Cannot start ONNX Runtime: {e}"))?;
    tracing::info!(path = %library.display(), "Initialized ONNX Runtime");
    *guard = Some(env.clone());
    Ok(env)
}

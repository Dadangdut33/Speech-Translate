//! Optional per-recording CPU sessions. Never load a model on the UI thread.
mod alignment;
mod silero;
mod turns;

use alignment::Aligner;
use ort::{environment::Environment, session::Session};
use st_audio::vad::VoiceDetector;
use st_core::{RuntimeResolutionMode, Segment, profile::AsrHelpers};
use st_models::ModelRegistry;
use std::path::{Path, PathBuf};

pub const SILERO: &str = "silero-vad-v5";
pub const MMS: &str = "mms-align-multilingual";
pub const WAV2VEC: &str = "wav2vec2-align-en";
pub const PYANNOTE: &str = "pyannote-diarize-v3";

#[derive(Default)]
pub struct SpeechHelpers {
    pub detectors: [Option<VoiceDetector>; 2],
    aligner: Option<Aligner>,
    multilingual: Option<Aligner>,
    segmentation: Option<Session>,
    pub warnings: Vec<String>,
}

fn session(env: &Environment, model: &Path) -> Result<Session, String> {
    Session::builder(env)
        .map_err(|e| e.to_string())?
        .with_intra_threads(1)
        .map_err(|e| e.to_string())?
        .commit_from_file(model)
        .map_err(|e| e.to_string())
}

pub fn has_helper_model(registry: &ModelRegistry, id: &str) -> bool {
    path(registry, id).is_ok()
}

fn path(registry: &ModelRegistry, id: &str) -> Result<PathBuf, String> {
    registry
        .spec(id)
        .and_then(|s| registry.primary_file_for(s))
        .filter(|p| p.is_file())
        .ok_or_else(|| format!("Download {id} in Models & Weights"))
}

impl SpeechHelpers {
    pub fn load(
        registry: &ModelRegistry,
        options: AsrHelpers,
        runtimes: &Path,
        mode: RuntimeResolutionMode,
        split_inputs: bool,
    ) -> Self {
        let mut this = Self::default();
        if options == AsrHelpers::default() {
            return this;
        }
        let env = st_models::find_managed_onnx_dylib(runtimes, mode, false)
            .ok_or_else(|| "Install ONNX Runtime for speech helpers".to_string())
            .and_then(|(lib, _)| st_models::onnx_environment(&lib));
        let env = match env {
            Ok(env) => env,
            Err(e) => {
                this.warn("ONNX", e);
                return this;
            }
        };
        if options.silero {
            for i in 0..if split_inputs { 2 } else { 1 } {
                match path(registry, SILERO).and_then(|p| session(&env, &p)) {
                    Ok(s) => this.detectors[i] = Some(silero::detector(s)),
                    Err(e) => {
                        this.warn("Silero", e);
                        break;
                    }
                }
            }
        }
        if options.wav2vec2 {
            match path(registry, WAV2VEC).and_then(|p| Aligner::load(&env, &p, false)) {
                Ok(a) => this.aligner = Some(a),
                Err(e) => this.warn("Wav2Vec2", e),
            }
        }
        if options.mms {
            match path(registry, MMS).and_then(|p| Aligner::load(&env, &p, true)) {
                Ok(a) => this.multilingual = Some(a),
                Err(e) => this.warn("MMS", e),
            }
        }
        if options.pyannote {
            match path(registry, PYANNOTE).and_then(|p| session(&env, &p)) {
                Ok(s) => this.segmentation = Some(s),
                Err(e) => this.warn("Pyannote", e),
            }
        }
        this
    }

    fn warn(&mut self, model: &str, error: String) {
        let msg = format!("{model} unavailable. Using built-in processing. {error}");
        tracing::warn!("{msg}");
        self.warnings.push(msg);
    }

    /// Speaker slots are local to a Pyannote window. Only transfer turn
    /// boundaries to the existing cross-window acoustic clusterer.
    pub fn split_turns(&mut self, start_ms: u64, pcm: Vec<f32>) -> Vec<(u64, Vec<f32>)> {
        let Some(session) = self.segmentation.as_mut() else {
            return vec![(start_ms, pcm)];
        };
        match turns::boundaries(session, &pcm) {
            Ok(cuts) => turns::split(start_ms, pcm, cuts),
            Err(e) => {
                self.segmentation = None;
                self.warn("Pyannote", e);
                vec![(start_ms, pcm)]
            }
        }
    }

    pub fn align(
        &mut self,
        segments: &mut [Segment],
        pcm: &[f32],
        offset: u64,
        language: &str,
        translated: bool,
    ) {
        if translated {
            return;
        }
        for segment in segments {
            if alignment::english(language)
                && let Some(aligner) = &mut self.aligner
            {
                match aligner.align(segment, pcm, offset, language) {
                    Ok(true) => continue,
                    Ok(false) => (),
                    Err(e) => {
                        self.aligner = None;
                        self.warn("Wav2Vec2", e);
                    }
                }
            }
            if let Some(aligner) = &mut self.multilingual
                && let Err(e) = aligner.align(segment, pcm, offset, language)
            {
                self.multilingual = None;
                self.warn("MMS", e);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_runtime_preserves_audio_text_and_timing() {
        let dir = std::env::temp_dir().join(uuid::Uuid::new_v4().to_string());
        let registry = ModelRegistry::load(dir.join("empty.json"), dir.clone());
        let load = |options| {
            SpeechHelpers::load(
                &registry,
                options,
                &dir,
                RuntimeResolutionMode::AppOnly,
                false,
            )
        };
        assert!(load(AsrHelpers::default()).warnings.is_empty());
        let mut h = load(AsrHelpers {
            silero: true,
            wav2vec2: true,
            mms: true,
            pyannote: true,
        });
        assert_eq!(h.warnings.len(), 1);
        assert!(h.detectors[0].is_none());
        let audio = vec![0.25; 16000];
        assert_eq!(
            h.split_turns(100, audio.clone()),
            vec![(100, audio.clone())]
        );
        let original = Segment::new(100, 1100, "testing");
        let mut segments = [original.clone()];
        h.align(&mut segments, &audio, 100, "en", false);
        assert_eq!(segments[0], original);
    }
}

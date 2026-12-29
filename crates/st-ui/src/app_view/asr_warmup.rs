//! Prepare the selected ASR profile at capture start and after live profile changes.
//! Persistent workers stay loaded. File-based CLIs can only reuse caches.
use super::*;
use st_core::{
    ComputeDevice, ModelInferenceParams, ModelRuntime, ModelSpec, RuntimeResolutionMode, RustEngine,
};
use std::path::PathBuf;
use tokio::sync::watch;

#[derive(Clone, PartialEq)]
struct Plan {
    profile: String,
    runtime: String,
    spec: ModelSpec,
    model: PathBuf,
    params: ModelInferenceParams,
    root: PathBuf,
    mode: RuntimeResolutionMode,
    idle: Option<Duration>,
    language: String,
}

impl Plan {
    fn new(s: &AppState) -> Option<Self> {
        if !s.config.enable_model_warming {
            return None;
        }
        let profile = s.profiles.active_asr()?;
        let spec = s.registry.spec(&profile.model_id)?;
        let model = match &spec.runtime {
            ModelRuntime::WhisperCpp if !st_asr::WHISPER_CPP_ENABLED => {
                s.registry.primary_file_for(spec)?
            }
            runtime
                if runtime.is_onnx_asr()
                    || matches!(
                        runtime,
                        ModelRuntime::RustAsr(RustEngine::Kyutai | RustEngine::Trit)
                    ) =>
            {
                match &spec.source {
                    ModelSource::LocalPath { path } => PathBuf::from(path),
                    _ => s.registry.model_dir_for(spec),
                }
            }
            _ => return None,
        };
        let trit = spec.runtime == ModelRuntime::RustAsr(RustEngine::Trit);
        if trit
            && profile
                .params
                .runtime_args
                .split_whitespace()
                .any(|a| a == "--no-cache")
        {
            return None;
        }
        Some(Self {
            profile: profile.id.clone(),
            runtime: profile.runtime_pack_id.clone(),
            spec: spec.clone(),
            model,
            params: profile.params.clone(),
            root: s.paths.runtimes_dir.clone(),
            mode: s.config.runtime_resolution_mode,
            idle: s.config.performance.asr_idle_timeout(),
            language: if trit || spec.runtime.is_onnx_asr() {
                resolve_language_key(
                    &s.config.language_key_overrides,
                    profile.backend.short_tag(),
                    &s.profiles.active_translator_profile_id,
                    &s.config.source_language,
                )
            } else {
                String::new()
            },
        })
    }

    fn stage(&self) -> &'static str {
        match self.spec.runtime {
            ModelRuntime::WhisperCpp => "Warming up Whisper model…",
            ModelRuntime::RustAsr(RustEngine::Kyutai) => "Warming up Kyutai model…",
            ModelRuntime::RustAsr(RustEngine::Trit) => "Preparing Trit weight cache…",
            _ => "Warming up ONNX recognizer…",
        }
    }

    async fn run(&self) -> Result<String, st_asr::AsrError> {
        match self.spec.runtime {
            ModelRuntime::WhisperCpp => {
                let dev = st_asr::warm_whisper_server(
                    &self.model,
                    &self.root,
                    self.mode,
                    self.params.device != ComputeDevice::Cpu,
                    &self.params,
                )
                .await?;
                if dev == "whisper-cli" {
                    Ok("Whisper CLI · Per segment".into())
                } else {
                    Ok(format!("Whisper warm ({dev})"))
                }
            }
            ModelRuntime::RustAsr(RustEngine::Kyutai) => {
                let dev = st_asr::warm_kyutai_worker(
                    &self.model,
                    &self.root,
                    self.params.device.clone(),
                    self.idle,
                )
                .await?;
                Ok(format!("Kyutai warm ({dev})"))
            }
            _ => {
                let req = AsrRequest {
                    source_language: self.language.clone(),
                    time_offset_ms: 0,
                    translate_to_english: false,
                    params: self.params.clone(),
                    runtime_dir: Some(self.root.clone()),
                    runtime_mode: self.mode,
                    idle_timeout: self.idle,
                };
                if self.spec.runtime.is_onnx_asr() {
                    st_asr::onnx::warm(&self.spec, &self.model, &req).await
                } else {
                    st_asr::prime_trit_cache(&self.model, &req).await?;
                    Ok("Trit cache prepared".into())
                }
            }
        }
    }
}

pub(super) struct CaptureWarmup {
    plan: Option<Plan>,
    changes: watch::Receiver<()>,
}

impl CaptureWarmup {
    pub(super) fn new(s: &AppState) -> Self {
        Self {
            plan: Plan::new(s),
            changes: s.capture_settings.subscribe(),
        }
    }

    pub(super) fn stage(&self) -> Option<&'static str> {
        self.plan.as_ref().map(Plan::stage)
    }

    fn changed(&mut self, s: &AppState) -> bool {
        let next = Plan::new(s);
        if self.plan == next {
            return false;
        }
        self.plan = next;
        true
    }

    pub(super) async fn prepare(
        &mut self,
        state: &Arc<Mutex<AppState>>,
        cancel: &CancellationToken,
    ) -> Option<String> {
        // Unrelated settings saves must not restart a large model load.
        'latest: loop {
            let Some(plan) = self.plan.clone() else {
                return None;
            };
            if cancel.is_cancelled() {
                return None;
            }
            {
                let mut s = state.lock();
                if !s.is_paused {
                    s.live_stage = Some(plan.stage().into());
                    s.notify_ui();
                }
            }
            let job = tokio::time::timeout(Duration::from_secs(120), plan.run());
            tokio::pin!(job);
            let result = loop {
                tokio::select! {
                    biased;
                    _ = cancel.cancelled() => return None,
                    Ok(()) = self.changes.changed() => {
                        let mut s = state.lock();
                        if self.changed(&s) {
                            if self.plan.is_none() && s.live_stage.as_deref() == Some(plan.stage()) {
                                s.live_stage = Some("Listening…".into());
                                s.notify_ui();
                            }
                            continue 'latest;
                        }
                    },
                    result = &mut job => break result,
                }
            };
            let mut s = state.lock();
            if cancel.is_cancelled() {
                return None;
            }
            let (level, note) = match result {
                Ok(Ok(msg)) => ("INFO", msg),
                Ok(Err(e)) => ("WARN", format!("Warm-up failed. {e}")),
                Err(_) => ("WARN", "Warm-up timed out after 120 seconds.".into()),
            };
            s.push_log(
                level,
                "st_asr::warmup",
                format!("{} · {} · {note}", plan.spec.id, plan.runtime),
            );
            return (level == "INFO").then(|| format!("Listening · {note}"));
        }
    }

    /// A profile switch must not stop the capture loop draining audio.
    pub(super) async fn follow(mut self, state: Arc<Mutex<AppState>>, cancel: CancellationToken) {
        loop {
            tokio::select! {
                _ = cancel.cancelled() => return,
                changed = self.changes.changed() => if changed.is_err() {return;},
            }
            if !self.changed(&state.lock()) {
                continue;
            }
            let stage = self.prepare(&state, &cancel).await;
            let mut s = state.lock();
            if !cancel.is_cancelled() && !s.is_paused && s.live_stage.as_deref() == self.stage() {
                s.live_stage = Some(stage.unwrap_or_else(|| "Listening…".into()));
                s.notify_ui();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use st_core::AsrBackendTab;

    #[tokio::test]
    async fn capture_tracks_switches_and_ignores_unrelated_settings() {
        let dir = std::env::temp_dir().join(uuid::Uuid::new_v4().to_string());
        let state = AppState::init_in_dir(tokio::runtime::Handle::current(), Some(dir.clone()));
        {
            let mut s = state.lock();
            s.is_recording = true;
            for (backend, model) in [
                (AsrBackendTab::WhisperCpp, "whisper-small-q5_1"),
                (AsrBackendTab::Trit, "trit-parakeet"),
                (AsrBackendTab::Kyutai, "kyutai-1b"),
                (AsrBackendTab::OnnxLocal, "onnx-parakeet-tdt-0.6b-v3-int8"),
            ] {
                s.profiles.add_asr_profile(
                    serde_json::from_value(serde_json::json!({
                        "id":model,"name":model,"backend":backend,"model_id":model
                    }))
                    .unwrap(),
                );
            }
            s.profiles.set_active_asr("whisper-small-q5_1").unwrap();
            let mut warm = CaptureWarmup::new(&s);
            assert_eq!(warm.stage().is_some(), !st_asr::WHISPER_CPP_ENABLED);
            for (model, stage) in [
                ("trit-parakeet", "Trit"),
                ("kyutai-1b", "Kyutai"),
                ("onnx-parakeet-tdt-0.6b-v3-int8", "ONNX"),
            ] {
                s.profiles.set_active_asr(model).unwrap();
                s.save_all();
                assert!(warm.changes.has_changed().unwrap());
                warm.changes.borrow_and_update();
                assert!(warm.changed(&s));
                assert!(warm.stage().unwrap().contains(stage));
                s.config.enable_translate = !s.config.enable_translate;
                assert!(!warm.changed(&s));
            }
            let p = s.profiles.active_asr_mut().unwrap();
            st_models::sherpa::Provider::SharedCpu.select(&mut p.params);
            p.runtime_pack_id = "onnx-cpu".into();
            assert!(warm.changed(&s));
            s.config.enable_model_warming = false;
            assert!(warm.changed(&s));
            assert!(warm.stage().is_none());
            s.config.enable_model_warming = true;
            s.profiles.set_active_asr("trit-parakeet").unwrap();
            s.profiles.active_asr_mut().unwrap().params.runtime_args = "--no-cache".into();
            assert!(Plan::new(&s).is_none());
        }
        drop(state);
        let _ = std::fs::remove_dir_all(dir);
    }
}

use super::AppState;
use st_core::{AsrBackendTab, TranslatorTab};
use st_translate::FREE_WEB_PROVIDERS;

impl AppState {
    pub fn cpu_only_pack(&self, engine: st_core::RustEngine) -> bool {
        engine == st_core::RustEngine::Qwen
            || (engine == st_core::RustEngine::Kyutai && !self.kyutai.gpu_ready)
    }

    pub fn onnx_asr_ready(&self, params: &st_core::ModelInferenceParams) -> bool {
        self.onnx_provider_ready(st_models::sherpa::Provider::selected(params))
    }

    pub(crate) fn sherpa_decoder_ready(&self) -> bool {
        st_models::sherpa::DECODERS.iter().any(|pack| {
            self.runtime_packs
                .iter()
                .any(|p| p.id == pack.as_str() && p.ready)
        })
    }

    fn onnx_provider_ready(&self, provider: st_models::sherpa::Provider) -> bool {
        (!provider.shared() || self.sherpa_decoder_ready())
            && self
                .runtime_packs
                .iter()
                .any(|p| p.id == provider.pack().as_str() && p.ready)
    }

    pub fn asr_profile_runtime_options(
        &self,
        tab: AsrBackendTab,
    ) -> Vec<(String, String, st_core::ComputeDevice, bool)> {
        let mut out = Vec::new();
        match tab {
            AsrBackendTab::WhisperCpp => {
                for p in self.runtime_packs.iter().filter(|p| p.backend == "whisper") {
                    let dev = if p.id == "whisper-cpu" {
                        st_core::ComputeDevice::Cpu
                    } else {
                        st_core::ComputeDevice::Gpu
                    };
                    let ready = st_asr::WHISPER_CPP_ENABLED || p.ready;
                    out.push((p.id.clone(), p.name.clone(), dev, ready));
                }
            }
            AsrBackendTab::OnnxLocal => {
                for &prov in st_models::sherpa::Provider::available() {
                    let pack = prov.pack();
                    let ready = self.onnx_provider_ready(prov);
                    let dev = if prov.cpu() {
                        st_core::ComputeDevice::Cpu
                    } else {
                        st_core::ComputeDevice::Gpu
                    };
                    out.push((
                        pack.as_str().to_string(),
                        if prov.shared() {
                            prov.label().to_owned()
                        } else {
                            format!("Sherpa ONNX · {}", prov.label())
                        },
                        dev,
                        ready,
                    ));
                }
            }
            AsrBackendTab::Trit => {
                let ready = self.rust_runtimes.contains_key(&st_core::RustEngine::Trit);
                out.push((
                    "trit".into(),
                    "Trit runtime (CPU / GPU)".into(),
                    st_core::ComputeDevice::Cpu,
                    ready,
                ));
            }
            AsrBackendTab::Kyutai => {
                let cpu = self
                    .rust_runtimes
                    .contains_key(&st_core::RustEngine::Kyutai);
                let gpu = self.kyutai.gpu_ready || (st_models::kyutai::METAL_PLATFORM && cpu);
                out.push((
                    "kyutai-cpu".into(),
                    "Kyutai Worker · CPU".into(),
                    st_core::ComputeDevice::Cpu,
                    cpu,
                ));
                out.push((
                    "kyutai-cuda".into(),
                    if st_models::kyutai::METAL_PLATFORM {
                        "Kyutai GPU · Apple Metal".into()
                    } else {
                        "Kyutai GPU Addon · CUDA 12".into()
                    },
                    st_core::ComputeDevice::Gpu,
                    gpu,
                ));
            }
            AsrBackendTab::Qwen => {
                let ready = self.rust_runtimes.contains_key(&st_core::RustEngine::Qwen);
                out.push((
                    "qwen-asr".into(),
                    "Qwen3-ASR · CPU".into(),
                    st_core::ComputeDevice::Cpu,
                    ready,
                ));
            }
            AsrBackendTab::CloudOpenAi => {
                out.push((
                    "cloud-api".into(),
                    "Cloud / OpenAI-compatible API".into(),
                    st_core::ComputeDevice::Auto,
                    true,
                ));
            }
        }
        out
    }

    pub fn tts_profile_runtime_options(
        &self,
        tab: st_core::TtsBackendTab,
    ) -> Vec<(String, String, st_core::ComputeDevice, bool)> {
        match tab {
            st_core::TtsBackendTab::System => vec![(
                "system-os".into(),
                "OS Speech Synthesis · CPU".into(),
                st_core::ComputeDevice::Cpu,
                true,
            )],
            st_core::TtsBackendTab::Pocket => {
                let ready = self
                    .runtime_packs
                    .iter()
                    .any(|p| p.id == "pocket-tts" && p.ready);
                vec![(
                    "pocket-tts".into(),
                    "Pocket TTS Runtime · CPU".into(),
                    st_core::ComputeDevice::Cpu,
                    ready,
                )]
            }
            st_core::TtsBackendTab::Kokoro | st_core::TtsBackendTab::Piper => {
                let cpu_ok = self
                    .runtime_packs
                    .iter()
                    .any(|p| p.id == "onnx-cpu" && p.ready);
                let gpu_ok = self
                    .runtime_packs
                    .iter()
                    .any(|p| p.id == "onnx-gpu" && p.ready);
                vec![
                    (
                        "onnx-cpu".into(),
                        "ONNX Runtime · CPU".into(),
                        st_core::ComputeDevice::Cpu,
                        cpu_ok,
                    ),
                    (
                        "onnx-gpu".into(),
                        "ONNX Runtime · GPU".into(),
                        st_core::ComputeDevice::Gpu,
                        gpu_ok,
                    ),
                ]
            }
            st_core::TtsBackendTab::Cloud => vec![(
                "cloud-api".into(),
                "Cloud TTS API (remote)".into(),
                st_core::ComputeDevice::Auto,
                true,
            )],
        }
    }

    pub fn asr_profile_runtime_ready(&self, p: &st_core::AsrEngineProfile) -> bool {
        if p.backend == AsrBackendTab::CloudOpenAi {
            return true;
        }
        let rt_id = p.runtime_pack_id.trim();
        if rt_id.is_empty() {
            return false;
        }
        match p.backend {
            AsrBackendTab::WhisperCpp => {
                st_asr::WHISPER_CPP_ENABLED
                    || self
                        .runtime_packs
                        .iter()
                        .any(|pk| pk.id == rt_id && pk.ready)
            }
            AsrBackendTab::OnnxLocal => {
                self.runtime_packs
                    .iter()
                    .any(|pk| pk.id == rt_id && pk.ready)
                    && self.onnx_asr_ready(&p.params)
            }
            AsrBackendTab::Trit => self.rust_runtimes.contains_key(&st_core::RustEngine::Trit),
            AsrBackendTab::Qwen => self.rust_runtimes.contains_key(&st_core::RustEngine::Qwen),
            AsrBackendTab::Kyutai => {
                let cpu = self
                    .rust_runtimes
                    .contains_key(&st_core::RustEngine::Kyutai);
                if rt_id == "kyutai-cuda" {
                    self.kyutai.gpu_ready || (st_models::kyutai::METAL_PLATFORM && cpu)
                } else {
                    cpu
                }
            }
            AsrBackendTab::CloudOpenAi => true,
        }
    }

    pub(crate) fn validate_asr_options(
        &self,
        profile: &st_core::AsrEngineProfile,
        raw: &str,
    ) -> Result<(), String> {
        if raw.is_empty() {
            return Ok(());
        }
        let runtime = self.registry.spec(&profile.model_id).map(|s| &s.runtime);
        st_asr::arguments::validate(profile.backend, runtime, raw)
    }

    /// Returns only ASR profiles that are actually usable in the main ComboBox:
    /// local models MUST be downloaded on disk before appearing; cloud API profiles appear when configured.
    pub fn ready_asr_profiles(&self) -> Vec<st_core::AsrEngineProfile> {
        self.profiles
            .asr_profiles
            .iter()
            .filter(|p| {
                if self
                    .validate_asr_options(p, &p.params.runtime_args)
                    .is_err()
                {
                    return false;
                }
                if p.backend == AsrBackendTab::CloudOpenAi {
                    p.verified && !p.base_url.trim().is_empty() && !p.remote_model.trim().is_empty()
                } else if !self.asr_profile_runtime_ready(p) {
                    false
                } else if let Some(m) = self.registry.get(&p.model_id) {
                    m.state.is_ready()
                        && m.spec.kind == st_core::ModelKind::Asr
                        && match m.spec.runtime {
                            ref runtime if runtime.is_onnx_asr() => {
                                p.backend == AsrBackendTab::OnnxLocal
                                    && self.onnx_asr_ready(&p.params)
                            }
                            st_core::ModelRuntime::RustAsr(engine) => {
                                p.backend.engine() == Some(engine)
                                    && self.rust_runtimes.contains_key(&engine)
                                    && (matches!(
                                        p.params.device,
                                        st_core::ComputeDevice::Cpu | st_core::ComputeDevice::Auto
                                    ) || !self.cpu_only_pack(engine))
                            }
                            st_core::ModelRuntime::WhisperCpp => {
                                p.backend == AsrBackendTab::WhisperCpp
                            }
                            _ => false,
                        }
                } else {
                    false
                }
            })
            .cloned()
            .collect()
    }

    /// Returns ALL 39 built-in Web Translators PLUS all user-configured API/Offline Translator profiles
    /// for the main Translator ComboBox and Settings Translator Tester.
    pub fn translator_combobox_entries(&self) -> Vec<(String, String)> {
        let mut out = Vec::new();
        // 1. All 39 built-in free web translators (hardcoded engines, no fake profiles)
        for prov in FREE_WEB_PROVIDERS {
            out.push((
                format!("web:{}", prov.id),
                format!("{} (Web)", prov.display_name),
            ));
        }
        // 2. User-configured API / self-hosted / offline profiles (DeepL, OpenRouter, OpenAI, Libre, NMT)
        for p in &self.profiles.translator_profiles {
            if p.tab != TranslatorTab::WebTranslators {
                out.push((p.id.clone(), p.dropdown_label()));
            }
        }
        out
    }

    /// Human label for the currently active translator (handles both `web:<id>` and user profile IDs).
    pub fn active_translator_display(&self) -> String {
        let id = &self.profiles.active_translator_profile_id;
        if let Some(prov_id) = id.strip_prefix("web:") {
            if let Some(p) = FREE_WEB_PROVIDERS.iter().find(|x| x.id == prov_id) {
                return format!("{} (Web)", p.display_name);
            }
        }
        self.profiles.active_translator().dropdown_label()
    }

    /// Resolves the active translator into a `(TranslatorKind, TranslatorProfile)` pair for execution.
    pub fn resolve_translator_by_id(
        &self,
        id: &str,
    ) -> (st_core::TranslatorKind, st_core::TranslatorProfile) {
        if let Some(prov_id) = id.strip_prefix("web:") {
            let disp = st_translate::provider_display_name(prov_id);
            let prof = st_core::TranslatorProfile {
                id: id.to_string(),
                name: disp,
                tab: TranslatorTab::WebTranslators,
                kind: st_core::TranslatorKind::WebFree {
                    provider: prov_id.to_string(),
                },
                base_url: String::new(),
                api_key: String::new(),
                model: prov_id.to_string(),
                nmt: None,
                timeout_secs: self.config.translator.web_params.timeout_secs as u32,
                system_template: String::new(),
                user_template: String::new(),
                include_in_pool: false,
                debug_logging: false,
            };
            return (prof.kind.clone(), prof);
        }
        if let Some(p) = self
            .profiles
            .translator_profiles
            .iter()
            .find(|x| x.id == id)
        {
            return (p.kind.clone(), p.clone());
        }
        let p = self.profiles.active_translator().clone();
        (p.kind.clone(), p)
    }

    pub fn whisper_runtime_ready(&self) -> bool {
        self.runtime_packs
            .iter()
            .any(|p| p.backend == "whisper" && p.ready)
    }

    pub fn onnx_runtime_ready(&self) -> bool {
        self.runtime_packs
            .iter()
            .any(|p| p.backend == "onnx" && p.ready)
    }

    /// Effective voice activity detection setting (runtime override wins over saved profile default).
    pub fn effective_vad(&self) -> bool {
        self.runtime_asr_overrides
            .enable_vad
            .unwrap_or_else(|| self.profiles.active_asr().is_none_or(|a| a.enable_vad))
    }

    /// Effective Word Alignment setting (runtime override wins over saved profile default).
    pub fn effective_word_alignment(&self) -> bool {
        self.runtime_asr_overrides
            .enable_forced_alignment
            .unwrap_or_else(|| {
                self.profiles
                    .active_asr()
                    .is_some_and(|a| a.enable_forced_alignment)
            })
    }

    /// Effective Speaker Diarization setting (runtime override wins over saved profile default).
    pub fn effective_diarization(&self) -> bool {
        self.runtime_asr_overrides
            .enable_diarization
            .unwrap_or_else(|| {
                self.profiles
                    .active_asr()
                    .is_some_and(|a| a.enable_diarization)
            })
    }

    pub fn asr_readiness_reason(&self) -> Option<String> {
        let Some(active) = self.profiles.active_asr() else {
            return Some(
                "No ASR profile configured yet. Add a profile and download a model in Settings → STT / ASR.".into(),
            );
        };
        if let Err(error) = self.validate_asr_options(active, &active.params.runtime_args) {
            return Some(format!(
                "Check the options for '{}' in Settings → STT / ASR. {error}",
                active.name
            ));
        }
        if active.backend != AsrBackendTab::CloudOpenAi && active.runtime_pack_id.trim().is_empty()
        {
            return Some(format!(
                "Select a runtime for '{}' in Settings → STT / ASR before starting capture.",
                active.name
            ));
        }
        if active.backend == AsrBackendTab::WhisperCpp
            && !st_asr::WHISPER_CPP_ENABLED
            && !self.asr_profile_runtime_ready(active)
        {
            return Some(format!(
                "Install the selected whisper.cpp runtime ({}) in Settings → STT / ASR → whisper.cpp.",
                active.runtime_pack_id
            ));
        }
        if active.backend == AsrBackendTab::OnnxLocal {
            if !self
                .registry
                .spec(&active.model_id)
                .is_some_and(|s| s.runtime.is_onnx_asr())
            {
                return Some("Select an ONNX speech model in Settings → STT / ASR.".into());
            }
            if !self.onnx_asr_ready(&active.params) {
                let provider = st_models::sherpa::Provider::selected(&active.params);
                if provider.shared() && !self.sherpa_decoder_ready() {
                    return Some("Install Sherpa ONNX (CPU) as the decoder in Settings → STT / ASR → ONNX. Your selected ONNX Runtime still runs the model.".into());
                }
                let pack = provider.pack();
                return Some(format!(
                    "Set up {} in Settings → STT / ASR → ONNX.",
                    pack.display_name()
                ));
            }
        }
        if !matches!(
            active.params.device,
            st_core::ComputeDevice::Cpu | st_core::ComputeDevice::Auto
        ) && let Some(st_core::ModelRuntime::RustAsr(engine)) = self
            .registry
            .spec(&active.model_id)
            .map(|spec| &spec.runtime)
            && self.cpu_only_pack(*engine)
        {
            if *engine == st_core::RustEngine::Kyutai {
                return Some("Kyutai GPU support is unavailable. Choose CPU or set up the GPU in Settings → STT / ASR → Kyutai.".into());
            }
            return Some("This speech runtime uses CPU. Choose CPU or import a GPU build in Settings → STT / ASR.".into());
        }
        let ready = self.ready_asr_profiles();
        if ready.is_empty() {
            return Some(
                "No ASR engine ready yet. Download a local model or test a Cloud API endpoint in Settings -> STT / ASR.".into(),
            );
        }
        let asr = active;
        if asr.backend == AsrBackendTab::CloudOpenAi {
            if !asr.verified {
                return Some(format!(
                    "Test connection for '{}' in Settings -> STT / ASR before starting capture.",
                    asr.name
                ));
            }
            return None;
        }
        let Some(model) = self.registry.get(&asr.model_id) else {
            return Some(format!(
                "Model '{}' is missing from the catalog.",
                asr.model_id
            ));
        };
        if let st_core::ModelRuntime::RustAsr(engine) = model.spec.runtime
            && !self.rust_runtimes.contains_key(&engine)
        {
            if engine == st_core::RustEngine::Kyutai {
                return Some(
                    "The bundled Kyutai worker is missing. Reinstall Speech Translate.".into(),
                );
            }
            return Some(format!(
                "Install {} under Settings → STT / ASR.",
                engine.label()
            ));
        }
        if !model.state.is_ready() {
            return Some(format!(
                "Download '{}' in Settings -> STT / ASR before starting capture.",
                model.spec.display_name
            ));
        }
        None
    }

    pub fn capture_guards(&self) -> [crate::fluent::ActionGuard; 3] {
        use crate::fluent::ActionGuard;
        use st_core::AudioCaptureMode as Mode;
        [
            (
                Mode::Microphone,
                "Transcribe microphone",
                "Stop microphone capture",
            ),
            (
                Mode::SystemLoopback,
                "Transcribe system audio",
                "Stop system audio capture",
            ),
            (
                Mode::Both,
                "Transcribe microphone and speaker together",
                "Stop both inputs",
            ),
        ]
        .map(|(mode, start, stop)| {
            if self.is_recording {
                if self.config.capture_mode == mode {
                    ActionGuard::ready(stop)
                } else {
                    ActionGuard::disabled("Stop the current recording before switching sources")
                }
            } else if let Some(reason) = self.capture_readiness_reason(mode) {
                ActionGuard::disabled(reason)
            } else {
                ActionGuard::ready(start)
            }
        })
    }

    pub fn capture_readiness_reason(&self, mode: st_core::AudioCaptureMode) -> Option<String> {
        if let Some(asr_reason) = self.asr_readiness_reason() {
            return Some(asr_reason);
        }
        if self
            .profiles
            .active_asr()
            .is_some_and(|a| a.backend.engine().is_some())
            && self.config.enable_translate
            && self
                .resolve_translator_by_id(&self.profiles.active_translator_profile_id)
                .0
                == st_core::TranslatorKind::WhisperNativeToEnglish
        {
            return Some("Choose a separate translator for this speech engine.".into());
        }
        use st_audio::AudioDeviceKind as Kind;
        use st_core::AudioCaptureMode as Mode;
        let available = |kind, preferred: Option<&str>| {
            self.audio_devices
                .iter()
                .any(|d| d.kind == kind && preferred.is_none_or(|p| p == d.name || p == d.id))
        };
        let cfg = &self.config.audio;
        if mode != Mode::SystemLoopback
            && !available(Kind::Microphone, cfg.preferred_mic_device.as_deref())
        {
            return Some("Select an available microphone or refresh devices.".into());
        }
        if mode != Mode::Microphone
            && !available(
                Kind::SystemLoopback,
                cfg.preferred_loopback_device.as_deref(),
            )
        {
            return Some("Select a speaker loopback or monitor input and refresh devices.".into());
        }
        None
    }
}

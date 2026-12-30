use crate::app_view::SpeechTranslateApp;
use crate::dropdown_window::{
    DropdownOption, DropdownPopupWindow, DropdownRequest, popup_anchor_below_click,
};
use crate::fluent::*;
use crate::state::{AppState, SettingsSection};
use gpui::prelude::FluentBuilder;
use gpui::*;
use st_audio::AudioDeviceKind;
use st_core::S2sSpeakSource;
use std::sync::Arc;

/// Resolve phonemizer options (backend mode + managed/custom/system `espeak-ng` path).
pub(crate) fn phonemizer_options_for(
    s: &AppState,
    t: &st_core::TtsStudioSettings,
) -> st_tts::phonemizer::PhonemizerOptions {
    let backend = st_tts::phonemizer::PhonemizerBackend::from_str_id(&t.phonemizer_backend);
    let custom = t.espeak_custom_path.trim();
    // The runtime scan already respects the user's app/system resolution mode.
    let espeak_bin = if custom.is_empty() {
        s.runtime_packs
            .iter()
            .find(|pack| pack.id == "espeak-ng" && pack.ready)
            .and_then(|pack| pack.primary_file.as_deref())
            .map(std::path::PathBuf::from)
    } else {
        Some(std::path::PathBuf::from(custom))
    };
    st_tts::phonemizer::PhonemizerOptions {
        backend,
        espeak_bin,
        restrict_to_selected: true,
        ..Default::default()
    }
}

/// Resolve the selected Pocket runtime from the app's last scan. A missing binary
/// keeps the selection intact and produces a setup error instead of using OS speech.
pub(crate) fn pocket_tts_for(
    s: &AppState,
    t: &st_core::TtsStudioSettings,
    profile_opt: Option<&st_core::TtsProfile>,
) -> Option<st_tts::pocket::PocketTts> {
    if t.active_engine != "pocket" {
        return None;
    }
    let executable = s
        .runtime_packs
        .iter()
        .find(|pack| pack.id == "pocket-tts" && pack.ready)
        .and_then(|pack| pack.primary_file.as_deref())
        .map(std::path::PathBuf::from);
    let config_path = profile_opt
        .or_else(|| s.profiles.active_tts())
        .filter(|p| p.engine == st_core::TtsBackendTab::Pocket)
        .and_then(|p| s.registry.spec(&p.model_id))
        .filter(|spec| {
            spec.runtime == st_core::ModelRuntime::PocketTts
                && st_models::ModelRegistry::pocket_lang_key(spec).is_none()
        })
        .and_then(|spec| match &spec.source {
            st_core::ModelSource::LocalPath { path }
                if path.ends_with(".yaml") || path.ends_with(".yml") =>
            {
                Some(path.clone())
            }
            st_core::ModelSource::HuggingFace { repo_id, files, .. } => files
                .iter()
                .find(|f| f.ends_with(".yaml") || f.ends_with(".yml"))
                .map(|f| {
                    let local = s
                        .registry
                        .model_dir_for(spec)
                        .join(std::path::Path::new(f).file_name().unwrap_or_default());
                    if local.is_file() {
                        local.display().to_string()
                    } else {
                        format!("hf://{repo_id}/{f}")
                    }
                }),
            _ => None,
        });
    Some(st_tts::pocket::PocketTts {
        executable,
        model: t.pocket_model.clone(),
        voice: t.pocket_voice.clone(),
        home: s.paths.models_dir.join("tts").join("pocket-tts"),
        quantize: t.pocket_quantize,
        temperature: t.pocket_temperature,
        decode_steps: t.pocket_decode_steps,
        eos_threshold: t.pocket_eos_threshold,
        frames_after_eos: t.pocket_frames_after_eos,
        proxy: s
            .config
            .proxy
            .first_proxy_url(&s.config.proxy.asr_downloads),
        hf_mirror: (!s.config.huggingface_mirror.trim().is_empty())
            .then(|| s.config.huggingface_mirror.clone()),
        config_path,
    })
}

pub(crate) fn kokoro_tts_for(
    s: &AppState,
    t: &st_core::TtsStudioSettings,
    profile_opt: Option<&st_core::TtsProfile>,
) -> Option<st_tts::kokoro::KokoroTts> {
    if t.active_engine != "kokoro" {
        return None;
    }
    let prefer_gpu = profile_opt
        .map(|p| {
            p.runtime_pack_id == "onnx-gpu"
                || !matches!(p.compute_device, st_core::ComputeDevice::Cpu)
        })
        .unwrap_or(!matches!(t.compute_device, st_core::ComputeDevice::Cpu));
    let onnx_dylib = st_models::find_managed_onnx_dylib(
        &s.paths.runtimes_dir,
        s.config.runtime_resolution_mode,
        prefer_gpu,
    )
    .map(|(path, _)| path);
    let model_id = profile_opt
        .map(|p| p.model_id.as_str())
        .filter(|id| !id.trim().is_empty())
        .unwrap_or(st_core::TtsBackendTab::Kokoro.default_model_id());
    let spec = s.registry.spec(model_id).or_else(|| {
        s.registry
            .list_matching(|m| {
                m.kind == st_core::ModelKind::Tts
                    && m.runtime == st_core::ModelRuntime::OnnxKokoroTts
            })
            .into_iter()
            .find(|m| m.state.is_ready())
            .and_then(|m| s.registry.spec(&m.spec.id))
    });
    let model_path = spec
        .and_then(|sp| s.registry.primary_file_for(sp))
        .filter(|p| p.is_file());
    let voice_repo_id = spec.and_then(|sp| match &sp.source {
        st_core::ModelSource::HuggingFace { repo_id, .. } => Some(repo_id.clone()),
        _ => None,
    });
    Some(st_tts::kokoro::KokoroTts {
        onnx_dylib,
        model_path,
        voices_cache_dir: s.paths.models_dir.join("tts").join("kokoro-voices"),
        voice_repo_id,
        hf_mirror: s.config.huggingface_mirror.clone(),
        proxy: s
            .config
            .proxy
            .first_proxy_url(&s.config.proxy.asr_downloads),
        voice: t.default_voice.clone(),
        phonemizer_lang: t.phonemizer_lang.clone(),
        auto_match_voice: t.kokoro_auto_match_voice,
        prefer_gpu,
        phonemizer: phonemizer_options_for(s, t),
    })
}

pub(crate) fn piper_tts_for(
    s: &AppState,
    t: &st_core::TtsStudioSettings,
    profile_opt: Option<&st_core::TtsProfile>,
) -> Option<st_tts::piper::PiperTts> {
    if t.active_engine != "piper" {
        return None;
    }
    let prefer_gpu = profile_opt
        .map(|p| {
            p.runtime_pack_id == "onnx-gpu"
                || !matches!(p.compute_device, st_core::ComputeDevice::Cpu)
        })
        .unwrap_or(!matches!(t.compute_device, st_core::ComputeDevice::Cpu));
    let onnx_dylib = st_models::find_managed_onnx_dylib(
        &s.paths.runtimes_dir,
        s.config.runtime_resolution_mode,
        prefer_gpu,
    )
    .map(|(path, _)| path);
    let model_id = profile_opt
        .map(|p| p.model_id.as_str())
        .filter(|id| !id.trim().is_empty())
        .unwrap_or(st_core::TtsBackendTab::Piper.default_model_id());
    let spec = s.registry.spec(model_id);
    let model_path = spec
        .and_then(|sp| s.registry.primary_file_for(sp))
        .filter(|p| p.is_file());
    Some(st_tts::piper::PiperTts {
        onnx_dylib,
        model_path,
        speaker: (!t.piper_speaker.trim().is_empty()).then(|| t.piper_speaker.clone()),
        use_model_defaults: t.piper_use_model_defaults,
        length_scale: t.piper_length_scale,
        noise_scale: t.piper_noise_scale,
        noise_w: t.piper_noise_w,
        sentence_silence_ms: t.piper_sentence_silence_ms,
        prefer_gpu,
        phonemizer: phonemizer_options_for(s, t),
    })
}

pub(crate) enum SpeechOutput {
    Pocket(st_tts::pocket::PocketTts),
    Kokoro(st_tts::kokoro::KokoroTts),
    Piper(st_tts::piper::PiperTts),
    System {
        voice: String,
        language: Option<String>,
    },
    Cloud {
        provider: String,
        key: String,
        model: String,
        voice: String,
    },
}

impl SpeechOutput {
    pub(crate) fn selected(s: &AppState) -> Option<Self> {
        let profile = s.profiles.active_tts()?;
        let settings = profile.to_studio_settings();
        match profile.engine {
            st_core::TtsBackendTab::Pocket => {
                pocket_tts_for(s, &settings, Some(profile)).map(Self::Pocket)
            }
            st_core::TtsBackendTab::System => Some(Self::System {
                voice: settings.system_voice,
                language: None,
            }),
            st_core::TtsBackendTab::Cloud => {
                let provider = if settings.cloud_provider == "elevenlabs" {
                    "elevenlabs"
                } else {
                    "openai"
                };
                let key = if !profile.api_key.trim().is_empty() {
                    profile.api_key.clone()
                } else {
                    s.config
                        .translator
                        .cloud_api_keys
                        .get(&format!("{provider}_api_key"))
                        .cloned()
                        .unwrap_or_default()
                };
                let voice = if provider == "elevenlabs" {
                    settings
                        .cloud_voice
                        .split_once('(')
                        .map(|(_, id)| id.trim_end_matches(')'))
                        .unwrap_or(&settings.cloud_voice)
                        .to_owned()
                } else {
                    settings.cloud_voice.clone()
                };
                Some(Self::Cloud {
                    provider: provider.into(),
                    key,
                    model: settings.cloud_model,
                    voice,
                })
            }
            st_core::TtsBackendTab::Kokoro => {
                kokoro_tts_for(s, &settings, Some(profile)).map(Self::Kokoro)
            }
            st_core::TtsBackendTab::Piper => {
                piper_tts_for(s, &settings, Some(profile)).map(Self::Piper)
            }
        }
    }

    pub(crate) fn with_language(mut self, lang: &str) -> Self {
        if !lang.is_empty() && lang != "auto" {
            match &mut self {
                Self::Kokoro(engine)
                    if engine.phonemizer_lang.starts_with("Automatic")
                        || engine.phonemizer_lang.is_empty() =>
                {
                    engine.phonemizer_lang = lang.to_owned();
                }
                Self::System { language, .. } => *language = Some(lang.to_owned()),
                _ => {}
            }
        }
        self
    }

    pub(crate) fn voice(&self) -> &str {
        match self {
            Self::Pocket(engine) => &engine.voice,
            Self::Kokoro(engine) => &engine.voice,
            Self::Piper(engine) => engine.speaker.as_deref().unwrap_or("Piper"),
            Self::System { voice, .. } => voice,
            Self::Cloud { voice, .. } => voice,
        }
    }

    pub(crate) async fn speak(
        &self,
        text: &str,
        speed: f32,
        output: Option<String>,
    ) -> Result<(), st_tts::TtsError> {
        match self {
            Self::Pocket(engine) => engine.speak(text, speed, output).await,
            Self::Kokoro(engine) => engine.speak(text, speed, output).await,
            Self::Piper(engine) => engine.speak(text, speed, output).await,
            Self::System { voice, language } => {
                let audio = st_tts::synthesize_preview_audio_with_lang(
                    "system",
                    "",
                    text,
                    voice,
                    "",
                    speed,
                    language.as_deref(),
                )
                .await?;
                st_tts::play_speech(audio, output).await
            }
            Self::Cloud {
                provider,
                key,
                model,
                voice,
            } => st_tts::preview_voice(provider, key, text, voice, model, speed, output).await,
        }
    }
}

/// Speech-to-Speech & Text-to-Speech studio with explicit signal flow so it is always clear
/// what text is spoken, which voice/engine runs, and where audio is routed.
pub fn render_s2s_studio(
    app: &mut SpeechTranslateApp,
    t: FluentTheme,
    cx: &mut Context<SpeechTranslateApp>,
) -> Div {
    let (
        s2s_cfg,
        tts_studio,
        active_prof_opt,
        active_tts_label,
        tts_prof_opts,
        outputs,
        enable_translate,
        tgt_lang,
        is_recording,
        last_spoken,
        last_status,
    ) = {
        let s = app.state.lock();
        let outs: Vec<String> = s
            .audio_devices
            .iter()
            .filter(|d| d.kind == AudioDeviceKind::Output)
            .map(|d| d.name.clone())
            .collect();
        let active_prof = s.profiles.active_tts().cloned();
        let active_id = active_prof.as_ref().map(|p| p.id.as_str()).unwrap_or("");
        let prof_lbl = active_prof
            .as_ref()
            .map(|p| p.dropdown_label())
            .unwrap_or_else(|| "No TTS profile — open Settings".into());
        let opts: Vec<DropdownOption> = if s.profiles.tts_profiles.is_empty() {
            vec![DropdownOption::simple(
                "__open_tts_settings__",
                "Open Settings -> TTS / S2S to add a profile",
                false,
            )]
        } else {
            s.profiles
                .tts_profiles
                .iter()
                .map(|p| {
                    DropdownOption::simple(p.id.clone(), p.dropdown_label(), p.id == active_id)
                })
                .collect()
        };
        (
            s.config.s2s.clone(),
            s.active_tts_settings(),
            active_prof,
            prof_lbl,
            opts,
            outs,
            s.config.enable_translate,
            s.config.target_language.to_uppercase(),
            s.is_recording,
            s.last_s2s_spoken.clone(),
            s.last_s2s_status.clone(),
        )
    };

    let active_tab = active_prof_opt
        .as_ref()
        .map(|p| p.engine)
        .unwrap_or_else(|| match tts_studio.active_engine.as_str() {
            "system" => st_core::TtsBackendTab::System,
            "pocket" => st_core::TtsBackendTab::Pocket,
            "piper" => st_core::TtsBackendTab::Piper,
            "cloud" => st_core::TtsBackendTab::Cloud,
            _ => st_core::TtsBackendTab::Kokoro,
        });
    super::settings_more::sync_preview_text(
        app,
        &tts_studio,
        active_tab,
        active_prof_opt.as_ref(),
        cx,
    );
    let s2s_preview_lang_picker = super::settings_more::render_voice_preview_lang_picker(
        app,
        t,
        active_tab,
        active_prof_opt.as_ref(),
        cx,
    );
    let (preview, tts_ready) = super::settings_more::preview_button_for(app, t, true, false, cx);
    let voice = match tts_studio.active_engine.as_str() {
        "pocket" => &tts_studio.pocket_voice,
        "system" => &tts_studio.system_voice,
        "cloud" => &tts_studio.cloud_voice,
        "piper" => &tts_studio.piper_voice_model,
        _ => &tts_studio.default_voice,
    };
    let dest_label = s2s_cfg
        .output_device
        .clone()
        .unwrap_or_else(|| "System Default Output".into());

    let mut out_opts = vec![DropdownOption::with_icon(
        "__default__",
        "System Default Output",
        "speaker",
        s2s_cfg.output_device.is_none(),
    )];
    for dev in &outputs {
        out_opts.push(DropdownOption::with_icon(
            dev.clone(),
            dev.clone(),
            "speaker",
            s2s_cfg.output_device.as_deref() == Some(dev.as_str()),
        ));
    }

    let text_step_label = match s2s_cfg.speak_source {
        S2sSpeakSource::Original => "Original transcript".to_string(),
        S2sSpeakSource::Translated => {
            if enable_translate {
                format!("Translated -> {tgt_lang}")
            } else {
                "Original (Translate is OFF)".to_string()
            }
        }
    };

    let flow_step = |num: &'static str, title: &'static str, value: String, active: bool| {
        div()
            .flex_1()
            .min_w(px(150.0))
            .p(px(10.0))
            .rounded(px(6.0))
            .bg(if active { rgba(0x22d3ee14) } else { t.bg_input })
            .border_1()
            .border_color(if active {
                rgba(0x22d3ee55)
            } else {
                t.border_subtle
            })
            .flex()
            .flex_col()
            .gap(px(3.0))
            .child(
                div()
                    .text_size(px(10.0))
                    .font_weight(FontWeight::BOLD)
                    .text_color(if active { t.accent } else { t.text_muted })
                    .child(format!("{num}  {title}")),
            )
            .child(
                div()
                    .text_xs()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(t.text_primary)
                    .child(value),
            )
    };

    let src_btn =
        |target: S2sSpeakSource, label: &'static str, cx: &mut Context<SpeechTranslateApp>| {
            let active = s2s_cfg.speak_source == target;
            fluent_btn(t, active)
                .id(SharedString::from(format!("s2s-src-{target:?}")))
                .h(px(28.0))
                .px(px(12.0))
                .on_click(cx.listener(move |this, _, _, cx| {
                    let mut s = this.state.lock();
                    s.config.s2s.speak_source = target;
                    s.save_all();
                    cx.notify();
                }))
                .child(label)
        };

    div()
        .size_full()
        .flex()
        .flex_col()
        .gap(px(12.0))
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap(px(10.0))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(2.0))
                        .child(
                            div()
                                .text_lg()
                                .font_weight(FontWeight::BOLD)
                                .text_color(t.text_primary)
                                .child("Speech-to-Speech & TTS"),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(t.text_muted)
                                .child("Automatically read completed live utterances aloud to your speakers, headphones, or a virtual microphone (does not affect Batch Process)."),
                        ),
                )
                .child(
                    guarded_btn(
                        t,
                        "s2s-go-settings",
                        false,
                        ActionGuard::ready("Configure TTS profiles, engines (System, Pocket, Kokoro, Piper, Cloud), and voices"),
                        cx.listener(|this, _, _, cx| {
                            this.navigate_to_settings_section(SettingsSection::TtsS2s, cx);
                        }),
                    )
                    .child(fluent_icon("settings", 13.0, t.text_primary))
                    .child("TTS Engine Settings"),
                ),
        )
        // Explicit 3-Step Signal Flow Card
        .child(
            group_box(t)
                .flex()
                .flex_col()
                .gap(px(10.0))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .child(
                            div()
                                .text_xs()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(t.text_secondary)
                                .child("Live Signal Flow (What Happens When Enabled)"),
                        )
                        .child(badge(
                            if s2s_cfg.enabled {
                                rgba(0x22d3ee22)
                            } else {
                                t.bg_control
                            },
                            if s2s_cfg.enabled {
                                t.accent
                            } else {
                                t.text_muted
                            },
                            if s2s_cfg.enabled {
                                if is_recording {
                                    "ACTIVE · Speaking Live"
                                } else {
                                    "ARMED · Waiting for Live Capture"
                                }
                            } else {
                                "OFF · Silent"
                            },
                        )),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .flex_wrap()
                        .child(flow_step(
                            "1.",
                            "TRIGGER",
                            if is_recording {
                                "Live capture is running".into()
                            } else {
                                "Start Mic or System Audio".into()
                            },
                            s2s_cfg.enabled && is_recording,
                        ))
                        .child(fluent_icon("chevron-right", 14.0, t.text_muted))
                        .child(flow_step("2.", "TEXT SPOKEN", text_step_label, s2s_cfg.enabled))
                        .child(fluent_icon("chevron-right", 14.0, t.text_muted))
                        .child(flow_step(
                            "3.",
                            "VOICE & OUTPUT",
                            format!("{} ({}) -> {dest_label}", voice, tts_studio.active_engine.to_uppercase()),
                            s2s_cfg.enabled,
                        )),
                )
                .when_some(last_spoken, |d, phrase| {
                    d.child(
                        div()
                            .px(px(10.0))
                            .py(px(6.0))
                            .rounded(px(5.0))
                            .bg(t.bg_input)
                            .border_1()
                            .border_color(t.border_subtle)
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap(px(10.0))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w(px(0.0))
                                    .overflow_hidden()
                                    .whitespace_nowrap()
                                    .text_size(px(11.0))
                                    .text_color(t.text_secondary)
                                    .child(format!("Last spoken: \"{phrase}\"")),
                            )
                            .child(
                                div()
                                    .flex_shrink_0()
                                    .text_size(px(10.5))
                                    .text_color(t.text_muted)
                                    .child(last_status.clone()),
                            ),
                    )
                }),
        )
        // Master Toggle & What to Speak
        .child(setting_card(
            t,
            "headphones",
            "Enable Live Speech-to-Speech Dubbing",
            "When turned ON, each finalized live utterance is automatically converted to speech and played to the selected output device below.",
            div()
                .id("s2s-toggle")
                .on_click(cx.listener(|this, _, _, cx| {
                    let mut s = this.state.lock();
                    s.config.s2s.enabled = !s.config.s2s.enabled;
                    s.save_all();
                    cx.notify();
                }))
                .child(fluent_switch(t, s2s_cfg.enabled)),
        ))
        .child(setting_card(
            t,
            "translate",
            "What to Speak",
            "Choose whether live TTS reads the translated line (falls back to original if Translation is off) or always reads the original transcript.",
            div()
                .flex()
                .items_center()
                .gap(px(6.0))
                .child(src_btn(S2sSpeakSource::Translated, "Translated Text", cx))
                .child(src_btn(S2sSpeakSource::Original, "Original Transcript", cx)),
        ))
        // Profile + Output Device ComboBox + Speed / Interrupt
        .child(
            group_box(t)
                .flex()
                .flex_col()
                .gap(px(10.0))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(10.0))
                        .child(
                            div()
                                .w(px(180.0))
                                .text_xs()
                                .text_color(t.text_secondary)
                                .child("TTS / STS Profile:"),
                        )
                        .child(
                            div()
                                .flex_1()
                                .min_w(px(180.0))
                                .child(
                                    combo_trigger(t, active_tts_label.clone(), false)
                                        .id("s2s-profile-cb")
                                        .debug_selector(|| "s2s-profile-cb".into())
                                        .w_full()
                                        .on_mouse_down(
                                            MouseButton::Left,
                                            cx.listener(move |this, ev: &MouseDownEvent, win, cx| {
                                                cx.stop_propagation();
                                                let st = this.state.clone();
                                                let st_cb = st.clone();
                                                DropdownPopupWindow::open(
                                                    st,
                                                    DropdownRequest {
                                                        screen_origin: popup_anchor_below_click(
                                                            win,
                                                            ev.position,
                                                            320.0,
                                                        ),
                                                        width: 320.0,
                                                        max_height: 280.0,
                                                        searchable: true,
                                                        options: tts_prof_opts.clone(),
                                                        on_select: Arc::new(move |val| {
                                                            let mut s = st_cb.lock();
                                                            if val == "__open_tts_settings__" {
                                                                let _ = s.ui_tx.send(
                                                                    crate::state::UiEvent::OpenSettingsSection(
                                                                        SettingsSection::TtsS2s,
                                                                    ),
                                                                );
                                                            } else if s.profiles.set_active_tts(&val).is_ok() {
                                                                s.settings_selected_tts_profile_id = val;
                                                                s.tts_preview_lang = "auto".into();
                                                                s.invalidate_voice_preview();
                                                                if let Some(eng) = s.profiles.active_tts().map(|p| p.engine) {
                                                                    s.settings_tts_tab = eng;
                                                                }
                                                                s.sync_active_tts_to_config();
                                                                s.save_all();
                                                            }
                                                        }),
                                                    },
                                                    cx,
                                                );
                                            }),
                                        ),
                                ),
                        )
                        .child(
                            fluent_btn(t, false)
                                .id("s2s-manage-profiles")
                                .h(px(28.0))
                                .px(px(10.0))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.navigate_to_settings_section(SettingsSection::TtsS2s, cx);
                                }))
                                .child("Manage Profiles..."),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(10.0))
                        .child(div().w(px(180.0)).text_xs().text_color(t.text_secondary).child("Output / Virtual Mic:"))
                        .child(
                            div()
                                .flex_1()
                                .min_w(px(180.0))
                                .child(
                                    combo_trigger_with_leading(
                                        t,
                                        Some(fluent_icon("speaker", 13.0, t.accent).into_any_element()),
                                        dest_label.clone(),
                                        false,
                                    )
                                    .id("s2s-out-cb")
                                    .w_full()
                                    .on_mouse_down(
                                        MouseButton::Left,
                                        cx.listener(move |this, ev: &MouseDownEvent, win, cx| {
                                            cx.stop_propagation();
                                            let st = this.state.clone();
                                            let st_cb = st.clone();
                                            DropdownPopupWindow::open(
                                                st,
                                                DropdownRequest {
                                                    screen_origin: popup_anchor_below_click(
                                                        win,
                                                        ev.position,
                                                        320.0,
                                                    ),
                                                    width: 320.0,
                                                    max_height: 280.0,
                                                    searchable: true,
                                                    options: out_opts.clone(),
                                                    on_select: Arc::new(move |val| {
                                                        let mut s = st_cb.lock();
                                                        s.config.s2s.output_device =
                                                            if val == "__default__" {
                                                                None
                                                            } else {
                                                                Some(val)
                                                            };
                                                        s.save_all();
                                                    }),
                                                },
                                                cx,
                                            );
                                        }),
                                    ),
                                ),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(10.0))
                        .child(div().w(px(180.0)).text_xs().text_color(t.text_secondary).child(
                            if tts_studio.active_engine == "pocket" { "Playback rate and pitch" } else { "Speaking speed:" }
                        ))
                        .child(fluent_slider(
                            "s2s-speed-sl",
                            t,
                            ((s2s_cfg.speed - 0.5) / 1.5).clamp(0.0, 1.0),
                            cx.listener(|this, v: &f32, _, cx| {
                                let mut s = this.state.lock();
                                s.config.s2s.speed = ((0.5 + *v * 1.5) * 20.0).round() / 20.0;
                                s.mark_save_dirty();
                                cx.notify();
                            }),
                        ))
                        .child(div().w(px(44.0)).text_xs().text_color(t.text_primary).child(format!("{:.2}x", s2s_cfg.speed))),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .child(
                            div()
                                .id("s2s-interrupt-cb")
                                .on_click(cx.listener(|this, _, _, cx| {
                                    let mut s = this.state.lock();
                                    s.config.s2s.interrupt_previous =
                                        !s.config.s2s.interrupt_previous;
                                    s.save_all();
                                    cx.notify();
                                }))
                                .child(fluent_checkbox(
                                    t,
                                    s2s_cfg.interrupt_previous,
                                    "Interrupt previous utterance when a new line arrives",
                                )),
                        )
                        .child(
                            div()
                                .text_size(px(11.0))
                                .text_color(t.text_muted)
                                .child(format!("{} output device(s) detected", outputs.len())),
                        ),
                ),
        )
        // Test Synthesis Card
        .child(
            group_box(t)
                .flex()
                .flex_col()
                .gap(px(8.0))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .child(
                            div()
                                .text_xs()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(t.text_secondary)
                                .child(format!(
                                    "Test Voice Output · {} ({voice})",
                                    active_tts_label
                                )),
                        )
                        .child(
                            div()
                                .text_size(px(11.0))
                                .text_color(if tts_ready { t.success } else { t.warning })
                                .child(if tts_ready {
                                    format!("Status: {last_status}")
                                } else {
                                    "Preview unavailable".into()
                                }),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .flex_wrap()
                        .when_some(s2s_preview_lang_picker, |row, picker| row.child(picker))
                        .child(
                            div()
                                .flex_1()
                                .min_w(px(180.0))
                                .child(app.s2s_test_input.clone()),
                        )
                        .child(
                            preview
                            .child(fluent_icon("speaker", 13.0, t.accent_text))
                            .child("Speak Test"),
                        ),
                )
                .child(super::settings_more::render_voice_preview_transport(
                    app, t, false, cx,
                )),
        )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn pocket_selection_never_falls_back_to_system_speech() {
        let root = std::env::temp_dir().join(format!("st-pocket-{}", uuid::Uuid::new_v4()));
        let state = AppState::init_in_dir(tokio::runtime::Handle::current(), Some(root.clone()));
        {
            let mut s = state.lock();
            let mut p = st_core::TtsProfile::from_engine(
                "tts-pocket-test".into(),
                "French Pocket".into(),
                st_core::TtsBackendTab::Pocket,
            );
            p.settings.pocket_model = "french".into();
            p.settings.pocket_voice = "estelle".into();
            p.voice = "estelle".into();
            s.profiles.add_tts_profile(p);
            s.sync_active_tts_to_config();
            s.runtime_packs.clear();
            let Some(SpeechOutput::Pocket(tts)) = SpeechOutput::selected(&s) else {
                panic!("Pocket TTS must remain selected even before installation");
            };
            assert_eq!(tts.model, "french");
            assert_eq!(tts.voice, "estelle");
            assert!(tts.home.starts_with(&s.paths.models_dir));
            assert!(tts.validate().is_err());
        }
        drop(state);
        let _ = std::fs::remove_dir_all(root);
    }
}

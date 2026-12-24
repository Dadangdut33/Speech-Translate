use crate::pages::settings_search::Locate;
use crate::app_view::SpeechTranslateApp;
use crate::dropdown_window::{
    DropdownOption, DropdownPopupWindow, DropdownRequest, popup_anchor_below_click,
};
use crate::fluent::*;
use crate::state::InfoSeverity;
use gpui::prelude::FluentBuilder;
use gpui::*;
use std::sync::Arc;
use super::preview_button_for;
use super::proxy::prx_row;

fn preview_sentence(tts: &st_core::TtsStudioSettings, target: &str) -> &'static str {
    let language = match tts.active_engine.as_str() {
        "pocket" => tts.pocket_model.as_str(),
        "piper" => tts.piper_voice_model.as_str(),
        "system" => tts
            .system_voice
            .rsplit_once('(')
            .map_or(target, |(_, locale)| locale),
        "kokoro" if !tts.phonemizer_lang.starts_with("Automatic") => &tts.phonemizer_lang,
        "kokoro" => match tts.default_voice.chars().next() {
            Some('j') => "ja",
            Some('z') => "zh",
            Some('e') => "es",
            Some('f') => "fr",
            _ => "en",
        },
        // Multilingual cloud voices and the system default have no fixed locale.
        _ => target,
    };
    let code = language
        .split(['-', '_', ' ', ')'])
        .next()
        .unwrap_or_default()
        .to_ascii_lowercase();
    match code.as_str() {
        "dutch" | "nl" => "Hallo! Zo klinkt mijn stem. Hoe gaat het vandaag?",
        "french" | "fr" | "fra" => "Bonjour ! Voici un exemple de ma voix. Comment allez-vous ?",
        "german" | "de" => "Hallo! So klingt meine Stimme. Wie geht es Ihnen heute?",
        "italian" | "it" => "Ciao! Questa è la mia voce. Come stai oggi?",
        "portuguese" | "pt" => "Olá! Esta é a minha voz. Como você está hoje?",
        "spanish" | "es" | "spa" => "¡Hola! Así suena mi voz. ¿Cómo estás hoy?",
        "japanese" | "ja" | "jp" => "こんにちは。私の声はこのように聞こえます。いかがですか？",
        "chinese" | "zh" | "cht" => "你好！这是我的声音。你觉得听起来怎么样？",
        "ko" | "kor" => "안녕하세요. 제 목소리는 이렇게 들립니다. 어떠세요?",
        "id" => "Halo! Begini suara saya. Apa kabar hari ini?",
        "ru" => "Здравствуйте! Так звучит мой голос. Как у вас дела?",
        "ar" | "ara" => "مرحبًا! هذا مثال على صوتي. كيف حالك اليوم؟",
        "hi" => "नमस्ते! यह मेरी आवाज़ है। आज आप कैसे हैं?",
        "tr" => "Merhaba! Sesim böyle geliyor. Bugün nasılsınız?",
        "vi" => "Xin chào! Đây là giọng của tôi. Hôm nay bạn thế nào?",
        "th" => "สวัสดี นี่คือตัวอย่างเสียงของฉัน วันนี้เป็นอย่างไรบ้าง",
        "pl" => "Dzień dobry! Tak brzmi mój głos. Jak się masz?",
        "uk" => "Вітаю! Так звучить мій голос. Як ваші справи?",
        "sv" => "Hej! Så här låter min röst. Hur mår du idag?",
        "nb" | "no" | "nn" => "Hei! Slik høres stemmen min ut. Hvordan har du det i dag?",
        "da" | "dan" => "Hej! Sådan lyder min stemme. Hvordan har du det i dag?",
        "fi" => "Hei! Tältä ääneni kuulostaa. Mitä sinulle kuuluu?",
        "el" => "Γεια σας! Έτσι ακούγεται η φωνή μου. Πώς είστε σήμερα;",
        "cs" => "Dobrý den! Takhle zní můj hlas. Jak se dnes máte?",
        "ro" => "Bună! Așa sună vocea mea. Ce faci astăzi?",
        "hu" => "Szia! Így hangzik a hangom. Hogy vagy ma?",
        "ms" => "Hai! Ini contoh suara saya. Apa khabar hari ini?",
        "fil" | "tl" => "Kumusta! Ganito ang tunog ng boses ko. Kumusta ka ngayon?",
        "yue" => "你好！呢個係我嘅聲音，你覺得點呀？",
        "bn" => "নমস্কার! এটি আমার কণ্ঠের নমুনা। আজ আপনি কেমন আছেন?",
        "fa" => "سلام! این نمونه‌ای از صدای من است. امروز چطورید؟",
        "he" => "שלום! כך נשמע הקול שלי. מה שלומך היום?",
        "bg" | "bul" => "Здравейте! Така звучи гласът ми. Как сте днес?",
        "hr" => "Pozdrav! Ovako zvuči moj glas. Kako ste danas?",
        "sk" => "Dobrý deň! Takto znie môj hlas. Ako sa dnes máte?",
        "ta" => "வணக்கம்! இது என் குரலின் மாதிரி. இன்று எப்படி இருக்கிறீர்கள்?",
        _ => "Hello! This is what my voice sounds like. How are you today?",
    }
}

pub(in crate::pages) fn sync_preview_text(
    app: &mut SpeechTranslateApp,
    tts: &st_core::TtsStudioSettings,
    cx: &mut Context<SpeechTranslateApp>,
) {
    let next = {
        let s = app.state.lock();
        let spoken = if s.config.s2s.speak_source == st_core::S2sSpeakSource::Original
            && !matches!(s.config.source_language.as_str(), "" | "auto")
        {
            &s.config.source_language
        } else {
            &s.config.target_language
        };
        preview_sentence(tts, spoken)
    };
    if next != app.s2s_default_preview {
        let current = app.s2s_test_input.read(cx).value();
        if current.is_empty() || current == app.s2s_default_preview {
            app.s2s_test_input
                .update(cx, |input, cx| input.set_value(next, cx));
        }
        app.s2s_default_preview = next;
    }
}

fn pocket_controls(
    app: &mut SpeechTranslateApp,
    t: FluentTheme,
    tts: &st_core::TtsStudioSettings,
    cx: &mut Context<SpeechTranslateApp>,
) -> (Div, Div) {
    use st_tts::pocket::{MODELS, VOICES, default_voice};

    let models: Vec<_> = MODELS
        .iter()
        .map(|&(id, name)| DropdownOption::simple(id, name, tts.pocket_model == id))
        .collect();
    let label = MODELS
        .iter()
        .find(|(id, _)| *id == tts.pocket_model)
        .map_or("Choose a model", |(_, name)| *name);
    let model_dir = app
        .state
        .lock()
        .paths
        .models_dir
        .join("tts")
        .join("pocket-tts");
    let recommended = default_voice(&tts.pocket_model);
    let voice_options: Vec<_> = VOICES
        .iter()
        .map(|&id| {
            DropdownOption::simple(
                id,
                if id == recommended {
                    format!("{id} (default)")
                } else {
                    id.into()
                },
                tts.pocket_voice == id,
            )
        })
        .collect();

    let model = combo_trigger(t, label, false)
        .id("pocket-model")
        .debug_selector(|| "pocket-model".into())
        .w_full()
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(move |this, ev: &MouseDownEvent, win, cx| {
                cx.stop_propagation();
                let state = this.state.clone();
                DropdownPopupWindow::open(
                    state.clone(),
                    DropdownRequest {
                        screen_origin: popup_anchor_below_click(win, ev.position, 240.0),
                        width: 240.0,
                        max_height: 320.0,
                        searchable: true,
                        options: models.clone(),
                        on_select: Arc::new(move |value| {
                            let mut s = state.lock();
                            mutate_selected_tts(&mut s, |tts| {
                                if tts.pocket_voice == default_voice(&tts.pocket_model)
                                    || !VOICES.contains(&tts.pocket_voice.as_str())
                                {
                                    tts.pocket_voice = default_voice(&value).into();
                                }
                                tts.pocket_model = value;
                            });
                            s.save_all();
                            s.notify_ui();
                        }),
                    },
                    cx,
                );
            }),
        );
    let voice = combo_trigger(t, tts.pocket_voice.clone(), false)
        .id("pocket-voice")
        .debug_selector(|| "pocket-voice".into())
        .w_full()
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(move |this, ev: &MouseDownEvent, win, cx| {
                cx.stop_propagation();
                let state = this.state.clone();
                DropdownPopupWindow::open(
                    state.clone(),
                    DropdownRequest {
                        screen_origin: popup_anchor_below_click(win, ev.position, 220.0),
                        width: 220.0,
                        max_height: 320.0,
                        searchable: voice_options.len() > 5,
                        options: voice_options.clone(),
                        on_select: Arc::new(move |value| {
                            let mut s = state.lock();
                            mutate_selected_tts(&mut s, |tts| {
                                tts.pocket_voice = value;
                            });
                            s.save_all();
                            s.notify_ui();
                        }),
                    },
                    cx,
                );
            }),
        );
    let field = |name: &'static str| {
        div()
            .flex_1()
            .min_w(px(130.))
            .flex()
            .flex_col()
            .gap_1()
            .text_xs()
            .text_color(t.text_secondary)
            .child(name)
    };
    let link = |label: &'static str, url: &'static str| {
        fluent_btn(t, false)
            .id(label)
            .child(label)
            .on_click(move |_, _, _| {
                let _ = open::that(url);
            })
    };
    let rt_div = crate::pages::runtimes_ui::render_runtime_packs_section(
        app,
        t,
        Some("pocket-tts"),
        "pocket",
        false,
        cx,
    );
    let voice_div = group_box(t)
        .flex()
        .flex_col()
        .gap(px(8.0))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .flex_wrap()
                        .child(field("Spoken language and model").child(model))
                        .child(field("Voice").child(voice))
                        .when(st_tts::pocket::supports_int8(&tts.pocket_model), |row| {
                            row.child(
                                field("Reduce memory use").child(
                                    div()
                                        .id("pocket-quantize")
                                        .cursor_pointer()
                                        .flex()
                                        .items_center()
                                        .gap(px(8.0))
                                        .h(px(30.0))
                                        .child(fluent_switch(t, tts.pocket_quantize))
                                        .child("INT8")
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            let mut s = this.state.lock();
                                            mutate_selected_tts(&mut s, |tts| {
                                                tts.pocket_quantize = !tts.pocket_quantize;
                                            });
                                            s.save_all();
                                            drop(s);
                                            cx.notify();
                                        })),
                                ),
                            )
                        }),
                )
                .child(
                    div().text_xs().text_color(t.text_secondary).child(
                        "Choose the language of the text to read aloud. The first preview downloads weights and voice data from Hugging Face. Speech runs locally on CPU.",
                    ),
                )
                .child(
                    div()
                        .flex()
                        .gap(px(8.0))
                        .flex_wrap()
                        .child(
                            fluent_btn(t, false)
                                .id("pocket-open-models")
                                .child(fluent_icon("folder", 12.0, t.text_primary))
                                .child("Model folder")
                                .on_click(cx.listener(move |this, _, _, _| {
                                    let path = model_dir.clone();
                                    let state = this.state.clone();
                                    std::thread::spawn(move || {
                                        if let Err(err) =
                                            std::fs::create_dir_all(&path).and_then(|_| open::that(&path))
                                        {
                                            let mut s = state.lock();
                                            s.set_notice(
                                                InfoSeverity::Error,
                                                format!("Cannot open Pocket TTS models. {err}"),
                                            );
                                            s.notify_ui();
                                        }
                                    });
                                })),
                        )
                        .child(link("Model details", "https://huggingface.co/kyutai/pocket-tts"))
                        .child(link("Voice licenses", "https://huggingface.co/kyutai/tts-voices")),
                );
    (rt_div, voice_div)
}

fn mutate_selected_tts(
    s: &mut crate::state::AppState,
    f: impl FnOnce(&mut st_core::TtsStudioSettings),
) {
    let sel_id = s.settings_selected_tts_profile_id.clone();
    if let Some(prof) = s.profiles.tts_profiles.iter_mut().find(|p| p.id == sel_id) {
        let mut cur = prof.to_studio_settings();
        f(&mut cur);
        prof.sync_from_settings(&cur);
        if s.profiles.active_tts_profile_id == sel_id {
            s.config.tts_studio = cur;
        }
    } else {
        f(&mut s.config.tts_studio);
    }
}

pub(super) fn selected_tts_profile_snapshot(s: &crate::state::AppState) -> Option<st_core::TtsProfile> {
    let tab = s.settings_tts_tab;
    s.profiles
        .tts_profiles
        .iter()
        .find(|p| p.id == s.settings_selected_tts_profile_id && p.engine == tab)
        .or_else(|| s.profiles.tts_profiles.iter().find(|p| p.engine == tab))
        .cloned()
}

pub fn render_tts_studio_settings(
    app: &mut SpeechTranslateApp,
    t: FluentTheme,
    cx: &mut Context<SpeechTranslateApp>,
) -> Div {
    let (
        tab,
        tab_profiles,
        selected_prof_opt,
        tts,
        s2s,
        paths,
        onnx_ready,
        _onnx_cpu_ready,
        _onnx_gpu_ready,
        kokoro_ready,
        piper_ready,
        out_devices,
        has_el_key,
        has_oai_key,
        active_tts_label,
    ) = {
        let mut s = app.state.lock();
        let tab = s.settings_tts_tab;
        let matching: Vec<_> = s
            .profiles
            .tts_profiles
            .iter()
            .filter(|p| p.engine == tab)
            .cloned()
            .collect();
        let sel_opt = matching
            .iter()
            .find(|p| p.id == s.settings_selected_tts_profile_id)
            .cloned()
            .or_else(|| matching.first().cloned());
        if let Some(ref p) = sel_opt {
            if s.settings_selected_tts_profile_id != p.id {
                s.settings_selected_tts_profile_id = p.id.clone();
            }
        }
        let eff_tts = sel_opt
            .as_ref()
            .map(|p| p.to_studio_settings())
            .unwrap_or_else(|| {
                let mut fallback = st_core::TtsStudioSettings::default();
                fallback.active_engine = tab.engine_id().into();
                fallback
            });
        let onnx_ok = s.onnx_runtime_ready();
        let onnx_cpu_ok = st_asr::ONNX_ENABLED
            || s.runtime_packs
                .iter()
                .any(|p| p.backend == "onnx" && p.ready);
        let onnx_gpu_ok = s
            .runtime_packs
            .iter()
            .any(|p| p.id == "onnx-gpu" && p.ready);
        let kokoro_ok = s
            .registry
            .get("kokoro-82m-onnx")
            .map(|m| m.state.is_ready())
            .unwrap_or(false);
        let piper_ok = s
            .registry
            .get("piper-en-us-lessac")
            .map(|m| m.state.is_ready())
            .unwrap_or(false);
        let outs: Vec<String> = s
            .audio_devices
            .iter()
            .filter(|d| d.kind == st_audio::AudioDeviceKind::Output)
            .map(|d| d.name.clone())
            .collect();
        let prof_key_ok = sel_opt
            .as_ref()
            .is_some_and(|p| !p.api_key.trim().is_empty());
        let el_key = prof_key_ok
            || s.config
                .translator
                .cloud_api_keys
                .get("elevenlabs_api_key")
                .is_some_and(|k| !k.trim().is_empty());
        let oai_key = prof_key_ok
            || s.config
                .translator
                .cloud_api_keys
                .get("openai_api_key")
                .is_some_and(|k| !k.trim().is_empty());
        let active_lbl = s
            .profiles
            .active_tts()
            .map(|p| p.dropdown_label())
            .unwrap_or_else(|| "No active TTS profile".into());
        (
            tab,
            matching,
            sel_opt,
            eff_tts,
            s.config.s2s.clone(),
            s.paths.clone(),
            onnx_ok,
            onnx_cpu_ok,
            onnx_gpu_ok,
            kokoro_ok,
            piper_ok,
            outs,
            el_key,
            oai_key,
            active_lbl,
        )
    };
    let has_tab_profile = selected_prof_opt.is_some();

    let tts_tab = |target: st_core::TtsBackendTab, cx: &mut Context<SpeechTranslateApp>| {
        pivot_tab(t, target.label(), tab == target)
            .id(SharedString::from(format!("ttstab-{}", target.engine_id())))
            .on_click(cx.listener(move |this, _, _, cx| {
                let anim_cfg = {
                    let mut s = this.state.lock();
                    s.settings_tts_tab = target;
                    if let Some(first) = s
                        .profiles
                        .tts_profiles
                        .iter()
                        .find(|p| p.engine == target)
                        .map(|p| p.id.clone())
                    {
                        s.settings_selected_tts_profile_id = first.clone();
                        let _ = s.profiles.set_active_tts(&first);
                        s.sync_active_tts_to_config();
                    } else {
                        s.config.tts_studio.active_engine = target.engine_id().into();
                    }
                    s.save_all();
                    s.config.animations.clone()
                };
                this.load_selected_settings_profiles_into_inputs(cx);
                this.animator.trigger_tab_switch(&anim_cfg);
                cx.notify();
            }))
    };

    let tts_prof_opts: Vec<DropdownOption> = {
        let sel_id = selected_prof_opt
            .as_ref()
            .map(|p| p.id.as_str())
            .unwrap_or("");
        tab_profiles
            .iter()
            .map(|p| DropdownOption::simple(p.id.clone(), p.dropdown_label(), p.id == sel_id))
            .collect()
    };

    let cache_dir = paths.cache_dir.join("tts");
    let cache_dir_open = cache_dir.clone();
    let rt_dir = paths.runtimes_dir.join("onnx");
    let mdl_dir = paths.models_dir.join("tts");
    let rt_dir_open = rt_dir.clone();
    let mdl_dir_open = mdl_dir.clone();
    let mdl_dir_piper = mdl_dir.clone();

    let mut out_opts = vec![DropdownOption::with_icon(
        "__default__",
        "System Default Playback Device",
        "speaker",
        s2s.output_device.is_none(),
    )];
    for dev in &out_devices {
        out_opts.push(DropdownOption::with_icon(
            dev.clone(),
            dev.clone(),
            "speaker",
            s2s.output_device.as_deref() == Some(dev.as_str()),
        ));
    }
    let out_dev_lbl = s2s
        .output_device
        .as_deref()
        .unwrap_or("System Default Playback Device")
        .to_string();

    let engine = tab.engine_id();

    // Engine-specific body card(s)
    sync_preview_text(app, &tts, cx);
    let (preview_btn, preview_ready) = preview_button_for(app, t, true, true, cx);
    let active_target_label = selected_prof_opt
        .as_ref()
        .map(|p| p.dropdown_label())
        .unwrap_or_else(|| match engine {
            "pocket" => format!("Pocket TTS · {} · {}", tts.pocket_model, tts.pocket_voice),
            "system" => format!("System · {}", tts.system_voice),
            "piper" => format!("Piper-TTS · {}", tts.piper_voice_model),
            "cloud" => format!(
                "Cloud · {} · {}",
                if tts.cloud_provider == "elevenlabs" {
                    "ElevenLabs"
                } else {
                    "OpenAI"
                },
                tts.cloud_voice
            ),
            _ => format!("Kokoro-ONNX · {}", tts.default_voice),
        });
    let preview_note: Option<&'static str> = match engine {
        "pocket" => {
            if st_models::inspect_runtime_packs_with_mode(
                &paths.runtimes_dir,
                app.state.lock().config.runtime_resolution_mode,
            )
            .iter()
            .any(|p| p.id == "pocket-tts" && p.ready)
            {
                None
            } else {
                Some("Install Pocket TTS above before testing voice output.")
            }
        }
        "cloud" if !has_el_key && tts.cloud_provider == "elevenlabs" => {
            Some("Add your ElevenLabs API key in this profile or global keys before testing.")
        }
        "cloud" if tts.cloud_provider != "elevenlabs" && !has_oai_key => {
            Some("Add your OpenAI API key in this profile or global keys before testing.")
        }
        "kokoro" | "piper" => {
            Some("Synthesis backend for this engine is not yet enabled in this build.")
        }
        _ => None,
    };
    let shared_preview_card = group_box(t)
        .debug_selector(|| "tts-voice-preview".into())
        .flex()
        .flex_col()
        .gap(px(8.0))
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap(px(8.0))
                .flex_wrap()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .child(
                            div()
                                .text_xs()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(t.text_primary)
                                .child("Voice Preview"),
                        )
                        .child(badge(t.bg_control, t.text_secondary, active_target_label)),
                )
                .child(badge(
                    if preview_ready {
                        t.success_bg
                    } else {
                        t.bg_control
                    },
                    if preview_ready {
                        t.success
                    } else {
                        t.text_muted
                    },
                    if preview_ready {
                        "Ready to test"
                    } else {
                        "Unavailable"
                    },
                )),
        )
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(8.0))
                .w_full()
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.))
                        .child(app.s2s_test_input.clone()),
                )
                .child(
                    preview_btn
                        .flex_shrink_0()
                        .child(fluent_icon(
                            "play",
                            12.,
                            if preview_ready {
                                t.accent_text
                            } else {
                                t.text_muted
                            },
                        ))
                        .child(if app.state.lock().voice_preview_running {
                            "Previewing…"
                        } else {
                            "Test voice"
                        }),
                ),
        )
        .when_some(preview_note, |d, note| {
            d.child(div().text_xs().text_color(t.text_muted).child(note))
        });
    let (runtime_body, voice_body): (Option<Div>, Div) = match engine {
        "pocket" => {
            let (rt, vc) = pocket_controls(app, t, &tts, cx);
            (Some(rt), vc)
        }
        "system" => {
            const SYS_VOICES: &[&str] = &[
                "OS Default Speech Voice",
                #[cfg(target_os = "windows")]
                "Microsoft David Desktop (EN-US)",
                #[cfg(target_os = "windows")]
                "Microsoft Zira Desktop (EN-US)",
                #[cfg(target_os = "windows")]
                "Microsoft Haruka Desktop (JA-JP)",
                #[cfg(target_os = "macos")]
                "macOS Samantha / Siri",
                #[cfg(target_os = "linux")]
                "Linux speech-dispatcher / espeak-ng",
            ];
            let sys_opts: Vec<DropdownOption> = SYS_VOICES
                .iter()
                .map(|v| DropdownOption::simple(*v, *v, tts.system_voice == *v))
                .collect();
            let voice_sec = div()
                .flex()
                .flex_col()
                .gap(px(10.0))
                .child(setting_card(
                    t,
                    "speaker",
                    "Operating System Speech Engine",
                    "Uses built-in OS speech synthesis (Windows SAPI / macOS AVSpeech / Linux speech-dispatcher). Zero model downloads or API keys required.",
                    badge(t.success_bg, t.success, "Built-in · Ready"),
                ))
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
                                .child(div().w(px(140.0)).text_xs().text_color(t.text_secondary).child("System voice:"))
                                .child(
                                    combo_trigger(t, tts.system_voice.clone(), false)
                                        .id("tts-sys-voice-cb")
                                        .flex_1()
                                        .on_mouse_down(
                                            MouseButton::Left,
                                            cx.listener(move |this, ev: &MouseDownEvent, win, cx| {
                                                cx.stop_propagation();
                                                let st = this.state.clone();
                                                let st_cb = st.clone();
                                                DropdownPopupWindow::open(
                                                    st,
                                                    DropdownRequest {
                                                        screen_origin: popup_anchor_below_click(win, ev.position, 320.0),
                                                        width: 320.0,
                                                        max_height: 240.0,
                                                        searchable: true,
                                                        options: sys_opts.clone(),
                                                        on_select: Arc::new(move |val| {
                                                            let mut s = st_cb.lock();
                                                            mutate_selected_tts(&mut s, |tts| {
                                                                tts.system_voice = val;
                                                            });
                                                            s.save_all();
                                                        }),
                                                    },
                                                    cx,
                                                );
                                            }),
                                        ),
                                ),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(10.0))
                                .child(div().w(px(140.0)).text_xs().text_color(t.text_secondary).child("Speaking rate:"))
                                .child(fluent_slider(
                                    "tts-sys-rate-sl",
                                    t,
                                    ((tts.system_rate - 0.5) / 1.5).clamp(0.0, 1.0),
                                    cx.listener(|this, v: &f32, _, cx| {
                                        let mut s = this.state.lock();
                                        let r = ((0.5 + *v * 1.5) * 20.0).round() / 20.0;
                                        mutate_selected_tts(&mut s, |tts| {
                                            tts.system_rate = r;
                                        });
                                        s.config.s2s.speed = r;
                                        s.mark_save_dirty();
                                        cx.notify();
                                    }),
                                ))
                                .child(div().w(px(44.0)).text_xs().text_color(t.text_primary).child(format!("{:.2}x", tts.system_rate))),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(10.0))
                                .child(div().w(px(140.0)).text_xs().text_color(t.text_secondary).child("Voice pitch:"))
                                .child(fluent_slider(
                                    "tts-sys-pitch-sl",
                                    t,
                                    ((tts.system_pitch - 0.5) / 1.0).clamp(0.0, 1.0),
                                    cx.listener(|this, v: &f32, _, cx| {
                                        let mut s = this.state.lock();
                                        let p = ((0.5 + *v * 1.0) * 20.0).round() / 20.0;
                                        mutate_selected_tts(&mut s, |tts| {
                                            tts.system_pitch = p;
                                        });
                                        s.mark_save_dirty();
                                        cx.notify();
                                    }),
                                ))
                                .child(div().w(px(44.0)).text_xs().text_color(t.text_primary).child(format!("{:.2}x", tts.system_pitch))),
                        ),
                );
            (None, voice_sec)
        }
        "piper" => {
            const PIPER_VOICES: &[&str] = &[
                "en_US-lessac-medium",
                "en_US-amy-medium",
                "en_GB-alan-medium",
                "de_DE-thorsten-medium",
                "fr_FR-siwis-medium",
                "es_ES-davefx-medium",
                "ru_RU-dmitri-medium",
                "zh_CN-huayan-medium",
            ];
            let piper_opts: Vec<DropdownOption> = PIPER_VOICES
                .iter()
                .map(|v| DropdownOption::simple(*v, *v, tts.piper_voice_model == *v))
                .collect();
            let rt_sec = div()
                .flex()
                .flex_col()
                .gap(px(10.0))
                .child(setup_flow_banner(
                    t,
                    vec![
                        SetupFlowStep {
                            number: 1,
                            title: "ONNX Runtime".into(),
                            subtitle: if onnx_ready {
                                "Runtime ready".into()
                            } else {
                                "Install below".into()
                            },
                            status: if onnx_ready {
                                SetupStepStatus::Done
                            } else {
                                SetupStepStatus::Active
                            },
                        },
                        SetupFlowStep {
                            number: 2,
                            title: "Voice Model".into(),
                            subtitle: if piper_ready {
                                "Piper weights ready".into()
                            } else {
                                "Not downloaded".into()
                            },
                            status: if piper_ready {
                                SetupStepStatus::Done
                            } else if onnx_ready {
                                SetupStepStatus::Active
                            } else {
                                SetupStepStatus::Pending
                            },
                        },
                        SetupFlowStep {
                            number: 3,
                            title: "Model setup".into(),
                            subtitle: if onnx_ready && piper_ready {
                                "Installed. Preview unavailable in this build.".into()
                            } else {
                                "Complete steps 1 & 2".into()
                            },
                            status: if onnx_ready && piper_ready {
                                SetupStepStatus::Done
                            } else {
                                SetupStepStatus::Pending
                            },
                        },
                    ],
                ))
                .child(crate::pages::runtimes_ui::render_runtime_packs_section(
                    app,
                    t,
                    Some("onnx"),
                    "tts-piper-rt",
                    true,
                    cx,
                ));
            let voice_sec = div()
                .flex()
                .flex_col()
                .gap(px(10.0))
                .child(setting_card(
                    t,
                    "cpu",
                    "Piper-TTS Local Neural Voices (ONNX)",
                    format!(
                        "Lightweight offline VITS neural voices stored in {}. Each voice needs an `.onnx` + `.onnx.json` pair.",
                        mdl_dir.display()
                    ),
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.0))
                        .child(badge(
                            if piper_ready { t.success_bg } else { t.bg_control },
                            if piper_ready { t.success } else { t.text_muted },
                            if piper_ready { "Installed" } else { "Not downloaded" },
                        ))
                        .child(
                            fluent_btn(t, false)
                                .id("tts-piper-open-dir")
                                .h(px(26.0))
                                .on_click(move |_, _, _| {
                                    let _ = std::fs::create_dir_all(&mdl_dir_piper);
                                    let _ = open::that(&mdl_dir_piper);
                                })
                                .child("Open folder"),
                        ),
                ))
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
                                .child(div().w(px(140.0)).text_xs().text_color(t.text_secondary).child("Piper voice model:"))
                                .child(
                                    combo_trigger(t, tts.piper_voice_model.clone(), false)
                                        .id("tts-piper-voice-cb")
                                        .flex_1()
                                        .on_mouse_down(
                                            MouseButton::Left,
                                            cx.listener(move |this, ev: &MouseDownEvent, win, cx| {
                                                cx.stop_propagation();
                                                let st = this.state.clone();
                                                let st_cb = st.clone();
                                                DropdownPopupWindow::open(
                                                    st,
                                                    DropdownRequest {
                                                        screen_origin: popup_anchor_below_click(win, ev.position, 300.0),
                                                        width: 300.0,
                                                        max_height: 260.0,
                                                        searchable: true,
                                                        options: piper_opts.clone(),
                                                        on_select: Arc::new(move |val| {
                                                            let mut s = st_cb.lock();
                                                            mutate_selected_tts(&mut s, |tts| {
                                                                tts.piper_voice_model = val;
                                                            });
                                                            s.save_all();
                                                        }),
                                                    },
                                                    cx,
                                                );
                                            }),
                                        ),
                                ),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(10.0))
                                .child(div().w(px(140.0)).text_xs().text_color(t.text_secondary).child("Length scale (pace):"))
                                .child(fluent_slider(
                                    "tts-piper-len-sl",
                                    t,
                                    ((tts.piper_length_scale - 0.5) / 1.5).clamp(0.0, 1.0),
                                    cx.listener(|this, v: &f32, _, cx| {
                                        let mut s = this.state.lock();
                                        let l = ((0.5 + *v * 1.5) * 20.0).round() / 20.0;
                                        mutate_selected_tts(&mut s, |tts| {
                                            tts.piper_length_scale = l;
                                        });
                                        s.mark_save_dirty();
                                        cx.notify();
                                    }),
                                ))
                                .child(div().w(px(44.0)).text_xs().text_color(t.text_primary).child(format!("{:.2}", tts.piper_length_scale))),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(10.0))
                                .child(div().w(px(140.0)).text_xs().text_color(t.text_secondary).child("Noise scale (prosody):"))
                                .child(fluent_slider(
                                    "tts-piper-noise-sl",
                                    t,
                                    tts.piper_noise_scale.clamp(0.0, 1.0),
                                    cx.listener(|this, v: &f32, _, cx| {
                                        let mut s = this.state.lock();
                                        let n = (*v * 100.0).round() / 100.0;
                                        mutate_selected_tts(&mut s, |tts| {
                                            tts.piper_noise_scale = n;
                                        });
                                        s.mark_save_dirty();
                                        cx.notify();
                                    }),
                                ))
                                .child(div().w(px(44.0)).text_xs().text_color(t.text_primary).child(format!("{:.2}", tts.piper_noise_scale))),
                        ),
                );
            (Some(rt_sec), voice_sec)
        }
        "cloud" => {
            let is_el = tts.cloud_provider == "elevenlabs";
            let prov_lbl = if is_el {
                "ElevenLabs API"
            } else {
                "OpenAI / Compatible TTS API"
            };
            let model_opts: Vec<DropdownOption> = if is_el {
                [
                    "eleven_multilingual_v2",
                    "eleven_flash_v2_5",
                    "eleven_turbo_v2_5",
                ]
                .into_iter()
                .map(|m| DropdownOption::simple(m, m, tts.cloud_model == m))
                .collect()
            } else {
                ["gpt-4o-mini-tts", "tts-1", "tts-1-hd"]
                    .into_iter()
                    .map(|m| DropdownOption::simple(m, m, tts.cloud_model == m))
                    .collect()
            };
            let voice_opts: Vec<DropdownOption> = if is_el {
                [
                    "Rachel (21m00Tcm4TlvDq8ikWAM)",
                    "Domi (AZnzlk1XvdvUeBnXmlld)",
                    "Bella (EXAVITQu4vr4xnSDxMaL)",
                    "Antoni (ErXwobaYiN019PkySvjV)",
                    "Josh (TxGEqnHWrfWFTfGW9XjX)",
                ]
                .into_iter()
                .map(|v| DropdownOption::simple(v, v, tts.cloud_voice == v))
                .collect()
            } else {
                [
                    "alloy", "ash", "coral", "echo", "fable", "nova", "onyx", "sage", "shimmer",
                ]
                .into_iter()
                .map(|v| DropdownOption::simple(v, v, tts.cloud_voice == v))
                .collect()
            };

            let mut card = group_box(t)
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
                                .w(px(140.0))
                                .text_xs()
                                .text_color(t.text_secondary)
                                .child("Cloud provider:"),
                        )
                        .child(
                            combo_trigger(t, prov_lbl, false)
                                .id("tts-cloud-prov-cb")
                                .flex_1()
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(move |this, ev: &MouseDownEvent, win, cx| {
                                        cx.stop_propagation();
                                        let cur = this
                                            .state
                                            .lock()
                                            .config
                                            .tts_studio
                                            .cloud_provider
                                            .clone();
                                        let opts = vec![
                                            DropdownOption::simple(
                                                "elevenlabs",
                                                "ElevenLabs API",
                                                cur == "elevenlabs",
                                            ),
                                            DropdownOption::simple(
                                                "openai_tts",
                                                "OpenAI / Compatible TTS API",
                                                cur != "elevenlabs",
                                            ),
                                        ];
                                        let st = this.state.clone();
                                        let st_cb = st.clone();
                                        DropdownPopupWindow::open(
                                            st,
                                            DropdownRequest {
                                                screen_origin: popup_anchor_below_click(
                                                    win,
                                                    ev.position,
                                                    280.0,
                                                ),
                                                width: 280.0,
                                                max_height: 140.0,
                                                searchable: false,
                                                options: opts,
                                                on_select: Arc::new(move |val| {
                                                    let mut s = st_cb.lock();
                                                    mutate_selected_tts(&mut s, |tts| {
                                                        tts.cloud_provider = val.clone();
                                                        if val == "elevenlabs" {
                                                            tts.cloud_model =
                                                                "eleven_multilingual_v2".into();
                                                            tts.cloud_voice =
                                                                "Rachel (21m00Tcm4TlvDq8ikWAM)"
                                                                    .into();
                                                        } else {
                                                            tts.cloud_model =
                                                                "gpt-4o-mini-tts".into();
                                                            tts.cloud_voice = "alloy".into();
                                                        }
                                                    });
                                                    s.save_all();
                                                }),
                                            },
                                            cx,
                                        );
                                    }),
                                ),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(10.0))
                        .child(
                            div()
                                .w(px(140.0))
                                .text_xs()
                                .text_color(t.text_secondary)
                                .child("Model:"),
                        )
                        .child(
                            combo_trigger(t, tts.cloud_model.clone(), false)
                                .id("tts-cloud-model-cb")
                                .flex_1()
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
                                                    280.0,
                                                ),
                                                width: 280.0,
                                                max_height: 180.0,
                                                searchable: false,
                                                options: model_opts.clone(),
                                                on_select: Arc::new(move |val| {
                                                    let mut s = st_cb.lock();
                                                    mutate_selected_tts(&mut s, |tts| {
                                                        tts.cloud_model = val;
                                                    });
                                                    s.save_all();
                                                }),
                                            },
                                            cx,
                                        );
                                    }),
                                ),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(10.0))
                        .child(
                            div()
                                .w(px(140.0))
                                .text_xs()
                                .text_color(t.text_secondary)
                                .child("Voice:"),
                        )
                        .child(
                            combo_trigger(t, tts.cloud_voice.clone(), false)
                                .id("tts-cloud-voice-cb")
                                .flex_1()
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
                                                    280.0,
                                                ),
                                                width: 280.0,
                                                max_height: 240.0,
                                                searchable: true,
                                                options: voice_opts.clone(),
                                                on_select: Arc::new(move |val| {
                                                    let mut s = st_cb.lock();
                                                    mutate_selected_tts(&mut s, |tts| {
                                                        tts.cloud_voice = val;
                                                    });
                                                    s.save_all();
                                                }),
                                            },
                                            cx,
                                        );
                                    }),
                                ),
                        ),
                );

            if is_el {
                card = card
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(10.0))
                            .child(
                                div()
                                    .w(px(140.0))
                                    .text_xs()
                                    .text_color(t.text_secondary)
                                    .child("Voice stability:"),
                            )
                            .child(fluent_slider(
                                "tts-cloud-stab-sl",
                                t,
                                tts.cloud_stability.clamp(0.0, 1.0),
                                cx.listener(|this, v: &f32, _, cx| {
                                    let mut s = this.state.lock();
                                    let val = (*v * 100.0).round() / 100.0;
                                    mutate_selected_tts(&mut s, |tts| {
                                        tts.cloud_stability = val;
                                    });
                                    s.mark_save_dirty();
                                    cx.notify();
                                }),
                            ))
                            .child(
                                div()
                                    .w(px(44.0))
                                    .text_xs()
                                    .text_color(t.text_primary)
                                    .child(format!("{:.0}%", tts.cloud_stability * 100.0)),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(10.0))
                            .child(
                                div()
                                    .w(px(140.0))
                                    .text_xs()
                                    .text_color(t.text_secondary)
                                    .child("Similarity boost:"),
                            )
                            .child(fluent_slider(
                                "tts-cloud-sim-sl",
                                t,
                                tts.cloud_similarity.clamp(0.0, 1.0),
                                cx.listener(|this, v: &f32, _, cx| {
                                    let mut s = this.state.lock();
                                    let val = (*v * 100.0).round() / 100.0;
                                    mutate_selected_tts(&mut s, |tts| {
                                        tts.cloud_similarity = val;
                                    });
                                    s.mark_save_dirty();
                                    cx.notify();
                                }),
                            ))
                            .child(
                                div()
                                    .w(px(44.0))
                                    .text_xs()
                                    .text_color(t.text_primary)
                                    .child(format!("{:.0}%", tts.cloud_similarity * 100.0)),
                            ),
                    );
            } else {
                card = card.child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(10.0))
                        .child(
                            div()
                                .w(px(140.0))
                                .text_xs()
                                .text_color(t.text_secondary)
                                .child("Speaking speed:"),
                        )
                        .child(fluent_slider(
                            "tts-cloud-spd-sl",
                            t,
                            ((tts.speaking_speed - 0.5) / 1.5).clamp(0.0, 1.0),
                            cx.listener(|this, v: &f32, _, cx| {
                                let mut s = this.state.lock();
                                let spd = ((0.5 + *v * 1.5) * 20.0).round() / 20.0;
                                mutate_selected_tts(&mut s, |tts| {
                                    tts.speaking_speed = spd;
                                });
                                s.config.s2s.speed = spd;
                                s.mark_save_dirty();
                                cx.notify();
                            }),
                        ))
                        .child(
                            div()
                                .w(px(44.0))
                                .text_xs()
                                .text_color(t.text_primary)
                                .child(format!("{:.2}x", tts.speaking_speed)),
                        ),
                );
            }

            let key_ok = if is_el { has_el_key } else { has_oai_key };
            let voice_sec = div()
                .flex()
                .flex_col()
                .gap(px(10.0))
                .child(setting_card(
                    t,
                    "globe",
                    "Cloud TTS API Credentials",
                    if is_el {
                        "Uses this profile's API key override, or falls back to `elevenlabs_api_key` in global cloud keys."
                    } else {
                        "Uses this profile's API key override, or falls back to `openai_api_key` for `/audio/speech` synthesis."
                    },
                    badge(
                        if key_ok { t.success_bg } else { rgba(0xf59e0b22) },
                        if key_ok { t.success } else { t.warning },
                        if key_ok { "API Key Set" } else { "API Key Required" },
                    ),
                ))
                .child(card);
            (None, voice_sec)
        }
        // Default: Kokoro-ONNX (Local)
        _ => {
            const KOKORO_VOICES: &[&str] = &[
                "af_heart (English US Female)",
                "af_bella (English US Female)",
                "am_michael (English US Male)",
                "bf_emma (English UK Female)",
                "jf_alpha (Japanese Female)",
                "jf_gongitsune (Japanese Female)",
                "jm_kumo (Japanese Male)",
                "zf_xiaobei (Chinese Female)",
                "ef_dora (Spanish Female)",
                "ff_siwis (French Female)",
            ];
            let voice_opts: Vec<DropdownOption> = KOKORO_VOICES
                .iter()
                .map(|v| DropdownOption::simple(*v, *v, tts.default_voice == *v))
                .collect();

            let rt_sec = div()
                .flex()
                .flex_col()
                .gap(px(10.0))
                .child(setup_flow_banner(
                    t,
                    vec![
                        SetupFlowStep {
                            number: 1,
                            title: "ONNX Runtime".into(),
                            subtitle: if onnx_ready {
                                "Runtime ready".into()
                            } else {
                                "Install below".into()
                            },
                            status: if onnx_ready {
                                SetupStepStatus::Done
                            } else {
                                SetupStepStatus::Active
                            },
                        },
                        SetupFlowStep {
                            number: 2,
                            title: "Kokoro Weights".into(),
                            subtitle: if kokoro_ready {
                                "Weights ready".into()
                            } else {
                                "Not downloaded".into()
                            },
                            status: if kokoro_ready {
                                SetupStepStatus::Done
                            } else if onnx_ready {
                                SetupStepStatus::Active
                            } else {
                                SetupStepStatus::Pending
                            },
                        },
                        SetupFlowStep {
                            number: 3,
                            title: "Model setup".into(),
                            subtitle: if onnx_ready && kokoro_ready {
                                "Installed. Preview unavailable in this build.".into()
                            } else {
                                "Complete steps 1 & 2".into()
                            },
                            status: if onnx_ready && kokoro_ready {
                                SetupStepStatus::Done
                            } else {
                                SetupStepStatus::Pending
                            },
                        },
                    ],
                ))
                .child(crate::pages::runtimes_ui::render_runtime_packs_section(
                    app,
                    t,
                    Some("onnx"),
                    "tts-kokoro-rt",
                    true,
                    cx,
                ));
            let voice_sec = div()
                .flex()
                .flex_col()
                .gap(px(10.0))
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
                                        .text_color(t.text_primary)
                                        .child("Local ONNX Runtime & Kokoro Weights"),
                                )
                                .child(badge(
                                    if kokoro_ready && onnx_ready {
                                        t.success_bg
                                    } else {
                                        t.bg_control
                                    },
                                    if kokoro_ready && onnx_ready {
                                        t.success
                                    } else {
                                        t.text_muted
                                    },
                                    if kokoro_ready {
                                        "Weights Ready"
                                    } else {
                                        "Not Downloaded"
                                    },
                                )),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .justify_between()
                                .text_xs()
                                .child(
                                    div()
                                        .text_color(t.text_secondary)
                                        .child(format!("Runtime folder: {}", rt_dir.display())),
                                )
                                .child(
                                    fluent_btn(t, false)
                                        .id("tts-open-rt")
                                        .h(px(26.0))
                                        .on_click(move |_, _, _| {
                                            let _ = open::that(&rt_dir_open);
                                        })
                                        .child("Open folder"),
                                ),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .justify_between()
                                .text_xs()
                                .child(
                                    div()
                                        .text_color(t.text_secondary)
                                        .child(format!("Model folder: {}", mdl_dir.display())),
                                )
                                .child(
                                    fluent_btn(t, false)
                                        .id("tts-open-mdl")
                                        .h(px(26.0))
                                        .on_click(move |_, _, _| {
                                            let _ = open::that(&mdl_dir_open);
                                        })
                                        .child("Open folder"),
                                ),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(10.0))
                                .child(
                                    div()
                                        .w(px(140.0))
                                        .text_xs()
                                        .text_color(t.text_secondary)
                                        .child("Kokoro model variant:"),
                                )
                                .child(
                                    combo_trigger(t, tts.kokoro_variant.clone(), false)
                                        .id("tts-variant-cb")
                                        .flex_1()
                                        .on_mouse_down(
                                            MouseButton::Left,
                                            cx.listener(
                                                move |this, ev: &MouseDownEvent, win, cx| {
                                                    cx.stop_propagation();
                                                    let cur = this
                                                        .state
                                                        .lock()
                                                        .config
                                                        .tts_studio
                                                        .kokoro_variant
                                                        .clone();
                                                    let opts = [
                                                    "Kokoro v1.0 (FP32 · Full Quality) (~310 MB)",
                                                    "Kokoro v1.0 (FP16 · Balanced) (~169 MB)",
                                                    "Kokoro v1.0 (INT8 · Compact) (~88 MB)",
                                                ]
                                                .into_iter()
                                                .map(|v| DropdownOption::simple(v, v, cur == v))
                                                .collect();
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
                                                            max_height: 160.0,
                                                            searchable: false,
                                                            options: opts,
                                                            on_select: Arc::new(move |val| {
                                                                let mut s = st_cb.lock();
                                                                mutate_selected_tts(
                                                                    &mut s,
                                                                    |tts| {
                                                                        tts.kokoro_variant = val;
                                                                    },
                                                                );
                                                                s.save_all();
                                                            }),
                                                        },
                                                        cx,
                                                    );
                                                },
                                            ),
                                        ),
                                ),
                        ),
                )
                .child(
                    group_box(t)
                        .flex()
                        .flex_col()
                        .gap(px(10.0))
                        .child(
                            div()
                                .text_xs()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(t.text_primary)
                                .child("Kokoro Voice & Synthesis"),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(10.0))
                                .child(
                                    div()
                                        .w(px(140.0))
                                        .text_xs()
                                        .text_color(t.text_secondary)
                                        .child("Kokoro voice:"),
                                )
                                .child(
                                    combo_trigger(t, tts.default_voice.clone(), false)
                                        .id("tts-voice-cb")
                                        .flex_1()
                                        .on_mouse_down(
                                            MouseButton::Left,
                                            cx.listener(
                                                move |this, ev: &MouseDownEvent, win, cx| {
                                                    cx.stop_propagation();
                                                    let st = this.state.clone();
                                                    let st_cb = st.clone();
                                                    DropdownPopupWindow::open(
                                                        st,
                                                        DropdownRequest {
                                                            screen_origin: popup_anchor_below_click(
                                                                win,
                                                                ev.position,
                                                                300.0,
                                                            ),
                                                            width: 300.0,
                                                            max_height: 280.0,
                                                            searchable: true,
                                                            options: voice_opts.clone(),
                                                            on_select: Arc::new(move |val| {
                                                                let mut s = st_cb.lock();
                                                                mutate_selected_tts(
                                                                    &mut s,
                                                                    |tts| {
                                                                        tts.default_voice = val;
                                                                    },
                                                                );
                                                                s.save_all();
                                                            }),
                                                        },
                                                        cx,
                                                    );
                                                },
                                            ),
                                        ),
                                ),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(10.0))
                                .child(
                                    div()
                                        .w(px(140.0))
                                        .text_xs()
                                        .text_color(t.text_secondary)
                                        .child("Phonemizer language:"),
                                )
                                .child(
                                    combo_trigger(t, tts.phonemizer_lang.clone(), false)
                                        .id("tts-phon-cb")
                                        .flex_1()
                                        .on_mouse_down(
                                            MouseButton::Left,
                                            cx.listener(
                                                move |this, ev: &MouseDownEvent, win, cx| {
                                                    cx.stop_propagation();
                                                    let cur = this
                                                        .state
                                                        .lock()
                                                        .config
                                                        .tts_studio
                                                        .phonemizer_lang
                                                        .clone();
                                                    let opts = [
                                                        "Automatic (match text and voice)",
                                                        "English (US)",
                                                        "English (UK)",
                                                        "Japanese",
                                                        "Chinese (Mandarin)",
                                                        "Spanish",
                                                        "French",
                                                    ]
                                                    .into_iter()
                                                    .map(|v| DropdownOption::simple(v, v, cur == v))
                                                    .collect();
                                                    let st = this.state.clone();
                                                    let st_cb = st.clone();
                                                    DropdownPopupWindow::open(
                                                        st,
                                                        DropdownRequest {
                                                            screen_origin: popup_anchor_below_click(
                                                                win,
                                                                ev.position,
                                                                280.0,
                                                            ),
                                                            width: 280.0,
                                                            max_height: 240.0,
                                                            searchable: false,
                                                            options: opts,
                                                            on_select: Arc::new(move |val| {
                                                                let mut s = st_cb.lock();
                                                                mutate_selected_tts(
                                                                    &mut s,
                                                                    |tts| {
                                                                        tts.phonemizer_lang = val;
                                                                    },
                                                                );
                                                                s.save_all();
                                                            }),
                                                        },
                                                        cx,
                                                    );
                                                },
                                            ),
                                        ),
                                ),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(10.0))
                                .child(
                                    div()
                                        .w(px(140.0))
                                        .text_xs()
                                        .text_color(t.text_secondary)
                                        .child("Speaking speed:"),
                                )
                                .child(fluent_slider(
                                    "tts-kokoro-spd-sl",
                                    t,
                                    ((tts.speaking_speed - 0.5) / 1.5).clamp(0.0, 1.0),
                                    cx.listener(|this, v: &f32, _, cx| {
                                        let mut s = this.state.lock();
                                        let spd = ((0.5 + *v * 1.5) * 20.0).round() / 20.0;
                                        mutate_selected_tts(&mut s, |tts| {
                                            tts.speaking_speed = spd;
                                        });
                                        s.config.s2s.speed = spd;
                                        s.mark_save_dirty();
                                        cx.notify();
                                    }),
                                ))
                                .child(
                                    div()
                                        .w(px(44.0))
                                        .text_xs()
                                        .text_color(t.text_primary)
                                        .child(format!("{:.2}x", tts.speaking_speed)),
                                ),
                        ),
                );
            (Some(rt_sec), voice_sec)
        }
    };

    div()
        .flex()
        .flex_col()
        .gap(px(12.0))
        .child(settings_page_header(
            t,
            "Text-to-Speech & Speech-to-Speech",
            "Choose a voice and where to play speech. The selected engine is also used for voice previews.",
            fluent_btn(t, false)
                .id("tts-reset-def")
                .h(px(28.0))
                .on_click(cx.listener(|this, _, _, cx| {
                    this.state.lock().request_confirm(
                        "Reset TTS & S2S Defaults?",
                        "Reset active TTS engine, selected voices, speaking speed, and cloud tuning parameters back to defaults?",
                        "Reset Defaults",
                        true,
                        |s| {
                            let tab = s.settings_tts_tab;
                            let sel_id = s.settings_selected_tts_profile_id.clone();
                            if let Some(p) = s.profiles.tts_profiles.iter_mut().find(|x| x.id == sel_id) {
                                let fresh = st_core::TtsProfile::from_engine(p.id.clone(), p.name.clone(), tab);
                                p.settings = fresh.settings;
                                p.voice = fresh.voice;
                                p.compute_device = fresh.compute_device;
                                p.speed = fresh.speed;
                            }
                            s.sync_active_tts_to_config();
                            s.config.s2s.speed = 1.0;
                            s.save_all();
                            s.set_notice(InfoSeverity::Info, "TTS & S2S settings reset to defaults.");
                        },
                    );
                    cx.notify();
                }))
                .child("Reset Defaults"),
        ))
        // Shared output settings (apply across all TTS engines)
        .child(
            group_box(t)
                .flex()
                .flex_col()
                .gap(px(10.0))
                .child(div().text_xs().font_weight(FontWeight::SEMIBOLD).text_color(t.text_primary).child("Speech-to-Speech Output"))
                .child(setting_card(
                    t,
                    "headphones",
                    "Live Speech-to-Speech Dubbing",
                    "Automatically speak live translated subtitles through the chosen playback device.",
                    div()
                        .id("tts-s2s-sw")
                        .on_click(cx.listener(|this, _, _, cx| {
                            let mut s = this.state.lock();
                            s.config.s2s.enabled = !s.config.s2s.enabled;
                            s.save_all();
                            cx.notify();
                        }))
                        .child(fluent_switch(t, s2s.enabled)),
                ).locate(app,t,"live-speech-to-speech-dubbing"))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(10.0))
                        .child(div().w(px(140.0)).text_xs().text_color(t.text_secondary).child("Playback device:"))
                        .child(
                            combo_trigger_with_leading(
                                t,
                                Some(fluent_icon("speaker", 13.0, t.accent).into_any_element()),
                                out_dev_lbl,
                                false,
                            )
                            .id("tts-out-dev-cb")
                            .flex_1()
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |this, ev: &MouseDownEvent, win, cx| {
                                    cx.stop_propagation();
                                    let st = this.state.clone();
                                    let st_cb = st.clone();
                                    DropdownPopupWindow::open(
                                        st,
                                        DropdownRequest {
                                            screen_origin: popup_anchor_below_click(win, ev.position, 320.0),
                                            width: 320.0,
                                            max_height: 240.0,
                                            searchable: true,
                                            options: out_opts.clone(),
                                            on_select: Arc::new(move |val| {
                                                let mut s = st_cb.lock();
                                                s.config.s2s.output_device = if val == "__default__" {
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
        // Saved Speech Audio Cache Bar
        .child(setting_card(
            t,
            "storage",
            "Saved speech audio cache",
            format!("Cached WAV clips stored under {}", cache_dir.display()),
            div()
                .flex()
                .items_center()
                .gap(px(6.0))
                .child(
                    fluent_btn(t, false)
                        .id("tts-clear-cache")
                        .h(px(26.0))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            let _ = std::fs::remove_dir_all(&cache_dir);
                            let _ = std::fs::create_dir_all(&cache_dir);
                            this.state
                                .lock()
                                .set_notice(InfoSeverity::Info, "Cleared TTS audio cache.");
                            cx.notify();
                        }))
                        .child("Clear cache"),
                )
                .child(
                    fluent_btn(t, false)
                        .id("tts-open-cache")
                        .h(px(26.0))
                        .on_click(move |_, _, _| {
                            let _ = std::fs::create_dir_all(&cache_dir_open);
                            let _ = open::that(&cache_dir_open);
                        })
                        .child(fluent_icon("folder", 12.0, t.text_primary)),
                ),
        ).locate(app,t,"saved-speech-audio-cache"))
        // Horizontal Engine Tabs (distinct voice settings per engine)
        .child(
            div().locate(app,t,"voice-engine")
                .flex()
                .border_b_1()
                .border_color(t.border_subtle)
                .flex_wrap()
                .child(tts_tab(st_core::TtsBackendTab::System, cx))
                .child(tts_tab(st_core::TtsBackendTab::Pocket, cx))
                .child(tts_tab(st_core::TtsBackendTab::Kokoro, cx))
                .child(tts_tab(st_core::TtsBackendTab::Piper, cx))
                .child(tts_tab(st_core::TtsBackendTab::Cloud, cx)),
        )
        // Selected engine's runtime setup (before profile card)
        .when_some(runtime_body, |d, rt| d.child(rt))
        // Per-Engine TTS / S2S Profile Chooser Card (located after runtime settings)
        .child({
            let sel_id_dup = selected_prof_opt
                .as_ref()
                .map(|p| p.id.clone())
                .unwrap_or_default();
            let sel_id_del = sel_id_dup.clone();
            let sel_id_rt = sel_id_dup.clone();
            let delete_name = selected_prof_opt
                .as_ref()
                .map(|p| p.name.clone())
                .unwrap_or_default();
            let sel_label = selected_prof_opt
                .as_ref()
                .map(|p| p.dropdown_label())
                .unwrap_or_else(|| format!("No {} profile", tab.label()));
            let cur_cur_tab = tab;

            group_box(t)
                .flex()
                .flex_col()
                .gap(px(10.0))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap(px(8.0))
                        .flex_wrap()
                        .child(
                            div()
                                .text_xs()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(t.text_primary)
                                .child(format!("{} profiles", tab.label())),
                        )
                        .child(badge(
                            t.bg_control,
                            t.text_secondary,
                            format!("Active: {active_tts_label}"),
                        )),
                )
                .when(!has_tab_profile, |d| {
                    d.child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap(px(12.0))
                            .flex_wrap()
                            .child(
                                div()
                                    .flex_1()
                                    .min_w(px(200.0))
                                    .text_xs()
                                    .text_color(t.text_secondary)
                                    .child(format!(
                                        "No {} profiles yet. Add one to save voice settings and select it in Live Transcribe & S2S.",
                                        tab.label()
                                    )),
                            )
                            .child(
                                fluent_btn(t, true)
                                    .id("s-tts-prof-add-empty")
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        {
                                            let mut s = this.state.lock();
                                            let n = s.profiles.tts_profiles.len() + 1;
                                            let id = format!("tts-profile-{n}");
                                            let mut prof = st_core::TtsProfile::from_engine(
                                                id.clone(),
                                                format!("{} {n}", cur_cur_tab.short_tag()),
                                                cur_cur_tab,
                                            );
                                            if cur_cur_tab != st_core::TtsBackendTab::Cloud {
                                                prof.runtime_pack_id.clear();
                                            }
                                            s.profiles.add_tts_profile(prof);
                                            s.settings_selected_tts_profile_id = id;
                                            s.sync_active_tts_to_config();
                                            s.save_all();
                                        }
                                        this.load_selected_settings_profiles_into_inputs(cx);
                                        cx.notify();
                                    }))
                                    .child(fluent_icon("plus", 12.0, t.accent_text))
                                    .child(format!("Add {} profile", tab.short_tag())),
                            ),
                    )
                })
                .when(has_tab_profile, |d| {
                    d.child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(6.0))
                            .child(
                                div().flex_1().child(
                                    combo_trigger(t, sel_label, false)
                                        .id("s-tts-prof-cb")
                                        .debug_selector(|| "s-tts-prof-cb".into())
                                        .w_full()
                                        .on_mouse_down(
                                            MouseButton::Left,
                                            cx.listener(move |this, ev: &MouseDownEvent, win, cx| {
                                                cx.stop_propagation();
                                                let st = this.state.clone();
                                                let st_cb = st.clone();
                                                let opts = tts_prof_opts.clone();
                                                DropdownPopupWindow::open(
                                                    st,
                                                    DropdownRequest {
                                                        screen_origin: popup_anchor_below_click(
                                                            win,
                                                            ev.position,
                                                            300.0,
                                                        ),
                                                        width: 300.0,
                                                        max_height: 280.0,
                                                        searchable: true,
                                                        options: opts,
                                                        on_select: Arc::new(move |pid| {
                                                            let mut s = st_cb.lock();
                                                            s.settings_selected_tts_profile_id =
                                                                pid.clone();
                                                            let _ = s.profiles.set_active_tts(&pid);
                                                            s.sync_active_tts_to_config();
                                                            s.save_all();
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
                                    .id("s-tts-prof-add")
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        {
                                            let mut s = this.state.lock();
                                            let n = s.profiles.tts_profiles.len() + 1;
                                            let id = format!("tts-profile-{n}");
                                            let mut prof = st_core::TtsProfile::from_engine(
                                                id.clone(),
                                                format!("Custom {} {n}", cur_cur_tab.short_tag()),
                                                cur_cur_tab,
                                            );
                                            if cur_cur_tab != st_core::TtsBackendTab::Cloud {
                                                prof.runtime_pack_id.clear();
                                            }
                                            s.profiles.add_tts_profile(prof);
                                            s.settings_selected_tts_profile_id = id;
                                            s.sync_active_tts_to_config();
                                            s.save_all();
                                        }
                                        this.load_selected_settings_profiles_into_inputs(cx);
                                        cx.notify();
                                    }))
                                    .child(fluent_icon("plus", 12.0, t.text_primary))
                                    .child("Add"),
                            )
                            .child(guarded_icon_btn(
                                t,
                                "s-tts-prof-dup",
                                "copy",
                                false,
                                ActionGuard::ready("Duplicate selected TTS profile"),
                                cx.listener(move |this, _, _, cx| {
                                    {
                                        let mut s = this.state.lock();
                                        if let Ok(copy) =
                                            s.profiles.duplicate_tts_profile(&sel_id_dup)
                                        {
                                            s.settings_selected_tts_profile_id = copy.id.clone();
                                            let _ = s.profiles.set_active_tts(&copy.id);
                                            s.sync_active_tts_to_config();
                                            s.save_all();
                                        }
                                    }
                                    this.load_selected_settings_profiles_into_inputs(cx);
                                    cx.notify();
                                }),
                            ))
                            .child(guarded_icon_btn(
                                t,
                                "s-tts-prof-del",
                                "trash",
                                false,
                                ActionGuard::ready("Delete selected TTS profile"),
                                cx.listener(move |this, _, _, cx| {
                                    let del_id = sel_id_del.clone();
                                    let tab_del = cur_cur_tab;
                                    this.state.lock().request_confirm(
                                        "Delete TTS profile?",
                                        format!("Delete the profile “{delete_name}”? Downloaded runtimes and models will be kept."),
                                        "Delete",
                                        true,
                                        move |s| {
                                            if let Err(e) = s.profiles.delete_tts_profile(&del_id) {
                                                s.set_notice(InfoSeverity::Warning, e.to_string());
                                            } else {
                                                s.settings_selected_tts_profile_id = s
                                                    .profiles
                                                    .tts_profiles
                                                    .iter()
                                                    .find(|p| p.engine == tab_del)
                                                    .or_else(|| s.profiles.tts_profiles.first())
                                                    .map(|p| p.id.clone())
                                                    .unwrap_or_default();
                                                s.sync_active_tts_to_config();
                                                s.save_all();
                                            }
                                        },
                                    );
                                    cx.notify();
                                }),
                            )),
                    )
                    .child(prx_row(t, "Profile name:", app.tts_prof_name_input.clone()))
                    .child({
                        let cur_rt = selected_prof_opt
                            .as_ref()
                            .map(|p| p.runtime_pack_id.clone())
                            .unwrap_or_default();
                        let rt_options = app.state.lock().tts_profile_runtime_options(tab);
                        let selected_rt = rt_options.iter().find(|(id, _, _, _)| id == &cur_rt);
                        let rt_missing = tab != st_core::TtsBackendTab::Cloud
                            && (cur_rt.trim().is_empty() || selected_rt.is_none());
                        let rt_ready = selected_rt.is_some_and(|(_, _, _, ok)| *ok);
                        let rt_label = selected_rt
                            .map(|(_, lbl, _, _)| lbl.clone())
                            .unwrap_or_else(|| "Select runtime (required)…".into());
                        let rt_dropdown_opts: Vec<DropdownOption> = rt_options
                            .iter()
                            .map(|(id, lbl, _, ok)| {
                                DropdownOption::with_sub(
                                    id.clone(),
                                    lbl.clone(),
                                    if *ok { "Ready" } else { "Not installed" },
                                    id == &cur_rt,
                                )
                            })
                            .collect();
                        let rt_lookup = rt_options.clone();
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(6.0))
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(10.0))
                                    .flex_wrap()
                                    .child(
                                        div()
                                            .w(px(110.0))
                                            .flex_shrink_0()
                                            .text_xs()
                                            .text_color(t.text_secondary)
                                            .child("Runtime (required):"),
                                    )
                                    .child(
                                        combo_trigger(t, rt_label, false)
                                            .id("tts-prof-runtime-cb")
                                            .debug_selector(|| "tts-prof-runtime-cb".into())
                                            .w(px(280.0))
                                            .h(px(28.0))
                                            .when(rt_missing, |el| el.border_color(t.warning))
                                            .on_mouse_down(
                                                MouseButton::Left,
                                                cx.listener(move |this, ev: &MouseDownEvent, win, cx| {
                                                    cx.stop_propagation();
                                                    let st = this.state.clone();
                                                    let st_cb = st.clone();
                                                    let pid_cb = sel_id_rt.clone();
                                                    let lookup = rt_lookup.clone();
                                                    DropdownPopupWindow::open(
                                                        st,
                                                        DropdownRequest {
                                                            screen_origin: popup_anchor_below_click(
                                                                win,
                                                                ev.position,
                                                                310.0,
                                                            ),
                                                            width: 310.0,
                                                            max_height: 240.0,
                                                            searchable: false,
                                                            options: rt_dropdown_opts.clone(),
                                                            on_select: Arc::new(move |val| {
                                                                let mut s = st_cb.lock();
                                                                if let Some(p) = s
                                                                    .profiles
                                                                    .tts_profiles
                                                                    .iter_mut()
                                                                    .find(|x| x.id == pid_cb)
                                                                {
                                                                    p.runtime_pack_id = val.clone();
                                                                    if let Some((_, _, dev, _)) =
                                                                        lookup.iter().find(|(id, _, _, _)| id == &val)
                                                                    {
                                                                        p.compute_device = dev.clone();
                                                                        p.settings.compute_device = dev.clone();
                                                                    }
                                                                }
                                                                s.sync_active_tts_to_config();
                                                                s.save_all();
                                                                s.notify_ui();
                                                            }),
                                                        },
                                                        cx,
                                                    );
                                                }),
                                            ),
                                    )
                                    .child(if rt_missing {
                                        badge(rgba(0xf59e0b24), t.warning, "Required")
                                    } else if rt_ready {
                                        badge(t.success_bg, t.success, "Ready")
                                    } else {
                                        badge(rgba(0xf59e0b24), t.warning, "Not installed")
                                    }),
                            )
                            .when(rt_missing, |col| {
                                col.child(
                                    div()
                                        .pl(px(120.0))
                                        .text_size(px(11.0))
                                        .text_color(t.warning)
                                        .child("Choose a runtime above before using this TTS profile."),
                                )
                            })
                            .when(!rt_missing && !rt_ready, |col| {
                                col.child(
                                    div()
                                        .pl(px(120.0))
                                        .text_size(px(11.0))
                                        .text_color(t.warning)
                                        .child("This runtime is not ready yet. Install or verify it below."),
                                )
                            })
                    })
                    .when(tab == st_core::TtsBackendTab::Cloud, |d| {
                        d.child(prx_row(t, "Base URL:", app.tts_prof_url_input.clone()))
                            .child(prx_row(t, "API Key:", app.tts_prof_key_input.clone()))
                    })
                    .child(
                        div()
                            .flex()
                            .justify_end()
                            .child(
                                fluent_btn(t, true)
                                    .id("s-tts-prof-save")
                                    .h(px(26.0))
                                    .px(px(12.0))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.save_tts_profile_inputs(cx);
                                        cx.notify();
                                    }))
                                    .child("Save Profile"),
                            ),
                    )
                })
        })
        // Selected engine's model & voice settings (directly above Voice Preview)
        .child(voice_body)
        // Consistent Voice Preview anchored at the very bottom beneath the active tab's voice settings
        .child(shared_preview_card)
}

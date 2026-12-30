use super::tts_studio::{effective_preview_lang, selected_tts_profile_snapshot};
use crate::app_view::SpeechTranslateApp;
use crate::dropdown_window::{
    DropdownOption, DropdownPopupWindow, DropdownRequest, popup_anchor_below_click,
};
use crate::fluent::*;
use crate::state::InfoSeverity;
use gpui::prelude::FluentBuilder;
use gpui::*;
use st_translate::translate_texts;
use std::sync::Arc;
use std::time::Instant;

pub(in crate::pages) fn translator_test_sample(code: &str) -> &'static str {
    let norm = code
        .split(['-', '_', ' '])
        .next()
        .unwrap_or_default()
        .to_ascii_lowercase();
    match norm.as_str() {
        "nl" => "Hallo, hoe gaat het vandaag?",
        "fr" | "fra" => "Bonjour, comment allez-vous aujourd'hui ?",
        "de" => "Hallo, wie geht es Ihnen heute?",
        "it" => "Ciao, come stai oggi?",
        "pt" => "Olá, como você está hoje?",
        "es" | "spa" => "Hola, ¿cómo estás hoy?",
        "ja" | "jp" => "こんにちは、今日はお元気ですか？",
        "zh" | "cht" => "你好，你今天过得怎么样？",
        "yue" => "你好，你今日過得點呀？",
        "ko" | "kor" => "안녕하세요, 오늘 기분이 어떠세요?",
        "id" => "Halo, apa kabar hari ini?",
        "ms" => "Hai, apa khabar hari ini?",
        "ru" => "Привет, как у тебя сегодня дела?",
        "uk" => "Привіт, як у тебе сьогодні справи?",
        "ar" | "ara" => "مرحبًا، كيف حالك اليوم؟",
        "hi" => "नमस्ते, आज आप कैसे हैं?",
        "tr" => "Merhaba, bugün nasılsınız?",
        "vi" => "Xin chào, hôm nay bạn thế nào?",
        "th" => "สวัสดี วันนี้คุณเป็นอย่างไรบ้าง",
        "pl" => "Cześć, jak się dzisiaj masz?",
        "sv" => "Hej, hur mår du idag?",
        "nb" | "no" | "nn" => "Hei, hvordan har du det i dag?",
        "da" | "dan" => "Hej, hvordan har du det i dag?",
        "fi" => "Hei, mitä sinulle kuuluu tänään?",
        "el" => "Γεια σας, πώς είστε σήμερα;",
        "cs" => "Ahoj, jak se dnes máš?",
        "ro" => "Bună, ce mai faci astăzi?",
        "hu" => "Szia, hogy vagy ma?",
        "fil" | "tl" => "Kumusta, kumusta ka ngayon?",
        "he" => "שלום, מה שלומך היום?",
        "fa" => "سلام، امروز حالتان چطور است؟",
        _ => "Hello, how are you today?",
    }
}

fn is_default_tl_sample(text: &str) -> bool {
    let trimmed = text.trim();
    trimmed.is_empty()
        || matches!(
            trimmed,
            "Hello, how are you today?"
                | "Hallo, hoe gaat het vandaag?"
                | "Bonjour, comment allez-vous aujourd'hui ?"
                | "Hallo, wie geht es Ihnen heute?"
                | "Ciao, come stai oggi?"
                | "Olá, como você está hoje?"
                | "Hola, ¿cómo estás hoy?"
                | "こんにちは、今日はお元気ですか？"
                | "你好，你今天过得怎么样？"
                | "你好，你今日過得點呀？"
                | "안녕하세요, 오늘 기분이 어떠세요?"
                | "Halo, apa kabar hari ini?"
                | "Hai, apa khabar hari ini?"
                | "Привет, как у тебя сегодня дела?"
                | "Привіт, як у тебе сьогодні справи?"
                | "مرحبًا، كيف حالك اليوم؟"
                | "नमस्ते, आज आप कैसे हैं?"
                | "Merhaba, bugün nasılsınız?"
                | "Xin chào, hôm nay bạn thế nào?"
                | "สวัสดี วันนี้คุณเป็นอย่างไรบ้าง"
                | "Cześć, jak się dzisiaj masz?"
                | "Hej, hur mår du idag?"
                | "Hei, hvordan har du det i dag?"
                | "Hej, hvordan har du det i dag?"
                | "Hei, mitä sinulle kuuluu tänään?"
                | "Γεια σας, πώς είστε σήμερα;"
                | "Ahoj, jak se dnes máš?"
                | "Bună, ce mai faci astăzi?"
                | "Szia, hogy vagy ma?"
                | "Kumusta, kumusta ka ngayon?"
                | "שלום, מה שלומך היום?"
                | "سلام، امروز حالتان چطور است؟"
        )
}

pub fn render_translator_tester_card(
    app: &mut SpeechTranslateApp,
    t: FluentTheme,
    cx: &mut Context<SpeechTranslateApp>,
) -> Div {
    let (eng_id, from_code, to_code, from_disp, to_disp, output, latency, entries, langs, fixed) = {
        let s = app.state.lock();
        let method_langs = s.languages_for_translator_id(&s.tl_test_engine);
        (
            s.tl_test_engine.clone(),
            s.tl_test_from.clone(),
            s.tl_test_to.clone(),
            s.language_display(&s.tl_test_from),
            s.language_display(&s.tl_test_to),
            s.tl_test_output.clone(),
            s.tl_test_latency_ms,
            s.translator_combobox_entries(),
            method_langs,
            s.fixed_nmt_pair(&s.tl_test_engine),
        )
    };

    let eng_label = entries
        .iter()
        .find(|(id, _)| id == &eng_id)
        .map(|(_, l)| l.clone())
        .unwrap_or_else(|| eng_id.clone());

    let eng_opts: Vec<DropdownOption> = entries
        .iter()
        .map(|(id, lbl)| DropdownOption::simple(id.clone(), lbl.clone(), *id == eng_id))
        .collect();
    let from_opts: Vec<DropdownOption> = langs
        .iter()
        .filter(|l| fixed.as_ref().is_none_or(|(a, _)| l.code == *a))
        .map(|l| {
            DropdownOption::simple(
                l.code.clone(),
                l.display_label(),
                l.code.eq_ignore_ascii_case(&from_code),
            )
        })
        .collect();
    let to_opts: Vec<DropdownOption> = langs
        .iter()
        .filter(|l| {
            !l.code.eq_ignore_ascii_case("auto") && fixed.as_ref().is_none_or(|(_, b)| l.code == *b)
        })
        .map(|l| {
            DropdownOption::simple(
                l.code.clone(),
                l.display_label(),
                l.code.eq_ignore_ascii_case(&to_code),
            )
        })
        .collect();

    let pending_sample = app.state.lock().pending_tl_test_sample_sync.take();
    if let Some(sample) = pending_sample {
        let cur = app.tl_test_input.read(cx).value().to_string();
        if is_default_tl_sample(&cur) {
            app.tl_test_input
                .update(cx, |i, cx| i.set_value(sample, cx));
        }
    }
    let text_empty = app.tl_test_input.read(cx).value().trim().is_empty();
    let eng_for_send = eng_id.clone();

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
                        .text_color(t.text_primary)
                        .child("Test Translator"),
                )
                .when_some(latency, |d, ms| {
                    d.child(badge(t.bg_control, t.accent, format!("{ms} ms")))
                }),
        )
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(8.0))
                .flex_wrap()
                .child(
                    combo_trigger(t, eng_label, false)
                        .id("tlt-eng-cb")
                        .w(px(230.0))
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
                                            300.0,
                                        ),
                                        width: 300.0,
                                        max_height: 340.0,
                                        searchable: true,
                                        options: eng_opts.clone(),
                                        on_select: Arc::new(move |pid| {
                                            let mut s = st_cb.lock();
                                            s.tl_test_engine = pid.clone();
                                            if let Some((from, to)) = s.fixed_nmt_pair(&pid) {
                                                s.pending_tl_test_sample_sync =
                                                    Some(translator_test_sample(&from).to_string());
                                                s.tl_test_from = from;
                                                s.tl_test_to = to;
                                                s.notify_ui();
                                                return;
                                            }
                                            let supported = s.languages_for_translator_id(&pid);
                                            if !supported
                                                .iter()
                                                .any(|l| l.code.eq_ignore_ascii_case(&s.tl_test_to))
                                            {
                                                if let Some(first) = supported
                                                    .iter()
                                                    .find(|l| !l.code.eq_ignore_ascii_case("auto"))
                                                {
                                                    s.tl_test_to = first.code.clone();
                                                }
                                            }
                                        }),
                                    },
                                    cx,
                                );
                            }),
                        ),
                )
                .child(
                    combo_trigger(t, from_disp, false)
                        .id("tlt-from-cb")
                        .w(px(160.0))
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
                                            240.0,
                                        ),
                                        width: 240.0,
                                        max_height: 300.0,
                                        searchable: true,
                                        options: from_opts.clone(),
                                        on_select: Arc::new(move |code| {
                                            let mut s = st_cb.lock();
                                            s.tl_test_from = code.clone();
                                            s.pending_tl_test_sample_sync =
                                                Some(translator_test_sample(&code).to_string());
                                            s.notify_ui();
                                        }),
                                    },
                                    cx,
                                );
                            }),
                        ),
                )
                .child(div().text_xs().text_color(t.text_muted).child("->"))
                .child(
                    combo_trigger(t, to_disp, false)
                        .id("tlt-to-cb")
                        .w(px(160.0))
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
                                            240.0,
                                        ),
                                        width: 240.0,
                                        max_height: 300.0,
                                        searchable: true,
                                        options: to_opts.clone(),
                                        on_select: Arc::new(move |code| {
                                            st_cb.lock().tl_test_to = code;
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
                .gap(px(8.0))
                .child(div().flex_1().child(app.tl_test_input.clone()))
                .child(
                    guarded_btn(
                        t,
                        "tlt-send-btn",
                        true,
                        ActionGuard::check(
                            !text_empty,
                            "Translate test text using the selected engine and languages",
                            "Type a sentence to test first",
                        ),
                        cx.listener(move |this, _, _, cx| {
                            let sample = this.tl_test_input.read(cx).value().to_string();
                            let (kind, prof, cfg, rt) = {
                                let mut s = this.state.lock();
                                s.tl_test_output = "Translating...".into();
                                s.tl_test_latency_ms = None;
                                let (k, p) = s.resolve_translator_by_id(&eng_for_send);
                                let c = crate::app_view::build_translator_config_from_profile(
                                    &s.config.translation_settings(&s.paths),
                                    &p,
                                );
                                (k, p, c, s.tokio_rt.clone())
                            };
                            let st = this.state.clone();
                            let f = from_code.clone();
                            let to = to_code.clone();
                            rt.spawn(async move {
                                let t0 = Instant::now();
                                let prompt = (!prof.system_template.is_empty())
                                    .then_some(prof.system_template.as_str());
                                let res =
                                    translate_texts(&kind, &cfg, &[sample], &f, &to, prompt).await;
                                let elapsed = t0.elapsed().as_millis();
                                let mut s = st.lock();
                                s.tl_test_latency_ms = Some(elapsed);
                                match res {
                                    Ok(out) => {
                                        s.tl_test_output = out.join("\n");
                                        s.play_sound("translation_complete");
                                    }
                                    Err(e) => {
                                        if let st_translate::TranslateError::Offline(message) = &e {
                                            s.push_log("ERROR", "st_translate", message);
                                        }
                                        s.tl_test_output = format!("Error: {e}");
                                    }
                                }
                                s.notify_ui();
                            });
                            cx.notify();
                        }),
                    )
                    .child("Translate"),
                ),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(6.0))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .child(
                            div()
                                .text_size(px(11.0))
                                .text_color(t.text_muted)
                                .child("Result (selectable & copyable)"),
                        )
                        .child(
                            guarded_btn(
                                t,
                                "tlt-copy-output",
                                false,
                                ActionGuard::check(
                                    !output.trim().is_empty(),
                                    "Copy translation output to clipboard",
                                    "Run a test translation first",
                                ),
                                cx.listener(move |this, _, _, cx| {
                                    let txt =
                                        this.tl_test_output_input.read(cx).value().to_string();
                                    if !txt.is_empty() {
                                        cx.write_to_clipboard(ClipboardItem::new_string(txt));
                                        this.state.lock().set_notice(
                                            InfoSeverity::Success,
                                            "Copied translation test output.",
                                        );
                                    }
                                    cx.notify();
                                }),
                            )
                            .h(px(24.0))
                            .px(px(8.0))
                            .child(fluent_icon("copy", 11.0, t.text_primary))
                            .child("Copy"),
                        ),
                )
                .child(app.tl_test_output_input.clone()),
        )
}
#[derive(Clone)]
struct VoicePreviewPlan {
    provider: &'static str,
    guard: ActionGuard,
    preview_key: String,
    preview_voice: String,
    preview_model: String,
    lang_hint: Option<String>,
    speed: f32,
    device: Option<String>,
    signature: String,
    pocket: Option<Arc<st_tts::pocket::PocketTts>>,
    kokoro: Option<Arc<st_tts::kokoro::KokoroTts>>,
    piper: Option<Arc<st_tts::piper::PiperTts>>,
}

fn build_voice_preview_plan(
    app: &SpeechTranslateApp,
    primary: bool,
    use_selected: bool,
    cx: &Context<SpeechTranslateApp>,
) -> VoicePreviewPlan {
    let phrase = app.s2s_test_input.read(cx).value().to_string();
    let (tts, s2s, prof_id, prof_model_id, prof_key, lang_hint, pocket, kokoro, piper, previewing) = {
        let s = app.state.lock();
        let prof = if use_selected {
            selected_tts_profile_snapshot(&s)
        } else {
            s.profiles.active_tts().cloned()
        };
        let eff_tts = prof
            .as_ref()
            .map(|p| p.to_studio_settings())
            .unwrap_or_else(|| {
                let mut fb = s.config.tts_studio.clone();
                if use_selected {
                    fb.active_engine = s.settings_tts_tab.engine_id().into();
                }
                fb
            });
        let p_id = prof.as_ref().map(|p| p.id.clone()).unwrap_or_default();
        let p_model = prof
            .as_ref()
            .map(|p| p.model_id.clone())
            .unwrap_or_default();
        let p_key = prof.as_ref().map(|p| p.api_key.clone()).unwrap_or_default();
        let tab = prof.as_ref().map(|p| p.engine).unwrap_or_else(|| {
            match eff_tts.active_engine.as_str() {
                "system" => st_core::TtsBackendTab::System,
                "pocket" => st_core::TtsBackendTab::Pocket,
                "piper" => st_core::TtsBackendTab::Piper,
                "cloud" => st_core::TtsBackendTab::Cloud,
                _ => st_core::TtsBackendTab::Kokoro,
            }
        });
        let preview_lang_override = effective_preview_lang(&s, tab, prof.as_ref());
        let kokoro_engine =
            crate::pages::s2s::kokoro_tts_for(&s, &eff_tts, prof.as_ref()).map(|mut k| {
                if let Some(ref lang) = preview_lang_override {
                    k.phonemizer_lang = lang.clone();
                }
                Arc::new(k)
            });
        (
            eff_tts.clone(),
            s.config.s2s.clone(),
            p_id,
            p_model,
            p_key,
            preview_lang_override,
            crate::pages::s2s::pocket_tts_for(&s, &eff_tts, prof.as_ref()).map(Arc::new),
            kokoro_engine,
            crate::pages::s2s::piper_tts_for(&s, &eff_tts, prof.as_ref()).map(Arc::new),
            s.voice_preview_running,
        )
    };
    let engine = tts.active_engine.as_str();
    let provider = match engine {
        "pocket" => "Pocket TTS",
        "kokoro" => "Kokoro-ONNX",
        "piper" => "Piper-TTS",
        "cloud" if tts.cloud_provider == "elevenlabs" => "elevenlabs",
        "cloud" => "openai",
        "system" => "system",
        _ => "unavailable",
    };
    let preview_key = if !prof_key.trim().is_empty() {
        prof_key
    } else {
        app.state
            .lock()
            .config
            .translator
            .cloud_api_keys
            .get(&format!("{provider}_api_key"))
            .cloned()
            .unwrap_or_default()
    };
    let text_non_empty = !phrase.trim().is_empty();
    let guard = match provider {
        _ if previewing => ActionGuard::disabled("Wait for the current preview to finish"),
        "Pocket TTS" if pocket.as_ref().is_none_or(|p| p.validate().is_err()) => {
            ActionGuard::disabled("Install Pocket TTS runtime and choose a matching voice first")
        }
        "Kokoro-ONNX" => match kokoro.as_ref().map(|k| k.validate()) {
            Some(Ok(())) => ActionGuard::check(
                text_non_empty,
                "Preview with Kokoro-ONNX",
                "Enter a preview sentence first",
            ),
            Some(Err(err)) => ActionGuard::disabled(err.to_string()),
            None => ActionGuard::disabled("Select a Kokoro-ONNX model first"),
        },
        "Piper-TTS" => match piper.as_ref().map(|p| p.validate()) {
            Some(Ok(())) => ActionGuard::check(
                text_non_empty,
                "Preview with Piper-TTS",
                "Enter a preview sentence first",
            ),
            Some(Err(err)) => ActionGuard::disabled(err.to_string()),
            None => ActionGuard::disabled("Select a Piper-TTS voice model first"),
        },
        "unavailable" => {
            ActionGuard::disabled("This engine has no synthesis backend in this build")
        }
        "openai" | "elevenlabs" if preview_key.trim().is_empty() => {
            ActionGuard::disabled(format!("Set the {provider} API key first"))
        }
        "openai" | "elevenlabs"
            if tts.cloud_voice.trim().is_empty() || tts.cloud_model.trim().is_empty() =>
        {
            ActionGuard::disabled("Choose a model and voice first")
        }
        _ => ActionGuard::check(
            text_non_empty,
            format!("Preview with {provider}"),
            "Enter a preview sentence first",
        ),
    };
    let preview_voice = if provider == "system" {
        tts.system_voice.clone()
    } else if provider == "elevenlabs" {
        tts.cloud_voice
            .split_once('(')
            .map(|(_, id)| id.trim_end_matches(')'))
            .unwrap_or(&tts.cloud_voice)
            .to_owned()
    } else {
        tts.cloud_voice.clone()
    };
    let preview_model = tts.cloud_model.clone();
    let speed = if provider == "Kokoro-ONNX" {
        tts.speaking_speed
    } else if provider == "system" {
        tts.system_rate
    } else if primary || pocket.is_some() {
        s2s.speed
    } else {
        tts.speaking_speed
    };
    let active_voice_key = match engine {
        "pocket" => format!(
            "{}:{}:{}:{:.2}:{}:{:.2}:{}",
            tts.pocket_model,
            tts.pocket_voice,
            tts.pocket_quantize,
            tts.pocket_temperature,
            tts.pocket_decode_steps,
            tts.pocket_eos_threshold,
            tts.pocket_frames_after_eos
        ),
        "kokoro" => format!(
            "{}:{}:{}:{}:{}",
            tts.default_voice,
            tts.phonemizer_lang,
            tts.kokoro_auto_match_voice,
            tts.phonemizer_backend,
            tts.espeak_custom_path
        ),
        "piper" => format!(
            "{}:{}:{}:{:.2}:{:.2}:{:.2}:{}:{}:{}",
            tts.piper_voice_model,
            tts.piper_speaker,
            tts.piper_use_model_defaults,
            tts.piper_length_scale,
            tts.piper_noise_scale,
            tts.piper_noise_w,
            tts.piper_sentence_silence_ms,
            tts.phonemizer_backend,
            tts.espeak_custom_path
        ),
        "cloud" => format!(
            "{}:{}:{}",
            tts.cloud_provider, tts.cloud_model, tts.cloud_voice
        ),
        _ => format!("{}:{:.2}", tts.system_voice, tts.system_pitch),
    };
    let binary = kokoro
        .as_ref()
        .and_then(|k| k.phonemizer.espeak_bin.as_ref())
        .or_else(|| {
            piper
                .as_ref()
                .and_then(|p| p.phonemizer.espeak_bin.as_ref())
        });
    let signature = format!(
        "{binary:?}|{provider}|{prof_id}|{prof_model_id}|{active_voice_key}|{}|{speed:.2}|{}|{}",
        lang_hint.as_deref().unwrap_or("auto"),
        s2s.output_device.as_deref().unwrap_or(""),
        phrase.trim(),
    );
    VoicePreviewPlan {
        provider,
        guard,
        preview_key,
        preview_voice,
        preview_model,
        lang_hint,
        speed,
        device: s2s.output_device,
        signature,
        pocket,
        kokoro,
        piper,
    }
}

fn spawn_voice_preview(
    this: &mut SpeechTranslateApp,
    plan: &VoicePreviewPlan,
    cx: &mut Context<SpeechTranslateApp>,
) {
    let phrase = this.s2s_test_input.read(cx).value().to_string();
    let st = this.state.clone();
    let provider = plan.provider;
    let (rt, my_gen) = {
        let mut s = st.lock();
        if s.voice_preview_running {
            return;
        }
        s.voice_preview.player.clear();
        s.voice_preview.duration_ms = 0;
        s.voice_preview.signature.clear();
        s.voice_preview.generation = s.voice_preview.generation.wrapping_add(1);
        let next_gen = s.voice_preview.generation;
        s.voice_preview.label = provider.to_string();
        s.voice_preview_running = true;
        s.last_s2s_spoken = Some(phrase.clone());
        s.last_s2s_status = format!("Synthesizing {provider}...");
        s.notify_ui();
        (s.tokio_rt.clone(), next_gen)
    };
    let key = plan.preview_key.clone();
    let voice = plan.preview_voice.clone();
    let model = plan.preview_model.clone();
    let lang_hint = plan.lang_hint.clone();
    let out_dev = plan.device.clone();
    let speed = plan.speed;
    let sig = plan.signature.clone();
    let pocket = plan.pocket.clone();
    let kokoro = plan.kokoro.clone();
    let piper = plan.piper.clone();

    rt.spawn(async move {
        let synth_res = if let Some(pocket) = pocket {
            pocket.synthesize_with_speed(&phrase, speed).await
        } else if let Some(kokoro) = kokoro {
            kokoro.synthesize(&phrase, speed).await
        } else if let Some(piper) = piper {
            piper.synthesize(&phrase, speed).await
        } else {
            st_tts::synthesize_preview_audio_with_lang(
                provider,
                &key,
                &phrase,
                &voice,
                &model,
                speed,
                lang_hint.as_deref(),
            )
            .await
        };

        if st.lock().voice_preview.generation != my_gen {
            return;
        }

        match synth_res {
            Ok(audio) if audio.pcm_mono.is_empty() => {
                let mut s = st.lock();
                if s.voice_preview.generation == my_gen {
                    s.voice_preview_running = false;
                    s.last_s2s_status = "Preview produced no audio".into();
                    s.set_notice(
                        InfoSeverity::Warning,
                        format!("Voice preview produced no audio ({provider})."),
                    );
                }
            }
            Ok(audio) => {
                let dur_ms = ((audio.pcm_mono.len() as u128 * 1000)
                    / audio.sample_rate.max(1) as u128) as u64;
                let load_res = tokio::task::spawn_blocking(move || {
                    let mut player = st_audio::AudioPlayer::new();
                    player.load_speech(&audio.pcm_mono, audio.sample_rate, out_dev.as_deref())?;
                    player.play();
                    Ok::<_, String>(player)
                })
                .await
                .map_err(|e| e.to_string())
                .and_then(|r| r);

                let mut s = st.lock();
                if s.voice_preview.generation != my_gen {
                    return;
                }
                s.voice_preview_running = false;
                match load_res {
                    Ok(player) => {
                        s.voice_preview.player = player;
                        s.voice_preview.duration_ms = dur_ms;
                        s.voice_preview.label = provider.to_string();
                        s.voice_preview.signature = sig;
                        s.last_s2s_status = format!("Playing {provider}");
                        s.notify_ui();
                    }
                    Err(e) => {
                        tracing::error!(
                            target: "st_tts",
                            engine = provider,
                            "Voice preview playback failed ({provider}): {e}"
                        );
                        s.last_s2s_status = "Playback failed".into();
                        s.set_notice(
                            InfoSeverity::Error,
                            format!("Voice preview playback failed ({provider}): {e}"),
                        );
                    }
                }
            }
            Err(e) => {
                tracing::error!(
                    target: "st_tts",
                    engine = provider,
                    "Voice preview failed ({provider}): {e}"
                );
                let mut s = st.lock();
                if s.voice_preview.generation != my_gen {
                    return;
                }
                s.voice_preview_running = false;
                s.last_s2s_status = "Preview failed".into();
                s.set_notice(
                    InfoSeverity::Error,
                    format!("Voice preview failed ({provider}): {e}"),
                );
            }
        }
    });
    cx.notify();
}

pub(in crate::pages) fn preview_button_for(
    app: &SpeechTranslateApp,
    t: FluentTheme,
    primary: bool,
    use_selected: bool,
    cx: &mut Context<SpeechTranslateApp>,
) -> (Stateful<Div>, bool) {
    let plan = build_voice_preview_plan(app, primary, use_selected, cx);
    let ready = plan.guard.enabled;
    let guard = plan.guard.clone();
    (
        guarded_btn(
            t,
            "tts-test-voice",
            primary,
            guard,
            cx.listener(move |this, _, _, cx| {
                spawn_voice_preview(this, &plan, cx);
            }),
        ),
        ready,
    )
}

fn format_preview_mmss(ms: u64) -> String {
    let total_secs = ms / 1000;
    let mins = total_secs / 60;
    let secs = total_secs % 60;
    format!("{mins}:{secs:02}")
}

fn format_preview_remaining(rem_ms: u64) -> String {
    if rem_ms < 60_000 {
        format!("{:.1}s left", rem_ms as f64 / 1000.0)
    } else {
        let total_secs = rem_ms.div_ceil(1000);
        let mins = total_secs / 60;
        let secs = total_secs % 60;
        format!("{mins}m {secs:02}s left")
    }
}

pub(in crate::pages) fn render_voice_preview_transport(
    app: &SpeechTranslateApp,
    t: FluentTheme,
    use_selected: bool,
    cx: &mut Context<SpeechTranslateApp>,
) -> Div {
    let plan = build_voice_preview_plan(app, true, use_selected, cx);
    let (synthesizing, has_matching_audio, is_playing, pos_ms, dur_ms) = {
        let s = app.state.lock();
        let vp = &s.voice_preview;
        let matches_current =
            vp.player.has_audio() && !vp.signature.is_empty() && vp.signature == plan.signature;
        let dur = if matches_current {
            if vp.duration_ms > 0 {
                vp.duration_ms
            } else {
                vp.player.duration_ms()
            }
        } else {
            0
        };
        (
            s.voice_preview_running,
            matches_current,
            matches_current && vp.player.is_playing(),
            if matches_current {
                vp.player.position_ms()
            } else {
                0
            },
            dur,
        )
    };

    let clamped_pos = pos_ms.min(dur_ms);
    let rem_ms = dur_ms.saturating_sub(clamped_pos);
    let progress = if has_matching_audio && dur_ms > 0 {
        (clamped_pos as f32 / dur_ms as f32).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let can_play_pause = !synthesizing && (has_matching_audio || plan.guard.enabled);
    let can_stop = has_matching_audio || synthesizing;

    let readout = if synthesizing {
        "Synthesizing audio…".to_string()
    } else if has_matching_audio && is_playing {
        format!(
            "{} / {} · {}",
            format_preview_mmss(clamped_pos),
            format_preview_mmss(dur_ms),
            format_preview_remaining(rem_ms),
        )
    } else if has_matching_audio && dur_ms > 0 && clamped_pos >= dur_ms {
        format!(
            "{} / {} · Finished",
            format_preview_mmss(dur_ms),
            format_preview_mmss(dur_ms),
        )
    } else if has_matching_audio && clamped_pos > 0 {
        format!(
            "{} / {} · Paused ({})",
            format_preview_mmss(clamped_pos),
            format_preview_mmss(dur_ms),
            format_preview_remaining(rem_ms),
        )
    } else if has_matching_audio {
        format!("0:00 / {} · Stopped", format_preview_mmss(dur_ms))
    } else {
        "0:00 / 0:00".to_string()
    };

    let plan_for_play = plan.clone();
    div()
        .debug_selector(|| "tts-preview-transport".into())
        .w_full()
        .px(px(10.0))
        .py(px(6.0))
        .rounded(px(6.0))
        .bg(t.bg_input)
        .border_1()
        .border_color(t.border_subtle)
        .flex()
        .items_center()
        .gap(px(8.0))
        .child(
            guarded_icon_btn(
                t,
                "tts-preview-play-pause",
                if is_playing { "pause" } else { "play" },
                is_playing,
                ActionGuard::check(
                    can_play_pause,
                    if is_playing {
                        "Pause voice preview"
                    } else if has_matching_audio && dur_ms > 0 && clamped_pos >= dur_ms {
                        "Replay voice preview from start"
                    } else if has_matching_audio && clamped_pos > 0 {
                        "Resume voice preview"
                    } else {
                        "Generate and play voice preview"
                    },
                    if synthesizing {
                        "Synthesizing preview audio…"
                    } else {
                        plan.guard.tooltip.as_ref()
                    },
                ),
                cx.listener(move |this, _, _, cx| {
                    let action = {
                        let mut s = this.state.lock();
                        let matches = s.voice_preview.player.has_audio()
                            && !s.voice_preview.signature.is_empty()
                            && s.voice_preview.signature == plan_for_play.signature;
                        if matches && s.voice_preview.player.is_playing() {
                            s.voice_preview.player.pause();
                            s.last_s2s_status = "Preview paused".into();
                            s.notify_ui();
                            false
                        } else if matches {
                            s.voice_preview.player.play();
                            let lbl = s.voice_preview.label.clone();
                            s.last_s2s_status = if lbl.is_empty() {
                                "Playing preview".into()
                            } else {
                                format!("Playing {lbl}")
                            };
                            s.notify_ui();
                            false
                        } else {
                            true
                        }
                    };
                    if action {
                        spawn_voice_preview(this, &plan_for_play, cx);
                    } else {
                        cx.notify();
                    }
                }),
            )
            .debug_selector(|| "tts-preview-play-pause".into())
            .w(px(26.0))
            .h(px(26.0)),
        )
        .child(
            guarded_icon_btn(
                t,
                "tts-preview-stop",
                "stop",
                false,
                ActionGuard::check(
                    can_stop,
                    if synthesizing {
                        "Cancel preview synthesis"
                    } else {
                        "Stop and rewind voice preview"
                    },
                    "Nothing playing",
                ),
                cx.listener(|this, _, _, cx| {
                    let mut s = this.state.lock();
                    s.voice_preview.generation = s.voice_preview.generation.wrapping_add(1);
                    s.voice_preview_running = false;
                    s.voice_preview.player.stop();
                    s.last_s2s_status = "Preview stopped".into();
                    s.notify_ui();
                    drop(s);
                    cx.notify();
                }),
            )
            .debug_selector(|| "tts-preview-stop".into())
            .w(px(26.0))
            .h(px(26.0)),
        )
        .child(
            div()
                .flex_1()
                .min_w(px(100.0))
                .debug_selector(|| "tts-preview-seekbar".into())
                .child(fluent_slider(
                    "tts-preview-seek-sl",
                    t,
                    progress,
                    cx.listener(move |this, v: &f32, _, cx| {
                        let s = this.state.lock();
                        let matches = s.voice_preview.player.has_audio()
                            && !s.voice_preview.signature.is_empty()
                            && s.voice_preview.signature == plan.signature;
                        let dur = if matches {
                            if s.voice_preview.duration_ms > 0 {
                                s.voice_preview.duration_ms
                            } else {
                                s.voice_preview.player.duration_ms()
                            }
                        } else {
                            0
                        };
                        if matches && dur > 0 {
                            let target = ((*v).clamp(0.0, 1.0) * dur as f32).round() as u64;
                            s.voice_preview.player.seek_ms(target);
                            s.notify_ui();
                        }
                        drop(s);
                        cx.notify();
                    }),
                )),
        )
        .child(
            div()
                .flex_shrink_0()
                .text_size(px(11.0))
                .text_color(if is_playing || synthesizing {
                    t.accent
                } else {
                    t.text_muted
                })
                .child(readout),
        )
}

use crate::app_view::SpeechTranslateApp;
use crate::dropdown_window::{
    DropdownOption, DropdownPopupWindow, DropdownRequest, popup_anchor_below_click,
};
use crate::fluent::*;
use crate::state::InfoSeverity;
use gpui::prelude::FluentBuilder;
use gpui::*;
use std::sync::Arc;
use super::tts_studio::selected_tts_profile_snapshot;
use st_translate::translate_texts;
use std::time::Instant;

fn translator_test_sample(code: &str) -> &'static str {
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
    let (eng_id, from_code, to_code, from_disp, to_disp, output, latency, entries, langs) = {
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
        .filter(|l| !l.code.eq_ignore_ascii_case("auto"))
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
                                    &s.config.translator,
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
pub(in crate::pages) fn preview_button_for(
    app: &SpeechTranslateApp,
    t: FluentTheme,
    primary: bool,
    use_selected: bool,
    cx: &mut Context<SpeechTranslateApp>,
) -> (Stateful<Div>, bool) {
    let (tts, s2s, prof_key, pocket, previewing) = {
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
        let p_key = prof.as_ref().map(|p| p.api_key.clone()).unwrap_or_default();
        (
            eff_tts.clone(),
            s.config.s2s.clone(),
            p_key,
            crate::pages::s2s::pocket_tts_for(&s, &eff_tts).map(Arc::new),
            s.voice_preview_running,
        )
    };
    let engine = tts.active_engine.as_str();
    let provider = match engine {
        "pocket" => "Pocket TTS",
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
    let preview_guard = match provider {
        _ if previewing => ActionGuard::disabled("Wait for the current preview to finish"),
        "Pocket TTS" if pocket.as_ref().is_none_or(|p| p.validate().is_err()) => {
            ActionGuard::disabled("Set up Pocket TTS and choose a matching voice first")
        }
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
            !app.s2s_test_input.read(cx).value().trim().is_empty(),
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
    let speed = if primary || pocket.is_some() {
        s2s.speed
    } else {
        tts.speaking_speed
    };
    let device = s2s.output_device.clone();
    let ready = preview_guard.enabled;
    (
        guarded_btn(
            t,
            "tts-test-voice",
            primary,
            preview_guard,
            cx.listener(move |this, _, _, cx| {
                let phrase = this.s2s_test_input.read(cx).value().to_string();
                let st = this.state.clone();
                let rt = {
                    let mut s = st.lock();
                    if s.voice_preview_running {
                        return;
                    }
                    s.voice_preview_running = true;
                    s.last_s2s_spoken = Some(phrase.clone());
                    s.last_s2s_status = format!("Previewing {provider}...");
                    s.notify_ui();
                    s.tokio_rt.clone()
                };
                let (key, voice, model, out_dev) = (
                    preview_key.clone(),
                    preview_voice.clone(),
                    preview_model.clone(),
                    device.clone(),
                );
                let eng_label = provider;
                let pocket = pocket.clone();
                rt.spawn(async move {
                    let result = if let Some(pocket) = pocket {
                        pocket.speak(&phrase, speed, out_dev).await
                    } else {
                        st_tts::preview_voice(
                            provider, &key, &phrase, &voice, &model, speed, out_dev,
                        )
                        .await
                    };
                    let mut s = st.lock();
                    s.voice_preview_running = false;
                    match result {
                        Ok(()) => {
                            s.last_s2s_status = "Preview finished".into();
                            s.set_notice(
                                InfoSeverity::Success,
                                format!("Voice preview finished ({eng_label})."),
                            );
                            s.notify_ui();
                        }
                        Err(e) => {
                            s.last_s2s_status = "Preview failed".into();
                            s.set_notice(
                                InfoSeverity::Error,
                                format!("Voice preview failed ({eng_label}): {e}"),
                            );
                            s.notify_ui();
                        }
                    }
                });
                cx.notify();
            }),
        ),
        ready,
    )
}

use crate::app_view::SpeechTranslateApp;
use crate::fluent::*;
use crate::state::{InfoSeverity, SettingsSection};
use gpui::*;
use st_audio::AudioDeviceKind;

/// Speech-to-Speech & Text-to-Speech page with monochrome Fluent controls and ActionGuards.
pub fn render_s2s_studio(
    app: &mut SpeechTranslateApp,
    t: FluentTheme,
    cx: &mut Context<SpeechTranslateApp>,
) -> Div {
    let (s2s_cfg, active_tts, outputs) = {
        let s = app.state.lock();
        let outs: Vec<String> = s
            .audio_devices
            .iter()
            .filter(|d| d.kind == AudioDeviceKind::Output)
            .map(|d| d.name.clone())
            .collect();
        (s.config.s2s.clone(), s.profiles.active_tts().clone(), outs)
    };

    let phrase_empty = app.s2s_test_input.read(cx).value().trim().is_empty();
    let speak_guard = ActionGuard::check(
        !phrase_empty,
        "Synthesize and play text on the selected output device",
        "Enter some text above before clicking Speak",
    );
    let switch_out_guard = ActionGuard::check(
        !outputs.is_empty(),
        "Cycle through detected audio output / virtual microphone devices",
        "No audio output devices detected — refresh hardware in Settings",
    );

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
                                .child("Real-time translated voice output routed to speakers or a virtual microphone."),
                        ),
                )
                .child(
                    guarded_btn(
                        t,
                        "s2s-go-settings",
                        false,
                        ActionGuard::ready("Manage TTS voice profiles and engine settings"),
                        cx.listener(|this, _, _, cx| {
                            this.navigate_to_settings_section(SettingsSection::TtsS2s, cx);
                        }),
                    )
                    .child(fluent_icon("settings", 13.0, t.text_primary))
                    .child("TTS Profiles"),
                ),
        )
        .child(setting_card(
            t,
            "headphones",
            "Live Speech-to-Speech Dubbing",
            "Automatically synthesize translated live utterances to the chosen audio output or Virtual Mic.",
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
        .child(
            group_box(t)
                .flex()
                .flex_col()
                .gap(px(8.0))
                .child(
                    div()
                        .text_xs()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(t.text_secondary)
                        .child(format!(
                            "Test Synthesis · Profile: {} ({})",
                            active_tts.name, active_tts.voice
                        )),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .child(div().flex_1().child(app.s2s_test_input.clone()))
                        .child(
                            guarded_btn(
                                t,
                                "s2s-speak-now",
                                true,
                                speak_guard,
                                cx.listener(|this, _, _, cx| {
                                    let phrase = this.s2s_test_input.read(cx).value().to_string();
                                    let (spec_opt, api_key, voice, speed, out_dev, rt) = {
                                        let s = this.state.lock();
                                        let tts = s.profiles.active_tts();
                                        let spec = s.registry.get(&tts.model_id).map(|m| m.spec);
                                        let key = if !tts.api_key.is_empty() {
                                            Some(tts.api_key.clone())
                                        } else {
                                            s.config
                                                .translator
                                                .cloud_api_keys
                                                .get("openai_api_key")
                                                .cloned()
                                        };
                                        (
                                            spec,
                                            key,
                                            Some(tts.voice.clone()),
                                            s.config.s2s.speed,
                                            s.config.s2s.output_device.clone(),
                                            s.tokio_rt.clone(),
                                        )
                                    };
                                    if let Some(spec) = spec_opt {
                                        let st = this.state.clone();
                                        st.lock().set_notice(InfoSeverity::Info, "Synthesizing speech...");
                                        rt.spawn(async move {
                                            match st_tts::speak_to_device(
                                                &spec,
                                                api_key.as_deref(),
                                                &phrase,
                                                voice.as_deref(),
                                                speed,
                                                out_dev,
                                            )
                                            .await
                                            {
                                                Ok(_) => st
                                                    .lock()
                                                    .set_notice(InfoSeverity::Success, "Finished speaking."),
                                                Err(e) => st
                                                    .lock()
                                                    .set_notice(InfoSeverity::Error, format!("TTS error: {e}")),
                                            }
                                        });
                                    }
                                    cx.notify();
                                }),
                            )
                            .child(fluent_icon("speaker", 13.0, t.accent_text))
                            .child("Speak"),
                        ),
                ),
        )
        .child(setting_card(
            t,
            "speaker",
            "Output Device / Virtual Microphone",
            format!(
                "Selected: {} ({} detected)",
                s2s_cfg
                    .output_device
                    .as_deref()
                    .unwrap_or("System Default Output"),
                outputs.len()
            ),
            guarded_btn(
                t,
                "s2s-cycle-out",
                false,
                switch_out_guard,
                cx.listener(move |this, _, _, cx| {
                    let mut s = this.state.lock();
                    if !outputs.is_empty() {
                        let cur = s.config.s2s.output_device.clone();
                        let idx = cur
                            .as_deref()
                            .and_then(|c| outputs.iter().position(|x| x == c))
                            .map(|i| (i + 1) % outputs.len())
                            .unwrap_or(0);
                        s.config.s2s.output_device = Some(outputs[idx].clone());
                        s.save_all();
                    }
                    cx.notify();
                }),
            )
            .child("Switch Output"),
        ))
}

use crate::app_view::SpeechTranslateApp;
use crate::fluent::*;
use crate::state::{InfoSeverity, NavPage};
use gpui::*;
use st_audio::AudioDeviceKind;

/// Speech-to-Speech (S2S) & Text-to-Speech (TTS) Studio (#65).
pub fn render_s2s_studio(
    app: &mut SpeechTranslateApp,
    t: FluentTheme,
    cx: &mut Context<SpeechTranslateApp>,
) -> Div {
    let (s2s_enabled, tts_model_id, tts_voice, s2s_cfg, outputs) = {
        let s = app.state.lock();
        let p = s.profiles.active();
        let outs: Vec<String> = s
            .audio_devices
            .iter()
            .filter(|d| d.kind == AudioDeviceKind::Output)
            .map(|d| d.name.clone())
            .collect();
        (
            p.enable_s2s_tts,
            p.tts_model_id.clone().unwrap_or_else(|| "kokoro-82m-onnx".into()),
            p.tts_voice.clone().unwrap_or_else(|| "af_heart".into()),
            s.config.s2s.clone(),
            outs,
        )
    };

    div()
        .flex()
        .flex_col()
        .gap(px(14.0))
        .size_full()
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
                                .text_xl()
                                .font_weight(FontWeight::BOLD)
                                .text_color(t.text_primary)
                                .child("Speech-to-Speech & TTS"),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(t.text_muted)
                                .child("Real-time translated voice synthesis routed to Speakers or Virtual Microphone (#65)"),
                        ),
                )
                .child(
                    fluent_button_base(t, false)
                        .id("s2s-open-models")
                        .on_click(cx.listener(|this, _, _, cx| {
                            {
                                let mut s = this.state.lock();
                                s.show_profiles_tab = false;
                                s.model_hub_tab = Some(st_core::ModelKind::Tts);
                            }
                            this.active_page = NavPage::ModelHub;
                            cx.notify();
                        }))
                        .child("📦 Manage TTS Voices"),
                ),
        )
        .child(setting_card(
            t,
            "🗣️",
            "Enable Live Speech-to-Speech Dubbing",
            "Automatically synthesize translated text to your selected output device or Virtual Mic (VB-Cable / PipeWire / BlackHole).",
            div()
                .id("s2s-toggle-enable")
                .on_click(cx.listener(|this, _, _, cx| {
                    let mut s = this.state.lock();
                    let next = !s.profiles.active().enable_s2s_tts;
                    s.profiles.active_mut().enable_s2s_tts = next;
                    s.config.s2s.enabled = next;
                    s.save_all();
                    cx.notify();
                }))
                .child(fluent_switch_visual(t, s2s_enabled)),
        ))
        // Live TTS Test Bench
        .child(
            fluent_card(t)
                .flex()
                .flex_col()
                .gap(px(8.0))
                .child(
                    div()
                        .text_xs()
                        .font_weight(FontWeight::BOLD)
                        .text_color(t.text_secondary)
                        .child("LIVE TTS SYNTHESIS TEST (Speaks directly to selected output / virtual mic)"),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .child(div().flex_1().child(app.s2s_test_input.clone()))
                        .child(
                            fluent_button_base(t, true)
                                .id("s2s-test-speak")
                                .on_click(cx.listener(|this, _, _, cx| {
                                    let phrase = this.s2s_test_input.read(cx).value().to_string();
                                    let (spec_opt, api_key, voice, speed, out_dev, rt) = {
                                        let s = this.state.lock();
                                        let p = s.profiles.active();
                                        let tid = p.tts_model_id.as_deref().unwrap_or("kokoro-82m-onnx");
                                        let spec = s.registry.get(tid).map(|m| m.spec);
                                        let key = s.config.translator.cloud_api_keys.get("openai_api_key").cloned();
                                        (
                                            spec,
                                            key,
                                            p.tts_voice.clone(),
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
                                                Ok(_) => st.lock().set_notice(InfoSeverity::Success, "Finished speaking TTS test."),
                                                Err(e) => st.lock().set_notice(InfoSeverity::Error, format!("TTS error: {e}")),
                                            }
                                        });
                                    }
                                    cx.notify();
                                }))
                                .child("🔊 Speak Now"),
                        ),
                ),
        )
        .child(setting_card(
            t,
            "🎛️",
            "Active TTS Engine & Voice",
            format!("Model: {tts_model_id} • Voice: {tts_voice} • Speed: {:.2}x", s2s_cfg.speed),
            div()
                .flex()
                .gap(px(6.0))
                .child(
                    fluent_button_base(t, false)
                        .id("s2s-speed-down")
                        .on_click(cx.listener(|this, _, _, cx| {
                            let mut s = this.state.lock();
                            s.config.s2s.speed = (s.config.s2s.speed - 0.1).max(0.5);
                            s.save_all();
                            cx.notify();
                        }))
                        .child("Speed −"),
                )
                .child(
                    fluent_button_base(t, false)
                        .id("s2s-speed-up")
                        .on_click(cx.listener(|this, _, _, cx| {
                            let mut s = this.state.lock();
                            s.config.s2s.speed = (s.config.s2s.speed + 0.1).min(2.0);
                            s.save_all();
                            cx.notify();
                        }))
                        .child("Speed +"),
                ),
        ))
        .child(setting_card(
            t,
            "🔊",
            "Output Device / Virtual Microphone Routing",
            format!(
                "Selected: {} ({} output devices detected)",
                s2s_cfg.output_device.as_deref().unwrap_or("System Default Output"),
                outputs.len()
            ),
            fluent_button_base(t, false)
                .id("s2s-cycle-output")
                .on_click(cx.listener(move |this, _, _, cx| {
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
                }))
                .child("Cycle Output Device"),
        ))
}

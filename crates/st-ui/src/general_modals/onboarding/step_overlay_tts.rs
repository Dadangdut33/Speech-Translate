use super::*;
use st_core::{OverlayStyleKey, S2sSpeakSource};

pub(super) struct StepOverlayCtx {
    pub ov_mode: OverlayMode,
    pub always_on_top: bool,
    pub subtitle_style_enabled: bool,
    pub click_through: bool,
}

pub(super) struct StepTtsCtx<'a> {
    pub s2s_enabled: bool,
    pub speak_source: S2sSpeakSource,
    pub interrupt_previous: bool,
    pub out_dev_lbl: &'a str,
    pub out_dev_opts: &'a [DropdownOption],
    pub active_tts_label: &'a str,
    pub pocket_ready: bool,
    pub kokoro_ready: bool,
    pub piper_ready: bool,
    pub cloud_tts_ready: bool,
}

impl OnboardingWindow {
    pub(super) fn render_step_overlay(
        &mut self,
        t: FluentTheme,
        ctx: StepOverlayCtx,
        cx: &mut Context<Self>,
    ) -> Div {
        div()
            .flex()
            .flex_col()
            .gap(px(10.0))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(2.0))
                    .child(
                        div()
                            .text_sm()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(t.text_primary)
                            .child("Floating Subtitle Overlay"),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(t.text_muted)
                            .child("Choose how floating captions appear above games, videos, and meetings."),
                    ),
            )
            .child(setting_card(
                t,
                "overlay",
                "Default Overlay Layout",
                "Each mode keeps its own independent font, opacity, color, and position.",
                div()
                    .flex()
                    .gap(px(6.0))
                    .child(
                        fluent_btn(t, ctx.ov_mode != OverlayMode::Separate)
                            .id("ob-ov-comb")
                            .debug_selector(|| "ob-ov-comb".into())
                            .h(px(28.0))
                            .on_click(cx.listener(|this, _, _, cx| {
                                let mut s = this.state.lock();
                                s.config.overlay_mode = OverlayMode::Bilingual;
                                s.save_all();
                                s.notify_ui();
                                cx.notify();
                            }))
                            .child("Combined (1 Window)"),
                    )
                    .child(
                        fluent_btn(t, ctx.ov_mode == OverlayMode::Separate)
                            .id("ob-ov-sep")
                            .debug_selector(|| "ob-ov-sep".into())
                            .h(px(28.0))
                            .on_click(cx.listener(|this, _, _, cx| {
                                let mut s = this.state.lock();
                                s.config.overlay_mode = OverlayMode::Separate;
                                s.save_all();
                                s.notify_ui();
                                cx.notify();
                            }))
                            .child("Separate (2 Windows)"),
                    ),
            ))
            .child(setting_card(
                t,
                "layout",
                "Keep Overlays Always On Top",
                "Pin floating subtitle windows above other desktop apps and borderless games.",
                div()
                    .id("ob-ov-aot")
                    .cursor_pointer()
                    .on_click(cx.listener(|this, _, _, cx| {
                        let mut s = this.state.lock();
                        let next = !s.config.overlay.always_on_top;
                        for key in [
                            OverlayStyleKey::Combined,
                            OverlayStyleKey::SeparateSource,
                            OverlayStyleKey::SeparateTranslated,
                        ] {
                            s.config
                                .overlay
                                .update_appearance(key, |a| a.always_on_top = next);
                        }
                        s.save_all();
                        s.notify_ui();
                        cx.notify();
                    }))
                    .child(fluent_switch(t, ctx.always_on_top)),
            ))
            .child(setting_card(
                t,
                "sparkles",
                "Borderless Subtitle Style",
                "Render clean floating caption pills with no window frame or drop shadow.",
                div()
                    .id("ob-ov-style")
                    .cursor_pointer()
                    .on_click(cx.listener(|this, _, _, cx| {
                        let mut s = this.state.lock();
                        let next = !s.config.overlay.subtitle_style_enabled;
                        for key in [
                            OverlayStyleKey::Combined,
                            OverlayStyleKey::SeparateSource,
                            OverlayStyleKey::SeparateTranslated,
                        ] {
                            s.config
                                .overlay
                                .update_appearance(key, |a| a.subtitle_style_enabled = next);
                        }
                        s.save_all();
                        s.notify_ui();
                        cx.notify();
                    }))
                    .child(fluent_switch(t, ctx.subtitle_style_enabled)),
            ))
            .child(setting_card(
                t,
                "sliders",
                "Click-Through Mode",
                "Pass mouse clicks straight through the subtitle window (toggleable anytime from the toolbar).",
                div()
                    .id("ob-ov-ct")
                    .cursor_pointer()
                    .on_click(cx.listener(|this, _, _, cx| {
                        let mut s = this.state.lock();
                        let next = !s.config.overlay.click_through;
                        for key in [
                            OverlayStyleKey::Combined,
                            OverlayStyleKey::SeparateSource,
                            OverlayStyleKey::SeparateTranslated,
                        ] {
                            s.config
                                .overlay
                                .update_appearance(key, |a| a.click_through = next);
                        }
                        s.save_all();
                        s.notify_ui();
                        cx.notify();
                    }))
                    .child(fluent_switch(t, ctx.click_through)),
            ))
    }

    pub(super) fn render_step_tts(
        &mut self,
        t: FluentTheme,
        ctx: StepTtsCtx<'_>,
        cx: &mut Context<Self>,
    ) -> Div {
        let out_dev_lbl = ctx.out_dev_lbl.to_string();
        let out_dev_opts = ctx.out_dev_opts.to_vec();

        let tts_card = |target: TtsBackendTab,
                        icon: &'static str,
                        title: &'static str,
                        desc: &'static str,
                        ready: bool,
                        cx: &mut Context<Self>| {
            let selected = self.tts_engine == target;
            div()
                .id(SharedString::from(format!("ob-tts-{target:?}")))
                .debug_selector(move || format!("ob-tts-{target:?}"))
                .flex_1()
                .min_w(px(210.0))
                .p(px(10.0))
                .rounded(px(7.0))
                .bg(if selected {
                    if t.is_dark {
                        rgba(0x22d3ee14)
                    } else {
                        rgba(0x0078d410)
                    }
                } else {
                    t.bg_card
                })
                .border_1()
                .border_color(if selected { t.accent } else { t.border_subtle })
                .cursor_pointer()
                .hover(move |d| d.bg(t.bg_control_hover))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.tts_engine = target;
                    let mut s = this.state.lock();
                    let existing = s
                        .profiles
                        .tts_profiles
                        .iter()
                        .find(|p| p.engine == target)
                        .map(|p| p.id.clone());
                    if let Some(pid) = existing {
                        let _ = s.profiles.set_active_tts(&pid);
                        s.settings_selected_tts_profile_id = pid;
                    } else {
                        let pid = format!("tts-onboard-{}", target.engine_id());
                        let prof = TtsProfile::from_engine(
                            pid.clone(),
                            format!("Default {}", target.short_tag()),
                            target,
                        );
                        s.profiles.add_tts_profile(prof);
                        let _ = s.profiles.set_active_tts(&pid);
                        s.settings_selected_tts_profile_id = pid;
                    }
                    s.settings_tts_tab = target;
                    s.sync_active_tts_to_config();
                    s.save_all();
                    s.notify_ui();
                    cx.notify();
                }))
                .flex()
                .flex_col()
                .gap(px(4.0))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap(px(6.0))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(6.0))
                                .child(fluent_icon(
                                    icon,
                                    13.0,
                                    if selected { t.accent } else { t.text_secondary },
                                ))
                                .child(
                                    div()
                                        .text_xs()
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(t.text_primary)
                                        .child(title),
                                ),
                        )
                        .when(ready, |d| d.child(badge(t.success_bg, t.success, "Ready"))),
                )
                .child(
                    div()
                        .text_size(px(10.5))
                        .text_color(t.text_muted)
                        .child(desc),
                )
        };

        let engine_grid = div()
            .flex()
            .gap(px(8.0))
            .flex_wrap()
            .child(tts_card(
                TtsBackendTab::System,
                "speaker",
                "System Voice",
                "Built-in OS speech synthesis with zero downloads required.",
                true,
                cx,
            ))
            .child(tts_card(
                TtsBackendTab::Pocket,
                "zap",
                "Pocket TTS",
                "Fast offline CPU neural speech synthesis by Kyutai.",
                ctx.pocket_ready,
                cx,
            ))
            .child(tts_card(
                TtsBackendTab::Kokoro,
                "sparkles",
                "Kokoro-ONNX",
                "High-quality local ONNX voices (CPU / GPU).",
                ctx.kokoro_ready,
                cx,
            ))
            .child(tts_card(
                TtsBackendTab::Piper,
                "cpu",
                "Piper-TTS",
                "Lightweight multi-language local ONNX voices.",
                ctx.piper_ready,
                cx,
            ))
            .child(tts_card(
                TtsBackendTab::Cloud,
                "globe",
                "Cloud TTS",
                "OpenAI, ElevenLabs, or compatible remote TTS API.",
                ctx.cloud_tts_ready,
                cx,
            ));

        div()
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
                            .flex()
                            .flex_col()
                            .gap(px(2.0))
                            .child(
                                div()
                                    .text_sm()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(t.text_primary)
                                    .child("Text-to-Speech (Speech-to-Speech)"),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(t.text_muted)
                                    .child(format!("Active TTS profile: {}", ctx.active_tts_label)),
                            ),
                    )
                    .child(
                        fluent_btn(t, false)
                            .id("ob-go-tts")
                            .h(px(26.0))
                            .px(px(9.0))
                            .on_click(cx.listener(|this, _, _, _| {
                                let _ = this
                                    .state
                                    .lock()
                                    .ui_tx
                                    .send(UiEvent::OpenSettingsSection(SettingsSection::TtsS2s));
                            }))
                            .child("Full TTS Settings"),
                    ),
            )
            .child(setting_card(
                t,
                "headphones",
                "Enable Speech-to-Speech (TTS)",
                "Automatically speak finalized transcripts or translations aloud or to a virtual microphone.",
                div()
                    .id("ob-tts-toggle")
                    .debug_selector(|| "ob-tts-toggle".into())
                    .cursor_pointer()
                    .on_click(cx.listener(|this, _, _, cx| {
                        let mut s = this.state.lock();
                        s.config.s2s.enabled = !s.config.s2s.enabled;
                        s.save_all();
                        s.notify_ui();
                        cx.notify();
                    }))
                    .child(fluent_switch(t, ctx.s2s_enabled)),
            ))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(6.0))
                    .child(
                        div()
                            .text_xs()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(t.text_secondary)
                            .child("Default TTS Voice Engine"),
                    )
                    .child(engine_grid),
            )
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
                            .gap(px(10.0))
                            .flex_wrap()
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(t.text_secondary)
                                    .child("Speak source:"),
                            )
                            .child(
                                div()
                                    .flex()
                                    .gap(px(6.0))
                                    .child(
                                        fluent_btn(
                                            t,
                                            ctx.speak_source == S2sSpeakSource::Translated,
                                        )
                                        .id("ob-tts-src-tl")
                                        .h(px(26.0))
                                        .px(px(10.0))
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            let mut s = this.state.lock();
                                            s.config.s2s.speak_source = S2sSpeakSource::Translated;
                                            s.save_all();
                                            s.notify_ui();
                                            cx.notify();
                                        }))
                                        .child("Translated Text"),
                                    )
                                    .child(
                                        fluent_btn(t, ctx.speak_source == S2sSpeakSource::Original)
                                            .id("ob-tts-src-orig")
                                            .h(px(26.0))
                                            .px(px(10.0))
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                let mut s = this.state.lock();
                                                s.config.s2s.speak_source =
                                                    S2sSpeakSource::Original;
                                                s.save_all();
                                                s.notify_ui();
                                                cx.notify();
                                            }))
                                            .child("Original Transcript"),
                                    ),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap(px(10.0))
                            .flex_wrap()
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(t.text_secondary)
                                    .child("Output playback device:"),
                            )
                            .child(
                                combo_trigger(t, out_dev_lbl, false)
                                    .id("ob-tts-out-cb")
                                    .w(px(280.0))
                                    .h(px(28.0))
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
                                                    max_height: 240.0,
                                                    searchable: true,
                                                    options: out_dev_opts.clone(),
                                                    on_select: Arc::new(move |val| {
                                                        let mut s = st_cb.lock();
                                                        s.config.s2s.output_device =
                                                            if val == "__default__" {
                                                                None
                                                            } else {
                                                                Some(val)
                                                            };
                                                        s.save_all();
                                                        s.notify_ui();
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
                            .justify_between()
                            .gap(px(10.0))
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(t.text_secondary)
                                    .child("Interrupt previous speech when a new utterance arrives:"),
                            )
                            .child(
                                div()
                                    .id("ob-tts-interrupt")
                                    .cursor_pointer()
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        let mut s = this.state.lock();
                                        s.config.s2s.interrupt_previous =
                                            !s.config.s2s.interrupt_previous;
                                        s.save_all();
                                        s.notify_ui();
                                        cx.notify();
                                    }))
                                    .child(fluent_switch(t, ctx.interrupt_previous)),
                            ),
                    ),
            )
    }
}

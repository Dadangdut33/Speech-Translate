use super::*;
use st_core::OverlayStyleKey;

pub(super) struct StepOverlayCtx {
    pub ov_mode: OverlayMode,
    pub always_on_top: bool,
    pub subtitle_style_enabled: bool,
    pub click_through: bool,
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
                                    .child("Floating Subtitle Overlay"),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(t.text_muted)
                                    .child("Choose how floating captions appear above games, videos, and meetings."),
                            ),
                    )
                    .child(
                        fluent_btn(t, false)
                            .id("ob-go-overlay")
                            .h(px(26.0))
                            .px(px(9.0))
                            .on_click(cx.listener(|this, _, _, _| {
                                let s = this.state.lock();
                                let _ = s
                                    .ui_tx
                                    .send(UiEvent::OpenSettingsSection(SettingsSection::Overlays));
                                let _ = s.ui_tx.send(UiEvent::ShowMainWindow);
                            }))
                            .child("Full Settings"),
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
}

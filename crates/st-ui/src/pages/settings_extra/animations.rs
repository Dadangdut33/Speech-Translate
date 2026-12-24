use crate::pages::settings_search::Locate;
use crate::app_view::SpeechTranslateApp;
use crate::fluent::*;
use gpui::*;
use st_core::AnimationPreset;

// ---------------------------------------------------------------------------
// ANIMATIONS SETTINGS PAGE
// ---------------------------------------------------------------------------
pub fn render_animations_settings(
    app: &mut SpeechTranslateApp,
    t: FluentTheme,
    cx: &mut Context<SpeechTranslateApp>,
) -> Div {
    let anim = app.state.lock().config.animations.clone();
    let presets = [
        AnimationPreset::Off,
        AnimationPreset::Snappy,
        AnimationPreset::Standard,
        AnimationPreset::Smooth,
    ];

    let mut preset_pills = div().flex().items_center().gap(px(6.0));
    for p in presets {
        let active = anim.preset == p;
        preset_pills = preset_pills.child(
            fluent_btn(t, active)
                .id(SharedString::from(format!("anim-preset-{p:?}")))
                .h(px(26.0))
                .px(px(10.0))
                .on_click(cx.listener(move |this, _, _, cx| {
                    let mut s = this.state.lock();
                    s.config.animations.preset = p;
                    s.config.animations.enabled = p != AnimationPreset::Off;
                    s.save_all();
                    cx.notify();
                }))
                .child(p.label()),
        );
    }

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
                        .text_base()
                        .font_weight(FontWeight::BOLD)
                        .text_color(t.text_primary)
                        .child("Animations & Motion"),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(t.text_muted)
                        .child("Fine-tune GPUI hardware-accelerated transitions, indicator glides, and popup motion (0% CPU at rest)."),
                ),
        )
        .child(setting_card(
            t,
            "sparkles",
            "Enable UI Animations",
            "Master toggle for all Fluent transitions, sliding nav pills, and smooth sidebar expansion.",
            div()
                .id("anim-master")
                .on_click(cx.listener(|this, _, _, cx| {
                    let mut s = this.state.lock();
                    s.config.animations.enabled = !s.config.animations.enabled;
                    s.save_all();
                    cx.notify();
                }))
                .child(fluent_switch(t, anim.enabled)),
        ).locate(app,t,"enable-ui-animations"))
        .child(setting_card(
            t,
            "gauge",
            "Motion Speed Preset",
            "Adjust transition curve duration across the entire desktop workspace.",
            preset_pills,
        ).locate(app,t,"motion-speed-preset"))
        .child(setting_card(
            t,
            "layout",
            "Page & Section Transitions",
            "Subtle fade and vertical slide when switching pages or Settings sections.",
            div()
                .id("anim-pages")
                .on_click(cx.listener(|this, _, _, cx| {
                    let mut s = this.state.lock();
                    s.config.animations.page_transitions = !s.config.animations.page_transitions;
                    s.save_all();
                    cx.notify();
                }))
                .child(fluent_switch(t, anim.page_transitions)),
        ).locate(app,t,"page-section-transitions"))
        .child(setting_card(
            t,
            "sliders",
            "Sliding Active Nav Indicator",
            "Smoothly glide the cyan active bar between navigation items.",
            div()
                .id("anim-nav-pill")
                .on_click(cx.listener(|this, _, _, cx| {
                    let mut s = this.state.lock();
                    s.config.animations.nav_indicator_slide = !s.config.animations.nav_indicator_slide;
                    s.save_all();
                    cx.notify();
                }))
                .child(fluent_switch(t, anim.nav_indicator_slide)),
        ).locate(app,t,"sliding-active-nav-indicator"))
        .child(setting_card(
            t,
            "menu",
            "Sidebar Collapse & Expand Motion",
            "Smoothly interpolate main navigation rail and Settings sidebar width.",
            div()
                .id("anim-sidebar")
                .on_click(cx.listener(|this, _, _, cx| {
                    let mut s = this.state.lock();
                    s.config.animations.sidebar_motion = !s.config.animations.sidebar_motion;
                    s.save_all();
                    cx.notify();
                }))
                .child(fluent_switch(t, anim.sidebar_motion)),
        ).locate(app,t,"sidebar-collapse-expand-motion"))
        .child(setting_card(
            t,
            "overlay",
            "Dropdown & Popup Motion",
            "Animated slide-down and opacity entrance for ComboBox menus and context menus.",
            div()
                .id("anim-popups")
                .on_click(cx.listener(|this, _, _, cx| {
                    let mut s = this.state.lock();
                    s.config.animations.popup_motion = !s.config.animations.popup_motion;
                    s.save_all();
                    cx.notify();
                }))
                .child(fluent_switch(t, anim.popup_motion)),
        ).locate(app,t,"dropdown-popup-motion"))
}

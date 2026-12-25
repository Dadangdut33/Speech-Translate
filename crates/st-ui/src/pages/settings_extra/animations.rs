use crate::app_view::SpeechTranslateApp;
use crate::dropdown_window::{
    DropdownOption, DropdownPopupWindow, DropdownRequest, popup_anchor_below_click,
};
use crate::fluent::*;
use crate::pages::settings_search::Locate;
use gpui::*;
use st_core::{AnimationPreset, MaxFpsPolicy, SmoothScrollCurve};
use std::sync::Arc;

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

    let monitor_hz = detect_monitor_refresh_hz();
    let max_fps_lbl = match anim.max_fps {
        MaxFpsPolicy::FollowMonitor => format!("Follow Monitor ({monitor_hz} Hz)"),
        MaxFpsPolicy::Custom(fps) => format!("{fps} FPS"),
        MaxFpsPolicy::Uncapped => "Uncapped".to_string(),
    };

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
                        .child("Fine-tune GPUI hardware-accelerated transitions, frame pacing, and smooth wheel scrolling (0% CPU at rest)."),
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
            "shield",
            "Reduce Motion",
            "Minimize transition movement and disable wheel easing while keeping crisp instant updates.",
            div()
                .id("anim-reduce-motion")
                .on_click(cx.listener(|this, _, _, cx| {
                    let mut s = this.state.lock();
                    s.config.animations.reduce_motion = !s.config.animations.reduce_motion;
                    s.save_all();
                    cx.notify();
                }))
                .child(fluent_switch(t, anim.reduce_motion)),
        ).locate(app,t,"reduce-motion"))
        .child(setting_card(
            t,
            "gauge",
            "Motion Speed Preset",
            "Adjust transition curve duration across the entire desktop workspace.",
            preset_pills,
        ).locate(app,t,"motion-speed-preset"))
        .child(setting_card(
            t,
            "gauge",
            "Max Frame Rate",
            format!(
                "Cap frame pacing for smooth scrolling and driven UI transitions (detected display refresh: {monitor_hz} Hz)."
            ),
            combo_trigger(t, max_fps_lbl, false)
                .id("anim-max-fps-cb")
                .w(px(195.0))
                .h(px(28.0))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, ev: &MouseDownEvent, win, cx| {
                        cx.stop_propagation();
                        let cur = this.state.lock().config.animations.max_fps;
                        let opts = vec![
                            DropdownOption::simple(
                                "follow",
                                format!("Follow Monitor ({monitor_hz} Hz)"),
                                cur == MaxFpsPolicy::FollowMonitor,
                            ),
                            DropdownOption::simple(
                                "60",
                                "60 FPS",
                                cur == MaxFpsPolicy::Custom(60),
                            ),
                            DropdownOption::simple(
                                "120",
                                "120 FPS",
                                cur == MaxFpsPolicy::Custom(120),
                            ),
                            DropdownOption::simple(
                                "144",
                                "144 FPS",
                                cur == MaxFpsPolicy::Custom(144),
                            ),
                            DropdownOption::simple(
                                "240",
                                "240 FPS",
                                cur == MaxFpsPolicy::Custom(240),
                            ),
                            DropdownOption::simple(
                                "uncapped",
                                "Uncapped",
                                cur == MaxFpsPolicy::Uncapped,
                            ),
                        ];
                        let st = this.state.clone();
                        let st_cb = st.clone();
                        DropdownPopupWindow::open(
                            st,
                            DropdownRequest {
                                screen_origin: popup_anchor_below_click(win, ev.position, 220.0),
                                width: 220.0,
                                max_height: 240.0,
                                searchable: false,
                                options: opts,
                                on_select: Arc::new(move |val| {
                                    let next = match val.as_str() {
                                        "60" => MaxFpsPolicy::Custom(60),
                                        "120" => MaxFpsPolicy::Custom(120),
                                        "144" => MaxFpsPolicy::Custom(144),
                                        "240" => MaxFpsPolicy::Custom(240),
                                        "uncapped" => MaxFpsPolicy::Uncapped,
                                        _ => MaxFpsPolicy::FollowMonitor,
                                    };
                                    let mut s = st_cb.lock();
                                    s.config.animations.max_fps = next;
                                    s.save_all();
                                    s.notify_ui();
                                }),
                            },
                            cx,
                        );
                    }),
                ),
        ).locate(app,t,"max-frame-rate"))
        .child(setting_card(
            t,
            "sliders",
            "Smooth Scrolling",
            "Ease discrete mouse-wheel scrolling across frames; trackpads remain 1:1 native.",
            div()
                .flex()
                .items_center()
                .gap(px(8.0))
                .child(
                    combo_trigger(t, anim.smooth_scroll_mode.label(), false)
                        .id("anim-scroll-curve-cb")
                        .w(px(136.0))
                        .h(px(28.0))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, ev: &MouseDownEvent, win, cx| {
                                cx.stop_propagation();
                                let cur = this.state.lock().config.animations.smooth_scroll_mode;
                                let curves = [
                                    ("quadratic", SmoothScrollCurve::Quadratic),
                                    ("cosine", SmoothScrollCurve::Cosine),
                                    ("linear", SmoothScrollCurve::Linear),
                                    ("constant", SmoothScrollCurve::Constant),
                                    ("no_smooth", SmoothScrollCurve::NoSmooth),
                                ];
                                let opts = curves
                                    .into_iter()
                                    .map(|(k, c)| DropdownOption::simple(k, c.label(), cur == c))
                                    .collect();
                                let st = this.state.clone();
                                let st_cb = st.clone();
                                DropdownPopupWindow::open(
                                    st,
                                    DropdownRequest {
                                        screen_origin: popup_anchor_below_click(
                                            win,
                                            ev.position,
                                            170.0,
                                        ),
                                        width: 170.0,
                                        max_height: 200.0,
                                        searchable: false,
                                        options: opts,
                                        on_select: Arc::new(move |val| {
                                            let next = match val.as_str() {
                                                "cosine" => SmoothScrollCurve::Cosine,
                                                "linear" => SmoothScrollCurve::Linear,
                                                "constant" => SmoothScrollCurve::Constant,
                                                "no_smooth" => SmoothScrollCurve::NoSmooth,
                                                _ => SmoothScrollCurve::Quadratic,
                                            };
                                            let mut s = st_cb.lock();
                                            s.config.animations.smooth_scroll_mode = next;
                                            s.config.animations.smooth_scrolling =
                                                next != SmoothScrollCurve::NoSmooth;
                                            s.save_all();
                                            s.notify_ui();
                                        }),
                                    },
                                    cx,
                                );
                            }),
                        ),
                )
                .child(
                    div()
                        .id("anim-smooth-scroll-sw")
                        .on_click(cx.listener(|this, _, _, cx| {
                            let mut s = this.state.lock();
                            s.config.animations.smooth_scrolling =
                                !s.config.animations.smooth_scrolling;
                            if s.config.animations.smooth_scrolling
                                && s.config.animations.smooth_scroll_mode
                                    == SmoothScrollCurve::NoSmooth
                            {
                                s.config.animations.smooth_scroll_mode =
                                    SmoothScrollCurve::Quadratic;
                            }
                            s.save_all();
                            cx.notify();
                        }))
                        .child(fluent_switch(t, anim.smooth_scrolling)),
                ),
        ).locate(app,t,"smooth-scrolling"))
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
            "Smoothly glide the active bar between navigation items.",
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

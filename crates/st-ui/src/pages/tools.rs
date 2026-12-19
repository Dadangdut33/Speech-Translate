use crate::app_view::SpeechTranslateApp;
use crate::editor_window::SubtitleEditorWindow;
use crate::fluent::*;
use crate::overlay::{OverlayToolbarWindow, SubtitleOverlayWindow};
use crate::quick_control_window::QuickControlWindow;
use crate::state::UiEvent;
use gpui::*;
use st_core::OverlayMode;

/// Window Manager ("Tools") page matching Screen Translate Image #2:
/// Manages Main Window, Subtitle Overlay (Combined 1-window or Separate 2-window), and Subtitle Editor.
pub fn render_tools_page(
    app: &mut SpeechTranslateApp,
    t: FluentTheme,
    cx: &mut Context<SpeechTranslateApp>,
) -> Div {
    let (
        main_bounds,
        main_top,
        ov_bounds,
        ov_cfg,
        ov_mode,
        comb_open,
        src_open,
        tl_open,
        tb_open,
        ed_open,
        qc_open,
    ) = {
        let s = app.state.lock();
        (
            s.main_win_bounds,
            s.main_win_always_on_top,
            s.overlay_win_bounds,
            s.config.overlay.clone(),
            s.config.overlay_mode,
            s.combined_overlay_win.is_some(),
            s.source_overlay_win.is_some(),
            s.translated_overlay_win.is_some(),
            s.any_toolbar_open(),
            s.editor_win.is_some(),
            s.quick_control_win.is_some(),
        )
    };

    let any_ov_open = comb_open || src_open || tl_open;
    let ov_state_str = if comb_open {
        "Visible (1 Combined Window)"
    } else if src_open || tl_open {
        "Visible (2 Separate Windows)"
    } else {
        "Hidden"
    };

    let tint_presets = ["#141414", "#000000", "#0f172a", "#1e1b4b", "#064e3b"];
    let mut tint_swatches = div().flex().items_center().gap(px(6.0));
    for hex in tint_presets {
        let col = parse_hex_color(hex, rgb(0x141414));
        let is_cur = ov_cfg.background_hex.eq_ignore_ascii_case(hex);
        tint_swatches = tint_swatches.child(
            div()
                .id(SharedString::from(format!("tl-tint-{hex}")))
                .w(px(20.0))
                .h(px(20.0))
                .rounded(px(4.0))
                .bg(col)
                .border_2()
                .border_color(if is_cur { t.accent } else { t.border_control })
                .cursor_pointer()
                .on_click(cx.listener(move |this, _, _, cx| {
                    let mut s = this.state.lock();
                    s.config.overlay.background_hex = hex.to_string();
                    s.save_all();
                    cx.notify();
                })),
        );
    }

    div().size_full().child(
        div()
            .id("tools-scroll")
            .size_full()
            .overflow_y_scroll()
        .flex()
        .flex_col()
        .gap(px(12.0))
        // Header Card
        .child(
            group_box(t)
                .flex()
                .flex_col()
                .gap(px(4.0))
                .child(
                    div()
                        .text_xl()
                        .font_weight(FontWeight::BOLD)
                        .text_color(t.text_primary)
                        .child("Tools"),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(t.text_muted)
                        .child("Manage the main window, floating subtitle overlays, and the subtitle editor window."),
                ),
        )
        // Main Window Card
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
                                .text_sm()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(t.text_primary)
                                .child("Main Window"),
                        )
                        .child(div().text_xs().text_color(t.success).child("Visible")),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .child(
                            guarded_btn(
                                t,
                                "tools-main-hide",
                                false,
                                ActionGuard::ready("Minimize the main window (accessible from System Tray)"),
                                cx.listener(|_, _, win, _| {
                                    win.minimize_window();
                                }),
                            )
                            .child("Hide"),
                        )
                        .child(
                            guarded_btn(
                                t,
                                "tools-main-quit",
                                false,
                                ActionGuard::ready("Quit Speech Translate cleanly"),
                                cx.listener(|this, _, _, _| {
                                    let _ = this.state.lock().ui_tx.send(UiEvent::QuitApp);
                                }),
                            )
                            .child("Quit"),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(2.0))
                        .text_xs()
                        .text_color(t.text_secondary)
                        .child("State: Visible (Single Instance)")
                        .child(format!("Position: {:.0}, {:.0}", main_bounds.0, main_bounds.1))
                        .child(format!("Size: {:.0} x {:.0}", main_bounds.2, main_bounds.3)),
                )
                .child(
                    div()
                        .id("tools-main-ontop")
                        .on_click(cx.listener(|this, _, window, cx| {
                            let next = {
                                let mut s = this.state.lock();
                                s.main_win_always_on_top = !s.main_win_always_on_top;
                                s.main_win_always_on_top
                            };
                            crate::platform::apply_overlay_window_flags(window, next, false);
                            cx.notify();
                        }))
                        .child(fluent_checkbox(t, main_top, "Always on top")),
                ),
        )
        // Floating Subtitle Overlay Card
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
                                .text_sm()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(t.text_primary)
                                .child("Subtitle Overlay Window"),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(if any_ov_open { t.accent } else { t.text_muted })
                                .child(ov_state_str),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .flex_wrap()
                        .child(
                            guarded_btn(
                                t,
                                "tools-ov-show-comb",
                                ov_mode != OverlayMode::Separate && any_ov_open,
                                ActionGuard::ready("Open or focus the single combined Bilingual Subtitle Overlay"),
                                cx.listener(|this, _, _, cx| {
                                    SubtitleOverlayWindow::open(
                                        this.state.clone(),
                                        OverlayMode::Bilingual,
                                        cx,
                                    );
                                    cx.notify();
                                }),
                            )
                            .child("Show Combined (1 Window)"),
                        )
                        .child(
                            guarded_btn(
                                t,
                                "tools-ov-show-sep",
                                ov_mode == OverlayMode::Separate && any_ov_open,
                                ActionGuard::ready("Open or focus 2 separate overlays (Source + Translated)"),
                                cx.listener(|this, _, _, cx| {
                                    SubtitleOverlayWindow::open(
                                        this.state.clone(),
                                        OverlayMode::Separate,
                                        cx,
                                    );
                                    cx.notify();
                                }),
                            )
                            .child("Show Separate (2 Windows)"),
                        )
                        .child(
                            guarded_btn(
                                t,
                                "tools-ov-tb",
                                tb_open,
                                ActionGuard::check(
                                    any_ov_open,
                                    "Show or focus the detached floating overlay toolbar above the overlay",
                                    "Open a subtitle overlay first",
                                ),
                                cx.listener(|this, _, _, cx| {
                                    OverlayToolbarWindow::open(this.state.clone(), None, cx);
                                    cx.notify();
                                }),
                            )
                            .child("Floating Toolbar"),
                        )
                        .child(
                            guarded_btn(
                                t,
                                "tools-ov-close",
                                false,
                                ActionGuard::check(
                                    any_ov_open || tb_open,
                                    "Close all open subtitle overlay windows and floating toolbar",
                                    "No subtitle overlay window is currently open",
                                ),
                                cx.listener(|this, _, _, cx| {
                                    SubtitleOverlayWindow::close_all(&this.state, cx);
                                    cx.notify();
                                }),
                            )
                            .child("Close"),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(2.0))
                        .text_xs()
                        .text_color(t.text_secondary)
                        .child(format!("State: {ov_state_str}"))
                        .child(format!("Position: {:.0}, {:.0}", ov_bounds.0, ov_bounds.1))
                        .child(format!("Size: {:.0} x {:.0}", ov_bounds.2, ov_bounds.3)),
                )
                // Opacity bar + steppers
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(10.0))
                        .child(div().text_xs().text_color(t.text_secondary).child("Opacity"))
                        .child(
                            fluent_btn(t, false)
                                .id("tools-ov-op-dn")
                                .h(px(24.0))
                                .px(px(8.0))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    let mut s = this.state.lock();
                                    s.config.overlay.opacity = (s.config.overlay.opacity - 0.1).max(0.0);
                                    s.save_all();
                                    cx.notify();
                                }))
                                .child("-"),
                        )
                        .child(
                            div()
                                .flex_1()
                                .h(px(5.0))
                                .rounded(px(999.0))
                                .bg(t.bg_input)
                                .child(
                                    div()
                                        .h_full()
                                        .w(relative(ov_cfg.opacity.clamp(0.0, 1.0)))
                                        .rounded(px(999.0))
                                        .bg(t.accent),
                                ),
                        )
                        .child(
                            fluent_btn(t, false)
                                .id("tools-ov-op-up")
                                .h(px(24.0))
                                .px(px(8.0))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    let mut s = this.state.lock();
                                    s.config.overlay.opacity = (s.config.overlay.opacity + 0.1).min(1.0);
                                    s.save_all();
                                    cx.notify();
                                }))
                                .child("+"),
                        )
                        .child(
                            div()
                                .w(px(36.0))
                                .text_xs()
                                .text_color(t.text_secondary)
                                .child(format!("{:.0}%", ov_cfg.opacity * 100.0)),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(16.0))
                        .child(
                            div()
                                .id("tools-ov-pin")
                                .on_click(cx.listener(|this, _, _, cx| {
                                    let mut s = this.state.lock();
                                    let next = !s.config.overlay.always_on_top;
                                    for k in [
                                        st_core::OverlayStyleKey::Combined,
                                        st_core::OverlayStyleKey::SeparateSource,
                                        st_core::OverlayStyleKey::SeparateTranslated,
                                    ] {
                                        s.config.overlay.update_appearance(k, |a| a.always_on_top = next);
                                    }
                                    s.save_all();
                                    cx.notify();
                                }))
                                .child(fluent_checkbox(t, ov_cfg.always_on_top, "Always on top")),
                        )
                        .child(
                            div()
                                .id("tools-ov-lock")
                                .on_click(cx.listener(|this, _, _, cx| {
                                    let mut s = this.state.lock();
                                    let next = !s.config.overlay.lock_position;
                                    for k in [
                                        st_core::OverlayStyleKey::Combined,
                                        st_core::OverlayStyleKey::SeparateSource,
                                        st_core::OverlayStyleKey::SeparateTranslated,
                                    ] {
                                        s.config.overlay.update_appearance(k, |a| a.lock_position = next);
                                    }
                                    s.save_all();
                                    cx.notify();
                                }))
                                .child(fluent_checkbox(t, ov_cfg.lock_position, "Lock Position & Size")),
                        )
                        .child(
                            div()
                                .id("tools-ov-ct")
                                .on_click(cx.listener(|this, _, _, cx| {
                                    let mut s = this.state.lock();
                                    let next = !s.config.overlay.click_through;
                                    for k in [
                                        st_core::OverlayStyleKey::Combined,
                                        st_core::OverlayStyleKey::SeparateSource,
                                        st_core::OverlayStyleKey::SeparateTranslated,
                                    ] {
                                        s.config.overlay.update_appearance(k, |a| a.click_through = next);
                                    }
                                    s.save_all();
                                    cx.notify();
                                }))
                                .child(fluent_checkbox(t, ov_cfg.click_through, "Click-through")),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(10.0))
                        .child(
                            div()
                                .text_xs()
                                .text_color(t.text_secondary)
                                .child(format!("Tint color  {}", ov_cfg.background_hex)),
                        )
                        .child(tint_swatches),
                ),
        )
        // Subtitle Editor Window Card (strictly 1 window)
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
                                .text_sm()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(t.text_primary)
                                .child("Subtitle Editor Window"),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(if ed_open { t.success } else { t.text_muted })
                                .child(if ed_open { "Open (1 Window)" } else { "Closed" }),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .child(
                            guarded_btn(
                                t,
                                "tools-ed-open",
                                false,
                                ActionGuard::ready("Open or focus the Subtitle Editor window"),
                                cx.listener(|this, _, _, cx| {
                                    SubtitleEditorWindow::open(this.state.clone(), cx);
                                    cx.notify();
                                }),
                            )
                            .child(if ed_open { "Focus Editor" } else { "Open Editor" }),
                        )
                        .child(
                            guarded_btn(
                                t,
                                "tools-ed-close",
                                false,
                                ActionGuard::check(
                                    ed_open,
                                    "Close the Subtitle Editor window",
                                    "Subtitle Editor window is not currently open",
                                ),
                                cx.listener(|this, _, _, cx| {
                                    if let Some(h) = this.state.lock().editor_win.take() {
                                        let _ = h.update(cx, |_, w, _| w.remove_window());
                                    }
                                    cx.notify();
                                }),
                            )
                            .child("Close"),
                        ),
                ),
        )
        // Quick Control Floating Window Card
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
                                .text_sm()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(t.text_primary)
                                .child("Quick Control Window"),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(if qc_open { t.success } else { t.text_muted })
                                .child(if qc_open { "Open (1 Window)" } else { "Closed" }),
                        ),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(t.text_muted)
                        .child("Compact always-on-top bar with live dB/noise meter and Mic, Speaker, Pause, Monitor, Translate, Overlay, and Clear controls."),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .child(
                            guarded_btn(
                                t,
                                "tools-qc-toggle",
                                qc_open,
                                ActionGuard::ready("Toggle the floating Quick Control window"),
                                cx.listener(|this, _, _, cx| {
                                    QuickControlWindow::toggle(this.state.clone(), cx);
                                    cx.notify();
                                }),
                            )
                            .child(if qc_open { "Hide Quick Control" } else { "Open Quick Control" }),
                        ),
                ),
        ),
    )
}

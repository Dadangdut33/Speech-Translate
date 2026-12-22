use crate::{
    app_view::SpeechTranslateApp,
    editor_window::SubtitleEditorWindow,
    fluent::*,
    overlay::SubtitleOverlayWindow,
    quick_control_window::QuickControlWindow,
    state::{SettingsSection, UiEvent},
};
use gpui::*;
use st_core::{OverlayMode, OverlayStyleKey};

fn window_row(
    t: FluentTheme,
    icon: &'static str,
    title: &'static str,
    detail: String,
    open: bool,
) -> Div {
    div()
        .flex()
        .items_center()
        .gap(px(10.))
        .h(px(52.))
        .flex_shrink_0()
        .child(
            div()
                .size(px(32.))
                .flex_shrink_0()
                .rounded(px(7.))
                .bg(t.bg_input)
                .flex()
                .items_center()
                .justify_center()
                .child(fluent_icon(
                    icon,
                    17.,
                    if open { t.accent } else { t.text_muted },
                )),
        )
        .child(
            div()
                .flex_1()
                .min_w(px(0.))
                .flex()
                .flex_col()
                .gap(px(2.))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(7.))
                        .child(div().font_weight(FontWeight::SEMIBOLD).child(title))
                        .child(div().size(px(6.)).rounded_full().bg(if open {
                            t.success
                        } else {
                            t.text_muted
                        })),
                )
                .child(div().truncate().text_color(t.text_secondary).child(detail)),
        )
}

fn appearance(
    t: FluentTheme,
    key: OverlayStyleKey,
    open: bool,
    app: &SpeechTranslateApp,
    cx: &mut Context<SpeechTranslateApp>,
) -> Div {
    let a = app.state.lock().config.overlay.appearance_for(key);
    let label = match key {
        OverlayStyleKey::Combined => "Combined",
        OverlayStyleKey::SeparateSource => "Original",
        OverlayStyleKey::SeparateTranslated => "Translation",
    };
    let mut toggles = div().flex().gap(px(4.)).items_center();
    for (name, icon, active, tip) in [
        ("pin", "pin", a.always_on_top, "Keep this overlay on top"),
        ("lock", "lock", a.lock_position, "Lock position and size"),
        (
            "click",
            "click-through",
            a.click_through,
            "Pass clicks through this overlay. Turn off here to interact again.",
        ),
        (
            "toolbar",
            "menu",
            a.show_toolbar,
            "Show the floating toolbar",
        ),
    ] {
        toggles = toggles.child(guarded_icon_btn(
            t,
            SharedString::from(format!("tools-{label}-{name}")),
            icon,
            active,
            ActionGuard::ready(tip),
            cx.listener(move |this, _, _, cx| {
                let mut s = this.state.lock();
                s.config.overlay.update_appearance(key, |a| match name {
                    "pin" => a.always_on_top = !a.always_on_top,
                    "lock" => a.lock_position = !a.lock_position,
                    "click" => a.click_through = !a.click_through,
                    _ => a.show_toolbar = !a.show_toolbar,
                });
                s.mark_save_dirty();
                drop(s);
                cx.notify();
            }),
        ));
    }
    let mut colors = div().flex().items_center().gap(px(4.));
    for hex in ["#141414", "#000000", "#0f172a", "#1e1b4b", "#064e3b"] {
        let current = a.background_hex.eq_ignore_ascii_case(hex);
        colors = colors.child(with_fluent_tooltip(
            div()
                .id(SharedString::from(format!("tools-{label}-{hex}")))
                .size(px(17.))
                .rounded(px(4.))
                .bg(parse_hex_color(hex, t.bg_input))
                .cursor_pointer()
                .border_2()
                .border_color(if current { t.accent } else { t.border_control })
                .on_click(cx.listener(move |this, _, _, cx| {
                    let mut s = this.state.lock();
                    s.config
                        .overlay
                        .update_appearance(key, |a| a.background_hex = hex.into());
                    s.mark_save_dirty();
                    drop(s);
                    cx.notify();
                })),
            t,
            format!("{label} background · {hex}"),
            false,
        ));
    }
    div()
        .flex()
        .items_center()
        .gap(px(10.))
        .debug_selector(move || format!("tools-style-{label}"))
        .h(px(42.))
        .flex_shrink_0()
        .child(
            div()
                .w(px(90.))
                .flex_shrink_0()
                .flex()
                .items_center()
                .gap(px(6.))
                .child(div().size(px(6.)).rounded_full().bg(if open {
                    t.success
                } else {
                    t.text_muted
                }))
                .child(label),
        )
        .child(toggles)
        .child(fluent_slider(
            SharedString::from(format!("tools-opacity-{label}")),
            t,
            a.opacity,
            cx.listener(move |this, value: &f32, _, cx| {
                let mut s = this.state.lock();
                s.config
                    .overlay
                    .update_appearance(key, |a| a.opacity = *value);
                s.mark_save_dirty();
                drop(s);
                cx.notify();
            }),
        ))
        .child(
            div()
                .w(px(34.))
                .text_right()
                .child(format!("{:.0}%", a.opacity * 100.)),
        )
        .child(colors)
        .child(guarded_icon_btn(
            t,
            SharedString::from(format!("tools-style-{label}")),
            "settings",
            false,
            ActionGuard::ready(format!("Edit {label} appearance, text and word limits")),
            cx.listener(move |this, _, _, cx| {
                this.state.lock().settings_overlay_tab = key;
                this.navigate_to_settings_section(SettingsSection::Overlays, cx);
            }),
        ))
}

pub fn render_tools_page(
    app: &mut SpeechTranslateApp,
    t: FluentTheme,
    cx: &mut Context<SpeechTranslateApp>,
) -> Div {
    let (
        bounds,
        top,
        editor,
        dirty,
        saving,
        editor_text,
        quick,
        pin,
        mode,
        combined,
        original,
        translation,
    ) = {
        let s = app.state.lock();
        let ed = &s.editor;
        let text = if s.editor_win.is_none() {
            "Closed".into()
        } else if ed.home {
            "Editor hub".into()
        } else {
            format!(
                "{} · {} cues{}",
                ed.transcript.title,
                ed.transcript.segments.len(),
                if ed.saving {
                    " · Saving"
                } else if ed.dirty() {
                    " · Unsaved edits"
                } else {
                    ""
                }
            )
        };
        (
            s.main_win_bounds,
            s.main_win_always_on_top,
            s.editor_win,
            ed.dirty(),
            ed.saving,
            text,
            s.quick_control_win.is_some(),
            s.config.quick_control_always_on_top,
            s.config.overlay_mode,
            s.combined_overlay_win.is_some(),
            s.source_overlay_win.is_some(),
            s.translated_overlay_win.is_some(),
        )
    };
    let visible = combined || original || translation;
    let mut modes = div().flex().items_center().gap(px(5.));
    for (id, label, target) in [
        ("tools-ov-show-comb", "Combined", OverlayMode::Bilingual),
        ("tools-ov-show-sep", "Separate", OverlayMode::Separate),
        (
            "tools-original",
            "Original only",
            OverlayMode::TranscribeOnly,
        ),
        (
            "tools-translation",
            "Translation only",
            OverlayMode::TranslateOnly,
        ),
    ] {
        modes = modes.child(
            guarded_btn(
                t,
                id,
                visible && mode == target,
                ActionGuard::ready(format!("Open or focus · {label}")),
                cx.listener(move |this, _, _, cx| {
                    SubtitleOverlayWindow::open(this.state.clone(), target, cx)
                }),
            )
            .debug_selector(move || id.into())
            .flex_1()
            .px(px(5.))
            .child(label),
        );
    }
    let mut styles = div().flex().flex_col();
    if mode == OverlayMode::Separate {
        styles = styles
            .child(appearance(
                t,
                OverlayStyleKey::SeparateSource,
                original,
                app,
                cx,
            ))
            .child(fluent_divider(t))
            .child(appearance(
                t,
                OverlayStyleKey::SeparateTranslated,
                translation,
                app,
                cx,
            ));
    } else {
        styles = styles.child(appearance(t, OverlayStyleKey::Combined, combined, app, cx));
    }
    let windows = group_box(t)
        .py(px(3.))
        .flex()
        .flex_col()
        .child(
            window_row(
                t,
                "layout",
                "Main window",
                format!("Visible · {:.0} × {:.0}", bounds.2, bounds.3),
                true,
            )
            .child(guarded_icon_btn(
                t,
                "tools-main-ontop",
                "pin",
                top,
                ActionGuard::check(
                    cfg!(target_os = "windows"),
                    "Always on top",
                    "Use your desktop window manager to pin this window",
                ),
                cx.listener(|this, _, win, cx| {
                    let next = {
                        let mut s = this.state.lock();
                        s.main_win_always_on_top = !s.main_win_always_on_top;
                        s.main_win_always_on_top
                    };
                    crate::platform::set_window_topmost(win, next);
                    cx.notify();
                }),
            ))
            .child(
                fluent_btn(t, false)
                    .id("tools-main-hide")
                    .w(px(88.))
                    .child("Minimize")
                    .on_click(|_, win, _| win.minimize_window()),
            )
            .child(
                fluent_btn(t, false)
                    .id("tools-quit")
                    .w(px(70.))
                    .child("Quit")
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.state.lock().request_confirm(
                            "Quit Speech Translate?",
                            "This will stop active recording and close all windows.",
                            "Quit",
                            true,
                            |s| {
                                let _ = s.ui_tx.send(UiEvent::QuitApp);
                            },
                        );
                        cx.notify();
                    })),
            ),
        )
        .child(fluent_divider(t))
        .child(
            window_row(
                t,
                "gauge",
                "Quick Control",
                if quick {
                    "Open · Live controls"
                } else {
                    "Closed"
                }
                .into(),
                quick,
            )
            .child(guarded_icon_btn(
                t,
                "tools-qc-pin",
                "pin",
                pin,
                ActionGuard::ready("Keep Quick Control on top"),
                cx.listener(|this, _, _, cx| {
                    let mut s = this.state.lock();
                    s.config.quick_control_always_on_top = !s.config.quick_control_always_on_top;
                    s.mark_save_dirty();
                    drop(s);
                    cx.notify();
                }),
            ))
            .child(
                fluent_btn(t, false)
                    .id("tools-qc-open")
                    .w(px(88.))
                    .child(if quick { "Focus" } else { "Open" })
                    .on_click(cx.listener(|this, _, _, cx| {
                        QuickControlWindow::open(this.state.clone(), cx)
                    })),
            )
            .child(
                guarded_btn(
                    t,
                    "tools-qc-close",
                    false,
                    ActionGuard::check(quick, "Close Quick Control", "Already closed"),
                    cx.listener(|this, _, _, cx| {
                        QuickControlWindow::toggle(this.state.clone(), cx)
                    }),
                )
                .w(px(70.))
                .child("Close"),
            ),
        )
        .child(fluent_divider(t))
        .child(
            window_row(
                t,
                "editor",
                "Subtitle Editor",
                editor_text,
                editor.is_some(),
            )
            .child(
                fluent_btn(t, false)
                    .id("tools-ed-open")
                    .w(px(88.))
                    .child(if editor.is_some() { "Focus" } else { "Open" })
                    .on_click(cx.listener(|this, _, _, cx| {
                        SubtitleEditorWindow::open(this.state.clone(), cx)
                    })),
            )
            .child(
                guarded_btn(
                    t,
                    "tools-ed-close",
                    false,
                    ActionGuard::check(
                        editor.is_some() && !saving,
                        if dirty {
                            "Review unsaved edits before closing"
                        } else {
                            "Close the editor"
                        },
                        if saving {
                            "Saving in progress"
                        } else {
                            "Already closed"
                        },
                    ),
                    cx.listener(|this, _, _, cx| {
                        let (handle, dirty) = {
                            let mut s = this.state.lock();
                            if s.editor.saving {
                                return;
                            }
                            let dirty = s.editor.dirty();
                            if dirty {
                                s.editor.close_requested = true;
                            }
                            (s.editor_win, dirty)
                        };
                        if let Some(h) = handle {
                            cx.defer(move |cx| {
                                let _ = h.update(cx, |_, win, _| {
                                    if dirty {
                                        crate::platform::focus_window_async(win)
                                    } else {
                                        win.remove_window()
                                    }
                                });
                            });
                        }
                    }),
                )
                .debug_selector(|| "tools-close-editor".into())
                .w(px(70.))
                .child("Close"),
            ),
        );
    let overlays = group_box(t)
        .flex()
        .flex_col()
        .gap(px(7.))
        .py(px(9.))
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(9.))
                .child(fluent_icon("overlay", 17., t.accent))
                .child(
                    div()
                        .text_sm()
                        .font_weight(FontWeight::SEMIBOLD)
                        .child("Subtitle overlays"),
                )
                .child(div().flex_1().text_color(t.text_secondary).child(
                    match (combined, original, translation) {
                        (true, _, _) => "Open",
                        (_, true, true) => "2 open",
                        (_, true, false) => "Original open",
                        (_, false, true) => "Translation open",
                        _ => "Closed",
                    },
                ))
                .child(
                    guarded_btn(
                        t,
                        "tools-ov-close",
                        false,
                        ActionGuard::check(
                            visible,
                            "Close all floating subtitles",
                            "No subtitles open",
                        ),
                        cx.listener(|this, _, _, cx| {
                            let state = this.state.clone();
                            cx.defer(move |cx| SubtitleOverlayWindow::close_all(&state, cx));
                        }),
                    )
                    .child("Close overlays"),
                ),
        )
        .child(modes)
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(10.))
                .text_color(t.text_secondary)
                .child(div().w(px(90.)).child("Window"))
                .child(div().w(px(140.)).child("Controls"))
                .child(div().flex_1().child("Background opacity"))
                .child(div().w(px(145.)).child("Tint")),
        )
        .child(styles);
    div()
        .relative()
        .size_full()
        .text_xs()
        .child(
            div()
                .id("tools-scroll")
                .size_full()
                .overflow_y_scroll()
                .track_scroll(&app.tools_scroll)
                .pr(px(10.))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(10.))
                        .child(
                            div()
                                .text_lg()
                                .font_weight(FontWeight::SEMIBOLD)
                                .child("Window tools"),
                        )
                        .child(windows)
                        .child(overlays),
                ),
        )
        .child(fluent_v_scrollbar(t, &app.tools_scroll))
}

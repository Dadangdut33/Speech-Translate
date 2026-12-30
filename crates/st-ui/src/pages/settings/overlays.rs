use super::super::settings_search::Locate;
use crate::app_view::SpeechTranslateApp;
use crate::dropdown_window::{
    DropdownOption, DropdownPopupWindow, DropdownRequest, popup_anchor_below_click,
};
use crate::fluent::*;
use crate::state::{InfoSeverity, SettingsSection};
use gpui::prelude::FluentBuilder;
use gpui::*;
use std::sync::Arc;

pub(super) fn render_overlays(
    app: &mut SpeechTranslateApp,
    t: FluentTheme,
    cx: &mut Context<SpeechTranslateApp>,
) -> Div {
    let (style_key, ov, yt_override) = {
        let s = app.state.lock();
        let k = s.settings_overlay_tab;
        (
            k,
            s.config.overlay.appearance_for(k),
            s.overlay_preview_yt_override,
        )
    };
    let preview_yt = yt_override.unwrap_or(ov.subtitle_style_enabled);

    let mode_tab = |target: st_core::OverlayStyleKey, cx: &mut Context<SpeechTranslateApp>| {
        pivot_tab(t, target.label(), style_key == target)
            .id(SharedString::from(format!("ov-mode-tab-{target:?}")))
            .on_click(cx.listener(move |this, _, _, cx| {
                let anim_cfg = {
                    let mut s = this.state.lock();
                    s.settings_overlay_tab = target;
                    s.config.animations.clone()
                };
                this.animator.trigger_tab_switch(&anim_cfg);
                cx.notify();
            }))
    };

    let preview_bg = parse_hex_color(&ov.background_hex, rgb(0x141414));
    let preview_bg_a = Rgba {
        a: if preview_yt {
            0.0
        } else {
            ov.opacity.clamp(0.0, 1.0)
        },
        ..preview_bg
    };
    let preview_border = Rgba {
        a: if preview_yt && ov.subtitle_hide_border_idle {
            0.12
        } else {
            ov.border_opacity.clamp(0.08, 1.0)
        },
        ..parse_hex_color(&ov.border_color_hex, t.accent)
    };
    let pill_bg = Rgba {
        a: ov.subtitle_pill_opacity.clamp(0.15, 1.0),
        ..parse_hex_color(&ov.subtitle_pill_bg_hex, rgb(0x080808))
    };
    let tc_col = parse_hex_color(&ov.text_color_hex, rgb(0xffffff));
    let tl_col = parse_hex_color(&ov.translated_color_hex, t.accent);
    let show_orig_prev = style_key != st_core::OverlayStyleKey::SeparateTranslated;
    let show_tl_prev = style_key != st_core::OverlayStyleKey::SeparateSource;

    div()
        .flex()
        .flex_col()
        .gap(px(10.0))
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap(px(10.0))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(2.0))
                        .child(div().text_lg().font_weight(FontWeight::BOLD).child("Subtitle Overlay"))
                        .child(
                            div()
                                .text_xs()
                                .text_color(t.text_muted)
                                .child("Configure appearance and behavior independently for Combined, Separate Captured, and Separate Translated windows."),
                        ),
                )
                .child(
                    div()
                        .flex_shrink_0()
                        .flex()
                        .gap(px(6.0))
                        .child(
                            fluent_btn(t, true)
                                .id("ov-go-toolbar")
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.navigate_to_settings_section(
                                        SettingsSection::OverlayToolbar,
                                        cx,
                                    );
                                }))
                                .child(fluent_icon("layout", 13.0, t.accent_text))
                                .child("Customize Toolbar..."),
                        )
                        .child(
                            fluent_btn(t, false)
                                .id("ov-go-tasks")
                                .on_click(cx.listener(|this, _, _, cx| {
                                    crate::task_editor_window::CustomTasksManagerWindow::open(
                                        this.state.clone(),
                                        cx,
                                    );
                                }))
                                .child(fluent_icon("star", 13.0, t.accent))
                                .child("Custom Tasks"),
                        ),
                ),
        )
        .child(open_preference(app,t,true,cx))
        .child(open_preference(app,t,false,cx))
        // Mode Selector Pivot Tabs: Combined | Separate: Captured | Separate: Translated
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap(px(10.0))
                .border_b_1()
                .border_color(t.border_subtle)
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(4.0))
                        .child(mode_tab(st_core::OverlayStyleKey::Combined, cx))
                        .child(mode_tab(st_core::OverlayStyleKey::SeparateSource, cx))
                        .child(mode_tab(st_core::OverlayStyleKey::SeparateTranslated, cx)),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.0))
                        .pb(px(4.0))
                        .child(
                            fluent_btn(t, false)
                                .id("ov-copy-all")
                                .h(px(26.0))
                                .px(px(9.0))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    let mut s = this.state.lock();
                                    s.config.overlay.copy_appearance_to_all(style_key);
                                    s.save_all();
                                    s.set_notice(
                                        InfoSeverity::Success,
                                        format!("Copied {} style to all 3 overlay modes.", style_key.label()),
                                    );
                                    cx.notify();
                                }))
                                .child(fluent_icon("copy", 12.0, t.text_primary))
                                .child("Apply to All Modes"),
                        )
                        .child(
                            fluent_btn(t, false)
                                .id("ov-reset-mode")
                                .h(px(26.0))
                                .px(px(9.0))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.state.lock().request_confirm(
                                        format!("Reset {} Overlay?", style_key.label()),
                                        format!("Restore all appearance, font, border, and subtitle pill options for {} back to defaults?", style_key.label()),
                                        "Reset Mode",
                                        true,
                                        move |s| {
                                            s.config.overlay.reset_appearance(style_key);
                                            s.save_all();
                                            s.set_notice(
                                                InfoSeverity::Info,
                                                format!("Reset {} overlay defaults.", style_key.label()),
                                            );
                                        },
                                    );
                                    cx.notify();
                                }))
                                .child(fluent_icon("refresh", 12.0, t.text_primary))
                                .child("Reset Mode"),
                        ),
                ),
        )
        // Live Mode Preview Banner
        .child(
            group_box(t)
                .flex()
                .flex_col()
                .gap(px(8.0))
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
                                .items_center()
                                .gap(px(8.0))
                                .child(
                                    div()
                                        .text_xs()
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(t.text_primary)
                                        .child(format!("Preview · {}", style_key.label())),
                                )
                                .child(
                                    div()
                                        .text_size(px(11.0))
                                        .text_color(t.text_muted)
                                        .child(style_key.description()),
                                ),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(4.0))
                                .child(
                                    fluent_btn(t, !preview_yt)
                                        .id("ov-prev-glass")
                                        .h(px(24.0))
                                        .px(px(8.0))
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.state.lock().overlay_preview_yt_override = Some(false);
                                            cx.notify();
                                        }))
                                        .child("Standard Glass"),
                                )
                                .child(
                                    fluent_btn(t, preview_yt)
                                        .id("ov-prev-yt")
                                        .h(px(24.0))
                                        .px(px(8.0))
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.state.lock().overlay_preview_yt_override = Some(true);
                                            cx.notify();
                                        }))
                                        .child("YouTube Style"),
                                ),
                        ),
                )
                .child(
                    div()
                        .w_full()
                        .min_h(px(74.0))
                        .p(px(12.0))
                        .rounded(px(8.0))
                        .bg(preview_bg_a)
                        .border_2()
                        .border_color(preview_border)
                        .flex()
                        .flex_col()
                        .justify_center()
                        .gap(px(4.0))
                        .map(|d| match ov.subtitle_text_align {
                            st_core::SubtitleTextAlign::Left => d.items_start(),
                            st_core::SubtitleTextAlign::Center => d.items_center(),
                            st_core::SubtitleTextAlign::Right => d.items_end(),
                        })
                        .when(show_orig_prev, |d| {
                            d.child(
                                div()
                                    .when(preview_yt, |p| {
                                        p.px(px(10.0))
                                            .py(px(2.0))
                                            .rounded(px(ov.subtitle_pill_radius))
                                            .bg(pill_bg)
                                    })
                                    .text_size(px((ov.font_size * 0.85).clamp(13.0, 26.0)))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(tc_col)
                                    .child(st_core::wrap_words("Here is how the original speech will appear on screen.", ov.max_words_per_line)),
                            )
                        })
                        .when(show_tl_prev, |d| {
                            d.child(
                                div()
                                    .when(preview_yt, |p| {
                                        p.px(px(10.0))
                                            .py(px(2.0))
                                            .rounded(px(ov.subtitle_pill_radius))
                                            .bg(pill_bg)
                                    })
                                    .text_size(px((ov.font_size * 0.80).clamp(12.0, 24.0)))
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(tl_col)
                                    .child(st_core::wrap_words("This is how the translated subtitles will look.", ov.max_words_per_line)),
                            )
                        }),
                ),
        )
        // Per-Mode Window Behavior
        .child(setting_card(
            t,
            "pin",
            "Always On Top (Pinned Frameless)",
            format!("Keep the {} window above games and fullscreen media.", style_key.label()),
            div()
                .id("ov-set-top")
                .on_click(cx.listener(move |this, _, _, cx| {
                    let mut s = this.state.lock();
                    s.config.overlay.update_appearance(style_key, |a| {
                        a.always_on_top = !a.always_on_top;
                    });
                    s.save_all();
                    cx.notify();
                }))
                .child(fluent_switch(t, ov.always_on_top)),
        ).locate(app,t,"always-on-top-pinned-frameless"))
        .child(setting_card(
            t,
            "overlay",
            "Show Floating Toolbar on Hover",
            "Automatically reveal the floating toolbar when hovering this window. Toolbar layout switches to compact mode automatically below 664 px width.",
            div()
                .id("ov-set-hover")
                .on_click(cx.listener(move |this, _, _, cx| {
                    let mut s = this.state.lock();
                    s.config.overlay.update_appearance(style_key, |a| {
                        a.show_controls_on_hover = !a.show_controls_on_hover;
                    });
                    s.save_all();
                    cx.notify();
                }))
                .child(fluent_switch(t, ov.show_controls_on_hover)),
        ).locate(app,t,"show-floating-toolbar-on-hover"))
        .child(setting_card(
            t,
            "click-through",
            "Click-Through Overlay",
            "Let mouse clicks pass straight through this floating subtitle window.",
            div()
                .id("ov-set-ct")
                .on_click(cx.listener(move |this, _, _, cx| {
                    let mut s = this.state.lock();
                    s.config.overlay.update_appearance(style_key, |a| {
                        a.click_through = !a.click_through;
                    });
                    s.save_all();
                    cx.notify();
                }))
                .child(fluent_switch(t, ov.click_through)),
        ).locate(app,t,"click-through-overlay"))
        .child(setting_card(
            t,
            "lock",
            "Lock Position & Size",
            "Prevent accidental dragging or resizing of this subtitle overlay window.",
            div()
                .id("ov-set-lock")
                .on_click(cx.listener(move |this, _, _, cx| {
                    let mut s = this.state.lock();
                    s.config.overlay.update_appearance(style_key, |a| {
                        a.lock_position = !a.lock_position;
                    });
                    s.save_all();
                    cx.notify();
                }))
                .child(fluent_switch(t, ov.lock_position)),
        ).locate(app,t,"lock-position-size"))
        // Per-Mode Geometry, Opacity, Typography & Colors
        .child(
            group_box(t)
                .flex()
                .flex_col()
                .gap(px(10.0))
                .child(
                    div()
                        .text_xs()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(t.text_primary)
                        .child(format!("Appearance & Typography ({})", style_key.label())),
                )
                .child(
                    div().locate(app,t,"idle-opacity")
                        .flex()
                        .items_center()
                        .gap(px(10.0))
                        .child(div().w(px(160.0)).text_xs().text_color(t.text_secondary).child("Idle fill opacity:"))
                        .child(fluent_slider(
                            "ov-op-sl",
                            t,
                            ov.opacity.clamp(0.0, 1.0),
                            cx.listener(move |this, v: &f32, _, cx| {
                                let mut s = this.state.lock();
                                s.config.overlay.update_appearance(style_key, |a| {
                                    a.opacity = (*v * 100.0).round() / 100.0;
                                });
                                s.mark_save_dirty();
                                cx.notify();
                            }),
                        ))
                        .child(div().w(px(44.0)).text_xs().text_color(t.text_primary).child(format!("{:.0}%", ov.opacity * 100.0))),
                )
                .child(
                    div().locate(app,t,"border-opacity")
                        .flex()
                        .items_center()
                        .gap(px(10.0))
                        .child(div().w(px(160.0)).text_xs().text_color(t.text_secondary).child("Border opacity:"))
                        .child(fluent_slider(
                            "ov-border-op-sl",
                            t,
                            ov.border_opacity.clamp(0.0, 1.0),
                            cx.listener(move |this, v: &f32, _, cx| {
                                let mut s = this.state.lock();
                                s.config.overlay.update_appearance(style_key, |a| {
                                    a.border_opacity = (*v * 100.0).round() / 100.0;
                                });
                                s.mark_save_dirty();
                                cx.notify();
                            }),
                        ))
                        .child(div().w(px(44.0)).text_xs().text_color(t.text_primary).child(format!("{:.0}%", ov.border_opacity * 100.0))),
                )
                .child(
                    div().locate(app,t,"font-size")
                        .flex()
                        .items_center()
                        .gap(px(10.0))
                        .child(div().w(px(160.0)).text_xs().text_color(t.text_secondary).child("Base font size:"))
                        .child(fluent_slider(
                            "ov-font-sl",
                            t,
                            ((ov.font_size - 12.0) / 28.0).clamp(0.0, 1.0),
                            cx.listener(move |this, v: &f32, _, cx| {
                                let mut s = this.state.lock();
                                s.config.overlay.update_appearance(style_key, |a| {
                                    a.font_size = (12.0 + *v * 28.0).round();
                                });
                                s.mark_save_dirty();
                                cx.notify();
                            }),
                        ))
                        .child(div().w(px(44.0)).text_xs().text_color(t.text_primary).child(format!("{:.0} px", ov.font_size))),
                )
                .child(word_limit(t, "overlay-word-limit", ov.max_words_per_line,
                    cx.listener(move |this, words: &usize, _, cx| {
                        {
                            let mut s = this.state.lock();
                            s.config.overlay.update_appearance(style_key, |a| a.max_words_per_line = *words);
                            s.mark_save_dirty();
                        }
                        cx.notify();
                    })).locate(app,t,"overlay-word-limit"))
                .child(
                    div().locate(app,t,"visible-lines")
                        .flex()
                        .items_center()
                        .gap(px(10.0))
                        .flex_wrap()
                        .child(div().w(px(160.0)).text_xs().text_color(t.text_secondary).child("Visible lines & size:"))
                        .child(
                            combo_trigger(t, format!("{} lines", ov.max_visible_lines), false)
                                .id("ov-max-lines-cb")
                                .w(px(116.0))
                                .h(px(28.0))
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(move |this, ev: &MouseDownEvent, win, cx| {
                                        cx.stop_propagation();
                                        let opts = [1usize, 2, 3, 4, 5, 6, 8, 12, 20]
                                            .into_iter()
                                            .map(|n| {
                                                DropdownOption::simple(
                                                    n.to_string(),
                                                    format!("{n} line{}", if n == 1 { "" } else { "s" }),
                                                    ov.max_visible_lines == n,
                                                )
                                            })
                                            .collect();
                                        let st = this.state.clone();
                                        let st_cb = st.clone();
                                        DropdownPopupWindow::open(
                                            st,
                                            DropdownRequest {
                                                screen_origin: popup_anchor_below_click(win, ev.position, 130.0),
                                                width: 130.0,
                                                max_height: 240.0,
                                                searchable: false,
                                                options: opts,
                                                on_select: Arc::new(move |val| {
                                                    if let Ok(n) = val.parse::<usize>() {
                                                        let mut s = st_cb.lock();
                                                        s.config.overlay.update_appearance(style_key, |a| {
                                                            a.max_visible_lines = n;
                                                        });
                                                        s.save_all();
                                                    }
                                                }),
                                            },
                                            cx,
                                        );
                                    }),
                                ),
                        )
                        .child(
                            combo_trigger(t, format!("{:.0} px wide", ov.width), false)
                                .id("ov-width-cb")
                                .w(px(126.0))
                                .h(px(28.0))
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(move |this, ev: &MouseDownEvent, win, cx| {
                                        cx.stop_propagation();
                                        let presets = [
                                            ("520", "520 px (Compact TB)"),
                                            ("640", "640 px (Compact TB)"),
                                            ("720", "720 px (Wide TB)"),
                                            ("840", "840 px (Wide TB)"),
                                            ("1020", "1020 px (Ultrawide)"),
                                        ];
                                        let opts = presets
                                            .into_iter()
                                            .map(|(k, lbl)| {
                                                DropdownOption::simple(
                                                    k,
                                                    lbl,
                                                    (ov.width - k.parse::<f32>().unwrap_or(840.0)).abs() < 20.0,
                                                )
                                            })
                                            .collect();
                                        let st = this.state.clone();
                                        let st_cb = st.clone();
                                        DropdownPopupWindow::open(
                                            st,
                                            DropdownRequest {
                                                screen_origin: popup_anchor_below_click(win, ev.position, 190.0),
                                                width: 190.0,
                                                max_height: 220.0,
                                                searchable: false,
                                                options: opts,
                                                on_select: Arc::new(move |val| {
                                                    if let Ok(w) = val.parse::<f32>() {
                                                        let mut s = st_cb.lock();
                                                        s.config.overlay.update_appearance(style_key, |a| {
                                                            a.width = w;
                                                        });
                                                        s.save_all();
                                                    }
                                                }),
                                            },
                                            cx,
                                        );
                                    }),
                                ),
                        )
                        .child(
                            div()
                                .id("ov-spk-badge-cb")
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    let mut s = this.state.lock();
                                    s.config.overlay.update_appearance(style_key, |a| {
                                        a.show_speaker_badges = !a.show_speaker_badges;
                                    });
                                    s.save_all();
                                    cx.notify();
                                }))
                                .child(fluent_checkbox(t, ov.show_speaker_badges, "Speaker badges")),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(10.0))
                        .flex_wrap()
                        .child(div().w(px(160.0)).text_xs().text_color(t.text_secondary).child("Background tint:"))
                        .children(["#141414", "#000000", "#0F172A", "#1E1B4B", "#064E3B"].into_iter().map(|hex| {
                            let is_cur = ov.background_hex.eq_ignore_ascii_case(hex);
                            div()
                                .id(SharedString::from(format!("ov-bg-sw-{hex}")))
                                .w(px(22.0))
                                .h(px(22.0))
                                .rounded(px(4.0))
                                .bg(parse_hex_color(hex, rgb(0x141414)))
                                .border_2()
                                .border_color(if is_cur { t.accent } else { t.border_control })
                                .cursor_pointer()
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    let mut s = this.state.lock();
                                    s.config.overlay.update_appearance(style_key, |a| {
                                        a.background_hex = hex.to_string();
                                    });
                                    s.save_all();
                                    cx.notify();
                                }))
                        }))
                        .child(div().w(px(16.0)))
                        .child(div().text_xs().text_color(t.text_secondary).child("Text accent:"))
                        .children(["#FFFFFF", "#22D3EE", "#FACC15", "#4ADE80", "#F472B6"].into_iter().map(|hex| {
                            let is_cur = if style_key == st_core::OverlayStyleKey::SeparateTranslated {
                                ov.translated_color_hex.eq_ignore_ascii_case(hex)
                            } else {
                                ov.text_color_hex.eq_ignore_ascii_case(hex)
                            };
                            div()
                                .id(SharedString::from(format!("ov-tx-sw-{hex}")))
                                .w(px(22.0))
                                .h(px(22.0))
                                .rounded(px(4.0))
                                .bg(parse_hex_color(hex, rgb(0xffffff)))
                                .border_2()
                                .border_color(if is_cur { t.accent } else { t.border_control })
                                .cursor_pointer()
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    let mut s = this.state.lock();
                                    s.config.overlay.update_appearance(style_key, |a| {
                                        if style_key == st_core::OverlayStyleKey::SeparateTranslated {
                                            a.text_color_hex = hex.to_string();
                                            a.translated_color_hex = hex.to_string();
                                        } else {
                                            a.text_color_hex = hex.to_string();
                                        }
                                    });
                                    s.save_all();
                                    cx.notify();
                                }))
                        })),
                ),
        )
        // Per-Mode YouTube Subtitle Style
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
                                .flex()
                                .flex_col()
                                .gap(px(2.0))
                                .child(
                                    div().locate(app,t,"youtube")
                                        .text_xs()
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(t.text_primary)
                                        .child("YouTube Subtitle Style"),
                                )
                                .child(
                                    div()
                                        .text_size(px(11.0))
                                        .text_color(t.text_muted)
                                        .child("Frameless caption mode with rounded dark pills hugging each line (saved separately for this mode)."),
                                ),
                        )
                        .child(
                            div()
                                .id("ov-yt-style-sw")
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    let mut s = this.state.lock();
                                    s.config.overlay.update_appearance(style_key, |a| {
                                        a.subtitle_style_enabled = !a.subtitle_style_enabled;
                                    });
                                    s.save_all();
                                    cx.notify();
                                }))
                                .child(fluent_switch(t, ov.subtitle_style_enabled)),
                        ),
                )
                .child(
                    div().locate(app,t,"pill-opacity")
                        .flex()
                        .items_center()
                        .gap(px(10.0))
                        .child(div().w(px(160.0)).text_xs().text_color(t.text_secondary).child("Caption pill opacity:"))
                        .child(fluent_slider(
                            "ov-yt-op-sl",
                            t,
                            ((ov.subtitle_pill_opacity - 0.15) / 0.85).clamp(0.0, 1.0),
                            cx.listener(move |this, v: &f32, _, cx| {
                                let mut s = this.state.lock();
                                s.config.overlay.update_appearance(style_key, |a| {
                                    a.subtitle_pill_opacity =
                                        ((0.15 + *v * 0.85) * 100.0).round() / 100.0;
                                });
                                s.mark_save_dirty();
                                cx.notify();
                            }),
                        ))
                        .child(div().w(px(44.0)).text_xs().text_color(t.text_primary).child(format!("{:.0}%", ov.subtitle_pill_opacity * 100.0))),
                )
                .child(
                    div().locate(app,t,"pill-scale")
                        .flex()
                        .items_center()
                        .gap(px(10.0))
                        .child(div().w(px(160.0)).text_xs().text_color(t.text_secondary).child("Caption font scale:"))
                        .child(fluent_slider(
                            "ov-yt-scale-sl",
                            t,
                            ((ov.subtitle_font_scale - 0.8) / 1.2).clamp(0.0, 1.0),
                            cx.listener(move |this, v: &f32, _, cx| {
                                let mut s = this.state.lock();
                                s.config.overlay.update_appearance(style_key, |a| {
                                    a.subtitle_font_scale =
                                        ((0.8 + *v * 1.2) * 20.0).round() / 20.0;
                                });
                                s.mark_save_dirty();
                                cx.notify();
                            }),
                        ))
                        .child(div().w(px(44.0)).text_xs().text_color(t.text_primary).child(format!("{:.2}x", ov.subtitle_font_scale))),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(10.0))
                        .child(div().w(px(160.0)).text_xs().text_color(t.text_secondary).child("Pill corner radius:"))
                        .child(
                            combo_trigger(t, format!("{:.0} px", ov.subtitle_pill_radius), false)
                                .id("ov-yt-rad-cb")
                                .w(px(150.0))
                                .h(px(28.0))
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(move |this, ev: &MouseDownEvent, win, cx| {
                                        cx.stop_propagation();
                                        let cur = this.state.lock().config.overlay.appearance_for(style_key).subtitle_pill_radius;
                                        let opts = [
                                            ("0", "0 px (Square)"),
                                            ("4", "4 px (Subtle)"),
                                            ("6", "6 px (YouTube)"),
                                            ("10", "10 px (Soft Pill)"),
                                            ("14", "14 px (Rounded)"),
                                        ]
                                        .into_iter()
                                        .map(|(k, lbl)| {
                                            DropdownOption::simple(
                                                k,
                                                lbl,
                                                (cur - k.parse::<f32>().unwrap_or(6.0)).abs() < 0.5,
                                            )
                                        })
                                        .collect();
                                        let st = this.state.clone();
                                        let st_cb = st.clone();
                                        DropdownPopupWindow::open(
                                            st,
                                            DropdownRequest {
                                                screen_origin: popup_anchor_below_click(win, ev.position, 180.0),
                                                width: 180.0,
                                                max_height: 200.0,
                                                searchable: false,
                                                options: opts,
                                                on_select: Arc::new(move |val| {
                                                    if let Ok(r) = val.parse::<f32>() {
                                                        let mut s = st_cb.lock();
                                                        s.config.overlay.update_appearance(style_key, |a| {
                                                            a.subtitle_pill_radius = r;
                                                        });
                                                        s.save_all();
                                                    }
                                                }),
                                            },
                                            cx,
                                        );
                                    }),
                                ),
                        ),
                )
                .child(
                    div().locate(app,t,"pill-color")
                        .flex()
                        .items_center()
                        .gap(px(10.0))
                        .child(div().w(px(160.0)).text_xs().text_color(t.text_secondary).child("Pill background color:"))
                        .child(
                            combo_trigger(t, ov.subtitle_pill_bg_hex.clone(), false)
                                .id("ov-yt-bg-cb")
                                .w(px(180.0))
                                .h(px(28.0))
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(move |this, ev: &MouseDownEvent, win, cx| {
                                        cx.stop_propagation();
                                        let cur = this.state.lock().config.overlay.appearance_for(style_key).subtitle_pill_bg_hex;
                                        let opts = [
                                            ("#080808", "YouTube Black (#080808)"),
                                            ("#000000", "Pure Black (#000000)"),
                                            ("#18181B", "Charcoal (#18181B)"),
                                            ("#0F172A", "Midnight Navy (#0F172A)"),
                                        ]
                                        .into_iter()
                                        .map(|(k, lbl)| DropdownOption::simple(k, lbl, cur.eq_ignore_ascii_case(k)))
                                        .collect();
                                        let st = this.state.clone();
                                        let st_cb = st.clone();
                                        DropdownPopupWindow::open(
                                            st,
                                            DropdownRequest {
                                                screen_origin: popup_anchor_below_click(win, ev.position, 210.0),
                                                width: 210.0,
                                                max_height: 180.0,
                                                searchable: false,
                                                options: opts,
                                                on_select: Arc::new(move |val| {
                                                    let mut s = st_cb.lock();
                                                    s.config.overlay.update_appearance(style_key, |a| {
                                                        a.subtitle_pill_bg_hex = val;
                                                    });
                                                    s.save_all();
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
                        .gap(px(18.0))
                        .flex_wrap()
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(8.0))
                                .child(div().text_xs().text_color(t.text_secondary).child("Text alignment:"))
                                .children([
                                    st_core::SubtitleTextAlign::Left,
                                    st_core::SubtitleTextAlign::Center,
                                    st_core::SubtitleTextAlign::Right,
                                ].into_iter().map(|al| {
                                    fluent_btn(t, ov.subtitle_text_align == al)
                                        .id(SharedString::from(format!("ov-align-{al:?}")))
                                        .h(px(26.0))
                                        .px(px(10.0))
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            let mut s = this.state.lock();
                                            s.config.overlay.update_appearance(style_key, |a| {
                                                a.subtitle_text_align = al;
                                                a.subtitle_center_align = al == st_core::SubtitleTextAlign::Center;
                                            });
                                            s.save_all();
                                            cx.notify();
                                        }))
                                        .child(al.label())
                                })),
                        )
                        .child(
                            div()
                                .id("ov-yt-border-cb")
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    let mut s = this.state.lock();
                                    s.config.overlay.update_appearance(style_key, |a| {
                                        a.subtitle_hide_border_idle = !a.subtitle_hide_border_idle;
                                    });
                                    s.save_all();
                                    cx.notify();
                                }))
                                .child(fluent_checkbox(
                                    t,
                                    ov.subtitle_hide_border_idle,
                                    "Hide outer window border & shadow when idle",
                                )),
                        ),
                ),
        )
}

fn open_preference(
    app: &SpeechTranslateApp,
    t: FluentTheme,
    launch: bool,
    cx: &mut Context<SpeechTranslateApp>,
) -> impl IntoElement {
    let (id, title, hint, on) = {
        let s = app.state.lock();
        if launch {
            (
                "open-subtitles-on-launch",
                "Open subtitle windows on app launch",
                "Restore the last subtitle layout when the app opens. Starting minimized keeps subtitles hidden.",
                s.config.open_subtitles_on_launch,
            )
        } else {
            (
                "open-subtitles-on-capture",
                "Open subtitle windows when capture starts",
                "Use the current layout after capture starts. Separate mode opens both windows when translation is enabled.",
                s.config.open_subtitles_on_capture,
            )
        }
    };
    let control = div()
        .id(id)
        .debug_selector(move || id.into())
        .cursor_pointer()
        .on_click(cx.listener(move |this, _, _, cx| {
            {
                let mut s = this.state.lock();
                let value = if launch {
                    &mut s.config.open_subtitles_on_launch
                } else {
                    &mut s.config.open_subtitles_on_capture
                };
                *value = !*value;
                s.mark_save_dirty();
            }
            cx.notify();
        }))
        .child(fluent_switch(t, on));
    setting_card(t, "overlay", title, hint, control).locate(app, t, id)
}

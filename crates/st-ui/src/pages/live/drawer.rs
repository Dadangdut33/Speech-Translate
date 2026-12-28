use crate::app_view::SpeechTranslateApp;
use crate::dropdown_window::{
    DropdownOption, DropdownPopupWindow, DropdownRequest, popup_anchor_below_click,
};
use crate::fluent::*;
use crate::state::{InfoSeverity, NavPage, SettingsSection};
use gpui::prelude::FluentBuilder;
use gpui::*;
use std::sync::Arc;

pub(super) struct DrawerCtx<'a> {
    pub align_on: bool,
    pub align_overridden: bool,
    pub any_rt_override: bool,
    pub diarize_on: bool,
    pub diarize_overridden: bool,
    pub editing_speaker_id: &'a Option<String>,
    pub enable_translate: bool,
    pub live_last_inf_ms: Option<u64>,
    pub s2s_dest: &'a str,
    pub s2s_on: bool,
    pub s2s_out_opts: &'a [DropdownOption],
    pub s2s_prof_label: &'a str,
    pub s2s_prof_opts: &'a [DropdownOption],
    pub s2s_source: st_core::S2sSpeakSource,
    pub s2s_status: &'a str,
    pub s2s_voice: &'a str,
    pub segments: &'a [st_core::Segment],
    pub speakers: &'a [st_core::Speaker],
    pub stream_interval_ms: u32,
    pub tgt_lang: &'a str,
    pub true_live_on: bool,
    pub vad_on: bool,
    pub vad_overridden: bool,
}

pub(super) fn render_live_drawer(
    app: &mut SpeechTranslateApp,
    t: FluentTheme,
    ctx: DrawerCtx<'_>,
    cx: &mut Context<SpeechTranslateApp>,
) -> Stateful<Div> {
    let DrawerCtx {
        align_on,
        align_overridden,
        any_rt_override,
        diarize_on,
        diarize_overridden,
        editing_speaker_id,
        enable_translate,
        live_last_inf_ms,
        s2s_dest,
        s2s_on,
        s2s_out_opts,
        s2s_prof_label,
        s2s_prof_opts,
        s2s_source,
        s2s_status,
        s2s_voice,
        segments,
        speakers,
        stream_interval_ms,
        tgt_lang,
        true_live_on,
        vad_on,
        vad_overridden,
    } = ctx;
    let s2s_dest = s2s_dest.to_string();
    let s2s_out_opts = s2s_out_opts.to_vec();
    let s2s_prof_label = s2s_prof_label.to_string();
    let s2s_prof_opts = s2s_prof_opts.to_vec();
    let s2s_status = s2s_status.to_string();
    let s2s_voice = s2s_voice.to_string();
    let tgt_lang = tgt_lang.to_string();
    // Build interactive speaker management rows for the Live Controls drawer
    let show_speaker_strip = diarize_on || !speakers.is_empty();
    let mut speaker_chips = div().flex().flex_col().gap(px(6.0));
    if show_speaker_strip {
        if speakers.is_empty() {
            speaker_chips = speaker_chips.child(
                div()
                    .p(px(8.0))
                    .rounded(px(6.0))
                    .bg(t.bg_input)
                    .border_1()
                    .border_color(t.border_subtle)
                    .flex()
                    .flex_col()
                    .gap(px(3.0))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(6.0))
                            .child(fluent_icon("users", 12.0, t.accent))
                            .child(
                                div()
                                    .text_size(px(11.0))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(t.text_primary)
                                    .child("Listening for distinct speakers"),
                            ),
                    )
                    .child(
                        div()
                            .text_size(px(10.5))
                            .text_color(t.text_muted)
                            .child("Auto-tags utterances by voice signature (best on System Audio / calls). Once detected, click the edit icon on any speaker row to rename them live."),
                    ),
            );
        } else {
            speaker_chips = speaker_chips.child(
                div()
                    .text_size(px(10.5))
                    .text_color(t.text_muted)
                    .child("Click a speaker's edit button to rename them across the live transcript and exports."),
            );
            for sp in speakers {
                let sid = sp.id.clone();
                let cur_name = sp.display_name.clone();
                let col = parse_hex_color(&sp.color_hex, t.accent);
                let count = segments
                    .iter()
                    .filter(|seg| seg.speaker_id.as_deref() == Some(sid.as_str()))
                    .count();
                let is_renaming = editing_speaker_id.as_deref() == Some(sid.as_str());
                if is_renaming {
                    let sid_save = sid.clone();
                    speaker_chips = speaker_chips.child(
                        div()
                            .p(px(6.0))
                            .rounded(px(6.0))
                            .bg(t.bg_control)
                            .border_1()
                            .border_color(col)
                            .flex()
                            .flex_col()
                            .gap(px(6.0))
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(6.0))
                                    .child(div().w(px(10.0)).h(px(10.0)).rounded(px(999.0)).bg(col))
                                    .child(
                                        div()
                                            .text_size(px(10.5))
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(t.text_secondary)
                                            .child("Rename speaker"),
                                    ),
                            )
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(4.0))
                                    .child(
                                        div()
                                            .flex_1()
                                            .min_w(px(0.0))
                                            .child(app.speaker_rename_input.clone()),
                                    )
                                    .child(
                                        guarded_icon_btn(
                                            t,
                                            "spk-rename-save",
                                            "check",
                                            true,
                                            ActionGuard::ready("Save speaker name"),
                                            cx.listener(move |this, _, _, cx| {
                                                let next_name = this
                                                    .speaker_rename_input
                                                    .read(cx)
                                                    .value()
                                                    .to_string();
                                                this.state
                                                    .lock()
                                                    .rename_live_speaker(&sid_save, &next_name);
                                                cx.notify();
                                            }),
                                        )
                                        .w(px(26.0))
                                        .h(px(26.0)),
                                    )
                                    .child(
                                        guarded_icon_btn(
                                            t,
                                            "spk-rename-cancel",
                                            "clear",
                                            false,
                                            ActionGuard::ready("Cancel rename"),
                                            cx.listener(|this, _, _, cx| {
                                                this.state.lock().editing_speaker_id = None;
                                                cx.notify();
                                            }),
                                        )
                                        .w(px(26.0))
                                        .h(px(26.0)),
                                    ),
                            ),
                    );
                } else {
                    let sid_edit = sid.clone();
                    let name_edit = cur_name.clone();
                    speaker_chips = speaker_chips.child(
                        div()
                            .id(SharedString::from(format!("spk-chip-{sid}")))
                            .px(px(8.0))
                            .py(px(6.0))
                            .rounded(px(6.0))
                            .bg(Rgba { a: 0.12, ..col })
                            .border_1()
                            .border_color(Rgba { a: 0.40, ..col })
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap(px(8.0))
                            .hover(move |s| s.bg(Rgba { a: 0.22, ..col }))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w(px(0.0))
                                    .flex()
                                    .items_center()
                                    .gap(px(8.0))
                                    .child(
                                        div()
                                            .w(px(12.0))
                                            .h(px(12.0))
                                            .flex_shrink_0()
                                            .rounded(px(999.0))
                                            .bg(col)
                                            .border_1()
                                            .border_color(rgba(0xffffff44)),
                                    )
                                    .child(
                                        div()
                                            .flex_1()
                                            .min_w(px(0.0))
                                            .text_xs()
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(t.text_primary)
                                            .overflow_hidden()
                                            .whitespace_nowrap()
                                            .child(sp.display_name.clone()),
                                    )
                                    .child(badge(
                                        t.bg_control,
                                        t.text_secondary,
                                        format!("{count}"),
                                    )),
                            )
                            .child(
                                guarded_btn(
                                    t,
                                    SharedString::from(format!("spk-edit-{sid}")),
                                    false,
                                    ActionGuard::ready("Rename this speaker live"),
                                    cx.listener(move |this, _, _, cx| {
                                        this.state.lock().editing_speaker_id =
                                            Some(sid_edit.clone());
                                        this.speaker_rename_input.update(cx, |inp, cx| {
                                            inp.set_value(name_edit.clone(), cx)
                                        });
                                        cx.notify();
                                    }),
                                )
                                .h(px(22.0))
                                .px(px(6.0))
                                .child(fluent_icon("edit", 11.0, t.accent))
                                .child("Rename"),
                            ),
                    );
                }
            }
            speaker_chips = speaker_chips.child(
                div()
                    .pt(px(2.0))
                    .flex()
                    .justify_end()
                    .child(
                        fluent_btn(t, false)
                            .id("spk-reset-btn")
                            .h(px(24.0))
                            .px(px(8.0))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.state.lock().request_confirm(
                                    "Reset Speakers?",
                                    "Clear all detected speaker names and voice clusters for the current live session?",
                                    "Reset Speakers",
                                    true,
                                    |s| {
                                        s.reset_live_speakers();
                                        s.set_notice(InfoSeverity::Info, "Reset live speaker clusters.");
                                    },
                                );
                                cx.notify();
                            }))
                            .child(fluent_icon("refresh", 11.0, t.text_secondary))
                            .child("Reset Speakers"),
                    ),
            );
        }
    }

    let s2s_what_text = match s2s_source {
        st_core::S2sSpeakSource::Original => "Original transcript".to_string(),
        st_core::S2sSpeakSource::Translated => {
            if enable_translate {
                format!("Translated -> {}", tgt_lang.to_uppercase())
            } else {
                "Original (Translate is Off)".to_string()
            }
        }
    };

    let reveal = app.animator.live_drawer.value();
    let drawer_pinned = app.live_drawer_pinned;

    let drawer_rail_icon = |icon: &'static str, active: bool, overridden: bool| {
        div()
            .relative()
            .w(px(24.0))
            .h(px(24.0))
            .rounded(px(5.0))
            .bg(if active {
                rgba(0x22d3ee1e)
            } else {
                rgba(0x00000000)
            })
            .flex()
            .items_center()
            .justify_center()
            .child(fluent_icon(
                icon,
                13.0,
                if active { t.accent } else { t.text_muted },
            ))
            .when(active || overridden, |d| {
                d.child(
                    div()
                        .absolute()
                        .top(px(2.0))
                        .right(px(2.0))
                        .w(px(4.5))
                        .h(px(4.5))
                        .rounded(px(999.0))
                        .bg(if overridden { t.warning } else { t.accent }),
                )
            })
    };

    let drawer_toggle_row =
        |id: &'static str,
         icon: &'static str,
         label: &'static str,
         sub: String,
         active: bool,
         overridden: bool,
         on_click: Box<dyn Fn(&ClickEvent, &mut Window, &mut App)>| {
            div()
                .id(id)
                .w_full()
                .px(px(8.0))
                .py(px(6.0))
                .rounded(px(5.0))
                .bg(if active {
                    rgba(0x22d3ee12)
                } else {
                    t.bg_control
                })
                .border_1()
                .border_color(if overridden {
                    t.warning
                } else if active {
                    rgba(0x22d3ee55)
                } else {
                    t.border_subtle
                })
                .flex()
                .items_center()
                .justify_between()
                .gap(px(8.0))
                .cursor_pointer()
                .hover(move |s| s.bg(t.bg_control_hover))
                .on_click(move |ev, win, app| on_click(ev, win, app))
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.0))
                        .flex()
                        .items_center()
                        .gap(px(7.0))
                        .child(fluent_icon(
                            icon,
                            13.0,
                            if active { t.accent } else { t.text_secondary },
                        ))
                        .child(
                            div()
                                .flex_1()
                                .min_w(px(0.0))
                                .flex()
                                .flex_col()
                                .child(
                                    div()
                                        .text_xs()
                                        .font_weight(FontWeight::MEDIUM)
                                        .text_color(t.text_primary)
                                        .child(label),
                                )
                                .child(
                                    div()
                                        .truncate()
                                        .text_size(px(10.0))
                                        .text_color(t.text_muted)
                                        .child(sub),
                                ),
                        ),
                )
                .child(fluent_switch(t, active))
        };

    let side_drawer = div()
        .id("live-features-drawer")
        .debug_selector(|| "live-features-drawer".into())
        .absolute()
        .top_0()
        .right_0()
        .occlude()
        .flex_shrink_0()
        .h_full()
        .w(px(36.0 + 228.0 * reveal))
        .rounded(px(6.0))
        .bg(t.bg_card)
        .border_1()
        .border_color(t.border_subtle)
        .overflow_hidden()
        .on_hover(cx.listener(|this, hovered: &bool, _, cx| {
            if this.live_drawer_hovered != *hovered {
                this.live_drawer_hovered = *hovered;
                cx.notify();
            }
        }))
        .child(if reveal <= 0.001 {
            div()
                .size_full()
                .py(px(8.0))
                .flex()
                .flex_col()
                .items_center()
                .gap(px(8.0))
                .child(fluent_icon("sliders", 13.0, t.text_secondary))
                .child(div().w(px(18.0)).h(px(1.0)).bg(t.border_subtle))
                .child(drawer_rail_icon("zap", true_live_on, false))
                .child(drawer_rail_icon("waveform", vad_on, vad_overridden))
                .child(drawer_rail_icon("word-align", align_on, align_overridden))
                .child(drawer_rail_icon("users", diarize_on, diarize_overridden))
                .child(drawer_rail_icon("headphones", s2s_on, false))
                .into_any_element()
        } else {
            div()
                .id("live-drawer-scroll")
                .track_scroll(&app.live_drawer_scroll)
                .w(px(262.0))
                .h_full()
                .flex_shrink_0()
                .opacity((reveal * 2.).min(1.))
                .p(px(9.0))
                .flex()
                .flex_col()
                .gap(px(8.0))
                .overflow_y_scroll()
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
                                .child(fluent_icon("sliders", 13.0, t.accent))
                                .child(
                                    div()
                                        .text_xs()
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(t.text_primary)
                                        .child("Live Features"),
                                ),
                        )
                        .child(
                            guarded_icon_btn(
                                t,
                                "drawer-pin",
                                "pin",
                                drawer_pinned,
                                ActionGuard::ready(if drawer_pinned {
                                    "Unpin drawer (collapse on mouse leave)"
                                } else {
                                    "Pin Live Features drawer open"
                                }),
                                cx.listener(|this, _, _, cx| {
                                    this.live_drawer_pinned = !this.live_drawer_pinned;
                                    cx.notify();
                                }),
                            )
                            .w(px(22.0))
                            .h(px(22.0)),
                        ),
                )
                .child(drawer_toggle_row(
                    "drw-live-stream",
                    "zap",
                    "Live output",
                    match live_last_inf_ms {
                        Some(ms) => {
                            format!("Target {stream_interval_ms} ms · Last inference {ms} ms")
                        }
                        None => format!("Preview interval · {stream_interval_ms} ms"),
                    },
                    true_live_on,
                    false,
                    Box::new(cx.listener(|this, _, _, cx| {
                        let mut s = this.state.lock();
                        s.config.true_live_streaming = !s.config.true_live_streaming;
                        if !s.config.true_live_streaming {
                            s.partial(None, None, false);
                        }
                        s.sync_live_audio_preprocessing();
                        s.save_all();
                        cx.notify();
                    })),
                ))
                .child(drawer_toggle_row(
                    "drw-vad",
                    "waveform",
                    "Voice activity detection (VAD)",
                    if vad_overridden {
                        "Session override active".into()
                    } else {
                        "Follows active profile default".into()
                    },
                    vad_on,
                    vad_overridden,
                    Box::new(cx.listener(|this, _, _, cx| {
                        let mut s = this.state.lock();
                        let next = !s.effective_vad();
                        let prof_def = s.profiles.active_asr().is_none_or(|a| a.enable_vad);
                        s.runtime_asr_overrides.enable_vad =
                            if next == prof_def { None } else { Some(next) };
                        s.sync_live_audio_preprocessing();
                        cx.notify();
                    })),
                ))
                .child(drawer_toggle_row(
                    "drw-align",
                    "word-align",
                    "Word timestamps",
                    if align_overridden {
                        "Session override active".into()
                    } else {
                        "Request timing from the speech model".into()
                    },
                    align_on,
                    align_overridden,
                    Box::new(cx.listener(|this, _, _, cx| {
                        let mut s = this.state.lock();
                        let next = !s.effective_word_alignment();
                        let prof_def = s
                            .profiles
                            .active_asr()
                            .is_some_and(|a| a.enable_forced_alignment);
                        s.runtime_asr_overrides.enable_forced_alignment =
                            if next == prof_def { None } else { Some(next) };
                        cx.notify();
                    })),
                ))
                .child(drawer_toggle_row(
                    "drw-diar",
                    "users",
                    "Speaker Diarization",
                    if diarize_overridden {
                        "Session override active".into()
                    } else {
                        format!("{} speaker(s) tagged", speakers.len())
                    },
                    diarize_on,
                    diarize_overridden,
                    Box::new(cx.listener(|this, _, _, cx| {
                        let mut s = this.state.lock();
                        let next = !s.effective_diarization();
                        let prof_def = s
                            .profiles
                            .active_asr()
                            .is_some_and(|a| a.enable_diarization);
                        s.runtime_asr_overrides.enable_diarization =
                            if next == prof_def { None } else { Some(next) };
                        cx.notify();
                    })),
                ))
                .child(drawer_toggle_row(
                    "drw-s2s",
                    "headphones",
                    "TTS / S2S Dubbing",
                    format!("{s2s_what_text} · {s2s_voice}"),
                    s2s_on,
                    false,
                    Box::new(cx.listener(|this, _, _, cx| {
                        let mut s = this.state.lock();
                        s.config.s2s.enabled = !s.config.s2s.enabled;
                        s.save_all();
                        cx.notify();
                    })),
                ))
                .when(any_rt_override, |d| {
                    d.child(
                        fluent_btn(t, false)
                            .id("rt-reset-ov")
                            .h(px(24.0))
                            .on_click(cx.listener(|this, _, _, cx| {
                                let mut s = this.state.lock();
                                s.runtime_asr_overrides.clear();
                                s.sync_live_audio_preprocessing();
                                cx.notify();
                            }))
                            .child(fluent_icon("undo", 11.0, t.text_secondary))
                            .child("Reset overrides to profile"),
                    )
                })
                .when(show_speaker_strip, |d| {
                    d.child(div().my(px(2.0)).h(px(1.0)).bg(t.border_subtle))
                        .child(
                            div()
                                .text_size(px(10.5))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(t.text_muted)
                                .child("ACTIVE SPEAKERS"),
                        )
                        .child(speaker_chips)
                })
                .when(s2s_on, |d| {
                    d.child(div().my(px(2.0)).h(px(1.0)).bg(t.border_subtle))
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .gap(px(4.0))
                                .child(
                                    div()
                                        .text_size(px(10.5))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(t.text_muted)
                                        .child("TTS / STS PROFILE"),
                                )
                                .child(
                                    combo_trigger(t, s2s_prof_label.clone(), false)
                                        .id("drw-tts-profile")
                                        .w_full()
                                        .h(px(26.0))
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
                                                            260.0,
                                                        ),
                                                        width: 260.0,
                                                        max_height: 280.0,
                                                        searchable: true,
                                                        options: s2s_prof_opts.clone(),
                                                        on_select: Arc::new(move |val| {
                                                            let mut s = st_cb.lock();
                                                            if val == "__open_tts_settings__" {
                                                                let _ = s.ui_tx.send(
                                                                    crate::state::UiEvent::OpenSettingsSection(
                                                                        SettingsSection::TtsS2s,
                                                                    ),
                                                                );
                                                            } else if s.profiles.set_active_tts(&val).is_ok() {
                                                                s.settings_selected_tts_profile_id = val;
                                                                if let Some(eng) = s.profiles.active_tts().map(|p| p.engine) {
                                                                    s.settings_tts_tab = eng;
                                                                }
                                                                s.sync_active_tts_to_config();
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
                            div()
                                .flex()
                                .flex_col()
                                .gap(px(4.0))
                                .child(
                                    div()
                                        .text_size(px(10.5))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(t.text_muted)
                                        .child("OUTPUT / VIRTUAL MIC"),
                                )
                                .child(
                                    combo_trigger_with_leading(
                                        t,
                                        Some(fluent_icon("speaker", 12.0, t.accent).into_any_element()),
                                        s2s_dest.clone(),
                                        false,
                                    )
                                    .id("drw-tts-output")
                                    .w_full()
                                    .h(px(26.0))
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
                                                        280.0,
                                                    ),
                                                    width: 280.0,
                                                    max_height: 260.0,
                                                    searchable: true,
                                                    options: s2s_out_opts.clone(),
                                                    on_select: Arc::new(move |val| {
                                                        let mut s = st_cb.lock();
                                                        s.config.s2s.output_device =
                                                            if val == "__default__" {
                                                                None
                                                            } else {
                                                                Some(val)
                                                            };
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
                                .text_size(px(10.5))
                                .text_color(t.text_muted)
                                .child(format!("Status: {s2s_status}")),
                        )
                        .child(
                            fluent_btn(t, false)
                                .id("drw-open-s2s")
                                .h(px(24.0))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.navigate_to_page(NavPage::SpeechToSpeech, cx);
                                }))
                                .child("Configure TTS / S2S..."),
                        )
                })
                .into_any_element()
        })
        .when(reveal > 0.99, |d| {
            d.child(fluent_v_scrollbar(t, &app.live_drawer_scroll))
        });

    side_drawer
}

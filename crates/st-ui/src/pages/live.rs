use crate::app_view::SpeechTranslateApp;
use crate::editor_window::SubtitleEditorWindow;
use crate::fluent::*;
use crate::overlay::SubtitleOverlayWindow;
use crate::state::{LANGUAGES, OpenDropdown, SettingsSection, language_display};
use gpui::prelude::FluentBuilder;
use gpui::*;
use st_core::AudioCaptureMode;

/// Primary Transcribe workspace with:
/// - True floating `deferred()` ComboBox popovers (zero layout reflow!)
/// - Draggable top/bottom split-pane resizer persisted to SQLite
/// - Precondition `ActionGuard` disabled states & explanatory tooltips on every control
pub fn render_transcribe_page(
    app: &mut SpeechTranslateApp,
    t: FluentTheme,
    cx: &mut Context<SpeechTranslateApp>,
) -> Div {
    let (
        is_recording,
        capture_mode,
        active_asr,
        active_tl,
        asr_profiles,
        tl_profiles,
        src_lang,
        tgt_lang,
        segments,
        speakers,
        open_dd,
        s2s_on,
        diarize_on,
        split_ratio,
        mic_reason,
        spk_reason,
        metrics,
    ) = {
        let s = app.state.lock();
        let m = s
            .capture_handle
            .as_ref()
            .map(|h| h.metrics.lock().clone())
            .unwrap_or_default();
        (
            s.is_recording,
            s.config.capture_mode,
            s.profiles.active_asr().clone(),
            s.profiles.active_translator().clone(),
            s.profiles.asr_profiles.clone(),
            s.profiles.translator_profiles.clone(),
            s.config.source_language.clone(),
            s.config.target_language.clone(),
            s.live_transcript.segments.clone(),
            s.live_transcript.speakers.clone(),
            s.open_dropdown,
            s.config.s2s.enabled,
            s.profiles.active_asr().enable_diarization,
            s.config.transcribe_split_ratio.clamp(0.20, 0.80),
            s.capture_readiness_reason(AudioCaptureMode::Microphone),
            s.capture_readiness_reason(AudioCaptureMode::SystemLoopback),
            m,
        )
    };

    let popup_p = app.animator.popup_enter.value();
    let meter_pct = ((metrics.rms_db + 70.0) / 70.0).clamp(0.0, 1.0);

    // ---- True floating dropdowns anchored cleanly under each trigger ----
    let asr_dropdown = if open_dd == Some(OpenDropdown::MainAsrProfile) {
        let items: Vec<AnyElement> = asr_profiles
            .iter()
            .map(|p| {
                let is_sel = p.id == active_asr.id;
                let pid = p.id.clone();
                div()
                    .id(SharedString::from(format!("dd-asr-{pid}")))
                    .px(px(8.0))
                    .py(px(6.0))
                    .rounded(px(4.0))
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .cursor_pointer()
                    .when(is_sel, |d| d.bg(t.bg_control))
                    .hover(move |s| s.bg(t.bg_control_hover))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        let mut s = this.state.lock();
                        let _ = s.profiles.set_active_asr(&pid);
                        s.open_dropdown = None;
                        s.save_all();
                        cx.notify();
                    }))
                    .child(
                        div()
                            .w(px(3.0))
                            .h(px(14.0))
                            .rounded(px(999.0))
                            .bg(if is_sel { t.accent } else { rgba(0x00000000) }),
                    )
                    .child(div().text_xs().text_color(t.text_primary).child(p.dropdown_label()))
                    .into_any_element()
            })
            .collect();
        Some(floating_dropdown(t, "dd-asr-scroll", 300.0, 320.0, popup_p, items))
    } else {
        None
    };

    let tl_dropdown = if open_dd == Some(OpenDropdown::MainTranslatorProfile) {
        let items: Vec<AnyElement> = tl_profiles
            .iter()
            .map(|p| {
                let is_sel = p.id == active_tl.id;
                let pid = p.id.clone();
                div()
                    .id(SharedString::from(format!("dd-tl-{pid}")))
                    .px(px(8.0))
                    .py(px(6.0))
                    .rounded(px(4.0))
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .cursor_pointer()
                    .when(is_sel, |d| d.bg(t.bg_control))
                    .hover(move |s| s.bg(t.bg_control_hover))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        let mut s = this.state.lock();
                        let _ = s.profiles.set_active_translator(&pid);
                        s.open_dropdown = None;
                        s.save_all();
                        cx.notify();
                    }))
                    .child(
                        div()
                            .w(px(3.0))
                            .h(px(14.0))
                            .rounded(px(999.0))
                            .bg(if is_sel { t.accent } else { rgba(0x00000000) }),
                    )
                    .child(div().text_xs().text_color(t.text_primary).child(p.dropdown_label()))
                    .into_any_element()
            })
            .collect();
        Some(floating_dropdown(t, "dd-tl-scroll", 300.0, 320.0, popup_p, items))
    } else {
        None
    };

    let build_lang_dropdown = |is_src: bool, cx: &mut Context<SpeechTranslateApp>| {
        let current = if is_src { &src_lang } else { &tgt_lang };
        let items: Vec<AnyElement> = LANGUAGES
            .iter()
            .filter(|(c, _)| is_src || *c != "auto")
            .map(|(code, label)| {
                let is_sel = current.eq_ignore_ascii_case(code);
                let code_owned = (*code).to_string();
                div()
                    .id(SharedString::from(format!("dd-lang-{is_src}-{code}")))
                    .px(px(8.0))
                    .py(px(5.0))
                    .rounded(px(4.0))
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .cursor_pointer()
                    .when(is_sel, |d| d.bg(t.bg_control))
                    .hover(move |s| s.bg(t.bg_control_hover))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        let mut s = this.state.lock();
                        if is_src {
                            s.config.source_language = code_owned.clone();
                        } else {
                            s.config.target_language = code_owned.clone();
                        }
                        s.open_dropdown = None;
                        s.save_all();
                        cx.notify();
                    }))
                    .child(
                        div()
                            .w(px(3.0))
                            .h(px(13.0))
                            .rounded(px(999.0))
                            .bg(if is_sel { t.accent } else { rgba(0x00000000) }),
                    )
                    .child(div().text_xs().text_color(t.text_primary).child(*label))
                    .into_any_element()
            })
            .collect();
        floating_dropdown(
            t,
            if is_src { "dd-src-lang-scroll" } else { "dd-tgt-lang-scroll" },
            240.0,
            300.0,
            popup_p,
            items,
        )
    };

    let src_dropdown = (open_dd == Some(OpenDropdown::SourceLanguage))
        .then(|| build_lang_dropdown(true, cx));
    let tgt_dropdown = (open_dd == Some(OpenDropdown::TargetLanguage))
        .then(|| build_lang_dropdown(false, cx));

    // ---- Action Guards with explanatory tooltips ----
    let mic_guard = if is_recording && capture_mode == AudioCaptureMode::Microphone {
        ActionGuard::ready("Stop Microphone capture")
    } else if let Some(reason) = mic_reason {
        ActionGuard::disabled(reason)
    } else {
        ActionGuard::ready("Start live Microphone transcription")
    };

    let spk_guard = if is_recording && capture_mode == AudioCaptureMode::SystemLoopback {
        ActionGuard::ready("Stop System Audio capture")
    } else if let Some(reason) = spk_reason {
        ActionGuard::disabled(reason)
    } else {
        ActionGuard::ready("Start live System Audio / Loopback transcription")
    };

    let clear_guard = ActionGuard::check(
        !segments.is_empty(),
        "Clear current live transcript & subtitles",
        "Transcript is already empty",
    );

    let swap_guard = ActionGuard::check(
        src_lang != "auto",
        "Swap Source and Target languages",
        "Cannot swap languages while Source is set to Auto Detect",
    );

    // ---- Top & Bottom text panels ----
    let mut orig_content = div().flex().flex_col().gap(px(6.0));
    let mut tl_content = div().flex().flex_col().gap(px(6.0));

    if segments.is_empty() {
        orig_content = orig_content.child(
            div()
                .text_xs()
                .text_color(t.text_muted)
                .child("Start Mic or Speaker capture to transcribe speech here..."),
        );
        tl_content = tl_content.child(
            div()
                .text_xs()
                .text_color(t.text_muted)
                .child("Translation result will appear here..."),
        );
    } else {
        for seg in segments.iter().rev() {
            let speaker_meta = seg.speaker_id.as_ref().map(|sid| {
                let sp = speakers.iter().find(|x| &x.id == sid);
                let name = sp.map(|x| x.display_name.clone()).unwrap_or_else(|| sid.clone());
                let col = sp
                    .map(|x| parse_hex_color(&x.color_hex, t.accent))
                    .unwrap_or(t.accent);
                (name, col)
            });

            let mut orig_row = div().flex().items_center().gap(px(8.0));
            if let Some((ref name, col)) = speaker_meta {
                orig_row = orig_row.child(badge(Rgba { a: 0.20, ..col }, col, name.clone()));
            }
            orig_row = orig_row.child(
                div()
                    .text_sm()
                    .text_color(t.text_primary)
                    .child(seg.text.clone()),
            );
            orig_content = orig_content.child(orig_row);

            if let Some(tl) = &seg.translated_text {
                let mut tl_row = div().flex().items_center().gap(px(8.0));
                if let Some((name, col)) = speaker_meta {
                    tl_row = tl_row.child(badge(Rgba { a: 0.20, ..col }, col, name));
                }
                tl_row = tl_row.child(div().text_sm().text_color(t.accent).child(tl.clone()));
                tl_content = tl_content.child(tl_row);
            }
        }
    }

    let top_weight = split_ratio;
    let bot_weight = (1.0 - split_ratio).max(0.20);
    let dragging_split = app.dragging_split;

    div()
        .size_full()
        .flex()
        .flex_col()
        .gap(px(8.0))
        // Row 1: Compact icon toolbar + ASR Engine Profile ComboBox + Translator Profile ComboBox + Refresh
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(6.0))
                .child(guarded_icon_btn(
                    t,
                    "tb-mic",
                    "mic",
                    is_recording && capture_mode == AudioCaptureMode::Microphone,
                    mic_guard,
                    cx.listener(|this, _, _, cx| {
                        this.state.lock().config.capture_mode = AudioCaptureMode::Microphone;
                        this.toggle_live_recording(cx);
                    }),
                ))
                .child(guarded_icon_btn(
                    t,
                    "tb-spk",
                    "speaker",
                    is_recording && capture_mode == AudioCaptureMode::SystemLoopback,
                    spk_guard,
                    cx.listener(|this, _, _, cx| {
                        this.state.lock().config.capture_mode = AudioCaptureMode::SystemLoopback;
                        this.toggle_live_recording(cx);
                    }),
                ))
                .child(guarded_icon_btn(
                    t,
                    "tb-overlay",
                    "overlay",
                    false,
                    ActionGuard::ready("Open floating Subtitle Overlay window"),
                    cx.listener(|this, _, _, cx| {
                        let mode = this.state.lock().config.overlay_mode;
                        SubtitleOverlayWindow::open(this.state.clone(), mode, cx);
                    }),
                ))
                .child(guarded_icon_btn(
                    t,
                    "tb-editor-win",
                    "editor",
                    false,
                    ActionGuard::ready("Open dedicated Subtitle Editor window"),
                    cx.listener(|this, _, _, cx| {
                        SubtitleEditorWindow::open(this.state.clone(), cx);
                    }),
                ))
                .child(guarded_icon_btn(
                    t,
                    "tb-clear",
                    "clear",
                    false,
                    clear_guard,
                    cx.listener(|this, _, _, cx| {
                        this.state.lock().clear_live_subtitles();
                        cx.notify();
                    }),
                ))
                .child(guarded_icon_btn(
                    t,
                    "tb-settings",
                    "settings",
                    false,
                    ActionGuard::ready("Configure ASR & Translation profiles"),
                    cx.listener(|this, _, _, cx| {
                        this.navigate_to_settings_section(SettingsSection::SpeechAsr, cx);
                    }),
                ))
                // ASR Engine Profile ComboBox (relative parent for deferred floating popover)
                .child(
                    div()
                        .relative()
                        .w(px(270.0))
                        .child(
                            combo_trigger(
                                t,
                                active_asr.dropdown_label(),
                                open_dd == Some(OpenDropdown::MainAsrProfile),
                            )
                            .id("cb-asr-profile")
                            .w_full()
                            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.toggle_dropdown(OpenDropdown::MainAsrProfile, cx);
                            })),
                        )
                        .when_some(asr_dropdown, |d, pop| d.child(pop)),
                )
                // Translator Profile ComboBox
                .child(
                    div()
                        .relative()
                        .flex_1()
                        .child(
                            combo_trigger(
                                t,
                                active_tl.dropdown_label(),
                                open_dd == Some(OpenDropdown::MainTranslatorProfile),
                            )
                            .id("cb-tl-profile")
                            .w_full()
                            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.toggle_dropdown(OpenDropdown::MainTranslatorProfile, cx);
                            })),
                        )
                        .when_some(tl_dropdown, |d, pop| d.child(pop)),
                )
                .child(guarded_icon_btn(
                    t,
                    "tb-refresh",
                    "refresh",
                    false,
                    ActionGuard::ready("Refresh audio devices, GPU telemetry & model status"),
                    cx.listener(|this, _, _, cx| {
                        this.state.lock().refresh_hardware();
                        cx.notify();
                    }),
                )),
        )
        // Row 2: From / To language ComboBoxes + Swap + Diarize + S2S
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(8.0))
                .child(div().text_xs().text_color(t.text_secondary).child("From:"))
                .child(
                    div()
                        .relative()
                        .flex_1()
                        .child(
                            combo_trigger(
                                t,
                                language_display(&src_lang),
                                open_dd == Some(OpenDropdown::SourceLanguage),
                            )
                            .id("cb-src-lang")
                            .w_full()
                            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.toggle_dropdown(OpenDropdown::SourceLanguage, cx);
                            })),
                        )
                        .when_some(src_dropdown, |d, pop| d.child(pop)),
                )
                .child(div().text_xs().text_color(t.text_secondary).child("To:"))
                .child(
                    div()
                        .relative()
                        .flex_1()
                        .child(
                            combo_trigger(
                                t,
                                language_display(&tgt_lang),
                                open_dd == Some(OpenDropdown::TargetLanguage),
                            )
                            .id("cb-tgt-lang")
                            .w_full()
                            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.toggle_dropdown(OpenDropdown::TargetLanguage, cx);
                            })),
                        )
                        .when_some(tgt_dropdown, |d, pop| d.child(pop)),
                )
                .child(guarded_icon_btn(
                    t,
                    "tb-lang-swap",
                    "swap",
                    false,
                    swap_guard,
                    cx.listener(|this, _, _, cx| {
                        let mut s = this.state.lock();
                        if s.config.source_language != "auto" {
                            let cfg = &mut s.config;
                            std::mem::swap(&mut cfg.source_language, &mut cfg.target_language);
                            s.save_all();
                        }
                        cx.notify();
                    }),
                ))
                .child(guarded_icon_btn(
                    t,
                    "tb-toggle-diar",
                    "waveform",
                    diarize_on,
                    ActionGuard::ready(if diarize_on {
                        "Speaker Diarization: ON (click to disable)"
                    } else {
                        "Speaker Diarization: OFF (click to enable)"
                    }),
                    cx.listener(|this, _, _, cx| {
                        let mut s = this.state.lock();
                        let next = !s.profiles.active_asr().enable_diarization;
                        s.profiles.active_asr_mut().enable_diarization = next;
                        s.save_all();
                        cx.notify();
                    }),
                ))
                .child(guarded_icon_btn(
                    t,
                    "tb-toggle-s2s",
                    "headphones",
                    s2s_on,
                    ActionGuard::ready(if s2s_on {
                        "Live Speech-to-Speech TTS: ON (click to disable)"
                    } else {
                        "Live Speech-to-Speech TTS: OFF (click to enable)"
                    }),
                    cx.listener(|this, _, _, cx| {
                        let mut s = this.state.lock();
                        s.config.s2s.enabled = !s.config.s2s.enabled;
                        s.save_all();
                        cx.notify();
                    }),
                )),
        )
        // Live VU / VAD bar (only when capturing)
        .when(is_recording, |d| {
            d.child(
                div()
                    .h(px(4.0))
                    .w_full()
                    .rounded(px(999.0))
                    .bg(t.bg_input)
                    .overflow_hidden()
                    .child(
                        div()
                            .h_full()
                            .w(relative(meter_pct))
                            .bg(if metrics.is_speech {
                                t.accent
                            } else {
                                t.text_muted
                            }),
                    ),
            )
        })
        // Resizable Split Pane Container (Top Transcribed + Drag Divider + Bottom Translated)
        .child(
            div()
                .flex_1()
                .min_h(px(0.0))
                .flex()
                .flex_col()
                // Top Panel: Transcribed speech
                .child(
                    div()
                        .id("panel-orig-scroll")
                        .flex_grow(top_weight)
                        .flex_basis(px(0.0))
                        .min_h(px(90.0))
                        .rounded(px(6.0))
                        .bg(t.bg_input)
                        .border_1()
                        .border_color(t.border_subtle)
                        .p(px(12.0))
                        .overflow_y_scroll()
                        .child(orig_content),
                )
                // Draggable Resizer Handle (drag vertically to resize, double-click to reset 50/50)
                .child(
                    with_fluent_tooltip(
                        div()
                            .id("transcribe-split-handle")
                            .h(px(14.0))
                            .w_full()
                            .flex()
                            .items_center()
                            .justify_center()
                            .cursor(CursorStyle::ResizeUpDown)
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(|this, ev: &MouseDownEvent, window, cx| {
                                    if ev.click_count >= 2 {
                                        let mut s = this.state.lock();
                                        s.config.transcribe_split_ratio = 0.50;
                                        s.save_all();
                                        this.dragging_split = false;
                                        cx.notify();
                                        return;
                                    }
                                    this.dragging_split = true;
                                    this.split_drag_start_y = f32::from(ev.position.y);
                                    this.split_drag_start_ratio =
                                        this.state.lock().config.transcribe_split_ratio;
                                    let win_h = f32::from(window.viewport_size().height);
                                    this.split_drag_avail_h = (win_h - 170.0).max(200.0);
                                    cx.notify();
                                }),
                            )
                            .child(
                                div()
                                    .w(if dragging_split { px(56.0) } else { px(38.0) })
                                    .h(px(4.0))
                                    .rounded(px(999.0))
                                    .bg(if dragging_split {
                                        t.accent
                                    } else {
                                        t.border_control
                                    }),
                            ),
                        t,
                        "Drag to resize panels · Double-click to reset 50/50",
                        false,
                    ),
                )
                // Bottom Panel: Translated result
                .child(
                    div()
                        .id("panel-tl-scroll")
                        .flex_grow(bot_weight)
                        .flex_basis(px(0.0))
                        .min_h(px(90.0))
                        .rounded(px(6.0))
                        .bg(t.bg_input)
                        .border_1()
                        .border_color(t.border_subtle)
                        .p(px(12.0))
                        .overflow_y_scroll()
                        .child(tl_content),
                ),
        )
}

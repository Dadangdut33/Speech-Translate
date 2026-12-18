use crate::app_view::SpeechTranslateApp;
use crate::editor_window::SubtitleEditorWindow;
use crate::fluent::*;
use crate::overlay::SubtitleOverlayWindow;
use crate::state::{InfoSeverity, LANGUAGES, NavPage, OpenDropdown, SettingsSection, language_display};
use gpui::prelude::FluentBuilder;
use gpui::*;
use st_core::AudioCaptureMode;

/// Main `Transcribe` workspace — faithful to Screen Translate v3.8.0 (Images #1, #2, #17):
/// Row 1: Compact monochrome icon toolbar + dynamic ASR Profile ComboBox + dynamic Translator Profile ComboBox + Refresh
/// Row 2: From / To Language ComboBoxes + Swap / Diarize / S2S / Overlay actions
/// Body: Two large clean dark split panels (Transcribed Speech on top, Translated Speech on bottom).
pub fn render_transcribe_page(
    app: &mut SpeechTranslateApp,
    t: FluentTheme,
    cx: &mut Context<SpeechTranslateApp>,
) -> Div {
    let (
        is_recording,
        capture_mode,
        active_asr,
        asr_profiles,
        active_tl,
        tl_profiles,
        src_lang,
        tgt_lang,
        open_dd,
        metrics,
        segments,
        speakers,
        diarize_on,
        s2s_on,
    ) = {
        let s = app.state.lock();
        let met = s
            .capture_handle
            .as_ref()
            .map(|h| *h.metrics.lock())
            .unwrap_or_default();
        (
            s.is_recording,
            s.config.capture_mode,
            s.profiles.active_asr().clone(),
            s.profiles.asr_profiles.clone(),
            s.profiles.active_translator().clone(),
            s.profiles.translator_profiles.clone(),
            s.config.source_language.clone(),
            s.config.target_language.clone(),
            s.open_dropdown,
            met,
            s.live_transcript.segments.clone(),
            s.live_transcript.speakers.clone(),
            s.profiles.active_asr().enable_diarization,
            s.config.s2s.enabled,
        )
    };

    let meter_pct = ((metrics.rms_db + 70.0) / 70.0).clamp(0.0, 1.0);

    // Floating dropdown popover (if one of the 4 main ComboBoxes is open)
    let dropdown_overlay = match open_dd {
        Some(OpenDropdown::MainAsrProfile) => {
            let mut menu = div()
                .id("dd-asr-scroll")
                .w(px(340.0))
                .max_h(px(320.0))
                .overflow_y_scroll()
                .rounded(px(6.0))
                .bg(t.bg_popup)
                .border_1()
                .border_color(t.border_control)
                .shadow_lg()
                .p(px(4.0))
                .flex()
                .flex_col()
                .gap(px(2.0));
            for p in &asr_profiles {
                let is_sel = p.id == active_asr.id;
                let pid = p.id.clone();
                menu = menu.child(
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
                        .child(div().text_xs().text_color(t.text_primary).child(p.dropdown_label())),
                );
            }
            Some(("ASR Engine Profiles", menu))
        }
        Some(OpenDropdown::MainTranslatorProfile) => {
            let mut menu = div()
                .id("dd-tl-scroll")
                .w(px(340.0))
                .max_h(px(320.0))
                .overflow_y_scroll()
                .rounded(px(6.0))
                .bg(t.bg_popup)
                .border_1()
                .border_color(t.border_control)
                .shadow_lg()
                .p(px(4.0))
                .flex()
                .flex_col()
                .gap(px(2.0));
            for p in &tl_profiles {
                let is_sel = p.id == active_tl.id;
                let pid = p.id.clone();
                menu = menu.child(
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
                        .child(div().text_xs().text_color(t.text_primary).child(p.dropdown_label())),
                );
            }
            Some(("Translation Profiles", menu))
        }
        Some(OpenDropdown::SourceLanguage) | Some(OpenDropdown::TargetLanguage) => {
            let is_src = open_dd == Some(OpenDropdown::SourceLanguage);
            let current = if is_src { &src_lang } else { &tgt_lang };
            let mut menu = div()
                .id("dd-lang-scroll")
                .w(px(280.0))
                .max_h(px(320.0))
                .overflow_y_scroll()
                .rounded(px(6.0))
                .bg(t.bg_popup)
                .border_1()
                .border_color(t.border_control)
                .shadow_lg()
                .p(px(4.0))
                .flex()
                .flex_col()
                .gap(px(2.0));
            for (code, label) in LANGUAGES {
                if !is_src && *code == "auto" {
                    continue;
                }
                let is_sel = current.eq_ignore_ascii_case(code);
                let code_owned = (*code).to_string();
                menu = menu.child(
                    div()
                        .id(SharedString::from(format!("dd-lang-{is_src}-{code}")))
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
                                .h(px(14.0))
                                .rounded(px(999.0))
                                .bg(if is_sel { t.accent } else { rgba(0x00000000) }),
                        )
                        .child(div().text_xs().text_color(t.text_primary).child(*label)),
                );
            }
            Some((if is_src { "Source Language" } else { "Target Language" }, menu))
        }
        _ => None,
    };

    // Transcribed & Translated panels
    let mut tc_body = div().flex().flex_col().gap(px(6.0));
    let mut tl_body = div().flex().flex_col().gap(px(6.0));
    if segments.is_empty() {
        tc_body = tc_body.child(
            div()
                .text_xs()
                .text_color(t.text_muted)
                .child("Start Mic or Speaker recording to transcribe speech here..."),
        );
        tl_body = tl_body.child(
            div()
                .text_xs()
                .text_color(t.text_muted)
                .child("Translation result will appear here..."),
        );
    } else {
        for seg in &segments {
            let sp_label = seg.speaker_id.as_deref().map(|sid| {
                speakers
                    .iter()
                    .find(|x| x.id == sid)
                    .map(|x| x.display_name.clone())
                    .unwrap_or_else(|| sid.to_string())
            });
            tc_body = tc_body.child(
                div()
                    .flex()
                    .items_baseline()
                    .gap(px(8.0))
                    .when_some(sp_label.clone(), |d, sp| {
                        d.child(badge(rgba(0x22d3ee22), t.accent, sp))
                    })
                    .child(div().text_sm().text_color(t.text_primary).child(seg.text.clone())),
            );
            tl_body = tl_body.child(
                div()
                    .flex()
                    .items_baseline()
                    .gap(px(8.0))
                    .when_some(sp_label, |d, sp| {
                        d.child(badge(rgba(0x4ade8022), t.success, sp))
                    })
                    .child(
                        div()
                            .text_sm()
                            .text_color(t.text_primary)
                            .child(seg.translated_text.clone().unwrap_or_else(|| "…".into())),
                    ),
            );
        }
    }

    div()
        .size_full()
        .flex()
        .flex_col()
        .gap(px(10.0))
        // Row 1: Compact Action Toolbar + ASR Profile ComboBox + Translator Profile ComboBox
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(6.0))
                .child(
                    toolbar_icon_btn(
                        t,
                        "mic",
                        is_recording && capture_mode == AudioCaptureMode::Microphone,
                    )
                    .id("tb-rec-mic")
                    .on_click(cx.listener(|this, _, _, cx| {
                        let need_restart = {
                            let mut s = this.state.lock();
                            let switched = s.config.capture_mode != AudioCaptureMode::Microphone;
                            s.config.capture_mode = AudioCaptureMode::Microphone;
                            s.save_all();
                            switched && s.is_recording
                        };
                        if need_restart {
                            this.toggle_live_recording(cx);
                        }
                        this.toggle_live_recording(cx);
                    })),
                )
                .child(
                    toolbar_icon_btn(
                        t,
                        "speaker",
                        is_recording && capture_mode == AudioCaptureMode::SystemLoopback,
                    )
                    .id("tb-rec-speaker")
                    .on_click(cx.listener(|this, _, _, cx| {
                        let need_restart = {
                            let mut s = this.state.lock();
                            let switched = s.config.capture_mode != AudioCaptureMode::SystemLoopback;
                            s.config.capture_mode = AudioCaptureMode::SystemLoopback;
                            s.save_all();
                            switched && s.is_recording
                        };
                        if need_restart {
                            this.toggle_live_recording(cx);
                        }
                        this.toggle_live_recording(cx);
                    })),
                )
                .child(
                    toolbar_icon_btn(t, "overlay", false)
                        .id("tb-overlay")
                        .on_click(cx.listener(|this, _, _, cx| {
                            let mode = this.state.lock().config.overlay_mode;
                            SubtitleOverlayWindow::open(this.state.clone(), mode, cx);
                        })),
                )
                .child(
                    toolbar_icon_btn(t, "editor", false)
                        .id("tb-editor")
                        .on_click(cx.listener(|this, _, _, cx| {
                            SubtitleEditorWindow::open(this.state.clone(), cx);
                        })),
                )
                .child(
                    toolbar_icon_btn(t, "clear", false)
                        .id("tb-clear")
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.state.lock().clear_live_subtitles();
                            cx.notify();
                        })),
                )
                .child(
                    toolbar_icon_btn(t, "settings", false)
                        .id("tb-asr-settings")
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.state.lock().settings_section = SettingsSection::SpeechAsr;
                            this.active_page = NavPage::Settings;
                            cx.notify();
                        })),
                )
                // Dynamic ASR Engine Profile ComboBox (populated by Settings -> Speech & ASR profiles!)
                .child(
                    combo_trigger(
                        t,
                        active_asr.dropdown_label(),
                        open_dd == Some(OpenDropdown::MainAsrProfile),
                    )
                    .id("cb-main-asr")
                    .w(px(270.0))
                    .on_click(cx.listener(|this, _, _, cx| {
                        let mut s = this.state.lock();
                        s.open_dropdown = if s.open_dropdown == Some(OpenDropdown::MainAsrProfile) {
                            None
                        } else {
                            Some(OpenDropdown::MainAsrProfile)
                        };
                        cx.notify();
                    })),
                )
                // Dynamic Translator Profile ComboBox (populated by Settings -> Translation profiles!)
                .child(
                    combo_trigger(
                        t,
                        active_tl.dropdown_label(),
                        open_dd == Some(OpenDropdown::MainTranslatorProfile),
                    )
                    .id("cb-main-tl")
                    .flex_1()
                    .on_click(cx.listener(|this, _, _, cx| {
                        let mut s = this.state.lock();
                        s.open_dropdown =
                            if s.open_dropdown == Some(OpenDropdown::MainTranslatorProfile) {
                                None
                            } else {
                                Some(OpenDropdown::MainTranslatorProfile)
                            };
                        cx.notify();
                    })),
                )
                .child(
                    toolbar_icon_btn(t, "refresh", false)
                        .id("tb-refresh")
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.state.lock().refresh_hardware();
                            cx.notify();
                        })),
                ),
        )
        // Row 2: From / To Language ComboBoxes + Swap + Quick Feature Toggles (Image #1 & #17)
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(8.0))
                .child(div().text_xs().text_color(t.text_secondary).child("From:"))
                .child(
                    combo_trigger(
                        t,
                        language_display(&src_lang),
                        open_dd == Some(OpenDropdown::SourceLanguage),
                    )
                    .id("cb-lang-from")
                    .flex_1()
                    .on_click(cx.listener(|this, _, _, cx| {
                        let mut s = this.state.lock();
                        s.open_dropdown = if s.open_dropdown == Some(OpenDropdown::SourceLanguage) {
                            None
                        } else {
                            Some(OpenDropdown::SourceLanguage)
                        };
                        cx.notify();
                    })),
                )
                .child(div().text_xs().text_color(t.text_secondary).child("To:"))
                .child(
                    combo_trigger(
                        t,
                        language_display(&tgt_lang),
                        open_dd == Some(OpenDropdown::TargetLanguage),
                    )
                    .id("cb-lang-to")
                    .flex_1()
                    .on_click(cx.listener(|this, _, _, cx| {
                        let mut s = this.state.lock();
                        s.open_dropdown = if s.open_dropdown == Some(OpenDropdown::TargetLanguage) {
                            None
                        } else {
                            Some(OpenDropdown::TargetLanguage)
                        };
                        cx.notify();
                    })),
                )
                .child(
                    toolbar_icon_btn(t, "swap", false)
                        .id("tb-lang-swap")
                        .on_click(cx.listener(|this, _, _, cx| {
                            let mut s = this.state.lock();
                            if s.config.source_language != "auto" {
                                let cfg = &mut s.config;
                                std::mem::swap(&mut cfg.source_language, &mut cfg.target_language);
                                s.save_all();
                            }
                            cx.notify();
                        })),
                )
                .child(
                    toolbar_icon_btn(t, "waveform", diarize_on)
                        .id("tb-toggle-diar")
                        .on_click(cx.listener(|this, _, _, cx| {
                            let mut s = this.state.lock();
                            let v = !s.profiles.active_asr().enable_diarization;
                            s.profiles.active_asr_mut().enable_diarization = v;
                            s.save_all();
                            s.set_notice(
                                InfoSeverity::Info,
                                format!("Speaker Diarization: {}", if v { "On" } else { "Off" }),
                            );
                            cx.notify();
                        })),
                )
                .child(
                    toolbar_icon_btn(t, "headphones", s2s_on)
                        .id("tb-toggle-s2s")
                        .on_click(cx.listener(|this, _, _, cx| {
                            let mut s = this.state.lock();
                            s.config.s2s.enabled = !s.config.s2s.enabled;
                            let v = s.config.s2s.enabled;
                            s.save_all();
                            s.set_notice(
                                InfoSeverity::Info,
                                format!("Live Speech-to-Speech TTS: {}", if v { "On" } else { "Off" }),
                            );
                            cx.notify();
                        })),
                ),
        )
        // Optional Inline Dropdown Drawer (renders cleanly above the text panels when a ComboBox is open)
        .when_some(dropdown_overlay, |d, (title, menu)| {
            d.child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(4.0))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .text_size(px(11.0))
                            .text_color(t.text_muted)
                            .child(title)
                            .child(
                                div()
                                    .id("dd-close")
                                    .cursor_pointer()
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.state.lock().open_dropdown = None;
                                        cx.notify();
                                    }))
                                    .child("Close"),
                            ),
                    )
                    .child(menu),
            )
        })
        // Subtle live Audio/VAD bar (only visible when recording)
        .when(is_recording, |d| {
            d.child(
                div()
                    .h(px(22.0))
                    .px(px(10.0))
                    .rounded(px(5.0))
                    .bg(t.bg_input)
                    .border_1()
                    .border_color(t.border_subtle)
                    .flex()
                    .items_center()
                    .gap(px(10.0))
                    .child(
                        div()
                            .text_size(px(11.0))
                            .text_color(if metrics.is_speech { t.success } else { t.accent })
                            .child(format!(
                                "LIVE ({:?}) {:.0} dB {}",
                                capture_mode,
                                metrics.rms_db,
                                if metrics.is_speech { "• VOICE" } else { "" }
                            )),
                    )
                    .child(
                        div()
                            .flex_1()
                            .h(px(4.0))
                            .rounded(px(999.0))
                            .bg(t.bg_control)
                            .child(
                                div()
                                    .h_full()
                                    .w(relative(meter_pct))
                                    .rounded(px(999.0))
                                    .bg(if metrics.is_speech { t.success } else { t.accent }),
                            ),
                    ),
            )
        })
        // Large Upper Panel: Transcribed Speech (matching Image #1)
        .child(
            div()
                .id("tc-panel-scroll")
                .flex_1()
                .min_h(px(140.0))
                .rounded(px(6.0))
                .bg(t.bg_input)
                .border_1()
                .border_color(t.border_subtle)
                .p(px(14.0))
                .overflow_y_scroll()
                .child(tc_body),
        )
        // Subtle horizontal splitter pill (exact detail from Screen Translate Image #1!)
        .child(
            div()
                .w_full()
                .flex()
                .justify_center()
                .child(div().w(px(32.0)).h(px(3.0)).rounded(px(999.0)).bg(t.border_control)),
        )
        // Large Lower Panel: Translation Result (matching Image #1)
        .child(
            div()
                .id("tl-panel-scroll")
                .flex_1()
                .min_h(px(140.0))
                .rounded(px(6.0))
                .bg(t.bg_input)
                .border_1()
                .border_color(t.border_subtle)
                .p(px(14.0))
                .overflow_y_scroll()
                .child(tl_body),
        )
}

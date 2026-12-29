mod diagnostics;
mod general;
mod hotkeys;
mod ipc;
mod overlays;
mod speech_asr;
mod startup;
mod status_bar;
mod storage;
mod transcription;
mod translation;

use diagnostics::{render_hardware_debug, render_logging};
use general::{render_appearance, render_general};
use hotkeys::render_hotkeys;
use ipc::render_ipc;
use overlays::render_overlays;
use speech_asr::render_speech_asr;
pub(super) use speech_asr::{
    ModelAction, confirm_model_action, model_language_summary, switch_asr_tab,
};
pub(crate) use speech_asr::{download_model, read_cached_listings, refresh_listing};
use startup::render_startup;
pub(crate) use storage::StorageChart;
use storage::render_storage;
use transcription::{render_audio_vad, render_transcription};
use translation::render_translation;
pub(super) use translation::switch_translation_tab;

use crate::app_view::SpeechTranslateApp;
use crate::fluent::*;
use crate::pages::{settings_extra, settings_more};
use crate::state::SettingsSection;
use gpui::prelude::FluentBuilder;
use gpui::*;

/// Collapsible, auto-collapsing nested-sidebar Settings page.
pub fn render_settings_page(
    app: &mut SpeechTranslateApp,
    t: FluentTheme,
    cx: &mut Context<SpeechTranslateApp>,
) -> Div {
    let section = app.state.lock().settings_section;
    let sb_w = app.animator.settings_sidebar_w.value();
    let show_labels = sb_w > 100.0;
    let sec_p = app.animator.settings_enter.value();
    let sec_slide = (1.0 - sec_p) * 6.0;

    let nav_scroll = app.settings_nav_scroll_handle.clone();
    let sidebar_inner = div()
        .id("settings-nav-scroll")
        .track_scroll(&app.settings_nav_scroll_handle)
        .size_full()
        .p(px(6.0))
        .pr(px(12.0))
        .flex()
        .flex_col()
        .gap(px(2.0))
        .overflow_y_scroll()
        .on_scroll(move |ev, win, cx| {
            handle_fluent_scroll_event(
                "st-settings-nav",
                &nav_scroll,
                ev,
                win,
                cx,
                t,
                None,
                false,
                true,
            );
        })
        .child(
            div()
                .flex_shrink_0()
                .h(px(30.0))
                .px(if show_labels { px(8.0) } else { px(0.0) })
                .flex()
                .items_center()
                .justify_between()
                .when(!show_labels, |d| d.justify_center())
                .when(show_labels, |d| {
                    d.child(
                        div()
                            .text_xs()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(t.text_primary)
                            .child("Settings"),
                    )
                })
                .child(
                    guarded_icon_btn(
                        t,
                        "settings-sb-toggle",
                        if app.settings_sidebar_collapsed {
                            "chevrons-right"
                        } else {
                            "chevrons-left"
                        },
                        false,
                        ActionGuard::ready(if app.settings_sidebar_collapsed {
                            "Expand Settings sidebar"
                        } else {
                            "Collapse Settings sidebar"
                        }),
                        cx.listener(|this, _, _, cx| {
                            this.toggle_settings_sidebar(cx);
                        }),
                    )
                    .w(px(24.0))
                    .h(px(24.0)),
                ),
        )
        .when(show_labels, |d| {
            d.child(
                div()
                    .px_1()
                    .py_1()
                    .flex_shrink_0()
                    .child(app.settings_search_input.clone()),
            )
        });
    let mut sidebar_inner = sidebar_inner;
    let query = if show_labels {
        app.settings_search_input
            .read(cx)
            .value()
            .trim()
            .to_lowercase()
    } else {
        String::new()
    };
    let sections = [
        ("CORE", SettingsSection::General, "settings", "General"),
        (
            "CORE",
            SettingsSection::Startup,
            "zap",
            "Startup & permissions",
        ),
        ("CORE", SettingsSection::Appearance, "sliders", "Appearance"),
        ("CORE", SettingsSection::Sound, "speaker", "Sound"),
        (
            "CORE",
            SettingsSection::Animations,
            "sparkles",
            "Animations",
        ),
        ("CORE", SettingsSection::AudioVad, "mic", "Audio & VAD"),
        (
            "SPEECH & MODELS",
            SettingsSection::Transcription,
            "mic",
            "Transcription",
        ),
        (
            "SPEECH & MODELS",
            SettingsSection::SpeechAsr,
            "waveform",
            "STT / ASR",
        ),
        (
            "SPEECH & MODELS",
            SettingsSection::KeyOverrides,
            "sliders",
            "Key Overrides",
        ),
        (
            "SPEECH & MODELS",
            SettingsSection::HallucinationFilters,
            "shield",
            "Filters",
        ),
        (
            "TRANSLATION & TTS",
            SettingsSection::Translation,
            "translate",
            "Translation",
        ),
        (
            "TRANSLATION & TTS",
            SettingsSection::TtsS2s,
            "headphones",
            "TTS / S2S",
        ),
        ("NETWORK", SettingsSection::Proxy, "globe", "Proxy"),
        (
            "SHORTCUTS & OVERLAYS",
            SettingsSection::Hotkeys,
            "keyboard",
            "Hotkeys",
        ),
        (
            "SHORTCUTS & OVERLAYS",
            SettingsSection::Overlays,
            "overlay",
            "Subtitle Overlay",
        ),
        (
            "SHORTCUTS & OVERLAYS",
            SettingsSection::OverlayToolbar,
            "layout",
            "Overlay Toolbar",
        ),
        (
            "SHORTCUTS & OVERLAYS",
            SettingsSection::IpcBridge,
            "terminal",
            "IPC & OBS Bridge",
        ),
        (
            "DATA & DIAGNOSTICS",
            SettingsSection::Performance,
            "gauge",
            "Performance",
        ),
        (
            "DATA & DIAGNOSTICS",
            SettingsSection::Storage,
            "storage",
            "Storage",
        ),
        (
            "DATA & DIAGNOSTICS",
            SettingsSection::BackupImport,
            "save",
            "Backup & Import",
        ),
        (
            "DATA & DIAGNOSTICS",
            SettingsSection::Logging,
            "terminal",
            "Logging",
        ),
        (
            "DATA & DIAGNOSTICS",
            SettingsSection::HardwareDebug,
            "cpu",
            "Hardware & Audio",
        ),
    ];
    let mut prior = "";
    for &(group, target, icon, title) in &sections {
        if show_labels && group != prior {
            sidebar_inner = sidebar_inner.child(section_label(t, group));
        }
        prior = group;
        sidebar_inner = sidebar_inner.child(settings_nav_item(
            t,
            section,
            target,
            icon,
            title,
            show_labels,
            cx,
        ));
    }
    let sidebar = div()
        .relative()
        .w(px(sb_w))
        .h_full()
        .flex_shrink_0()
        .bg(t.chrome_bg())
        .border_r_1()
        .border_color(t.border_subtle)
        .child(sidebar_inner)
        .child(fluent_v_scrollbar(t, &app.settings_nav_scroll_handle));

    let content = if !query.is_empty() {
        super::settings_search::results(app, t, &query, &sections, cx)
    } else {
        match section {
            SettingsSection::General => render_general(app, t, cx),
            SettingsSection::Transcription => render_transcription(app, t, cx),
            SettingsSection::Logging => render_logging(app, t, cx),
            SettingsSection::Startup => render_startup(app, t, cx),
            SettingsSection::Appearance => render_appearance(app, t, cx),
            SettingsSection::Sound => settings_more::render_sound_settings(app, t, cx),
            SettingsSection::Animations => settings_extra::render_animations_settings(app, t, cx),
            SettingsSection::AudioVad => render_audio_vad(app, t, cx),
            SettingsSection::SpeechAsr => render_speech_asr(app, t, cx),
            SettingsSection::KeyOverrides => {
                settings_more::render_key_overrides_settings(app, t, cx)
            }
            SettingsSection::HallucinationFilters => {
                settings_extra::render_hallucination_filters_settings(app, t, cx)
            }
            SettingsSection::Translation => render_translation(app, t, cx),
            SettingsSection::TtsS2s => settings_more::render_tts_studio_settings(app, t, cx),
            SettingsSection::Proxy => settings_more::render_proxy_settings(app, t, cx),
            SettingsSection::Hotkeys => render_hotkeys(app, t, cx),
            SettingsSection::Overlays => render_overlays(app, t, cx),
            SettingsSection::OverlayToolbar => {
                settings_extra::render_overlay_toolbar_settings(app, t, cx)
            }
            SettingsSection::IpcBridge => render_ipc(app, t, cx),
            SettingsSection::Performance => settings_extra::render_performance_settings(app, t, cx),
            SettingsSection::Storage => render_storage(app, t, cx),
            SettingsSection::BackupImport => {
                super::backup_ui::render_backup_import_settings(app, t, cx)
            }
            SettingsSection::HardwareDebug => render_hardware_debug(app, t, cx),
        }
    };

    let body_scroll = app.settings_scroll_handle.clone();
    div()
        .size_full()
        .flex()
        .overflow_hidden()
        .child(sidebar)
        .child(
            div()
                .relative()
                .flex_1()
                .min_w(px(0.0))
                .h_full()
                .flex()
                .flex_col()
                .when(
                    section == SettingsSection::SpeechAsr && query.is_empty(),
                    |d| d.child(speech_asr::header::render(app, t, cx)),
                )
                .when(
                    section == SettingsSection::Translation && query.is_empty(),
                    |d| d.child(translation::header(app, t, cx)),
                )
                .child(
                    div()
                        .relative()
                        .flex_1()
                        .min_h(px(0.))
                        .w_full()
                        .child(
                            div()
                                .id("settings-body-scroll")
                                .track_scroll(&app.settings_scroll_handle)
                                .size_full()
                                .overflow_scroll()
                                .on_scroll(move |ev, win, cx| {
                                    handle_fluent_scroll_event(
                                        "st-settings-body",
                                        &body_scroll,
                                        ev,
                                        win,
                                        cx,
                                        t,
                                        None,
                                        true,
                                        true,
                                    );
                                })
                                .opacity(0.4 + 0.6 * sec_p)
                                .pt(px(16.0 + sec_slide))
                                .pl(px(16.0))
                                .pr(px(22.0))
                                .pb(px(24.0))
                                .child(content.min_w(px(720.0))),
                        )
                        .child(fluent_v_scrollbar(t, &app.settings_scroll_handle))
                        .child(fluent_h_scrollbar(t, &app.settings_scroll_handle)),
                ),
        )
}

fn settings_nav_item(
    t: FluentTheme,
    current: SettingsSection,
    target: SettingsSection,
    icon_name: &str,
    label: &str,
    show_label: bool,
    cx: &mut Context<SpeechTranslateApp>,
) -> Stateful<Div> {
    let active = current == target;
    let item = div()
        .id(SharedString::from(format!("snav-{target:?}")))
        .relative()
        .flex_shrink_0()
        .h(px(30.0))
        .px(if show_label { px(10.0) } else { px(0.0) })
        .rounded(px(5.0))
        .flex()
        .items_center()
        .justify_center()
        .when(show_label, |d| d.justify_start().gap(px(8.0)))
        .cursor_pointer()
        .when(active, |d| d.bg(t.bg_control))
        .when(!active, |d| d.hover(move |s| s.bg(rgba(0xffffff08))))
        .on_click(cx.listener(move |this, _, _, cx| {
            this.settings_search_input
                .update(cx, |i, cx| i.set_value("", cx));
            this.navigate_to_settings_section(target, cx);
        }))
        .child(fluent_icon(
            icon_name,
            14.0,
            if active {
                t.text_primary
            } else {
                t.text_secondary
            },
        ))
        .when(show_label, |d| {
            d.child(
                div()
                    .text_xs()
                    .whitespace_nowrap()
                    .text_color(if active {
                        t.text_primary
                    } else {
                        t.text_secondary
                    })
                    .child(label.to_string()),
            )
        })
        // Positioned absolutely on the left edge so active state NEVER shifts/pads icon or text
        .when(active, |d| {
            d.child(
                div()
                    .absolute()
                    .left(px(1.0))
                    .top(px(8.0))
                    .w(px(3.0))
                    .h(px(14.0))
                    .rounded(px(999.0))
                    .bg(t.accent),
            )
        });
    if !show_label {
        with_fluent_tooltip(item, t, label.to_string(), false)
    } else {
        item
    }
}

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------
pub(super) fn form_row(t: FluentTheme, label: &str, control: impl IntoElement) -> Div {
    div()
        .flex()
        .items_center()
        .gap(px(10.0))
        .child(
            div()
                .w(px(110.0))
                .text_xs()
                .text_color(t.text_secondary)
                .child(label.to_string()),
        )
        .child(div().flex_1().child(control))
}

pub(super) fn form_row_top(t: FluentTheme, label: &str, control: impl IntoElement) -> Div {
    div()
        .flex()
        .items_start()
        .gap(px(10.0))
        .child(
            div()
                .w(px(110.0))
                .pt(px(6.0))
                .text_xs()
                .text_color(t.text_secondary)
                .child(label.to_string()),
        )
        .child(div().flex_1().min_w(px(0.0)).child(control))
}

use crate::app_view::SpeechTranslateApp;
use crate::fluent::*;
use crate::state::InfoSeverity;
use gpui::*;
use st_core::ThemeMode;

/// Grouped PyQt-Fluent-Widgets style Settings page.
pub fn render_settings(
    app: &mut SpeechTranslateApp,
    t: FluentTheme,
    cx: &mut Context<SpeechTranslateApp>,
) -> Div {
    let (cfg, paths) = {
        let s = app.state.lock();
        (s.config.clone(), s.paths.clone())
    };
    let config_file = paths.config_file();

    div()
        .flex()
        .flex_col()
        .gap(px(10.0))
        .size_full()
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
                            div()
                                .text_xl()
                                .font_weight(FontWeight::BOLD)
                                .text_color(t.text_primary)
                                .child("Settings"),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(t.text_muted)
                                .child(format!("Stored transparently in {}", config_file.display())),
                        ),
                )
                .child(
                    fluent_button_base(t, false)
                        .id("set-open-config")
                        .on_click(cx.listener(move |this, _, _, _| {
                            this.state.lock().save_all();
                            let _ = open::that(&config_file);
                        }))
                        .child("📄 Edit config.json"),
                ),
        )
        .child(section_header(t, "Appearance & Fluent Material"))
        .child(setting_card(
            t,
            "🎨",
            "App Theme",
            "Switch between Fluent Dark and Fluent Light color palettes.",
            fluent_button_base(t, false)
                .id("set-theme")
                .on_click(cx.listener(|this, _, _, cx| {
                    let mut s = this.state.lock();
                    s.config.theme = match s.config.theme {
                        ThemeMode::Dark => ThemeMode::Light,
                        ThemeMode::Light => ThemeMode::Dark,
                        ThemeMode::System => ThemeMode::Light,
                    };
                    s.save_all();
                    cx.notify();
                }))
                .child(format!("{:?}", cfg.theme)),
        ))
        .child(section_header(t, "Storage & Model Registry (#80)"))
        .child(setting_card(
            t,
            "📦",
            "Models Storage Directory",
            format!("Current: {} (editable in config.json; PathBuf-safe, fixes #80)", paths.models_dir.display()),
            fluent_button_base(t, false)
                .id("set-open-models")
                .on_click(cx.listener(move |_, _, _, _| {
                    let _ = open::that(&paths.models_dir);
                }))
                .child("Open Folder"),
        ))
        .child(section_header(t, "Audio, VAD & Hallucination Filtering (#83, #96)"))
        .child(setting_card(
            t,
            "🎚️",
            "Strict 512-Sample Framed VAD Gate",
            format!(
                "Threshold: {:.2} • Energy gate: {:.0} dB • Max buffer: {}s (prevents #96 short-chunk crash)",
                cfg.audio.vad.threshold, cfg.audio.vad.energy_gate_db, cfg.audio.vad.max_segment_secs
            ),
            div()
                .id("set-vad-toggle")
                .on_click(cx.listener(|this, _, _, cx| {
                    let mut s = this.state.lock();
                    s.config.audio.vad.enabled = !s.config.audio.vad.enabled;
                    s.save_all();
                    cx.notify();
                }))
                .child(fluent_switch_visual(t, cfg.audio.vad.enabled)),
        ))
        .child(setting_card(
            t,
            "🛡️",
            "Hallucination & Repetition Filter",
            "Filters common Whisper silence hallucinations and deduplicates looping phrases safely in Rust (#83, #89).",
            div()
                .id("set-halluc-toggle")
                .on_click(cx.listener(|this, _, _, cx| {
                    let mut s = this.state.lock();
                    s.config.enable_hallucination_filter = !s.config.enable_hallucination_filter;
                    s.config.enable_repetition_removal = s.config.enable_hallucination_filter;
                    s.save_all();
                    cx.notify();
                }))
                .child(fluent_switch_visual(t, cfg.enable_hallucination_filter)),
        ))
        .child(section_header(t, "Global Keyboard Shortcuts (#85)"))
        .child(setting_card(
            t,
            "⌨️",
            "Global Hotkeys",
            format!(
                "Record: {} • Overlay: {} • Clear Subtitles: {} • Click-Through: {}",
                cfg.shortcuts.toggle_record,
                cfg.shortcuts.toggle_overlay,
                cfg.shortcuts.clear_subtitles,
                cfg.shortcuts.toggle_click_through
            ),
            div()
                .id("set-hk-toggle")
                .on_click(cx.listener(|this, _, _, cx| {
                    let mut s = this.state.lock();
                    s.config.shortcuts.enabled = !s.config.shortcuts.enabled;
                    s.save_all();
                    cx.notify();
                }))
                .child(fluent_switch_visual(t, cfg.shortcuts.enabled)),
        ))
        .child(section_header(t, "IPC & OBS Browser Source Bridge"))
        .child(setting_card(
            t,
            "🔌",
            "Local IPC Server (stctl CLI & Automation)",
            format!("Socket/Pipe: {} • Enables `stctl record toggle`, `stctl clear-subtitles`, `stctl profile use`", cfg.ipc.socket_name),
            div()
                .id("set-ipc-toggle")
                .on_click(cx.listener(|this, _, _, cx| {
                    let mut s = this.state.lock();
                    s.config.ipc.enabled = !s.config.ipc.enabled;
                    s.save_all();
                    cx.notify();
                }))
                .child(fluent_switch_visual(t, cfg.ipc.enabled)),
        ))
        .child(setting_card(
            t,
            "📺",
            "OBS Browser Source Live Caption Bridge",
            format!("Serves transparent SSE live captions at http://127.0.0.1:{}/", cfg.ipc.obs_bridge_port),
            div()
                .id("set-obs-toggle")
                .on_click(cx.listener(|this, _, _, cx| {
                    let mut s = this.state.lock();
                    s.config.ipc.enable_obs_http_bridge = !s.config.ipc.enable_obs_http_bridge;
                    let on = s.config.ipc.enable_obs_http_bridge;
                    let port = s.config.ipc.obs_bridge_port;
                    s.save_all();
                    s.set_notice(
                        InfoSeverity::Info,
                        if on {
                            format!("OBS Caption Bridge enabled on http://127.0.0.1:{port}/ (restart to bind)")
                        } else {
                            "OBS Caption Bridge disabled".into()
                        },
                    );
                    cx.notify();
                }))
                .child(fluent_switch_visual(t, cfg.ipc.enable_obs_http_bridge)),
        ))
}

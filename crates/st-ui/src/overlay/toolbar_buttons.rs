//! Shared by the live toolbar and its settings preview.
use super::*;
use std::collections::HashSet;

pub(crate) struct ToolbarButtons {
    pressed: HashSet<String>,
    pub recording: bool,
    pub translating: bool,
}

impl ToolbarButtons {
    pub fn snapshot(state: &AppState, style: OverlayStyleKey) -> Self {
        use OverlayToolbarAction::*;
        let cfg = &state.config;
        let appearance = cfg.overlay.appearance_for(style);
        let pressed = state
            .overlay_toolbar
            .iter()
            .filter(|item| item.enabled && item.is_toggle())
            .filter(|item| match item.action {
                RunTask => state.is_recording,
                RecordMic => cfg.capture_mode == AudioCaptureMode::Microphone,
                RecordSpeaker => cfg.capture_mode == AudioCaptureMode::SystemLoopback,
                RecordBoth => cfg.capture_mode == AudioCaptureMode::Both,
                ToggleSubtitleStyle => appearance.subtitle_style_enabled,
                ToggleTranslate => cfg.enable_translate,
                ToggleS2s => cfg.s2s.enabled,
                TogglePin => appearance.always_on_top,
                ToggleClickThrough => appearance.click_through,
                LockPosition => appearance.lock_position,
                _ => state.toolbar_pressed.contains(&item.id),
            })
            .map(|item| item.id.clone())
            .collect();
        Self {
            pressed,
            recording: state.is_recording,
            translating: cfg.enable_translate,
        }
    }

    pub fn active(&self, item: &OverlayToolbarItem) -> bool {
        self.pressed.contains(&item.id)
    }

    pub fn icon<'a>(&self, item: &'a OverlayToolbarItem) -> &'a str {
        if item.action == OverlayToolbarAction::RunTask && self.recording && item.icon == "play" {
            "stop"
        } else {
            &item.icon
        }
    }

    pub fn colors(&self, t: FluentTheme, item: &OverlayToolbarItem) -> (Rgba, Rgba) {
        let active = self.active(item);
        let run = item.action == OverlayToolbarAction::RunTask;
        if run && active {
            return (t.danger, rgb(0xffffff));
        }
        if active || (run && item.is_toggle() && item.bg_color_hex.is_empty()) {
            return (t.accent, t.accent_text);
        }
        (
            parse_hex_color(&item.bg_color_hex, t.bg_control),
            parse_hex_color(&item.fg_color_hex, t.text_primary),
        )
    }

    pub fn language_trigger(
        t: FluentTheme,
        item: &OverlayToolbarItem,
        flag: Option<&str>,
        label: String,
    ) -> Div {
        let automatic = match item.action {
            OverlayToolbarAction::SourceLanguage => "globe",
            _ => "translate",
        };
        if item.icon == automatic {
            combo_trigger_with_flag(t, flag, label, false)
        } else {
            combo_trigger_with_leading(
                t,
                Some(fluent_icon(&item.icon, 12., t.accent).into_any_element()),
                label,
                false,
            )
        }
    }
}

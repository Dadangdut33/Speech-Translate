use global_hotkey::hotkey::HotKey;
use global_hotkey::{GlobalHotKeyEvent, GlobalHotKeyManager};
use st_core::ShortcutConfig;
use std::collections::HashMap;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum HotkeyError {
    #[error("Invalid shortcut syntax '{0}'")]
    Parse(String),
    #[error("Global hotkey backend error: {0}")]
    Backend(String),
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum HotkeyAction {
    ToggleRecord,
    ToggleMic,
    ToggleSpeaker,
    CopyOriginal,
    CopyTranslation,
    OpenEditor,
    ShowMain,
    Custom(String),
    ToggleOverlay,
    ToggleQuickControl,
    ToggleClickThrough,
    ClearSubtitles,
    SwitchInputMode,
    ToggleS2sMute,
}

pub struct HotkeyService {
    manager: GlobalHotKeyManager,
    id_to_action: HashMap<u32, HotkeyAction>,
    registered: Vec<HotKey>,
    config: Option<ShortcutConfig>,
    suspended: bool,
}

impl HotkeyService {
    pub fn new() -> Result<Self, HotkeyError> {
        let manager =
            GlobalHotKeyManager::new().map_err(|e| HotkeyError::Backend(e.to_string()))?;
        Ok(Self {
            manager,
            id_to_action: HashMap::new(),
            registered: Vec::new(),
            config: None,
            suspended: false,
        })
    }

    pub fn needs_sync(&self, cfg: &ShortcutConfig, suspended: bool) -> bool {
        self.suspended != suspended || (!suspended && self.config.as_ref() != Some(cfg))
    }

    /// Release registered chords while recording so the OS sends them to GPUI.
    pub fn sync(&mut self, cfg: ShortcutConfig, suspended: bool) -> Vec<String> {
        self.suspended = suspended;
        let next = if suspended {
            Vec::new()
        } else {
            bindings(&cfg)
        };
        self.config = Some(cfg);
        for key in self.registered.drain(..) {
            let _ = self.manager.unregister(key);
        }
        self.id_to_action.clear();
        let mut failed = Vec::new();
        for (spec, action) in &next {
            if let Ok(key) = parse_hotkey(spec)
                && !self.id_to_action.contains_key(&key.id())
                && self.manager.register(key).is_ok()
            {
                self.id_to_action.insert(key.id(), action.clone());
                self.registered.push(key);
            } else {
                failed.push(spec.clone());
            }
        }
        failed
    }

    pub fn poll_action(&self) -> Option<HotkeyAction> {
        while let Ok(ev) = GlobalHotKeyEvent::receiver().try_recv() {
            if ev.state == global_hotkey::HotKeyState::Pressed
                && let Some(action) = self.id_to_action.get(&ev.id)
            {
                return Some(action.clone());
            }
        }
        None
    }
}

fn bindings(cfg: &ShortcutConfig) -> Vec<(String, HotkeyAction)> {
    if !cfg.enabled {
        return vec![];
    }
    cfg.entries
        .iter()
        .filter(|row| row.enabled && !row.hotkey.trim().is_empty())
        .filter_map(|row| {
            let action = match row.task_id.as_str() {
                "toggle_mic" => HotkeyAction::ToggleMic,
                "toggle_speaker" => HotkeyAction::ToggleSpeaker,
                "toggle_overlay" => HotkeyAction::ToggleOverlay,
                "toggle_quick_control" => HotkeyAction::ToggleQuickControl,
                "toggle_click_through" => HotkeyAction::ToggleClickThrough,
                "clear_subtitles" => HotkeyAction::ClearSubtitles,
                "toggle_s2s" => HotkeyAction::ToggleS2sMute,
                "copy_original" => HotkeyAction::CopyOriginal,
                "copy_translated" => HotkeyAction::CopyTranslation,
                "open_editor" => HotkeyAction::OpenEditor,
                "show_main_window" => HotkeyAction::ShowMain,
                "switch_input_mode" => HotkeyAction::SwitchInputMode,
                "toggle_record" => HotkeyAction::ToggleRecord,
                id => HotkeyAction::Custom(id.strip_prefix("custom:")?.to_string()),
            };
            Some((row.hotkey.clone(), action))
        })
        .collect()
}

pub fn parse_hotkey(spec: &str) -> Result<HotKey, HotkeyError> {
    let normalized = spec
        .split('+')
        .map(|word| {
            let word = word.trim();
            if word.eq_ignore_ascii_case("win") {
                "super"
            } else {
                word
            }
        })
        .collect::<Vec<_>>()
        .join("+");
    normalized
        .parse()
        .map_err(|_| HotkeyError::Parse(spec.to_owned()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn enabled_rows_drive_shortcut_registration() {
        let mut cfg = ShortcutConfig::default();
        cfg.entries[0].enabled = true;
        cfg.entries[0].hotkey = "ctrl+shift+2".into();
        assert!(bindings(&cfg).is_empty());
        cfg.enabled = true;
        assert_eq!(
            bindings(&cfg),
            vec![("ctrl+shift+2".into(), HotkeyAction::ToggleMic)]
        );
        cfg.entries[0].task_id = "custom:translate".into();
        assert_eq!(
            bindings(&cfg)[0].1,
            HotkeyAction::Custom("translate".into())
        );
        cfg.entries[0].enabled = false;
        assert!(bindings(&cfg).is_empty());
    }

    #[test]
    fn parses_shortcut_strings() {
        assert!(parse_hotkey("ctrl+shift+2").is_ok());
        assert!(parse_hotkey("super+left").is_ok());
        assert!(parse_hotkey("Alt+Shift+R").is_ok());
        assert!(parse_hotkey("Ctrl+X").is_ok());
        assert!(parse_hotkey("Alt+Shift+").is_err());
    }
}

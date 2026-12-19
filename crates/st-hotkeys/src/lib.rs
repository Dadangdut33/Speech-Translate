use global_hotkey::hotkey::{Code, HotKey, Modifiers};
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

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum HotkeyAction {
    ToggleRecord,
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
}

impl HotkeyService {
    pub fn new(cfg: &ShortcutConfig) -> Result<Self, HotkeyError> {
        let manager =
            GlobalHotKeyManager::new().map_err(|e| HotkeyError::Backend(e.to_string()))?;
        let mut service = Self {
            manager,
            id_to_action: HashMap::new(),
            registered: Vec::new(),
        };
        if cfg.enabled {
            service.apply_config(cfg);
        }
        Ok(service)
    }

    pub fn apply_config(&mut self, cfg: &ShortcutConfig) {
        if !self.registered.is_empty() {
            let _ = self.manager.unregister_all(&self.registered);
            self.registered.clear();
            self.id_to_action.clear();
        }
        if !cfg.enabled {
            return;
        }
        let pairs = [
            (&cfg.toggle_record, HotkeyAction::ToggleRecord),
            (&cfg.toggle_overlay, HotkeyAction::ToggleOverlay),
            (&cfg.toggle_quick_control, HotkeyAction::ToggleQuickControl),
            (&cfg.toggle_click_through, HotkeyAction::ToggleClickThrough),
            (&cfg.clear_subtitles, HotkeyAction::ClearSubtitles),
            (&cfg.switch_input_mode, HotkeyAction::SwitchInputMode),
            (&cfg.toggle_s2s_mute, HotkeyAction::ToggleS2sMute),
        ];
        for (spec, action) in pairs {
            if let Ok(hk) = parse_hotkey(spec) {
                if self.manager.register(hk).is_ok() {
                    self.id_to_action.insert(hk.id(), action);
                    self.registered.push(hk);
                }
            }
        }
    }

    pub fn poll_action(&self) -> Option<HotkeyAction> {
        let ev = GlobalHotKeyEvent::receiver().try_recv().ok()?;
        if ev.state == global_hotkey::HotKeyState::Pressed {
            self.id_to_action.get(&ev.id).copied()
        } else {
            None
        }
    }
}

pub fn parse_hotkey(spec: &str) -> Result<HotKey, HotkeyError> {
    let mut mods = Modifiers::empty();
    let mut key_code: Option<Code> = None;

    for raw in spec.split('+').map(str::trim).filter(|s| !s.is_empty()) {
        match raw.to_ascii_lowercase().as_str() {
            "ctrl" | "control" => mods |= Modifiers::CONTROL,
            "alt" | "option" => mods |= Modifiers::ALT,
            "shift" => mods |= Modifiers::SHIFT,
            "super" | "meta" | "win" | "cmd" => mods |= Modifiers::META,
            other => {
                key_code = parse_code(other);
                if key_code.is_none() {
                    return Err(HotkeyError::Parse(spec.into()));
                }
            }
        }
    }

    let code = key_code.ok_or_else(|| HotkeyError::Parse(spec.into()))?;
    let mods_opt = (!mods.is_empty()).then_some(mods);
    Ok(HotKey::new(mods_opt, code))
}

fn parse_code(k: &str) -> Option<Code> {
    Some(match k {
        "a" => Code::KeyA,
        "b" => Code::KeyB,
        "c" => Code::KeyC,
        "d" => Code::KeyD,
        "e" => Code::KeyE,
        "f" => Code::KeyF,
        "g" => Code::KeyG,
        "h" => Code::KeyH,
        "i" => Code::KeyI,
        "j" => Code::KeyJ,
        "k" => Code::KeyK,
        "l" => Code::KeyL,
        "m" => Code::KeyM,
        "n" => Code::KeyN,
        "o" => Code::KeyO,
        "p" => Code::KeyP,
        "q" => Code::KeyQ,
        "r" => Code::KeyR,
        "s" => Code::KeyS,
        "t" => Code::KeyT,
        "u" => Code::KeyU,
        "v" => Code::KeyV,
        "w" => Code::KeyW,
        "x" => Code::KeyX,
        "y" => Code::KeyY,
        "z" => Code::KeyZ,
        "space" => Code::Space,
        "f1" => Code::F1,
        "f2" => Code::F2,
        "f3" => Code::F3,
        "f4" => Code::F4,
        "f5" => Code::F5,
        "f6" => Code::F6,
        "f7" => Code::F7,
        "f8" => Code::F8,
        "f9" => Code::F9,
        "f10" => Code::F10,
        "f11" => Code::F11,
        "f12" => Code::F12,
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_shortcut_strings() {
        assert!(parse_hotkey("Alt+Shift+R").is_ok());
        assert!(parse_hotkey("Ctrl+X").is_ok());
        assert!(parse_hotkey("Alt+Shift+").is_err());
    }
}

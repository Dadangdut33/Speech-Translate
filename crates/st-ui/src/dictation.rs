//! Explicitly armed, session-only delivery of finalized live speech.
use crate::{
    SpeechTranslateApp,
    fluent::*,
    platform::dictation as os,
    state::{AppState, UiEvent},
};
use gpui::{prelude::FluentBuilder, *};
use parking_lot::Mutex;
use st_core::Segment;
use std::sync::Arc;

#[derive(Clone)]
pub(crate) struct Dictation {
    pub open: bool,
    pub armed: bool,
    translated: bool,
    clipboard: bool,
    generation: u64,
    destination: Option<os::Target>,
    delivered: usize,
    error: Option<&'static str>,
}

impl Default for Dictation {
    fn default() -> Self {
        Self {
            open: false,
            armed: false,
            translated: false,
            clipboard: !os::supports_typing(),
            generation: 0,
            destination: None,
            delivered: 0,
            error: None,
        }
    }
}

impl Dictation {
    pub fn disarm(&mut self) {
        self.armed = false;
        self.destination = None;
        self.error = None;
        self.generation = self.generation.wrapping_add(1);
    }

    pub fn ticket(&self) -> Option<u64> {
        self.armed.then_some(self.generation)
    }

    pub fn summary(&self) -> String {
        format!(
            "{} {}",
            if self.clipboard { "Copy" } else { "Type" },
            if self.translated {
                "translation"
            } else {
                "transcript"
            }
        )
    }

    pub fn change(&mut self, action: &str) {
        let arm = action == "arm" && !self.armed;
        self.disarm();
        match action {
            "toggle" => self.open = !self.open,
            "source" => self.translated = false,
            "translated" => self.translated = true,
            "type" => self.clipboard = false,
            "copy" => self.clipboard = true,
            _ => {}
        }
        if arm {
            self.armed = true;
            self.delivered = 0;
        }
    }

    // Sample before recognition as well as at insertion. Slow ASR or network
    // translation must never silently retarget an utterance to a new window.
    pub async fn destination_at_start(&self) -> Option<Result<os::Target, &'static str>> {
        if !self.armed || self.clipboard {
            return None;
        }
        Some(
            tokio::task::spawn_blocking(os::foreground)
                .await
                .unwrap_or(Err("Unable to check the destination.")),
        )
    }

    pub fn text(
        &self,
        segments: &[Segment],
        native_translation: bool,
        translate: bool,
    ) -> Result<String, &'static str> {
        if self.translated && !translate {
            return Err("Turn translation on before dictating translations.");
        }
        if native_translation && !self.translated {
            return Err(
                "Whisper is translating directly. Choose Translation or turn translation off.",
            );
        }
        let mut parts = Vec::new();
        for seg in segments {
            let value = if self.translated && !native_translation {
                seg.translated_text
                    .as_deref()
                    .filter(|v| !v.trim().is_empty())
                    .ok_or("Translation unavailable. No text was sent.")?
            } else {
                &seg.text
            };
            // Avoid submitting forms, switching focus, or sending control characters.
            parts.extend(
                value
                    .split(|c: char| c.is_control() || c.is_whitespace())
                    .filter(|v| !v.is_empty()),
            );
        }
        Ok(parts.join(" "))
    }
}

pub(crate) async fn deliver(
    state: &Arc<Mutex<AppState>>,
    ticket: u64,
    initial: Option<Result<os::Target, &'static str>>,
    text: Result<String, &'static str>,
) {
    let st = state.clone();
    let _ = tokio::task::spawn_blocking(move || {
        let active =
            |s: &AppState| s.is_recording && !s.is_paused && s.dictation.ticket() == Some(ticket);
        let (clipboard, locked) = {
            let s = st.lock();
            if !active(&s) {
                return;
            }
            (s.dictation.clipboard, s.dictation.destination)
        };
        let result = text.and_then(|text| {
            if text.is_empty() {
                return Ok(None);
            }
            if clipboard {
                let _ = st.lock().ui_tx.send(UiEvent::CopyDictation(ticket, text));
                return Ok(None);
            }
            let target = initial.ok_or("No destination was selected.")??;
            if locked.is_some_and(|previous| previous != target) {
                return Err(
                    "Destination changed. Arm Dictate again to type into a different window.",
                );
            }
            if os::foreground()? != target {
                return Err("Focus changed while processing. No text was sent.");
            }
            if !active(&st.lock()) {
                return Ok(None);
            }
            os::write(target, &format!("{text} "))?;
            Ok(Some(target))
        });
        let mut s = st.lock();
        if !active(&s) {
            return;
        }
        match result {
            Ok(Some(target)) => {
                s.dictation.destination = Some(target);
                s.dictation.delivered += 1;
            }
            Ok(None) => return,
            Err(reason) => {
                s.dictation.disarm();
                s.dictation.error = Some(reason);
            }
        }
        s.notify_ui();
    })
    .await;
}

impl SpeechTranslateApp {
    pub(crate) fn copy_dictation(&self, ticket: u64, text: String, cx: &mut Context<Self>) {
        {
            let mut s = self.state.lock();
            if !s.is_recording
                || s.is_paused
                || s.dictation.ticket() != Some(ticket)
                || !s.dictation.clipboard
            {
                return;
            }
            s.dictation.delivered += 1;
        }
        cx.write_to_clipboard(ClipboardItem::new_string(text));
    }
}

pub(crate) fn power_button(t: FluentTheme, state: &Arc<Mutex<AppState>>) -> Stateful<Div> {
    let (mode, translate) = {
        let s = state.lock();
        (s.dictation.clone(), s.config.enable_translate)
    };
    let state = state.clone();
    let tip = if mode.armed {
        "Disable Dictate".to_owned()
    } else {
        format!("Enable Dictate · {}", mode.summary())
    };
    guarded_icon_btn(
        t,
        "dict-power",
        "keyboard",
        mode.armed,
        ActionGuard::check(
            mode.armed || !mode.translated || translate,
            tip,
            "Turn on translation or select transcript in Dictate options",
        ),
        move |_, _, _| {
            let mut s = state.lock();
            if s.dictation.armed || !s.dictation.translated || s.config.enable_translate {
                s.dictation.change("arm");
                s.dictation.open = s.dictation.armed;
                s.notify_ui();
            }
        },
    )
    .debug_selector(|| "dict-power".into())
}

pub(crate) fn panel(
    t: FluentTheme,
    mode: Dictation,
    recording: bool,
    translate: bool,
    cx: &mut Context<SpeechTranslateApp>,
) -> Div {
    let can_arm = !mode.translated || translate;
    let status = if let Some(error) = mode.error {
        error.into()
    } else if !can_arm {
        "Enable translation in the toolbar to dictate translated text.".to_owned()
    } else if !mode.armed {
        "Choose an output and arm Dictate for this recording.".to_owned()
    } else if !recording {
        "Start capture with Mic, Speaker or Both.".to_owned()
    } else if mode.clipboard {
        format!(
            "Copying each final result to the clipboard · {} copied",
            mode.delivered
        )
    } else if mode.destination.is_some() {
        format!(
            "Typing in the selected destination · {} results sent",
            mode.delivered
        )
    } else {
        "Click a text field in another app and start speaking. The first result locks the destination.".to_owned()
    };
    let option = |id: &'static str, label: &'static str, on: bool, available: bool| {
        guarded_btn(
            t,
            SharedString::from(format!("dict-{id}")),
            false,
            ActionGuard::check(
                available && !mode.armed,
                label,
                if !available {
                    "Typing requires a supported desktop. Use Copy here."
                } else {
                    "Disarm Dictate to change output"
                },
            ),
            cx.listener(move |a, _, _, cx| {
                a.state.lock().dictation.change(id);
                cx.notify();
            }),
        )
        .px(px(10.))
        .h(px(26.))
        .when(on, |el| {
            el.bg(t.accent.opacity(0.12))
                .border_1()
                .border_color(t.accent.opacity(0.6))
                .text_color(t.accent)
                .opacity(1.)
                .child(fluent_icon("check", 12., t.accent))
        })
        .child(label)
    };
    div()
        .rounded(px(7.))
        .bg(t.bg_card)
        .border_1()
        .border_color(if mode.armed {
            t.accent
        } else {
            t.border_subtle
        })
        .px(px(12.))
        .py(px(10.))
        .flex()
        .flex_col()
        .gap(px(7.))
        .text_xs()
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(8.))
                .flex_wrap()
                .child(fluent_icon("keyboard", 17., t.accent))
                .child(
                    div()
                        .font_weight(FontWeight::SEMIBOLD)
                        .mr(px(6.))
                        .child("Dictate"),
                )
                .child(option("source", "Transcript", !mode.translated, true))
                .child(option("translated", "Translation", mode.translated, true))
                .child(div().h(px(18.)).w(px(1.)).bg(t.border_control))
                .child(option(
                    "type",
                    "Type at cursor",
                    !mode.clipboard,
                    os::supports_typing(),
                ))
                .child(option("copy", "Copy", mode.clipboard, true))
                .child(div().flex_1())
                .child(
                    guarded_btn(
                        t,
                        "dict-arm",
                        !mode.armed,
                        ActionGuard::check(
                            can_arm || mode.armed,
                            "Toggle dictation for this session",
                            "Enable translation first",
                        ),
                        cx.listener(|a, _, _, cx| {
                            a.state.lock().dictation.change("arm");
                            cx.notify();
                        }),
                    )
                    .debug_selector(|| "dict-arm".into())
                    .child(if mode.armed { "Disarm" } else { "Arm Dictate" }),
                ),
        )
        .child(
            div()
                .flex()
                .gap(px(7.))
                .items_center()
                .child(div().size(px(6.)).rounded_full().bg(if mode.armed {
                    t.success
                } else {
                    t.text_muted
                }))
                .child(
                    div()
                        .flex_1()
                        .text_color(if mode.error.is_some() {
                            t.warning
                        } else {
                            t.text_secondary
                        })
                        .child(status),
                ),
        )
}

#[cfg(test)]
mod tests {
    use super::Dictation;
    use st_core::Segment;
    #[test]
    fn only_send_requested_text_without_control_keys() {
        let mut d = Dictation::default();
        let mut seg = Segment::new(0, 1000, "One\n\t二");
        let segment = std::slice::from_ref(&seg);
        assert_eq!(d.text(segment, false, false).unwrap(), "One 二");
        d.change("translated");
        assert!(d.text(segment, false, true).is_err());
        assert!(d.text(segment, false, false).is_err());
        assert_eq!(d.text(segment, true, true).unwrap(), "One 二");
        seg.translated_text = Some("Un deux".into());
        assert_eq!(d.text(&[seg], false, true).unwrap(), "Un deux");
    }
    #[gpui::test]
    fn dictate_controls_require_explicit_arming(cx: &mut gpui::TestAppContext) {
        let path = std::env::temp_dir().join(format!("st-dict-test-{}", uuid::Uuid::new_v4()));
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        let st = crate::AppState::init_in_dir(rt.handle().clone(), Some(path.clone()));
        let state = st.clone();
        st.lock().config.animations.enabled = false;
        let (_, view) =
            cx.add_window_view(|_, cx| crate::SpeechTranslateApp::new_headless(state, cx));
        for theme in [st_core::ThemeMode::Dark, st_core::ThemeMode::Light] {
            st.lock().config.theme = theme;
            view.refresh().unwrap();
            for (button, opened, armed) in [
                ("dict-power", true, true),
                ("dict-power", false, false),
                ("tb-dictate", true, false),
                ("dict-arm", true, true),
                ("tb-dictate", false, false),
            ] {
                let pos = view.debug_bounds(button).unwrap().center();
                view.simulate_click(pos, Default::default());
                view.refresh().unwrap();
                let s = st.lock();
                assert_eq!((s.dictation.open, s.dictation.armed), (opened, armed));
                assert!(!s.is_recording);
            }
        }
        let _ = std::fs::remove_dir_all(path);
    }

    #[test]
    fn disarm_invalidates_pending_output() {
        let mut d = Dictation::default();
        d.change("toggle");
        d.change("arm");
        let ticket = d.ticket().unwrap();
        d.change("toggle");
        assert!(d.ticket().is_none());
        d.change("toggle");
        d.change("arm");
        assert_ne!(d.ticket(), Some(ticket));
    }
}

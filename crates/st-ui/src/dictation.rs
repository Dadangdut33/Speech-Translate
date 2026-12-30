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

    pub(crate) fn wants_translation(&self) -> bool {
        self.translated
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
                s.set_notice(
                    crate::state::InfoSeverity::Warning,
                    format!("Dictate stopped. {reason}"),
                );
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

pub(crate) fn controls(t: FluentTheme, state: &Arc<Mutex<AppState>>, compact: bool) -> Div {
    use crate::dropdown_window::{
        DropdownPopupWindow, popup_anchor_below_click, trigger_bounds_tracker,
    };
    let (mode, translate) = {
        let s = state.lock();
        (s.dictation.clone(), s.config.enable_translate)
    };
    let st = state.clone();
    let open = move |ev: &ClickEvent, w: &mut Window, cx: &mut App| {
        let anchor = popup_anchor_below_click(w, ev.position(), 322.);
        DropdownPopupWindow::open_panel(st.clone(), anchor, 322., 272., panel, cx);
    };
    let state = state.clone();
    let summary = mode.summary();
    if compact {
        return div().flex_shrink_0().child(
            guarded_icon_btn(
                t,
                "qc-dictate",
                "keyboard",
                mode.armed,
                ActionGuard::ready(format!("Dictate · {summary}")),
                open,
            )
            .child(trigger_bounds_tracker())
            .debug_selector(|| "qc-dictate".into()),
        );
    }
    let active = mode.armed;
    let color = if active {
        t.accent_text
    } else {
        t.text_primary
    };
    div()
        .flex()
        .items_center()
        .flex_shrink_0()
        .rounded(px(6.))
        .overflow_hidden()
        .border_1()
        .border_color(if active { t.accent } else { t.border_control })
        .bg(if active { t.accent } else { t.bg_control })
        .child(
            guarded_btn(
                t,
                "dict-power",
                active,
                ActionGuard::check(
                    active || !mode.translated || translate,
                    if active {
                        format!("Disable Dictate · {summary}")
                    } else {
                        format!("Enable Dictate · {summary}")
                    },
                    "Enable translation or choose Transcript in Dictate options",
                ),
                move |_, _, cx| {
                    {
                        let mut s = state.lock();
                        if s.dictation.armed || !s.dictation.translated || s.config.enable_translate
                        {
                            s.dictation.change("arm");
                            s.notify_ui();
                        }
                    }
                    cx.refresh_windows();
                },
            )
            .debug_selector(|| "dict-power".into())
            .border_0()
            .rounded_none()
            .h(px(30.))
            .gap(px(6.))
            .px(px(8.))
            .child(fluent_icon("keyboard", 16., color))
            .child(if active { "Dictate on" } else { "Dictate" }),
        )
        .child(div().h(px(16.)).w(px(1.)).bg(color.opacity(0.25)))
        .child(
            guarded_icon_btn(
                t,
                "tb-dictate",
                "chevron-down",
                active,
                ActionGuard::ready("Dictate settings"),
                open,
            )
            .child(trigger_bounds_tracker())
            .debug_selector(|| "tb-dictate".into())
            .border_0()
            .rounded_none()
            .w(px(26.))
            .h(px(30.)),
        )
}

fn panel(
    t: FluentTheme,
    state: &Arc<Mutex<AppState>>,
    _cx: &mut Context<crate::dropdown_window::DropdownPopupWindow>,
) -> Div {
    let (mode, recording, translate) = {
        let s = state.lock();
        (
            s.dictation.clone(),
            s.is_recording,
            s.config.enable_translate,
        )
    };
    let can_arm = !mode.translated || translate;
    let status = if let Some(error) = mode.error {
        error.into()
    } else if !can_arm {
        "Enable translation in the toolbar to dictate translated text.".to_owned()
    } else if !mode.armed {
        "Turn on Dictate to send each completed phrase during this recording.".to_owned()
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
    let action = |id: &'static str| {
        let st = state.clone();
        move |_: &ClickEvent, _: &mut Window, cx: &mut App| {
            {
                let mut s = st.lock();
                if id == "arm" {
                    if !s.dictation.armed && s.dictation.translated && !s.config.enable_translate {
                        return;
                    }
                } else if s.dictation.armed {
                    return;
                }
                s.dictation.change(id);
                s.notify_ui();
            }
            cx.refresh_windows();
        }
    };
    let option =
        |id: &'static str, label: &'static str, icon: &'static str, on: bool, available: bool| {
            let enabled = available && !mode.armed;
            guarded_btn(
                t,
                SharedString::from(format!("dict-{id}")),
                false,
                ActionGuard::check(
                    enabled,
                    label,
                    if !available {
                        "Typing is unavailable on this desktop"
                    } else {
                        "Turn off Dictate to change this setting"
                    },
                ),
                action(id),
            )
            .debug_selector(move || format!("dict-{id}"))
            .flex_1()
            .h(px(32.))
            .gap(px(6.))
            .px(px(6.))
            .when(on, |el| {
                el.bg(t.accent.opacity(0.12))
                    .border_color(t.accent)
                    .text_color(t.accent)
                    .opacity(1.)
            })
            .child(fluent_icon(
                icon,
                14.,
                if on { t.accent } else { t.text_secondary },
            ))
            .child(label)
        };
    let pair = || div().flex().items_center().gap(px(6.)).w_full();
    let label = |name: &'static str| div().text_xs().text_color(t.text_secondary).child(name);
    div()
        .flex()
        .flex_col()
        .p(px(14.))
        .gap(px(8.))
        .text_xs()
        .text_color(t.text_primary)
        .child(
            pair()
                .child(fluent_icon("keyboard", 17., t.accent))
                .child(
                    div()
                        .flex_1()
                        .text_sm()
                        .font_weight(FontWeight::SEMIBOLD)
                        .child("Dictate"),
                )
                .child(
                    guarded_btn(
                        t,
                        "dict-arm",
                        false,
                        ActionGuard::check(
                            can_arm || mode.armed,
                            "Toggle Dictate",
                            "Enable translation first",
                        ),
                        action("arm"),
                    )
                    .debug_selector(|| "dict-arm".into())
                    .border_0()
                    .h(px(28.))
                    .px(px(5.))
                    .gap(px(6.))
                    .child(fluent_switch(t, mode.armed)),
                ),
        )
        .child(div().h(px(1.)).bg(t.border_subtle))
        .child(label("Use final text from"))
        .child(
            pair()
                .child(option(
                    "source",
                    "Transcript",
                    "mic",
                    !mode.translated,
                    true,
                ))
                .child(option(
                    "translated",
                    "Translation",
                    "translate",
                    mode.translated,
                    true,
                )),
        )
        .child(label("Send to"))
        .child(
            pair()
                .child(option(
                    "type",
                    "Active field",
                    "keyboard",
                    !mode.clipboard,
                    os::supports_typing(),
                ))
                .child(option("copy", "Clipboard", "copy", mode.clipboard, true)),
        )
        .child(
            div()
                .text_color(if mode.error.is_some() || !can_arm {
                    t.warning
                } else {
                    t.text_secondary
                })
                .line_height(px(16.))
                .child(status),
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
            for armed in [true, false] {
                let pos = view.debug_bounds("dict-power").unwrap().center();
                view.simulate_click(pos, Default::default());
                view.refresh().unwrap();
                let s = st.lock();
                assert_eq!(s.dictation.armed, armed);
                assert!(!s.is_recording);
            }
            let pos = view.debug_bounds("tb-dictate").unwrap().center();
            view.simulate_click(pos, Default::default());
            view.run_until_parked();
            let popup = st.lock().dropdown_popup_win.unwrap();
            let mut panel = gpui::VisualTestContext::from_window(popup, view);
            panel.refresh().unwrap();
            for id in ["dict-copy", "dict-arm", "dict-arm"] {
                let pos = panel.debug_bounds(id).unwrap().center();
                panel.simulate_click(pos, Default::default());
                panel.refresh().unwrap();
            }
            assert!(!st.lock().dictation.armed);
            assert!(st.lock().dictation.clipboard);
            panel.simulate_keystrokes("escape");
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

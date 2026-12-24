use super::*;
use crate::state::EditorSource;

#[derive(Clone)]
pub(super) enum Confirm {
    Save,
    Reprocess,
    Home,
    Close,
    Quit,
    Switch(EditorSource),
    Remove(Lane),
    Saving,
}

impl SubtitleEditorWindow {
    pub(super) fn prompt(&mut self, action: Confirm, cx: &mut Context<Self>) {
        if self.confirm.is_some() {
            return;
        }
        {
            let mut s = self.state.lock();
            let ed = &mut s.editor;
            ed.clock = None;
            ed.player.pause();
            if matches!(action, Confirm::Home) && !ed.dirty() {
                ed.home = true;
                self.panel = Panel::Edit;
                drop(s);
                cx.notify();
                return;
            }
        }
        self.confirm = Some(action);
        cx.notify();
    }

    pub(super) fn poll_prompts(&mut self, cx: &mut Context<Self>) {
        if self.confirm.is_some() {
            return;
        }
        let action = {
            let mut s = self.state.lock();
            if std::mem::take(&mut s.editor.quit_requested) {
                Some(Confirm::Quit)
            } else if std::mem::take(&mut s.editor.close_requested) {
                Some(Confirm::Close)
            } else {
                s.editor.pending_open.take().map(Confirm::Switch)
            }
        };
        if let Some(action) = action {
            self.prompt(action, cx);
        }
    }

    fn finish(&mut self, action: Confirm, w: &mut Window, cx: &mut Context<Self>) {
        self.confirm = None;
        match action {
            Confirm::Quit => {
                let _ = self.state.lock().ui_tx.send(crate::state::UiEvent::QuitApp);
            }
            Confirm::Close => {
                w.remove_window();
                return;
            }
            Confirm::Home => {
                self.state.lock().editor.home = true;
                self.panel = Panel::Edit;
            }
            Confirm::Reprocess => {
                let mut s = self.state.lock();
                if let Some(pid) = s.active_editor_project_id.clone() {
                    s.reprocess_project = Some(pid);
                    s.media_hub_tab = crate::state::MediaHubTab::LibraryHub;
                    let _ = s.ui_tx.send(crate::state::UiEvent::ShowMainWindow);
                    s.notify_ui();
                } else {
                    s.editor.message = "Attach media and save project before reprocessing.".into();
                }
            }
            Confirm::Switch(source) => {
                self.panel = Panel::Edit;
                self.lane = Lane::Subtitle;
                let st = self.state.clone();
                std::thread::spawn(move || {
                    let loaded = match source {
                        EditorSource::Hub(id) => {
                            AppState::open_media_project_in_editor(st.clone(), id)
                        }
                        EditorSource::History(id) => {
                            st.lock().load_history_session_into_editor(&id)
                        }
                    };
                    if !loaded {
                        let mut s = st.lock();
                        s.editor.message = "Could not open the selected project.".into();
                        s.editor.changed();
                    }
                });
            }
            Confirm::Remove(lane) => {
                tracks::edit_track(&mut self.state.lock().editor, lane, "remove");
                self.lane = Lane::Subtitle;
                self.refresh_inputs(cx);
            }
            _ => {}
        }
        w.focus(&self.focus, cx);
        cx.notify();
    }

    fn discard(&mut self, action: Confirm, w: &mut Window, cx: &mut Context<Self>) {
        let reload = {
            let mut s = self.state.lock();
            let ed = &mut s.editor;
            let mut reload = None;
            ed.audio_request = None;
            if let Some(saved) = ed.checkpoint.take() {
                if saved.media_path != ed.transcript.media_path {
                    ed.audio_loaded = false;
                    ed.video_duration_ms = 0;
                    ed.duration_ms = saved.timeline_end().saturating_add(1000);
                    ed.streams.clear();
                    ed.media_filename = None;
                    ed.waveform_peaks.clear();
                    ed.player = Default::default();
                    reload = saved.media_path.clone();
                }
                ed.transcript = saved;
                ed.selected_index = None;
                ed.undo_stack.clear();
                ed.redo_stack.clear();
                ed.message.clear();
                ed.changed();
            }
            reload
        };
        if !matches!(action, Confirm::Switch(_))
            && let Some(path) = reload
        {
            AppState::attach_audio(self.state.clone(), path.into(), 0);
        }
        self.finish(action, w, cx);
    }

    pub(super) fn accept(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let Some(action) = self.confirm.clone() else {
            return;
        };
        match action {
            Confirm::Saving => return,
            Confirm::Remove(_) => {
                self.finish(action, w, cx);
                return;
            }
            _ => {}
        }
        let state = self.state.clone();
        let snapshot = {
            let mut s = state.lock();
            s.editor.saving = true;
            s.editor.transcript.clone()
        };
        self.confirm = Some(Confirm::Saving);
        cx.notify();
        cx.spawn_in(w, async move |weak, cx| {
            let (snapshot, result) = cx
                .background_executor()
                .spawn(async move {
                    let result = AppState::save_editor_snapshot(&state, &snapshot);
                    (snapshot, result)
                })
                .await;
            let _ = weak.update_in(cx, |a, w, cx| {
                let saved = {
                    let mut s = a.state.lock();
                    let ed = &mut s.editor;
                    ed.saving = false;
                    let unchanged = ed.transcript == snapshot;
                    let ok = result.is_ok() && unchanged;
                    ed.message = match result {
                        Ok(()) => {
                            ed.checkpoint = (!unchanged).then_some(snapshot);
                            if unchanged {
                                "Saved to Hub".into()
                            } else {
                                "Saved. Newer edits are still unsaved.".into()
                            }
                        }
                        Err(err) => format!("Save failed. {err}"),
                    };
                    ed.changed();
                    ok
                };
                a.finish(if saved { action } else { Confirm::Save }, w, cx);
            });
        })
        .detach();
    }

    pub(super) fn confirm_sheet(
        &self,
        t: FluentTheme,
        action: Confirm,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let (heading, body, primary) = match action {
            Confirm::Save => (
                "Save changes?",
                "Save all subtitle tracks, timing and cue styles to this project.",
                "Save",
            ),
            Confirm::Reprocess => (
                "Save and Reprocess?",
                "Save current cues and lock states to Hub, then open Batch Reprocess options for this media file.",
                "Save & Reprocess",
            ),
            Confirm::Home => (
                "Return to editor home?",
                "Save your changes to Hub before leaving this project?",
                "Save and return",
            ),
            Confirm::Switch(_) => (
                "Open another project?",
                "Save your changes to Hub before switching projects?",
                "Save and switch",
            ),
            Confirm::Quit => (
                "Quit Speech Translate?",
                "Save your subtitle edits to Hub before quitting?",
                "Save and quit",
            ),
            Confirm::Close => (
                "Close Subtitle Editor?",
                "Save your changes to Hub before closing?",
                "Save and close",
            ),
            Confirm::Remove(_) => (
                "Remove subtitle track?",
                "This removes all cues on the track and its linked translations.",
                "Remove",
            ),
            Confirm::Saving => (
                "Saving to Hub…",
                "Writing the project and updating the library.",
                "",
            ),
        };
        let discard = matches!(
            action,
            Confirm::Quit | Confirm::Close | Confirm::Switch(_) | Confirm::Home
        );
        div()
            .id("editor-confirm")
            .absolute()
            .inset_0()
            .occlude()
            .flex()
            .items_center()
            .justify_center()
            .bg(rgba(0x00000085))
            .child(
                div()
                    .w(px(470.))
                    .max_w_full()
                    .rounded(px(9.))
                    .bg(t.bg_popup)
                    .border_1()
                    .border_color(t.border_control)
                    .shadow_lg()
                    .overflow_hidden()
                    .child(
                        div()
                            .p(px(24.))
                            .flex()
                            .flex_col()
                            .gap(px(10.))
                            .child(
                                div()
                                    .text_lg()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child(heading),
                            )
                            .child(div().text_sm().text_color(t.text_secondary).child(body)),
                    )
                    .when(!primary.is_empty(), |d| {
                        d.child(
                            div()
                                .flex()
                                .items_center()
                                .justify_end()
                                .gap(px(8.))
                                .p(px(16.))
                                .bg(t.bg_card)
                                .border_t_1()
                                .border_color(t.border_subtle)
                                .when(discard, |d| {
                                    d.child(
                                        fluent_btn(t, false)
                                            .id("discard")
                                            .text_color(t.danger)
                                            .child("Discard")
                                            .on_click(cx.listener(move |a, _, w, cx| {
                                                a.discard(action.clone(), w, cx)
                                            })),
                                    )
                                })
                                .child(
                                    fluent_btn(t, false)
                                        .id("cancel-confirm")
                                        .child("Cancel")
                                        .on_click(cx.listener(|a, _, w, cx| {
                                            a.confirm = None;
                                            w.focus(&a.focus, cx);
                                            cx.notify();
                                        })),
                                )
                                .child(
                                    fluent_btn(t, true)
                                        .id("accept-confirm")
                                        .child(primary)
                                        .on_click(cx.listener(|a, _, w, cx| a.accept(w, cx))),
                                ),
                        )
                    }),
            )
    }
}

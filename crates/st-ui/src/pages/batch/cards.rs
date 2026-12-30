//! The queue preserves file identity, tasks and destination while the status changes.
use super::*;
use std::path::Path;

pub(super) struct QueueCard<'a> {
    pub idx: usize,
    pub title: String,
    pub path: PathBuf,
    pub options: BatchOptions,
    pub default_dir: &'a Path,
    pub status: String,
    pub progress: f32,
    pub progress_detail: String,
    pub project_id: Option<String>,
    pub done: bool,
    pub in_place: bool,
    pub running: bool,
}

impl QueueCard<'_> {
    pub(super) fn render(
        self,
        app: &SpeechTranslateApp,
        t: FluentTheme,
        cx: &mut Context<SpeechTranslateApp>,
    ) -> Div {
        let idx = self.idx;
        let failed = self.status.starts_with("Error") || self.status.starts_with("Copy failed");
        let active = self.running
            && !self.done
            && !failed
            && !matches!(self.status.as_str(), "Cancelled" | "Queued" | "");
        let (color, label) = if failed {
            (t.danger, "Failed")
        } else if self.done {
            (t.success, self.status.as_str())
        } else if active {
            (t.accent, self.status.as_str())
        } else if self.status == "Cancelled" {
            (t.warning, "Cancelled")
        } else {
            (t.text_secondary, "Queued")
        };
        let status = div()
            .flex()
            .items_center()
            .gap(px(6.))
            .flex_shrink_0()
            .rounded_full()
            .px(px(9.))
            .py(px(3.))
            .bg(color.opacity(0.11))
            .text_color(color)
            .text_size(px(11.))
            .font_weight(FontWeight::SEMIBOLD)
            .when(self.done, |d| d.child(fluent_icon("check", 12., color)))
            .when(!self.done, |d| {
                d.child(div().rounded_full().size(px(6.)).bg(color))
            })
            .child(label.to_owned());
        let header = div()
            .flex()
            .items_center()
            .flex_wrap()
            .gap(px(8.))
            .child(with_fluent_tooltip(
                div()
                    .id(("batch-file", idx))
                    .flex_grow(1.)
                    .flex_basis(px(172.))
                    .min_w(px(0.))
                    .truncate()
                    .text_sm()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(t.text_primary)
                    .child(self.title.clone()),
                t,
                self.path.display().to_string(),
                false,
            ))
            .child(status);
        let body = div()
            .flex()
            .items_center()
            .gap(px(14.))
            .p(px(12.))
            .child(self.cover(app, t))
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.))
                    .flex()
                    .flex_col()
                    .gap(px(9.))
                    .child(header)
                    .child(self.tasks(t))
                    .child(self.profiles(app, t)),
            );
        let footer = div()
            .flex()
            .items_center()
            .flex_wrap()
            .gap(px(10.))
            .px(px(12.))
            .py(px(7.))
            .bg(t.bg_input)
            .border_t_1()
            .border_color(t.border_subtle)
            .child(self.outputs(t))
            .child(self.actions(t, cx));

        let show_progress = active || self.done || failed || self.progress > 0.0;
        let bar_frac = if self.done {
            1.0
        } else if active {
            self.progress.clamp(0.02, 1.0)
        } else {
            self.progress.clamp(0.0, 1.0)
        };
        let bar_pct = (if self.done {
            100.0
        } else {
            self.progress.clamp(0.0, 1.0) * 100.0
        })
        .round() as u32;
        let progress_caption = if !self.progress_detail.is_empty() && !self.done {
            self.progress_detail.clone()
        } else if self.done {
            "Saved to Hub & History".into()
        } else {
            label.to_owned()
        };

        div()
            .flex()
            .flex_col()
            .flex_shrink_0()
            .rounded(px(9.))
            .overflow_hidden()
            .border_1()
            .border_color(if active || failed {
                color.opacity(0.6)
            } else {
                t.border_subtle
            })
            .bg(t.bg_card)
            .debug_selector(move || format!("batch-card-{idx}"))
            .child(body)
            .when(show_progress, |d| {
                d.child(
                    div()
                        .debug_selector(move || format!("batch-card-progress-{idx}"))
                        .px(px(12.))
                        .pb(px(10.))
                        .flex()
                        .flex_col()
                        .gap(px(4.))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(8.))
                                .text_size(px(11.))
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w(px(0.))
                                        .truncate()
                                        .text_color(if failed {
                                            t.danger
                                        } else {
                                            t.text_secondary
                                        })
                                        .child(progress_caption),
                                )
                                .child(
                                    div()
                                        .flex_shrink_0()
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(color)
                                        .child(format!("{bar_pct}%")),
                                ),
                        )
                        .child(
                            div()
                                .w_full()
                                .h(px(5.))
                                .rounded_full()
                                .bg(t.bg_input)
                                .overflow_hidden()
                                .child(
                                    div()
                                        .h_full()
                                        .w(relative(bar_frac))
                                        .rounded_full()
                                        .bg(color),
                                ),
                        ),
                )
            })
            .when(failed, |d| {
                d.child(
                    div()
                        .flex()
                        .gap(px(7.))
                        .px(px(12.))
                        .pb(px(10.))
                        .text_color(t.danger)
                        .child(fluent_icon("info", 14., t.danger))
                        .child(div().flex_1().min_w(px(0.)).child(self.status)),
                )
            })
            .child(footer)
    }

    fn cover(&self, app: &SpeechTranslateApp, t: FluentTheme) -> Div {
        let image = app.thumbnails.get(self.path.clone(), &app.state);
        let ext = self
            .path
            .extension()
            .and_then(|s| s.to_str())
            .filter(|s| s.len() <= 8);
        media_preview(t, image, false)
            .relative()
            .w(px(144.))
            .h(px(81.))
            .bg(t.accent.opacity(0.08))
            .when_some(ext, |d, ext| {
                d.child(
                    badge(rgba(0x000000c0), rgb(0xffffff), ext.to_uppercase())
                        .absolute()
                        .left(px(6.))
                        .bottom(px(6.))
                        .rounded(px(4.)),
                )
            })
    }

    fn tasks(&self, t: FluentTheme) -> Div {
        let o = &self.options;
        let language = if o.translate {
            format!("{} → {}", o.language, o.target)
        } else {
            o.language.clone()
        };
        let mut tasks: Vec<String> = vec![if o.translate {
            "Transcribe + translate".into()
        } else {
            "Transcribe".into()
        }];
        if o.diarize {
            tasks.push(format!(
                "Speakers · {} · max {} ({:.2})",
                o.diarization.method.short_label(),
                o.diarization.max_speakers,
                o.diarization.similarity_threshold
            ));
        }
        if o.vad {
            tasks.push("VAD".into());
        }
        if o.align {
            tasks.push("Word timing".into());
        }
        let mut detail = tasks.join("  ·  ");
        if o.max_words_per_line > 0 {
            detail.push_str(&format!("  ·  {} words/line", o.max_words_per_line));
        }
        div()
            .flex()
            .items_center()
            .gap(px(8.))
            .flex_wrap()
            .text_color(t.text_secondary)
            .child(
                badge(t.accent.opacity(0.12), t.accent, language.to_uppercase())
                    .text_size(px(11.))
                    .rounded(px(5.)),
            )
            .child(detail)
            .when(self.in_place, |d| {
                d.child(badge(
                    t.bg_control,
                    t.text_secondary,
                    "In-place · keeps locks",
                ))
            })
    }

    fn profiles(&self, app: &SpeechTranslateApp, t: FluentTheme) -> Div {
        let o = &self.options;
        let (asr, tl) = {
            let s = app.state.lock();
            let asr = s
                .profiles
                .asr_profiles
                .iter()
                .find(|p| p.id == o.asr_profile)
                .map(|p| p.dropdown_label())
                .unwrap_or_else(|| "Missing profile".into());
            let tl = o.translate.then(|| {
                let (_, p) = s.resolve_translator_by_id(&o.translator_profile);
                if p.id == o.translator_profile {
                    p.dropdown_label()
                } else {
                    "Missing method".into()
                }
            });
            (asr, tl)
        };
        let engine = |icon: &'static str, name: String| {
            with_fluent_tooltip(
                div()
                    .id((icon, self.idx))
                    .flex()
                    .min_w(px(0.))
                    .items_center()
                    .gap(px(6.))
                    .child(fluent_icon(icon, 14., t.text_secondary))
                    .child(div().min_w(px(0.)).truncate().child(name.clone())),
                t,
                name,
                false,
            )
        };
        div()
            .flex()
            .items_center()
            .gap(px(14.))
            .text_color(t.text_secondary)
            .child(engine("waveform", asr))
            .when_some(tl, |d, name| d.child(engine("translate", name)))
    }

    fn outputs(&self, t: FluentTheme) -> Div {
        let o = &self.options;
        let output = div()
            .flex_grow(1.)
            .flex_basis(px(280.))
            .min_w(px(0.))
            .flex()
            .items_center()
            .gap(px(8.))
            .text_color(t.text_secondary);
        if o.formats.is_empty() {
            return output
                .child(fluent_icon("library", 14., t.text_secondary))
                .child("Hub only");
        }
        let dir = o
            .output
            .as_deref()
            .unwrap_or(self.default_dir)
            .display()
            .to_string();
        output
            .flex_wrap()
            .child(with_fluent_tooltip(
                div()
                    .id(("batch-dir", self.idx))
                    .flex()
                    .flex_grow(1.)
                    .flex_basis(px(140.))
                    .min_w(px(0.))
                    .items_center()
                    .gap(px(7.))
                    .child(fluent_icon("folder", 14., t.text_secondary))
                    .child(div().min_w(px(0.)).truncate().child(dir.clone())),
                t,
                dir,
                false,
            ))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap(px(4.))
                    .children(o.formats.iter().map(|f| {
                        badge(t.bg_card, t.text_secondary, f.extension().to_uppercase())
                            .rounded(px(4.))
                            .border_1()
                            .border_color(t.border_subtle)
                            .px(px(5.))
                    })),
            )
    }

    fn actions(&self, t: FluentTheme, cx: &mut Context<SpeechTranslateApp>) -> Div {
        let idx = self.idx;
        let pid = self.project_id.clone();
        let path = self.path.clone();
        div()
            .flex()
            .items_center()
            .gap(px(6.))
            .flex_shrink_0()
            .when(self.done, |d| {
                d.child(
                    fluent_btn(t, false)
                        .id(("result", idx))
                        .child(fluent_icon("editor", 13., t.text_primary))
                        .child("Open")
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if let Some(id) = pid.clone() {
                                open_project(this.state.clone(), id, cx);
                            }
                        })),
                )
            })
            .when(!self.running && !self.done, |d| {
                d.child(
                    fluent_btn(t, false)
                        .id(("options", idx))
                        .child(fluent_icon("sliders", 13., t.text_primary))
                        .child("Options")
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.review =
                                Some(make_review(this, path.clone(), true, Some(idx), cx));
                            cx.notify();
                        })),
                )
            })
            .when(!self.running, |d| {
                d.child(guarded_icon_btn(
                    t,
                    ("dequeue", idx),
                    "trash",
                    false,
                    ActionGuard::ready("Remove from queue"),
                    cx.listener(move |this, _, _, cx| {
                        this.state.lock().batch_queue.remove(idx);
                        cx.notify();
                    }),
                ))
            })
    }
}

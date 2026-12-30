//! Compact Hub project cards (List & Grid), styled tag pills, status badges, and rich hoverable
//! details popup (`ProjectHoverCard`).
use super::hub::{confirm_edit, project_menu};
use super::*;

pub(crate) fn status_pill(t: FluentTheme, status: MediaProjectStatus, missing: bool) -> Div {
    let (bg, fg, label) = if missing {
        (rgba(0xf59e0b22), t.warning, "Missing file")
    } else {
        match status {
            MediaProjectStatus::Completed => (t.success_bg, t.success, status.label()),
            MediaProjectStatus::InProgress => (t.accent.opacity(0.15), t.accent, status.label()),
            MediaProjectStatus::Unreviewed => (t.bg_control, t.text_secondary, status.label()),
            MediaProjectStatus::Archived => (t.bg_input, t.text_muted, status.label()),
        }
    };
    div()
        .flex()
        .items_center()
        .gap(px(5.0))
        .flex_shrink_0()
        .rounded_full()
        .px(px(8.0))
        .py(px(2.0))
        .bg(bg)
        .border_1()
        .border_color(fg.opacity(0.28))
        .child(div().size(px(5.5)).rounded_full().bg(fg))
        .child(
            div()
                .text_size(px(10.5))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(fg)
                .whitespace_nowrap()
                .child(label),
        )
}

pub(crate) fn language_pill(t: FluentTheme, p: &MediaProject) -> Div {
    let run = p.batch_run.as_ref();
    let src = run
        .and_then(|r| r.detected_language.as_deref())
        .filter(|v| !v.is_empty())
        .unwrap_or(&p.source_lang)
        .to_uppercase();
    let target = p
        .target_lang
        .as_deref()
        .or_else(|| run.and_then(|r| r.target.as_deref()))
        .filter(|v| !v.trim().is_empty())
        .map(str::to_uppercase);
    let (bg, border, fg, text) = match target {
        Some(dst) => (
            t.accent.opacity(0.14),
            t.accent.opacity(0.32),
            t.accent,
            format!("{src} → {dst}"),
        ),
        None => (t.bg_control, t.border_control, t.text_secondary, src),
    };
    div()
        .flex_shrink_0()
        .px(px(6.5))
        .py(px(1.5))
        .rounded(px(4.5))
        .bg(bg)
        .border_1()
        .border_color(border)
        .text_size(px(10.5))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(fg)
        .whitespace_nowrap()
        .child(text)
}

pub(crate) fn styled_tag_chip(t: FluentTheme, tag: &str) -> Div {
    div()
        .flex_shrink_0()
        .max_w(px(136.0))
        .px(px(7.5))
        .py(px(2.0))
        .rounded_full()
        .bg(t.bg_control)
        .border_1()
        .border_color(t.border_control)
        .flex()
        .items_center()
        .gap(px(3.0))
        .child(
            div()
                .text_size(px(10.0))
                .font_weight(FontWeight::BOLD)
                .text_color(t.accent.opacity(0.85))
                .child("#"),
        )
        .child(
            div()
                .min_w(px(0.0))
                .truncate()
                .text_size(px(10.5))
                .font_weight(FontWeight::MEDIUM)
                .text_color(t.text_primary)
                .whitespace_nowrap()
                .child(tag.to_owned()),
        )
}

fn short_model_label(p: &MediaProject) -> String {
    let run = p.batch_run.as_ref();
    let model = run
        .map(|r| r.model.as_str())
        .filter(|id| !id.is_empty())
        .or_else(|| (!p.asr_engine.is_empty()).then_some(p.asr_engine.as_str()))
        .or_else(|| run.map(|r| r.asr_profile.as_str()))
        .unwrap_or_default();
    match model {
        "" | "Imported" if p.cue_count == 0 => "Media only".into(),
        "" | "Imported" => "Imported".into(),
        "Editor" => "Editor".into(),
        other => other.to_owned(),
    }
}

fn detailed_date(iso: &str) -> String {
    chrono::DateTime::parse_from_rfc3339(iso)
        .ok()
        .map(|d| {
            d.with_timezone(&chrono::Local)
                .format("%d %b %Y, %H:%M")
                .to_string()
        })
        .unwrap_or_default()
}

/// Rich floating hover popup displaying full processing pipeline, exports, speakers, and tags
/// without bloating the Hub project card itself.
pub(crate) struct ProjectHoverCard {
    project: MediaProject,
    theme: FluentTheme,
}

impl ProjectHoverCard {
    pub(crate) fn view(project: MediaProject, theme: FluentTheme, cx: &mut App) -> AnyView {
        cx.new(|_| Self { project, theme }).into()
    }
}

impl Render for ProjectHoverCard {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = self.theme;
        let p = &self.project;
        let run = p.batch_run.as_ref();
        let missing = p.has_missing_files();

        let source = run
            .and_then(|r| r.detected_language.as_deref())
            .filter(|v| !v.is_empty())
            .unwrap_or(&p.source_lang)
            .to_uppercase();
        let target = p
            .target_lang
            .as_deref()
            .or_else(|| run.and_then(|r| r.target.as_deref()))
            .filter(|v| !v.trim().is_empty());

        let mut quick_stats = vec![p.file_ext_badge()];
        if p.duration_ms > 0 {
            quick_stats.push(fmt_duration_mmss(p.duration_ms));
        }
        quick_stats.push(format!(
            "{} {}",
            p.cue_count,
            if p.cue_count == 1 { "cue" } else { "cues" }
        ));
        if let Some(r) = run.filter(|r| r.size_bytes > 0) {
            quick_stats.push(format!("{:.1} MB", r.size_bytes as f64 / 1_000_000.0));
        }
        if p.speaker_count > 0 {
            quick_stats.push(format!(
                "{} {}",
                p.speaker_count,
                if p.speaker_count == 1 {
                    "speaker"
                } else {
                    "speakers"
                }
            ));
        }

        let model_desc = {
            let m = short_model_label(p);
            if let Some(acc) = run
                .map(|r| r.accelerator.as_str())
                .filter(|a| !a.is_empty())
            {
                format!("{source} · {m} ({acc})")
            } else {
                format!("{source} · {m}")
            }
        };
        let tl_desc = if let Some(dst) = target {
            let method = p
                .translator
                .as_deref()
                .or_else(|| run.and_then(|r| r.translator_profile.as_deref()))
                .unwrap_or("Translation");
            format!("{source} → {} · {method}", dst.to_uppercase())
        } else if run.is_some() {
            "Transcription only".into()
        } else {
            "—".into()
        };

        let mut feature_chips = Vec::new();
        if let Some(r) = run {
            if r.vad {
                feature_chips.push("VAD".to_string());
            }
            if r.align {
                feature_chips.push("Word timing".to_string());
            }
            if r.diarize || p.diarized {
                let mut label = match r.diarization_method {
                    Some(m) => format!("Diarization · {}", m.short_label()),
                    None => "Diarization".to_string(),
                };
                if let Some(max_sp) = r.diarization_max_speakers {
                    label.push_str(&format!(" · max {max_sp}"));
                }
                feature_chips.push(label);
            }
            if r.max_words_per_line > 0 {
                feature_chips.push(format!("{} words/line", r.max_words_per_line));
            }
        }

        let processed_desc = run.and_then(|r| {
            let mut parts = Vec::new();
            if let Ok(dt) = chrono::DateTime::parse_from_rfc3339(&r.finished_at) {
                parts.push(
                    dt.with_timezone(&chrono::Local)
                        .format("%d %b %Y, %H:%M")
                        .to_string(),
                );
            }
            if r.elapsed_ms > 0 {
                parts.push(format!("{:.1}s", r.elapsed_ms as f64 / 1000.0));
            }
            if r.chunks > 0 {
                parts.push(format!("{} chunks", r.chunks));
            }
            (!parts.is_empty()).then(|| parts.join(" · "))
        });

        let export_exts: Vec<String> = p
            .exported_paths
            .iter()
            .filter_map(|path| std::path::Path::new(path).extension()?.to_str())
            .map(str::to_uppercase)
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect();

        let media_filename = p
            .media_path
            .as_deref()
            .and_then(|mp| std::path::Path::new(mp).file_name())
            .map(|n| n.to_string_lossy().into_owned());

        let kv_row = |label: &'static str, value: String, accent_value: bool| {
            div()
                .flex()
                .items_start()
                .gap(px(10.0))
                .child(
                    div()
                        .w(px(74.0))
                        .flex_shrink_0()
                        .text_size(px(11.0))
                        .text_color(t.text_muted)
                        .child(label),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.0))
                        .text_size(px(11.5))
                        .font_weight(if accent_value {
                            FontWeight::MEDIUM
                        } else {
                            FontWeight::NORMAL
                        })
                        .text_color(if accent_value {
                            t.accent
                        } else {
                            t.text_primary
                        })
                        .whitespace_normal()
                        .child(value),
                )
        };

        div()
            .w(px(352.0))
            .font_family(crate::fluent::interface_font(cx))
            .p(px(13.0))
            .rounded(px(9.0))
            .bg(t.bg_popup)
            .border_1()
            .border_color(t.border_control)
            .shadow_lg()
            .flex()
            .flex_col()
            .gap(px(9.0))
            .child(
                div()
                    .flex()
                    .items_start()
                    .justify_between()
                    .gap(px(8.0))
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(0.0))
                            .flex()
                            .flex_col()
                            .gap(px(2.0))
                            .child(
                                div()
                                    .text_size(px(13.0))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(t.text_primary)
                                    .whitespace_normal()
                                    .child(p.title.clone()),
                            )
                            .when_some(media_filename, |d, fname| {
                                d.child(
                                    div()
                                        .text_size(px(10.5))
                                        .text_color(t.text_muted)
                                        .truncate()
                                        .child(fname),
                                )
                            }),
                    )
                    .child(status_pill(t, p.status, missing)),
            )
            .child(
                div()
                    .px(px(9.0))
                    .py(px(6.0))
                    .rounded(px(6.0))
                    .bg(t.bg_input)
                    .border_1()
                    .border_color(t.border_subtle)
                    .text_size(px(11.0))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(t.text_secondary)
                    .child(quick_stats.join("  ·  ")),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(5.0))
                    .child(kv_row("Speech", model_desc, false))
                    .child(kv_row("Translation", tl_desc, target.is_some()))
                    .when(!feature_chips.is_empty(), |d| {
                        d.child(
                            div()
                                .flex()
                                .items_start()
                                .gap(px(10.0))
                                .child(
                                    div()
                                        .w(px(74.0))
                                        .flex_shrink_0()
                                        .text_size(px(11.0))
                                        .text_color(t.text_muted)
                                        .child("Pipeline"),
                                )
                                .child(div().flex_1().flex().flex_wrap().gap(px(4.0)).children(
                                    feature_chips.into_iter().map(|chip| {
                                        div()
                                            .px(px(6.0))
                                            .py(px(1.5))
                                            .rounded(px(4.0))
                                            .bg(t.bg_control)
                                            .text_size(px(10.5))
                                            .text_color(t.text_secondary)
                                            .child(chip)
                                    }),
                                )),
                        )
                    })
                    .when_some(processed_desc, |d, proc| {
                        d.child(kv_row("Processed", proc, false))
                    })
                    .when(run.is_some() || !export_exts.is_empty(), |d| {
                        d.child(
                            div()
                                .flex()
                                .items_start()
                                .gap(px(10.0))
                                .child(
                                    div()
                                        .w(px(74.0))
                                        .flex_shrink_0()
                                        .text_size(px(11.0))
                                        .text_color(t.text_muted)
                                        .child("Exports"),
                                )
                                .child(
                                    div()
                                        .flex_1()
                                        .flex()
                                        .flex_wrap()
                                        .gap(px(4.0))
                                        .when(export_exts.is_empty(), |e| {
                                            e.child(
                                                div()
                                                    .text_size(px(11.0))
                                                    .text_color(t.text_muted)
                                                    .child("Hub only"),
                                            )
                                        })
                                        .children(export_exts.into_iter().map(|ext| {
                                            div()
                                                .px(px(5.5))
                                                .py(px(1.0))
                                                .rounded(px(4.0))
                                                .bg(t.bg_card)
                                                .border_1()
                                                .border_color(t.border_subtle)
                                                .text_size(px(10.0))
                                                .font_weight(FontWeight::SEMIBOLD)
                                                .text_color(t.text_secondary)
                                                .child(ext)
                                        })),
                                ),
                        )
                    }),
            )
            .when(!p.tags.is_empty(), |d| {
                d.child(
                    div()
                        .pt(px(2.0))
                        .flex()
                        .flex_wrap()
                        .gap(px(5.0))
                        .children(p.tags.iter().map(|tg| styled_tag_chip(t, tg))),
                )
            })
            .child(
                div()
                    .pt(px(6.0))
                    .border_t_1()
                    .border_color(t.border_subtle)
                    .text_size(px(10.5))
                    .text_color(t.text_muted)
                    .child("Click info icon to edit details  ·  Right-click for more actions"),
            )
    }
}

/// Keep the recorded processing details independent of today's Live profiles.
pub(crate) fn project_facts(p: &MediaProject) -> Vec<(&'static str, String)> {
    let run = p.batch_run.as_ref();
    let source = run
        .and_then(|r| r.detected_language.as_deref())
        .filter(|v| !v.is_empty())
        .unwrap_or(&p.source_lang)
        .to_uppercase();
    let mut summary = vec![p.file_ext_badge()];
    if p.duration_ms > 0 {
        summary.push(fmt_duration_mmss(p.duration_ms));
    }
    summary.push(format!(
        "{} {}",
        p.cue_count,
        if p.cue_count == 1 { "cue" } else { "cues" }
    ));
    if let Some(r) = run.filter(|r| r.size_bytes > 0) {
        summary.push(format!("{:.1} MB", r.size_bytes as f64 / 1_000_000.));
    }
    let mut facts = vec![("info", summary.join(" · "))];
    let model = run
        .map(|r| r.model.as_str())
        .filter(|id| !id.is_empty())
        .or_else(|| (!p.asr_engine.is_empty()).then_some(p.asr_engine.as_str()))
        .or_else(|| run.map(|r| r.asr_profile.as_str()))
        .unwrap_or_default();
    let model = match model {
        "" | "Imported" if p.cue_count == 0 => "Media only".to_string(),
        "" | "Imported" => "Imported subtitles".to_string(),
        "Editor" => "Subtitle Editor".to_string(),
        _ => format!("ASR · {model}"),
    };
    facts.push(("waveform", format!("{source} · {model}")));
    if let Some(target) = p
        .target_lang
        .as_deref()
        .or_else(|| run.and_then(|r| r.target.as_deref()))
    {
        let method = p
            .translator
            .as_deref()
            .or_else(|| run.and_then(|r| r.translator_profile.as_deref()))
            .unwrap_or("Translation");
        facts.push((
            "translate",
            format!("{source} → {} · {method}", target.to_uppercase()),
        ));
    } else if run.is_some() {
        facts.push(("translate", "Transcription only".into()));
    }
    let mut features = vec![];
    if p.speaker_count > 0 {
        features.push(format!(
            "{} {}",
            p.speaker_count,
            if p.speaker_count == 1 {
                "speaker"
            } else {
                "speakers"
            }
        ));
    }
    if let Some(r) = run {
        if r.vad {
            features.push("VAD".into());
        }
        if r.align {
            features.push("Word timing".into());
        }
        if r.max_words_per_line > 0 {
            features.push(format!("{} words/line", r.max_words_per_line));
        }
    }
    if !features.is_empty() {
        facts.push(("sliders", features.join(" · ")));
    }
    if let Some(r) = run {
        let mut processing = vec![];
        if let Ok(dt) = chrono::DateTime::parse_from_rfc3339(&r.finished_at) {
            processing.push(
                dt.with_timezone(&chrono::Local)
                    .format("%d %b %Y %H:%M")
                    .to_string(),
            );
        }
        if !r.accelerator.is_empty() {
            processing.push(r.accelerator.clone());
        }
        if r.elapsed_ms > 0 {
            processing.push(format!("{:.1}s", r.elapsed_ms as f64 / 1000.));
        }
        if !processing.is_empty() {
            facts.push(("history", processing.join(" · ")));
        }
        let formats = p
            .exported_paths
            .iter()
            .filter_map(|path| std::path::Path::new(path).extension()?.to_str())
            .map(str::to_uppercase)
            .collect::<BTreeSet<_>>();
        facts.push((
            "export",
            if formats.is_empty() {
                "Hub only".into()
            } else {
                formats.into_iter().collect::<Vec<_>>().join(" · ")
            },
        ));
    }
    facts
}

pub(super) fn project_card(
    app: &SpeechTranslateApp,
    p: &MediaProject,
    grid: bool,
    t: FluentTheme,
    cx: &mut Context<SpeechTranslateApp>,
) -> Stateful<Div> {
    let cover = p
        .media_path
        .as_ref()
        .and_then(|path| app.thumbnails.get(path.into(), &app.state));
    let menu = p.clone();
    let more = p.clone();
    let hover_body = p.clone();
    let hover_info = p.clone();
    let id = p.id.clone();
    let fav = id.clone();
    let details_id = id.clone();
    let missing = p.has_missing_files();
    let compact = !grid && app.state.lock().main_win_bounds.2 < 1040.0;

    let ext_badge = p.file_ext_badge();
    let dur_text = (p.duration_ms > 0).then(|| fmt_duration_mmss(p.duration_ms));
    let cue_text = format!(
        "{} {}",
        p.cue_count,
        if p.cue_count == 1 { "cue" } else { "cues" }
    );
    let model_text = short_model_label(p);
    let translator_text = p
        .translator
        .as_deref()
        .or_else(|| {
            p.batch_run
                .as_ref()
                .and_then(|r| r.translator_profile.as_deref())
        })
        .filter(|v| !v.trim().is_empty());
    let size_text = p
        .batch_run
        .as_ref()
        .filter(|r| r.size_bytes > 0)
        .map(|r| format!("{:.1} MB", r.size_bytes as f64 / 1_000_000.0));
    let date_text = detailed_date(p.last_opened_at.as_deref().unwrap_or(&p.updated_at));

    let meta_summary = {
        let mut parts = vec![cue_text, model_text];
        if !grid {
            if let Some(tr) = translator_text {
                parts.push(tr.to_owned());
            }
            if let Some(sz) = size_text {
                parts.push(sz);
            }
        }
        parts.join(" · ")
    };

    let max_tags = if grid { 3 } else { 4 };
    let extra_tags = p.tags.len().saturating_sub(max_tags);
    let tags_row = (!p.tags.is_empty()).then(|| {
        let mut row = div()
            .flex()
            .items_center()
            .gap(px(5.0))
            .overflow_hidden()
            .children(p.tags.iter().take(max_tags).enumerate().map(|(ti, tg)| {
                let tag_filter = tg.clone();
                div()
                    .id(SharedString::from(format!("hub-card-tag-{}-{ti}", p.id)))
                    .cursor_pointer()
                    .rounded_full()
                    .hover(move |s| s.opacity(0.85))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        cx.stop_propagation();
                        let mut s = this.state.lock();
                        s.media_hub_filter = MediaHubFilter::Tag(tag_filter.clone());
                        s.media_hub_page = 0;
                        cx.notify();
                    }))
                    .child(styled_tag_chip(t, tg))
            }));
        if extra_tags > 0 {
            row = row.child(
                div()
                    .flex_shrink_0()
                    .px(px(6.0))
                    .py(px(2.0))
                    .rounded_full()
                    .bg(t.bg_input)
                    .border_1()
                    .border_color(t.border_subtle)
                    .text_size(px(10.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(t.text_muted)
                    .child(format!("+{extra_tags}")),
            );
        }
        row
    });

    let thumb = div()
        .relative()
        .bg(t.bg_input)
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap(px(4.0))
        .overflow_hidden()
        .flex_shrink_0()
        .when(grid, |d| d.w_full().h(px(126.0)))
        .when(!grid, |d| {
            d.rounded(px(6.0))
                .w(px(if compact { 82.0 } else { 114.0 }))
                .h(px(if compact { 48.0 } else { 64.0 }))
        })
        .when(cover.is_none(), |d| {
            d.child(fluent_icon(
                if p.media_path.is_some() {
                    "waveform"
                } else {
                    "editor"
                },
                if grid { 32.0 } else { 20.0 },
                t.accent,
            ))
        })
        .when_some(cover, |d, image| {
            d.child(img(image).size_full().object_fit(ObjectFit::Cover))
        })
        .child(
            div()
                .absolute()
                .left(px(6.0))
                .bottom(px(5.0))
                .px(px(5.0))
                .py(px(1.0))
                .rounded(px(4.0))
                .bg(rgba(0x000000cc))
                .text_size(px(9.5))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(rgb(0xf5f5f5))
                .child(ext_badge),
        )
        .when_some(dur_text, |d, dur| {
            d.child(
                div()
                    .absolute()
                    .right(px(6.0))
                    .bottom(px(5.0))
                    .px(px(5.0))
                    .py(px(1.0))
                    .rounded(px(4.0))
                    .bg(rgba(0x000000cc))
                    .text_size(px(9.5))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(rgb(0xf5f5f5))
                    .child(dur),
            )
        })
        .when(grid, |d| {
            d.child(
                div()
                    .absolute()
                    .top(px(6.0))
                    .right(px(6.0))
                    .rounded_full()
                    .bg(if t.is_dark {
                        rgba(0x14161ce0)
                    } else {
                        rgba(0xffffffee)
                    })
                    .child(status_pill(t, p.status, missing)),
            )
        });

    let info_trigger = div()
        .id(SharedString::from(format!("details-{details_id}")))
        .w(px(28.0))
        .h(px(28.0))
        .rounded(px(5.0))
        .bg(t.bg_control)
        .border_1()
        .border_color(t.border_control)
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .hover(move |s| s.bg(t.bg_control_hover).border_color(t.accent.opacity(0.6)))
        .child(fluent_icon("info", 13.0, t.text_primary))
        .tooltip(move |_, cx| ProjectHoverCard::view(hover_info.clone(), t, cx))
        .on_click(cx.listener(move |this, _, _, cx| {
            this.state.lock().edit_hub_project = Some(details_id.clone());
            cx.notify();
        }));

    let action_row = div()
        .flex()
        .items_center()
        .gap(px(5.0))
        .child(
            fluent_btn(t, grid)
                .id(SharedString::from(format!("edit-{id}")))
                .debug_selector(|| "hub-edit".into())
                .h(px(28.0))
                .when(grid, |b| b.flex_1())
                .child("Edit")
                .on_click(cx.listener(move |this, _, _, cx| {
                    confirm_edit(&this.state, id.clone());
                    cx.notify();
                })),
        )
        .child(info_trigger)
        .child(
            guarded_icon_btn(
                t,
                SharedString::from(format!("fav-{fav}")),
                "star",
                p.favorite,
                ActionGuard::ready("Toggle favorite"),
                cx.listener(move |this, _, _, cx| {
                    {
                        let mut s = this.state.lock();
                        if let Some(mut p) = s.media_projects.iter().find(|p| p.id == fav).cloned()
                        {
                            p.favorite = !p.favorite;
                            s.save_media_project(p);
                        }
                    }
                    cx.notify();
                }),
            )
            .w(px(28.0))
            .h(px(28.0)),
        )
        .child(
            fluent_btn(t, false)
                .id(SharedString::from(format!("more-{}", p.id)))
                .h(px(28.0))
                .px(px(8.0))
                .child("•••")
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, e: &MouseDownEvent, w, cx| {
                        project_menu(this.state.clone(), more.clone(), e.position, w, cx)
                    }),
                ),
        );

    let text_stack = div()
        .min_w(px(0.0))
        .flex()
        .flex_col()
        .gap(px(5.0))
        .child(
            div()
                .text_size(px(13.5))
                .line_height(px(18.0))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(t.text_primary)
                .truncate()
                .child(p.title.clone()),
        )
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(7.0))
                .min_w(px(0.0))
                .child(language_pill(t, p))
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.0))
                        .text_size(px(11.5))
                        .text_color(t.text_secondary)
                        .truncate()
                        .child(meta_summary),
                ),
        )
        .when_some(tags_row, |d, row| d.child(row))
        .when(grid && !date_text.is_empty(), |d| {
            d.child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(5.0))
                    .text_size(px(10.5))
                    .text_color(t.text_muted)
                    .child(fluent_icon("history", 11.0, t.text_muted))
                    .child(date_text.clone()),
            )
        });

    let hover_area = div()
        .id(SharedString::from(format!("hub-hover-{}", p.id)))
        .min_w(px(0.0))
        .flex()
        .when(grid, |d| d.flex_col())
        .when(!grid, |d| d.flex_1().items_center().gap(px(12.0)))
        .tooltip(move |_, cx| ProjectHoverCard::view(hover_body.clone(), t, cx))
        .child(thumb)
        .child(
            div()
                .min_w(px(0.0))
                .when(grid, |d| d.px(px(11.0)).pt(px(9.0)).pb(px(9.0)))
                .when(!grid, |d| d.flex_1())
                .child(text_stack),
        );

    let card = div()
        .id(SharedString::from(format!("project-{}", p.id)))
        .debug_selector(|| "hub-project".into())
        .rounded(px(8.0))
        .bg(t.bg_card)
        .border_1()
        .border_color(t.border_subtle)
        .hover(move |s| s.border_color(t.border_control))
        .overflow_hidden()
        .flex()
        .flex_shrink_0()
        .when(grid, |d| d.w(px(266.0)).max_w_full().flex_col())
        .when(!grid, |d| {
            d.w_full()
                .px(px(11.0))
                .py(px(9.0))
                .items_center()
                .gap(px(12.0))
        })
        .on_mouse_down(
            MouseButton::Right,
            cx.listener(move |this, e: &MouseDownEvent, w, cx| {
                project_menu(this.state.clone(), menu.clone(), e.position, w, cx)
            }),
        )
        .child(hover_area);

    if grid {
        card.child(
            div()
                .mt_auto()
                .px(px(11.0))
                .py(px(8.0))
                .bg(t.bg_input)
                .border_t_1()
                .border_color(t.border_subtle)
                .child(action_row),
        )
    } else {
        card.child(
            div()
                .flex()
                .flex_col()
                .items_end()
                .flex_shrink_0()
                .gap(px(6.0))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .when(!date_text.is_empty(), |r| {
                            r.child(
                                div()
                                    .text_size(px(11.0))
                                    .text_color(t.text_muted)
                                    .child(date_text),
                            )
                        })
                        .child(status_pill(t, p.status, missing)),
                )
                .child(action_row),
        )
    }
}

pub(super) fn run_summary(t: FluentTheme, p: &MediaProject) -> Div {
    let mut card = group_box(t)
        .flex()
        .flex_col()
        .gap(px(5.))
        .child(
            div()
                .font_weight(FontWeight::SEMIBOLD)
                .child(p.title.clone()),
        )
        .child(div().text_color(t.text_secondary).child(format!(
            "{} cues  ·  {}  ·  {} speakers  ·  {} exports",
            p.cue_count,
            fmt_duration_mmss(p.duration_ms),
            p.speaker_count,
            p.exported_paths.len()
        )));
    if let Some(run) = &p.batch_run {
        let flag = |v| if v { "on" } else { "off" };
        let lang = run.detected_language.as_ref().unwrap_or(&run.language);
        let words = if run.max_words_per_line == 0 {
            "No line limit".into()
        } else {
            format!("{} words per line", run.max_words_per_line)
        };
        card = card
            .child(div().text_color(t.accent).child(format!(
                "{} · {} · {}",
                p.asr_engine, run.model, run.accelerator
            )))
            .child(
                format!(
                    "{}  ·  {}  ·  {}",
                    lang.to_uppercase(),
                    p.translator.as_deref().unwrap_or("Transcription only"),
                    run.target.as_deref().unwrap_or("").to_uppercase()
                )
                .trim_end_matches([' ', '·'])
                .to_string(),
            )
            .child(format!(
                "Voice detection {}  ·  Word timing {}  ·  Speakers {}",
                flag(run.vad),
                flag(run.align),
                flag(run.diarize)
            ))
            .child(format!(
                "{}  ·  {}",
                words,
                run.formats
                    .iter()
                    .map(|f| f.extension().to_uppercase())
                    .collect::<Vec<_>>()
                    .join("  ")
            ))
            .child(div().text_color(t.text_secondary).child(format!(
                "{}  ·  {:.1} MB  ·  {} chunks in {:.1}s",
                chrono::DateTime::parse_from_rfc3339(&run.finished_at)
                    .map(|d| d
                        .with_timezone(&chrono::Local)
                        .format("%d %b %Y %H:%M")
                        .to_string())
                    .unwrap_or_default(),
                run.size_bytes as f64 / 1_000_000.,
                run.chunks,
                run.elapsed_ms as f64 / 1000.
            )));
    }
    card
}

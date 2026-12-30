//! Multi-track, non-merged Cinema Preview subtitle renderer.
//! Each active track and linked translation renders as its own visually distinct floating track
//! layer grouped by ASS alignment anchor, matching the timeline track palette.
use super::*;
use st_core::config::{PreviewCaptionSource, VideoPreviewConfig};
use st_core::transcript::CueStyle;

#[derive(Clone, Debug)]
pub(super) struct PreviewCaptionLayer {
    pub track_label: String,
    pub text: String,
    pub style: CueStyle,
    pub accent: Rgba,
    pub is_translation: bool,
    pub is_active_track: bool,
}

/// Collects all visible preview caption layers at `playhead_ms` without merging original text,
/// translations, or additional tracks together.
#[allow(clippy::too_many_arguments)]
pub(super) fn collect_preview_layers(
    t: FluentTheme,
    tr: &Transcript,
    settings: VideoPreviewConfig,
    playhead_ms: u64,
    selected_idx: Option<usize>,
    is_playing: bool,
    style_panel: bool,
    has_video: bool,
) -> Vec<PreviewCaptionLayer> {
    if settings.hide_captions {
        return Vec::new();
    }
    let show_sub = matches!(
        settings.caption_source,
        PreviewCaptionSource::Both | PreviewCaptionSource::SubtitleOnly
    );
    let show_tl = matches!(
        settings.caption_source,
        PreviewCaptionSource::Both | PreviewCaptionSource::TranslationOnly
    );

    let active_pos = tr.track_index();
    let selected_cue = selected_idx.and_then(|i| tr.segments.get(i));
    let mut layers = Vec::new();

    for pos in 0..=tr.other_tracks.len() {
        let is_active = pos == active_pos;
        if !is_active && !settings.show_other_tracks {
            continue;
        }
        let other_idx = pos.saturating_sub(usize::from(pos > active_pos));
        let (sub_lane, tl_lane, track_name, tl_name, seg_opt) = if is_active {
            let cue = selected_cue
                .filter(|s| {
                    !is_playing
                        && (style_panel || (s.start_ms <= playhead_ms && playhead_ms < s.end_ms))
                })
                .or_else(|| {
                    tr.segments
                        .iter()
                        .find(|seg| playhead_ms >= seg.start_ms && playhead_ms < seg.end_ms)
                })
                .or_else(|| selected_cue.filter(|_| !is_playing && !has_video));
            (
                Lane::Subtitle,
                Lane::Translation,
                tr.track_name.clone(),
                tr.translation_name.clone(),
                cue,
            )
        } else {
            let track = &tr.other_tracks[other_idx];
            let cue = track
                .segments
                .iter()
                .find(|seg| playhead_ms >= seg.start_ms && playhead_ms < seg.end_ms);
            (
                Lane::Other(other_idx),
                Lane::OtherTranslation(other_idx),
                track.name.clone(),
                format!("{} · {}", track.name, track.translation_name),
                cue,
            )
        };

        let Some(seg) = seg_opt else { continue };
        let style = seg.style.clone().unwrap_or_default();
        if show_sub && !seg.text.trim().is_empty() {
            layers.push(PreviewCaptionLayer {
                track_label: track_name,
                text: seg.text.clone(),
                style: style.clone(),
                accent: tracks::track_accent(t, sub_lane, tr),
                is_translation: false,
                is_active_track: is_active,
            });
        }
        if show_tl
            && let Some(tl) = seg
                .translated_text
                .as_deref()
                .filter(|text| !text.trim().is_empty())
        {
            layers.push(PreviewCaptionLayer {
                track_label: tl_name,
                text: tl.to_owned(),
                style,
                accent: tracks::track_accent(t, tl_lane, tr),
                is_translation: true,
                is_active_track: is_active,
            });
        }
    }
    layers
}

/// Renders all collected `PreviewCaptionLayer` entries grouped by their ASS anchor (1..=9).
/// Simultaneous layers sharing an anchor stack cleanly as distinct track plates rather than merging.
pub(super) fn render_preview_layers(
    layers: &[PreviewCaptionLayer],
    width: f32,
    backdrop: bool,
) -> Div {
    let scale = (width / 1920.0).max(0.34);
    let show_track_chrome = layers.len() > 1
        || layers
            .iter()
            .any(|l| !l.is_active_track || l.is_translation);

    let mut by_anchor: [Vec<(usize, &PreviewCaptionLayer)>; 9] = Default::default();
    for (idx, layer) in layers.iter().enumerate() {
        let anchor = usize::from(layer.style.alignment.clamp(1, 9) - 1);
        by_anchor[anchor].push((idx, layer));
    }

    let mut root = div().absolute().inset_0().size_full().overflow_hidden();
    for (anchor, group) in by_anchor.into_iter().enumerate() {
        if group.is_empty() {
            continue;
        }
        let col = anchor % 3;
        let row = anchor / 3;
        let mut stack = div()
            .max_w(relative(0.92))
            .flex()
            .flex_col()
            .gap(px((8.0 * scale).max(6.0)))
            .when(col == 0, |d| d.items_start())
            .when(col == 1, |d| d.items_center())
            .when(col == 2, |d| d.items_end());

        for (idx, layer) in group {
            stack = stack.child(render_single_layer(
                idx,
                layer,
                col,
                scale,
                backdrop,
                show_track_chrome,
                layers.len() > 1,
            ));
        }

        let zone = div()
            .absolute()
            .inset_0()
            .size_full()
            .flex()
            .flex_col()
            .overflow_hidden()
            .px(px((28.0 * scale).max(12.0)))
            .py(px((30.0 * scale).max(12.0)))
            .when(row == 0, |d| d.justify_end())
            .when(row == 1, |d| d.justify_center())
            .when(row == 2, |d| d.justify_start())
            .when(col == 0, |d| d.items_start())
            .when(col == 1, |d| d.items_center())
            .when(col == 2, |d| d.items_end())
            .child(stack);

        root = root.child(zone);
    }
    root
}

fn render_single_layer(
    idx: usize,
    layer: &PreviewCaptionLayer,
    col: usize,
    scale: f32,
    backdrop: bool,
    show_track_chrome: bool,
    multiple_visible: bool,
) -> Div {
    let style = &layer.style;
    let size_mult = if layer.is_translation && multiple_visible {
        0.90
    } else if !layer.is_active_track && multiple_visible {
        0.92
    } else {
        1.0
    };
    let size = (style.size.clamp(8, 240) as f32 * scale * size_mult).max(11.5);

    // Preserve explicit custom colors; gently differentiate default white translation tracks
    // when stacked alongside an original subtitle so the eye parses both lines effortlessly.
    let primary_rgb =
        if layer.is_translation && multiple_visible && (style.color & 0xffffff) == 0xffffff {
            0xdffcf2
        } else {
            style.color & 0xffffff
        };

    let make_text = |color: Rgba| {
        div()
            .font_family(style.font.clone())
            .text_size(px(size))
            .line_height(px(size * 1.24))
            .text_color(color)
            .whitespace_normal()
            .when(style.bold, |d| d.font_weight(FontWeight::BOLD))
            .when(style.italic, |d| d.italic())
            .when(style.underline, |d| d.underline())
            .when(col == 1, |d| d.text_center())
            .when(col == 2, |d| d.text_right())
            .child(layer.text.clone())
    };

    let mut caption = div().relative();
    let shadow = style.shadow.min(16) as f32 * scale;
    if shadow > 0.0 {
        caption = caption.child(
            make_text(rgba((style.shadow_color << 8) | 0x99))
                .absolute()
                .w_full()
                .left(px(shadow.max(1.0)))
                .top(px(shadow.max(1.0))),
        );
    }
    let stroke = style.outline.min(16) as f32 * scale;
    if stroke > 0.0 {
        let stroke = stroke.max(1.0);
        let d = stroke * 0.707;
        for (x, y) in [
            (-stroke, 0.0),
            (stroke, 0.0),
            (0.0, -stroke),
            (0.0, stroke),
            (-d, -d),
            (-d, d),
            (d, -d),
            (d, d),
        ] {
            caption = caption.child(
                make_text(rgb(style.outline_color & 0xffffff))
                    .absolute()
                    .w_full()
                    .left(px(x))
                    .top(px(y)),
            );
        }
    }
    let styled_text = caption.child(make_text(rgb(primary_rgb)));

    let track_pill = || {
        div()
            .flex()
            .items_center()
            .gap(px(5.0))
            .when(col == 1, |d| d.justify_center())
            .when(col == 2, |d| d.justify_end())
            .child(
                div()
                    .size(px(5.5))
                    .flex_shrink_0()
                    .rounded_full()
                    .bg(layer.accent),
            )
            .child(
                div()
                    .text_size(px(9.5))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(layer.accent)
                    .whitespace_nowrap()
                    .child(layer.track_label.clone()),
            )
    };

    if backdrop {
        let plate_bg = if layer.is_translation {
            rgba(0x07151ad8)
        } else if !layer.is_active_track {
            rgba(0x110e1ad8)
        } else {
            rgba(0x0a0d14dc)
        };
        let border_col = if show_track_chrome {
            layer.accent.opacity(0.42)
        } else {
            rgba(0xffffff1c)
        };
        div()
            .debug_selector(move || format!("preview-track-layer-{idx}"))
            .max_w_full()
            .rounded(px(7.0))
            .bg(plate_bg)
            .border_1()
            .border_color(border_col)
            .shadow_md()
            .overflow_hidden()
            .flex()
            .items_stretch()
            .when(show_track_chrome, |d| {
                d.child(div().w(px(3.5)).flex_shrink_0().bg(layer.accent))
            })
            .child(
                div()
                    .min_w(px(0.0))
                    .px(px(11.0))
                    .py(px(if show_track_chrome { 5.5 } else { 5.0 }))
                    .flex()
                    .flex_col()
                    .gap(px(2.5))
                    .when(col == 0, |d| d.items_start())
                    .when(col == 1, |d| d.items_center())
                    .when(col == 2, |d| d.items_end())
                    .when(show_track_chrome, |d| d.child(track_pill()))
                    .child(styled_text),
            )
    } else {
        div()
            .debug_selector(move || format!("preview-track-layer-{idx}"))
            .max_w_full()
            .flex()
            .flex_col()
            .gap(px(3.0))
            .when(col == 0, |d| d.items_start())
            .when(col == 1, |d| d.items_center())
            .when(col == 2, |d| d.items_end())
            .when(show_track_chrome, |d| {
                d.child(
                    div()
                        .px(px(7.0))
                        .py(px(1.5))
                        .rounded(px(999.0))
                        .bg(rgba(0x000000a8))
                        .border_1()
                        .border_color(layer.accent.opacity(0.45))
                        .child(track_pill()),
                )
            })
            .child(styled_text)
    }
}

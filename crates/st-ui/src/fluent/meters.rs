use super::controls::fluent_icon;
use super::theme::FluentTheme;
use gpui::*;

/// Shared audio status classification for dB meters (Transcribe bottom bar & Quick Control window).
pub fn audio_signal_status(
    rms_db: f32,
    noise_floor_db: f32,
    is_speech: bool,
    is_paused: bool,
    is_active: bool,
    t: FluentTheme,
) -> (&'static str, Rgba) {
    if !is_active {
        ("Idle", t.text_muted)
    } else if is_paused {
        ("Paused", t.warning)
    } else if is_speech {
        ("Speech", t.success)
    } else if rms_db > (noise_floor_db + 5.0).max(-52.0) {
        ("Noise", t.warning)
    } else {
        ("Quiet", t.text_secondary)
    }
}

/// Crisp horizontal dB meter canvas (`-70 dB` to `0 dB`) with noise-floor region,
/// level bar (muted -> green -> amber -> red), peak-hold tick, and vertical voice threshold marker.
#[allow(clippy::too_many_arguments)]
pub fn audio_db_meter_canvas(
    t: FluentTheme,
    rms_db: f32,
    peak_hold_db: f32,
    noise_floor_db: f32,
    threshold_db: f32,
    is_speech: bool,
    is_paused: bool,
    is_active: bool,
    height_px: f32,
) -> Div {
    let to_norm = |db: f32| ((db + 70.0) / 70.0).clamp(0.0, 1.0);
    let rms_f = if is_active { to_norm(rms_db) } else { 0.0 };
    let peak_f = if is_active {
        to_norm(peak_hold_db)
    } else {
        0.0
    };
    let floor_f = if is_active {
        to_norm(noise_floor_db)
    } else {
        0.0
    };
    let gate_f = to_norm(threshold_db);

    let bar_col = if !is_active || is_paused {
        rgba(0x9ca3af55)
    } else if rms_db >= -6.0 {
        t.danger
    } else if rms_db >= -18.0 {
        t.warning
    } else if is_speech {
        t.success
    } else {
        rgba(0x22d3ee88)
    };
    let track_bg = t.bg_input;
    let border_col = t.border_subtle;
    let floor_col = if t.is_dark {
        rgba(0xffffff1a)
    } else {
        rgba(0x00000014)
    };
    let tick_col = if t.is_dark {
        rgba(0xffffff24)
    } else {
        rgba(0x0000001c)
    };

    div()
        .w_full()
        .h(px(height_px))
        .rounded(px(4.0))
        .bg(track_bg)
        .border_1()
        .border_color(border_col)
        .overflow_hidden()
        .child(
            canvas(
                |bounds, _, _| bounds,
                move |bounds, _, window, _| {
                    let w = f32::from(bounds.size.width).max(1.0);
                    let h = f32::from(bounds.size.height).max(1.0);
                    let ox = bounds.origin.x;
                    let oy = bounds.origin.y;

                    // Subtle noise-floor band
                    if floor_f > 0.01 {
                        window.paint_quad(PaintQuad {
                            bounds: Bounds::new(point(ox, oy), size(px(w * floor_f), px(h))),
                            corner_radii: Corners::default(),
                            background: floor_col.into(),
                            border_widths: Edges::default(),
                            border_color: rgba(0x00000000).into(),
                            border_style: BorderStyle::Solid,
                        });
                    }

                    // Active RMS fill
                    if rms_f > 0.005 {
                        window.paint_quad(PaintQuad {
                            bounds: Bounds::new(
                                point(ox, oy + px(1.0)),
                                size(px(w * rms_f), px((h - 2.0).max(1.0))),
                            ),
                            corner_radii: Corners::all(px(2.0)),
                            background: bar_col.into(),
                            border_widths: Edges::default(),
                            border_color: rgba(0x00000000).into(),
                            border_style: BorderStyle::Solid,
                        });
                    }

                    // Reference grid ticks (-60, -40, -20, -10 dB)
                    for db in [-60.0_f32, -40.0, -20.0, -10.0] {
                        let tx = ox + px(w * ((db + 70.0) / 70.0));
                        window.paint_quad(PaintQuad {
                            bounds: Bounds::new(point(tx, oy), size(px(1.0), px(h))),
                            corner_radii: Corners::default(),
                            background: tick_col.into(),
                            border_widths: Edges::default(),
                            border_color: rgba(0x00000000).into(),
                            border_style: BorderStyle::Solid,
                        });
                    }

                    // Peak-hold tick
                    if peak_f > 0.02 {
                        let pk_x = ox + px((w * peak_f - 1.0).max(0.0));
                        let pk_col = if peak_hold_db >= -6.0 {
                            t.danger
                        } else {
                            t.text_primary
                        };
                        window.paint_quad(PaintQuad {
                            bounds: Bounds::new(point(pk_x, oy), size(px(2.0), px(h))),
                            corner_radii: Corners::default(),
                            background: pk_col.into(),
                            border_widths: Edges::default(),
                            border_color: rgba(0x00000000).into(),
                            border_style: BorderStyle::Solid,
                        });
                    }

                    // Vertical cyan voice threshold marker (active ASR profile's gate)
                    let gx = ox + px((w * gate_f - 1.0).clamp(0.0, (w - 2.0).max(0.0)));
                    window.paint_quad(PaintQuad {
                        bounds: Bounds::new(point(gx, oy), size(px(2.0), px(h))),
                        corner_radii: Corners::default(),
                        background: t.accent.into(),
                        border_widths: Edges::default(),
                        border_color: rgba(0x00000000).into(),
                        border_style: BorderStyle::Solid,
                    });
                },
            )
            .size_full(),
        )
}

/// Independent input levels before preprocessing and attenuation in Both mode.
pub(crate) fn dual_input_meter(
    t: FluentTheme,
    levels: [f32; 2],
    gate: f32,
    paused: bool,
    active: bool,
    expanded: bool,
) -> Div {
    div().flex().items_center().gap(px(12.)).w_full().children(
        [("mic", "Mic"), ("speaker", "Speaker")]
            .into_iter()
            .zip(levels)
            .map(|((icon, label), db)| {
                div()
                    .flex_1()
                    .min_w(px(0.))
                    .flex()
                    .items_center()
                    .gap(px(5.))
                    .text_size(px(11.))
                    .text_color(t.text_secondary)
                    .child(fluent_icon(icon, 13., t.text_secondary))
                    .child(label)
                    .child(div().flex_1().min_w(px(0.)).child(audio_db_meter_canvas(
                        t,
                        db,
                        db,
                        -90.,
                        gate,
                        db >= gate,
                        paused,
                        active,
                        if expanded { 14. } else { 8. },
                    )))
                    .child(div().w(px(46.)).text_right().child(if active {
                        format!("{db:.0} dB")
                    } else {
                        "— dB".into()
                    }))
            }),
    )
}

use crate::app_view::SpeechTranslateApp;
use crate::dropdown_window::{
    DropdownOption, DropdownPopupWindow, DropdownRequest, popup_anchor_below_click,
};
use crate::fluent::*;
use crate::pages::settings_search::Locate;
use crate::state::InfoSeverity;
use gpui::*;
use st_audio::{BUILTIN_SOUNDS, play_sound_cue, sound_label};
use st_core::default_sound_actions;
use std::sync::Arc;

// ---------------------------------------------------------------------------
// 1. SOUND FEEDBACK PAGE (Screen Translate Image #10)
// ---------------------------------------------------------------------------
pub fn render_sound_settings(
    app: &mut SpeechTranslateApp,
    t: FluentTheme,
    cx: &mut Context<SpeechTranslateApp>,
) -> Div {
    let sound = app.state.lock().config.sound.clone();

    let sounds_cols = app
        .columns
        .table("sounds", 1, [(36., 32.), (0., 120.), (246., 200.)]);
    let mut action_rows = div().flex().flex_col();
    for (idx, act) in sound.actions.iter().enumerate() {
        let snd_id = act.sound_id.clone();
        let custom_p = act.custom_path.clone();
        let vol = sound.volume;
        let display_snd = if !custom_p.trim().is_empty() {
            std::path::Path::new(&custom_p)
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_else(|| custom_p.clone())
        } else {
            sound_label(&snd_id)
        };

        action_rows = action_rows.child(
            div()
                .px(px(12.0))
                .py(px(7.0))
                .border_b_1()
                .border_color(t.border_subtle)
                .flex()
                .items_center()
                .gap(px(10.0))
                .text_xs()
                .child(
                    div()
                        .id(SharedString::from(format!("snd-en-{idx}")))
                        .w(sounds_cols.width(0))
                        .flex_shrink_0()
                        .on_click(cx.listener(move |this, _, _, cx| {
                            let mut s = this.state.lock();
                            if let Some(a) = s.config.sound.actions.get_mut(idx) {
                                a.enabled = !a.enabled;
                            }
                            s.save_all();
                            cx.notify();
                        }))
                        .child(fluent_checkbox(t, act.enabled, "")),
                )
                .child(
                    sounds_cols
                        .cell(1)
                        .text_color(t.text_primary)
                        .child(act.label.clone()),
                )
                .child({
                    let cur_snd = snd_id.clone();
                    combo_trigger(t, display_snd, false)
                        .id(SharedString::from(format!("snd-pick-{idx}")))
                        .w(sounds_cols.width(2) - px(76.))
                        .flex_shrink_0()
                        .h(px(28.0))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, ev: &MouseDownEvent, win, cx| {
                                cx.stop_propagation();
                                let opts: Vec<DropdownOption> = BUILTIN_SOUNDS
                                    .iter()
                                    .map(|b| DropdownOption::simple(b.id, b.label, b.id == cur_snd))
                                    .collect();
                                let st = this.state.clone();
                                let st_cb = st.clone();
                                DropdownPopupWindow::open(
                                    st,
                                    DropdownRequest {
                                        screen_origin: popup_anchor_below_click(
                                            win,
                                            ev.position,
                                            190.0,
                                        ),
                                        width: 190.0,
                                        max_height: 280.0,
                                        searchable: false,
                                        options: opts,
                                        on_select: Arc::new(move |chosen| {
                                            let vol_now = {
                                                let mut s = st_cb.lock();
                                                let v = s.config.sound.volume;
                                                if let Some(a) = s.config.sound.actions.get_mut(idx)
                                                {
                                                    a.custom_path.clear();
                                                    a.sound_id = chosen.clone();
                                                }
                                                s.save_all();
                                                v
                                            };
                                            play_sound_cue(&chosen, "", vol_now);
                                        }),
                                    },
                                    cx,
                                );
                            }),
                        )
                })
                .child(
                    guarded_icon_btn(
                        t,
                        SharedString::from(format!("snd-browse-{idx}")),
                        "folder",
                        false,
                        ActionGuard::ready("Choose a custom .wav file for this action"),
                        cx.listener(move |this, _, _, _| {
                            let st = this.state.clone();
                            std::thread::spawn(move || {
                                if let Some(path) = rfd::FileDialog::new()
                                    .set_title("Choose Custom Feedback Sound (.wav)")
                                    .add_filter("WAV Audio", &["wav"])
                                    .pick_file()
                                {
                                    let mut s = st.lock();
                                    if let Some(a) = s.config.sound.actions.get_mut(idx) {
                                        a.custom_path = path.display().to_string();
                                    }
                                    s.save_all();
                                    s.notify_ui();
                                }
                            });
                        }),
                    )
                    .w(px(28.0))
                    .h(px(28.0)),
                )
                .child(
                    guarded_icon_btn(
                        t,
                        SharedString::from(format!("snd-play-{idx}")),
                        "play",
                        false,
                        ActionGuard::ready("Preview this action's sound"),
                        move |_, _, _| {
                            play_sound_cue(&snd_id, &custom_p, vol);
                        },
                    )
                    .w(px(28.0))
                    .h(px(28.0)),
                ),
        );
    }

    div()
        .flex()
        .flex_col()
        .gap(px(12.0))
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(2.0))
                .child(
                    div()
                        .text_lg()
                        .font_weight(FontWeight::BOLD)
                        .text_color(t.text_primary)
                        .child("Sound Feedback"),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(t.text_muted)
                        .child("Configure audio cues across capture, transcription, translation, clipboard, overlays, and errors."),
                ),
        )
        .child(
            group_box(t).locate(app,t,"sound-feedback")
                .flex()
                .flex_col()
                .gap(px(10.0))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap(px(8.0))
                        .child(
                            div()
                                .id("snd-master-cb")
                                .on_click(cx.listener(|this, _, _, cx| {
                                    let mut s = this.state.lock();
                                    s.config.sound.enabled = !s.config.sound.enabled;
                                    s.save_all();
                                    cx.notify();
                                }))
                                .child(fluent_checkbox(t, sound.enabled, "Enable sound feedback")),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(6.0))
                                .child(
                                    fluent_btn(t, false)
                                        .id("snd-reset")
                                        .h(px(28.0))
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.state.lock().request_confirm(
                                                "Reset Sound Defaults?",
                                                "Restore sound master toggle, volume (80%), and all action cue assignments back to defaults?",
                                                "Reset Defaults",
                                                true,
                                                |s| {
                                                    s.config.sound.enabled = true;
                                                    s.config.sound.volume = 0.80;
                                                    s.config.sound.actions = default_sound_actions();
                                                    s.save_all();
                                                    s.set_notice(InfoSeverity::Info, "Sound settings reset to defaults.");
                                                },
                                            );
                                            cx.notify();
                                        }))
                                        .child(fluent_icon("refresh", 12.0, t.text_primary))
                                        .child("Reset Defaults"),
                                )
                                .child(
                                    fluent_btn(t, false)
                                        .id("snd-preview-chime")
                                        .h(px(28.0))
                                        .on_click(cx.listener(|this, _, _, _| {
                                            let vol = this.state.lock().config.sound.volume;
                                            play_sound_cue("soft_chime", "", vol);
                                        }))
                                        .child(fluent_icon("speaker", 12.0, t.accent))
                                        .child("Preview Chime"),
                                ),
                        ),
                )
                // Real Interactive Fluent Volume Slider (click anywhere or drag smoothly)
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(10.0))
                        .child(div().text_xs().text_color(t.text_secondary).child("Volume:"))
                        .child(fluent_icon(
                            if sound.volume <= 0.01 { "clear" } else { "speaker" },
                            14.0,
                            t.text_secondary,
                        ))
                        .child(fluent_slider(
                            "snd-vol-slider",
                            t,
                            sound.volume,
                            cx.listener(|this, v: &f32, _, cx| {
                                let mut s = this.state.lock();
                                s.config.sound.volume = (*v * 100.0).round() / 100.0;
                                s.mark_save_dirty();
                                cx.notify();
                            }),
                        ))
                        .child(
                            div()
                                .w(px(40.0))
                                .text_xs()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(t.text_primary)
                                .child(format!("{:.0}%", sound.volume * 100.0)),
                        ),
                ),
        )
        // Action -> Sound Mapping Table
        .child(
            group_box(t)
                .p(px(0.0))
                .overflow_hidden()
                .child(
                    div()
                        .px(px(12.0))
                        .py(px(7.0))
                        .bg(t.bg_control)
                        .border_b_1()
                        .border_color(t.border_subtle)
                        .flex()
                        .gap(px(10.0))
                        .text_size(px(11.0))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(t.text_secondary)
                        .children(sounds_cols.header(t,cx,["Play".into(), "Action".into(), "Sound".into()])),
                )
                .child(action_rows),
        )
}

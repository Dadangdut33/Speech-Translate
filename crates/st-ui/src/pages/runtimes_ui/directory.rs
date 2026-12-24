use super::*;

/// Shared Runtime Directory & Resolution Mode card (mirrors Screen Translate's external runtime manager).
pub fn render_runtime_directory_card(
    app: &mut SpeechTranslateApp,
    t: FluentTheme,
    id_prefix: &'static str,
    cx: &mut Context<SpeechTranslateApp>,
) -> Div {
    let (runtimes_dir, raw_override, mode) = {
        let s = app.state.lock();
        (
            s.paths.runtimes_dir.clone(),
            s.config.runtimes_dir.clone(),
            s.config.runtime_resolution_mode,
        )
    };
    let is_custom = !raw_override.trim().is_empty() && raw_override != "auto";
    let rt_open = runtimes_dir.clone();
    let rt_init = runtimes_dir.clone();

    let reset_guard = ActionGuard::check(
        is_custom,
        "Reset Runtimes folder back to {base_dir}/runtimes",
        "Already using the default {base_dir}/runtimes directory",
    );

    group_box(t)
        .w_full()
        .min_w(px(0.0))
        .flex()
        .flex_col()
        .gap(px(10.0))
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap(px(12.0))
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.0))
                        .flex()
                        .flex_col()
                        .gap(px(2.0))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(8.0))
                                .child(fluent_icon("folder", 13.0, t.accent))
                                .child(
                                    div()
                                        .text_xs()
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(t.text_primary)
                                        .child("Managed Runtimes Directory"),
                                )
                                .child(badge(
                                    if is_custom { rgba(0x22d3ee1f) } else { t.bg_control },
                                    if is_custom { t.accent } else { t.text_muted },
                                    if is_custom { "Custom" } else { "Default" },
                                )),
                        )
                        .child(
                            div()
                                .text_size(px(11.0))
                                .text_color(t.text_secondary)
                                .child(runtimes_dir.display().to_string()),
                        ),
                )
                .child(
                    div()
                        .flex_shrink_0()
                        .flex()
                        .items_center()
                        .gap(px(6.0))
                        .child(
                            guarded_btn(
                                t,
                                SharedString::from(format!("{id_prefix}-rt-pick")),
                                false,
                                ActionGuard::ready("Choose a folder for separate model runtime packs"),
                                cx.listener(move |this, _, _, cx| {
                                    let st = this.state.clone();
                                    let initial = rt_init.clone();
                                    std::thread::spawn(move || {
                                        let picked = rfd::FileDialog::new()
                                            .set_title("Select Managed Runtimes Directory")
                                            .set_directory(&initial)
                                            .pick_folder();
                                        if let Some(dir) = picked {
                                            let mut s = st.lock();
                                            s.set_dir_override("runtimes", Some(dir.clone()));
                                            s.push_runtime_log(format!(
                                                "Runtimes directory changed to {}",
                                                dir.display()
                                            ));
                                            s.set_notice(
                                                InfoSeverity::Success,
                                                format!("Runtimes directory set to {}", dir.display()),
                                            );
                                        }
                                    });
                                    cx.notify();
                                }),
                            )
                            .h(px(26.0))
                            .px(px(10.0))
                            .child("Change Folder..."),
                        )
                        .child(
                            guarded_btn(
                                t,
                                SharedString::from(format!("{id_prefix}-rt-reset")),
                                false,
                                reset_guard,
                                cx.listener(|this, _, _, cx| {
                                    this.state.lock().request_confirm(
                                        "Reset Runtimes Directory?",
                                        "Reset the managed runtimes folder back to the default subdirectory under your base storage location?",
                                        "Reset Directory",
                                        false,
                                        |s| {
                                            s.set_dir_override("runtimes", None);
                                            let p = s.paths.runtimes_dir.clone();
                                            s.push_runtime_log(format!(
                                                "Reset runtimes directory to default {}",
                                                p.display()
                                            ));
                                            s.set_notice(
                                                InfoSeverity::Info,
                                                format!("Runtimes directory reset to {}", p.display()),
                                            );
                                        },
                                    );
                                    cx.notify();
                                }),
                            )
                            .h(px(26.0))
                            .px(px(8.0))
                            .child("Reset"),
                        )
                        .child(
                            guarded_icon_btn(
                                t,
                                SharedString::from(format!("{id_prefix}-rt-open")),
                                "folder",
                                false,
                                ActionGuard::ready("Open the managed runtimes directory"),
                                move |_, _, _| {
                                    let _ = std::fs::create_dir_all(&rt_open);
                                    let _ = open::that(&rt_open);
                                },
                            )
                            .w(px(26.0))
                            .h(px(26.0)),
                        ),
                ),
        )
        .child(fluent_divider(t))
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap(px(12.0))
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.0))
                        .flex()
                        .flex_col()
                        .gap(px(2.0))
                        .child(
                            div()
                                .text_xs()
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(t.text_primary)
                                .child("Runtime Resolution Mode"),
                        )
                        .child(
                            div()
                                .text_size(px(11.0))
                                .text_color(t.text_muted)
                                .child(mode.description()),
                        ),
                )
                .child(
                    combo_trigger(t, mode.label(), false)
                        .id(SharedString::from(format!("{id_prefix}-rt-mode")))
                        .w(px(220.0))
                        .h(px(28.0))
                        .flex_shrink_0()
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, ev: &MouseDownEvent, win, cx| {
                                cx.stop_propagation();
                                let cur = this.state.lock().config.runtime_resolution_mode;
                                let opts = [
                                    RuntimeResolutionMode::AppOnly,
                                    RuntimeResolutionMode::Auto,
                                    RuntimeResolutionMode::System,
                                ]
                                .into_iter()
                                .map(|m| DropdownOption::simple(m.as_str(), m.label(), m == cur))
                                .collect();
                                let st = this.state.clone();
                                let st_cb = st.clone();
                                DropdownPopupWindow::open(
                                    st,
                                    DropdownRequest {
                                        screen_origin: popup_anchor_below_click(
                                            win,
                                            ev.position,
                                            220.0,
                                        ),
                                        width: 220.0,
                                        max_height: 180.0,
                                        searchable: false,
                                        options: opts,
                                        on_select: Arc::new(move |val| {
                                            let next = RuntimeResolutionMode::from_str_id(&val);
                                            let mut s = st_cb.lock();
                                            s.set_runtime_resolution_mode(next);
                                            s.push_runtime_log(format!(
                                                "Runtime resolution mode set to {}",
                                                next.label()
                                            ));
                                        }),
                                    },
                                    cx,
                                );
                            }),
                        ),
                ),
        )
}


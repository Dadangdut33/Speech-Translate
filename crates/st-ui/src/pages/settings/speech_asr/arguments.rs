//! Per-profile decoding settings and backend-specific argument help.
use super::*;

fn hint(tab: AsrBackendTab, runtime: Option<&ModelRuntime>) -> &'static str {
    match tab {
        AsrBackendTab::WhisperCpp => r#"Example  --prompt "GPUI, Rust" --temperature 0.2"#,
        AsrBackendTab::OnnxLocal => match runtime {
            Some(ModelRuntime::OnnxParakeet) => {
                "Parakeet TDT uses greedy decoding. Try --blank-penalty=0.1 if words are often missed."
            }
            Some(ModelRuntime::OnnxZipformer) => {
                "Example  --decoding-method=modified_beam_search --max-active-paths=4"
            }
            Some(ModelRuntime::OnnxCanary) => {
                "Use --canary-use-pnc=false to turn off punctuation and capitalization."
            }
            Some(ModelRuntime::OnnxSenseVoice) => {
                "Use --sense-voice-use-itn=true to format spoken numbers as digits."
            }
            _ => "Example  --num-threads=4",
        },
        AsrBackendTab::Trit => {
            "Example  --precision f16. Beam search applies to Whisper, Moonshine and Canary."
        }
        AsrBackendTab::Qwen => {
            "Example  -S 30 sets a 30-second segment target within each input chunk."
        }
        AsrBackendTab::CloudOpenAi => {
            r#"Example  --prompt "GPUI, Rust" --temperature 0.2. Sent to your provider if specified."#
        }
        AsrBackendTab::Kyutai => {
            "The Kyutai worker takes its model and device from this profile. It has no extra command-line options."
        }
    }
}

fn selector(
    app: &SpeechTranslateApp,
    t: FluentTheme,
    current: u32,
    beam: bool,
    cx: &mut Context<SpeechTranslateApp>,
) -> Div {
    let (id, label, values) = if beam {
        ("beam-size", "Beam size", (1..=8).collect::<Vec<u32>>())
    } else {
        ("cpu-threads", "CPU threads", vec![0, 1, 2, 4, 6, 8, 12, 16])
    };
    let display = |n: u32| {
        if beam {
            format!("Beam {n}")
        } else if n == 0 {
            "Auto".into()
        } else {
            format!("{n} threads")
        }
    };
    let options: Vec<_> = values
        .into_iter()
        .map(|n| DropdownOption::simple(n.to_string(), display(n), n == current))
        .collect();
    div()
        .locate(app, t, id)
        .flex()
        .items_center()
        .gap(px(8.0))
        .child(div().text_xs().text_color(t.text_secondary).child(label))
        .child(
            combo_trigger(t, display(current), false)
                .id(if beam {
                    "asr-beam-cb"
                } else {
                    "asr-threads-cb"
                })
                .w(px(120.))
                .h(px(28.))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, ev: &MouseDownEvent, win, cx| {
                        cx.stop_propagation();
                        let state = this.state.clone();
                        DropdownPopupWindow::open(
                            state.clone(),
                            DropdownRequest {
                                screen_origin: popup_anchor_below_click(win, ev.position, 150.),
                                width: 150.,
                                max_height: 260.,
                                searchable: false,
                                options: options.clone(),
                                on_select: Arc::new(move |val| {
                                    let Ok(value) = val.parse::<u32>() else {
                                        return;
                                    };
                                    let mut s = state.lock();
                                    let id = s.settings_selected_asr_profile_id.clone();
                                    if let Some(profile) =
                                        s.profiles.asr_profiles.iter_mut().find(|p| p.id == id)
                                    {
                                        if beam {
                                            profile.params.beam_size = value;
                                        } else {
                                            profile.params.cpu_threads = value;
                                        }
                                        s.save_all();
                                    }
                                }),
                            },
                            cx,
                        );
                    }),
                ),
        )
}

pub(super) fn render(
    app: &SpeechTranslateApp,
    t: FluentTheme,
    profile: &AsrEngineProfile,
    runtime: Option<&ModelRuntime>,
    cloud_testing: bool,
    cx: &mut Context<SpeechTranslateApp>,
) -> Div {
    let tab = profile.backend;
    let cloud = tab == AsrBackendTab::CloudOpenAi;
    let raw = app.asr_prof_args_input.read(cx).value().trim().to_owned();
    let error = st_asr::arguments::validate(tab, runtime, &raw).err();
    let show = app.show_asr_options;
    let label = match tab {
        AsrBackendTab::CloudOpenAi => "Request options",
        AsrBackendTab::WhisperCpp if st_asr::WHISPER_CPP_ENABLED => "Decoder options",
        _ => "CLI arguments",
    };
    let mut section = div()
        .locate(app, t, "asr-arguments")
        .flex()
        .flex_col()
        .gap(px(8.))
        .child(fluent_divider(t));

    if tab != AsrBackendTab::Kyutai {
        let toggle = fluent_btn(t, false)
            .id("asr-options-help")
            .debug_selector(|| "asr-options-help".into())
            .on_click(cx.listener(|this, _, _, cx| {
                this.show_asr_options = !this.show_asr_options;
                cx.notify();
            }))
            .child(if show {
                "Hide options"
            } else {
                "Supported options"
            });
        section = section.child(
            div()
                .debug_selector(|| "asr-runtime-args".into())
                .flex()
                .items_center()
                .gap(px(10.))
                .child(
                    div()
                        .w(px(110.))
                        .text_xs()
                        .text_color(t.text_secondary)
                        .child(label),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.))
                        .child(app.asr_prof_args_input.clone()),
                )
                .child(toggle),
        );
        if show {
            let options = st_asr::arguments::supported(tab, runtime);
            section = section.child(
                div()
                    .debug_selector(|| "asr-supported-options".into())
                    .bg(t.bg_control)
                    .rounded(px(4.))
                    .p(px(10.))
                    .text_xs()
                    .text_color(t.text_secondary)
                    .child(div().child("Options override matching controls in Live and Batch. Clear the field and save to reset."))
                    .child(div().mt(px(6.)).child(options)),
            );
        }
    }

    let mut controls = div().flex().items_center().gap(px(10.)).flex_wrap();
    if tab == AsrBackendTab::WhisperCpp {
        controls = controls.child(selector(app, t, profile.params.beam_size, true, cx));
    }
    if matches!(
        tab,
        AsrBackendTab::WhisperCpp | AsrBackendTab::OnnxLocal | AsrBackendTab::Qwen
    ) {
        controls = controls.child(selector(app, t, profile.params.cpu_threads, false, cx));
    }
    controls = controls.child(div().flex_1());
    if cloud {
        let guard = ActionGuard::check(
            !cloud_testing && error.is_none(),
            "Test the connection to the model endpoint",
            error
                .clone()
                .unwrap_or_else(|| "Connection test is already running".into()),
        );
        let test = guarded_btn(
            t,
            "asr-cloud-test",
            true,
            guard,
            cx.listener(|this, _, _, cx| {
                this.test_cloud_asr_connection(cx);
                cx.notify();
            }),
        );
        controls = controls.child(test.child(if cloud_testing {
            "Testing..."
        } else {
            "Test connection"
        }));
    }
    let guard = ActionGuard::check(
        error.is_none(),
        "Save settings for this profile",
        error.clone().unwrap_or_default(),
    );
    let save = guarded_btn(
        t,
        "asr-prof-save",
        !cloud,
        guard,
        cx.listener(|this, _, _, cx| {
            this.save_asr_profile_inputs(cx);
            cx.notify();
        }),
    );
    let message = div()
        .text_xs()
        .text_color(if error.is_some() {
            t.danger
        } else {
            t.text_muted
        })
        .child(error.unwrap_or_else(|| hint(tab, runtime).into()));
    section
        .child(message)
        .child(controls.child(save.child("Save Profile")))
}

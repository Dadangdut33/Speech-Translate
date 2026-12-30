//! Kept outside the scrolling settings body. The picker follows the active
//! profile, while the steps describe the profile being edited on this tab.
use super::*;
use crate::state::UiEvent;

pub(in crate::pages::settings) fn render(
    app: &mut SpeechTranslateApp,
    t: FluentTheme,
    cx: &mut Context<SpeechTranslateApp>,
) -> Div {
    let header = Header::snapshot(&app.state.lock());
    let tab = header.tab;
    div()
        .debug_selector(|| "asr-frozen-header".into())
        .w_full()
        .min_w(px(0.))
        .flex_shrink_0()
        .flex()
        .flex_col()
        .gap(px(6.))
        .pt(px(12.))
        .pl(px(16.))
        .pr(px(22.))
        .child(header.picker(app, t, cx))
        .child(tabs(tab, t, cx))
        .child(description(tab, &header.profile_name, t))
        .child(header.steps(t))
}

struct Header {
    tab: AsrBackendTab,
    options: Vec<DropdownOption>,
    label: String,
    profile_name: String,
    runtime: bool,
    model: bool,
    ready: bool,
    has_profile: bool,
    invalid_options: bool,
}

impl Header {
    fn snapshot(s: &crate::state::AppState) -> Self {
        let tab = s.settings_asr_tab;
        let available = s.ready_asr_profiles();
        let active = s.profiles.active_asr().map(|p| p.id.as_str());
        let options: Vec<_> = available
            .iter()
            .map(|p| {
                DropdownOption::simple(
                    p.id.clone(),
                    p.dropdown_label(),
                    Some(p.id.as_str()) == active,
                )
            })
            .collect();
        let label = available
            .iter()
            .find(|p| Some(p.id.as_str()) == active)
            .map(|p| p.dropdown_label())
            .unwrap_or_else(|| {
                if options.is_empty() {
                    "No ready profiles".into()
                } else {
                    "Select a ready profile".into()
                }
            });
        let mut matching = s.profiles.asr_profiles.iter().filter(|p| p.backend == tab);
        let edited = matching
            .clone()
            .find(|p| p.id == s.settings_selected_asr_profile_id)
            .or_else(|| matching.next());
        let runtime = edited.is_some_and(|p| {
            if tab == AsrBackendTab::CloudOpenAi {
                !p.base_url.trim().is_empty()
            } else {
                s.asr_profile_runtime_ready(p)
            }
        });
        let model = edited.is_some_and(|p| {
            if tab == AsrBackendTab::CloudOpenAi {
                !p.remote_model.trim().is_empty()
            } else {
                s.registry
                    .get(&p.model_id)
                    .is_some_and(|m| m.spec.kind == ModelKind::Asr && m.state.is_ready())
            }
        });
        let ready = edited.is_some_and(|p| available.iter().any(|r| r.id == p.id));
        Self {
            tab,
            options,
            label,
            profile_name: edited
                .map(|p| p.name.clone())
                .unwrap_or_else(|| "No profile".into()),
            runtime,
            model,
            ready,
            has_profile: edited.is_some(),
            invalid_options: edited
                .is_some_and(|p| s.validate_asr_options(p, &p.params.runtime_args).is_err()),
        }
    }

    fn steps(&self, t: FluentTheme) -> impl IntoElement + use<> {
        let Self {
            runtime,
            model,
            ready,
            has_profile,
            ..
        } = *self;
        let cloud = self.tab == AsrBackendTab::CloudOpenAi;
        let runtime_text = match (cloud, runtime) {
            (true, true) => "Endpoint configured",
            (true, false) => "Set an endpoint",
            (_, true) => "Runtime verified",
            (_, false) => "Select a ready runtime",
        };
        let model_text = match (cloud, model) {
            (true, true) => "Model configured",
            (true, false) => "Enter a model name",
            (_, true) => "Selected model installed",
            (_, false) => "Select an installed model",
        };
        let status = if !has_profile {
            "Add a profile below"
        } else if self.invalid_options {
            "Check profile options below"
        } else if ready {
            "Available in Live and Batch"
        } else if !runtime || !model {
            "Complete setup below"
        } else if cloud {
            "Test the connection"
        } else {
            "Check device and model"
        };
        let step =
            |number, title: &'static str, subtitle: &'static str, done: bool, active: bool| {
                SetupFlowStep {
                    number,
                    title: title.into(),
                    subtitle: subtitle.into(),
                    status: if done {
                        SetupStepStatus::Done
                    } else if active {
                        SetupStepStatus::Active
                    } else {
                        SetupStepStatus::Pending
                    },
                }
            };
        setup_flow_banner(
            t,
            vec![
                step(
                    1,
                    if cloud { "Endpoint" } else { "Runtime" },
                    runtime_text,
                    runtime,
                    true,
                ),
                step(2, "Models", model_text, model, runtime),
                step(
                    3,
                    if ready { "Ready" } else { "Not ready" },
                    status,
                    ready,
                    false,
                ),
            ],
        )
    }

    fn picker(
        &self,
        app: &SpeechTranslateApp,
        t: FluentTheme,
        cx: &mut Context<SpeechTranslateApp>,
    ) -> Div {
        let count = self.options.len();
        let options = self.options.clone();
        let trigger = combo_trigger(t, self.label.clone(), false)
            .id("asr-ready-profiles")
            .debug_selector(|| "asr-ready-profiles".into())
            .w_full()
            .when(count == 0, |d| d.opacity(0.6).cursor_default())
            .when(count > 0, |d| {
                d.on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, ev: &MouseDownEvent, win, cx| {
                        cx.stop_propagation();
                        let tx = this.state.lock().ui_tx.clone();
                        DropdownPopupWindow::open(
                            this.state.clone(),
                            DropdownRequest {
                                screen_origin: popup_anchor_below_click(win, ev.position, 360.),
                                width: 360.,
                                max_height: 300.,
                                searchable: true,
                                options: options.clone(),
                                on_select: Arc::new(move |id| {
                                    let _ = tx.send(UiEvent::SelectReadyAsr(id));
                                }),
                            },
                            cx,
                        );
                    }),
                )
            });
        let recommendations = fluent_btn(t, false)
            .id("asr-recommendations")
            .debug_selector(|| "asr-recommendations".into())
            .child(fluent_icon("cpu", 15., t.text_primary))
            .child("Model recommendations")
            .on_click(cx.listener(|this, _, _, cx| this.open_asr_recommendations(cx)));
        div()
            .flex()
            .items_center()
            .gap_2()
            .child(
                div()
                    .text_sm()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(t.text_primary)
                    .child(format!("Available profiles ({count})")),
            )
            .child(div().flex_1().min_w(px(0.)).child(trigger).locate(
                app,
                t,
                "active-asr-engine-profile",
            ))
            .child(
                div()
                    .flex_shrink_0()
                    .child(recommendations)
                    .locate(app, t, "recommendations"),
            )
    }
}

fn tabs(tab: AsrBackendTab, t: FluentTheme, cx: &mut Context<SpeechTranslateApp>) -> Div {
    div()
        .flex()
        .flex_wrap()
        .border_b_1()
        .border_color(t.border_subtle)
        .child(
            pivot_tab(t, "whisper.cpp", tab == AsrBackendTab::WhisperCpp)
                .id("asr-tab-wcpp")
                .on_click(cx.listener(|this, _, _, cx| {
                    switch_asr_tab(this, AsrBackendTab::WhisperCpp, cx);
                })),
        )
        .child(
            pivot_tab(t, "ONNX", tab == AsrBackendTab::OnnxLocal)
                .id("asr-tab-onnx")
                .on_click(cx.listener(|this, _, _, cx| {
                    switch_asr_tab(this, AsrBackendTab::OnnxLocal, cx);
                })),
        )
        .children(AsrBackendTab::SPEECH_ENGINES.map(|engine| {
            pivot_tab(t, engine.label(), tab == engine)
                .id(SharedString::from(format!("asr-tab-{engine:?}")))
                .on_click(cx.listener(move |this, _, _, cx| switch_asr_tab(this, engine, cx)))
        }))
        .child(
            pivot_tab(t, "Cloud", tab == AsrBackendTab::CloudOpenAi)
                .id("asr-tab-cloud")
                .on_click(cx.listener(|this, _, _, cx| {
                    switch_asr_tab(this, AsrBackendTab::CloudOpenAi, cx);
                })),
        )
}
fn description(tab: AsrBackendTab, profile_name: &str, t: FluentTheme) -> Div {
    let (title, description, source, url) = match tab {
        AsrBackendTab::WhisperCpp => (
            "whisper.cpp",
            "Port of OpenAI’s Whisper model in C/C++.",
            "ggml-org/whisper.cpp",
            "https://github.com/ggml-org/whisper.cpp",
        ),
        AsrBackendTab::OnnxLocal => (
            "ONNX ASR",
            "Choose a Sherpa build or pair its speech decoder with ONNX Runtime (CPU or GPU) in your profile.",
            "microsoft/onnxruntime",
            "https://github.com/microsoft/onnxruntime",
        ),
        AsrBackendTab::Qwen => (
            "Qwen3-ASR",
            "Supports language identification and speech recognition for 30 languages and 22 Chinese dialects.",
            "QwenLM/Qwen3-ASR",
            "https://github.com/QwenLM/Qwen3-ASR",
        ),
        AsrBackendTab::Kyutai => (
            "Kyutai STT",
            "A model for streaming speech-to-text optimized for real-time usage.",
            "kyutai-labs/delayed-streams-modeling",
            "https://github.com/kyutai-labs/delayed-streams-modeling",
        ),
        AsrBackendTab::Trit => (
            "Trit",
            "Offline speech-to-text and text-to-speech engine written in Rust.",
            "Hi9841/trit",
            "https://github.com/Hi9841/trit",
        ),
        AsrBackendTab::CloudOpenAi => (
            "Cloud / OpenAI-Compatible STT/ASR API",
            "Transcribe audio using a self-hosted or OpenAI-compatible speech API.",
            "OpenAI speech-to-text guide",
            "https://platform.openai.com/docs/guides/speech-to-text",
        ),
    };
    group_box(t)
        .py(px(6.0))
        .w_full()
        .min_w(px(0.0))
        .border_l_2()
        .border_color(t.border_subtle)
        .flex()
        .flex_col()
        .gap(px(2.0))
        .child(
            div()
                .w_full()
                .min_w(px(0.0))
                .flex()
                .items_start()
                .gap(px(10.0))
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.0))
                        .text_sm()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(t.text_primary)
                        .truncate()
                        .child(format!("{title} · {profile_name}")),
                )
                .child(
                    div()
                        .id("asr-engine-source")
                        .debug_selector(|| "asr-engine-source".into())
                        .flex()
                        .items_center()
                        .gap(px(5.0))
                        .text_xs()
                        .text_color(t.accent)
                        .cursor_pointer()
                        .hover(move |style| style.text_color(t.accent_hover))
                        .on_click(move |_, _, cx| cx.open_url(url))
                        .child(fluent_icon("globe", 12.0, t.accent))
                        .child(source),
                ),
        )
        .child(
            div()
                .w_full()
                .min_w(px(0.0))
                .text_xs()
                .text_color(t.text_secondary)
                .child(description),
        )
}

//! Offline translation profiles are edited independently of the active translator.
mod models;
use super::*;
use crate::state::{AppState, InfoSeverity};
use st_core::{ComputeDevice, NmtOfflineSettings};
use st_models::nmt;

fn selected(s: &AppState) -> Option<&TranslatorProfile> {
    s.profiles
        .translator_profiles
        .iter()
        .filter(|p| p.tab == TranslatorTab::OfflineOnnxNmt)
        .max_by_key(|p| p.id == s.settings_selected_tl_profile_id)
}

pub(super) fn sync_tester(s: &mut AppState, activate: bool) {
    let Some(p) = selected(s) else { return };
    let cfg = p.nmt_settings(&s.config.nmt_offline);
    let spec = s.registry.spec(&cfg.model_id).cloned();
    let pair = spec.as_ref().and_then(nmt::pair);
    super::select_local(s, TranslatorTab::OfflineOnnxNmt, pair, activate);
}

fn update_options(s: &mut AppState, update: impl FnOnce(&mut NmtOfflineSettings)) {
    let id = s.settings_selected_tl_profile_id.clone();
    if let Some(p) = s
        .profiles
        .translator_profiles
        .iter_mut()
        .find(|p| p.id == id && p.tab == TranslatorTab::OfflineOnnxNmt)
    {
        let mut cfg = p.nmt_settings(&s.config.nmt_offline);
        update(&mut cfg);
        p.model = cfg.model_id.clone();
        p.nmt = Some(cfg);
        s.mark_save_dirty();
        s.notify_ui();
    }
}

fn select_profile(s: &mut AppState, id: String) {
    s.settings_selected_tl_profile_id = id;
    sync_tester(s, false);
}

fn create(s: &mut AppState, copy: bool) {
    let Some(source) = selected(s) else { return };
    let source_id = source.id.clone();
    let mut cfg = source.nmt_settings(&s.config.nmt_offline);
    let name = if copy {
        None
    } else {
        cfg = NmtOfflineSettings::default();
        let mut n = 1;
        while s
            .profiles
            .translator_profiles
            .iter()
            .any(|p| p.name == format!("Profile {n}"))
        {
            n += 1;
        }
        Some(format!("Profile {n}"))
    };
    let Ok(copy) = s.profiles.duplicate_translator_profile(&source_id) else {
        return;
    };
    let id = copy.id;
    if let Some(profile) = s
        .profiles
        .translator_profiles
        .iter_mut()
        .find(|p| p.id == id)
    {
        if let Some(name) = name {
            profile.name = name;
        }
        profile.model = cfg.model_id.clone();
        profile.nmt = Some(cfg);
    }
    select_profile(s, id);
    s.mark_save_dirty();
}

fn delete(s: &mut AppState) {
    let Some(profile) = selected(s) else { return };
    let id = profile.id.clone();
    let message = format!("Delete “{}”? Downloaded models will be kept.", profile.name);
    s.request_confirm(
        "Delete Offline NMT profile?",
        message,
        "Delete",
        true,
        move |s| {
            let Some(next) = s
                .profiles
                .translator_profiles
                .iter()
                .find(|p| p.tab == TranslatorTab::OfflineOnnxNmt && p.id != id)
                .map(|p| p.id.clone())
            else {
                return;
            };
            let active = s.profiles.active_translator_profile_id == id;
            if let Err(e) = s.profiles.delete_translator_profile(&id) {
                s.set_notice(InfoSeverity::Error, e.to_string());
                return;
            }
            if active {
                s.profiles.active_translator_profile_id = next.clone();
                s.apply_active_nmt_pair();
            }
            select_profile(s, next);
            s.mark_save_dirty();
        },
    );
}

fn show_runtime(s: &mut AppState, gpu: bool) {
    let pack = if gpu { "onnx-gpu" } else { "onnx-cpu" };
    s.selected_runtime_cards
        .insert("nmt:onnx".into(), pack.into());
    s.expanded_runtime_packs.insert(pack.into());
}
fn uses_gpu(cfg: &NmtOfflineSettings) -> bool {
    !matches!(cfg.compute_device, ComputeDevice::Auto | ComputeDevice::Cpu)
}

fn profiles(
    app: &mut SpeechTranslateApp,
    t: FluentTheme,
    profile: &TranslatorProfile,
    all: &[TranslatorProfile],
    ready: bool,
    gpu: bool,
    cx: &mut Context<SpeechTranslateApp>,
) -> Div {
    if app.last_nmt_profile != profile.id {
        show_runtime(&mut app.state.lock(), gpu);
        app.last_nmt_profile = profile.id.clone();
        app.tl_prof_name_input
            .update(cx, |i, cx| i.set_value(profile.name.clone(), cx));
    }
    let (active, legacy) = {
        let s = app.state.lock();
        (
            s.profiles.active_translator_profile_id.clone(),
            s.config.nmt_offline.clone(),
        )
    };
    let options = all
        .iter()
        .map(|p| {
            let label = if p.id == active {
                format!("{} · Active", p.name)
            } else {
                p.name.clone()
            };
            let device = if uses_gpu(&p.nmt_settings(&legacy)) {
                "GPU"
            } else {
                "CPU"
            };
            DropdownOption::simple(
                p.id.clone(),
                format!("{label} · {device}"),
                p.id == profile.id,
            )
        })
        .collect::<Vec<_>>();
    let picker = combo_trigger(t, profile.name.clone(), false)
        .id("nmt-profile-picker")
        .debug_selector(|| "nmt-profile-picker".into())
        .flex_1()
        .min_w(px(165.))
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(move |this, ev: &MouseDownEvent, win, cx| {
                cx.stop_propagation();
                let state = this.state.clone();
                DropdownPopupWindow::open(
                    state.clone(),
                    DropdownRequest {
                        screen_origin: popup_anchor_below_click(win, ev.position, 310.),
                        width: 310.,
                        max_height: 290.,
                        searchable: options.len() > 5,
                        options: options.clone(),
                        on_select: Arc::new(move |id| select_profile(&mut state.lock(), id)),
                    },
                    cx,
                );
            }),
        );
    let add = |id: &'static str, label: &'static str, copy: bool| {
        fluent_btn(t, false)
            .id(id)
            .debug_selector(move || id.into())
            .on_click(cx.listener(move |this, _, _, cx| {
                create(&mut this.state.lock(), copy);
                cx.notify();
            }))
            .child(fluent_icon(
                if copy { "copy" } else { "plus" },
                12.,
                t.text_primary,
            ))
            .child(label)
    };
    let remove = guarded_btn(
        t,
        "nmt-profile-delete",
        false,
        ActionGuard::check(
            all.len() > 1,
            "Delete this profile",
            "Keep at least one NMT profile",
        ),
        cx.listener(|this, _, _, cx| {
            delete(&mut this.state.lock());
            cx.notify();
        }),
    )
    .debug_selector(|| "nmt-profile-delete".into())
    .child("Delete");
    let name = app.tl_prof_name_input.read(cx).value().trim().to_owned();
    let save = guarded_btn(
        t,
        "nmt-profile-save",
        false,
        ActionGuard::check(
            !name.is_empty(),
            "Save the profile name",
            "Enter a profile name",
        ),
        cx.listener(move |this, _, _, cx| {
            let mut s = this.state.lock();
            let id = s.settings_selected_tl_profile_id.clone();
            if let Some(p) = s
                .profiles
                .translator_profiles
                .iter_mut()
                .find(|p| p.id == id && p.tab == TranslatorTab::OfflineOnnxNmt)
            {
                p.name = name.clone();
                s.mark_save_dirty();
                s.set_notice(InfoSeverity::Success, "Saved Offline NMT profile.");
            }
            drop(s);
            cx.notify();
        }),
    )
    .debug_selector(|| "nmt-profile-save".into())
    .child("Save name");
    let activate = guarded_btn(
        t,
        "nmt-use",
        true,
        ActionGuard::check(
            ready,
            "Use this profile for live and batch translation",
            "Install the runtime and selected model first",
        ),
        cx.listener(|this, _, _, cx| {
            sync_tester(&mut this.state.lock(), true);
            cx.notify();
        }),
    )
    .child("Use profile");
    let toggle = |id: &'static str, label: &'static str, use_gpu: bool| {
        fluent_btn(t, gpu == use_gpu)
            .id(id)
            .debug_selector(move || id.into())
            .on_click(cx.listener(move |this, _, _, cx| {
                {
                    let mut s = this.state.lock();
                    update_options(&mut s, |cfg| {
                        cfg.compute_device = if use_gpu {
                            ComputeDevice::Gpu
                        } else {
                            ComputeDevice::Cpu
                        }
                    });
                    show_runtime(&mut s, use_gpu);
                }
                cx.notify();
            }))
            .child(label)
    };
    let device = div()
        .flex()
        .gap(px(6.))
        .items_center()
        .child(
            div()
                .text_xs()
                .text_color(t.text_secondary)
                .child("Compute device"),
        )
        .child(toggle("nmt-dev-cpu", "CPU", false))
        .child(toggle("nmt-dev-gpu", "GPU", true));
    group_box(t)
        .flex()
        .flex_col()
        .gap(px(8.))
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(8.))
                .child(fluent_icon("translate", 15., t.accent))
                .child(
                    div()
                        .text_sm()
                        .font_weight(FontWeight::SEMIBOLD)
                        .child("Offline NMT profiles"),
                )
                .when(profile.id == active, |d| {
                    d.child(badge(t.success_bg, t.success, "Active"))
                })
                .child(div().flex_1())
                .child(device),
        )
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(6.))
                .child(picker)
                .child(add("nmt-profile-add", "Add", false))
                .child(add("nmt-profile-copy", "Duplicate", true))
                .child(remove),
        )
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(6.))
                .child(div().text_xs().child("Profile name"))
                .child(div().flex_1().child(app.tl_prof_name_input.clone()))
                .child(save)
                .child(activate),
        )
}

pub(super) fn steps(app: &SpeechTranslateApp, t: FluentTheme) -> impl IntoElement + use<> {
    let (name, runtime_ready, installed, checking) = {
        let s = app.state.lock();
        let profile = selected(&s);
        let cfg = profile
            .map(|p| p.nmt_settings(&s.config.nmt_offline))
            .unwrap_or_default();
        let runtime = match cfg.compute_device {
            ComputeDevice::Auto | ComputeDevice::Cpu => s.onnx_runtime_ready(),
            _ => s
                .runtime_packs
                .iter()
                .any(|p| p.id == "onnx-gpu" && p.ready),
        };
        let files = s.nmt_files.as_ref().and_then(|(_, files)| files.as_ref());
        (
            profile.map(|p| p.name.clone()).unwrap_or_default(),
            runtime,
            files.is_some_and(|ids| ids.contains(&cfg.model_id)),
            files.is_none(),
        )
    };
    let ready = installed && runtime_ready;
    let step = |number, title: &str, subtitle: &str, done, active| SetupFlowStep {
        number,
        title: title.to_owned().into(),
        subtitle: subtitle.to_owned().into(),
        status: if done {
            SetupStepStatus::Done
        } else if active {
            SetupStepStatus::Active
        } else {
            SetupStepStatus::Pending
        },
    };
    setup_flow_banner(
        t,
        vec![
            step(
                1,
                "Runtime",
                if runtime_ready {
                    "Runtime verified"
                } else {
                    "Install ONNX Runtime"
                },
                runtime_ready,
                true,
            ),
            step(
                2,
                "Models",
                if checking {
                    "Checking files…"
                } else if installed {
                    "Selected model installed"
                } else {
                    "Download or select a model"
                },
                installed,
                runtime_ready,
            ),
            step(
                3,
                if ready { "Ready" } else { "Not ready" },
                &name,
                ready,
                false,
            ),
        ],
    )
}

pub(super) fn render_nmt_tab(
    app: &mut SpeechTranslateApp,
    t: FluentTheme,
    profile: &TranslatorProfile,
    all: &[TranslatorProfile],
    cx: &mut Context<SpeechTranslateApp>,
) -> Div {
    if app.last_nmt_profile.is_empty() && app.catalog_online {
        models::refresh(app, false);
    }
    let (cfg, cpu_ready, gpu_ready) = {
        let mut s = app.state.lock();
        if s.settings_selected_tl_profile_id != profile.id {
            select_profile(&mut s, profile.id.clone());
        }
        (
            profile.nmt_settings(&s.config.nmt_offline),
            s.onnx_runtime_ready(),
            s.runtime_packs
                .iter()
                .any(|p| p.id == "onnx-gpu" && p.ready),
        )
    };
    let gpu = uses_gpu(&cfg);
    let runtime_ready = if gpu { gpu_ready } else { cpu_ready };
    let (models, installed) = models::render(app, t, &cfg, cx);
    let ready = runtime_ready && installed;
    let beam = decode_option(t, true, cfg.beam_size, &[1, 2, 3, 4, 5], cx);
    let limit = decode_option(t, false, cfg.max_output_length, &[128, 256, 512, 1024], cx);
    let decoding = setting_card(
        t,
        "sliders",
        "Decoding parameters",
        "Beam 1 is fastest. Higher values compare more translations.",
        div().flex().gap(px(8.)).child(beam).child(limit),
    )
    .locate(app, t, "decoding-parameters");
    div()
        .flex()
        .flex_col()
        .gap(px(10.))
        .child(profiles(app, t, profile, all, ready, gpu, cx))
        .child(crate::pages::runtimes_ui::render_runtime_packs_section(
            app,
            t,
            Some("onnx"),
            "nmt",
            false,
            cx,
        ))
        .child(models)
        .child(decoding)
}
fn decode_option(
    t: FluentTheme,
    beam: bool,
    current: u32,
    values: &'static [u32],
    cx: &mut Context<SpeechTranslateApp>,
) -> Stateful<Div> {
    let label = move |v| {
        if beam {
            format!("Beam {v}")
        } else {
            format!("{v} tokens")
        }
    };
    combo_trigger(t, label(current), false)
        .id(if beam { "nmt-beam-cb" } else { "nmt-maxlen-cb" })
        .w(px(120.0))
        .h(px(28.0))
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(move |this, ev: &MouseDownEvent, win, cx| {
                cx.stop_propagation();
                let state = this.state.clone();
                let options = values
                    .iter()
                    .map(|&v| DropdownOption::simple(v.to_string(), label(v), v == current))
                    .collect();
                DropdownPopupWindow::open(
                    state.clone(),
                    DropdownRequest {
                        screen_origin: popup_anchor_below_click(win, ev.position, 140.0),
                        width: 140.0,
                        max_height: 220.0,
                        searchable: false,
                        options,
                        on_select: Arc::new(move |value| {
                            if let Ok(v) = value.parse::<u32>() {
                                let mut s = state.lock();
                                update_options(&mut s, |cfg| {
                                    if beam {
                                        cfg.beam_size = v
                                    } else {
                                        cfg.max_output_length = v
                                    }
                                });
                                s.notify_ui();
                            }
                        }),
                    },
                    cx,
                );
            }),
        )
}

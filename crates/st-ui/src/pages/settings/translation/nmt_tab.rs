use super::super::super::settings_search::Locate;
use super::super::{ModelAction, confirm_model_action};
use crate::app_view::SpeechTranslateApp;
use crate::dropdown_window::{
    DropdownOption, DropdownPopupWindow, DropdownRequest, popup_anchor_below_click,
};
use crate::fluent::*;
use gpui::*;
use st_core::{ComputeDevice, NmtOfflineSettings, TranslatorTab};
use st_models::nmt::{MODELS, Model};
use std::path::Path;
use std::sync::Arc;

fn files_ready(app: &SpeechTranslateApp, dir: &Path) -> Option<bool> {
    let state = app.state.clone();
    let rt = {
        let mut s = state.lock();
        if let Some((path, ready)) = &s.nmt_files
            && path == dir
        {
            return *ready;
        }
        s.nmt_files = Some((dir.to_owned(), None));
        s.tokio_rt.clone()
    };
    let dir = dir.to_owned();
    rt.spawn_blocking(move || {
        let ready = st_models::nmt::missing_file(&dir).is_none();
        let mut s = state.lock();
        if let Some((path, value)) = &mut s.nmt_files
            && *path == dir
        {
            *value = Some(ready);
            s.notify_ui();
        }
    });
    None
}

fn choose_model(s: &mut crate::state::AppState, model: &Model, activate: bool) {
    s.config.nmt_offline.model_id = model.id.into();
    s.mark_save_dirty();
    for p in &mut s.profiles.translator_profiles {
        if p.tab == TranslatorTab::OfflineOnnxNmt && p.id == "nmt-nllb-600m" {
            p.model = model.id.into();
            p.name = model.name.into();
        }
    }
    super::select_local(s, TranslatorTab::OfflineOnnxNmt, model.pair, activate);
}

pub(super) fn render_nmt_tab(
    app: &mut SpeechTranslateApp,
    t: FluentTheme,
    cfg: &NmtOfflineSettings,
    models_dir: &Path,
    cx: &mut Context<SpeechTranslateApp>,
) -> Div {
    let gpu = !matches!(cfg.compute_device, ComputeDevice::Cpu | ComputeDevice::Auto);
    let (cpu_ready, gpu_ready, downloading) = {
        let s = app.state.lock();
        (
            s.onnx_runtime_ready(),
            s.runtime_packs
                .iter()
                .any(|p| p.id == "onnx-gpu" && p.ready),
            s.download_cancels.contains_key(&cfg.model_id),
        )
    };
    let selected = MODELS.iter().find(|m| m.id == cfg.model_id);
    let dir = selected.map_or_else(|| models_dir.to_owned(), |m| models_dir.join(m.id));
    let installed = selected.and_then(|_| files_ready(app, &dir));
    let runtime_ready = if gpu { gpu_ready } else { cpu_ready };
    let device = |id: &'static str,
                  label: &'static str,
                  active: bool,
                  ready: bool,
                  device: ComputeDevice,
                  cx: &mut Context<SpeechTranslateApp>| {
        guarded_btn(
            t,
            id,
            active,
            ActionGuard::check(
                ready,
                format!("Translate on {label}"),
                format!("Install ONNX Runtime ({label}) first"),
            ),
            cx.listener(move |this, _, _, cx| {
                {
                    let mut s = this.state.lock();
                    s.config.nmt_offline.compute_device = device.clone();
                    s.mark_save_dirty();
                }
                cx.notify();
            }),
        )
        .child(label)
    };
    let controls = div()
        .flex()
        .gap(px(6.0))
        .child(device(
            "nmt-dev-cpu",
            "CPU",
            !gpu,
            cpu_ready,
            ComputeDevice::Cpu,
            cx,
        ))
        .child(device(
            "nmt-dev-gpu",
            "GPU",
            gpu,
            gpu_ready,
            ComputeDevice::Gpu,
            cx,
        ));

    let picker = combo_trigger(
        t,
        selected.map_or("Choose a supported model", |m| m.name),
        false,
    )
    .id("nmt-model-cb")
    .w(px(270.0))
    .h(px(28.0))
    .on_mouse_down(
        MouseButton::Left,
        cx.listener(|this, ev: &MouseDownEvent, win, cx| {
            cx.stop_propagation();
            let state = this.state.clone();
            let current = state.lock().config.nmt_offline.model_id.clone();
            let options = MODELS
                .iter()
                .map(|m| {
                    DropdownOption::simple(
                        m.id,
                        format!("{} · {} MB", m.name, m.mb),
                        m.id == current,
                    )
                })
                .collect();
            DropdownPopupWindow::open(
                state.clone(),
                DropdownRequest {
                    screen_origin: popup_anchor_below_click(win, ev.position, 350.0),
                    width: 350.0,
                    max_height: 300.0,
                    searchable: true,
                    options,
                    on_select: Arc::new(move |id| {
                        if let Some(model) = MODELS.iter().find(|m| m.id == id) {
                            choose_model(&mut state.lock(), model, false);
                        }
                    }),
                },
                cx,
            );
        }),
    );
    let folder = fluent_btn(t, false)
        .id("nmt-open-dir")
        .h(px(28.0))
        .on_click(move |_, _, _| {
            let dir = dir.clone();
            std::thread::spawn(move || {
                let _ = std::fs::create_dir_all(&dir);
                let _ = open::that(dir);
            });
        })
        .child("Open folder");

    let status = match (selected, installed) {
        (None, _) => {
            "Select a supported model. For English to Japanese, use NLLB-200 or M2M-100.".into()
        }
        _ if downloading => "Downloading model files. See Setup log for progress.".into(),
        (_, None) => "Checking model files…".into(),
        (Some(m), Some(false)) => format!(
            "Download the encoder, decoder, tokenizer and configuration ({} MB).",
            m.mb
        ),
        _ if !runtime_ready => {
            "Install the selected ONNX runtime above or switch compute device.".into()
        }
        (Some(m), _) if m.pair.is_some() => {
            "Ready. Use pair sets the source and target languages.".into()
        }
        _ => "Ready. Choose the source and target languages in the tester below.".to_string(),
    };
    let id = cfg.model_id.clone();
    let manage = guarded_btn(
        t,
        "nmt-download",
        installed == Some(false),
        ActionGuard::check(
            installed.is_some() || downloading,
            "Manage local model files",
            "Choose a supported model and wait for the file check",
        ),
        cx.listener(move |this, _, _, cx| {
            if downloading {
                if let Some(c) = this.state.lock().download_cancels.get(&id) {
                    c.cancel();
                }
            } else {
                let action = if installed == Some(true) {
                    ModelAction::DeleteWeights
                } else {
                    ModelAction::Download
                };
                confirm_model_action(this, &id, action);
            }
            cx.notify();
        }),
    )
    .child(if downloading {
        "Cancel"
    } else if installed == Some(true) {
        "Delete"
    } else {
        "Download"
    });
    let use_model = guarded_btn(
        t,
        "nmt-use",
        true,
        ActionGuard::check(
            installed == Some(true) && runtime_ready && !downloading,
            "Use for live and batch translation",
            "Install the runtime and model first",
        ),
        cx.listener(move |this, _, _, cx| {
            if let Some(model) = selected {
                choose_model(&mut this.state.lock(), model, true);
            }
            cx.notify();
        }),
    )
    .child(if selected.is_some_and(|m| m.pair.is_some()) {
        "Use pair"
    } else {
        "Use"
    });

    let beam = decode_option(t, true, cfg.beam_size, &[1, 2, 3, 4, 5], cx);
    let limit = decode_option(t, false, cfg.max_output_length, &[128, 256, 512, 1024], cx);
    div().flex().flex_col().gap(px(10.0))
        .child(crate::pages::runtimes_ui::render_runtime_packs_section(app,t,Some("onnx"),"nmt",false,cx))
        .child(setting_card(t,"cpu","Compute device","Choose CPU or a compatible GPU runtime.",controls))
        .child(setting_card(t,"translate","Local NMT model","NLLB and M2M support multiple languages. Opus-MT models translate one direction.",
            div().flex().gap(px(6.0)).child(picker).child(folder)).locate(app,t,"local-nmt-model"))
        .child(setting_card(t,"download","Model files",status,div().flex().gap(px(6.0)).child(manage).child(use_model)))
        .child(setting_card(t,"sliders","Decoding parameters","Use a beam of 1 for faster previews. Higher values compare more candidate translations.",
            div().flex().gap(px(8.0)).child(beam).child(limit)).locate(app,t,"decoding-parameters"))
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
                                if beam {
                                    s.config.nmt_offline.beam_size = v;
                                } else {
                                    s.config.nmt_offline.max_output_length = v;
                                }
                                s.mark_save_dirty();
                                s.notify_ui();
                            }
                        }),
                    },
                    cx,
                );
            }),
        )
}

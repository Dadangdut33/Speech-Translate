use super::super::super::settings_search::Locate;
use crate::app_view::SpeechTranslateApp;
use crate::dropdown_window::{
    DropdownOption, DropdownPopupWindow, DropdownRequest, popup_anchor_below_click,
};
use crate::fluent::*;
use gpui::prelude::FluentBuilder;
use gpui::*;
use st_core::ComputeDevice;
use std::path::Path;
use std::sync::Arc;

pub(super) fn render_nmt_tab(
    app: &mut SpeechTranslateApp,
    t: FluentTheme,
    nmt_cfg: &st_core::NmtOfflineSettings,
    models_dir: &Path,
    cx: &mut Context<SpeechTranslateApp>,
) -> Div {
    div()
        .flex()
        .flex_col()
        .gap(px(10.0))
        // ---- TAB 2: OFFLINE ONNX NMT (100% LOCAL — NO BASE URL, NO API KEY!) ----
        .when(true, |d| {
            let is_gpu = !matches!(nmt_cfg.compute_device, ComputeDevice::Cpu);
            let (onnx_cpu_ready, onnx_gpu_ready) = {
                let s = app.state.lock();
                let cpu = st_asr::ONNX_ENABLED
                    || s.runtime_packs
                        .iter()
                        .any(|p| p.backend == "onnx" && p.ready);
                let gpu = s
                    .runtime_packs
                    .iter()
                    .any(|p| p.id == "onnx-gpu" && p.ready);
                (cpu, gpu)
            };
            let nmt_dir = models_dir.to_path_buf();
            let nmt_models = [
                (
                    "onnx-nllb-200-distilled-600m",
                    "NLLB-200 Distilled 600M (200 langs, INT8)",
                ),
                ("onnx-opus-mt-en-ja", "Opus-MT English -> Japanese (ONNX)"),
                ("onnx-opus-mt-ja-en", "Opus-MT Japanese -> English (ONNX)"),
                ("onnx-opus-mt-en-id", "Opus-MT English -> Indonesian (ONNX)"),
                ("onnx-m2m100-418m-int8", "M2M-100 418M Multilingual (INT8)"),
            ];
            let cur_nmt_lbl = nmt_models
                .iter()
                .find(|(id, _)| *id == nmt_cfg.model_id)
                .map(|(_, l)| (*l).to_string())
                .unwrap_or_else(|| nmt_cfg.model_id.clone());

            d.child(
                group_box(t)
                    .flex()
                    .flex_col()
                    .gap(px(8.0))
                    .child(
                        div()
                            .text_xs()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(t.text_primary)
                            .child("Compute Device"),
                    )
                    .child(
                        div()
                            .flex()
                            .gap(px(6.0))
                            .child(
                                guarded_btn(
                                    t,
                                    "nmt-dev-cpu",
                                    !is_gpu,
                                    ActionGuard::check(
                                        onnx_cpu_ready,
                                        "Run local NMT on CPU",
                                        "Install ONNX Runtime (CPU) first",
                                    ),
                                    cx.listener(|this, _, _, cx| {
                                        let mut s = this.state.lock();
                                        s.config.nmt_offline.compute_device = ComputeDevice::Cpu;
                                        s.save_all();
                                        cx.notify();
                                    }),
                                )
                                .flex_1()
                                .justify_center()
                                .child("CPU"),
                            )
                            .child(
                                guarded_btn(
                                    t,
                                    "nmt-dev-gpu",
                                    is_gpu,
                                    ActionGuard::check(
                                        onnx_gpu_ready,
                                        "Run local NMT on GPU",
                                        "Install ONNX Runtime (GPU) first",
                                    ),
                                    cx.listener(|this, _, _, cx| {
                                        let mut s = this.state.lock();
                                        s.config.nmt_offline.compute_device = ComputeDevice::Gpu;
                                        s.save_all();
                                        cx.notify();
                                    }),
                                )
                                .flex_1()
                                .justify_center()
                                .child("GPU (ONNX)"),
                            ),
                    ),
            )
            .child(
                setting_card(
                    t,
                    "cpu",
                    "Local NMT Model",
                    format!("Weights folder: {}", nmt_dir.display()),
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.0))
                        .child(
                            combo_trigger(t, cur_nmt_lbl, false)
                                .id("nmt-model-cb")
                                .w(px(270.0))
                                .h(px(28.0))
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(move |this, ev: &MouseDownEvent, win, cx| {
                                        cx.stop_propagation();
                                        let cur =
                                            this.state.lock().config.nmt_offline.model_id.clone();
                                        let opts = nmt_models
                                            .iter()
                                            .map(|(id, l)| {
                                                DropdownOption::simple(*id, *l, *id == cur)
                                            })
                                            .collect();
                                        let st = this.state.clone();
                                        let st_cb = st.clone();
                                        DropdownPopupWindow::open(
                                            st,
                                            DropdownRequest {
                                                screen_origin: popup_anchor_below_click(
                                                    win,
                                                    ev.position,
                                                    300.0,
                                                ),
                                                width: 300.0,
                                                max_height: 240.0,
                                                searchable: true,
                                                options: opts,
                                                on_select: Arc::new(move |val| {
                                                    let mut s = st_cb.lock();
                                                    s.config.nmt_offline.model_id = val;
                                                    s.save_all();
                                                }),
                                            },
                                            cx,
                                        );
                                    }),
                                ),
                        )
                        .child(
                            fluent_btn(t, false)
                                .id("nmt-open-dir")
                                .h(px(28.0))
                                .on_click(move |_, _, _| {
                                    let _ = std::fs::create_dir_all(&nmt_dir);
                                    let _ = open::that(&nmt_dir);
                                })
                                .child("Open folder"),
                        ),
                )
                .locate(app, t, "local-nmt-model"),
            )
            .child(
                setting_card(
                    t,
                    "sliders",
                    "Decoding Parameters",
                    "Tune beam search width and maximum output token length for offline NMT.",
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .child(
                            combo_trigger(t, format!("Beam {}", nmt_cfg.beam_size), false)
                                .id("nmt-beam-cb")
                                .w(px(110.0))
                                .h(px(28.0))
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(move |this, ev: &MouseDownEvent, win, cx| {
                                        cx.stop_propagation();
                                        let cur = this.state.lock().config.nmt_offline.beam_size;
                                        let opts = (1..=5u32)
                                            .map(|b| {
                                                DropdownOption::simple(
                                                    b.to_string(),
                                                    format!("Beam {b}"),
                                                    b == cur,
                                                )
                                            })
                                            .collect();
                                        let st = this.state.clone();
                                        let st_cb = st.clone();
                                        DropdownPopupWindow::open(
                                            st,
                                            DropdownRequest {
                                                screen_origin: popup_anchor_below_click(
                                                    win,
                                                    ev.position,
                                                    140.0,
                                                ),
                                                width: 140.0,
                                                max_height: 200.0,
                                                searchable: false,
                                                options: opts,
                                                on_select: Arc::new(move |val| {
                                                    if let Ok(v) = val.parse::<u32>() {
                                                        let mut s = st_cb.lock();
                                                        s.config.nmt_offline.beam_size = v;
                                                        s.save_all();
                                                    }
                                                }),
                                            },
                                            cx,
                                        );
                                    }),
                                ),
                        )
                        .child(
                            combo_trigger(
                                t,
                                format!("{} tokens", nmt_cfg.max_output_length),
                                false,
                            )
                            .id("nmt-maxlen-cb")
                            .w(px(120.0))
                            .h(px(28.0))
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |this, ev: &MouseDownEvent, win, cx| {
                                    cx.stop_propagation();
                                    let cur =
                                        this.state.lock().config.nmt_offline.max_output_length;
                                    let opts = [128u32, 256, 512, 1024]
                                        .into_iter()
                                        .map(|m| {
                                            DropdownOption::simple(
                                                m.to_string(),
                                                format!("{m} tokens"),
                                                m == cur,
                                            )
                                        })
                                        .collect();
                                    let st = this.state.clone();
                                    let st_cb = st.clone();
                                    DropdownPopupWindow::open(
                                        st,
                                        DropdownRequest {
                                            screen_origin: popup_anchor_below_click(
                                                win,
                                                ev.position,
                                                150.0,
                                            ),
                                            width: 150.0,
                                            max_height: 200.0,
                                            searchable: false,
                                            options: opts,
                                            on_select: Arc::new(move |val| {
                                                if let Ok(v) = val.parse::<u32>() {
                                                    let mut s = st_cb.lock();
                                                    s.config.nmt_offline.max_output_length = v;
                                                    s.save_all();
                                                }
                                            }),
                                        },
                                        cx,
                                    );
                                }),
                            ),
                        ),
                )
                .locate(app, t, "decoding-parameters"),
            )
        })
}

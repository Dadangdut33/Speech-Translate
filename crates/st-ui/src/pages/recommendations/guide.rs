//! Display the readings used for this comparison, including missing values.
use super::{Workload, mib};
use crate::{app_view::SpeechTranslateApp, fluent::*, state::AppState};
use gpui::{prelude::FluentBuilder, *};
use st_models::RuntimeAccelerator;

struct DeviceLoad {
    label: &'static str,
    name: String,
    load: Option<u8>,
    memory: String,
    budget: Option<u64>,
}

pub(super) struct GuideInfo {
    pub checking: bool,
    pub prefer_cpu: bool,
    pub block: Option<&'static str>,
    keep_gpu_free: bool,
    devices: Vec<DeviceLoad>,
    sample: &'static str,
    failed: bool,
    slow: bool,
    feedback: String,
}

impl GuideInfo {
    pub fn new(s: &AppState, w: &Workload) -> Self {
        let data = &s.recommendation_data;
        let hw = w.hw;
        let gpu = hw.primary_gpu();
        let gpu_peak = gpu.and_then(|g| g.compute_util_pct);
        let sample = if data.failed {
            "Load check unavailable. Showing the last snapshot."
        } else if w.cpu_peak.is_some() {
            "Peak usage across four samples"
        } else {
            "Latest snapshot"
        };
        let mut devices = vec![DeviceLoad {
            label: "CPU",
            name: format!("{} · {} threads", hw.cpu_brand, hw.cpu_cores),
            load: w.cpu_peak,
            memory: free_memory(hw.ram_total_mb, hw.ram_used_mb, "RAM"),
            budget: Some(w.ram_budget()),
        }];
        if let Some(g) = gpu {
            let shared = g.accelerator == RuntimeAccelerator::Metal;
            let memory = if shared {
                "Shares system RAM".into()
            } else {
                g.vram_total_mb
                    .zip(g.vram_used_mb)
                    .map(|(total, used)| free_memory(total, used, "VRAM"))
                    .unwrap_or_else(|| "Free VRAM unavailable".into())
            };
            devices.push(DeviceLoad {
                label: "GPU",
                name: g.name.clone(),
                load: gpu_peak,
                memory,
                budget: if shared { None } else { w.gpu_budget() },
            });
        }
        let slow = w.pace.as_ref().is_some_and(|p| p.slow());
        let feedback = if let Some(p) = &w.pace {
            let model = s
                .registry
                .spec(p.model)
                .map(|s| s.display_name.as_str())
                .unwrap_or(p.model);
            let verdict = if p.chunks < 5 {
                "Collecting timings."
            } else if slow {
                "Try a lighter model for live capture."
            } else {
                "Keeping up with speech."
            };
            format!(
                "{verdict} {model} on {} · {} phrases · 75th percentile {} ms, {:.2} s per second of audio.",
                p.accelerator.label(),
                p.chunks,
                p.delay_ms,
                p.ratio
            )
        } else {
            "Check recognition speed here after speaking six phrases in Live capture with your usual apps open.".into()
        };
        let block = if w.cpu_peak.is_some_and(|load| load >= 85) && !w.batch {
            Some("High CPU activity. CPU suggestions are paused.")
        } else {
            w.gpu_block()
        };
        let prefer_cpu =
            gpu_peak.is_some_and(|load| load >= 50) && w.cpu_peak.is_some_and(|load| load < 50);
        Self {
            checking: data.checking,
            prefer_cpu,
            slow,
            feedback,
            block,
            keep_gpu_free: data.keep_gpu_free,
            devices,
            sample,
            failed: data.failed,
        }
    }

    pub fn feedback(&self, t: FluentTheme) -> Div {
        notice(
            t,
            if self.slow { "alert-triangle" } else { "clock" },
            if self.slow { t.warning } else { t.accent },
            self.feedback.clone(),
        )
    }

    pub fn gpu_toggle(
        &self,
        t: FluentTheme,
        cx: &mut Context<SpeechTranslateApp>,
    ) -> Stateful<Div> {
        div()
            .id("rec-keep-gpu")
            .debug_selector(|| "rec-keep-gpu".into())
            .flex()
            .items_center()
            .gap_2()
            .cursor_pointer()
            .text_xs()
            .child("Keep GPU free")
            .child(fluent_switch(t, self.keep_gpu_free))
            .on_click(cx.listener(|this, _, _, cx| {
                {
                    let mut s = this.state.lock();
                    s.recommendation_data.keep_gpu_free = !s.recommendation_data.keep_gpu_free;
                }
                cx.notify();
            }))
    }

    pub fn hardware(&self, t: FluentTheme, cx: &mut Context<SpeechTranslateApp>) -> Div {
        let recheck = fluent_btn(t, false)
            .id("rec-recheck")
            .debug_selector(|| "rec-recheck".into())
            .flex_shrink_0()
            .child(fluent_icon("refresh", 13., t.text_primary))
            .child(if self.checking {
                "Checking…"
            } else {
                "Recheck load"
            })
            .when(self.checking, |d| d.opacity(0.55).cursor_default())
            .when(!self.checking, |d| {
                d.on_click(cx.listener(|this, _, _, cx| {
                    this.check_asr_load();
                    this.recommendations_scroll = ScrollHandle::new();
                    cx.notify();
                }))
            });
        let heading = div()
            .flex()
            .items_center()
            .gap_2()
            .flex_wrap()
            .child(
                div()
                    .text_sm()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(t.text_primary)
                    .child("System load"),
            )
            .child(
                div()
                    .text_xs()
                    .text_color(if self.failed {
                        t.warning
                    } else {
                        t.text_secondary
                    })
                    .child(self.sample),
            )
            .child(div().flex_1())
            .child(recheck);
        let mut panel = group_box(t)
            .p_0()
            .rounded(px(8.))
            .flex()
            .flex_col()
            .min_w(px(0.));
        for (i, device) in self.devices.iter().enumerate() {
            if i > 0 {
                panel = panel.child(fluent_divider(t));
            }
            panel = panel.child(device.row(t));
        }
        if self.devices.len() == 1 {
            panel = panel
                .child(fluent_divider(t))
                .child(div().px_4().py_2().child("No supported GPU detected."));
        }
        div()
            .flex_shrink_0()
            .flex()
            .flex_col()
            .gap_2()
            .child(heading)
            .child(panel)
    }
}

fn free_memory(total: u64, used: u64, kind: &str) -> String {
    format!(
        "{} of {} {kind} free",
        mib(total.saturating_sub(used)),
        mib(total)
    )
}

impl DeviceLoad {
    fn row(&self, t: FluentTheme) -> Div {
        let cpu = self.label == "CPU";
        let meter = div()
            .flex()
            .items_center()
            .gap_2()
            .w(px(124.))
            .flex_shrink_0();
        let meter = match self.load {
            Some(pct) => meter
                .child(div().flex_1().child(gpui_fluent_widgets::progress_bar(
                    t,
                    pct as f32 / 100.,
                    5.,
                    pct >= if cpu { 85 } else { 70 },
                )))
                .child(
                    div()
                        .w(px(36.))
                        .text_right()
                        .text_color(t.text_primary)
                        .child(format!("{pct}%")),
                ),
            None => meter.child("Load unavailable"),
        };
        div()
            .debug_selector(move || {
                if cpu {
                    "rec-cpu-load".into()
                } else {
                    "rec-gpu-load".into()
                }
            })
            .px(px(14.))
            .py(px(10.))
            .flex()
            .flex_wrap()
            .items_center()
            .gap_3()
            .child(
                div()
                    .flex_grow(1.)
                    .flex_basis(px(216.))
                    .flex()
                    .items_center()
                    .gap_2()
                    .min_w(px(0.))
                    .child(fluent_icon(
                        if cpu { "cpu" } else { "gpu" },
                        16.,
                        t.text_secondary,
                    ))
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(0.))
                            .flex()
                            .flex_col()
                            .gap(px(2.))
                            .child(
                                div()
                                    .text_color(t.text_primary)
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child(self.label),
                            )
                            .child(div().truncate().child(self.name.clone())),
                    ),
            )
            .child(meter)
            .child(
                div()
                    .w(px(228.))
                    .max_w_full()
                    .flex()
                    .flex_col()
                    .gap(px(2.))
                    .child(self.memory.clone())
                    .when_some(self.budget, |d, value| {
                        d.child(
                            div()
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(t.text_primary)
                                .child(format!("{} model budget", mib(value))),
                        )
                    }),
            )
    }
}

pub(super) fn notice(
    t: FluentTheme,
    icon: &'static str,
    color: Rgba,
    text: impl Into<SharedString>,
) -> Div {
    div()
        .flex_shrink_0()
        .flex()
        .items_center()
        .gap_2()
        .px_3()
        .py_2()
        .bg(color.opacity(0.07))
        .border_1()
        .border_color(color.opacity(0.2))
        .rounded(px(6.))
        .child(fluent_icon(icon, 15., color))
        .child(
            div()
                .flex_1()
                .min_w(px(0.))
                .text_xs()
                .text_color(t.text_secondary)
                .child(text.into()),
        )
}

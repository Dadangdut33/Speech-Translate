use super::{Workload, mib};
use crate::{app_view::SpeechTranslateApp, fluent::*, state::AppState};
use gpui::{prelude::FluentBuilder, *};
use st_models::RuntimeAccelerator;

pub(super) struct GuideInfo {
    pub checking: bool,
    pub prefer_cpu: bool,
    pub slow: bool,
    pub pressure: String,
    pub feedback: String,
    pub block: Option<&'static str>,
    keep_gpu_free: bool,
}

impl GuideInfo {
    pub fn new(s: &AppState, w: &Workload) -> Self {
        let data = &s.recommendation_data;
        let gpu = w.hw.primary_gpu();
        let gpu_peak = gpu.and_then(|g| g.compute_util_pct);
        let usage = |pct: Option<u8>| {
            pct.map(|n| format!("{n}%"))
                .unwrap_or_else(|| "unknown".into())
        };
        let mut pressure = if data.failed {
            "Load check unavailable. Using the status bar snapshot.".to_string()
        } else if w.cpu_peak.is_some() {
            format!(
                "Peak load · CPU {} · GPU {}",
                usage(w.cpu_peak),
                usage(gpu_peak)
            )
        } else {
            format!("Snapshot · CPU load unknown · GPU {}", usage(gpu_peak))
        };
        pressure.push_str(&format!(" · RAM budget {}", mib(w.ram_budget())));
        if let Some(budget) = w.gpu_budget()
            && !gpu.is_some_and(|g| g.accelerator == RuntimeAccelerator::Metal)
        {
            pressure.push_str(&format!(" · VRAM budget {}", mib(budget)));
        }
        let slow = w.pace.as_ref().is_some_and(|p| p.slow());
        let feedback = if let Some(p) = &w.pace {
            let model = s
                .registry
                .spec(p.model)
                .map(|s| s.display_name.as_str())
                .unwrap_or(p.model);
            let verdict = if p.chunks < 5 {
                "Collecting timings"
            } else if slow {
                "Slow for live capture. Try a lighter option."
            } else {
                "Keeping up on recent speech."
            };
            format!(
                "{} · {} · {} chunks · 75th percentile {} ms, {:.2} s per second of audio. {verdict}",
                model,
                p.accelerator.label(),
                p.chunks,
                p.delay_ms,
                p.ratio
            )
        } else {
            "Try live capture with your usual apps open. Return here after six phrases to check recognition speed.".into()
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
            pressure,
            feedback,
            block,
            keep_gpu_free: data.keep_gpu_free,
        }
    }

    pub fn controls(
        &self,
        t: FluentTheme,
        batch: bool,
        cx: &mut Context<SpeechTranslateApp>,
    ) -> Div {
        div()
            .flex()
            .items_center()
            .gap_2()
            .child(
                fluent_btn(t, false)
                    .id("rec-recheck")
                    .debug_selector(|| "rec-recheck".into())
                    .child(if self.checking {
                        "Checking load…"
                    } else {
                        "Recheck load"
                    })
                    .when(!self.checking, |d| {
                        d.on_click(cx.listener(|this, _, _, cx| {
                            this.check_asr_load();
                            cx.notify();
                        }))
                    }),
            )
            .when(!batch, |d| {
                d.child(
                    div()
                        .id("rec-keep-gpu")
                        .debug_selector(|| "rec-keep-gpu".into())
                        .flex()
                        .items_center()
                        .gap_2()
                        .cursor_pointer()
                        .text_xs()
                        .child(fluent_switch(t, self.keep_gpu_free))
                        .child("Keep GPU free")
                        .on_click(cx.listener(|this, _, _, cx| {
                            {
                                let mut s = this.state.lock();
                                s.recommendation_data.keep_gpu_free =
                                    !s.recommendation_data.keep_gpu_free;
                            }
                            cx.notify();
                        })),
                )
            })
    }
}

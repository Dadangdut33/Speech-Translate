use crate::app_view::SpeechTranslateApp;
use crate::fluent::*;
use crate::state::{InfoSeverity, SettingsSection};
use gpui::prelude::FluentBuilder;
use gpui::*;
use st_core::{
    AnimationPreset, CustomTask, CustomTaskStep, HallucinationFilterPack, HallucinationMatchMode,
    HallucinationRule, OverlayToolbarAction, OverlayToolbarItem,
};
use st_models::{WorkerRole, trim_current_process_memory};

// ---------------------------------------------------------------------------
// ANIMATIONS SETTINGS PAGE
// ---------------------------------------------------------------------------
pub fn render_animations_settings(
    app: &mut SpeechTranslateApp,
    t: FluentTheme,
    cx: &mut Context<SpeechTranslateApp>,
) -> Div {
    let anim = app.state.lock().config.animations.clone();
    let presets = [
        AnimationPreset::Off,
        AnimationPreset::Snappy,
        AnimationPreset::Standard,
        AnimationPreset::Smooth,
    ];

    let mut preset_pills = div().flex().items_center().gap(px(6.0));
    for p in presets {
        let active = anim.preset == p;
        preset_pills = preset_pills.child(
            fluent_btn(t, active)
                .id(SharedString::from(format!("anim-preset-{p:?}")))
                .h(px(26.0))
                .px(px(10.0))
                .on_click(cx.listener(move |this, _, _, cx| {
                    let mut s = this.state.lock();
                    s.config.animations.preset = p;
                    s.config.animations.enabled = p != AnimationPreset::Off;
                    s.save_all();
                    cx.notify();
                }))
                .child(p.label()),
        );
    }

    div()
        .flex()
        .flex_col()
        .gap(px(10.0))
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(2.0))
                .child(
                    div()
                        .text_base()
                        .font_weight(FontWeight::BOLD)
                        .text_color(t.text_primary)
                        .child("Animations & Motion"),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(t.text_muted)
                        .child("Fine-tune GPUI hardware-accelerated transitions, indicator glides, and popup motion (0% CPU at rest)."),
                ),
        )
        .child(setting_card(
            t,
            "sparkles",
            "Enable UI Animations",
            "Master toggle for all Fluent transitions, sliding nav pills, and smooth sidebar expansion.",
            div()
                .id("anim-master")
                .on_click(cx.listener(|this, _, _, cx| {
                    let mut s = this.state.lock();
                    s.config.animations.enabled = !s.config.animations.enabled;
                    s.save_all();
                    cx.notify();
                }))
                .child(fluent_switch(t, anim.enabled)),
        ))
        .child(setting_card(
            t,
            "gauge",
            "Motion Speed Preset",
            "Adjust transition curve duration across the entire desktop workspace.",
            preset_pills,
        ))
        .child(setting_card(
            t,
            "layout",
            "Page & Section Transitions",
            "Subtle fade and vertical slide when switching pages or Settings sections.",
            div()
                .id("anim-pages")
                .on_click(cx.listener(|this, _, _, cx| {
                    let mut s = this.state.lock();
                    s.config.animations.page_transitions = !s.config.animations.page_transitions;
                    s.save_all();
                    cx.notify();
                }))
                .child(fluent_switch(t, anim.page_transitions)),
        ))
        .child(setting_card(
            t,
            "sliders",
            "Sliding Active Nav Indicator",
            "Smoothly glide the cyan active bar between navigation items.",
            div()
                .id("anim-nav-pill")
                .on_click(cx.listener(|this, _, _, cx| {
                    let mut s = this.state.lock();
                    s.config.animations.nav_indicator_slide = !s.config.animations.nav_indicator_slide;
                    s.save_all();
                    cx.notify();
                }))
                .child(fluent_switch(t, anim.nav_indicator_slide)),
        ))
        .child(setting_card(
            t,
            "menu",
            "Sidebar Collapse & Expand Motion",
            "Smoothly interpolate main navigation rail and Settings sidebar width.",
            div()
                .id("anim-sidebar")
                .on_click(cx.listener(|this, _, _, cx| {
                    let mut s = this.state.lock();
                    s.config.animations.sidebar_motion = !s.config.animations.sidebar_motion;
                    s.save_all();
                    cx.notify();
                }))
                .child(fluent_switch(t, anim.sidebar_motion)),
        ))
        .child(setting_card(
            t,
            "overlay",
            "Dropdown & Popup Motion",
            "Animated slide-down and opacity entrance for ComboBox menus and context menus.",
            div()
                .id("anim-popups")
                .on_click(cx.listener(|this, _, _, cx| {
                    let mut s = this.state.lock();
                    s.config.animations.popup_motion = !s.config.animations.popup_motion;
                    s.save_all();
                    cx.notify();
                }))
                .child(fluent_switch(t, anim.popup_motion)),
        ))
}

// ---------------------------------------------------------------------------
// PERFORMANCE PAGE (Live GPU Canvas Memory Chart + Worker Processes + Auto-Unload)
// ---------------------------------------------------------------------------
pub fn render_performance_settings(
    app: &mut SpeechTranslateApp,
    t: FluentTheme,
    cx: &mut Context<SpeechTranslateApp>,
) -> Div {
    let (perf, policy) = {
        let s = app.state.lock();
        (s.perf_snapshot.clone(), s.config.performance.clone())
    };

    let total_ram_mb = (perf.app_ram_mb + perf.total_workers_ram_mb).max(1.0);
    let app_frac = (perf.app_ram_mb / total_ram_mb).clamp(0.05, 1.0);
    let workers_frac = (perf.total_workers_ram_mb / total_ram_mb).clamp(0.0, 0.95);

    let history_pts = perf.history.clone();
    let max_mb = history_pts
        .iter()
        .map(|s| s.app_ram_mb + s.workers_ram_mb)
        .fold(256.0f32, f32::max)
        * 1.25;

    let mem_chart = canvas(
        move |bounds, _window, _cx| bounds,
        move |bounds, _, window, _cx| {
            let origin = bounds.origin;
            let w = f32::from(bounds.size.width).max(1.0);
            let h = f32::from(bounds.size.height).max(1.0);
            let ox = f32::from(origin.x);
            let oy = f32::from(origin.y);

            // Grid lines (0%, 50%, 100%)
            for frac in [0.0f32, 0.5, 1.0] {
                let y = oy + h * frac;
                window.paint_quad(fill(
                    Bounds::new(point(px(ox), px(y)), size(px(w), px(1.0))),
                    rgba(0xffffff14),
                ));
            }

            let count = history_pts.len().max(1);
            let col_w = (w / count as f32).max(2.0);
            for (i, sample) in history_pts.iter().enumerate() {
                let x = ox + i as f32 * col_w;
                let total_h = (((sample.app_ram_mb + sample.workers_ram_mb) / max_mb).clamp(0.02, 1.0)) * h;
                let worker_h = ((sample.workers_ram_mb / max_mb).clamp(0.0, 1.0)) * h;
                let app_h = (total_h - worker_h).max(2.0);

                // Total area fill (teal/cyan tint)
                window.paint_quad(fill(
                    Bounds::new(point(px(x), px(oy + h - total_h)), size(px(col_w + 0.5), px(total_h))),
                    rgba(0x22d3ee28),
                ));
                // Top cyan stroke
                window.paint_quad(fill(
                    Bounds::new(point(px(x), px(oy + h - total_h)), size(px(col_w + 0.5), px(2.0))),
                    rgb(0x22d3ee),
                ));
                // App baseline fill (purple/indigo accent)
                window.paint_quad(fill(
                    Bounds::new(point(px(x), px(oy + h - app_h)), size(px(col_w + 0.5), px(app_h))),
                    rgba(0x818cf830),
                ));
                window.paint_quad(fill(
                    Bounds::new(point(px(x), px(oy + h - app_h)), size(px(col_w + 0.5), px(1.5))),
                    rgb(0x818cf8),
                ));
            }
        },
    )
    .w_full()
    .h(px(120.0));

    let unload_all_guard = ActionGuard::check(
        !perf.workers.is_empty(),
        "Terminate all loaded background workers and reclaim RAM/VRAM",
        "No background workers are currently running",
    );

    let mut worker_rows = div().flex().flex_col().gap(px(8.0));
    // Main app row
    worker_rows = worker_rows.child(
        div()
            .flex()
            .items_center()
            .justify_between()
            .py(px(6.0))
            .border_b_1()
            .border_color(t.border_subtle)
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(10.0))
                    .child(div().w(px(8.0)).h(px(8.0)).rounded(px(999.0)).bg(rgb(0x3b82f6)))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .child(
                                div()
                                    .text_xs()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(t.text_primary)
                                    .child("Speech Translate (Main App)"),
                            )
                            .child(
                                div()
                                    .text_size(px(11.0))
                                    .text_color(t.text_muted)
                                    .child(format!(
                                        "PID {} · Uptime {}",
                                        perf.app_pid,
                                        fmt_duration_short(perf.app_uptime_secs)
                                    )),
                            ),
                    ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(12.0))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .items_end()
                            .child(
                                div()
                                    .text_xs()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(t.text_primary)
                                    .child(format!("{:.0} MB", perf.app_ram_mb)),
                            )
                            .child(
                                div()
                                    .text_size(px(10.5))
                                    .text_color(t.text_muted)
                                    .child(format!("{:.1}% CPU", perf.app_cpu_pct)),
                            ),
                    )
                    .child(
                        guarded_btn(
                            t,
                            "perf-trim-app",
                            false,
                            ActionGuard::ready("Release unused working-set pages from the GUI process"),
                            cx.listener(|this, _, _, cx| {
                                let ok = trim_current_process_memory();
                                let mut s = this.state.lock();
                                let pol = s.config.performance.clone();
                                s.perf_snapshot = s.worker_manager.sample_now(&pol);
                                s.set_notice(
                                    InfoSeverity::Info,
                                    if ok {
                                        "Trimmed unused application working-set memory."
                                    } else {
                                        "Memory trim requested."
                                    },
                                );
                                cx.notify();
                            }),
                        )
                        .h(px(26.0))
                        .px(px(10.0))
                        .child("Trim"),
                    ),
            ),
    );

    if perf.workers.is_empty() {
        worker_rows = worker_rows.child(
            div()
                .py(px(6.0))
                .flex()
                .items_center()
                .justify_between()
                .child(
                    div()
                        .text_xs()
                        .text_color(t.text_muted)
                        .child("No active background model workers loaded (0 MB worker footprint)."),
                )
                .child(
                    guarded_btn(
                        t,
                        "perf-warm-asr",
                        false,
                        ActionGuard::ready("Launch an isolated st-worker ASR process to inspect live memory & unload behavior"),
                        cx.listener(|this, _, _, cx| {
                            let mut s = this.state.lock();
                            let asr = s.profiles.active_asr().clone();
                            let rt_dir = s.paths.runtimes_dir.clone();
                            match s.worker_manager.ensure_worker(
                                WorkerRole::Asr,
                                asr.dropdown_label(),
                                &rt_dir,
                                &asr.model_id,
                            ) {
                                Ok(pid) => {
                                    let pol = s.config.performance.clone();
                                    s.perf_snapshot = s.worker_manager.sample_now(&pol);
                                    s.set_notice(
                                        InfoSeverity::Success,
                                        format!("Started isolated ASR worker (PID {pid})."),
                                    );
                                }
                                Err(e) => s.set_notice(InfoSeverity::Warning, e),
                            }
                            cx.notify();
                        }),
                    )
                    .h(px(26.0))
                    .px(px(10.0))
                    .child("Warm ASR Worker"),
                ),
        );
    } else {
        for w in &perf.workers {
            let role = w.role;
            let auto_txt = w
                .auto_unload_remaining_secs
                .map(|rem| format!(" · Auto-unloads in {}", fmt_duration_short(rem)))
                .unwrap_or_default();
            worker_rows = worker_rows.child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .py(px(6.0))
                    .border_b_1()
                    .border_color(t.border_subtle)
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(10.0))
                            .child(div().w(px(8.0)).h(px(8.0)).rounded(px(999.0)).bg(rgb(0xa855f7)))
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .child(
                                        div()
                                            .text_xs()
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(t.text_primary)
                                            .child(w.label.clone()),
                                    )
                                    .child(
                                        div()
                                            .text_size(px(11.0))
                                            .text_color(t.text_muted)
                                            .child(format!(
                                                "PID {} · Idle {}{}",
                                                w.pid,
                                                fmt_duration_short(w.idle_secs),
                                                auto_txt
                                            )),
                                    ),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(12.0))
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .items_end()
                                    .child(
                                        div()
                                            .text_xs()
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(t.text_primary)
                                            .child(format!("{:.0} MB", w.ram_mb)),
                                    )
                                    .child(
                                        div()
                                            .text_size(px(10.5))
                                            .text_color(t.text_muted)
                                            .child(format!("{:.1}% CPU", w.cpu_pct)),
                                    ),
                            )
                            .child(
                                guarded_btn(
                                    t,
                                    SharedString::from(format!("perf-unload-{role:?}")),
                                    false,
                                    ActionGuard::ready("Stop this worker process and immediately free its RAM/VRAM"),
                                    cx.listener(move |this, _, _, cx| {
                                        let mut s = this.state.lock();
                                        s.worker_manager.unload_worker(role);
                                        if s.config.performance.trim_memory_after_unload {
                                            trim_current_process_memory();
                                        }
                                        let pol = s.config.performance.clone();
                                        s.perf_snapshot = s.worker_manager.sample_now(&pol);
                                        s.set_notice(InfoSeverity::Info, format!("Unloaded {}.", role.display_name()));
                                        cx.notify();
                                    }),
                                )
                                .h(px(26.0))
                                .px(px(10.0))
                                .child("Unload"),
                            ),
                    ),
            );
        }
    }

    let mut timeout_pills = div().flex().items_center().gap(px(4.0));
    for mins in [2u32, 5, 10, 30] {
        let active = policy.idle_timeout_mins == mins;
        timeout_pills = timeout_pills.child(
            fluent_btn(t, active)
                .id(SharedString::from(format!("perf-to-{mins}")))
                .h(px(26.0))
                .px(px(9.0))
                .on_click(cx.listener(move |this, _, _, cx| {
                    let mut s = this.state.lock();
                    s.config.performance.idle_timeout_mins = mins;
                    s.save_all();
                    cx.notify();
                }))
                .child(format!("{mins}m")),
        );
    }

    div()
        .flex()
        .flex_col()
        .gap(px(12.0))
        // Live Memory Telemetry Card
        .child(
            group_box(t)
                .flex()
                .flex_col()
                .gap(px(10.0))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(8.0))
                                .child(
                                    div()
                                        .w(px(7.0))
                                        .h(px(7.0))
                                        .rounded(px(999.0))
                                        .bg(if perf.paused { t.warning } else { t.success }),
                                )
                                .child(
                                    div()
                                        .text_xs()
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(t.text_primary)
                                        .child("Live Memory Telemetry"),
                                )
                                .child(
                                    div()
                                        .text_size(px(11.0))
                                        .text_color(t.text_muted)
                                        .child(format!(
                                            "Total {:.0} MB · App {:.0} MB · Workers {:.0} MB",
                                            total_ram_mb, perf.app_ram_mb, perf.total_workers_ram_mb
                                        )),
                                ),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(6.0))
                                .child(guarded_icon_btn(
                                    t,
                                    "perf-pause",
                                    if perf.paused { "play" } else { "pause" },
                                    perf.paused,
                                    ActionGuard::ready(if perf.paused {
                                        "Resume live telemetry graph"
                                    } else {
                                        "Pause live telemetry graph"
                                    }),
                                    cx.listener(|this, _, _, cx| {
                                        let mut s = this.state.lock();
                                        s.worker_manager.paused = !s.worker_manager.paused;
                                        s.perf_snapshot.paused = s.worker_manager.paused;
                                        cx.notify();
                                    }),
                                ))
                                .child(guarded_icon_btn(
                                    t,
                                    "perf-refresh",
                                    "refresh",
                                    false,
                                    ActionGuard::ready("Refresh process RAM & CPU metrics now"),
                                    cx.listener(|this, _, _, cx| {
                                        this.state.lock().refresh_hardware();
                                        cx.notify();
                                    }),
                                ))
                                .child(
                                    guarded_btn(
                                        t,
                                        "perf-trim-top",
                                        false,
                                        ActionGuard::ready("Trim unused working-set RAM from the main process"),
                                        cx.listener(|this, _, _, cx| {
                                            trim_current_process_memory();
                                            this.state.lock().refresh_hardware();
                                            cx.notify();
                                        }),
                                    )
                                    .h(px(28.0))
                                    .child("Trim RAM"),
                                )
                                .child(
                                    guarded_btn(
                                        t,
                                        "perf-unload-all",
                                        true,
                                        unload_all_guard,
                                        cx.listener(|this, _, _, cx| {
                                            let mut s = this.state.lock();
                                            let n = s.worker_manager.unload_all();
                                            if s.config.performance.trim_memory_after_unload {
                                                trim_current_process_memory();
                                            }
                                            let pol = s.config.performance.clone();
                                            s.perf_snapshot = s.worker_manager.sample_now(&pol);
                                            s.set_notice(
                                                InfoSeverity::Success,
                                                format!("Unloaded {n} worker process(es)."),
                                            );
                                            cx.notify();
                                        }),
                                    )
                                    .h(px(28.0))
                                    .child("Unload All"),
                                ),
                        ),
                )
                .child(
                    div()
                        .rounded(px(5.0))
                        .bg(t.bg_input)
                        .border_1()
                        .border_color(t.border_subtle)
                        .p(px(6.0))
                        .child(mem_chart),
                )
                // Segmented Blue/Purple RAM bar matching Image #2
                .child(
                    div()
                        .h(px(8.0))
                        .w_full()
                        .rounded(px(999.0))
                        .bg(t.bg_input)
                        .overflow_hidden()
                        .flex()
                        .child(div().h_full().w(relative(app_frac)).bg(rgb(0x3b82f6)))
                        .when(workers_frac > 0.001, |d| {
                            d.child(div().h_full().w(relative(workers_frac)).bg(rgb(0xa855f7)))
                        }),
                ),
        )
        // Active Processes & Loaded Workers Card
        .child(
            group_box(t)
                .flex()
                .flex_col()
                .gap(px(6.0))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .child(
                            div()
                                .text_xs()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(t.text_primary)
                                .child("Active Processes & Loaded Workers"),
                        )
                        .child(
                            div()
                                .text_size(px(11.0))
                                .text_color(t.text_muted)
                                .child(format!(
                                    "{} background worker(s) · {:.0} MB total",
                                    perf.workers.len(),
                                    total_ram_mb
                                )),
                        ),
                )
                .child(worker_rows),
        )
        // Auto-Unload & Startup Policy Section (matching Image #2)
        .child(
            div()
                .text_sm()
                .font_weight(FontWeight::BOLD)
                .text_color(t.text_primary)
                .child("Auto-Unload & Startup Policy"),
        )
        .child(setting_card(
            t,
            "gauge",
            "Auto-unload idle workers",
            "Automatically terminate resident ASR, Translation, and TTS worker processes after they stay idle.",
            div()
                .id("perf-auto-idle")
                .on_click(cx.listener(|this, _, _, cx| {
                    let mut s = this.state.lock();
                    s.config.performance.auto_unload_idle = !s.config.performance.auto_unload_idle;
                    s.save_all();
                    cx.notify();
                }))
                .child(fluent_switch(t, policy.auto_unload_idle)),
        ))
        .child(setting_card(
            t,
            "history",
            "Idle unload timeout",
            "Minutes of inactivity before an idle background worker is terminated to free RAM & VRAM.",
            timeout_pills,
        ))
        .child(setting_card(
            t,
            "waveform",
            "Auto-unload ASR workers",
            "Stop idle whisper.cpp and ONNX speech recognition subprocesses.",
            div()
                .id("perf-auto-asr")
                .on_click(cx.listener(|this, _, _, cx| {
                    let mut s = this.state.lock();
                    s.config.performance.auto_unload_asr = !s.config.performance.auto_unload_asr;
                    s.save_all();
                    cx.notify();
                }))
                .child(fluent_switch(t, policy.auto_unload_asr)),
        ))
        .child(setting_card(
            t,
            "translate",
            "Auto-unload Translation workers",
            "Stop idle offline ONNX NMT translation workers when inactive.",
            div()
                .id("perf-auto-tl")
                .on_click(cx.listener(|this, _, _, cx| {
                    let mut s = this.state.lock();
                    s.config.performance.auto_unload_translation =
                        !s.config.performance.auto_unload_translation;
                    s.save_all();
                    cx.notify();
                }))
                .child(fluent_switch(t, policy.auto_unload_translation)),
        ))
        .child(setting_card(
            t,
            "headphones",
            "Auto-unload TTS workers",
            "Stop idle Kokoro-ONNX and Piper neural speech synthesis workers.",
            div()
                .id("perf-auto-tts")
                .on_click(cx.listener(|this, _, _, cx| {
                    let mut s = this.state.lock();
                    s.config.performance.auto_unload_tts = !s.config.performance.auto_unload_tts;
                    s.save_all();
                    cx.notify();
                }))
                .child(fluent_switch(t, policy.auto_unload_tts)),
        ))
        .child(setting_card(
            t,
            "zap",
            "Preload active engines on startup",
            "Warm up active ASR worker on app launch for instant first transcription (uses more idle RAM).",
            div()
                .id("perf-preload")
                .on_click(cx.listener(|this, _, _, cx| {
                    let mut s = this.state.lock();
                    s.config.performance.preload_on_startup =
                        !s.config.performance.preload_on_startup;
                    s.save_all();
                    cx.notify();
                }))
                .child(fluent_switch(t, policy.preload_on_startup)),
        ))
        .child(setting_card(
            t,
            "sliders",
            "Trim app memory after unloading",
            "Release unused OS working-set pages whenever idle workers are unloaded.",
            div()
                .id("perf-trim-after")
                .on_click(cx.listener(|this, _, _, cx| {
                    let mut s = this.state.lock();
                    s.config.performance.trim_memory_after_unload =
                        !s.config.performance.trim_memory_after_unload;
                    s.save_all();
                    cx.notify();
                }))
                .child(fluent_switch(t, policy.trim_memory_after_unload)),
        ))
}

// ---------------------------------------------------------------------------
// HALLUCINATION FILTERS MANAGER (Real base_hallucination_filter.json + Custom Tags)
// ---------------------------------------------------------------------------
pub fn render_hallucination_filters_settings(
    app: &mut SpeechTranslateApp,
    t: FluentTheme,
    cx: &mut Context<SpeechTranslateApp>,
) -> Div {
    let (packs, sel_pack_id, lang_filter, asr_profiles, global_on) = {
        let s = app.state.lock();
        (
            s.hallucination_packs.clone(),
            s.selected_hallucination_pack_id.clone(),
            s.hal_lang_filter.clone(),
            s.profiles.asr_profiles.clone(),
            s.config.enable_hallucination_filter,
        )
    };

    let selected_pack = packs
        .iter()
        .find(|p| p.id == sel_pack_id)
        .cloned()
        .or_else(|| packs.first().cloned())
        .unwrap_or_else(HallucinationFilterPack::default_base_pack);

    let pack_name_empty = app.hal_pack_name_input.read(cx).value().trim().is_empty();
    let rule_pat_empty = app.hal_rule_pattern_input.read(cx).value().trim().is_empty();
    let tag_empty = app.hal_tag_input.read(cx).value().trim().is_empty();
    let rule_search = app.hal_rule_search_input.read(cx).value().trim().to_lowercase();

    let mut pack_tabs = div().flex().items_center().gap(px(6.0)).flex_wrap();
    for p in &packs {
        let pid = p.id.clone();
        let active = pid == selected_pack.id;
        pack_tabs = pack_tabs.child(
            fluent_btn(t, active)
                .id(SharedString::from(format!("hal-pack-{pid}")))
                .h(px(28.0))
                .px(px(10.0))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.state.lock().selected_hallucination_pack_id = pid.clone();
                    cx.notify();
                }))
                .child(format!("{} ({})", p.name, p.rules.len())),
        );
    }

    let sel_pid = selected_pack.id.clone();
    let del_pack_guard = ActionGuard::check(
        !selected_pack.builtin && packs.len() > 1,
        "Delete this custom filter list",
        if selected_pack.builtin {
            "The Base Filter cannot be deleted (you can edit its rules or disable it)"
        } else {
            "Cannot delete the last remaining filter list"
        },
    );

    // Customizable Tags bar
    let mut tags_row = div().flex().items_center().gap(px(6.0)).flex_wrap();
    for (ti, tag) in selected_pack.tags.iter().enumerate() {
        let pid_t = sel_pid.clone();
        let tag_lbl = tag.clone();
        tags_row = tags_row.child(
            with_fluent_tooltip(
                div()
                    .id(SharedString::from(format!("hal-rmtag-{ti}")))
                    .cursor_pointer()
                    .on_click(cx.listener(move |this, _, _, cx| {
                        let mut s = this.state.lock();
                        if let Some(pk) = s.hallucination_packs.iter_mut().find(|p| p.id == pid_t) {
                            pk.tags.retain(|x| x != &tag_lbl);
                        }
                        s.save_all();
                        cx.notify();
                    }))
                    .child(badge(rgba(0x22d3ee1f), t.accent, format!("#{tag} ×"))),
                t,
                "Click to remove tag",
                false,
            ),
        );
    }

    // Language filter quick pills from this pack's languages
    let pack_langs = selected_pack.languages();
    let mut lang_pills = div().flex().items_center().gap(px(4.0)).flex_wrap();
    lang_pills = lang_pills.child(
        fluent_btn(t, lang_filter == "all")
            .id("hal-lang-all")
            .h(px(24.0))
            .px(px(8.0))
            .on_click(cx.listener(|this, _, _, cx| {
                this.state.lock().hal_lang_filter = "all".into();
                cx.notify();
            }))
            .child(format!("All ({})", selected_pack.rules.len())),
    );
    for l in pack_langs.iter().take(18) {
        let l_owned = l.clone();
        let active = lang_filter.eq_ignore_ascii_case(l);
        lang_pills = lang_pills.child(
            fluent_btn(t, active)
                .id(SharedString::from(format!("hal-lang-{l}")))
                .h(px(24.0))
                .px(px(8.0))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.state.lock().hal_lang_filter = l_owned.clone();
                    cx.notify();
                }))
                .child(l.clone()),
        );
    }

    let mut rule_rows = div().flex().flex_col();
    let mut matched_total = 0usize;
    let mut rendered = 0usize;
    for (idx, rule) in selected_pack.rules.iter().enumerate() {
        let lang_ok = lang_filter == "all" || rule.language.eq_ignore_ascii_case(&lang_filter);
        let search_ok = rule_search.is_empty()
            || rule.pattern.to_lowercase().contains(&rule_search)
            || rule.language.to_lowercase().contains(&rule_search);
        if !lang_ok || !search_ok {
            continue;
        }
        matched_total += 1;
        if rendered >= 60 {
            continue;
        }
        rendered += 1;
        let pid_t = sel_pid.clone();
        let pid_m = sel_pid.clone();
        let pid_d = sel_pid.clone();
        rule_rows = rule_rows.child(
            div()
                .px(px(10.0))
                .py(px(6.0))
                .border_b_1()
                .border_color(t.border_subtle)
                .flex()
                .items_center()
                .gap(px(8.0))
                .text_xs()
                .child(
                    div()
                        .id(SharedString::from(format!("hal-ren-{idx}")))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            let mut s = this.state.lock();
                            if let Some(pk) =
                                s.hallucination_packs.iter_mut().find(|p| p.id == pid_t)
                            {
                                if let Some(r) = pk.rules.get_mut(idx) {
                                    r.enabled = !r.enabled;
                                }
                            }
                            s.save_all();
                            cx.notify();
                        }))
                        .child(fluent_checkbox(t, rule.enabled, "")),
                )
                .child(badge(t.bg_control, t.text_secondary, rule.language.clone()))
                .child(
                    div()
                        .id(SharedString::from(format!("hal-rmode-{idx}")))
                        .cursor_pointer()
                        .on_click(cx.listener(move |this, _, _, cx| {
                            let mut s = this.state.lock();
                            if let Some(pk) =
                                s.hallucination_packs.iter_mut().find(|p| p.id == pid_m)
                            {
                                if let Some(r) = pk.rules.get_mut(idx) {
                                    r.match_mode = r.match_mode.cycle();
                                }
                            }
                            s.save_all();
                            cx.notify();
                        }))
                        .child(badge(rgba(0x22d3ee1f), t.accent, rule.match_mode.label())),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.0))
                        .overflow_hidden()
                        .text_color(if rule.enabled {
                            t.text_primary
                        } else {
                            t.text_muted
                        })
                        .child(rule.pattern.clone()),
                )
                .child(
                    guarded_icon_btn(
                        t,
                        SharedString::from(format!("hal-rdel-{idx}")),
                        "trash",
                        false,
                        ActionGuard::ready("Remove this hallucination rule"),
                        cx.listener(move |this, _, _, cx| {
                            let mut s = this.state.lock();
                            if let Some(pk) =
                                s.hallucination_packs.iter_mut().find(|p| p.id == pid_d)
                            {
                                if idx < pk.rules.len() {
                                    pk.rules.remove(idx);
                                }
                            }
                            s.save_all();
                            cx.notify();
                        }),
                    )
                    .w(px(24.0))
                    .h(px(24.0)),
                ),
        );
    }
    if matched_total == 0 {
        rule_rows = rule_rows.child(
            div()
                .p(px(12.0))
                .text_xs()
                .text_color(t.text_muted)
                .child("No rules match the current language or search filter."),
        );
    } else if matched_total > rendered {
        rule_rows = rule_rows.child(
            div()
                .px(px(10.0))
                .py(px(6.0))
                .text_size(px(11.0))
                .text_color(t.text_muted)
                .child(format!(
                    "Showing {rendered} of {matched_total} matching rules — narrow by language or search to inspect more."
                )),
        );
    }

    // Per-Model / Profile Multi-Filter Assignment Matrix
    let mut assign_rows = div().flex().flex_col().gap(px(8.0));
    for prof in &asr_profiles {
        let prof_id = prof.id.clone();
        let mut checks = div().flex().items_center().gap(px(10.0)).flex_wrap();
        for pk in &packs {
            let pk_id = pk.id.clone();
            let prof_id_c = prof_id.clone();
            let attached = prof.hallucination_pack_ids.iter().any(|x| x == &pk_id);
            checks = checks.child(
                div()
                    .id(SharedString::from(format!("hal-map-{prof_id_c}-{pk_id}")))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        let mut s = this.state.lock();
                        if let Some(ap) =
                            s.profiles.asr_profiles.iter_mut().find(|p| p.id == prof_id_c)
                        {
                            if let Some(pos) =
                                ap.hallucination_pack_ids.iter().position(|x| x == &pk_id)
                            {
                                ap.hallucination_pack_ids.remove(pos);
                            } else {
                                ap.hallucination_pack_ids.push(pk_id.clone());
                            }
                            s.save_all();
                        }
                        cx.notify();
                    }))
                    .child(fluent_checkbox(t, attached, pk.name.clone())),
            );
        }
        assign_rows = assign_rows.child(
            div()
                .p(px(10.0))
                .rounded(px(5.0))
                .bg(t.bg_input)
                .border_1()
                .border_color(t.border_subtle)
                .flex()
                .flex_col()
                .gap(px(6.0))
                .child(
                    div()
                        .text_xs()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(t.text_primary)
                        .child(prof.dropdown_label()),
                )
                .child(checks),
        );
    }

    let sel_pid_add = sel_pid.clone();
    let sel_pid_del = sel_pid.clone();
    let sel_pid_exp = sel_pid.clone();
    let sel_pid_tag = sel_pid.clone();

    div()
        .flex()
        .flex_col()
        .gap(px(12.0))
        .child(setting_card(
            t,
            "shield",
            "Hallucination Filter",
            "Loaded from base_hallucination_filter.json by default. Customize rules, add your own tags/lists, and assign one or more lists to each ASR model.",
            div()
                .id("hal-global-toggle")
                .on_click(cx.listener(|this, _, _, cx| {
                    let mut s = this.state.lock();
                    s.config.enable_hallucination_filter = !s.config.enable_hallucination_filter;
                    s.save_all();
                    cx.notify();
                }))
                .child(fluent_switch(t, global_on)),
        ))
        .child(
            group_box(t)
                .flex()
                .flex_col()
                .gap(px(10.0))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .child(
                            div()
                                .text_xs()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(t.text_primary)
                                .child("Filter Lists"),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(6.0))
                                .child(
                                    guarded_btn(
                                        t,
                                        "hal-import",
                                        false,
                                        ActionGuard::ready("Import a filter pack or base_hallucination_filter.json map"),
                                        cx.listener(|this, _, _, cx| {
                                            if let Some(path) = rfd::FileDialog::new()
                                                .set_title("Import Hallucination Filter (.json)")
                                                .add_filter("JSON", &["json"])
                                                .pick_file()
                                            {
                                                match HallucinationFilterPack::import_from_file(&path) {
                                                    Ok(mut pk) => {
                                                        pk.builtin = false;
                                                        let mut s = this.state.lock();
                                                        let pid = pk.id.clone();
                                                        s.hallucination_packs.push(pk);
                                                        s.selected_hallucination_pack_id = pid;
                                                        s.save_all();
                                                        s.set_notice(InfoSeverity::Success, "Imported filter list.");
                                                    }
                                                    Err(e) => this.state.lock().set_notice(
                                                        InfoSeverity::Error,
                                                        format!("Import error: {e}"),
                                                    ),
                                                }
                                                cx.notify();
                                            }
                                        }),
                                    )
                                    .h(px(26.0))
                                    .child("Import JSON"),
                                )
                                .child(
                                    guarded_btn(
                                        t,
                                        "hal-export",
                                        false,
                                        ActionGuard::ready("Export the selected filter list to {base_dir}/hallucinations/"),
                                        cx.listener(move |this, _, _, cx| {
                                            let mut s = this.state.lock();
                                            if let Some(pk) = s
                                                .hallucination_packs
                                                .iter()
                                                .find(|p| p.id == sel_pid_exp)
                                                .cloned()
                                            {
                                                let dst = s
                                                    .paths
                                                    .hallucinations_dir
                                                    .join(format!("{}.json", pk.id));
                                                match pk.export_to_file(&dst) {
                                                    Ok(_) => s.set_notice(
                                                        InfoSeverity::Success,
                                                        format!("Exported filter list to {}", dst.display()),
                                                    ),
                                                    Err(e) => s.set_notice(
                                                        InfoSeverity::Error,
                                                        format!("Export failed: {e}"),
                                                    ),
                                                }
                                            }
                                            cx.notify();
                                        }),
                                    )
                                    .h(px(26.0))
                                    .child("Export"),
                                )
                                .child(
                                    guarded_btn(
                                        t,
                                        "hal-del-pack",
                                        false,
                                        del_pack_guard,
                                        cx.listener(move |this, _, _, cx| {
                                            let mut s = this.state.lock();
                                            s.hallucination_packs.retain(|p| p.id != sel_pid_del);
                                            if let Some(first) = s.hallucination_packs.first() {
                                                s.selected_hallucination_pack_id = first.id.clone();
                                            }
                                            s.save_all();
                                            cx.notify();
                                        }),
                                    )
                                    .h(px(26.0))
                                    .child("Delete"),
                                ),
                        ),
                )
                .child(pack_tabs)
                // Customizable Tags Editor
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .flex_wrap()
                        .child(div().text_xs().text_color(t.text_secondary).child("Tags:"))
                        .child(tags_row)
                        .child(div().w(px(140.0)).child(app.hal_tag_input.clone()))
                        .child(
                            guarded_btn(
                                t,
                                "hal-add-tag",
                                false,
                                ActionGuard::check(
                                    !tag_empty,
                                    "Attach a custom tag to this filter list",
                                    "Type a tag name first",
                                ),
                                cx.listener(move |this, _, _, cx| {
                                    let tg = this.hal_tag_input.read(cx).value().trim().to_string();
                                    if !tg.is_empty() {
                                        let mut s = this.state.lock();
                                        if let Some(pk) = s
                                            .hallucination_packs
                                            .iter_mut()
                                            .find(|p| p.id == sel_pid_tag)
                                        {
                                            if !pk.tags.contains(&tg) {
                                                pk.tags.push(tg);
                                            }
                                        }
                                        s.save_all();
                                        drop(s);
                                        this.hal_tag_input.update(cx, |i, cx| i.set_value("", cx));
                                        cx.notify();
                                    }
                                }),
                            )
                            .h(px(26.0))
                            .child("+ Tag"),
                        ),
                )
                // Create new custom list row
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .child(div().flex_1().child(app.hal_pack_name_input.clone()))
                        .child(
                            guarded_btn(
                                t,
                                "hal-new-pack",
                                true,
                                ActionGuard::check(
                                    !pack_name_empty,
                                    "Create a new custom hallucination filter list",
                                    "Enter a name for the new filter list first",
                                ),
                                cx.listener(|this, _, _, cx| {
                                    let name = this.hal_pack_name_input.read(cx).value().trim().to_string();
                                    if name.is_empty() {
                                        return;
                                    }
                                    let id = format!(
                                        "filter-{}",
                                        name.to_lowercase().replace(' ', "-")
                                    );
                                    {
                                        let mut s = this.state.lock();
                                        s.hallucination_packs.push(HallucinationFilterPack {
                                            id: id.clone(),
                                            name,
                                            description: "Custom filter list".into(),
                                            tags: vec!["custom".into()],
                                            enabled: true,
                                            builtin: false,
                                            case_sensitive: false,
                                            similarity_threshold: 0.84,
                                            ignore_punctuations: "\"',.?!~-…♪♫[]()".into(),
                                            rules: Vec::new(),
                                        });
                                        s.selected_hallucination_pack_id = id;
                                        s.hal_lang_filter = "all".into();
                                        s.save_all();
                                    }
                                    this.hal_pack_name_input.update(cx, |i, cx| i.set_value("", cx));
                                    cx.notify();
                                }),
                            )
                            .h(px(28.0))
                            .child("+ New List"),
                        ),
                )
                // Search & Language Filter
                .child(app.hal_rule_search_input.clone())
                .child(lang_pills)
                // Rules Table
                .child(
                    div()
                        .rounded(px(5.0))
                        .bg(t.bg_input)
                        .border_1()
                        .border_color(t.border_subtle)
                        .overflow_hidden()
                        .child(
                            div()
                                .px(px(10.0))
                                .py(px(6.0))
                                .bg(t.bg_control)
                                .border_b_1()
                                .border_color(t.border_subtle)
                                .text_size(px(11.0))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(t.text_secondary)
                                .child(format!(
                                    "Rules in '{}' ({} total · {} languages · click match badge to cycle mode)",
                                    selected_pack.name,
                                    selected_pack.rules.len(),
                                    pack_langs.len()
                                )),
                        )
                        .child(rule_rows),
                )
                // Add Rule Row
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .child(div().w(px(120.0)).child(app.hal_rule_lang_input.clone()))
                        .child(div().flex_1().child(app.hal_rule_pattern_input.clone()))
                        .child(
                            guarded_btn(
                                t,
                                "hal-add-rule",
                                true,
                                ActionGuard::check(
                                    !rule_pat_empty,
                                    "Add rule to the selected filter list",
                                    "Type a phrase or regex pattern first",
                                ),
                                cx.listener(move |this, _, _, cx| {
                                    let lang = this.hal_rule_lang_input.read(cx).value().trim().to_string();
                                    let pat = this.hal_rule_pattern_input.read(cx).value().trim().to_string();
                                    if pat.is_empty() {
                                        return;
                                    }
                                    {
                                        let mut s = this.state.lock();
                                        if let Some(pk) = s
                                            .hallucination_packs
                                            .iter_mut()
                                            .find(|p| p.id == sel_pid_add)
                                        {
                                            let n = pk.rules.len() + 1;
                                            pk.rules.push(HallucinationRule {
                                                id: format!("r-{n}"),
                                                language: if lang.is_empty() { "*".into() } else { lang },
                                                pattern: pat,
                                                match_mode: HallucinationMatchMode::Fuzzy,
                                                enabled: true,
                                            });
                                        }
                                        s.save_all();
                                    }
                                    this.hal_rule_pattern_input.update(cx, |i, cx| i.set_value("", cx));
                                    cx.notify();
                                }),
                            )
                            .h(px(28.0))
                            .child("+ Add Rule"),
                        ),
                ),
        )
        // Per-Model / Profile Multi-Filter Assignment Card
        .child(
            group_box(t)
                .flex()
                .flex_col()
                .gap(px(8.0))
                .child(
                    div()
                        .text_xs()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(t.text_primary)
                        .child("Apply Filter Lists per ASR Profile"),
                )
                .child(assign_rows),
        )
}

// ---------------------------------------------------------------------------
// OVERLAY TOOLBAR CUSTOMIZER (Images #5 & #6: Live Preview + Item Table + Modal)
// ---------------------------------------------------------------------------
pub fn render_overlay_toolbar_settings(
    app: &mut SpeechTranslateApp,
    t: FluentTheme,
    cx: &mut Context<SpeechTranslateApp>,
) -> Div {
    let (items, editing_id, modal_tab) = {
        let s = app.state.lock();
        (
            s.overlay_toolbar.clone(),
            s.editing_toolbar_item_id.clone(),
            s.editing_toolbar_modal_tab,
        )
    };

    // Live Preview Bar (matching Image #5 top preview)
    let mut preview_box = div()
        .rounded(px(6.0))
        .bg(rgb(0x18181a))
        .border_1()
        .border_color(t.border_subtle)
        .p(px(10.0))
        .flex()
        .flex_col()
        .gap(px(6.0));
    for row_num in 1u8..=4u8 {
        let row_items: Vec<&OverlayToolbarItem> =
            items.iter().filter(|i| i.enabled && i.row == row_num).collect();
        if row_items.is_empty() {
            continue;
        }
        let mut r = div().flex().items_center().gap(px(5.0));
        for it in row_items {
            match it.action {
                OverlayToolbarAction::FlexibleSpacer => {
                    r = r.child(div().flex_1());
                }
                OverlayToolbarAction::DividerLine => {
                    r = r.child(div().w(px(1.0)).h(px(18.0)).bg(t.border_control));
                }
                _ => {
                    let is_primary = matches!(it.action, OverlayToolbarAction::ModeSwitch);
                    let bg = if !it.bg_color_hex.is_empty() {
                        parse_hex_color(&it.bg_color_hex, t.bg_control)
                    } else if is_primary {
                        t.accent
                    } else {
                        t.bg_control
                    };
                    let fg = if is_primary { t.accent_text } else { t.text_primary };
                    r = r.child(
                        div()
                            .h(px(26.0))
                            .px(if it.show_text { px(8.0) } else { px(6.0) })
                            .when(it.expand, |d| d.flex_1())
                            .rounded(px(4.0))
                            .bg(bg)
                            .border_1()
                            .border_color(t.border_control)
                            .flex()
                            .items_center()
                            .justify_center()
                            .gap(px(5.0))
                            .child(fluent_icon(&it.icon, 13.0, fg))
                            .when(it.show_text, |d| {
                                d.child(div().text_size(px(11.0)).text_color(fg).child(it.label.clone()))
                            }),
                    );
                }
            }
        }
        preview_box = preview_box.child(r);
    }

    // Editable Items Table
    let mut rows = div().flex().flex_col();
    let total_len = items.len();
    for (idx, it) in items.iter().enumerate() {
        let id_edit = it.id.clone();
        rows = rows.child(
            div()
                .px(px(10.0))
                .py(px(6.0))
                .border_b_1()
                .border_color(t.border_subtle)
                .flex()
                .items_center()
                .gap(px(8.0))
                .text_xs()
                .child(
                    div()
                        .id(SharedString::from(format!("otb-on-{idx}")))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            let mut s = this.state.lock();
                            if let Some(x) = s.overlay_toolbar.get_mut(idx) {
                                x.enabled = !x.enabled;
                            }
                            s.save_all();
                            cx.notify();
                        }))
                        .child(fluent_checkbox(t, it.enabled, "")),
                )
                .child(div().w(px(24.0)).child(fluent_icon(&it.icon, 14.0, t.text_secondary)))
                .child(div().w(px(150.0)).text_color(t.text_primary).child(it.label.clone()))
                .child(
                    div()
                        .flex_1()
                        .text_color(t.text_secondary)
                        .child(it.action.label()),
                )
                .child(
                    fluent_btn(t, false)
                        .id(SharedString::from(format!("otb-row-{idx}")))
                        .h(px(24.0))
                        .px(px(8.0))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            let mut s = this.state.lock();
                            if let Some(x) = s.overlay_toolbar.get_mut(idx) {
                                x.row = (x.row % 4) + 1;
                            }
                            s.save_all();
                            cx.notify();
                        }))
                        .child(format!("Row {}", it.row)),
                )
                .child(
                    div()
                        .id(SharedString::from(format!("otb-txt-{idx}")))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            let mut s = this.state.lock();
                            if let Some(x) = s.overlay_toolbar.get_mut(idx) {
                                x.show_text = !x.show_text;
                            }
                            s.save_all();
                            cx.notify();
                        }))
                        .child(fluent_checkbox(t, it.show_text, "Text")),
                )
                .child(
                    div()
                        .id(SharedString::from(format!("otb-exp-{idx}")))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            let mut s = this.state.lock();
                            if let Some(x) = s.overlay_toolbar.get_mut(idx) {
                                x.expand = !x.expand;
                            }
                            s.save_all();
                            cx.notify();
                        }))
                        .child(fluent_checkbox(t, it.expand, "Expand")),
                )
                .child(
                    guarded_icon_btn(
                        t,
                        SharedString::from(format!("otb-up-{idx}")),
                        "arrow-up",
                        false,
                        ActionGuard::check(idx > 0, "Move item up", "Already first item"),
                        cx.listener(move |this, _, _, cx| {
                            let mut s = this.state.lock();
                            if idx > 0 && idx < s.overlay_toolbar.len() {
                                s.overlay_toolbar.swap(idx, idx - 1);
                                s.save_all();
                            }
                            cx.notify();
                        }),
                    )
                    .w(px(24.0))
                    .h(px(24.0)),
                )
                .child(
                    guarded_icon_btn(
                        t,
                        SharedString::from(format!("otb-dn-{idx}")),
                        "arrow-down",
                        false,
                        ActionGuard::check(
                            idx + 1 < total_len,
                            "Move item down",
                            "Already last item",
                        ),
                        cx.listener(move |this, _, _, cx| {
                            let mut s = this.state.lock();
                            if idx + 1 < s.overlay_toolbar.len() {
                                s.overlay_toolbar.swap(idx, idx + 1);
                                s.save_all();
                            }
                            cx.notify();
                        }),
                    )
                    .w(px(24.0))
                    .h(px(24.0)),
                )
                .child(
                    guarded_icon_btn(
                        t,
                        SharedString::from(format!("otb-ed-{idx}")),
                        "edit",
                        editing_id.as_deref() == Some(it.id.as_str()),
                        ActionGuard::ready("Edit label, colors, and workflow overrides"),
                        cx.listener(move |this, _, _, cx| {
                            this.state.lock().editing_toolbar_item_id = Some(id_edit.clone());
                            this.load_editing_toolbar_item_into_inputs(cx);
                            cx.notify();
                        }),
                    )
                    .w(px(24.0))
                    .h(px(24.0)),
                )
                .child(
                    guarded_icon_btn(
                        t,
                        SharedString::from(format!("otb-del-{idx}")),
                        "trash",
                        false,
                        ActionGuard::check(
                            total_len > 1,
                            "Remove item from overlay toolbar",
                            "Cannot remove the last toolbar item",
                        ),
                        cx.listener(move |this, _, _, cx| {
                            let mut s = this.state.lock();
                            if idx < s.overlay_toolbar.len() && s.overlay_toolbar.len() > 1 {
                                s.overlay_toolbar.remove(idx);
                                s.save_all();
                            }
                            cx.notify();
                        }),
                    )
                    .w(px(24.0))
                    .h(px(24.0)),
                ),
        );
    }

    // Inline Edit Item Modal Panel (matching Image #6!)
    let edit_modal = editing_id.and_then(|eid| {
        items.iter().find(|x| x.id == eid).cloned().map(|item| {
            let eid_save = eid.clone();
            let eid_wf = eid.clone();
            group_box(t)
                .border_color(t.accent)
                .flex()
                .gap(px(14.0))
                // Left mini-sidebar (Item / Colors / Workflow)
                .child(
                    div()
                        .w(px(140.0))
                        .border_r_1()
                        .border_color(t.border_subtle)
                        .pr(px(10.0))
                        .flex()
                        .flex_col()
                        .gap(px(4.0))
                        .child(modal_tab_btn(t, modal_tab == 0, "Item", 0, cx))
                        .child(modal_tab_btn(t, modal_tab == 1, "Colors", 1, cx))
                        .child(modal_tab_btn(t, modal_tab == 2, "After-Capture", 2, cx)),
                )
                .child(
                    div()
                        .flex_1()
                        .flex()
                        .flex_col()
                        .gap(px(10.0))
                        .child(
                            div()
                                .text_sm()
                                .font_weight(FontWeight::BOLD)
                                .text_color(t.text_primary)
                                .child(format!("Edit Toolbar Item · {}", item.label)),
                        )
                        .when(modal_tab == 0, |d| {
                            d.child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(10.0))
                                    .child(div().w(px(100.0)).text_xs().text_color(t.text_secondary).child("Label / Tooltip:"))
                                    .child(div().flex_1().child(app.tb_item_label_input.clone())),
                            )
                        })
                        .when(modal_tab == 1, |d| {
                            d.child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(10.0))
                                    .child(div().w(px(100.0)).text_xs().text_color(t.text_secondary).child("Background Hex:"))
                                    .child(div().flex_1().child(app.tb_item_bg_input.clone())),
                            )
                        })
                        .when(modal_tab == 2, |d| {
                            let id1 = eid_wf.clone();
                            let id2 = eid_wf.clone();
                            let id3 = eid_wf.clone();
                            d.child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .gap(px(8.0))
                                    .child(
                                        div()
                                            .id("otb-wf-ov")
                                            .on_click(cx.listener(move |this, _, _, cx| {
                                                let mut s = this.state.lock();
                                                if let Some(x) = s.overlay_toolbar.iter_mut().find(|i| i.id == id1) {
                                                    x.workflow.override_enabled = !x.workflow.override_enabled;
                                                }
                                                s.save_all();
                                                cx.notify();
                                            }))
                                            .child(fluent_checkbox(t, item.workflow.override_enabled, "Override after-capture workflow")),
                                    )
                                    .child(
                                        div()
                                            .id("otb-wf-cp")
                                            .on_click(cx.listener(move |this, _, _, cx| {
                                                let mut s = this.state.lock();
                                                if let Some(x) = s.overlay_toolbar.iter_mut().find(|i| i.id == id2) {
                                                    x.workflow.copy_translated = !x.workflow.copy_translated;
                                                }
                                                s.save_all();
                                                cx.notify();
                                            }))
                                            .child(fluent_checkbox(t, item.workflow.copy_translated, "Copy translated result to clipboard")),
                                    )
                                    .child(
                                        div()
                                            .id("otb-wf-tts")
                                            .on_click(cx.listener(move |this, _, _, cx| {
                                                let mut s = this.state.lock();
                                                if let Some(x) = s.overlay_toolbar.iter_mut().find(|i| i.id == id3) {
                                                    x.workflow.speak_tts = !x.workflow.speak_tts;
                                                }
                                                s.save_all();
                                                cx.notify();
                                            }))
                                            .child(fluent_checkbox(t, item.workflow.speak_tts, "Speak translated result with TTS")),
                                    ),
                            )
                        })
                        .child(
                            div()
                                .flex()
                                .justify_end()
                                .gap(px(8.0))
                                .child(
                                    fluent_btn(t, false)
                                        .id("otb-modal-close")
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.state.lock().editing_toolbar_item_id = None;
                                            cx.notify();
                                        }))
                                        .child("Cancel"),
                                )
                                .child(
                                    fluent_btn(t, true)
                                        .id("otb-modal-save")
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            let lbl = this.tb_item_label_input.read(cx).value().trim().to_string();
                                            let bg = this.tb_item_bg_input.read(cx).value().trim().to_string();
                                            let mut s = this.state.lock();
                                            if let Some(x) = s.overlay_toolbar.iter_mut().find(|i| i.id == eid_save) {
                                                if !lbl.is_empty() {
                                                    x.label = lbl;
                                                }
                                                x.bg_color_hex = bg;
                                            }
                                            s.editing_toolbar_item_id = None;
                                            s.save_all();
                                            cx.notify();
                                        }))
                                        .child("Apply"),
                                ),
                        ),
                )
        })
    });

    div()
        .flex()
        .flex_col()
        .gap(px(12.0))
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(2.0))
                        .child(
                            div()
                                .text_base()
                                .font_weight(FontWeight::BOLD)
                                .text_color(t.text_primary)
                                .child("Overlay Window Toolbar"),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(t.text_muted)
                                .child("Customize floating Subtitle Overlay toolbar buttons: reorder, toggle visibility, assign rows (1-4), customize colors, or attach workflow overrides."),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.0))
                        .child(
                            fluent_btn(t, false)
                                .id("otb-add-new")
                                .on_click(cx.listener(|this, _, _, cx| {
                                    let mut s = this.state.lock();
                                    let n = s.overlay_toolbar.len() + 1;
                                    let new_id = format!("tb-custom-{n}");
                                    s.overlay_toolbar.push(OverlayToolbarItem {
                                        id: new_id.clone(),
                                        enabled: true,
                                        icon: "zap".into(),
                                        label: format!("Action {n}"),
                                        action: OverlayToolbarAction::CopyOriginal,
                                        row: 1,
                                        show_text: true,
                                        expand: false,
                                        bg_color_hex: String::new(),
                                        fg_color_hex: String::new(),
                                        workflow: Default::default(),
                                    });
                                    s.editing_toolbar_item_id = Some(new_id);
                                    s.save_all();
                                    drop(s);
                                    this.load_editing_toolbar_item_into_inputs(cx);
                                    cx.notify();
                                }))
                                .child("+ Add"),
                        )
                        .child(
                            fluent_btn(t, false)
                                .id("otb-go-tasks")
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.navigate_to_settings_section(SettingsSection::CustomTasks, cx);
                                }))
                                .child(fluent_icon("zap", 13.0, t.accent))
                                .child("Custom Tasks"),
                        )
                        .child(
                            fluent_btn(t, false)
                                .id("otb-reset")
                                .on_click(cx.listener(|this, _, _, cx| {
                                    let mut s = this.state.lock();
                                    s.overlay_toolbar = OverlayToolbarItem::default_toolbar();
                                    s.editing_toolbar_item_id = None;
                                    s.save_all();
                                    s.set_notice(InfoSeverity::Info, "Reset overlay toolbar to defaults.");
                                    cx.notify();
                                }))
                                .child("Reset"),
                        ),
                ),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(4.0))
                .child(section_label(t, "LIVE PREVIEW"))
                .child(preview_box),
        )
        .when_some(edit_modal, |d, m| d.child(m))
        .child(
            group_box(t)
                .p(px(0.0))
                .overflow_hidden()
                .child(rows),
        )
}

fn modal_tab_btn(
    t: FluentTheme,
    active: bool,
    label: &str,
    tab_idx: u8,
    cx: &mut Context<SpeechTranslateApp>,
) -> Stateful<Div> {
    div()
        .id(SharedString::from(format!("otb-mtab-{tab_idx}")))
        .px(px(10.0))
        .py(px(6.0))
        .rounded(px(5.0))
        .cursor_pointer()
        .when(active, |d| d.bg(t.bg_control))
        .hover(move |s| s.bg(rgba(0xffffff0a)))
        .on_click(cx.listener(move |this, _, _, cx| {
            this.state.lock().editing_toolbar_modal_tab = tab_idx;
            cx.notify();
        }))
        .text_xs()
        .text_color(if active { t.text_primary } else { t.text_secondary })
        .child(label.to_string())
}

// ---------------------------------------------------------------------------
// SHAREX-STYLE CUSTOM TASKS PAGE (Image #7)
// ---------------------------------------------------------------------------
pub fn render_custom_tasks_settings(
    app: &mut SpeechTranslateApp,
    t: FluentTheme,
    cx: &mut Context<SpeechTranslateApp>,
) -> Div {
    let (tasks, sel_id) = {
        let s = app.state.lock();
        (s.custom_tasks.clone(), s.selected_custom_task_id.clone())
    };
    let selected = sel_id
        .as_ref()
        .and_then(|id| tasks.iter().find(|x| &x.id == id).cloned())
        .or_else(|| tasks.first().cloned());

    let task_name_empty = app.task_name_input.read(cx).value().trim().is_empty();

    let mut task_list = div().flex().flex_col().gap(px(6.0));
    for task in &tasks {
        let tid = task.id.clone();
        let tid_run = task.id.clone();
        let tid_del = task.id.clone();
        let is_sel = selected.as_ref().map(|x| x.id == tid).unwrap_or(false);
        task_list = task_list.child(
            div()
                .id(SharedString::from(format!("ct-row-{tid}")))
                .p(px(10.0))
                .rounded(px(6.0))
                .bg(if is_sel { t.bg_control } else { t.bg_input })
                .border_1()
                .border_color(if is_sel { t.accent } else { t.border_subtle })
                .flex()
                .items_center()
                .justify_between()
                .gap(px(10.0))
                .cursor_pointer()
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.state.lock().selected_custom_task_id = Some(tid.clone());
                    cx.notify();
                }))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(2.0))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(8.0))
                                .child(
                                    div()
                                        .text_xs()
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(t.text_primary)
                                        .child(task.name.clone()),
                                )
                                .when(!task.hotkey.is_empty(), |d| {
                                    d.child(badge(rgba(0x22d3ee1f), t.accent, task.hotkey.clone()))
                                }),
                        )
                        .child(
                            div()
                                .text_size(px(11.0))
                                .text_color(t.text_muted)
                                .child(format!(
                                    "{} · {} step(s)",
                                    task.description,
                                    task.steps.len()
                                )),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.0))
                        .child(
                            guarded_btn(
                                t,
                                SharedString::from(format!("ct-run-{tid_run}")),
                                true,
                                ActionGuard::ready("Execute this custom workflow right now"),
                                cx.listener(move |this, _, _, cx| {
                                    this.run_custom_task(&tid_run, cx);
                                }),
                            )
                            .h(px(26.0))
                            .px(px(10.0))
                            .child("Run"),
                        )
                        .child(
                            guarded_icon_btn(
                                t,
                                SharedString::from(format!("ct-del-{tid_del}")),
                                "trash",
                                false,
                                ActionGuard::ready("Delete this custom task"),
                                cx.listener(move |this, _, _, cx| {
                                    let mut s = this.state.lock();
                                    s.custom_tasks.retain(|x| x.id != tid_del);
                                    s.selected_custom_task_id =
                                        s.custom_tasks.first().map(|x| x.id.clone());
                                    s.save_all();
                                    cx.notify();
                                }),
                            )
                            .w(px(26.0))
                            .h(px(26.0)),
                        ),
                ),
        );
    }

    let step_editor = selected.map(|task| {
        let tid = task.id.clone();
        let mut step_pills = div().flex().flex_col().gap(px(4.0));
        for (idx, st) in task.steps.iter().enumerate() {
            let tid_rm = tid.clone();
            step_pills = step_pills.child(
                div()
                    .px(px(10.0))
                    .py(px(5.0))
                    .rounded(px(4.0))
                    .bg(t.bg_input)
                    .border_1()
                    .border_color(t.border_subtle)
                    .flex()
                    .items_center()
                    .justify_between()
                    .text_xs()
                    .child(div().text_color(t.text_primary).child(format!("{}. {}", idx + 1, st.summary())))
                    .child(
                        guarded_icon_btn(
                            t,
                            SharedString::from(format!("ct-rmst-{idx}")),
                            "clear",
                            false,
                            ActionGuard::ready("Remove step"),
                            cx.listener(move |this, _, _, cx| {
                                let mut s = this.state.lock();
                                if let Some(tk) = s.custom_tasks.iter_mut().find(|x| x.id == tid_rm) {
                                    if idx < tk.steps.len() {
                                        tk.steps.remove(idx);
                                    }
                                }
                                s.save_all();
                                cx.notify();
                            }),
                        )
                        .w(px(22.0))
                        .h(px(22.0)),
                    ),
            );
        }

        let quick_steps: [(&str, CustomTaskStep); 7] = [
            ("+ Clear", CustomTaskStep::ClearSubtitles),
            ("+ Overlay", CustomTaskStep::ToggleOverlay),
            ("+ Start Mic", CustomTaskStep::StartMicCapture),
            ("+ Start Speaker", CustomTaskStep::StartSpeakerCapture),
            ("+ Stop Capture", CustomTaskStep::StopCapture),
            ("+ Copy TL", CustomTaskStep::CopyLatestTranslated),
            ("+ Speak TTS", CustomTaskStep::SpeakLatestTranslated),
        ];
        let mut add_bar = div().flex().items_center().gap(px(6.0)).flex_wrap();
        for (i, (lbl, step_val)) in quick_steps.into_iter().enumerate() {
            let tid_add = tid.clone();
            add_bar = add_bar.child(
                fluent_btn(t, false)
                    .id(SharedString::from(format!("ct-addst-{i}")))
                    .h(px(26.0))
                    .px(px(8.0))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        let mut s = this.state.lock();
                        if let Some(tk) = s.custom_tasks.iter_mut().find(|x| x.id == tid_add) {
                            tk.steps.push(step_val.clone());
                        }
                        s.save_all();
                        cx.notify();
                    }))
                    .child(lbl),
            );
        }

        let tid_cmd = tid.clone();
        group_box(t)
            .flex()
            .flex_col()
            .gap(px(8.0))
            .child(
                div()
                    .text_xs()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(t.text_primary)
                    .child(format!("Workflow Steps for '{}'", task.name)),
            )
            .child(step_pills)
            .child(add_bar)
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .child(div().flex_1().child(app.task_cmd_input.clone()))
                    .child(
                        fluent_btn(t, false)
                            .id("ct-add-cmd")
                            .h(px(28.0))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                let cmd = this.task_cmd_input.read(cx).value().trim().to_string();
                                if !cmd.is_empty() {
                                    let mut s = this.state.lock();
                                    if let Some(tk) = s.custom_tasks.iter_mut().find(|x| x.id == tid_cmd) {
                                        tk.steps.push(CustomTaskStep::RunShellCommand { command: cmd });
                                    }
                                    s.save_all();
                                    drop(s);
                                    this.task_cmd_input.update(cx, |i, cx| i.set_value("", cx));
                                    cx.notify();
                                }
                            }))
                            .child("+ Shell Command"),
                    ),
            )
    });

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
                        .text_base()
                        .font_weight(FontWeight::BOLD)
                        .text_color(t.text_primary)
                        .child("Custom Tasks (Hotkeys, IPC & Overlay Toolbar)"),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(t.text_muted)
                        .child("Build multi-step workflows (switch engines, toggle mic/speaker, open overlay, copy/speak subtitles, run commands) and trigger them with one click or hotkey."),
                ),
        )
        // New Custom Task form
        .child(
            group_box(t)
                .flex()
                .flex_col()
                .gap(px(8.0))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .child(div().flex_1().child(app.task_name_input.clone()))
                        .child(div().w(px(140.0)).child(app.task_hotkey_input.clone()))
                        .child(
                            guarded_btn(
                                t,
                                "ct-new",
                                true,
                                ActionGuard::check(
                                    !task_name_empty,
                                    "Create a new custom workflow task",
                                    "Enter a task name first",
                                ),
                                cx.listener(|this, _, _, cx| {
                                    let name = this.task_name_input.read(cx).value().trim().to_string();
                                    let desc = this.task_desc_input.read(cx).value().trim().to_string();
                                    let hk = this.task_hotkey_input.read(cx).value().trim().to_string();
                                    if name.is_empty() {
                                        return;
                                    }
                                    let id = format!(
                                        "task-{}",
                                        name.to_lowercase().replace(' ', "-")
                                    );
                                    {
                                        let mut s = this.state.lock();
                                        s.custom_tasks.push(CustomTask {
                                            id: id.clone(),
                                            name,
                                            description: if desc.is_empty() {
                                                "Custom multi-step workflow".into()
                                            } else {
                                                desc
                                            },
                                            hotkey: hk,
                                            steps: vec![CustomTaskStep::ToggleOverlay],
                                            after_workflow: Default::default(),
                                        });
                                        s.selected_custom_task_id = Some(id);
                                        s.save_all();
                                    }
                                    this.task_name_input.update(cx, |i, cx| i.set_value("", cx));
                                    this.task_desc_input.update(cx, |i, cx| i.set_value("", cx));
                                    cx.notify();
                                }),
                            )
                            .h(px(28.0))
                            .child("New Custom Task"),
                        ),
                )
                .child(app.task_desc_input.clone()),
        )
        .child(group_box(t).child(task_list))
        .when_some(step_editor, |d, se| d.child(se))
}

fn fmt_duration_short(secs: u64) -> String {
    if secs < 60 {
        format!("{secs}s")
    } else if secs < 3600 {
        format!("{}m {}s", secs / 60, secs % 60)
    } else {
        format!("{}h {}m", secs / 3600, (secs % 3600) / 60)
    }
}

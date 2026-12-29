use crate::app_view::SpeechTranslateApp;
use crate::fluent::*;
use crate::pages::settings_search::Locate;
use crate::state::InfoSeverity;
use gpui::prelude::FluentBuilder;
use gpui::*;
use st_models::{WorkerRole, trim_current_process_memory};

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
    let app_frac = (perf.app_ram_mb / total_ram_mb).clamp(0.0, 1.0);
    let workers_frac = (perf.total_workers_ram_mb / total_ram_mb).clamp(0.0, 1.0);

    let history_pts = perf.history.clone();
    let max_mb = history_pts
        .iter()
        .map(|s| s.app_ram_mb + s.workers_ram_mb)
        .fold(256.0f32, f32::max)
        * 1.25;

    let index = app.memory_position.and_then(|x| {
        let n = history_pts.len();
        n.checked_sub(1)
            .map(|last| ((x * n as f32) as usize).min(last))
    });
    let detail = if let Some(s) = index.and_then(|i| history_pts.get(i)) {
        format!(
            "Session {:02}:{:02}:{:02}    ·    Total {:.1} MB    ·    App {:.1} MB    ·    Workers {:.1} MB",
            s.uptime_secs / 3600,
            (s.uptime_secs / 60) % 60,
            s.uptime_secs % 60,
            s.app_ram_mb + s.workers_ram_mb,
            s.app_ram_mb,
            s.workers_ram_mb
        )
    } else {
        let current = perf.app_ram_mb + perf.total_workers_ram_mb;
        let peak = history_pts
            .iter()
            .map(|s| s.app_ram_mb + s.workers_ram_mb)
            .fold(current, f32::max);
        format!(
            "Now {current:.1} MB    ·    App {:.1} MB    ·    Workers {:.1} MB    ·    Recent peak {peak:.1} MB",
            perf.app_ram_mb, perf.total_workers_ram_mb
        )
    };
    let rect = std::rc::Rc::new(std::cell::Cell::new(Bounds::<Pixels>::default()));
    let tracked = rect.clone();
    let mem_chart = canvas(
        move |bounds, _window, _cx| tracked.set(bounds),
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
                    t.border_control,
                ));
            }

            let count = history_pts.len().max(1);
            let col_w = w / count as f32;
            for (i, sample) in history_pts.iter().enumerate() {
                let x = ox + i as f32 * col_w;
                let total_h =
                    (((sample.app_ram_mb + sample.workers_ram_mb) / max_mb).clamp(0.02, 1.0)) * h;
                let worker_h = ((sample.workers_ram_mb / max_mb).clamp(0.0, 1.0)) * h;
                let app_h = (total_h - worker_h).max(2.0);

                // Total area fill (teal/cyan tint)
                window.paint_quad(fill(
                    Bounds::new(
                        point(px(x), px(oy + h - total_h)),
                        size(px(col_w + 0.5), px(total_h)),
                    ),
                    t.accent.opacity(0.16),
                ));
                // Top cyan stroke
                window.paint_quad(fill(
                    Bounds::new(
                        point(px(x), px(oy + h - total_h)),
                        size(px(col_w + 0.5), px(2.0)),
                    ),
                    t.accent,
                ));
                // App baseline fill (purple/indigo accent)
                window.paint_quad(fill(
                    Bounds::new(
                        point(px(x), px(oy + h - app_h)),
                        size(px(col_w + 0.5), px(app_h)),
                    ),
                    rgba(0x818cf830),
                ));
                window.paint_quad(fill(
                    Bounds::new(
                        point(px(x), px(oy + h - app_h)),
                        size(px(col_w + 0.5), px(1.5)),
                    ),
                    rgb(0x818cf8),
                ));
                if index == Some(i) {
                    let marker = x + col_w / 2.;
                    window.paint_quad(fill(
                        Bounds::new(point(px(x), px(oy)), size(px(col_w), px(h))),
                        t.accent.opacity(0.18),
                    ));
                    window.paint_quad(fill(
                        Bounds::new(point(px(marker), px(oy)), size(px(1.5), px(h))),
                        t.text_primary,
                    ));
                    for height in [app_h, total_h] {
                        let y = (oy + h - height).clamp(oy, oy + h);
                        window.paint_quad(fill(
                            Bounds::new(point(px(marker - 3.), px(y - 3.)), size(px(6.), px(6.))),
                            t.text_primary,
                        ));
                    }
                }
            }
        },
    )
    .w_full()
    .h(px(120.0));

    let unload_all_guard = ActionGuard::check(
        !perf.workers.is_empty() || st_asr::kyutai_is_idle(),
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
                    .child(
                        div()
                            .w(px(8.0))
                            .h(px(8.0))
                            .rounded(px(999.0))
                            .bg(rgb(0x3b82f6)),
                    )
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
                            .child(div().text_size(px(11.0)).text_color(t.text_muted).child(
                                format!(
                                    "PID {} · Uptime {}",
                                    perf.app_pid,
                                    fmt_duration_short(perf.app_uptime_secs)
                                ),
                            )),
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
                            ActionGuard::ready(
                                "Release unused working-set pages from the GUI process",
                            ),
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
                            let Some(asr) = s.profiles.active_asr().cloned() else {
                                s.set_notice(
                                    InfoSeverity::Warning,
                                    "No ASR profile configured. Add one in Settings → STT / ASR first.",
                                );
                                cx.notify();
                                return;
                            };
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
                                        if role == st_models::WorkerRole::Asr {
                                            st_asr::unload_idle_kyutai();
                                            st_asr::onnx::unload_idle_onnx();
                                        }
                                        if s.config.performance.trim_memory_after_unload {
                                            trim_current_process_memory();
                                        }
                                        let pol = s.config.performance.clone();
                                        s.perf_snapshot = s.worker_manager.sample_now(&pol);
                                        s.set_notice(InfoSeverity::Info, format!("Unloaded {}.", role.display_name()));
                                        drop(s);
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

    let mut timeout_pills = div().flex().items_center().gap(px(4.0)).flex_wrap();
    for mins in [5u32, 15, 30, 60] {
        let active = policy.idle_timeout_mins == mins;
        timeout_pills = timeout_pills.child(
            fluent_btn(t, active)
                .id(SharedString::from(format!("perf-to-{mins}")))
                .h(px(26.0))
                .px(px(9.0))
                .on_click(cx.listener(move |this, _, _, cx| {
                    {
                        let mut s = this.state.lock();
                        s.config.performance.idle_timeout_mins = mins;
                        s.save_all();
                    }
                    this.perf_idle_timeout_input
                        .update(cx, |inp, cx| inp.set_value(mins.to_string(), cx));
                    cx.notify();
                }))
                .child(format!("{mins}m")),
        );
    }
    timeout_pills = timeout_pills
        .child(div().w(px(68.0)).child(app.perf_idle_timeout_input.clone()))
        .child(div().text_xs().text_color(t.text_muted).child("min"));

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
                                        crate::AppState::refresh_hardware(&this.state);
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
                                            crate::AppState::refresh_hardware(&this.state);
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
                                            let n = s.worker_manager.unload_all() + usize::from(st_asr::unload_idle_kyutai()) + usize::from(st_asr::onnx::unload_idle_onnx());
                                            if s.config.performance.trim_memory_after_unload {
                                                trim_current_process_memory();
                                            }
                                            let pol = s.config.performance.clone();
                                            s.perf_snapshot = s.worker_manager.sample_now(&pol);
                                            s.set_notice(
                                                InfoSeverity::Success,
                                                format!("Unloaded {n} worker process(es)."),
                                            );
                                            drop(s);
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
                        .child(div().id("memory-plot").debug_selector(||"memory-plot".into())
                            .on_hover(cx.listener(|this,over:&bool,_,cx|if !over {this.memory_position=None;cx.notify();}))
                            .on_mouse_move(cx.listener(move|this,ev:&MouseMoveEvent,_,cx|{
                                let bounds=rect.get();
                                let fraction=f32::from(ev.position.x-bounds.origin.x)/f32::from(bounds.size.width).max(1.);
                                this.memory_position=Some(fraction.clamp(0.,1.));
                                cx.notify();
                            }))
                            .child(mem_chart))
                        .child(div().text_xs().pt(px(7.)).when(index.is_some(), |d|d.debug_selector(||"memory-selection".into())).text_color(if index.is_some(){t.text_primary}else{t.text_secondary}).child(detail)),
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
                        .child(with_fluent_tooltip(div().id("app-ram").h_full().w(relative(app_frac)).bg(rgb(0x3b82f6)).hover(move|d|d.bg(t.accent)), t,
                            format!("App · {:.1} MB · {:.1}%",perf.app_ram_mb,app_frac*100.),false))
                        .when(workers_frac > 0.001, |d| {
                            d.child(with_fluent_tooltip(div().id("workers-ram").h_full().w(relative(workers_frac)).bg(rgb(0xa855f7)).hover(move|d|d.bg(t.accent)),t,
                                format!("Workers · {:.1} MB · {:.1}%",perf.total_workers_ram_mb,workers_frac*100.),false))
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
                            div().locate(app,t,"loaded-workers")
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
        ).locate(app,t,"auto-unload-idle-workers"))
        .child(setting_card(
            t,
            "history",
            "Idle unload timeout",
            "Minutes of inactivity before an idle background worker is terminated to free RAM & VRAM.",
            timeout_pills,
        ).locate(app,t,"idle-unload-timeout"))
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
        ).locate(app,t,"auto-unload-asr-workers"))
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
        ).locate(app,t,"auto-unload-translation-workers"))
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
        ).locate(app,t,"auto-unload-tts-workers"))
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
        ).locate(app,t,"preload-active-engines-on-startup"))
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
        ).locate(app,t,"trim-app-memory-after-unloading"))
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

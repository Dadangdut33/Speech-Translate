use crate::app_view::SpeechTranslateApp;
use crate::fluent::*;
use gpui::*;

/// Logs & Hardware Acceleration Telemetry Page — directly solves #81
/// ("如何确定显卡是否在运行" / verifying GPU compute execution & VRAM).
pub fn render_telemetry_logs(
    app: &mut SpeechTranslateApp,
    t: FluentTheme,
    cx: &mut Context<SpeechTranslateApp>,
) -> Div {
    let (snap, logs) = {
        let s = app.state.lock();
        (s.telemetry_snapshot.clone(), s.logs.clone())
    };

    let mut gpu_cards = div().flex().flex_col().gap(px(8.0));
    if snap.gpus.is_empty() {
        gpu_cards = gpu_cards.child(
            fluent_card(t).child(
                div()
                    .text_sm()
                    .text_color(t.text_secondary)
                    .child("No discrete NVIDIA/Metal GPU detected — running in high-speed CPU mode (quantized GGML Q5_1 & Moonshine ONNX recommended)."),
            ),
        );
    } else {
        for gpu in &snap.gpus {
            let vram_str = match (gpu.vram_used_mb, gpu.vram_total_mb) {
                (Some(u), Some(tot)) => format!("{u} MB / {tot} MB"),
                (None, Some(tot)) => format!("{tot} MB total"),
                _ => "Shared Unified Memory".into(),
            };
            gpu_cards = gpu_cards.child(
                fluent_card(t)
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(3.0))
                            .child(
                                div()
                                    .text_sm()
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(t.text_primary)
                                    .child(format!("{} ({})", gpu.name, gpu.vendor)),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(t.text_muted)
                                    .child(format!(
                                        "VRAM: {vram_str} • Compute Util: {}% • Accelerator: {}",
                                        gpu.compute_util_pct.map(|v| v.to_string()).unwrap_or_else(|| "N/A".into()),
                                        gpu.accelerator.label()
                                    )),
                            ),
                    )
                    .child(badge(rgba(0x6ccb5f24), t.success, gpu.accelerator.label())),
            );
        }
    }

    let mut log_rows = div().flex().flex_col().gap(px(4.0));
    for entry in logs.iter().rev().take(60) {
        let lvl_color = match entry.level.as_str() {
            "ERROR" => t.danger,
            "WARN" => t.warning,
            _ => t.accent,
        };
        log_rows = log_rows.child(
            div()
                .flex()
                .gap(px(8.0))
                .text_xs()
                .child(div().text_color(t.text_muted).child(entry.timestamp.clone()))
                .child(div().font_weight(FontWeight::BOLD).text_color(lvl_color).w(px(44.0)).child(entry.level.clone()))
                .child(div().text_color(t.text_primary).child(entry.message.clone())),
        );
    }

    div()
        .flex()
        .flex_col()
        .gap(px(12.0))
        .size_full()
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
                                .text_xl()
                                .font_weight(FontWeight::BOLD)
                                .text_color(t.text_primary)
                                .child("Hardware Telemetry & Logs"),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(t.text_muted)
                                .child("Live GPU/VRAM compute verification (#81) — note: Windows Task Manager's default 3D graph often shows ~2% even when CUDA/Compute is active."),
                        ),
                )
                .child(
                    fluent_button_base(t, true)
                        .id("tel-refresh")
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.state.lock().refresh_hardware();
                            cx.notify();
                        }))
                        .child("🔄 Refresh Hardware"),
                ),
        )
        .child(
            fluent_card(t)
                .flex()
                .items_center()
                .justify_between()
                .child(
                    div()
                        .text_xs()
                        .text_color(t.text_secondary)
                        .child(format!(
                            "CPU: {} ({} threads) • RAM: {:.1} / {:.1} GB • Active Backend: {} • Last RTF: {}",
                            snap.cpu_brand,
                            snap.cpu_cores,
                            snap.ram_used_mb as f32 / 1024.0,
                            snap.ram_total_mb as f32 / 1024.0,
                            snap.active_accelerator.label(),
                            snap.last_rtf
                                .map(|r| format!("{r:.2}x ({} ms)", snap.last_inference_ms.unwrap_or(0)))
                                .unwrap_or_else(|| "Idle".into())
                        )),
                ),
        )
        .child(gpu_cards)
        .child(
            fluent_card(t)
                .flex_1()
                .flex()
                .flex_col()
                .gap(px(8.0))
                .child(
                    div()
                        .text_xs()
                        .font_weight(FontWeight::BOLD)
                        .text_color(t.text_secondary)
                        .child("APPLICATION EVENT LOG"),
                )
                .child(log_rows),
        )
}

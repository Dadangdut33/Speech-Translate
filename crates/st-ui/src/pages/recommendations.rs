//! Compare published working sets with a local memory snapshot. No inference, network
//! or filesystem probes are needed to open the guide.
use crate::{app_view::SpeechTranslateApp, fluent::*};
use gpui::{prelude::FluentBuilder, *};
use st_core::AsrBackendTab;
use st_models::RuntimeAccelerator;

const TRIT: &str = "https://github.com/Hi9841/trit/blob/v0.27.4/docs/reference.md#select-a-model";
const WHISPER: &str = "https://github.com/ggml-org/whisper.cpp#memory-usage";
const GPU: &str = "https://github.com/Hi9841/trit/blob/v0.27.4/docs/reference.md#gpu";

struct Pick {
    id: &'static str,
    tab: AsrBackendTab,
    reason: &'static str,
    memory: &'static str,
}

// Use the same units as the respective tables. Treat MB as MiB for the
// comparison and round the GB estimates up. Do not extrapolate to quantizations.
fn shortlist(free_mib: u64, english: bool, european: bool) -> Vec<Pick> {
    use AsrBackendTab::{Trit, WhisperCpp};
    let mut picks = Vec::new();
    if european && free_mib >= 528 {
        picks.push(Pick {
            id: "trit-parakeet",
            tab: Trit,
            reason: "Compact dictation model for 25 European languages",
            memory: "528 MB",
        });
        if free_mib >= 961 {
            picks.push(Pick {
                id: "trit-parakeet-tdt-0.6b-v3",
                tab: Trit,
                reason: "Lowest word error rate in Trit’s six-model English comparison",
                memory: "961 MB",
            });
        }
    }
    if english && free_mib >= 211 {
        picks.push(Pick {
            id: "trit-moonshine",
            tab: Trit,
            reason: "Small English-only model for short clips",
            memory: "211 MB",
        });
    }
    if free_mib >= 205 {
        picks.push(Pick {
            id: "trit-whisper",
            tab: Trit,
            reason: "Multilingual recognition with a small memory footprint",
            memory: "205 MB",
        });
    }
    let tiers = [
        (3994, "whisper-large-v3", "~3.9 GB"),
        (2151, "whisper-medium", "~2.1 GB"),
        (852, "whisper-small", "~852 MB"),
        (388, "whisper-base", "~388 MB"),
        (273, "whisper-tiny", "~273 MB"),
    ];
    if let Some(&(_, id, memory)) = tiers.iter().find(|(required, ..)| free_mib >= *required) {
        picks.push(Pick {
            id,
            tab: WhisperCpp,
            reason: "Largest standard Whisper tier within the current RAM estimate",
            memory,
        });
    }
    picks
}

pub fn modal(
    app: &mut SpeechTranslateApp,
    t: FluentTheme,
    cx: &mut Context<SpeechTranslateApp>,
) -> impl IntoElement {
    let (hw, lang, picks) = {
        let s = app.state.lock();
        let hw = &s.telemetry_snapshot;
        let lang = s.config.source_language.to_lowercase();
        let european = s
            .registry
            .spec("trit-parakeet")
            .is_some_and(|spec| spec.languages.contains(&lang));
        let free = hw.ram_total_mb.saturating_sub(hw.ram_used_mb);
        let picks = shortlist(free, lang == "en", european)
            .into_iter()
            .filter_map(|p| {
                let spec = s.registry.spec(p.id)?;
                if spec.is_modified
                    || (!lang.is_empty()
                        && lang != "auto"
                        && !st_core::languages_for_asr_model(spec, &s.lang_cache)
                            .iter()
                            .any(|l| l.code == lang))
                {
                    return None;
                }
                Some((p, spec.display_name.clone(), spec.size_mb))
            })
            .collect::<Vec<_>>();
        (hw.clone(), lang.to_uppercase(), picks)
    };
    let free = hw.ram_total_mb.saturating_sub(hw.ram_used_mb);
    let ram = if hw.ram_total_mb == 0 {
        "RAM unavailable".into()
    } else {
        format!("{free} of {} MiB RAM free", hw.ram_total_mb)
    };
    let gpu = hw
        .primary_gpu()
        .map(|g| {
            let vram = match (g.vram_total_mb, g.vram_used_mb) {
                (Some(total), Some(used)) => {
                    format!("{} of {total} MiB VRAM free", total.saturating_sub(used))
                }
                (Some(total), None) => format!("{total} MiB VRAM"),
                _ => "VRAM unavailable".into(),
            };
            format!("{} · {vram}", g.name)
        })
        .unwrap_or_else(|| "No graphics adapter reported".into());
    let gpu_note = match hw.primary_gpu().map(|g| &g.accelerator) {
        Some(RuntimeAccelerator::Cuda) => {
            "For NVIDIA, try whisper.cpp CUDA or Trit GPU. Trit’s native CUDA path requires compute capability 8.0 or newer."
        }
        Some(RuntimeAccelerator::Metal) => {
            "For Apple GPUs, try Trit GPU with Metal. Candle engines require a Metal build."
        }
        Some(_) => {
            "Check Vulkan support before choosing a Vulkan build of whisper.cpp. Trit can also use GPU on supported models."
        }
        None => {
            "Start with a CPU runtime. Hardware detection can miss GPUs when drivers or monitoring tools are unavailable."
        }
    };
    let mut list=div().id("recommendations-list").flex_1().min_w(px(0.)).w_full().overflow_x_hidden().h_full().overflow_y_scroll()
        .track_scroll(&app.recommendations_scroll).pr_3().flex().flex_col().gap_2().text_xs().text_color(t.text_secondary)
        .child(group_box(t).w_full().min_w(px(0.)).flex_shrink_0().flex().flex_col().gap_1()
            .child(div().font_weight(FontWeight::SEMIBOLD).text_color(t.text_primary).child(format!("{} · {} logical CPUs",hw.cpu_brand,hw.cpu_cores)))
            .child(format!("{ram}   ·   Source language {lang}"))
            .child(gpu).child(gpu_note))
        .child(div().flex_shrink_0().text_color(t.text_primary).font_weight(FontWeight::SEMIBOLD).child("CPU options for your available RAM"))
        .when(picks.is_empty(),|d|d.child("No documented match for the available memory and source language. Check your language or free up memory and try again."));
    for (p, name, size) in picks {
        let exact_name = format!(r#""{name}""#);
        list = list.child(
            group_box(t)
                .w_full()
                .min_w(px(0.))
                .flex_shrink_0()
                .flex()
                .items_center()
                .gap_3()
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.))
                        .flex()
                        .flex_col()
                        .gap_1()
                        .child(
                            div()
                                .text_color(t.text_primary)
                                .font_weight(FontWeight::SEMIBOLD)
                                .child(name),
                        )
                        .child(p.reason)
                        .child(div().text_color(t.accent).child(format!(
                            "{} · {} RAM · {size} MB download",
                            p.tab.label(),
                            p.memory
                        ))),
                )
                .child(
                    fluent_btn(t, false)
                        .flex_shrink_0()
                        .id(SharedString::from(format!("recommend-{}", p.id)))
                        .debug_selector(move || format!("recommend-{}", p.id))
                        .child("View model")
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.recommendations_open = false;
                            super::settings::switch_asr_tab(this, p.tab, cx);
                            this.model_search_input.update(cx, |input, cx| {
                                input.set_value(exact_name.clone(), cx)
                            });
                            this.model_list_anchor.scroll_to(window, cx);
                            cx.notify();
                        })),
                ),
        );
    }
    list=list.child(div().flex_shrink_0().child("Trit measured 456 English clips on a Ryzen 9 7950X3D. The whisper.cpp figures are approximate. Allow extra RAM for the app, longer audio and translation. GPU support and speed vary by driver and build."))
        .child(div().flex_shrink_0().child("Only models with comparable published memory figures appear here. Other engines remain available in Speech & ASR."));
    let link = |label: &'static str, url: &'static str| {
        div()
            .id(label)
            .text_xs()
            .text_color(t.accent)
            .cursor_pointer()
            .child(label)
            .on_click(move |_, _, _| {
                let _ = open::that(url);
            })
    };
    div()
        .id("recommendations-shade")
        .absolute()
        .inset_0()
        .occlude()
        .bg(rgba(0x00000088))
        .flex()
        .items_center()
        .justify_center()
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(|this, _, _, cx| {
                cx.stop_propagation();
                this.recommendations_open = false;
                cx.notify();
            }),
        )
        .child(
            div()
                .id("recommendations-dialog")
                .debug_selector(|| "recommendations-dialog".into())
                .w(px(640.))
                .max_w(relative(0.95))
                .min_w(px(0.))
                .overflow_hidden()
                .h(px(640.))
                .max_h(relative(0.90))
                .rounded_lg()
                .shadow_lg()
                .bg(t.bg_popup)
                .border_1()
                .border_color(t.border_control)
                .p_4()
                .flex()
                .flex_col()
                .gap_3()
                .text_color(t.text_primary)
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(fluent_icon("cpu", 18., t.accent))
                        .child("Model recommendations"),
                )
                .child(
                    div()
                        .flex_1()
                        .min_h(px(0.))
                        .min_w(px(0.))
                        .w_full()
                        .overflow_hidden()
                        .relative()
                        .flex()
                        .child(list)
                        .child(fluent_v_scrollbar(t, &app.recommendations_scroll)),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_3()
                        .flex_wrap()
                        .child(link("Trit benchmarks", TRIT))
                        .child(link("GPU support", GPU))
                        .child(link("whisper.cpp memory", WHISPER))
                        .child(div().flex_1())
                        .child(
                            fluent_btn(t, true)
                                .id("close-recommendations")
                                .child("Close")
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.recommendations_open = false;
                                    cx.notify();
                                })),
                        ),
                ),
        )
}

#[cfg(test)]
mod tests {
    use super::shortlist;
    #[test]
    fn respects_language_and_memory_boundaries() {
        assert!(shortlist(0, true, true).is_empty());
        let ids = |ram, en, eu| {
            shortlist(ram, en, eu)
                .iter()
                .map(|p| p.id)
                .collect::<Vec<_>>()
        };
        assert_eq!(ids(205, true, true), ["trit-whisper"]);
        assert_eq!(ids(852, false, false), ["trit-whisper", "whisper-small"]);
        assert!(ids(528, false, true).contains(&"trit-parakeet"));
        assert!(!ids(960, true, true).contains(&"trit-parakeet-tdt-0.6b-v3"));
        assert!(ids(961, true, true).contains(&"trit-parakeet-tdt-0.6b-v3"));
    }
}

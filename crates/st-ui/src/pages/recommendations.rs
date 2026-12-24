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
            reason: "25 languages · low memory use",
            memory: "528 MB",
        });
        if free_mib >= 961 {
            picks.push(Pick {
                id: "trit-parakeet-tdt-0.6b-v3",
                tab: Trit,
                reason: "Parakeet TDT · 25 European languages",
                memory: "961 MB",
            });
        }
    }
    if english && free_mib >= 211 {
        picks.push(Pick {
            id: "trit-moonshine",
            tab: Trit,
            reason: "English · small download",
            memory: "211 MB",
        });
    }
    if free_mib >= 205 {
        picks.push(Pick {
            id: "trit-whisper",
            tab: Trit,
            reason: "Multilingual · small download",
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
            reason: "Largest Whisper tier within estimated free RAM",
            memory,
        });
    }
    picks
}

const VRAM: &str = "https://github.com/openai/whisper#available-models-and-languages";

// OpenAI documents these reference values for the original full-precision tiers.
// They are not measurements of a specific GGML or Trit build.
pub(super) fn whisper_reference(id: &str) -> Option<u64> {
    match id.strip_prefix("whisper-")?.trim_end_matches(".en") {
        "tiny" | "base" => Some(1),
        "small" => Some(2),
        "medium" => Some(5),
        "large-v3-turbo" => Some(6),
        "large-v1" | "large-v2" | "large-v3" => Some(10),
        _ => None,
    }
}

fn gpu_picks(available: Option<u64>, european: bool, metal: bool) -> Vec<Pick> {
    use AsrBackendTab::{Trit, WhisperCpp};
    let tiers = [
        (
            "whisper-large-v3",
            "~10 GB",
            "Multilingual · highest memory use",
        ),
        (
            "whisper-large-v3-turbo",
            "~6 GB",
            "Multilingual · reduced decoding work",
        ),
        (
            "whisper-medium",
            "~5 GB",
            "Multilingual · less memory than Large",
        ),
        ("whisper-small", "~2 GB", "Multilingual · lower memory use"),
        ("whisper-base", "~1 GB", "Multilingual · low memory use"),
    ];
    let mut options = Vec::new();
    if let Some((id, memory, reason)) = tiers.into_iter().find(|(id, ..)| {
        let required = whisper_reference(id).unwrap_or_default() * 1024;
        available.map_or(*id == "whisper-base", |free| free >= required)
    }) {
        options.push(Pick {
            id,
            tab: WhisperCpp,
            reason,
            memory,
        });
        if id != "whisper-base" && id != "whisper-small" {
            options.push(Pick {
                id: "whisper-small",
                tab: WhisperCpp,
                reason: "Smaller Whisper option",
                memory: "~2 GB",
            });
        }
    }
    if european && available.is_none_or(|v| v >= 1024) {
        options.push(Pick {
            id: "trit-parakeet-tdt-0.6b-v3",
            tab: Trit,
            reason: if metal {
                "Select GPU for Metal encoding on supported clips"
            } else {
                "GPU encoder for 25 European languages. Short clips may still use CPU."
            },
            memory: "VRAM unpublished",
        });
    }
    options
}

fn mib(value: u64) -> String {
    format!("{:.1} GiB", value as f64 / 1024.)
}

pub fn modal(
    app: &mut SpeechTranslateApp,
    t: FluentTheme,
    cx: &mut Context<SpeechTranslateApp>,
) -> impl IntoElement {
    let gpu_mode = app.recommend_gpu;
    let (hw, lang, picks) = {
        let s = app.state.lock();
        let hw = &s.telemetry_snapshot;
        let lang = s.config.source_language.to_lowercase();
        let european = s
            .registry
            .spec("trit-parakeet")
            .is_some_and(|spec| spec.languages.contains(&lang));
        let free = hw.ram_total_mb.saturating_sub(hw.ram_used_mb);
        let gpu = hw.primary_gpu();
        let metal = gpu.is_some_and(|g| g.accelerator == RuntimeAccelerator::Metal);
        let available = gpu.and_then(|g| {
            g.vram_total_mb
                .zip(g.vram_used_mb)
                .map(|(total, used)| total.saturating_sub(used))
        });
        let choices = if gpu_mode {
            gpu_picks(available, european, metal)
        } else {
            shortlist(free, lang == "en", european)
        };
        let picks = choices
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
                let pack = match p.tab {
                    AsrBackendTab::Trit => {
                        st_models::RuntimePackId::Speech(st_core::RustEngine::Trit)
                    }
                    _ if !gpu_mode => st_models::RuntimePackId::WhisperCpu,
                    _ if metal => st_models::RuntimePackId::WhisperMetal,
                    _ if gpu.is_some_and(|g| g.accelerator == RuntimeAccelerator::Cuda) => {
                        st_models::RuntimePackId::WhisperCuda
                    }
                    _ => st_models::RuntimePackId::WhisperVulkan,
                };
                let setup = if gpu_mode && gpu.is_none() {
                    "Verify GPU support".into()
                } else if s
                    .runtime_packs
                    .iter()
                    .any(|r| r.id == pack.as_str() && r.ready)
                {
                    format!("{} ready", pack.display_name())
                } else if pack.has_official_prebuilt() {
                    format!("Install {}", pack.display_name())
                } else {
                    format!("Build {}", pack.display_name())
                };
                Some((p, spec.display_name.clone(), spec.size_mb, setup))
            })
            .collect::<Vec<_>>();
        (hw.clone(), lang.to_uppercase(), picks)
    };
    let free = hw.ram_total_mb.saturating_sub(hw.ram_used_mb);
    let gpu = hw.primary_gpu();
    let free_vram = gpu
        .and_then(|g| g.vram_total_mb.zip(g.vram_used_mb))
        .map(|(t, u)| t.saturating_sub(u));
    let (hardware, memory, detail) = if gpu_mode {
        let memory = match gpu {
            Some(g) if g.accelerator == RuntimeAccelerator::Metal => "Shared memory".to_owned(),
            _ => free_vram
                .map(|v| format!("{} free VRAM", mib(v)))
                .unwrap_or_else(|| "Free VRAM unknown".to_owned()),
        };
        let note = match gpu.map(|g| &g.accelerator) {
            Some(RuntimeAccelerator::Metal) => {
                "Apple Silicon shares memory with the CPU. Start with Base and check memory pressure before scaling up."
            }
            Some(RuntimeAccelerator::Cuda) if free_vram.is_some() => {
                "Use CUDA for whisper.cpp. Select GPU on the profile after installing the runtime."
            }
            _ => {
                "These are starting points. Check the driver and available memory before choosing a GPU runtime."
            }
        };
        (
            gpu.map(|g| g.name.clone())
                .unwrap_or_else(|| "No GPU detected".into()),
            memory,
            note,
        )
    } else {
        (
            format!("{} · {} threads", hw.cpu_brand, hw.cpu_cores),
            format!("{} free RAM", mib(free)),
            "Choose a model that fits the available memory and includes the languages you need.",
        )
    };
    let mut list=div().id("recommendations-list").flex_1().min_w(px(0.)).w_full().overflow_x_hidden().h_full().overflow_y_scroll()
        .track_scroll(&app.recommendations_scroll).pr_3().flex().flex_col().gap_3().text_sm().text_color(t.text_secondary)
        .child(div().flex_shrink_0().min_w(px(0.)).w_full().flex().flex_col().gap_2()
            .child(div().flex().items_center().gap_2().flex_wrap()
                .child(div().min_w(px(0.)).flex_1().text_color(t.text_primary).font_weight(FontWeight::SEMIBOLD).child(hardware))
                .child(badge(t.bg_control,t.accent,memory)))
            .child(div().text_xs().child(detail)))
        .when(picks.is_empty(),|d|d.child("No reference model matches your available memory and language. Try the other device or free up memory."));
    for (p, name, size, setup) in picks {
        let metric = if gpu_mode {
            if p.tab == AsrBackendTab::Trit {
                p.memory.into()
            } else {
                format!("{} VRAM reference", p.memory)
            }
        } else {
            format!("{} RAM", p.memory)
        };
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
                                .text_base()
                                .font_weight(FontWeight::SEMIBOLD)
                                .child(name),
                        )
                        .child(div().text_xs().child(p.reason))
                        .child(
                            div()
                                .flex()
                                .flex_wrap()
                                .gap_2()
                                .items_center()
                                .text_xs()
                                .child(badge(t.bg_control, t.accent, metric))
                                .child(format!("{size} MB download")),
                        )
                        .child(div().text_xs().text_color(t.text_primary).child(setup)),
                )
                .child(
                    fluent_btn(t, false)
                        .flex_shrink_0()
                        .id(SharedString::from(format!("recommend-{}", p.id)))
                        .debug_selector(move || format!("recommend-{}", p.id))
                        .child("View model")
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.recommendations_open = false;
                            {
                                let mut s = this.state.lock();
                                s.model_list_scope = crate::state::ModelListScope::All;
                                s.model_lang_filter = "all".into();
                            }
                            super::settings::switch_asr_tab(this, p.tab, cx);
                            this.model_search_input
                                .update(cx, |input, cx| input.set_value(exact_name.clone(), cx));
                            this.model_list_anchor.scroll_to(window, cx);
                            cx.notify();
                        })),
                ),
        );
    }
    list=list.child(div().flex_shrink_0().text_xs().child(if gpu_mode{
        "OpenAI’s VRAM figures describe its Whisper implementation. Actual use in whisper.cpp depends on the backend and audio length. Leave space for other applications."
    }else{
        "Trit measured English clips on a Ryzen 9 7950X3D. The whisper.cpp figures are estimates. Long recordings and translation need additional memory."
    }));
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
                .w(px(720.))
                .max_w(relative(0.95))
                .min_w(px(0.))
                .overflow_hidden()
                .h(px(690.))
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
                        .child(div().text_lg().child("Model recommendations"))
                        .child(div().flex_1())
                        .child(badge(
                            t.bg_control,
                            t.text_secondary,
                            format!("Language · {lang}"),
                        )),
                )
                .child(
                    div()
                        .flex()
                        .gap_2()
                        .items_center()
                        .border_b_1()
                        .border_color(t.border_subtle)
                        .child(
                            pivot_tab(t, "GPU", gpu_mode)
                                .id("rec-gpu")
                                .debug_selector(|| "rec-gpu".into())
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.recommend_gpu = true;
                                    this.recommendations_scroll = ScrollHandle::new();
                                    cx.notify();
                                })),
                        )
                        .child(
                            pivot_tab(t, "CPU", !gpu_mode)
                                .id("rec-cpu")
                                .debug_selector(|| "rec-cpu".into())
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.recommend_gpu = false;
                                    this.recommendations_scroll = ScrollHandle::new();
                                    cx.notify();
                                })),
                        ),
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
                        .child(link("Whisper VRAM", VRAM))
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
    use super::{gpu_picks, shortlist};
    #[test]
    fn gpu_memory_tiers() {
        assert_eq!(
            gpu_picks(Some(6144), false, false)[0].id,
            "whisper-large-v3-turbo"
        );
        assert_eq!(gpu_picks(Some(2048), false, false)[0].id, "whisper-small");
        assert!(gpu_picks(Some(512), true, false).is_empty());
        assert_eq!(gpu_picks(None, false, true)[0].id, "whisper-base");
    }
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

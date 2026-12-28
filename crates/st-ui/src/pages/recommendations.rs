//! Live and batch recommendations use the local hardware snapshot and catalog.
use crate::{app_view::SpeechTranslateApp, fluent::*};
use gpui::*;
use st_core::AsrBackendTab;
use st_models::RuntimeAccelerator;

const TRIT: &str = "https://github.com/Hi9841/trit/blob/v0.27.4/docs/reference.md#select-a-model";
const WHISPER: &str = "https://github.com/ggml-org/whisper.cpp#memory-usage";
const GPU: &str = "https://github.com/Hi9841/trit/blob/v0.27.4/docs/reference.md#gpu";

mod guide;
mod ranking;
use gpui::prelude::FluentBuilder;
use guide::GuideInfo;
use ranking::{Candidate, Workload};
use st_models::RuntimePackId;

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

fn mib(value: u64) -> String {
    format!("{:.1} GiB", value as f64 / 1024.)
}

impl SpeechTranslateApp {
    pub(crate) fn open_asr_recommendations(&mut self, cx: &mut Context<Self>) {
        self.recommendations_scroll = ScrollHandle::new();
        self.recommend_batch = false;
        self.recommendations_open = true;
        cx.notify();
        self.check_asr_load();
    }

    fn check_asr_load(&self) {
        if !self.catalog_online {
            return;
        }
        let state = self.state.clone();
        let prev = {
            let mut s = state.lock();
            if s.recommendation_data.checking {
                return;
            }
            s.recommendation_data.checking = true;
            s.telemetry_snapshot.clone()
        };
        std::thread::spawn(move || {
            let sample = st_models::telemetry::LoadSample::measure(prev);
            let mut s = state.lock();
            let data = &mut s.recommendation_data;
            data.checking = false;
            data.failed = sample.is_none();
            data.sample = sample.map(|sample| (std::time::Instant::now(), sample));
            s.notify_ui();
        });
    }
}

fn workload(s: &crate::state::AppState, batch: bool) -> Workload<'_> {
    let data = &s.recommendation_data;
    let (hw, cpu_peak) = data.hardware(&s.telemetry_snapshot);
    Workload {
        hw,
        cpu_peak,
        batch,
        keep_gpu_free: data.keep_gpu_free,
        pace: data.live.pace(&s.config.source_language),
    }
}

struct Pick {
    candidate: Candidate,
    name: String,
    size: u32,
    setup: String,
    pack: RuntimePackId,
    proven: bool,
}

fn pick(
    s: &crate::state::AppState,
    candidates: Vec<Candidate>,
    lang: &str,
    workload: &Workload,
) -> Option<Pick> {
    let mut first = None;
    for candidate in candidates {
        let Some(spec) = s.registry.spec(candidate.id) else {
            continue;
        };
        if spec.is_modified {
            continue;
        }
        if !matches!(lang, "" | "auto")
            && !st_core::languages_for_asr_model(spec, &s.lang_cache)
                .iter()
                .any(|l| l.code == lang)
        {
            continue;
        }
        let mut pack = candidate.pack;
        let installed = |pack: RuntimePackId| {
            s.runtime_packs
                .iter()
                .any(|p| p.id == pack.as_str() && p.ready)
        };
        if pack == RuntimePackId::WhisperCuda
            && !installed(pack)
            && installed(RuntimePackId::WhisperVulkan)
        {
            pack = RuntimePackId::WhisperVulkan;
        }
        if !RuntimePackId::all().contains(&pack) || workload.too_slow(&candidate, pack) {
            continue;
        }
        let ready = installed(pack)
            || (pack == RuntimePackId::WhisperCpu && st_asr::WHISPER_CPP_ENABLED)
            || matches!(pack,RuntimePackId::Speech(engine) if s.rust_runtimes.contains_key(&engine));
        let status = if ready {
            "Ready"
        } else if pack.has_official_prebuilt() {
            "Install"
        } else {
            "Build or import"
        };
        let setup = format!("{} · {status}", pack.display_name());
        let proven = workload.proven(candidate.id, pack);
        if !proven && first.is_some() {
            continue;
        }
        let pick = Pick {
            candidate,
            name: spec.display_name.clone(),
            size: spec.size_mb,
            setup,
            pack,
            proven,
        };
        if proven || workload.batch || workload.pace.is_none() {
            return Some(pick);
        }
        first = Some(pick);
    }
    first
}

fn choices(s: &crate::state::AppState, batch: bool) -> (String, Option<Pick>, Option<Pick>) {
    let work = workload(s, batch);
    let language = s.config.source_language.to_lowercase();
    let lang = language.split(['-', '_']).next().unwrap_or_default();
    let european = s
        .registry
        .spec("trit-parakeet")
        .is_some_and(|spec| spec.languages.iter().any(|l| l == lang));
    let cpu = pick(s, work.cpu_candidates(lang == "en", european), lang, &work);
    let gpu = pick(s, work.gpu_candidates(), lang, &work);
    (
        if lang.is_empty() {
            "AUTO".into()
        } else {
            lang.to_uppercase()
        },
        cpu,
        gpu,
    )
}

/// Include both workloads in the model table, even when a model lacks
/// a curated tag. One model may suit multiple devices or workloads.
pub(super) fn model_labels(
    s: &crate::state::AppState,
) -> std::collections::HashMap<&'static str, String> {
    let mut labels = std::collections::HashMap::new();
    for (batch, workload) in [(false, "Live"), (true, "Batch")] {
        let (_, cpu, gpu) = choices(s, batch);
        for (option, device) in [(cpu, "CPU"), (gpu, "GPU")] {
            if let Some(p) = option {
                let text = labels.entry(p.candidate.id).or_insert_with(String::new);
                if !text.is_empty() {
                    text.push_str(" · ");
                }
                text.push_str(&format!("{workload} {device}"));
            }
        }
    }
    labels
}

pub fn modal(
    app: &mut SpeechTranslateApp,
    t: FluentTheme,
    cx: &mut Context<SpeechTranslateApp>,
) -> impl IntoElement {
    let batch = app.recommend_batch;
    let (hw, lang, cpu, gpu, info) = {
        let s = app.state.lock();
        let (lang, cpu, gpu) = choices(&s, batch);
        let work = workload(&s, batch);
        (work.hw.clone(), lang, cpu, gpu, GuideInfo::new(&s, &work))
    };
    let free = hw.ram_total_mb.saturating_sub(hw.ram_used_mb);
    let cpu_label = format!(
        "CPU · {} · {} threads · {} of {} RAM free",
        hw.cpu_brand,
        hw.cpu_cores,
        mib(free),
        mib(hw.ram_total_mb)
    );
    let gpu_label = match hw.primary_gpu() {
        None => "GPU · No supported device detected".into(),
        Some(g) => {
            let memory = if g.accelerator == RuntimeAccelerator::Metal {
                "Shared system memory".into()
            } else {
                g.vram_total_mb
                    .zip(g.vram_used_mb)
                    .map(|(total, used)| {
                        format!(
                            "{} of {} VRAM free",
                            mib(total.saturating_sub(used)),
                            mib(total)
                        )
                    })
                    .unwrap_or_else(|| "Free VRAM unknown".into())
            };
            format!("GPU · {} · {memory}", g.name)
        }
    };
    let note = if batch {
        "Batch favors accuracy and may take longer than the recording."
    } else {
        "Live starts small and reserves at least half of free RAM and VRAM for other apps."
    };
    let mut list = div()
        .id("recommendations-list")
        .flex_1()
        .min_w(px(0.))
        .w_full()
        .overflow_x_hidden()
        .h_full()
        .overflow_y_scroll()
        .track_scroll(&app.recommendations_scroll)
        .pr_3()
        .flex()
        .flex_col()
        .gap_3()
        .text_sm()
        .text_color(t.text_secondary)
        .child(
            div()
                .flex_shrink_0()
                .min_w(px(0.))
                .w_full()
                .flex()
                .flex_col()
                .gap_1()
                .child(div().text_color(t.text_primary).child(cpu_label))
                .child(div().text_color(t.text_primary).child(gpu_label))
                .child(div().text_xs().child(note))
                .child(info.controls(t, batch, cx))
                .child(
                    div()
                        .text_xs()
                        .text_color(t.text_secondary)
                        .child(info.pressure.clone()),
                )
                .when(!batch, |d| {
                    d.child(
                        div()
                            .text_xs()
                            .text_color(if info.slow {
                                t.warning
                            } else {
                                t.text_secondary
                            })
                            .child(info.feedback.clone()),
                    )
                }),
        );
    let prefer_cpu = match (&cpu, &gpu) {
        (Some(c), Some(_)) if c.proven => true,
        (Some(_), Some(g)) if g.proven => false,
        (Some(c), Some(g)) if batch => c.candidate.tier > g.candidate.tier,
        (Some(_), Some(_)) => info.prefer_cpu,
        _ => gpu.is_none(),
    };
    let same = matches!((&cpu,&gpu),(Some(a),Some(b)) if a.candidate.id==b.candidate.id);
    let mut choices = [("GPU", gpu), ("CPU", cpu)];
    if prefer_cpu {
        choices.reverse();
    }
    if info.checking {
        choices = [("CPU", None), ("GPU", None)];
    }
    let mut count = 0;
    for (device, pick) in choices {
        let Some(Pick {
            candidate,
            name,
            size,
            setup,
            pack,
            proven,
        }) = pick
        else {
            continue;
        };
        let tab = if matches!(pack, RuntimePackId::Speech(_)) {
            AsrBackendTab::Trit
        } else {
            AsrBackendTab::WhisperCpp
        };
        let metric = format!(
            "{} {} allowance",
            mib(candidate.mib),
            if device == "GPU" && pack != RuntimePackId::WhisperMetal {
                "VRAM"
            } else {
                "RAM"
            }
        );
        let rank = if count == 0 {
            if batch {
                "Recommended"
            } else if proven {
                "Keeping up"
            } else {
                "Start here"
            }
        } else {
            "Alternative"
        };
        let id = candidate.id;
        let selector = if same && count > 0 {
            format!("recommend-{device}-{id}")
        } else {
            format!("recommend-{id}")
        };
        count += 1;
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
                                .flex()
                                .flex_wrap()
                                .items_center()
                                .gap_2()
                                .child(badge(t.bg_control, t.accent, format!("{rank} · {device}")))
                                .child(
                                    div()
                                        .text_color(t.text_primary)
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .child(name),
                                ),
                        )
                        .child(div().text_xs().child(candidate.reason))
                        .child(
                            div()
                                .text_xs()
                                .child(format!("{metric} · {size} MB download")),
                        )
                        .child(div().text_xs().text_color(t.text_primary).child(setup)),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_2()
                        .flex_shrink_0()
                        .child(
                            fluent_btn(t, count == 1)
                                .id(SharedString::from(selector.clone()))
                                .debug_selector(move || selector.clone())
                                .child("View model")
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    this.recommendations_open = false;
                                    this.state.lock().model_list_scope =
                                        crate::state::ModelListScope::All;
                                    super::settings::switch_asr_tab(this, tab, cx);
                                    this.model_search_input.update(cx, |input, cx| {
                                        input.set_value(exact_name.clone(), cx)
                                    });
                                    this.model_list_anchor.scroll_to(window, cx);
                                    cx.notify();
                                })),
                        )
                        .child(
                            fluent_btn(t, false)
                                .id(SharedString::from(format!(
                                    "recommend-runtime-{}",
                                    pack.as_str()
                                )))
                                .debug_selector(move || {
                                    format!("recommend-runtime-{}", pack.as_str())
                                })
                                .child("View runtime")
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.recommendations_open = false;
                                    {
                                        let mut s = this.state.lock();
                                        s.selected_runtime_cards.insert(
                                            format!("asr-rt:{}", pack.backend()),
                                            pack.as_str().into(),
                                        );
                                        s.expanded_runtime_packs.insert(pack.as_str().into());
                                    }
                                    super::settings::switch_asr_tab(this, tab, cx);
                                })),
                        ),
                ),
        );
    }
    if info.checking {
        list = list.child("Checking CPU, RAM and GPU activity over four samples…");
    } else {
        if let Some(reason) = info.block {
            list = list.child(div().text_xs().child(reason));
        }
        if count == 0 {
            list=list.child("No safe starting point for this load and language. Close a busy app or free memory and recheck.");
        }
        list=list.child(div().flex_shrink_0().text_xs().child(
            "Memory allowances are planning estimates. View the model and runtime to set up a profile. These suggestions never switch your active profile."
        ));
    }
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
                            pivot_tab(t, "Live capture", !batch)
                                .id("rec-live")
                                .debug_selector(|| "rec-live".into())
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.recommend_batch = false;
                                    this.recommendations_scroll = ScrollHandle::new();
                                    cx.notify();
                                })),
                        )
                        .child(
                            pivot_tab(t, "Batch processing", batch)
                                .id("rec-batch")
                                .debug_selector(|| "rec-batch".into())
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.recommend_batch = true;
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

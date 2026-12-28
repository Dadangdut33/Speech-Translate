//! Live and batch recommendations use the local hardware snapshot and catalog.
use crate::{app_view::SpeechTranslateApp, fluent::*};
use gpui::*;

const TRIT: &str = "https://github.com/Hi9841/trit/blob/v0.27.4/docs/reference.md#select-a-model";
const WHISPER: &str = "https://github.com/ggml-org/whisper.cpp#memory-usage";
const GPU: &str = "https://github.com/Hi9841/trit/blob/v0.27.4/docs/reference.md#gpu";

mod cards;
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
        let animations = self.state.lock().config.animations.clone();
        self.animator.trigger_popup_open(&animations);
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
    ready: bool,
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
        let proven = workload.proven(candidate.id, pack);
        if !proven && first.is_some() {
            continue;
        }
        let pick = Pick {
            candidate,
            name: spec.display_name.clone(),
            size: spec.size_mb,
            ready,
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

/// Keep the title, workload selector and close action visible while the
/// comparison and hardware details scroll as a single document.
pub fn modal(
    app: &mut SpeechTranslateApp,
    t: FluentTheme,
    cx: &mut Context<SpeechTranslateApp>,
) -> impl IntoElement {
    let batch = app.recommend_batch;
    let (language, cpu, gpu, info) = {
        let s = app.state.lock();
        let (lang, cpu, gpu) = choices(&s, batch);
        let language = if lang == "AUTO" {
            "Auto detect".to_string()
        } else {
            s.lang_cache.name_for(&lang)
        };
        (language, cpu, gpu, GuideInfo::new(&s, &workload(&s, batch)))
    };
    let enter = app.animator.popup_enter.value();
    let scroll = &app.recommendations_scroll;
    let list=div().id("recommendations-list")
        .debug_selector(||"rec-body".into())
        .size_full().min_w(px(0.)).overflow_x_hidden().overflow_y_scroll()
        .track_scroll(scroll).px(px(20.)).py(px(16.))
        .flex().flex_col().gap(px(14.)).text_xs().text_color(t.text_secondary)
        .child(cards::comparison(t,&info,batch,cpu,gpu,cx))
        .when_some(info.block.filter(|_|!info.checking),|d,reason|{
            d.child(guide::notice(t,"info",t.accent,reason))
        })
        .child(info.hardware(t,cx))
        .when(!batch,|d|d.child(info.feedback(t)))
        .child(div().flex_shrink_0().text_color(t.text_secondary).child(
            "Memory figures are estimates. Viewing a model or runtime leaves your active profile unchanged."
        ));

    div()
        .id("recommendations-shade")
        .absolute()
        .inset_0()
        .occlude()
        .bg(rgba(0x00000080))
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
                .w(px(820.))
                .max_w(relative(0.95))
                .min_w(px(0.))
                .h(px(728.))
                .max_h(relative(0.94))
                .opacity(0.72 + 0.28 * enter)
                .overflow_hidden()
                .rounded(px(10.))
                .shadow_lg()
                .bg(t.bg_window)
                .border_1()
                .border_color(t.border_control)
                .flex()
                .flex_col()
                .text_color(t.text_primary)
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .child(header(t, language, batch, &info, cx))
                .child(
                    div()
                        .flex_1()
                        .min_h(px(0.))
                        .min_w(px(0.))
                        .w_full()
                        .overflow_hidden()
                        .relative()
                        .child(list)
                        .child(fluent_v_scrollbar(t, scroll)),
                )
                .child(footer(t, cx)),
        )
}

fn header(
    t: FluentTheme,
    language: String,
    batch: bool,
    info: &GuideInfo,
    cx: &mut Context<SpeechTranslateApp>,
) -> Div {
    let subtitle = if batch {
        "Prioritize accuracy when processing files. Larger models can take longer."
    } else {
        "Prioritize fast captions and leave at least half of free memory for other apps."
    };
    let tab = |id: &'static str,
               label: &'static str,
               target: bool,
               cx: &mut Context<SpeechTranslateApp>| {
        pivot_tab(t, label, batch == target)
            .id(id)
            .debug_selector(move || id.into())
            .on_click(cx.listener(move |this, _, _, cx| {
                if this.recommend_batch == target {
                    return;
                }
                this.recommend_batch = target;
                this.recommendations_scroll = ScrollHandle::new();
                let cfg = this.state.lock().config.animations.clone();
                this.animator.trigger_tab_switch(&cfg);
                cx.notify();
            }))
    };
    let title = div()
        .flex()
        .items_center()
        .gap_3()
        .child(
            div()
                .flex_shrink_0()
                .size(px(38.))
                .rounded(px(9.))
                .bg(t.accent.opacity(0.12))
                .flex()
                .items_center()
                .justify_center()
                .child(fluent_icon("waveform", 22., t.accent)),
        )
        .child(
            div()
                .flex_1()
                .min_w(px(0.))
                .flex()
                .flex_col()
                .gap_1()
                .child(
                    div()
                        .text_size(px(20.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .child("Model recommendations"),
                )
                .child(div().text_xs().text_color(t.text_secondary).child(subtitle)),
        )
        .child(
            div()
                .flex()
                .items_center()
                .gap_2()
                .max_w(relative(0.28))
                .text_xs()
                .text_color(t.text_secondary)
                .child(fluent_icon("globe", 14., t.text_secondary))
                .child(div().min_w(px(0.)).truncate().child(language)),
        );
    div()
        .flex_shrink_0()
        .flex()
        .flex_col()
        .gap(px(14.))
        .px(px(20.))
        .pt(px(18.))
        .bg(t.bg_popup)
        .border_b_1()
        .border_color(t.border_subtle)
        .child(title)
        .child(
            div()
                .flex()
                .items_center()
                .flex_wrap()
                .gap_2()
                .child(
                    div()
                        .flex()
                        .w(px(300.))
                        .max_w_full()
                        .gap_1()
                        .child(tab("rec-live", "Live capture", false, cx))
                        .child(tab("rec-batch", "Batch processing", true, cx)),
                )
                .child(div().flex_1())
                .when(!batch, |d| d.child(info.gpu_toggle(t, cx))),
        )
}

fn footer(t: FluentTheme, cx: &mut Context<SpeechTranslateApp>) -> Div {
    let links = [
        ("Whisper VRAM", VRAM),
        ("whisper.cpp memory", WHISPER),
        ("Trit benchmarks", TRIT),
        ("GPU support", GPU),
    ];
    div()
        .flex_shrink_0()
        .flex()
        .items_center()
        .gap_3()
        .px(px(20.))
        .py(px(12.))
        .bg(t.bg_popup)
        .border_t_1()
        .border_color(t.border_subtle)
        .child(
            div()
                .flex_1()
                .min_w(px(0.))
                .flex()
                .items_center()
                .flex_wrap()
                .gap_3()
                .text_xs()
                .child(fluent_icon("external-link", 13., t.text_secondary))
                .children(links.map(|(label, url)| {
                    div()
                        .id(label)
                        .cursor_pointer()
                        .text_color(t.accent)
                        .hover(move |s| s.text_color(t.accent_hover).underline())
                        .child(label)
                        .on_click(move |_, _, cx| cx.open_url(url))
                })),
        )
        .child(
            fluent_btn(t, false)
                .id("close-recommendations")
                .debug_selector(|| "close-recommendations".into())
                .flex_shrink_0()
                .w(px(108.))
                .child("Close")
                .on_click(cx.listener(|this, _, _, cx| {
                    this.recommendations_open = false;
                    cx.notify();
                })),
        )
}

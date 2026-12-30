//! Compare the same fields in the same order on both devices. Flex wrapping
//! stacks cards without changing their keyboard or reading order.
use super::{GuideInfo, Pick, mib};
use crate::{
    app_view::SpeechTranslateApp, fluent::*, pages::settings::switch_asr_tab, state::ModelListScope,
};
use gpui::{prelude::FluentBuilder, *};
use st_core::AsrBackendTab;
use st_models::RuntimePackId;

pub(super) fn comparison(
    t: FluentTheme,
    info: &GuideInfo,
    batch: bool,
    cpu: Option<Pick>,
    gpu: Option<Pick>,
    cx: &mut Context<SpeechTranslateApp>,
) -> Div {
    if info.checking {
        let animated = t.motion.enabled && !t.motion.reduce_motion;
        return message(
            t,
            "gauge",
            "Checking system load",
            "Sampling CPU, GPU and available memory four times.",
        )
        .when(animated, |d| {
            d.child(gpui_fluent_widgets::indeterminate_progress_bar_animated(
                t,
                "rec-sampling",
                true,
                3.,
            ))
        });
    }
    if cpu.is_none() && gpu.is_none() {
        return message(
            t,
            "info",
            "No match for the current load and language",
            "Free up memory or pause a busy app, then choose Recheck load.",
        )
        .debug_selector(|| "rec-empty".into());
    }
    let prefer_cpu = match (&cpu, &gpu) {
        (Some(c), Some(_)) if c.proven => true,
        (Some(_), Some(g)) if g.proven => false,
        (Some(c), Some(g)) if batch => c.candidate.tier > g.candidate.tier,
        (Some(_), Some(_)) => info.prefer_cpu,
        _ => gpu.is_none(),
    };
    let same = matches!((&cpu,&gpu),(Some(a),Some(b)) if a.candidate.id==b.candidate.id);
    let mut picks = [("GPU", gpu), ("CPU", cpu)];
    if prefer_cpu {
        picks.reverse();
    }
    let mut row = div()
        .flex_shrink_0()
        .w_full()
        .min_w(px(0.))
        .flex()
        .flex_wrap()
        .gap(px(12.));
    for (i, (device, pick)) in picks.into_iter().enumerate() {
        if let Some(pick) = pick {
            row = row.child(model_card(t, pick, device, i == 0, same, cx));
        }
    }
    row
}

fn message(t: FluentTheme, icon: &'static str, title: &'static str, detail: &'static str) -> Div {
    group_box(t)
        .flex_shrink_0()
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .min_h(px(194.))
        .gap_2()
        .child(fluent_icon(icon, 26., t.accent))
        .child(
            div()
                .text_base()
                .text_color(t.text_primary)
                .font_weight(FontWeight::SEMIBOLD)
                .child(title),
        )
        .child(div().text_xs().child(detail))
}

fn model_card(
    t: FluentTheme,
    pick: Pick,
    device: &'static str,
    primary: bool,
    same: bool,
    cx: &mut Context<SpeechTranslateApp>,
) -> Div {
    let Pick {
        candidate,
        name,
        size,
        ready,
        pack,
        proven,
    } = pick;
    let id = candidate.id;
    let selector = if same && !primary {
        format!("recommend-{device}-{id}")
    } else {
        format!("recommend-{id}")
    };
    let memory = if device == "GPU" && pack != RuntimePackId::WhisperMetal {
        "VRAM"
    } else {
        "RAM"
    };
    let accent = if primary { t.accent } else { t.text_secondary };
    let rank = if !primary {
        "Alternative"
    } else if proven {
        "Keeping up"
    } else {
        "Recommended"
    };
    let status = if ready {
        "Ready"
    } else if pack.has_official_prebuilt() {
        "Install needed"
    } else {
        "Build or import"
    };
    let engine = match pack {
        RuntimePackId::Speech(_) => pack.display_name().to_string(),
        _ => format!("whisper.cpp · {}", pack.device_label()),
    };
    let detail = |icon: &'static str, value: String| {
        div()
            .flex()
            .items_center()
            .gap(px(6.))
            .child(fluent_icon(icon, 13., t.text_secondary))
            .child(value)
    };
    let heading = div()
        .flex()
        .items_center()
        .gap_2()
        .child(fluent_icon(
            if device == "CPU" { "cpu" } else { "gpu" },
            17.,
            accent,
        ))
        .child(
            div()
                .text_sm()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(t.text_primary)
                .child(device),
        )
        .child(div().flex_1())
        .child(
            badge(
                if primary {
                    t.accent.opacity(0.12)
                } else {
                    t.bg_control
                },
                accent,
                rank,
            )
            .text_size(px(11.)),
        );
    let runtime = div()
        .flex()
        .flex_wrap()
        .gap_2()
        .items_center()
        .justify_between()
        .child(detail("terminal", engine))
        .child(
            div()
                .flex()
                .gap_1()
                .items_center()
                .child(div().size(px(6.)).rounded_full().bg(if ready {
                    t.success
                } else {
                    t.text_muted
                }))
                .child(status),
        );

    group_box(t)
        .flex_grow(1.)
        .flex_basis(px(318.))
        .min_w(px(0.))
        .debug_selector(move || {
            if primary {
                "rec-primary".into()
            } else {
                "rec-alternative".into()
            }
        })
        .flex()
        .flex_col()
        .gap(px(10.))
        .rounded(px(8.))
        .p(px(16.))
        .when(primary, |d| d.border_color(t.accent.opacity(0.65)))
        .child(heading)
        .child(
            div()
                .flex_grow(1.)
                .flex()
                .flex_col()
                .gap_1()
                .child(
                    div()
                        .text_size(px(18.))
                        .text_color(t.text_primary)
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(name.clone()),
                )
                .child(candidate.reason),
        )
        .child(
            div()
                .flex()
                .flex_wrap()
                .gap_3()
                .child(detail("download", format!("{size} MB download")))
                .child(detail(
                    "memory-stick",
                    format!("~{} {memory}", mib(candidate.mib)),
                )),
        )
        .child(fluent_divider(t))
        .child(runtime)
        .child(actions(t, pack, primary, selector, name, cx))
}

fn actions(
    t: FluentTheme,
    pack: RuntimePackId,
    primary: bool,
    selector: String,
    name: String,
    cx: &mut Context<SpeechTranslateApp>,
) -> Div {
    let tab = if matches!(pack, RuntimePackId::Speech(_)) {
        AsrBackendTab::Trit
    } else {
        AsrBackendTab::WhisperCpp
    };
    let exact_name = format!(r#""{name}""#);
    let model = fluent_btn(t, primary)
        .id(SharedString::from(selector.clone()))
        .debug_selector(move || selector.clone())
        .flex_1()
        .child("View model")
        .child(fluent_icon(
            "arrow-right",
            13.,
            if primary {
                t.accent_text
            } else {
                t.text_primary
            },
        ))
        .on_click(cx.listener(move |this, _, window, cx| {
            this.recommendations_open = false;
            this.state.lock().model_list_scope = ModelListScope::All;
            switch_asr_tab(this, tab, cx);
            this.model_search_input
                .update(cx, |input, cx| input.set_value(exact_name.clone(), cx));
            this.model_list_anchor.scroll_to(window, cx);
            cx.notify();
        }));
    let runtime = fluent_btn(t, false)
        .flex_1()
        .id(SharedString::from(format!(
            "recommend-runtime-{}",
            pack.as_str()
        )))
        .debug_selector(move || format!("recommend-runtime-{}", pack.as_str()))
        .child("View runtime")
        .on_click(cx.listener(move |this, _, _, cx| {
            this.recommendations_open = false;
            {
                let mut s = this.state.lock();
                s.selected_runtime_cards
                    .insert(format!("asr-rt:{}", pack.backend()), pack.as_str().into());
                s.expanded_runtime_packs.insert(pack.as_str().into());
            }
            switch_asr_tab(this, tab, cx);
        }));
    div()
        .flex()
        .items_center()
        .gap_2()
        .pt(px(2.))
        .child(model)
        .child(runtime)
}

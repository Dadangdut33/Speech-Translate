//! Only recognition models can be bound to an ASR profile. Other catalog
//! entries are available for file management in the same table.
use crate::app_view::SpeechTranslateApp;
use crate::fluent::*;
use crate::state::InfoSeverity;
use gpui::*;
use st_core::{AsrBackendTab, ComputeDevice, ModelKind, ModelRuntime, ModelSpec};

pub(super) const HELPER_HINT: &str =
    "Enable this model under Optional speech helpers in your profile. Requires ONNX Runtime.";

pub(super) fn file_note(t: FluentTheme, spec: &ModelSpec) -> Div {
    let id = format!("model-file-note-{}", spec.id);
    div()
        .debug_selector(move || id.clone())
        .text_size(px(11.))
        .text_color(t.text_secondary)
        .child(format!(
            "{} Enable in Optional speech helpers.",
            spec.description
        ))
}

pub(super) fn cell(
    t: FluentTheme,
    spec: &ModelSpec,
    tab: AsrBackendTab,
    active: bool,
    width: Pixels,
    cx: &mut Context<SpeechTranslateApp>,
) -> AnyElement {
    let id = spec.id.clone();
    let cell = div()
        .id(SharedString::from(format!("m-use-{id}")))
        .w(width)
        .flex_shrink_0();
    if spec.kind != ModelKind::Asr {
        return with_fluent_tooltip(
            cell.text_size(px(11.))
                .text_color(t.text_secondary)
                .child("Optional"),
            t,
            HELPER_HINT,
            false,
        )
        .into_any_element();
    }
    let fixed_cpu = matches!(
        spec.runtime,
        ModelRuntime::RustAsr(st_core::RustEngine::Qwen)
    );
    cell.cursor_pointer()
        .on_click(cx.listener(move |this, _, _, cx| {
            {
                let mut s = this.state.lock();
                let sel_id = s.settings_selected_asr_profile_id.clone();
                if let Some(p) = s
                    .profiles
                    .asr_profiles
                    .iter_mut()
                    .find(|x| x.id == sel_id && x.backend == tab)
                {
                    p.model_id = id.clone();
                    if fixed_cpu {
                        p.params.device = ComputeDevice::Cpu;
                    }
                    s.model_lang_page = 0;
                    s.ensure_source_language();
                    s.save_all();
                } else {
                    s.set_notice(
                        InfoSeverity::Info,
                        format!(
                            "Click Add under {} profiles first to select a model.",
                            tab.label()
                        ),
                    );
                }
            }
            cx.notify();
        }))
        .child(fluent_checkbox(t, active, "Use"))
        .into_any_element()
}

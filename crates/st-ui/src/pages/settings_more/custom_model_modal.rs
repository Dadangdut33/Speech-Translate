use super::proxy::prx_row;
use crate::app_view::SpeechTranslateApp;
use crate::dropdown_window::{
    DropdownOption, DropdownPopupWindow, DropdownRequest, popup_anchor_below_click,
};
use crate::fluent::*;
use crate::state::InfoSeverity;
use gpui::prelude::FluentBuilder;
use gpui::*;
use st_core::{AsrBackendTab, ModelRuntime};
use std::sync::Arc;

// ---------------------------------------------------------------------------
// 5. ADD CUSTOM MODEL MODAL WITH HUGGINGFACE / GITHUB FETCH INFO (Image #6)
// ---------------------------------------------------------------------------
pub fn render_custom_model_modal(
    app: &mut SpeechTranslateApp,
    t: FluentTheme,
    cx: &mut Context<SpeechTranslateApp>,
) -> Div {
    let (target_tts, asr_tab, target_label, base, options) = {
        let s = app.state.lock();
        let target_tts = s.custom_model_target_tts;
        let asr_tab = s.settings_asr_tab;
        if s.registry
            .spec(&s.model_template)
            .is_some_and(|m| m.runtime == ModelRuntime::OnnxNmt)
        {
            let base = s.registry.spec(&s.model_template).cloned();
            let opts = s
                .registry
                .nmt_specs()
                .filter(|m| !m.is_user_defined)
                .map(|m| {
                    DropdownOption::simple(
                        m.id.clone(),
                        m.display_name.clone(),
                        m.id == s.model_template,
                    )
                })
                .collect();
            (None, asr_tab, "Offline NMT", base, opts)
        } else if let Some(tts_tab) = target_tts {
            let base = s
                .registry
                .tts_templates(tts_tab)
                .find(|spec| spec.id == s.model_template)
                .or_else(|| s.registry.tts_templates(tts_tab).next())
                .cloned();
            let opts = s
                .registry
                .tts_templates(tts_tab)
                .map(|spec| {
                    DropdownOption::simple(
                        spec.id.clone(),
                        spec.display_name.clone(),
                        spec.id == s.model_template,
                    )
                })
                .collect::<Vec<_>>();
            (Some(tts_tab), asr_tab, tts_tab.label(), base, opts)
        } else {
            let base = s
                .registry
                .templates(asr_tab)
                .find(|spec| spec.id == s.model_template)
                .or_else(|| s.registry.templates(asr_tab).next())
                .cloned();
            let opts = s
                .registry
                .templates(asr_tab)
                .map(|spec| {
                    DropdownOption::simple(
                        spec.id.clone(),
                        spec.display_name.clone(),
                        spec.id == s.model_template,
                    )
                })
                .collect::<Vec<_>>();
            (None, asr_tab, asr_tab.label(), base, opts)
        }
    };
    let Some(base) = base else {
        return div().child(if target_tts.is_some() {
            "Choose a local TTS engine first."
        } else {
            "Choose a local speech method first."
        });
    };
    let nmt = base.runtime == ModelRuntime::OnnxNmt;
    let folder =
        nmt || matches!(base.runtime, ModelRuntime::RustAsr(_)) || base.runtime.is_onnx_asr();
    let state = app.state.clone();
    let (fetch_status, editing_id) = {
        let s = app.state.lock();
        (
            s.custom_model_fetch_status.clone(),
            s.editing_custom_model_id.clone(),
        )
    };
    let is_editing = editing_id.is_some();
    let url_empty = app
        .custom_model_url_input
        .read(cx)
        .value()
        .trim()
        .is_empty();
    let name_empty = app
        .custom_model_name_input
        .read(cx)
        .value()
        .trim()
        .is_empty();

    div().flex().flex_col().gap_3().text_color(t.text_primary)
        .child(div().text_lg().font_weight(FontWeight::SEMIBOLD).child(format!("{} model · {}",if is_editing{"Edit"}else{"Add"},target_label)))
        .child(div().text_xs().text_color(t.text_secondary).child("Choose the architecture your weights use. A repository inherits its template’s filenames unless you specify them below."))
        .child(combo_trigger(t,base.display_name.clone(),false).id("model-template").w_full().on_mouse_down(MouseButton::Left,
            cx.listener(move|this,ev:&MouseDownEvent,win,cx|{
                cx.stop_propagation();
                let out=state.clone();
                DropdownPopupWindow::open(this.state.clone(),DropdownRequest{
                    screen_origin:popup_anchor_below_click(win,ev.position,410.),width:410.,max_height:360.,searchable:true,
                    options:options.clone(),on_select:Arc::new(move|v|{let mut s=out.lock();s.model_template=v;s.notify_ui();})
                },cx)
            })))
        .child(div().text_xs().child("Hugging Face repository, file URL or local path"))
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(8.0))
                .child(div().flex_1().child(app.custom_model_url_input.clone()))
                .child(
                    guarded_btn(
                        t,
                        "cm-fetch-info",
                        false,
                        ActionGuard::check(
                            !url_empty,
                            "Fetch model metadata and exact filename from HuggingFace or GitHub",
                            "Paste a HuggingFace repo/file URL or GitHub URL first",
                        ),
                        cx.listener(|this, _, _, cx| {
                            this.fetch_custom_model_metadata(cx);
                        }),
                    )
                    .child(fluent_icon("download", 12.0, t.text_primary))
                    .child("Fetch info"),
                ),
        )
        .child(fluent_btn(t,false).id("model-browse-local").child(fluent_icon("folder",14.,t.text_primary))
            .child(if folder{"Choose model folder…"}else{"Choose local weights…"})
            .on_click(cx.listener(move|_,_,_,cx|{
                let (send,receive)=tokio::sync::oneshot::channel();
                std::thread::spawn(move||{
                    let dialog=rfd::FileDialog::new();
                    let path=if folder {dialog.pick_folder()}else if target_tts.is_none() && asr_tab==AsrBackendTab::WhisperCpp{dialog.add_filter("GGML",&["bin"]).pick_file()}else if target_tts==Some(st_core::TtsBackendTab::Pocket){dialog.add_filter("Pocket TTS",&["yaml","yml","safetensors"]).pick_file()}else{dialog.add_filter("ONNX",&["onnx"]).pick_file()};
                    let _=send.send(path);
                });
                cx.spawn(async move|weak,cx|{
                    if let Ok(Some(path))=receive.await {
                        let _=weak.update(cx,|this,cx|{
                            if !this.state.lock().custom_model_modal_open {return;}
                            this.custom_model_url_input.update(cx,|i,cx|i.set_value(path.display().to_string(),cx));
                            let name=path.file_stem().unwrap_or_default().to_string_lossy().to_string();
                            this.custom_model_name_input.update(cx,|i,cx|i.set_value(name,cx));
                            this.custom_model_file_input.update(cx,|i,cx|i.set_value("",cx));
                            this.custom_model_docs_input.update(cx,|i,cx|i.set_value("",cx));
                        });
                    }
                }).detach();
            })))
        .child(prx_row(t, "Display name:", app.custom_model_name_input.clone()))
        .child(prx_row(t, "Weight file(s):", app.custom_model_file_input.clone()))
        .when(nmt,|d|d.child(div().text_xs().text_color(t.text_secondary)
            .child("Match the template and translation direction. Include config.json, tokenizer.json, encoder_model_quantized.onnx and decoder_model_quantized.onnx. For a repository, Fetch info finds all four files.")))
        .when(base.runtime.is_onnx_asr(),|d|d.child(div().text_xs().text_color(t.text_secondary)
            .child("Use a Sherpa ONNX export matching the template. Include tokens.txt and one file per graph. Leave blank for the template filenames.")))
        .when(base.runtime == ModelRuntime::OnnxPiperTts,|d|d.child(div().text_xs().text_color(t.text_secondary)
            .child("For Piper Hugging Face checkpoints, include both the .onnx and .onnx.json files separated by a comma, or paste the .onnx file URL and click Fetch info.")))
        .when(base.runtime == ModelRuntime::PocketTts,|d|d.child(div().text_xs().text_color(t.text_secondary)
            .child("For custom Pocket TTS checkpoints, select a local .yaml config / .safetensors file or paste a Hugging Face repo containing a .yaml config and weights.")))
        .child(prx_row(t, "Original / Docs URL:", app.custom_model_docs_input.clone()))
        .child(prx_row(t, "Notes:", app.custom_model_notes_input.clone()))
        .when(!fetch_status.is_empty(), |d| {
            d.child(div().text_size(px(11.0)).text_color(t.accent).child(fetch_status))
        })
        .child(
            div()
                .flex()
                .justify_end()
                .gap(px(8.0))
                .child(
                    fluent_btn(t, false)
                        .id("cm-cancel")
                        .on_click(cx.listener(|this, _, _, cx| {
                            let mut s = this.state.lock();
                            s.custom_model_modal_open = false;
                            s.custom_model_target_tts = None;
                            s.editing_custom_model_id = None;
                            drop(s);
                            cx.notify();
                        }))
                        .child("Cancel"),
                )
                .child(
                    guarded_btn(
                        t,
                        "cm-save",
                        true,
                        ActionGuard::check(
                            !name_empty && !url_empty,
                            if is_editing {
                                "Update this custom model in user_models.json"
                            } else {
                                "Save this custom model into user_models.json"
                            },
                            "Fill in both URL/Model ID and Display name",
                        ),
                        cx.listener(move |this, _, _, cx| {
                            let raw_url = this.custom_model_url_input.read(cx).value().trim().to_string();
                            let name = this.custom_model_name_input.read(cx).value().trim().to_string();
                            let file_in = this.custom_model_file_input.read(cx).value().trim().to_string();
                            let docs_in = this.custom_model_docs_input.read(cx).value().trim().to_string();
                            let notes = this.custom_model_notes_input.read(cx).value().trim().to_string();

                            let (rt,editing,template)={
                                let s=this.state.lock();
                                (s.tokio_rt.clone(),s.editing_custom_model_id.clone(),s.model_template.clone())
                            };
                            let base=base.clone();
                            let model_name=name.clone();
                            let task=rt.spawn_blocking(move|| st_models::custom::custom_model(
                                &base, &model_name, &raw_url, &file_in, &docs_in, &notes,
                            ));
                            cx.spawn(async move|weak,cx|{
                            let model=task.await.unwrap_or_else(|_|Err("Could not validate the model files.".into()));
                            let _=weak.update(cx,|this,cx|{
                            let mut s = this.state.lock();
                            if !s.custom_model_modal_open
                                || s.editing_custom_model_id != editing
                                || s.model_template != template
                                || s.custom_model_target_tts != target_tts
                                || (target_tts.is_none() && s.settings_asr_tab != asr_tab)
                            {
                                return;
                            }
                            let result = model.and_then(|mut spec| {
                                if let Some(id) = s.editing_custom_model_id.clone() {
                                    spec.id = id;
                                    s.registry.update_model(spec)
                                } else {
                                    s.registry.add_custom_model(spec)
                                }.map_err(|e| e.to_string())
                            });
                            let saved = result.is_ok();
                            match result {
                                Ok(()) => {
                                    s.custom_model_modal_open = false;
                                    s.custom_model_target_tts = None;
                                    s.editing_custom_model_id = None;
                                    if nmt {
                                        s.nmt_files=None;
                                        s.nmt_page=0;
                                        s.nmt_installed_only=false;
                                        s.nmt_language.clear();
                                    } else if target_tts.is_some() {
                                        s.tts_models_table_page = 0;
                                    } else {
                                        s.models_table_page = 0;
                                    }
                                    s.set_notice(InfoSeverity::Success, format!("Saved {name} in {target_label}."));
                                }
                                Err(error) => s.custom_model_fetch_status = error,
                            }
                            drop(s);
                            if saved {
                                if nmt {
                                    this.nmt_search_input.update(cx, |i,cx| i.set_value(name,cx));
                                } else if target_tts.is_some() {
                                    this.tts_model_search_input.update(cx, |i, cx| i.set_value(name, cx));
                                } else {
                                    this.model_search_input.update(cx, |i, cx| i.set_value(name, cx));
                                }
                            }
                            cx.notify();
                            });
                            }).detach();
                        }),
                    )
                    .child(if is_editing { "Save Changes" } else { "Save" }),
                ),
        )
}

// ---------------------------------------------------------------------------
// 6. INTERACTIVE TRANSLATOR TESTER CARD (Point #23)

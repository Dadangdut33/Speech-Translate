use crate::app_view::SpeechTranslateApp;
use crate::fluent::*;
use crate::state::InfoSeverity;
use gpui::prelude::FluentBuilder;
use gpui::*;
use st_core::{
    ComputeDevice, ModelInferenceParams, ModelKind, ModelRuntime, ModelSource, ModelSpec,
    Quantization,
};
use st_models::{DownloadEvent, InstalledState, ModelDownloader};
use tokio_util::sync::CancellationToken;

/// 100% Transparent Model Hub & Profile Manager:
/// Inspect exact sources/URLs/paths/parameters, select active models, download/cancel/delete,
/// modify any built-in or custom model's settings, add custom local/HF/Cloud models, and manage Profiles.
pub fn render_model_hub(
    app: &mut SpeechTranslateApp,
    t: FluentTheme,
    cx: &mut Context<SpeechTranslateApp>,
) -> Div {
    let (
        kind_filter,
        show_profiles,
        inspecting_id,
        active_profile,
        profiles,
        models,
        downloads,
        vram_total_mb,
        models_dir,
        user_models_file,
        profiles_file,
    ) = {
        let s = app.state.lock();
        let vram = s
            .telemetry_snapshot
            .primary_gpu()
            .and_then(|g| g.vram_total_mb);
        (
            s.model_hub_tab,
            s.show_profiles_tab,
            s.inspecting_model_id.clone(),
            s.profiles.active().clone(),
            s.profiles.profiles.clone(),
            s.registry.list(s.model_hub_tab),
            s.active_downloads.clone(),
            vram,
            s.paths.models_dir.clone(),
            s.paths.user_models_file(),
            s.paths.profiles_file(),
        )
    };

    // Category Pivot Tabs
    let tabs: Vec<(Option<ModelKind>, bool, &str)> = vec![
        (None, false, "All Models"),
        (Some(ModelKind::Asr), false, "ASR (Speech)"),
        (Some(ModelKind::Vad), false, "VAD"),
        (Some(ModelKind::Alignment), false, "WhisperX Align"),
        (Some(ModelKind::Diarization), false, "Diarization"),
        (Some(ModelKind::TranslationNmt), false, "Offline NMT"),
        (Some(ModelKind::Tts), false, "TTS / S2S"),
        (None, true, "📋 Profiles"),
    ];

    let mut pivot = div().flex().items_center().gap(px(6.0)).flex_wrap();
    for (idx, (k_opt, is_prof, label)) in tabs.into_iter().enumerate() {
        let active = (!show_profiles && !is_prof && kind_filter == k_opt) || (show_profiles && is_prof);
        pivot = pivot.child(
            div()
                .id(SharedString::from(format!("mhub-tab-{idx}")))
                .px(px(11.0))
                .py(px(6.0))
                .rounded(px(6.0))
                .text_xs()
                .font_weight(FontWeight::SEMIBOLD)
                .cursor_pointer()
                .when(active, |d| d.bg(t.accent).text_color(t.accent_text))
                .when(!active, |d| {
                    d.bg(t.bg_layer)
                        .border_1()
                        .border_color(t.border_subtle)
                        .text_color(t.text_secondary)
                        .hover(move |s| s.bg(t.bg_card_hover))
                })
                .on_click(cx.listener(move |this, _, _, cx| {
                    let mut s = this.state.lock();
                    s.show_profiles_tab = is_prof;
                    if !is_prof {
                        s.model_hub_tab = k_opt;
                    }
                    cx.notify();
                }))
                .child(label),
        );
    }

    // Body: either Profiles Manager or Transparent Model List
    let mut body = div().flex().flex_col().gap(px(10.0));

    if show_profiles {
        body = body.child(
            fluent_card(t)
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
                                .text_sm()
                                .font_weight(FontWeight::BOLD)
                                .text_color(t.text_primary)
                                .child("Transparent Named Profiles (profiles.json)"),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(t.text_muted)
                                .child(format!("Config file: {}", profiles_file.display())),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .gap(px(8.0))
                        .child(
                            fluent_button_base(t, false)
                                .id("prof-open-json")
                                .on_click(cx.listener(move |_, _, _, _| {
                                    let _ = open::that(&profiles_file);
                                }))
                                .child("📄 Open profiles.json"),
                        )
                        .child(
                            fluent_button_base(t, true)
                                .id("prof-dup-active")
                                .on_click(cx.listener(|this, _, _, cx| {
                                    let mut s = this.state.lock();
                                    let cur_id = s.profiles.active().id.clone();
                                    let cur_name = s.profiles.active().name.clone();
                                    let n = s.profiles.profiles.len() + 1;
                                    let new_id = format!("custom-profile-{n}");
                                    let new_name = format!("{cur_name} (Copy {n})");
                                    if s.profiles.duplicate(&cur_id, new_id.clone(), new_name).is_ok() {
                                        let _ = s.profiles.set_active(&new_id);
                                        s.save_all();
                                        s.set_notice(InfoSeverity::Success, "Duplicated & activated new profile");
                                    }
                                    cx.notify();
                                }))
                                .child("+ Duplicate Active Profile"),
                        ),
                ),
        );

        for prof in profiles {
            let is_active = prof.id == active_profile.id;
            let pid_use = prof.id.clone();
            let pid_del = prof.id.clone();
            body = body.child(
                fluent_card(t)
                    .border_color(if is_active { t.accent } else { t.border_subtle })
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(12.0))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(4.0))
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(8.0))
                                    .child(
                                        div()
                                            .text_sm()
                                            .font_weight(FontWeight::BOLD)
                                            .text_color(t.text_primary)
                                            .child(prof.name.clone()),
                                    )
                                    .when(is_active, |d| d.child(badge(rgba(0x4cc2ff28), t.accent, "Active"))),
                            )
                            .child(div().text_xs().text_color(t.text_muted).child(prof.description.clone()))
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(6.0))
                                    .flex_wrap()
                                    .child(badge(t.bg_layer, t.text_secondary, format!("ASR: {}", prof.asr_model_id)))
                                    .child(badge(t.bg_layer, t.text_secondary, format!("TL: {}", prof.translator.label())))
                                    .child(badge(t.bg_layer, t.text_secondary, format!("{} → {}", prof.source_language, prof.target_language)))
                                    .when(prof.enable_forced_alignment, |d| d.child(badge(rgba(0x6ccb5f24), t.success, "WhisperX Align")))
                                    .when(prof.enable_diarization, |d| d.child(badge(rgba(0x6ccb5f24), t.success, "Diarization")))
                                    .when(prof.enable_s2s_tts, |d| d.child(badge(rgba(0xfce10024), t.warning, "S2S TTS"))),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(6.0))
                            .when(!is_active, |d| {
                                d.child(
                                    fluent_button_base(t, true)
                                        .id(SharedString::from(format!("prof-use-{pid_use}")))
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            let mut s = this.state.lock();
                                            let _ = s.profiles.set_active(&pid_use);
                                            s.save_all();
                                            cx.notify();
                                        }))
                                        .child("Activate"),
                                )
                            })
                            .child(
                                fluent_button_base(t, false)
                                    .id(SharedString::from(format!("prof-del-{pid_del}")))
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        let mut s = this.state.lock();
                                        if let Err(e) = s.profiles.delete(&pid_del) {
                                            s.set_notice(InfoSeverity::Warning, e.to_string());
                                        } else {
                                            s.save_all();
                                        }
                                        cx.notify();
                                    }))
                                    .child("🗑"),
                            ),
                    ),
            );
        }
    } else {
        for item in models {
            let spec = item.spec;
            let state = item.state;
            let mid = spec.id.clone();
            let is_selected = active_profile.asr_model_id == spec.id
                || active_profile.vad_model_id == spec.id
                || active_profile.tts_model_id.as_deref() == Some(spec.id.as_str())
                || active_profile.alignment_model_id.as_deref() == Some(spec.id.as_str())
                || active_profile.diarization_model_id.as_deref() == Some(spec.id.as_str());
            let is_inspecting = inspecting_id.as_deref() == Some(spec.id.as_str());
            let dl_progress = downloads.get(&spec.id).cloned();

            let source_summary = match &spec.source {
                ModelSource::HuggingFace { repo_id, files, .. } => {
                    format!("HF: {repo_id} ({})", files.join(", "))
                }
                ModelSource::DirectUrl { url, .. } => format!("URL: {url}"),
                ModelSource::LocalPath { path } => format!("Local: {path}"),
                ModelSource::CloudApi {
                    base_url,
                    remote_model_name,
                    ..
                } => format!("API: {base_url} • model={remote_model_name}"),
            };

            let vram_fits = vram_total_mb.map(|v| spec.vram_mb as u64 <= v);

            let mid_sel = mid.clone();
            let mid_dl = mid.clone();
            let mid_cancel = mid.clone();
            let mid_del = mid.clone();
            let mid_insp = mid.clone();
            let mid_dev = mid.clone();
            let mid_beam = mid.clone();
            let mid_fp16 = mid.clone();
            let mid_reset = mid.clone();
            let kind = spec.kind;

            let mut card = fluent_card(t)
                .border_color(if is_selected { t.accent } else { t.border_subtle })
                .flex()
                .flex_col()
                .gap(px(8.0))
                .child(
                    div()
                        .flex()
                        .items_start()
                        .justify_between()
                        .gap(px(12.0))
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .gap(px(4.0))
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap(px(6.0))
                                        .flex_wrap()
                                        .child(
                                            div()
                                                .text_sm()
                                                .font_weight(FontWeight::BOLD)
                                                .text_color(t.text_primary)
                                                .child(spec.display_name.clone()),
                                        )
                                        .child(badge(t.bg_layer, t.text_secondary, spec.runtime.label()))
                                        .child(badge(rgba(0x4cc2ff22), t.accent, spec.quantization.label()))
                                        .child(badge(
                                            if state.is_ready() {
                                                rgba(0x6ccb5f24)
                                            } else {
                                                t.bg_layer
                                            },
                                            if state.is_ready() { t.success } else { t.text_muted },
                                            state.badge_label(),
                                        ))
                                        .when(spec.is_user_defined, |d| {
                                            d.child(badge(rgba(0xc58af928), rgb(0xc58af9), "Custom"))
                                        })
                                        .when(spec.is_modified, |d| {
                                            d.child(badge(rgba(0xfce10028), t.warning, "Modified"))
                                        })
                                        .when(is_selected, |d| {
                                            d.child(badge(t.accent, t.accent_text, "Active in Profile"))
                                        }),
                                )
                                .child(
                                    div()
                                        .text_xs()
                                        .text_color(t.text_secondary)
                                        .child(spec.description.clone()),
                                )
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap(px(10.0))
                                        .text_xs()
                                        .text_color(t.text_muted)
                                        .child(format!("ID: {}", spec.id))
                                        .child(format!("Disk: ~{} MB", spec.size_mb))
                                        .child(format!(
                                            "Est. VRAM: {} MB{}",
                                            spec.vram_mb,
                                            match vram_fits {
                                                Some(true) if spec.vram_mb > 0 => " ✓ Fits GPU",
                                                Some(false) => " ⚠ Exceeds GPU VRAM",
                                                _ => "",
                                            }
                                        )),
                                )
                                .child(
                                    div()
                                        .text_xs()
                                        .text_color(t.text_muted)
                                        .child(source_summary),
                                ),
                        )
                        // Model Action Buttons
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(6.0))
                                .child(
                                    fluent_button_base(t, !is_selected)
                                        .id(SharedString::from(format!("mhub-sel-{mid_sel}")))
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            let mut s = this.state.lock();
                                            let p = s.profiles.active_mut();
                                            match kind {
                                                ModelKind::Asr => p.asr_model_id = mid_sel.clone(),
                                                ModelKind::Vad => p.vad_model_id = mid_sel.clone(),
                                                ModelKind::Alignment => p.alignment_model_id = Some(mid_sel.clone()),
                                                ModelKind::Diarization => p.diarization_model_id = Some(mid_sel.clone()),
                                                ModelKind::TranslationNmt => p.local_nmt_model_id = Some(mid_sel.clone()),
                                                ModelKind::Tts => p.tts_model_id = Some(mid_sel.clone()),
                                            }
                                            s.save_all();
                                            s.set_notice(
                                                InfoSeverity::Success,
                                                format!("Selected '{mid_sel}' in active profile"),
                                            );
                                            cx.notify();
                                        }))
                                        .child(if is_selected { "✓ Selected" } else { "Select" }),
                                )
                                .when(dl_progress.is_some(), |d| {
                                    d.child(
                                        fluent_button_base(t, false)
                                            .id(SharedString::from(format!("mhub-cancel-{mid_cancel}")))
                                            .on_click(cx.listener(move |this, _, _, cx| {
                                                let mut s = this.state.lock();
                                                if let Some(tok) = s.download_cancels.remove(&mid_cancel) {
                                                    tok.cancel();
                                                }
                                                s.active_downloads.remove(&mid_cancel);
                                                cx.notify();
                                            }))
                                            .child("Cancel"),
                                    )
                                })
                                .when(
                                    dl_progress.is_none()
                                        && matches!(state, InstalledState::NotDownloaded),
                                    |d| {
                                        d.child(
                                            fluent_button_base(t, false)
                                                .id(SharedString::from(format!("mhub-dl-{mid_dl}")))
                                                .on_click(cx.listener(move |this, _, _, cx| {
                                                    start_model_download(this, &mid_dl);
                                                    cx.notify();
                                                }))
                                                .child("⬇ Download"),
                                        )
                                    },
                                )
                                .when(
                                    dl_progress.is_none()
                                        && matches!(state, InstalledState::Installed { .. })
                                        && !matches!(spec.source, ModelSource::LocalPath { .. }),
                                    |d| {
                                        d.child(
                                            fluent_button_base(t, false)
                                                .id(SharedString::from(format!("mhub-del-{mid_del}")))
                                                .on_click(cx.listener(move |this, _, _, cx| {
                                                    let mut s = this.state.lock();
                                                    let _ = s.registry.delete_downloaded_files(&mid_del);
                                                    s.set_notice(InfoSeverity::Info, format!("Deleted local weights for {mid_del}"));
                                                    cx.notify();
                                                }))
                                                .child("🗑"),
                                        )
                                    },
                                )
                                .child(
                                    fluent_button_base(t, is_inspecting)
                                        .id(SharedString::from(format!("mhub-insp-{mid_insp}")))
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            let mut s = this.state.lock();
                                            if s.inspecting_model_id.as_deref() == Some(mid_insp.as_str()) {
                                                s.inspecting_model_id = None;
                                            } else {
                                                s.inspecting_model_id = Some(mid_insp.clone());
                                            }
                                            cx.notify();
                                        }))
                                        .child("⚙ Configure"),
                                ),
                        ),
                );

            // Download Progress Bar
            if let Some(prog) = dl_progress {
                let pct = prog.fraction();
                let mb = prog.downloaded_bytes as f64 / (1024.0 * 1024.0);
                card = card.child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(4.0))
                        .child(
                            div()
                                .text_xs()
                                .text_color(t.accent)
                                .child(format!(
                                    "Downloading {} ({}/{}) — {:.1} MB ({:.0}%)",
                                    prog.filename,
                                    prog.file_index,
                                    prog.total_files,
                                    mb,
                                    pct * 100.0
                                )),
                        )
                        .child(
                            div()
                                .h(px(6.0))
                                .w_full()
                                .rounded(px(999.0))
                                .bg(t.bg_input)
                                .child(
                                    div()
                                        .h_full()
                                        .w(relative(pct))
                                        .rounded(px(999.0))
                                        .bg(t.accent),
                                ),
                        ),
                );
            }

            // Transparent Model Settings & JSON Inspector Panel
            if is_inspecting {
                let spec_json = serde_json::to_string_pretty(&spec).unwrap_or_default();
                card = card.child(
                    div()
                        .mt(px(4.0))
                        .p(px(12.0))
                        .rounded(px(6.0))
                        .bg(t.bg_input)
                        .border_1()
                        .border_color(t.border_strong)
                        .flex()
                        .flex_col()
                        .gap(px(8.0))
                        .child(
                            div()
                                .text_xs()
                                .font_weight(FontWeight::BOLD)
                                .text_color(t.accent)
                                .child("TRANSPARENT MODEL PARAMETERS (Saved to user_models.json)"),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(8.0))
                                .flex_wrap()
                                .child(
                                    fluent_button_base(t, false)
                                        .id(SharedString::from(format!("mhub-dev-{mid_dev}")))
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            let mut s = this.state.lock();
                                            if let Some(mut m) = s.registry.get(&mid_dev).map(|x| x.spec) {
                                                m.params.device = match m.params.device {
                                                    ComputeDevice::Auto => ComputeDevice::Vulkan,
                                                    ComputeDevice::Vulkan => ComputeDevice::Cuda { device_index: 0 },
                                                    ComputeDevice::Cuda { .. } => ComputeDevice::Metal,
                                                    ComputeDevice::Metal => ComputeDevice::DirectMl { device_index: 0 },
                                                    ComputeDevice::DirectMl { .. } => ComputeDevice::Cpu,
                                                    _ => ComputeDevice::Auto,
                                                };
                                                let _ = s.registry.update_model(m);
                                            }
                                            cx.notify();
                                        }))
                                        .child(format!("Compute: {}", spec.params.device.label())),
                                )
                                .child(
                                    fluent_button_base(t, false)
                                        .id(SharedString::from(format!("mhub-beam-{mid_beam}")))
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            let mut s = this.state.lock();
                                            if let Some(mut m) = s.registry.get(&mid_beam).map(|x| x.spec) {
                                                m.params.beam_size = (m.params.beam_size % 5) + 1;
                                                let _ = s.registry.update_model(m);
                                            }
                                            cx.notify();
                                        }))
                                        .child(format!("Beam Size: {}", spec.params.beam_size)),
                                )
                                .child(
                                    fluent_button_base(t, spec.params.fp16)
                                        .id(SharedString::from(format!("mhub-fp16-{mid_fp16}")))
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            let mut s = this.state.lock();
                                            if let Some(mut m) = s.registry.get(&mid_fp16).map(|x| x.spec) {
                                                m.params.fp16 = !m.params.fp16;
                                                let _ = s.registry.update_model(m);
                                            }
                                            cx.notify();
                                        }))
                                        .child(format!("FP16: {}", if spec.params.fp16 { "ON" } else { "OFF" })),
                                )
                                .when(spec.is_modified, |d| {
                                    d.child(
                                        fluent_button_base(t, false)
                                            .id(SharedString::from(format!("mhub-reset-{mid_reset}")))
                                            .on_click(cx.listener(move |this, _, _, cx| {
                                                let mut s = this.state.lock();
                                                let _ = s.registry.reset_builtin_model(&mid_reset);
                                                s.set_notice(InfoSeverity::Info, format!("Reset {mid_reset} to curated defaults"));
                                                cx.notify();
                                            }))
                                            .child("↺ Reset Defaults"),
                                    )
                                }),
                        )
                        .child(
                            div()
                                .p(px(8.0))
                                .rounded(px(4.0))
                                .bg(t.bg_base)
                                .text_xs()
                                .text_color(t.text_muted)
                                .child(spec_json),
                        ),
                );
            }

            body = body.child(card);
        }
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
                                .child("Model Hub & Profiles"),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(t.text_muted)
                                .child("Transparent model configuration: inspect, modify, download, add custom local/HF/Cloud models, and manage Profiles."),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.0))
                        .child(
                            fluent_button_base(t, false)
                                .id("mhub-open-dir")
                                .on_click(cx.listener(move |_, _, _, _| {
                                    let _ = open::that(&models_dir);
                                }))
                                .child("📁 Models Dir"),
                        )
                        .child(
                            fluent_button_base(t, false)
                                .id("mhub-open-json")
                                .on_click(cx.listener(move |this, _, _, _| {
                                    let _ = this.state.lock().registry.save();
                                    let _ = open::that(&user_models_file);
                                }))
                                .child("📄 user_models.json"),
                        )
                        .child(
                            fluent_button_base(t, false)
                                .id("mhub-import-local")
                                .on_click(cx.listener(|this, _, _, cx| {
                                    if let Some(path) = rfd::FileDialog::new()
                                        .set_title("Import Local Model Weights (.bin, .gguf, .onnx)")
                                        .add_filter("Model Weights", &["bin", "gguf", "onnx"])
                                        .pick_file()
                                    {
                                        let fname = path
                                            .file_stem()
                                            .map(|x| x.to_string_lossy().to_string())
                                            .unwrap_or_else(|| "local-model".into());
                                        let ext = path
                                            .extension()
                                            .map(|e| e.to_string_lossy().to_lowercase())
                                            .unwrap_or_default();
                                        let runtime = if ext == "onnx" {
                                            ModelRuntime::OnnxSenseVoice
                                        } else {
                                            ModelRuntime::WhisperCpp
                                        };
                                        let mut s = this.state.lock();
                                        let id = format!("local-{fname}");
                                        let spec = ModelSpec {
                                            id: id.clone(),
                                            display_name: format!("Local • {fname}"),
                                            description: format!("User-imported local model from {}", path.display()),
                                            kind: ModelKind::Asr,
                                            runtime,
                                            quantization: Quantization::Custom("Local".into()),
                                            source: ModelSource::LocalPath {
                                                path: path.display().to_string(),
                                            },
                                            sha256: None,
                                            size_mb: (std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0) / (1024 * 1024)) as u32,
                                            vram_mb: 0,
                                            languages: vec!["multilingual".into()],
                                            supports_translate_to_en: true,
                                            supports_word_timestamps: true,
                                            supports_streaming: false,
                                            params: ModelInferenceParams::default(),
                                            is_user_defined: true,
                                            is_modified: false,
                                            tags: vec!["local".into(), "imported".into()],
                                        };
                                        let _ = s.registry.add_custom_model(spec);
                                        s.show_profiles_tab = false;
                                        s.inspecting_model_id = Some(id.clone());
                                        s.set_notice(InfoSeverity::Success, format!("Imported local model '{id}'"));
                                        cx.notify();
                                    }
                                }))
                                .child("📥 Import File..."),
                        )
                        .child(
                            fluent_button_base(t, true)
                                .id("mhub-add-custom")
                                .on_click(cx.listener(|this, _, _, cx| {
                                    let name = this.custom_model_name_input.read(cx).value().trim().to_string();
                                    let src = this.custom_model_source_input.read(cx).value().trim().to_string();
                                    let mut s = this.state.lock();
                                    let n = s.registry.list(None).len() + 1;
                                    let display = if name.is_empty() {
                                        format!("Custom Model #{n}")
                                    } else {
                                        name
                                    };
                                    let id = format!("custom-model-{n}");
                                    let (runtime, source) = if src.starts_with("http://") || src.starts_with("https://") {
                                        if src.ends_with(".bin") || src.ends_with(".gguf") || src.ends_with(".onnx") {
                                            let fname = src.rsplit('/').next().unwrap_or("model.bin").to_string();
                                            (
                                                ModelRuntime::WhisperCpp,
                                                ModelSource::DirectUrl {
                                                    url: src,
                                                    filename: fname,
                                                },
                                            )
                                        } else {
                                            (
                                                ModelRuntime::CloudCustomOpenAi,
                                                ModelSource::CloudApi {
                                                    base_url: src,
                                                    remote_model_name: display.clone(),
                                                    api_key_setting: "custom_asr_api_key".into(),
                                                },
                                            )
                                        }
                                    } else if src.contains('/') && !src.contains('\\') && !src.starts_with('/') {
                                        (
                                            ModelRuntime::WhisperCpp,
                                            ModelSource::HuggingFace {
                                                repo_id: src,
                                                revision: "main".into(),
                                                files: vec!["ggml-model.bin".into()],
                                            },
                                        )
                                    } else {
                                        (
                                            ModelRuntime::WhisperCpp,
                                            ModelSource::LocalPath {
                                                path: if src.is_empty() {
                                                    s.paths.models_dir.join("custom.bin").to_string_lossy().to_string()
                                                } else {
                                                    src
                                                },
                                            },
                                        )
                                    };
                                    let custom = ModelSpec {
                                        id: id.clone(),
                                        display_name: display,
                                        description: "User-added transparent model entry (editable in Configure or user_models.json).".into(),
                                        kind: ModelKind::Asr,
                                        runtime,
                                        quantization: Quantization::Custom("Custom".into()),
                                        source,
                                        sha256: None,
                                        size_mb: 0,
                                        vram_mb: 0,
                                        languages: vec!["multilingual".into()],
                                        supports_translate_to_en: true,
                                        supports_word_timestamps: true,
                                        supports_streaming: false,
                                        params: ModelInferenceParams::default(),
                                        is_user_defined: true,
                                        is_modified: false,
                                        tags: vec!["custom".into()],
                                    };
                                    let _ = s.registry.add_custom_model(custom);
                                    s.show_profiles_tab = false;
                                    s.inspecting_model_id = Some(id.clone());
                                    s.set_notice(InfoSeverity::Success, format!("Added custom model '{id}' → user_models.json"));
                                    cx.notify();
                                }))
                                .child("+ Add Custom"),
                        ),
                ),
        )
        .child(
            fluent_card(t)
                .flex()
                .items_center()
                .gap(px(8.0))
                .child(div().w(px(220.0)).child(app.custom_model_name_input.clone()))
                .child(div().flex_1().child(app.custom_model_source_input.clone())),
        )
        .child(pivot)
        .child(body)
}

fn start_model_download(app: &SpeechTranslateApp, model_id: &str) {
    let (spec, dest_dir, mirror, rt) = {
        let mut s = app.state.lock();
        let Some(item) = s.registry.get(model_id) else {
            return;
        };
        let dest = s.registry.model_dir_for(&item.spec);
        let mirror = s.config.huggingface_mirror.clone();
        let rt = s.tokio_rt.clone();
        let cancel = CancellationToken::new();
        s.download_cancels.insert(model_id.to_string(), cancel);
        s.set_notice(
            InfoSeverity::Info,
            format!("Starting resumable download for {}", item.spec.display_name),
        );
        (item.spec, dest, mirror, rt)
    };

    let state = app.state.clone();
    let cancel = state
        .lock()
        .download_cancels
        .get(model_id)
        .cloned()
        .unwrap_or_default();

    rt.spawn(async move {
        let downloader = ModelDownloader::new(mirror);
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
        let state_rx = state.clone();
        tokio::spawn(async move {
            while let Some(ev) = rx.recv().await {
                let mut s = state_rx.lock();
                match ev {
                    DownloadEvent::Progress(p) => {
                        s.active_downloads.insert(p.model_id.clone(), p);
                    }
                    DownloadEvent::Completed { model_id, path } => {
                        s.active_downloads.remove(&model_id);
                        s.download_cancels.remove(&model_id);
                        s.set_notice(
                            InfoSeverity::Success,
                            format!("Downloaded '{model_id}' → {}", path.display()),
                        );
                    }
                    DownloadEvent::Failed { model_id, error } => {
                        s.active_downloads.remove(&model_id);
                        s.download_cancels.remove(&model_id);
                        s.set_notice(
                            InfoSeverity::Error,
                            format!("Download failed for '{model_id}': {error}"),
                        );
                    }
                    DownloadEvent::Cancelled { model_id } => {
                        s.active_downloads.remove(&model_id);
                        s.download_cancels.remove(&model_id);
                        s.set_notice(InfoSeverity::Warning, format!("Cancelled download '{model_id}'"));
                    }
                }
            }
        });

        let _ = downloader
            .download_model(&spec, &dest_dir, cancel, Some(tx))
            .await;
    });
}

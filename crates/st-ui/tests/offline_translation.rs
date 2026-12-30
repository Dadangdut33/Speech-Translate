//! Isolated interaction tests for profile binding and directional Argos packs.
use gpui::{TestAppContext, VisualTestContext};
use st_core::{ProfileStore, TranslatorTab};
use st_ui::{AppState, SpeechTranslateApp, state::SettingsSection};

fn click(view: &mut VisualTestContext, app: &gpui::Entity<SpeechTranslateApp>, id: &'static str) {
    let pos = scroll_to(view, app, id).center();
    view.simulate_click(pos, Default::default());
    view.refresh().unwrap();
}

fn scroll_to(
    view: &mut VisualTestContext,
    app: &gpui::Entity<SpeechTranslateApp>,
    id: &'static str,
) -> gpui::Bounds<gpui::Pixels> {
    view.refresh().unwrap();
    let bounds = view
        .debug_bounds(id)
        .unwrap_or_else(|| panic!("Missing {id}"));
    app.update(view, |app, cx| {
        let scroll = &app.settings_scroll_handle;
        let y = scroll.offset().y + scroll.bounds().origin.y - bounds.origin.y + gpui::px(48.);
        scroll.set_offset(gpui::point(gpui::px(0.), y.min(gpui::px(0.))));
        cx.notify();
    });
    view.refresh().unwrap();
    view.debug_bounds(id).unwrap()
}

#[gpui::test]
fn profile_model_selection_is_independent_and_persists(cx: &mut TestAppContext) {
    let dir = std::env::temp_dir().join(uuid::Uuid::new_v4().to_string());
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    let state = AppState::init_in_dir(rt.handle().clone(), Some(dir.clone()));
    let active = {
        let mut s = state.lock();
        s.config.animations.enabled = false;
        s.config.nmt_offline.beam_size = 4;
        let mut gpu = st_models::runtimes::verify_runtime_pack(
            st_models::RuntimePackId::OnnxGpu,
            &s.paths.runtimes_dir,
            st_core::RuntimeResolutionMode::AppOnly,
            false,
            false,
        );
        gpu.state = st_models::RuntimePackState::MissingFiles {
            dir: gpu.path.clone(),
            reason: "Missing test dependency".into(),
        };
        gpu.has_official_prebuilt = true;
        s.runtime_packs.retain(|p| p.id != "onnx-gpu");
        s.runtime_packs.push(gpu);
        s.settings_tl_tab = TranslatorTab::OfflineOnnxNmt;
        s.profiles.active_translator_profile_id.clone()
    };
    let (app, view) =
        cx.add_window_view(|_, cx| SpeechTranslateApp::new_headless(state.clone(), cx));
    app.update(view, |app, cx| {
        app.navigate_to_settings_section(SettingsSection::Translation, cx)
    });
    click(view, &app, "nmt-profile-copy");
    let copied = state.lock().settings_selected_tl_profile_id.clone();
    assert_ne!(copied, "nmt-nllb-600m");
    click(view, &app, "nmt-dev-gpu");
    assert_eq!(state.lock().selected_runtime_cards["nmt:onnx"], "onnx-gpu");
    assert!(view.debug_bounds("runtime-install-onnx-gpu").is_none());
    assert!(view.debug_bounds("runtime-repair-onnx-gpu").is_some());
    click(view, &app, "nmt-select-onnx-opus-mt-en-id");
    app.update(view, |app, cx| {
        app.tl_prof_name_input.update(cx, |input, cx| {
            input.set_value("Indonesian", cx);
            cx.emit(st_ui::text_input::TextInputEvent::Changed(
                "Indonesian".into(),
            ));
        })
    });
    view.refresh().unwrap();
    {
        let s = state.lock();
        assert_eq!(s.profiles.active_translator_profile_id, active);
        assert_eq!(s.tl_test_engine, copied);
        assert_eq!(s.tl_test_to, "id");
        assert_eq!(s.fixed_nmt_pair(&copied), Some(("en".into(), "id".into())));
        let languages = s.languages_for_translator_id(&copied);
        assert_eq!(
            languages
                .iter()
                .map(|l| l.code.as_str())
                .collect::<Vec<_>>(),
            ["en", "id"]
        );
        let file = dir.join("test-profiles.json");
        s.profiles.save(&file).unwrap();
        let profiles = ProfileStore::load_or_create(&file);
        let find = |id: &str| {
            profiles
                .translator_profiles
                .iter()
                .find(|p| p.id == id)
                .unwrap()
        };
        let profile = find(&copied);
        assert_eq!(profile.name, "Indonesian");
        let base = s.config.translation_settings(&s.paths);
        for cfg in [
            st_ui::app_view::build_translator_config_from_profile(&base, profile),
            st_asr::config_with_translator_profile(&base, profile),
        ] {
            let options = cfg.offline.unwrap().1;
            assert_eq!(options.model_id, "onnx-opus-mt-en-id");
            assert_eq!(options.beam_size, 4);
            assert_eq!(options.compute_device, st_core::ComputeDevice::Gpu);
        }
        assert_eq!(
            find("nmt-nllb-600m")
                .nmt_settings(&s.config.nmt_offline)
                .model_id,
            st_models::nmt::NLLB
        );
    }
    click(view, &app, "nmt-dev-cpu");
    assert_eq!(state.lock().selected_runtime_cards["nmt:onnx"], "onnx-cpu");
    click(view, &app, "nmt-profile-add");
    assert_ne!(state.lock().settings_selected_tl_profile_id, copied);
    click(view, &app, "nmt-add-custom");
    {
        let s = state.lock();
        assert!(s.custom_model_modal_open);
        assert_eq!(s.model_template, st_models::nmt::NLLB);
    }
    let _ = std::fs::remove_dir_all(dir);
}

#[gpui::test]
fn argos_table_select_all_filter_and_use(cx: &mut TestAppContext) {
    let dir = std::env::temp_dir().join(uuid::Uuid::new_v4().to_string());
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    let state = AppState::init_in_dir(rt.handle().clone(), Some(dir.clone()));
    {
        let mut s = state.lock();
        s.config.animations.enabled = false;
        s.settings_tl_tab = TranslatorTab::Argos;
        s.argos_loaded = Some((
            s.paths.runtimes_dir.clone(),
            s.paths.models_dir.clone(),
            s.paths.cache_dir.clone(),
        ));
        s.argos_catalog.ready = true;
        s.argos_catalog.uv_version = Some("0.9.18".into());
        s.argos_catalog.argos_version = Some("1.10.0".into());
        s.argos_releases.uv = Some("0.14.0".into());
        s.argos_releases.argos = vec!["1.11.0".into(), "1.10.0".into()];
        for (from, to, name, target, installed) in [
            ("ja", "en", "Japanese", "English", true),
            ("en", "id", "English", "Indonesian", false),
            ("en", "ja", "English", "Japanese", false),
        ] {
            let mut pack: st_translate::argos::Pack = serde_json::from_value(serde_json::json!({
                "from_code":from,"to_code":to,"from_name":name,"to_name":target
            }))
            .unwrap();
            pack.installed = installed;
            s.argos_catalog.packs.push(pack);
        }
    }
    let (app, view) =
        cx.add_window_view(|_, cx| SpeechTranslateApp::new_headless(state.clone(), cx));
    app.update(view, |app, cx| {
        app.navigate_to_settings_section(SettingsSection::Translation, cx)
    });
    view.refresh().unwrap();
    for id in ["argos-folder", "argos-install", "argos-update-uv"] {
        assert!(view.debug_bounds(id).is_some());
    }
    for (option, expected) in [("ddwin-opt-1", "1.11.0"), ("ddwin-opt-0", "")] {
        let position = scroll_to(view, &app, "argos-version").center();
        view.simulate_mouse_down(position, gpui::MouseButton::Left, Default::default());
        view.run_until_parked();
        let popup = state.lock().dropdown_popup_win.unwrap();
        let mut dropdown = VisualTestContext::from_window(popup, view);
        dropdown.refresh().unwrap();
        let pos = dropdown.debug_bounds(option).unwrap().center();
        dropdown.simulate_click(pos, Default::default());
        view.run_until_parked();
        app.update(view, |_, cx| cx.notify());
        view.refresh().unwrap();
        let s = state.lock();
        assert_eq!(s.config.argos_version, expected);
        assert_eq!(s.argos_catalog.argos_version.as_deref(), Some("1.10.0"));
    }
    assert!(view.debug_bounds("argos-select-en-id").is_some());
    click(view, &app, "argos-group-en");
    assert!(view.debug_bounds("argos-select-en-id").is_none());
    click(view, &app, "argos-group-en");
    click(view, &app, "sort-argos-packs-1");
    assert_eq!(state.lock().table_sorts["argos-packs"], (1, true));
    app.update(view, |app, cx| {
        app.argos_search_input
            .update(cx, |i, cx| i.set_value("Indonesian", cx))
    });
    view.refresh().unwrap();
    assert!(view.debug_bounds("argos-select-en-id").is_some());
    assert!(view.debug_bounds("argos-select-ja-en").is_none());
    app.update(view, |app, cx| {
        app.argos_search_input
            .update(cx, |i, cx| i.set_value("", cx))
    });
    {
        let mut s = state.lock();
        let mut newer = s.argos_catalog.packs[1].clone();
        newer.to_name = "Zulu".into();
        newer.to_code = "zu".into();
        newer.argos_version = "1.11.0".into();
        newer.incompatible = true;
        s.argos_catalog.packs.push(newer);
        for i in 0..24 {
            let mut pack = s.argos_catalog.packs[1].clone();
            pack.to_name = format!("Test {i:02}");
            pack.to_code = format!("x{i}");
            s.argos_catalog.packs.push(pack);
        }
    }
    app.update(view, |_, cx| cx.notify());
    view.refresh().unwrap();
    assert!(view.debug_bounds("argos-select-en-x22").is_some());
    assert!(view.debug_bounds("argos-select-en-x23").is_none());
    click(view, &app, "argos-all");
    click(view, &app, "argos-download-selected");
    {
        let mut s = state.lock();
        let confirm = s.pending_confirm.take().unwrap();
        assert_eq!(confirm.title, "Download 26 Argos language packs?");
        assert!(s.runtime_cancels.is_empty());
    }
    click(view, &app, "argos-installed");
    assert!(view.debug_bounds("argos-select-en-id").is_none());
    click(view, &app, "argos-select-ja-en");
    click(view, &app, "argos-use-pair");
    assert_eq!(
        state.lock().profiles.active_translator_profile_id,
        "argos-local"
    );
    assert_eq!(state.lock().config.target_language, "en");
    let _ = std::fs::remove_dir_all(dir);
}

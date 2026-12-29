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
    click(view, &app, "nmt-select-onnx-opus-mt-en-id");
    app.update(view, |app, cx| {
        app.tl_prof_name_input
            .update(cx, |input, cx| input.set_value("Indonesian", cx))
    });
    click(view, &app, "nmt-profile-save");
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
    assert!(view.debug_bounds("argos-folder").is_some());
    let table = app.update(view, |app, _| app.argos_table.clone().unwrap());
    // Hide the responsive toolbar to give the header checkbox a fixed position.
    table.update(view, |dt, cx| {
        assert_eq!(dt.row_count(), 3);
        dt.show_toolbar = false;
        dt.page_size = 2;
        cx.notify();
    });
    let select_all = |view: &mut VisualTestContext| {
        let origin = scroll_to(view, &app, "argos-pack-table").origin;
        view.simulate_click(
            origin + gpui::point(gpui::px(19.), gpui::px(18.)),
            Default::default(),
        );
        view.refresh().unwrap();
    };
    select_all(view);
    assert_eq!(table.update(view, |dt, _| dt.selected_ids()).len(), 3);
    click(view, &app, "argos-download-selected");
    {
        let mut s = state.lock();
        let confirm = s.pending_confirm.take().unwrap();
        assert_eq!(confirm.title, "Download 2 Argos language packs?");
        assert!(s.runtime_cancels.is_empty());
    }
    click(view, &app, "argos-installed");
    table.update(view, |dt, _| {
        assert_eq!(dt.row_count(), 1);
        assert!(dt.selected_ids().is_empty());
    });
    // Collapse and reopen the source group, then check its sole destination.
    let click_table = |view: &mut VisualTestContext, x, y| {
        let origin = scroll_to(view, &app, "argos-pack-table").origin;
        view.simulate_click(
            origin + gpui::point(gpui::px(x), gpui::px(y)),
            Default::default(),
        );
        view.refresh().unwrap();
    };
    click_table(view, 70., 52.);
    click_table(view, 70., 52.);
    click_table(view, 19., 82.);
    assert_eq!(table.update(view, |dt, _| dt.selected_ids()), ["ja-en"]);
    click(view, &app, "argos-use-pair");
    assert_eq!(
        state.lock().profiles.active_translator_profile_id,
        "argos-local"
    );
    assert_eq!(state.lock().config.target_language, "en");
    let _ = std::fs::remove_dir_all(dir);
}

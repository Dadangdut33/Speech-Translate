//! Exercise the real profile picker without loading runtime libraries or using audio hardware.
use gpui::{TestAppContext, VisualTestContext};
use st_core::{AsrBackendTab, ProfileStore};
use st_models::sherpa::Provider;
use st_ui::{AppState, SpeechTranslateApp, state::SettingsSection};

#[gpui::test]
fn shared_runtime_selection_persists_and_requires_a_decoder(cx: &mut TestAppContext) {
    let dir = std::env::temp_dir().join(uuid::Uuid::new_v4().to_string());
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    let state = AppState::init_in_dir(rt.handle().clone(), Some(dir.clone()));
    let tab = AsrBackendTab::OnnxLocal;
    {
        let mut s = state.lock();
        s.config.animations.enabled = false;
        s.config.runtime_resolution_mode = st_core::RuntimeResolutionMode::AppOnly;
        s.profiles.add_asr_profile(
            serde_json::from_value(serde_json::json!({
                "id":"onnx-profile","name":"Speech test","backend":tab,
                "model_id":"onnx-parakeet-tdt-0.6b-v3-int8","runtime_pack_id":"sherpa-cpu"
            }))
            .unwrap(),
        );
        s.profiles.set_active_asr("onnx-profile").unwrap();
        s.settings_asr_tab = tab;
        s.settings_selected_asr_profile_id = "onnx-profile".into();
        for pack in &mut s.runtime_packs {
            pack.ready = pack.backend == "onnx";
        }
    }
    let (app, view) =
        cx.add_window_view(|_, cx| SpeechTranslateApp::new_headless(state.clone(), cx));
    app.update(view, |app, cx| {
        app.navigate_to_settings_section(SettingsSection::SpeechAsr, cx)
    });
    view.refresh().unwrap();

    for provider in [
        Provider::SharedCpu,
        #[cfg(all(any(windows, target_os = "linux"), target_arch = "x86_64"))]
        Provider::SharedGpu,
        Provider::Cpu,
    ] {
        let id = provider.pack().as_str();
        let index = state
            .lock()
            .asr_profile_runtime_options(tab)
            .iter()
            .position(|r| r.0 == id)
            .unwrap();
        let bounds = view.debug_bounds("asr-prof-runtime-cb").unwrap();
        app.update(view, |app, cx| {
            let scroll = &app.settings_scroll_handle;
            let y = scroll.offset().y + scroll.bounds().top() - bounds.top() + gpui::px(60.);
            scroll.set_offset(gpui::point(gpui::px(0.), y.min(gpui::px(0.))));
            cx.notify();
        });
        view.refresh().unwrap();
        let at = view.debug_bounds("asr-prof-runtime-cb").unwrap().center();
        view.simulate_mouse_down(at, gpui::MouseButton::Left, Default::default());
        view.run_until_parked();
        let window = state.lock().dropdown_popup_win.unwrap();
        let mut popup = VisualTestContext::from_window(window, view);
        popup.refresh().unwrap();
        let selectors = [
            "ddwin-opt-0",
            "ddwin-opt-1",
            "ddwin-opt-2",
            "ddwin-opt-3",
            "ddwin-opt-4",
            "ddwin-opt-5",
            "ddwin-opt-6",
        ];
        let opt = popup.debug_bounds(selectors[index]).unwrap().center();
        popup.simulate_click(opt, Default::default());
        view.run_until_parked();
        app.update(view, |_, cx| cx.notify());
        view.refresh().unwrap();
        let show_install = view.debug_bounds("asr-install-decoder").is_some();
        {
            let mut s = state.lock();
            let saved = ProfileStore::load_or_create(&s.paths.profiles_file());
            let profile = saved.active_asr().unwrap();
            assert_eq!(profile.runtime_pack_id, id);
            assert_eq!(Provider::selected(&profile.params), provider);
            assert_eq!(s.selected_runtime_cards["asr-rt:sherpa"], id);
            if provider == Provider::SharedCpu {
                assert!(!s.asr_profile_runtime_ready(profile));
                assert!(show_install);
                s.runtime_packs
                    .iter_mut()
                    .find(|p| p.id == "sherpa-cpu")
                    .unwrap()
                    .ready = true;
            }
            assert!(s.asr_profile_runtime_ready(profile));
        }
        app.update(view, |_, cx| cx.notify());
        view.refresh().unwrap();
        assert!(view.debug_bounds("asr-install-decoder").is_none());
    }
    let _ = std::fs::remove_dir_all(dir);
}

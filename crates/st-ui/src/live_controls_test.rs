use crate::{
    AppState, NavPage, SpeechTranslateApp, quick_control_window::QuickControlWindow,
    state::SettingsSection,
};
use gpui::VisualTestContext;
use st_core::AudioCaptureMode::{Microphone, SystemLoopback};

#[gpui::test]
fn capture_options_and_hotkey_recording(cx: &mut gpui::TestAppContext) {
    let path = std::env::temp_dir().join(format!("st-live-{}", uuid::Uuid::new_v4()));
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    let state = AppState::init_in_dir(rt.handle().clone(), Some(path.clone()));
    state.lock().config.animations.enabled = false;
    let (app, view) =
        cx.add_window_view(|_, cx| SpeechTranslateApp::new_headless(state.clone(), cx));
    app.update(view, |app, cx| {
        app.navigate_to_settings_section(SettingsSection::Hotkeys, cx)
    });
    view.refresh().unwrap();
    let record = view.debug_bounds("hk-rec-0").unwrap().center();
    view.simulate_click(record, Default::default());
    assert!(state.lock().recording_hotkey_id.is_some());
    view.simulate_keystrokes("ctrl-shift-2");
    {
        let s = state.lock();
        assert!(s.recording_hotkey_id.is_none());
        assert_eq!(s.config.shortcuts.entries[0].hotkey, "ctrl+shift+2");
        assert!(!s.config.shortcuts.entries[0].enabled);
    }
    view.refresh().unwrap();
    view.simulate_click(record, Default::default());
    assert!(state.lock().recording_hotkey_id.is_some());
    view.simulate_keystrokes("escape");
    assert!(state.lock().recording_hotkey_id.is_none());
    assert_eq!(
        state.lock().config.shortcuts.entries[0].hotkey,
        "ctrl+shift+2"
    );

    app.update(view, |app, cx| {
        app.navigate_to_settings_section(SettingsSection::AudioVad, cx)
    });
    view.refresh().unwrap();
    assert!(state.lock().config.merge_both_inputs);
    let pos = view.debug_bounds("merge-both").unwrap().center();
    view.simulate_click(pos, Default::default());
    assert!(!state.lock().config.merge_both_inputs);
    app.update(view, |app, cx| {
        app.navigate_to_page(NavPage::Transcribe, cx)
    });
    {
        let mut s = state.lock();
        s.partial(Some(Microphone), Some("one".into()), false);
        s.partial(Some(SystemLoopback), Some("two".into()), false);
        assert_eq!(
            s.live_partial_text.as_deref(),
            Some("Mic · one\nSpeaker · two")
        );
        s.partial(Some(Microphone), None, false);
        assert_eq!(s.live_partial_text.as_deref(), Some("Speaker · two"));
        assert_eq!(s.auto_pip_action(true), None);
        s.is_monitoring = true;
        assert_eq!(s.auto_pip_action(true), None);
        s.is_monitoring = false;
        s.is_recording = true;
        assert_eq!(s.auto_pip_action(true), Some(true));
    }
    view.update(|_, cx| QuickControlWindow::open(state.clone(), cx));
    view.run_until_parked();
    {
        let mut s = state.lock();
        s.is_recording = false;
        assert_eq!(s.auto_pip_action(true), Some(false));
        s.is_recording = true;
        assert_eq!(s.auto_pip_action(true), None);
        // A manually opened control stays open.
        assert_eq!(s.auto_pip_action(false), None);
        s.is_recording = false;
    }
    let handle = state.lock().quick_control_win.unwrap();
    let mut quick = VisualTestContext::from_window(handle, view);
    quick.refresh().unwrap();
    {
        let mut s = state.lock();
        s.audio_devices.clear();
        s.config.audio.preferred_mic_device = Some("Studio mic".into());
        s.config.audio.preferred_loopback_device = Some("Monitor".into());
    }
    for button in ["qc-dictate", "qc-input"] {
        let pos = quick.debug_bounds(button).unwrap().center();
        quick.simulate_click(pos, Default::default());
        quick.run_until_parked();
        let popup = state.lock().dropdown_popup_win.unwrap();
        let mut panel = VisualTestContext::from_window(popup, &quick);
        panel.refresh().unwrap();
        if button == "qc-dictate" {
            assert!(!state.lock().dictation.armed);
            let pos = panel.debug_bounds("dict-arm").unwrap().center();
            panel.simulate_click(pos, Default::default());
            assert!(state.lock().dictation.armed);
            panel.simulate_keystrokes("escape");
        } else {
            panel.simulate_keystrokes("down enter");
            let s = state.lock();
            assert_eq!(
                s.config.audio.preferred_mic_device.as_deref(),
                Some("Studio mic")
            );
            assert_eq!(s.config.audio.preferred_loopback_device, None);
        }
        quick.run_until_parked();
        assert!(state.lock().dropdown_popup_win.is_none());
    }
    let _ = std::fs::remove_dir_all(path);
}

#[test]
fn split_queue_keeps_finals_and_latest_prediction_for_each_input() {
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
    let chunk = |source, end_ms, is_partial| st_audio::CapturedSegment {
        input_source: Some(source),
        start_ms: 0,
        end_ms,
        pcm_16khz: vec![],
        is_partial,
    };
    tx.send(chunk(SystemLoopback, 2, true)).unwrap();
    tx.send(chunk(Microphone, 3, false)).unwrap();
    tx.send(chunk(SystemLoopback, 4, true)).unwrap();
    tx.send(chunk(Microphone, 5, false)).unwrap();
    let times: Vec<_> = crate::app_view::pending_speech(chunk(Microphone, 1, true), &mut rx)
        .map(|chunk| chunk.end_ms)
        .collect();
    assert_eq!(times, [3, 5, 4]);
}

#[tokio::test]
async fn rapid_stop_and_restart_serialize_audio_device_changes() {
    use std::sync::mpsc;
    use std::time::Duration;
    use tokio::sync::oneshot;
    let path = std::env::temp_dir().join(format!("st-transition-{}", uuid::Uuid::new_v4()));
    let state = AppState::init_in_dir(tokio::runtime::Handle::current(), Some(path.clone()));
    let (opened, started) = oneshot::channel();
    let (resume, blocked) = mpsc::channel();
    let (done, finished) = oneshot::channel();
    let (order, events) = mpsc::channel();
    let first = order.clone();
    let ui = std::thread::current().id();
    state.lock().change_audio_device(move |cancel| {
        assert_ne!(std::thread::current().id(), ui);
        opened.send(()).unwrap();
        blocked.recv_timeout(Duration::from_secs(5)).unwrap();
        assert!(cancel.is_cancelled());
        first.send("closed").unwrap();
    });
    started.await.unwrap();
    let stale = order.clone();
    state
        .lock()
        .change_audio_device(move |_| stale.send("stale").unwrap());
    state.lock().change_audio_device(move |cancel| {
        assert!(!cancel.is_cancelled());
        order.send("reopened").unwrap();
        done.send(()).unwrap();
    });
    assert!(events.try_recv().is_err());
    resume.send(()).unwrap();
    tokio::time::timeout(Duration::from_secs(5), finished)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        events.try_iter().collect::<Vec<_>>(),
        ["closed", "reopened"]
    );
    drop(state);
    let _ = std::fs::remove_dir_all(path);
}

#[gpui::test]
fn live_preview_controls_accept_custom_milliseconds(cx: &mut gpui::TestAppContext) {
    let path = std::env::temp_dir().join(format!("st-preview-settings-{}", uuid::Uuid::new_v4()));
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    let state = AppState::init_in_dir(rt.handle().clone(), Some(path.clone()));
    state.lock().config.animations.enabled = false;
    let (app, view) =
        cx.add_window_view(|_, cx| SpeechTranslateApp::new_headless(state.clone(), cx));
    app.update(view, |app, cx| {
        app.navigate_to_settings_section(SettingsSection::Transcription, cx)
    });
    view.refresh().unwrap();
    let input = view.debug_bounds("stream-interval-spin").unwrap().center();
    view.simulate_click(input, Default::default());
    view.simulate_keystrokes("ctrl-a 1 7 3 enter");
    view.run_until_parked();
    assert_eq!(state.lock().config.streaming_interval_ms, 173);
    view.refresh().unwrap();
    let toggle = view
        .debug_bounds("gen-translate-predictions")
        .unwrap()
        .center();
    view.simulate_click(toggle, Default::default());
    assert!(state.lock().config.translate_predictions);
    app.update(view, |app, cx| {
        app.navigate_to_settings_section(SettingsSection::Overlays, cx)
    });
    for id in ["open-subtitles-on-launch", "open-subtitles-on-capture"] {
        view.refresh().unwrap();
        let toggle = view.debug_bounds(id).unwrap().center();
        view.simulate_click(toggle, Default::default());
    }
    assert!(state.lock().config.open_subtitles_on_capture);
    assert!(state.lock().config.open_subtitles_on_launch);
    let _ = std::fs::remove_dir_all(path);
}

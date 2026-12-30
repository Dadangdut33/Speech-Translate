use super::delivery::Job;
use super::{
    AppState, Delivery, Duration, ExportFormat, Panel, Segment, SubtitleEditorWindow, Transcript,
    apply,
};
use crate::state::EditorState;
use gpui::TestAppContext;

#[test]
fn silent_transport_and_track_edits() {
    let mut ed = EditorState {
        duration_ms: 5000,
        ..Default::default()
    };
    ed.toggle_playback();
    let start = ed.clock.unwrap();
    ed.tick(start + Duration::from_millis(750));
    ed.toggle_playback();
    assert_eq!(ed.playhead_ms, 750);
    apply(&mut ed, "insert", None);
    apply(&mut ed, "later", Some(120));
    assert_eq!(ed.transcript.segments[0].start_ms, 870);
    ed.transcript.add_track("Dialogue".into(), vec![]);
    apply(&mut ed, "insert", None);
    apply(&mut ed, "duplicate", None);
    assert_eq!(ed.transcript.segments.len(), 2);
    ed.undo();
    assert_eq!(ed.transcript.segments.len(), 1);
    let mut loaded =
        Transcript::from_json_compat(&serde_json::to_string(&ed.transcript).unwrap()).unwrap();
    loaded.activate_track(0);
    assert_eq!(loaded.segments[0].start_ms, 870);
    assert_eq!(loaded.other_tracks[0].segments[0].start_ms, 750);
    ed.toggle_playback();
    ed.tick(ed.clock.unwrap() + Duration::from_secs(10));
    assert!(ed.clock.is_none());
    assert_eq!(ed.playhead_ms, ed.duration_ms);
}

#[gpui::test]
fn editor_panels_and_delivery(cx: &mut TestAppContext) {
    let dir = std::env::temp_dir().join(format!("st-panels-{}", uuid::Uuid::new_v4()));
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    let st = AppState::init_in_dir(rt.handle().clone(), Some(dir.clone()));
    let state = st.clone();
    let (_view, _vcx) =
        cx.add_window_view(|_, cx| crate::SpeechTranslateApp::new_headless(state, cx));
    cx.update(|app| SubtitleEditorWindow::open(st.clone(), app));
    cx.run_until_parked();
    cx.refresh().unwrap();
    let handle = st
        .lock()
        .editor_win
        .unwrap()
        .downcast::<SubtitleEditorWindow>()
        .unwrap();
    for theme in [st_core::ThemeMode::Dark, st_core::ThemeMode::Light] {
        {
            let mut s = st.lock();
            s.config.theme = theme;
            s.config.video_preview.caption_backdrop = true;
            let ed = &mut s.editor;
            ed.home = false;
            ed.transcript = Transcript::new("Untitled Subtitle Project", "auto");
            let mut sample = Segment::new(100, 200, "Sample");
            sample.translated_text = Some("Example".into());
            ed.transcript.track_name = "Dialogue".into();
            ed.transcript.segments.push(sample);
            ed.selected_index = Some(0);
            ed.streams = vec!["A1".into(), "A2".into()];
            ed.changed();
        }
        for panel in [
            Panel::Edit,
            Panel::Style,
            Panel::Tracks,
            Panel::Tools,
            Panel::Regroup,
            Panel::Deliver,
        ] {
            handle
                .update(cx, |a, _, cx| {
                    a.panel = panel;
                    cx.notify();
                })
                .unwrap();
            cx.refresh().unwrap();
        }
    }
    {
        let mut s = st.lock();
        let ed = &mut s.editor;
        let original = ed.transcript.clone();
        apply(ed, "clear-translation", None);
        assert!(ed.transcript.segments[0].translated_text.is_none());
        assert_eq!(ed.transcript.segments[0].text, "Sample");
        ed.undo();
        assert_eq!(ed.transcript, original);
    }
    let window = st.lock().editor_win.unwrap();
    handle
        .update(cx, |a, w, cx| {
            a.panel = Panel::Edit;
            w.focus(&a.focus, cx);
            cx.notify();
        })
        .unwrap();
    cx.refresh().unwrap();
    {
        let mut s = st.lock();
        s.editor.selected_index = Some(0);
        s.editor.playhead_ms = 800;
    }
    {
        use gpui::{MouseButton::Left, VisualTestContext};
        let mut view = VisualTestContext::from_window(window, cx);
        assert!(view.debug_bounds("editor-reprocess-btn").is_some());
        assert!(view.debug_bounds("editor-lock-text").is_some());
        assert!(view.debug_bounds("editor-lock-tl").is_some());
        let lock_t = view.debug_bounds("editor-lock-text").unwrap().center();
        view.simulate_click(lock_t, Default::default());
        assert!(st.lock().editor.transcript.segments[0].text_locked);
        let lock_tl = view.debug_bounds("editor-lock-tl").unwrap().center();
        view.simulate_click(lock_tl, Default::default());
        assert!(st.lock().editor.transcript.segments[0].translation_locked);
        // Unlock again so subsequent edits behave normally
        view.simulate_click(lock_t, Default::default());
        view.simulate_click(lock_tl, Default::default());
        assert!(!st.lock().editor.transcript.segments[0].text_locked);
        assert!(!st.lock().editor.transcript.segments[0].translation_locked);
        let pos = view.debug_bounds("video-settings").unwrap().center();
        view.simulate_click(pos, Default::default());
        view.refresh().unwrap();
        let slider = view.debug_bounds("preview-opacity").unwrap();
        let p = slider.center();
        view.simulate_mouse_down(p, Left, Default::default());
        view.simulate_mouse_up(p, Left, Default::default());
        assert!(!crate::fluent::end_slider_drag());
        assert!((35..65).contains(&st.lock().config.video_preview.dimming));
        view.simulate_keystrokes("escape");
        view.refresh().unwrap();
        assert!(view.debug_bounds("preview-opacity").is_none());
    }
    cx.simulate_keystrokes(window, "o");
    assert_eq!(st.lock().editor.transcript.segments[0].end_ms, 800);
    st.lock().editor.playhead_ms = 450;
    cx.simulate_keystrokes(window, "o");
    assert_eq!(st.lock().editor.transcript.segments[0].end_ms, 450);
    cx.simulate_keystrokes(window, "space");
    assert!(st.lock().editor.clock.is_some());
    cx.simulate_keystrokes(window, "space right");
    assert!(st.lock().editor.clock.is_none());
    assert!(st.lock().editor.playhead_ms >= 100);
    cx.simulate_keystrokes(window, "s");
    assert_eq!(st.lock().editor.playhead_ms, 0);
    // Drag across the rail, then outside it with the left button down. The root
    // move listener used to re-enter the editor entity and abort on Windows.
    {
        use gpui::{MouseButton::Left, VisualTestContext, px};
        let mut view = VisualTestContext::from_window(window, cx);
        let mut code = view.debug_bounds("duration-seconds").unwrap().center();
        let undo = st.lock().editor.undo_stack.len();
        view.simulate_mouse_down(code, Left, Default::default());
        code.x += px(4.);
        view.simulate_mouse_move(code, Left, Default::default());
        code.x += px(4.);
        view.simulate_mouse_move(code, Left, Default::default());
        view.simulate_mouse_up(code, Left, Default::default());
        assert_eq!(st.lock().editor.transcript.segments[0].duration_ms(), 2350);
        assert_eq!(st.lock().editor.undo_stack.len(), undo + 1);
        cx.simulate_keystrokes(window, "ctrl-z");
        assert_eq!(st.lock().editor.transcript.segments[0].duration_ms(), 350);
        let code = view.debug_bounds("duration-milliseconds").unwrap().center();
        view.simulate_mouse_down(code, Left, Default::default());
        view.simulate_mouse_up(code, Left, Default::default());
        view.simulate_keystrokes("1 3 7 9 enter");
        assert_eq!(st.lock().editor.transcript.segments[0].duration_ms(), 1379);
        cx.simulate_keystrokes(window, "ctrl-z");
        let slider = view.debug_bounds("timeline-zoom").unwrap();
        let mut pointer = slider.center();
        view.simulate_mouse_down(pointer, Left, Default::default());
        let start = st.lock().editor.timeline_zoom;
        pointer.x += px(15.);
        view.simulate_mouse_move(pointer, Left, Default::default());
        let middle = st.lock().editor.timeline_zoom;
        assert!(middle > start);
        pointer.x += px(20.);
        pointer.y += px(38.);
        view.simulate_mouse_move(pointer, Left, Default::default());
        view.simulate_mouse_up(pointer, Left, Default::default());
        assert!(st.lock().editor.timeline_zoom > middle);
    }
    cx.simulate_keystrokes(window, "ctrl-0");
    {
        use gpui::{MouseButton::Right, VisualTestContext};
        let mut view = VisualTestContext::from_window(window, cx);
        let lane = view.debug_bounds("lane-Translation").unwrap().center();
        view.simulate_mouse_down(lane, Right, Default::default());
        view.simulate_mouse_up(lane, Right, Default::default());
        cx.run_until_parked();
        cx.refresh().unwrap();
        assert!(st.lock().dropdown_popup_win.is_some());
        cx.update(|app| crate::dropdown_window::DropdownPopupWindow::close(&st, app));
    }
    let position = handle
        .update(cx, |a, _, _| a.timeline_scroll.bounds().center())
        .unwrap();
    window
        .update(cx, |_, w, cx| {
            use gpui::InputEvent;
            let event = gpui::ScrollEvent {
                position,
                modifiers: gpui::Modifiers {
                    control: true,
                    ..Default::default()
                },
                delta: gpui::ScrollDelta::Lines(gpui::point(0., 3.)),
                ..Default::default()
            };
            w.dispatch_event(event.to_platform_input(), cx);
        })
        .unwrap();
    cx.refresh().unwrap();
    assert_eq!(st.lock().editor.timeline_zoom, 1.2);
    cx.simulate_keystrokes(window, "ctrl-0");
    assert_eq!(st.lock().editor.timeline_zoom, 1.);
    st.lock().editor.playhead_ms = 300;
    cx.simulate_keystrokes(window, "ctrl-b");
    assert_eq!(st.lock().editor.transcript.segments[1].start_ms, 300);
    cx.simulate_keystrokes(window, "ctrl-m");
    assert_eq!(st.lock().editor.transcript.segments.len(), 1);
    cx.simulate_keystrokes(window, "ctrl-z");
    assert_eq!(st.lock().editor.transcript.segments.len(), 2);
    cx.simulate_keystrokes(window, "ctrl-y");
    assert_eq!(st.lock().editor.transcript.segments.len(), 1);
    handle
        .update(cx, |a, _, cx| {
            a.set_duration("1379", cx);
            assert_eq!(st.lock().editor.transcript.segments[0].end_ms, 1479);
            assert_eq!(
                a.snap_ms(301, 0, 2000, 300, &[Segment::new(301, 400, "Other")]),
                (300, Some(300))
            );
            let mut s = st.lock();
            let ed = &mut s.editor;
            ed.playhead_ms = 100;
            apply(ed, "insert", None);
            let seg = &ed.transcript.segments[ed.selected_index.unwrap()];
            assert_eq!((seg.start_ms, seg.text.as_str()), (100, "New cue"));
        })
        .unwrap();
    assert!(st.lock().editor.dirty());
    cx.simulate_keystrokes(window, "ctrl-s");
    handle
        .update(cx, |a, _, _| assert!(a.confirm.is_some()))
        .unwrap();
    cx.simulate_keystrokes(window, "escape");
    handle
        .update(cx, |a, _, _| assert!(a.confirm.is_none()))
        .unwrap();
    assert!(st.lock().editor.dirty());
    let exports = st.lock().paths.exports_dir.clone();
    let invalid_dir = dir.join("invalid");
    std::fs::write(&invalid_dir, b"file").unwrap();
    st.lock().paths.exports_dir = invalid_dir;
    for failed in [true, false] {
        if !failed {
            st.lock().paths.exports_dir = exports.clone();
        }
        cx.simulate_keystrokes(window, "ctrl-s");
        handle.update(cx, |a, w, cx| a.accept(w, cx)).unwrap();
        cx.run_until_parked();
        assert!(!st.lock().editor.saving);
        assert_eq!(st.lock().editor.dirty(), failed);
        assert_eq!(st.lock().active_editor_project_id.is_none(), failed);
    }
    let id = st.lock().active_editor_project_id.clone().unwrap();
    let before = st.lock().editor.transcript.clone();
    assert!(AppState::open_media_project_in_editor(
        st.clone(),
        id.clone()
    ));
    let deadline = std::time::Instant::now() + Duration::from_secs(4);
    while st.lock().editor.opening_project.is_some() {
        assert!(std::time::Instant::now() < deadline);
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(st.lock().active_editor_project_id.as_ref(), Some(&id));
    assert_eq!(st.lock().editor.transcript, before);
    let delivery = Delivery::default();
    delivery.queue.lock().jobs.push(Job {
        transcript: st.lock().editor.transcript.clone(),
        options: Default::default(),
        formats: vec![ExportFormat::Srt, ExportFormat::Json],
        burn_in: None,
        video_path: None,
        audio_index: 0,
        duration_ms: 0,
        dir: dir.clone(),
        output_dir: None,
        status: "Queued".into(),
        progress: 0,
        video_progress: 0.0,
    });
    delivery.start();
    for _ in 0..200 {
        if !delivery.queue.lock().running {
            break;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    let out_dir = {
        let q = delivery.queue.lock();
        assert_eq!(q.jobs[0].progress, 2);
        q.jobs[0]
            .output_dir
            .clone()
            .expect("folderized export directory recorded on job")
    };
    assert_eq!(out_dir.parent(), Some(dir.as_path()));
    assert!(st_core::is_export_run_folder_name(
        out_dir.file_name().unwrap().to_str().unwrap()
    ));
    assert!(
        out_dir
            .join("Untitled Subtitle Project - Dialogue.srt")
            .is_file()
    );
    assert!(
        out_dir
            .join("Untitled Subtitle Project - Dialogue.json")
            .is_file()
    );
    st.lock().db.take();
    let _ = std::fs::remove_dir_all(dir);
}

#[gpui::test]
fn preview_tracks_are_separate_and_deliver_burn_in_toggles(cx: &mut TestAppContext) {
    use gpui::VisualTestContext;
    use st_core::PreviewCaptionSource;

    let dir = std::env::temp_dir().join(format!("st-preview-tracks-{}", uuid::Uuid::new_v4()));
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    let st = AppState::init_in_dir(rt.handle().clone(), Some(dir.clone()));
    let (_view, _vcx) =
        cx.add_window_view(|_, cx| crate::SpeechTranslateApp::new_headless(st.clone(), cx));
    cx.update(|app| SubtitleEditorWindow::open(st.clone(), app));
    cx.run_until_parked();

    let handle = st
        .lock()
        .editor_win
        .unwrap()
        .downcast::<SubtitleEditorWindow>()
        .unwrap();
    {
        let mut s = st.lock();
        s.config.video_preview.caption_source = PreviewCaptionSource::Both;
        s.config.video_preview.show_other_tracks = true;
        s.config.video_preview.hide_captions = false;
        let ed = &mut s.editor;
        ed.home = false;
        ed.transcript = Transcript::new("MultiTrack Demo", "en");
        let mut main_cue = Segment::new(0, 3000, "Original line");
        main_cue.translated_text = Some("Translated line".into());
        ed.transcript.segments.push(main_cue);
        ed.transcript.add_track(
            "Commentary".into(),
            vec![Segment::new(0, 3000, "Director note")],
        );
        ed.transcript.activate_track(0);
        ed.selected_index = Some(0);
        ed.playhead_ms = 500;
        ed.changed();
    }

    let window = st.lock().editor_win.unwrap();
    let mut view = VisualTestContext::from_window(window, cx);
    handle.update(&mut view, |_, _, cx| cx.notify()).unwrap();
    view.refresh().unwrap();

    // Both + Other tracks: 3 distinct non-merged preview track layers (Original, Translation, Commentary)
    let b0 = view
        .debug_bounds("preview-track-layer-0")
        .expect("Original layer");
    let b1 = view
        .debug_bounds("preview-track-layer-1")
        .expect("Translation layer");
    let b2 = view
        .debug_bounds("preview-track-layer-2")
        .expect("Commentary layer");
    assert!(view.debug_bounds("preview-track-layer-3").is_none());
    // Layers must stack vertically without overlapping each other!
    assert!(b0.bottom() <= b1.top());
    assert!(b1.bottom() <= b2.top());

    // Switch to Subtitle only: Original + Commentary (2 layers, no Translation)
    let sub_btn = view.debug_bounds("preview-src-sub").unwrap().center();
    view.simulate_click(sub_btn, Default::default());
    view.refresh().unwrap();
    assert_eq!(
        st.lock().config.video_preview.caption_source,
        PreviewCaptionSource::SubtitleOnly
    );
    assert!(view.debug_bounds("preview-track-layer-0").is_some());
    assert!(view.debug_bounds("preview-track-layer-1").is_some());
    assert!(view.debug_bounds("preview-track-layer-2").is_none());

    // Hide other tracks: only Original remains (1 layer)
    let other_btn = view.debug_bounds("preview-other-tracks").unwrap().center();
    view.simulate_click(other_btn, Default::default());
    view.refresh().unwrap();
    assert!(!st.lock().config.video_preview.show_other_tracks);
    assert!(view.debug_bounds("preview-track-layer-0").is_some());
    assert!(view.debug_bounds("preview-track-layer-1").is_none());

    // Switch to Translation only: Translation renders in its own layer (1 layer)
    let tl_btn = view.debug_bounds("preview-src-tl").unwrap().center();
    view.simulate_click(tl_btn, Default::default());
    view.refresh().unwrap();
    assert_eq!(
        st.lock().config.video_preview.caption_source,
        PreviewCaptionSource::TranslationOnly
    );
    assert!(view.debug_bounds("preview-track-layer-0").is_some());
    assert!(view.debug_bounds("preview-track-layer-1").is_none());

    // Deliver page has dedicated burn-in video section that toggles cleanly
    handle
        .update(&mut view, |a, _, cx| {
            a.panel = Panel::Deliver;
            cx.notify();
        })
        .unwrap();
    view.refresh().unwrap();
    assert!(view.debug_bounds("deliver-burn-in-card").is_some());
    let toggle = view
        .debug_bounds("deliver-burn-in-toggle")
        .unwrap()
        .center();
    view.simulate_click(toggle, Default::default());
    view.refresh().unwrap();

    st.lock().db.take();
    let _ = std::fs::remove_dir_all(dir);
}

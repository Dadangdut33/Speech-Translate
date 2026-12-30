use super::hub::export_saved;
use super::queue::profiles;
use super::review::add_tags;
use super::{AppState, BatchOptions, ExportFormat, import_file};

#[test]
fn tags_preserve_phrases_and_ignore_duplicates() {
    let mut tags = vec!["News".to_string()];
    add_tags(&mut tags, "news, #Morning  show; interview，INTERVIEW, ,");
    assert_eq!(tags, ["News", "Morning show", "interview"]);
}

#[test]
fn queued_import_stays_out_of_hub_and_keeps_its_options() {
    let dir = std::env::temp_dir().join(format!("st-review-{}", uuid::Uuid::new_v4()));
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    let st = AppState::init_in_dir(rt.handle().clone(), Some(dir.clone()));
    let path = dir.join("sample.mkv");
    std::fs::write(&path, b"reference only").unwrap();
    let options = BatchOptions {
        asr_profile: "model-a".into(),
        translator_profile: "web:google".into(),
        max_words_per_line: 2,
        language: "id".into(),
        target: "ja".into(),
        output: Some(dir.join("captions")),
        translate: true,
        formats: vec![ExportFormat::Vtt],
        ..Default::default()
    };
    import_file(
        &st,
        path.clone(),
        None,
        "Custom title".into(),
        vec!["demo".into()],
        true,
        true,
        options,
    )
    .unwrap();
    {
        let s = st.lock();
        let item = &s.batch_queue[0];
        assert!(s.media_projects.is_empty());
        assert!(item.project_id.is_none());
        assert_eq!(item.options.formats, vec![ExportFormat::Vtt]);
        assert!(item.options.translate);
        assert_eq!(item.options.asr_profile, "model-a");
        assert_eq!(item.options.translator_profile, "web:google");
        assert_eq!(item.options.max_words_per_line, 2);
        assert_eq!(s.media_hub_tab, super::MediaHubTab::BatchProcess);
        assert_eq!(item.options.target, "ja");
        assert_eq!(item.options.output, Some(dir.join("captions")));
        assert_eq!(item.tags, ["demo"]);
        assert_eq!(item.title, "Custom title");
        assert!(item.copy);
        assert_eq!(std::path::Path::new(&item.path), path);
        assert!(
            s.db.as_ref()
                .unwrap()
                .list_media_projects()
                .unwrap()
                .is_empty()
        );
    }
    // Resolve each job against its own profile, even when the Live selection differs.
    {
        let s = st.lock();
        let base = s
            .profiles
            .active_asr()
            .cloned()
            .unwrap_or_else(|| st_core::AsrEngineProfile {
                id: "model-base".into(),
                name: "Test Model".into(),
                backend: st_core::AsrBackendTab::WhisperCpp,
                model_id: st_core::AsrBackendTab::WhisperCpp.default_model().into(),
                base_url: String::new(),
                api_key: String::new(),
                remote_model: String::new(),
                params: st_core::ModelInferenceParams::default(),
                enable_vad: true,
                helpers: Default::default(),
                enable_forced_alignment: false,
                enable_diarization: false,
                diarization: st_core::DiarizationConfig::default(),
                preprocessing: st_core::VoicePreprocessingConfig::default(),
                hallucination_pack_ids: vec!["base-filter".into()],
                verified: false,
                runtime_pack_id: "whisper-cpu".into(),
            });
        let mut other = base.clone();
        other.id = "model-a".into();
        let ready = [base, other];
        let mut opts = s.batch_queue[0].options.clone();
        let (model, translator) = profiles(&s, &ready, &opts).unwrap();
        assert_eq!(model.id, "model-a");
        assert_eq!(translator.id, "web:google");
        opts.translator_profile = "deleted".into();
        assert!(profiles(&s, &ready, &opts).is_err());
        opts.translate = false;
        assert!(profiles(&s, &ready, &opts).is_ok());
        opts.asr_profile = "deleted".into();
        assert!(profiles(&s, &ready, &opts).is_err());
    }
    // A completed job is persisted with its settings. Re-export only needs the saved cues.
    let mut transcript = st_core::Transcript::new("Custom title", "id");
    transcript.target_language = Some("en".into());
    let mut cue = st_core::Segment::new(0, 960, "satu dua tiga");
    cue.translated_text = Some("one two three".into());
    transcript.segments.push(cue);
    transcript.record_batch_run(st_core::BatchRun {
        accelerator: "CUDA".into(),
        align: true,
        asr_profile: "model-a".into(),
        translator_profile: Some("web:google".into()),
        max_words_per_line: 2,
        formats: vec![ExportFormat::Vtt],
        ..Default::default()
    });
    let project = {
        let mut s = st.lock();
        s.save_batch_result(
            None,
            None,
            None,
            vec!["demo".into()],
            "Custom title".into(),
            Some(path.display().to_string()),
            vec![],
            &transcript,
            960,
            false,
            "Model A".into(),
            Some("Google".into()),
        )
        .unwrap();
        s.db.as_ref()
            .unwrap()
            .list_media_projects()
            .unwrap()
            .pop()
            .unwrap()
    };
    assert_eq!(project.tags, ["demo"]);
    let facts = super::project_facts(&project);
    for expected in [
        "ASR · Model A",
        "ID → EN · Google",
        "Word timing",
        "2 words/line",
        "CUDA",
    ] {
        assert!(facts.iter().any(|(_, v)| v.contains(expected)), "{facts:?}");
    }
    let run = project.batch_run.as_ref().unwrap();
    assert_eq!(run.asr_profile, "model-a");
    assert!(!run.finished_at.is_empty());
    std::fs::remove_file(&path).unwrap();
    let options = BatchOptions {
        formats: vec![ExportFormat::Srt],
        max_words_per_line: 2,
        ..Default::default()
    };
    let out = dir.join("new output");
    let (run_dir, files) = export_saved(&project, &options, &out).unwrap();
    assert_eq!(run_dir.parent(), Some(out.as_path()));
    let folder_name = run_dir.file_name().unwrap().to_str().unwrap();
    assert!(
        folder_name.starts_with("Custom_title_") && st_core::is_export_run_folder_name(folder_name),
        "expected folderized export directory, got {folder_name}"
    );
    assert_eq!(
        st_core::export_base_dir_for_file(std::path::Path::new(&files[0])).as_deref(),
        Some(out.as_path())
    );
    let text = std::fs::read_to_string(&files[0])
        .unwrap()
        .replace("\r\n", "\n");
    assert!(text.contains("satu dua\ntiga"));
    assert!(text.contains("one two\nthree"));
    let (next_dir, next) = export_saved(&project, &options, &out).unwrap();
    assert_ne!(next_dir, run_dir);
    assert_ne!(next, files);
    let raw = std::fs::read_to_string(project.subtitle_json_path.unwrap()).unwrap();
    assert!(raw.contains("satu dua tiga"));
    assert_eq!(st.lock().media_projects.len(), 1);
    drop(st);
    let _ = std::fs::remove_dir_all(dir);
}

#[gpui::test]
fn review_modal_word_limit_slider_drags_smoothly(cx: &mut gpui::TestAppContext) {
    use gpui::{MouseButton::Left, px};

    let dir = std::env::temp_dir().join(format!("st-slider-drag-{}", uuid::Uuid::new_v4()));
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    let st = AppState::init_in_dir(rt.handle().clone(), Some(dir.clone()));
    let (view, vcx) =
        cx.add_window_view(|_, cx| crate::SpeechTranslateApp::new_headless(st.clone(), cx));

    view.update(vcx, |app, cx| {
        {
            let mut s = app.state.lock();
            s.media_hub_tab = super::MediaHubTab::BatchProcess;
            s.imports.push_back((dir.join("clip.mp4"), true));
        }
        app.navigate_to_page(crate::NavPage::BatchFiles, cx);
    });
    vcx.refresh().unwrap();

    let slider = vcx
        .debug_bounds("slider-job-wrap")
        .expect("word limit slider in review modal");
    let mut ptr = gpui::point(slider.origin.x + px(14.0), slider.center().y);
    vcx.simulate_mouse_down(ptr, Left, Default::default());
    vcx.refresh().unwrap();
    let start_words = view.read_with(vcx, |app, _| {
        app.review.as_ref().unwrap().options.max_words_per_line
    });

    ptr.x = slider.origin.x + slider.size.width * 0.85;
    vcx.simulate_mouse_move(ptr, Left, Default::default());
    vcx.run_until_parked();
    vcx.refresh().unwrap();
    let moved_words = view.read_with(vcx, |app, _| {
        app.review.as_ref().unwrap().options.max_words_per_line
    });

    vcx.simulate_mouse_up(ptr, Left, Default::default());
    assert!(!crate::fluent::end_slider_drag());
    assert!(
        moved_words > start_words,
        "expected slider drag to increase max_words_per_line: {start_words} -> {moved_words}"
    );

    // Enabling Identify speakers reveals the diarization method toggle and parameter controls.
    view.update(vcx, |app, cx| {
        app.review.as_mut().unwrap().options.diarize = true;
        cx.notify();
    });
    vcx.refresh().unwrap();
    assert!(
        vcx.debug_bounds("review-diar-method-toggle").is_some(),
        "diarization method toggle must appear when Identify speakers is checked"
    );
    assert!(
        vcx.debug_bounds("review-diar-params").is_some(),
        "diarization params row (max speakers, sensitivity, export labels) must appear"
    );
    assert!(vcx.debug_bounds("review-diar-max-spin").is_some());
    assert!(vcx.debug_bounds("review-diar-sens-spin").is_some());

    // Changing the per-job spinboxes updates BatchOptions directly without touching Settings.
    view.update(vcx, |app, cx| {
        let rv = app.review.as_ref().unwrap();
        rv.diar_max_spin.update(cx, |sp, cx| {
            sp.set_value(4.0, cx);
            cx.emit(crate::fluent::SpinBoxEvent::Submitted(4.0));
        });
        rv.diar_sens_spin.update(cx, |sp, cx| {
            sp.set_value(0.75, cx);
            cx.emit(crate::fluent::SpinBoxEvent::Submitted(0.75));
        });
    });
    vcx.run_until_parked();
    view.read_with(vcx, |app, _| {
        let d = &app.review.as_ref().unwrap().options.diarization;
        assert_eq!(d.max_speakers, 4);
        assert!((d.similarity_threshold - 0.75).abs() < 1e-4);
    });

    st.lock().db.take();
    let _ = std::fs::remove_dir_all(dir);
}

use super::*;
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::net::{TcpListener, TcpStream};
use tokio::time::timeout;

async fn request(listener: &TcpListener) -> TcpStream {
    let mut reader = BufReader::new(listener.accept().await.unwrap().0);
    let mut length = 0;
    let mut line = String::new();
    loop {
        line.clear();
        assert!(reader.read_line(&mut line).await.unwrap() > 0);
        if line.trim().is_empty() {
            break;
        }
        if let Some(n) = line.to_ascii_lowercase().strip_prefix("content-length:") {
            length = n.trim().parse().unwrap();
        }
    }
    reader.read_exact(&mut vec![0; length]).await.unwrap();
    reader.into_inner()
}

async fn reply(mut socket: TcpStream, body: &str) {
    let response = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    socket.write_all(response.as_bytes()).await.unwrap();
}

async fn local_capture() -> (
    std::path::PathBuf,
    Arc<Mutex<AppState>>,
    TcpListener,
    TcpListener,
) {
    let dir = std::env::temp_dir().join(format!("st-live-output-{}", uuid::Uuid::new_v4()));
    let state = AppState::init_in_dir(tokio::runtime::Handle::current(), Some(dir.clone()));
    let asr = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let tl = TcpListener::bind("127.0.0.1:0").await.unwrap();
    {
        let mut s = state.lock();
        s.is_recording = true;
        s.config.enable_translate = true;
        s.config.enable_hallucination_filter = false;
        s.config.source_language = "en".into();
        s.config.target_language = "fr".into();
        s.config.s2s.enabled = false;
        s.active_history_session_id = Some("live-test".into());
        s.profiles.add_asr_profile(
            serde_json::from_value(serde_json::json!({
                "id":"test-asr","name":"Loopback","backend":st_core::AsrBackendTab::CloudOpenAi,
                "model_id":"cloud-custom-openai","remote_model":"fixture","verified":true,
                "base_url":format!("http://{}",asr.local_addr().unwrap())
            }))
            .unwrap(),
        );
        s.profiles.set_active_asr("test-asr").unwrap();
        s.profiles.add_translator_profile(serde_json::from_value(serde_json::json!({
            "id":"test-tl","name":"Loopback","tab":TranslatorTab::LibreTranslate,
            "kind":TranslatorKind::LibreTranslate,"base_url":format!("http://{}",tl.local_addr().unwrap())
        })).unwrap());
        s.profiles.set_active_translator("test-tl").unwrap();
    }
    (dir, state, asr, tl)
}

#[tokio::test]
async fn a_blocked_translation_does_not_delay_next_source_or_duplicate_history() {
    let (dir, state, asr, tl) = local_capture().await;
    let server = tokio::spawn(async move {
        for text in ["one", "two", "three"] {
            reply(request(&asr).await, &format!(r#"{{"text":"{text}"}}"#)).await;
        }
    });
    let token = CancellationToken::new();
    let outputs = super::super::live_outputs::LiveOutputs::new(&token);
    let mut helpers = st_asr::helpers::SpeechHelpers::default();
    let mut diarizer = OnlineSpeakerClusterer::new(0.7, 2);
    let chunk = |start| st_audio::CapturedSegment {
        input_source: Some(st_core::AudioCaptureMode::Microphone),
        start_ms: start,
        end_ms: start + 100,
        pcm_16khz: vec![0.; 1600],
        is_partial: false,
    };
    timeout(Duration::from_secs(8), async {
        // Hold the first response until a second, earlier-timestamped source is visible.
        process_live_segment(
            &state,
            &mut diarizer,
            chunk(200),
            &token,
            &mut helpers,
            false,
            &outputs,
        )
        .await;
        let first = request(&tl).await;
        assert!(state.lock().live_translating);
        process_live_segment(
            &state,
            &mut diarizer,
            chunk(100),
            &token,
            &mut helpers,
            false,
            &outputs,
        )
        .await;
        {
            let s = state.lock();
            assert_eq!(s.live_transcript.segments[0].text, "two");
            assert_eq!(s.live_transcript.segments[1].text, "one");
            assert_eq!(s.history.len(), 2);
            assert_eq!(s.live_queue_depth, 0);
            assert!(s.history.iter().all(|r| r.result.is_empty()));
        }
        reply(first, r#"{"translatedText":"un"}"#).await;
        let second = request(&tl).await;
        {
            let s = state.lock();
            assert_eq!(
                s.live_transcript.segments[1].translated_text.as_deref(),
                Some("un")
            );
            assert_eq!(s.history.len(), 2);
            let stored = s.db.as_ref().unwrap().list_history(10).unwrap();
            assert_eq!(stored.len(), 2);
            assert_eq!(
                stored.iter().find(|r| r.query == "one").unwrap().result,
                "un"
            );
        }
        state.lock().clear_live_subtitles();
        reply(second, r#"{"translatedText":"deux"}"#).await;
        process_live_segment(
            &state,
            &mut diarizer,
            chunk(300),
            &token,
            &mut helpers,
            false,
            &outputs,
        )
        .await;
        let third = request(&tl).await;
        assert_eq!(state.lock().live_transcript.segments.len(), 1);
        token.cancel();
        outputs.translations.closed_for_test().await;
        drop(third);
        assert_eq!(
            state.lock().live_transcript.segments[0].translated_text,
            None
        );
    })
    .await
    .expect("source recognition blocked on a translation");
    server.await.unwrap();
    drop(state);
    let _ = std::fs::remove_dir_all(dir);
}

#[tokio::test]
async fn final_transcription_cancels_blocked_preview_and_translates_immediately() {
    let (dir, state, asr, tl) = local_capture().await;
    let server = tokio::spawn(async move {
        for text in ["one", "one", "one", "one two", "one two three"] {
            reply(request(&asr).await, &format!(r#"{{"text":"{text}"}}"#)).await;
        }
    });
    let cancel = CancellationToken::new();
    let outputs = super::super::live_outputs::LiveOutputs::new(&cancel);
    let chunk = |is_partial| st_audio::CapturedSegment {
        input_source: None,
        start_ms: 0,
        end_ms: 500,
        pcm_16khz: vec![0.; 8000],
        is_partial,
    };
    timeout(Duration::from_secs(8), async {
        process_live_partial(&state, chunk(true), &cancel).await;
        assert_eq!(state.lock().live_partial_text.as_deref(), Some("one"));
        assert!(
            timeout(Duration::from_millis(160), tl.accept())
                .await
                .is_err()
        );
        state.lock().config.translate_predictions = true;
        process_live_partial(&state, chunk(true), &cancel).await;
        reply(request(&tl).await, r#"{"translatedText":"un"}"#).await;
        while state.lock().live_partial_translated.as_deref() != Some("un") {
            tokio::task::yield_now().await;
        }
        process_live_partial(&state, chunk(true), &cancel).await;
        assert!(
            timeout(Duration::from_millis(160), tl.accept())
                .await
                .is_err(),
            "unchanged preview issued a duplicate request"
        );
        process_live_partial(&state, chunk(true), &cancel).await;
        let mut blocked = request(&tl).await;
        assert!(state.lock().history.is_empty());
        process_live_segment(
            &state,
            &mut OnlineSpeakerClusterer::new(0.7, 2),
            chunk(false),
            &cancel,
            &mut st_asr::helpers::SpeechHelpers::default(),
            false,
            &outputs,
        )
        .await;
        let final_request = request(&tl).await;
        {
            let s = state.lock();
            let seg = &s.live_transcript.segments[0];
            assert!(seg.translated_text.is_none());
            assert_eq!(s.pending_previews[0], Some((seg.id, "un".to_owned())));
        }
        assert!(matches!(blocked.read(&mut [0; 1]).await, Ok(0) | Err(_)));
        reply(final_request, r#"{"translatedText":"un deux trois"}"#).await;
        while state.lock().history[0].result.is_empty() {
            tokio::task::yield_now().await;
        }
        let s = state.lock();
        assert_eq!(s.history.len(), 1);
        assert_eq!(s.history[0].result, "un deux trois");
        assert!(s.pending_previews[0].is_none());
        assert!(!s.live_translating);
        assert_eq!(s.live_transcript.segments.len(), 1);
        assert!(s.live_partial_text.is_none() && s.live_partial_translated.is_none());
    })
    .await
    .expect("final translation waited for a prediction");
    cancel.cancel();
    server.await.unwrap();
    drop(state);
    let _ = std::fs::remove_dir_all(dir);
}

#[tokio::test]
async fn microphone_and_speaker_predictions_are_independent_and_clearable() {
    use st_core::AudioCaptureMode::{Microphone, SystemLoopback};
    let (dir, state, _asr, tl) = local_capture().await;
    let cancel = CancellationToken::new();
    let preview = |input, text: &str| {
        state
            .lock()
            .predict_translation(Arc::downgrade(&state), Some(input), text.into(), &cancel);
    };
    state.lock().config.translate_predictions = true;
    timeout(Duration::from_secs(5), async {
        preview(Microphone, "first");
        let mut mic = request(&tl).await;
        preview(SystemLoopback, "second");
        reply(request(&tl).await, r#"{"translatedText":"deux"}"#).await;
        while state.lock().live_partial_translated.is_none() {
            tokio::task::yield_now().await;
        }
        state.lock().partial(Some(Microphone), None, false);
        assert!(matches!(mic.read(&mut [0; 1]).await, Ok(0) | Err(_)));
        assert_eq!(
            state.lock().live_partial_translated.as_deref(),
            Some("Speaker · deux")
        );
        preview(SystemLoopback, "second updated");
        let mut pending = request(&tl).await;
        state.lock().clear_live_subtitles();
        assert!(matches!(pending.read(&mut [0; 1]).await, Ok(0) | Err(_)));
        assert!(state.lock().live_partial_translated.is_none());
    })
    .await
    .unwrap();
    cancel.cancel();
    drop(state);
    let _ = std::fs::remove_dir_all(dir);
}

#[tokio::test]
async fn local_warmup_follows_capture_mode_and_active_profile() {
    use super::super::translation_warmup::Plan;
    let (dir, state, _, _) = local_capture().await;
    {
        let mut s = state.lock();
        assert!(Plan::new(&s).is_none());
        for id in ["argos-local", "nmt-nllb-600m"] {
            s.profiles.set_active_translator(id).unwrap();
            assert!(Plan::new(&s).is_some());
            s.config.enable_translate = false;
            assert!(Plan::new(&s).is_none());
            s.config.enable_translate = true;
            s.config.warm_local_translation = false;
            assert!(Plan::new(&s).is_none());
            s.config.warm_local_translation = true;
        }
    }
    drop(state);
    let _ = std::fs::remove_dir_all(dir);
}

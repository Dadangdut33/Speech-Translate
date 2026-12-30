use super::*;

pub(super) fn handle_ipc_command(state: &Arc<Mutex<AppState>>, cmd: IpcCommand) -> IpcResponse {
    match cmd {
        IpcCommand::Ping => IpcResponse::ok("pong", None),
        IpcCommand::Status => {
            let s = state.lock();
            let asr = s.profiles.active_asr();
            let tl_id = s.profiles.active_translator_profile_id.clone();
            let tl_disp = s.active_translator_display();
            let data = serde_json::json!({
                "is_recording": s.is_recording,
                "active_asr_profile": asr.map(|a| a.id.as_str()).unwrap_or(""),
                "asr_label": asr.map(|a| a.dropdown_label()).unwrap_or_else(|| "No ASR profile".into()),
                "asr_model": asr.map(|a| a.model_id.as_str()).unwrap_or(""),
                "active_translator_profile": tl_id,
                "translator_label": tl_disp,
                "source_language": s.config.source_language,
                "target_language": s.config.target_language,
                "enable_translate": s.config.enable_translate,
                "segments": s.live_transcript.segments.len(),
                "hardware": s.telemetry_snapshot.status_pill_text(),
                "app_ram_mb": s.perf_snapshot.app_ram_mb,
                "workers_count": s.perf_snapshot.workers.len(),
            });
            IpcResponse::ok("status", Some(data))
        }
        IpcCommand::ShowMainWindow => {
            let _ = state.lock().ui_tx.send(UiEvent::ShowMainWindow);
            IpcResponse::ok("Showing main window", None)
        }
        IpcCommand::SubtitleClear => {
            state.lock().clear_live_subtitles();
            IpcResponse::ok("Subtitles cleared", None)
        }
        IpcCommand::ProfileList => {
            let s = state.lock();
            let asr_list: Vec<_> = s
                .profiles
                .asr_profiles
                .iter()
                .map(|p| {
                    serde_json::json!({
                        "type": "asr",
                        "id": p.id,
                        "name": p.dropdown_label(),
                        "active": p.id == s.profiles.active_asr_profile_id
                    })
                })
                .collect();
            let tl_list: Vec<_> = s
                .profiles
                .translator_profiles
                .iter()
                .map(|p| {
                    serde_json::json!({
                        "type": "translator",
                        "id": p.id,
                        "name": p.dropdown_label(),
                        "active": p.id == s.profiles.active_translator_profile_id
                    })
                })
                .collect();
            IpcResponse::ok(
                "profiles",
                Some(serde_json::json!({
                    "asr_profiles": asr_list,
                    "translator_profiles": tl_list
                })),
            )
        }
        IpcCommand::ProfileUse { profile_id } => {
            let mut s = state.lock();
            if let Ok(p) = s.profiles.set_active_asr(&profile_id) {
                let label = p.dropdown_label();
                s.ensure_source_language();
                s.save_all();
                s.notify_ui();
                return IpcResponse::ok(format!("Switched ASR profile to '{label}'"), None);
            }
            if let Ok(p) = s.profiles.set_active_translator(&profile_id) {
                let label = p.dropdown_label();
                s.apply_active_nmt_pair();
                s.save_all();
                s.notify_ui();
                return IpcResponse::ok(format!("Switched Translator profile to '{label}'"), None);
            }
            IpcResponse::err(format!("Profile '{profile_id}' not found"))
        }
        IpcCommand::OpenFiles { paths } => {
            let total = paths.len();
            let state = state.clone();
            std::thread::spawn(move || {
                let review = pages::batch::enqueue_linked(&state, paths);
                let s = state.lock();
                if review > 0 {
                    let _ = s.ui_tx.send(UiEvent::ShowMainWindow);
                }
                s.notify_ui();
            });
            IpcResponse::ok(format!("Checking {total} file(s) before queueing"), None)
        }
        IpcCommand::RecordStart => {
            let _ = state.lock().ui_tx.send(UiEvent::RecordStart);
            IpcResponse::ok("Recording start requested", None)
        }
        IpcCommand::RecordStop => {
            let _ = state.lock().ui_tx.send(UiEvent::RecordStop);
            IpcResponse::ok("Recording stop requested", None)
        }
        IpcCommand::RecordToggle => {
            let _ = state.lock().ui_tx.send(UiEvent::RecordToggle);
            IpcResponse::ok("Recording toggle requested", None)
        }
        IpcCommand::OverlayToggle => {
            let _ = state.lock().ui_tx.send(UiEvent::ToggleOverlay);
            IpcResponse::ok("Overlay toggle requested", None)
        }
    }
}

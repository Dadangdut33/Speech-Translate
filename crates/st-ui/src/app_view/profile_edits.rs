//! Apply edits to the selected record immediately. Only the disk write is
//! debounced, so switching profiles never redirects a pending edit.
use super::*;
use crate::text_input::TextInputEvent;

#[derive(Clone, Copy)]
enum Field {
    AsrName,
    AsrUrl,
    AsrKey,
    AsrModel,
    Arguments,
    TranslatorName,
    TranslatorUrl,
    TranslatorKey,
    TranslatorModel,
    Prompt,
    TtsName,
    TtsUrl,
    TtsKey,
}

impl SpeechTranslateApp {
    pub(super) fn watch_profile_edits(&self, cx: &mut Context<Self>) {
        use Field::*;
        for (input, field) in [
            (&self.asr_prof_name_input, AsrName),
            (&self.asr_prof_url_input, AsrUrl),
            (&self.asr_prof_key_input, AsrKey),
            (&self.asr_prof_remote_model_input, AsrModel),
            (&self.asr_prof_args_input, Arguments),
            (&self.tl_prof_name_input, TranslatorName),
            (&self.tl_prof_url_input, TranslatorUrl),
            (&self.tl_prof_key_input, TranslatorKey),
            (&self.tl_prof_model_input, TranslatorModel),
            (&self.tl_prof_prompt_input, Prompt),
            (&self.tts_prof_name_input, TtsName),
            (&self.tts_prof_url_input, TtsUrl),
            (&self.tts_prof_key_input, TtsKey),
        ] {
            // set_value loads another profile without emitting a user edit.
            cx.subscribe(input, move |this, _, event: &TextInputEvent, cx| {
                if let TextInputEvent::Changed(value) = event {
                    apply(&mut this.state.lock(), field, value.trim());
                    cx.notify();
                }
            })
            .detach();
        }
    }
}

fn apply(s: &mut AppState, field: Field, value: &str) {
    use Field::*;
    if value.is_empty() && matches!(field, AsrName | TranslatorName | TtsName) {
        return;
    }
    match field {
        AsrName | AsrUrl | AsrKey | AsrModel | Arguments => {
            let Some(index) = s
                .profiles
                .asr_profiles
                .iter()
                .position(|p| p.id == s.settings_selected_asr_profile_id)
            else {
                return;
            };
            if matches!(field, Arguments)
                && s.validate_asr_options(&s.profiles.asr_profiles[index], value)
                    .is_err()
            {
                // Inline validation displays the draft. Keep the last valid command.
                return;
            }
            let p = &mut s.profiles.asr_profiles[index];
            let target = match field {
                AsrName => &mut p.name,
                AsrUrl => &mut p.base_url,
                AsrKey => &mut p.api_key,
                AsrModel => &mut p.remote_model,
                _ => &mut p.params.runtime_args,
            };
            if target == value {
                return;
            }
            value.clone_into(target);
            if matches!(field, AsrUrl | AsrKey | AsrModel)
                && p.backend == st_core::AsrBackendTab::CloudOpenAi
            {
                p.verified = false;
                s.cloud_asr_test_status =
                    "Connection settings changed. Test the connection to verify this profile."
                        .into();
            }
        }
        TranslatorName | TranslatorUrl | TranslatorKey | TranslatorModel | Prompt => {
            let Some(p) = s
                .profiles
                .translator_profiles
                .iter_mut()
                .find(|p| p.id == s.settings_selected_tl_profile_id)
            else {
                return;
            };
            let target = match field {
                TranslatorName => &mut p.name,
                TranslatorUrl => &mut p.base_url,
                TranslatorKey => &mut p.api_key,
                TranslatorModel => &mut p.model,
                _ => &mut p.system_template,
            };
            value.clone_into(target);
        }
        TtsName | TtsUrl | TtsKey => {
            let Some(p) = s
                .profiles
                .tts_profiles
                .iter_mut()
                .find(|p| p.id == s.settings_selected_tts_profile_id)
            else {
                return;
            };
            match field {
                TtsName => value.clone_into(&mut p.name),
                TtsUrl => {
                    value.clone_into(&mut p.base_url);
                    value.clone_into(&mut p.settings.cloud_base_url);
                }
                _ => value.clone_into(&mut p.api_key),
            }
            if p.id == s.profiles.active_tts_profile_id {
                s.config.tts_studio = p.to_studio_settings();
            }
        }
    }
    s.mark_save_dirty();
}

#[cfg(test)]
mod tests {
    use super::{AppState, SpeechTranslateApp, TextInputEvent};
    use st_core::{AsrBackendTab, ProfileStore};

    #[gpui::test]
    fn rapid_profile_edits_survive_switch_and_debounced_flush(cx: &mut gpui::TestAppContext) {
        let dir = std::env::temp_dir().join(uuid::Uuid::new_v4().to_string());
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        let state = AppState::init_in_dir(rt.handle().clone(), Some(dir.clone()));
        let (first, second) = {
            let mut s = state.lock();
            s.profiles.add_asr_profile(
                serde_json::from_value(serde_json::json!({
                    "id":"cloud","name":"Speech","backend":AsrBackendTab::CloudOpenAi,
                    "model_id":"speech","base_url":"https://example.invalid","verified":true
                }))
                .unwrap(),
            );
            s.settings_selected_asr_profile_id = "cloud".into();
            let first = s.profiles.tts_profiles[0].id.clone();
            let second = s.profiles.tts_profiles[1].id.clone();
            s.settings_selected_tts_profile_id = first.clone();
            s.settings_selected_tl_profile_id = "openrouter-free".into();
            (first, second)
        };
        let (app, view) =
            cx.add_window_view(|_, cx| SpeechTranslateApp::new_headless(state.clone(), cx));
        app.update(view, |app, cx| {
            for (input, text) in [
                (&app.tts_prof_name_input, "First voice"),
                (&app.tts_prof_name_input, ""),
                (&app.tl_prof_name_input, "My translator"),
                (&app.tl_prof_prompt_input, "Line one\nLine two"),
                (&app.asr_prof_url_input, "https://other.invalid"),
            ] {
                input.update(cx, |_, cx| cx.emit(TextInputEvent::Changed(text.into())));
            }
        });
        {
            let mut s = state.lock();
            assert!(!s.profiles.asr_profiles[0].verified);
            assert!(!s.flush_dirty_save_if_due(60000));
            s.settings_selected_tts_profile_id = second.clone();
        }
        app.update(view, |app, cx| {
            app.load_selected_settings_profiles_into_inputs(cx);
            app.tts_prof_name_input.update(cx, |_, cx| {
                cx.emit(TextInputEvent::Changed("Second voice".into()))
            });
        });
        let file = {
            let mut s = state.lock();
            assert!(s.flush_dirty_save_if_due(0));
            assert!(!s.flush_dirty_save());
            s.db.take();
            s.paths.profiles_file()
        };
        let profiles = ProfileStore::load_or_create(&file);
        let voice = |id: &str| {
            profiles
                .tts_profiles
                .iter()
                .find(|p| p.id == id)
                .unwrap()
                .name
                .as_str()
        };
        assert_eq!(voice(&first), "First voice");
        assert_eq!(voice(&second), "Second voice");
        let tl = profiles
            .translator_profiles
            .iter()
            .find(|p| p.id == "openrouter-free")
            .unwrap();
        assert_eq!(tl.name, "My translator");
        assert_eq!(tl.system_template, "Line one\nLine two");
        assert_eq!(profiles.asr_profiles[0].base_url, "https://other.invalid");
        let _ = std::fs::remove_dir_all(dir);
    }
}

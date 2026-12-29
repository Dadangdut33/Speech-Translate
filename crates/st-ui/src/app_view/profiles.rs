use super::*;

impl SpeechTranslateApp {
    pub fn load_active_proxy_collection_into_inputs(&self, cx: &mut Context<Self>) {
        let col = {
            let s = self.state.lock();
            s.config
                .proxy
                .collections
                .iter()
                .find(|c| c.id == s.config.proxy.active_collection_id)
                .cloned()
                .unwrap_or_default()
        };
        self.proxy_col_name_input
            .update(cx, |i, cx| i.set_value(col.name, cx));
        self.proxy_http_input
            .update(cx, |i, cx| i.set_value(col.http_proxies, cx));
        self.proxy_https_input
            .update(cx, |i, cx| i.set_value(col.https_proxies, cx));
        self.proxy_no_proxy_input
            .update(cx, |i, cx| i.set_value(col.no_proxy, cx));
    }

    pub fn save_active_proxy_collection_from_inputs(&self, cx: &App) {
        let name = self
            .proxy_col_name_input
            .read(cx)
            .value()
            .trim()
            .to_string();
        let http = self.proxy_http_input.read(cx).value().trim().to_string();
        let https = self.proxy_https_input.read(cx).value().trim().to_string();
        let no_p = self
            .proxy_no_proxy_input
            .read(cx)
            .value()
            .trim()
            .to_string();
        let mut s = self.state.lock();
        let active_id = s.config.proxy.active_collection_id.clone();
        if let Some(c) = s
            .config
            .proxy
            .collections
            .iter_mut()
            .find(|c| c.id == active_id)
        {
            if !name.is_empty() {
                c.name = name;
            }
            c.http_proxies = http;
            c.https_proxies = https;
            c.no_proxy = no_p;
        }
        if let Some(u) = s.config.proxy.first_proxy_url(&active_id) {
            s.config.translator.http_proxy = u;
        }
        s.save_all();
    }

    pub fn refresh_dynamic_languages_cache(&self) {
        let model = self
            .state
            .lock()
            .profiles
            .active_asr()
            .map(|a| a.model_id.clone());
        crate::model_languages::refresh(self, model, true);
    }

    /// Queries HuggingFace or GitHub API to auto-fill Display Name, exact weight filename(s), Docs/Original URL, and Notes.
    pub fn fetch_custom_model_metadata(&self, cx: &mut Context<Self>) {
        let raw = self
            .custom_model_url_input
            .read(cx)
            .value()
            .trim()
            .to_string();
        if raw.is_empty() {
            return;
        }
        let rt = {
            let mut s = self.state.lock();
            s.custom_model_fetch_status = "Fetching metadata...".into();
            s.tokio_rt.clone()
        };
        let state = self.state.clone();
        let (template, method, target_tts, onnx_layout) = {
            let s = self.state.lock();
            let layout = s
                .registry
                .spec(&s.model_template)
                .filter(|spec| {
                    spec.runtime.is_onnx_asr() || spec.runtime == st_core::ModelRuntime::OnnxNmt
                })
                .cloned();
            (
                s.model_template.clone(),
                s.settings_asr_tab,
                s.custom_model_target_tts,
                layout,
            )
        };
        let requested_url = raw.clone();
        let name_inp = self.custom_model_name_input.clone();
        let file_inp = self.custom_model_file_input.clone();
        let docs_inp = self.custom_model_docs_input.clone();
        let notes_inp = self.custom_model_notes_input.clone();

        cx.spawn(async move |weak, cx| {
            let fetched: Result<(String, String, String, String), String> = rt
                .spawn(async move {
                    let client = reqwest::Client::builder()
                        .user_agent("Speech-Translate/2.0")
                        .timeout(Duration::from_secs(12))
                        .build()
                        .map_err(|e| e.to_string())?;

                    match st_models::parse_model_source_url(&raw) {
                        st_models::ParsedModelUrl::HuggingFaceFile {
                            repo_id,
                            revision,
                            file,
                            original_url,
                        } => {
                            if onnx_layout.as_ref().is_some_and(|s|s.runtime==st_core::ModelRuntime::OnnxNmt) {
                                return Err("Use the Hugging Face repository URL to find both graphs, tokenizer and configuration.".into());
                            }
                            let disp = st_models::humanize_model_filename(&file);
                            let api = format!(
                                "https://huggingface.co/api/models/{repo_id}?blobs=true&revision={revision}"
                            );
                            let mut size_note = String::new();
                            let mut paired_json: Option<String> = None;
                            if let Ok(resp) = client.get(&api).send().await {
                                if let Ok(json) = resp.json::<serde_json::Value>().await {
                                    if let Some(arr) = json.get("siblings").and_then(|v| v.as_array())
                                    {
                                        if let Some(bytes) = arr
                                            .iter()
                                            .find(|s| {
                                                s.get("rfilename").and_then(|x| x.as_str())
                                                    == Some(file.as_str())
                                            })
                                            .and_then(|s| s.get("size").and_then(|x| x.as_u64()))
                                        {
                                            let mb = bytes as f64 / (1024.0 * 1024.0);
                                            size_note = format!(" ({mb:.1} MB)");
                                        }
                                        if target_tts == Some(st_core::TtsBackendTab::Piper)
                                            && file.ends_with(".onnx")
                                        {
                                            let candidate = format!("{file}.json");
                                            if arr.iter().any(|s| {
                                                s.get("rfilename").and_then(|x| x.as_str())
                                                    == Some(candidate.as_str())
                                            }) {
                                                paired_json = Some(candidate);
                                            }
                                        }
                                    }
                                }
                            }
                            let files_out = match paired_json {
                                Some(cfg) => format!("{file}, {cfg}"),
                                None => file,
                            };
                            let note = format!(
                                "Exact HuggingFace file from {repo_id}@{revision}{size_note}"
                            );
                            Ok((disp, files_out, original_url, note))
                        }
                        st_models::ParsedModelUrl::HuggingFaceRepo {
                            repo_id,
                            original_url,
                        } => {
                            let api = format!("https://huggingface.co/api/models/{repo_id}");
                            let json: serde_json::Value = client
                                .get(&api)
                                .send()
                                .await
                                .map_err(|e| e.to_string())?
                                .json()
                                .await
                                .map_err(|e| e.to_string())?;
                            if let Some(spec)=onnx_layout {
                                let available=json["siblings"].as_array().ok_or("No files found in this repository.")?
                                    .iter().filter_map(|f|f["rfilename"].as_str()).map(str::to_owned).collect::<Vec<_>>();
                                let files=if spec.runtime==st_core::ModelRuntime::OnnxNmt {
                                    st_models::nmt::repository_files(&available)?
                                } else {st_models::sherpa::repository_files(&spec,&available)?};
                                let name=repo_id.rsplit('/').next().unwrap_or(&repo_id).to_owned();
                                return Ok((name,files.join(", "),original_url,format!("Matched {} files for {}.",files.len(),spec.runtime.label())));
                            }
                            let all_weights: Vec<String> = json
                                .get("siblings")
                                .and_then(|v| v.as_array())
                                .map(|arr| {
                                    arr.iter()
                                        .filter_map(|f| f.get("rfilename").and_then(|x| x.as_str()))
                                        .filter(|n| {
                                            let nl = n.to_lowercase();
                                            !nl.contains("for-tests")
                                                && (nl.ends_with(".bin")
                                                    || nl.ends_with(".gguf")
                                                    || nl.ends_with(".onnx"))
                                        })
                                        .map(|s| s.to_string())
                                        .collect()
                                })
                                .unwrap_or_default();
                            let disp = repo_id.rsplit('/').next().unwrap_or(&repo_id).to_string();
                            let (file_str, note) = if all_weights.is_empty() {
                                (
                                    "model.bin".into(),
                                    format!("HuggingFace repo {repo_id} (specify weight filename manually)"),
                                )
                            } else if all_weights.len() == 1 {
                                (
                                    all_weights[0].clone(),
                                    format!("Fetched 1 weight file from {repo_id}"),
                                )
                            } else {
                                let preview: Vec<String> = all_weights.iter().take(6).cloned().collect();
                                (
                                    all_weights[0].clone(),
                                    format!(
                                        "Repo has {} weight files (tip: paste exact /blob/main/<file> URL). Examples: {}",
                                        all_weights.len(),
                                        preview.join(", ")
                                    ),
                                )
                            };
                            Ok((disp, file_str, original_url, note))
                        }
                        st_models::ParsedModelUrl::GitHubFile {
                            repo_slug,
                            filename,
                            original_url,
                            ..
                        } => {
                            let disp = st_models::humanize_model_filename(&filename);
                            let note = format!("Exact GitHub file from {repo_slug}");
                            Ok((disp, filename, original_url, note))
                        }
                        st_models::ParsedModelUrl::GitHubRepo {
                            repo_slug,
                            original_url,
                        } => {
                            let api = format!("https://api.github.com/repos/{repo_slug}");
                            let json: serde_json::Value = client
                                .get(&api)
                                .send()
                                .await
                                .map_err(|e| e.to_string())?
                                .json()
                                .await
                                .map_err(|e| e.to_string())?;
                            let disp = json
                                .get("name")
                                .and_then(|v| v.as_str())
                                .unwrap_or(&repo_slug)
                                .to_string();
                            let desc = json
                                .get("description")
                                .and_then(|v| v.as_str())
                                .unwrap_or("GitHub repository model")
                                .to_string();
                            let docs = json
                                .get("html_url")
                                .and_then(|v| v.as_str())
                                .unwrap_or(&original_url)
                                .to_string();
                            Ok((disp, "model.bin".into(), docs, desc))
                        }
                        st_models::ParsedModelUrl::DirectFile { url, filename } => {
                            let disp = st_models::humanize_model_filename(&filename);
                            let note = "Direct weight download URL".to_string();
                            Ok((disp, filename, url, note))
                        }
                    }
                })
                .await
                .unwrap_or_else(|e| Err(e.to_string()));

            let _ = weak.update(cx, |this, cx| {
                {
                    let s = state.lock();
                    if !s.custom_model_modal_open
                        || s.model_template != template
                        || s.custom_model_target_tts != target_tts
                        || (target_tts.is_none() && method != s.settings_asr_tab)
                        || requested_url != this.custom_model_url_input.read(cx).value().trim()
                    {
                        return;
                    }
                }
                match fetched {
                Ok((disp, files, docs, note)) => {
                    name_inp.update(cx, |i, cx| i.set_value(disp, cx));
                    let use_template = target_tts.is_none()
                        && method.engine().is_some()
                        && matches!(
                            st_models::parse_model_source_url(&requested_url),
                            st_models::ParsedModelUrl::HuggingFaceRepo { .. }
                        );
                    file_inp.update(cx, |i, cx| i.set_value(if use_template {String::new()}else{files}, cx));
                    docs_inp.update(cx, |i, cx| i.set_value(docs, cx));
                    notes_inp.update(cx, |i, cx| i.set_value(note.clone(), cx));
                    state.lock().custom_model_fetch_status = if use_template{"Repository found. Leave files empty to use the selected template.".into()}else{format!("Fetched: {note}")};
                    cx.notify();
                }
                Err(e) => {
                    state.lock().custom_model_fetch_status = format!("Fetch failed: {e}");
                    cx.notify();
                }}
            });
        })
        .detach();
    }

    pub(crate) fn load_asr_inputs(&self, asr: st_core::AsrEngineProfile, cx: &mut Context<Self>) {
        self.asr_prof_args_input
            .update(cx, |i, cx| i.set_value(asr.params.runtime_args, cx));
        self.asr_prof_name_input
            .update(cx, |i, cx| i.set_value(asr.name, cx));
        self.asr_prof_url_input
            .update(cx, |i, cx| i.set_value(asr.base_url, cx));
        self.asr_prof_key_input
            .update(cx, |i, cx| i.set_value(asr.api_key, cx));
        self.asr_prof_remote_model_input
            .update(cx, |i, cx| i.set_value(asr.remote_model, cx));
        self.asr_diar_max_speakers_spin.update(cx, |sp, cx| {
            sp.set_value(asr.diarization.max_speakers as f64, cx)
        });
        self.asr_diar_sensitivity_spin.update(cx, |sp, cx| {
            sp.set_value(asr.diarization.similarity_threshold as f64, cx)
        });
    }

    pub fn load_selected_settings_profiles_into_inputs(&self, cx: &mut Context<Self>) {
        let (asr_opt, tl_opt, tts_opt) = {
            let s = self.state.lock();
            let asr = s
                .profiles
                .asr_profiles
                .iter()
                .find(|p| p.id == s.settings_selected_asr_profile_id)
                .cloned()
                .or_else(|| {
                    s.profiles
                        .asr_profiles
                        .iter()
                        .find(|p| p.backend == s.settings_asr_tab)
                        .cloned()
                });
            let tl = s
                .profiles
                .translator_profiles
                .iter()
                .find(|p| p.id == s.settings_selected_tl_profile_id)
                .cloned()
                .or_else(|| {
                    s.profiles
                        .translator_profiles
                        .iter()
                        .find(|p| p.tab == s.settings_tl_tab)
                        .cloned()
                });
            let tts = s
                .profiles
                .tts_profiles
                .iter()
                .find(|p| p.id == s.settings_selected_tts_profile_id)
                .cloned()
                .or_else(|| {
                    s.profiles
                        .tts_profiles
                        .iter()
                        .find(|p| p.engine == s.settings_tts_tab)
                        .cloned()
                });
            (asr, tl, tts)
        };

        if let Some(asr) = asr_opt {
            self.load_asr_inputs(asr, cx);
        }
        if let Some(tl) = tl_opt {
            self.tl_prof_name_input
                .update(cx, |i, cx| i.set_value(tl.name, cx));
            self.tl_prof_url_input
                .update(cx, |i, cx| i.set_value(tl.base_url, cx));
            self.tl_prof_key_input
                .update(cx, |i, cx| i.set_value(tl.api_key, cx));
            self.tl_prof_model_input
                .update(cx, |i, cx| i.set_value(tl.model, cx));
            self.tl_prof_prompt_input
                .update(cx, |i, cx| i.set_value(tl.system_template, cx));
        }
        if let Some(tts) = tts_opt {
            self.tts_prof_name_input
                .update(cx, |i, cx| i.set_value(tts.name, cx));
            self.tts_prof_url_input
                .update(cx, |i, cx| i.set_value(tts.base_url, cx));
            self.tts_prof_key_input
                .update(cx, |i, cx| i.set_value(tts.api_key, cx));
        }
    }

    pub fn save_tts_profile_inputs(&self, cx: &App) {
        let name = self.tts_prof_name_input.read(cx).value().trim().to_string();
        let url = self.tts_prof_url_input.read(cx).value().trim().to_string();
        let key = self.tts_prof_key_input.read(cx).value().trim().to_string();

        let mut s = self.state.lock();
        let sel_id = s.settings_selected_tts_profile_id.clone();
        let updated_active =
            if let Some(p) = s.profiles.tts_profiles.iter_mut().find(|p| p.id == sel_id) {
                if !name.is_empty() {
                    p.name = name;
                }
                p.base_url = url.clone();
                p.settings.cloud_base_url = url;
                p.api_key = key;
                Some(p.to_studio_settings())
            } else {
                None
            };
        if let Some(studio) = updated_active {
            if s.profiles.active_tts_profile_id == sel_id {
                s.config.tts_studio = studio;
            }
            s.save_all();
            s.set_notice(InfoSeverity::Success, "Saved TTS profile settings.");
        }
    }

    pub fn load_editing_toolbar_item_into_inputs(&self, cx: &mut Context<Self>) {
        let item_opt = {
            let s = self.state.lock();
            s.editing_toolbar_item_id
                .as_ref()
                .and_then(|id| s.overlay_toolbar.iter().find(|it| &it.id == id).cloned())
        };
        if let Some(it) = item_opt {
            self.tb_item_label_input
                .update(cx, |i, cx| i.set_value(it.label, cx));
            self.tb_item_bg_input
                .update(cx, |i, cx| i.set_value(it.bg_color_hex, cx));
        }
    }

    pub fn save_asr_profile_inputs(&self, cx: &App) -> bool {
        let raw = self.asr_prof_args_input.read(cx).value().trim().to_owned();
        let name = self.asr_prof_name_input.read(cx).value().trim().to_string();
        let url = self.asr_prof_url_input.read(cx).value().trim().to_string();
        let key = self.asr_prof_key_input.read(cx).value().trim().to_string();
        let remote = self
            .asr_prof_remote_model_input
            .read(cx)
            .value()
            .trim()
            .to_string();

        let mut s = self.state.lock();
        let sel_id = s.settings_selected_asr_profile_id.clone();
        let Some(index) = s.profiles.asr_profiles.iter().position(|p| p.id == sel_id) else {
            return false;
        };
        let profile = &s.profiles.asr_profiles[index];
        if let Err(error) = s.validate_asr_options(profile, &raw) {
            s.set_notice(InfoSeverity::Error, error);
            return false;
        }
        let p = &mut s.profiles.asr_profiles[index];
        p.params.runtime_args = raw;
        if !name.is_empty() {
            p.name = name;
        }
        let conn_changed = p.base_url != url || p.api_key != key || p.remote_model != remote;
        p.base_url = url;
        p.api_key = key;
        p.remote_model = remote;
        if p.backend == st_core::AsrBackendTab::CloudOpenAi && conn_changed {
            p.verified = false;
            s.cloud_asr_test_status =
                "Connection settings changed — click Test connection to verify.".into();
        }
        s.save_all();
        s.set_notice(InfoSeverity::Success, "Saved ASR profile settings.");
        true
    }

    /// Tests a Cloud / OpenAI-Compatible ASR profile endpoint (`/models`) off-thread.
    /// A Cloud ASR profile is marked `verified = true` (Ready) ONLY after this live test passes!
    pub fn test_cloud_asr_connection(&self, cx: &App) {
        if !self.save_asr_profile_inputs(cx) {
            return;
        }
        let (prof_id, base_url, api_key, remote_model, proxy_url, rt) = {
            let mut s = self.state.lock();
            let sel_id = s.settings_selected_asr_profile_id.clone();
            let Some(p) = s
                .profiles
                .asr_profiles
                .iter()
                .find(|x| x.id == sel_id)
                .cloned()
            else {
                return;
            };
            if p.base_url.trim().is_empty() || p.remote_model.trim().is_empty() {
                s.cloud_asr_test_status =
                    "Enter both API base URL and Model ID before testing.".into();
                s.set_notice(
                    InfoSeverity::Warning,
                    "Enter API base URL and Model ID first.",
                );
                return;
            }
            s.cloud_asr_testing = true;
            s.cloud_asr_test_status = format!("Testing {} ...", p.base_url);
            let proxy = s.config.proxy.first_proxy_url(&s.config.proxy.asr_cloud);
            (
                p.id,
                p.base_url,
                p.api_key,
                p.remote_model,
                proxy,
                s.tokio_rt.clone(),
            )
        };

        let st = Arc::clone(&self.state);
        rt.spawn(async move {
            let mut builder = reqwest::Client::builder()
                .timeout(Duration::from_secs(12))
                .user_agent("Speech-Translate/2.0");
            if let Some(p_url) = proxy_url {
                if let Ok(prx) = reqwest::Proxy::all(&p_url) {
                    builder = builder.proxy(prx);
                }
            }
            let client = builder.build().unwrap_or_default();
            let endpoint = format!("{}/models", base_url.trim_end_matches('/'));
            let mut req = client.get(&endpoint);
            if !api_key.trim().is_empty() {
                req = req.bearer_auth(api_key.trim());
            }

            let res = req.send().await;
            let mut s = st.lock();
            s.cloud_asr_testing = false;
            match res {
                Ok(resp) if resp.status().is_success() => {
                    if let Some(p) = s.profiles.asr_profiles.iter_mut().find(|x| x.id == prof_id) {
                        p.verified = true;
                    }
                    let _ = s.profiles.set_active_asr(&prof_id);
                    s.ensure_source_language();
                    s.cloud_asr_test_status = format!(
                        "Verified & Ready (HTTP {} · model '{}'). Now available in the main ASR dropdown.",
                        resp.status().as_u16(),
                        remote_model
                    );
                    s.save_all();
                    s.set_notice(InfoSeverity::Success, "Cloud ASR endpoint verified and ready.");
                }
                Ok(resp) => {
                    let code = resp.status();
                    if let Some(p) = s.profiles.asr_profiles.iter_mut().find(|x| x.id == prof_id) {
                        p.verified = false;
                    }
                    s.cloud_asr_test_status = format!(
                        "Connection failed (HTTP {code}). Check API base URL and API key."
                    );
                    s.save_all();
                    s.set_notice(InfoSeverity::Error, format!("Cloud ASR test failed: HTTP {code}"));
                }
                Err(e) => {
                    if let Some(p) = s.profiles.asr_profiles.iter_mut().find(|x| x.id == prof_id) {
                        p.verified = false;
                    }
                    s.cloud_asr_test_status = format!("Connection error: {e}");
                    s.save_all();
                    s.set_notice(InfoSeverity::Error, format!("Cloud ASR test failed: {e}"));
                }
            }
            s.notify_ui();
        });
    }

    pub fn save_tl_profile_inputs(&self, cx: &App) {
        let name = self.tl_prof_name_input.read(cx).value().trim().to_string();
        let url = self.tl_prof_url_input.read(cx).value().trim().to_string();
        let key = self.tl_prof_key_input.read(cx).value().trim().to_string();
        let model = self.tl_prof_model_input.read(cx).value().trim().to_string();
        let prompt = self
            .tl_prof_prompt_input
            .read(cx)
            .value()
            .trim()
            .to_string();

        let mut s = self.state.lock();
        let sel_id = s.settings_selected_tl_profile_id.clone();
        if let Some(p) = s
            .profiles
            .translator_profiles
            .iter_mut()
            .find(|p| p.id == sel_id)
        {
            if !name.is_empty() {
                p.name = name;
            }
            p.base_url = url;
            p.api_key = key;
            p.model = model;
            p.system_template = prompt;
            s.save_all();
            s.set_notice(InfoSeverity::Success, "Saved Translator profile settings.");
        }
    }
}

pub fn build_translator_config_from_profile(
    base: &TranslatorConfig,
    prof: &TranslatorProfile,
) -> TranslatorConfig {
    let mut cfg = base.clone();
    match prof.tab {
        TranslatorTab::DeepL => {
            if !prof.api_key.is_empty() {
                cfg.deepl_api_key = prof.api_key.clone();
            }
            cfg.deepl_use_pro = prof.base_url.contains("api.deepl.com")
                && !prof.base_url.contains("api-free.deepl.com");
        }
        TranslatorTab::LibreTranslate => {
            if !prof.base_url.is_empty() {
                cfg.libre_url = prof.base_url.clone();
            }
            if !prof.api_key.is_empty() {
                cfg.libre_api_key = prof.api_key.clone();
            }
        }
        TranslatorTab::OpenRouter | TranslatorTab::OpenAiCompatible => {
            if !prof.base_url.is_empty() {
                cfg.llm.base_url = prof.base_url.clone();
            }
            if !prof.api_key.is_empty() {
                cfg.llm.api_key = prof.api_key.clone();
            }
            if !prof.model.is_empty() {
                cfg.llm.model = prof.model.clone();
            }
            if !prof.system_template.is_empty() {
                cfg.llm.system_prompt = prof.system_template.clone();
            }
        }
        TranslatorTab::WebTranslators => {
            if prof.kind == TranslatorKind::Yandex && !prof.api_key.is_empty() {
                cfg.yandex_api_key = prof.api_key.clone();
            }
        }
        TranslatorTab::OfflineOnnxNmt => prof.apply_nmt(&mut cfg),
        TranslatorTab::Argos => {}
    }
    cfg
}

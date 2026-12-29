use super::{AppState, InfoSeverity};

impl AppState {
    /// Returns the real source languages supported by the currently active ASR engine/model.
    pub fn source_languages_for_active_asr(&self) -> Vec<st_core::LanguageEntry> {
        if let Some(asr) = self.profiles.active_asr()
            && let Some(spec) = self.registry.spec(&asr.model_id)
        {
            st_core::languages_for_asr_model(spec, &self.lang_cache)
        } else {
            vec![st_core::LanguageEntry {
                code: "auto".into(),
                name: "Auto Detect".into(),
            }]
        }
    }

    pub(crate) fn ensure_source_language(&mut self) {
        let Some(model_id) = self.profiles.active_asr().map(|a| a.model_id.as_str()) else {
            return;
        };
        if self.registry.spec(model_id).is_none() {
            return;
        }
        let valid = self.source_languages_for_active_asr();
        if !valid
            .iter()
            .any(|l| l.code.eq_ignore_ascii_case(&self.config.source_language))
            && let Some(first) = valid.first()
        {
            self.config.source_language = first.code.clone();
        }
    }

    pub(crate) fn swap_languages(&mut self) {
        let source = &self.config.source_language;
        let target = &self.config.target_language;
        if source == "auto"
            || !self
                .source_languages_for_active_asr()
                .iter()
                .any(|l| l.code.eq_ignore_ascii_case(target))
            || !self
                .target_languages_for_active_translator()
                .iter()
                .any(|l| l.code.eq_ignore_ascii_case(source))
        {
            self.set_notice(
                InfoSeverity::Warning,
                "Choose two languages supported in the reverse direction.",
            );
            return;
        }
        std::mem::swap(
            &mut self.config.source_language,
            &mut self.config.target_language,
        );
        self.save_all();
    }

    /// A bilingual Opus-MT checkpoint has one valid direction in every picker.
    pub fn fixed_nmt_pair(&self, id: &str) -> Option<(String, String)> {
        let profile = self
            .profiles
            .translator_profiles
            .iter()
            .find(|p| p.id == id && p.tab == st_core::TranslatorTab::OfflineOnnxNmt)?;
        let cfg = profile.nmt_settings(&self.config.nmt_offline);
        let (a, b) = st_models::nmt::pair(self.registry.spec(&cfg.model_id)?)?;
        Some((a.to_owned(), b.to_owned()))
    }

    pub(crate) fn apply_active_nmt_pair(&mut self) {
        if let Some((from, to)) = self.fixed_nmt_pair(&self.profiles.active_translator_profile_id) {
            self.config.source_language = from;
            self.config.target_language = to;
            self.ensure_source_language();
        }
    }

    pub fn target_languages_for_active_translator(&self) -> Vec<st_core::LanguageEntry> {
        self.translator_targets(&self.profiles.active_translator_profile_id)
    }

    pub(crate) fn translator_targets(&self, id: &str) -> Vec<st_core::LanguageEntry> {
        if let Some((_, code)) = self.fixed_nmt_pair(id) {
            return vec![st_core::LanguageEntry {
                name: self.lang_cache.name_for(&code),
                code,
            }];
        }
        self.languages_for_translator_id(id)
            .into_iter()
            .filter(|l| !l.code.eq_ignore_ascii_case("auto"))
            .collect()
    }

    /// Returns the real languages supported by any specific translator id (`"web:deepl"`, profile id, etc.).
    pub fn languages_for_translator_id(&self, id: &str) -> Vec<st_core::LanguageEntry> {
        if let Some((source, target)) = self.fixed_nmt_pair(id) {
            return [source, target]
                .into_iter()
                .map(|code| st_core::LanguageEntry {
                    name: self.lang_cache.name_for(&code),
                    code,
                })
                .collect();
        }
        let (kind, _) = self.resolve_translator_by_id(id);
        st_core::languages_for_translator(&kind, &self.lang_cache)
    }

    pub fn save_lang_cache(&self) {
        let path = self.paths.cache_dir.join("languages.json");
        if let Err(err) = self.lang_cache.save(&path) {
            tracing::warn!("Failed to save language cache {}: {err}", path.display());
        }
    }

    pub fn language_display(&self, code: &str) -> String {
        let name = self.lang_cache.name_for(code);
        if self.config.show_language_codes {
            format!("[{}] {}", code.to_uppercase(), name)
        } else {
            name
        }
    }

    pub fn language_compact_display(&self, code: &str) -> String {
        if self.config.show_language_codes {
            code.to_uppercase()
        } else {
            self.lang_cache.name_for(code)
        }
    }
}

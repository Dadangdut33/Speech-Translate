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

    /// Returns the real target languages supported by the currently active Translator method.
    pub fn target_languages_for_active_translator(&self) -> Vec<st_core::LanguageEntry> {
        let (kind, _) = self.resolve_translator_by_id(&self.profiles.active_translator_profile_id);
        st_core::languages_for_translator(&kind, &self.lang_cache)
            .into_iter()
            .filter(|l| !l.code.eq_ignore_ascii_case("auto"))
            .collect()
    }

    /// Returns the real languages supported by any specific translator id (`"web:deepl"`, profile id, etc.).
    pub fn languages_for_translator_id(&self, id: &str) -> Vec<st_core::LanguageEntry> {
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

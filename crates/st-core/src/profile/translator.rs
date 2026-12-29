use crate::config::TranslatorKind;
use serde::{Deserialize, Serialize};

/// Which Translation tab owns a translator profile (mirrors Screen Translate's Translation tabs).
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Hash)]
#[serde(rename_all = "snake_case")]
pub enum TranslatorTab {
    WebTranslators,
    OfflineOnnxNmt,
    Argos,
    LibreTranslate,
    OpenRouter,
    OpenAiCompatible,
    DeepL,
}

impl TranslatorTab {
    pub fn label(&self) -> &'static str {
        match self {
            Self::WebTranslators => "Web Translators",
            Self::Argos => "Argos Translate",
            Self::OfflineOnnxNmt => "Offline NMT",
            Self::LibreTranslate => "LibreTranslate",
            Self::OpenRouter => "OpenRouter",
            Self::OpenAiCompatible => "OpenAI-compatible",
            Self::DeepL => "DeepL",
        }
    }
}

/// A user-configurable Translator engine profile — every profile created under DeepL, OpenRouter,
/// OpenAI-compatible, LibreTranslate, Web Translators, or Offline NMT appears as its own entry
/// in the main window's Translator ComboBox!
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct TranslatorProfile {
    pub id: String,
    pub name: String,
    pub tab: TranslatorTab,
    pub kind: TranslatorKind,
    #[serde(default)]
    pub base_url: String,
    #[serde(default)]
    pub api_key: String,
    #[serde(default)]
    pub model: String,
    /// Missing on older profiles which shared AppConfig.nmt_offline.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub nmt: Option<crate::NmtOfflineSettings>,
    #[serde(default = "default_timeout")]
    pub timeout_secs: u32,
    #[serde(default)]
    pub system_template: String,
    #[serde(default)]
    pub user_template: String,
    #[serde(default)]
    pub include_in_pool: bool,
    #[serde(default)]
    pub debug_logging: bool,
}

fn default_timeout() -> u32 {
    30
}

impl TranslatorProfile {
    pub fn nmt_settings(&self, legacy: &crate::NmtOfflineSettings) -> crate::NmtOfflineSettings {
        self.nmt.clone().unwrap_or_else(|| legacy.clone())
    }

    pub fn apply_nmt(&self, cfg: &mut crate::TranslatorConfig) {
        if let Some((_, options, _)) = &mut cfg.offline {
            *options = self.nmt_settings(options);
        }
    }

    pub fn dropdown_label(&self) -> String {
        match self.tab {
            TranslatorTab::WebTranslators => self.name.clone(),
            TranslatorTab::DeepL => format!("DeepL · {}", self.name),
            TranslatorTab::OpenRouter => format!("OpenRouter · {}", self.name),
            TranslatorTab::OpenAiCompatible => format!("OpenAI · {}", self.name),
            TranslatorTab::LibreTranslate => format!("LibreTranslate · {}", self.name),
            TranslatorTab::Argos => self.name.clone(),
            TranslatorTab::OfflineOnnxNmt => format!("Offline NMT · {}", self.name),
        }
    }
}

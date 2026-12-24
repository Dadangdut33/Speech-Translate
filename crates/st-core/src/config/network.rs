use super::default_true_cfg;
use serde::{Deserialize, Serialize};

/// Parameters matching `uliontse/translators` for the built-in free web translators.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct WebTranslatorsParams {
    #[serde(default = "default_wt_timeout")]
    pub timeout_secs: f32,
    #[serde(default)]
    pub sleep_seconds: f32,
    #[serde(default = "default_wt_limit")]
    pub limit_of_length: usize,
    #[serde(default)]
    pub if_use_preacceleration: bool,
    #[serde(default)]
    pub if_ignore_limit_of_length: bool,
    #[serde(default = "default_true_cfg")]
    pub if_ignore_empty_query: bool,
    #[serde(default = "default_wt_freq")]
    pub update_session_after_freq: u32,
    #[serde(default = "default_wt_secs")]
    pub update_session_after_seconds: u32,
    #[serde(default)]
    pub is_detail_result: bool,
}

fn default_wt_timeout() -> f32 {
    15.0
}
fn default_wt_limit() -> usize {
    20_000
}
fn default_wt_freq() -> u32 {
    1000
}
fn default_wt_secs() -> u32 {
    1500
}

impl Default for WebTranslatorsParams {
    fn default() -> Self {
        Self {
            timeout_secs: 15.0,
            sleep_seconds: 0.0,
            limit_of_length: 20_000,
            if_use_preacceleration: false,
            if_ignore_limit_of_length: false,
            if_ignore_empty_query: true,
            update_session_after_freq: 1000,
            update_session_after_seconds: 1500,
            is_detail_result: false,
        }
    }
}

/// Named proxy collection with multi-line HTTP/HTTPS proxy pools & NO_PROXY exclusions.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ProxyCollection {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub http_proxies: String,
    #[serde(default)]
    pub https_proxies: String,
    #[serde(default = "default_no_proxy")]
    pub no_proxy: String,
}

fn default_no_proxy() -> String {
    "localhost\n127.0.0.1".into()
}

impl Default for ProxyCollection {
    fn default() -> Self {
        Self {
            id: "default".into(),
            name: "Default".into(),
            http_proxies: String::new(),
            https_proxies: String::new(),
            no_proxy: default_no_proxy(),
        }
    }
}

/// Full proxy routing configuration (collections + per-method routing for Translation & ASR).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ProxySettings {
    #[serde(default)]
    pub enabled: bool,
    #[serde(default = "default_proxy_col_id")]
    pub active_collection_id: String,
    #[serde(default = "default_proxy_collections")]
    pub collections: Vec<ProxyCollection>,
    // Per-method routing ("default", "direct", or a collection id)
    #[serde(default = "default_proxy_col_id")]
    pub tl_default: String,
    #[serde(default = "default_use_tl")]
    pub tl_web_translators: String,
    #[serde(default = "default_use_tl")]
    pub tl_deepl: String,
    #[serde(default = "default_use_tl")]
    pub tl_libre: String,
    #[serde(default = "default_use_tl")]
    pub tl_openrouter: String,
    #[serde(default = "default_use_tl")]
    pub tl_openai_compat: String,
    #[serde(default = "default_proxy_col_id")]
    pub asr_default: String,
    #[serde(default = "default_use_asr")]
    pub asr_cloud: String,
    #[serde(default = "default_use_asr")]
    pub asr_downloads: String,
}

fn default_proxy_col_id() -> String {
    "default".into()
}
fn default_use_tl() -> String {
    "use_tl_default".into()
}
fn default_use_asr() -> String {
    "use_asr_default".into()
}
fn default_proxy_collections() -> Vec<ProxyCollection> {
    vec![ProxyCollection::default()]
}

impl Default for ProxySettings {
    fn default() -> Self {
        Self {
            enabled: false,
            active_collection_id: "default".into(),
            collections: default_proxy_collections(),
            tl_default: "default".into(),
            tl_web_translators: "use_tl_default".into(),
            tl_deepl: "use_tl_default".into(),
            tl_libre: "use_tl_default".into(),
            tl_openrouter: "use_tl_default".into(),
            tl_openai_compat: "use_tl_default".into(),
            asr_default: "default".into(),
            asr_cloud: "use_asr_default".into(),
            asr_downloads: "use_asr_default".into(),
        }
    }
}

impl ProxySettings {
    pub fn first_proxy_url(&self, collection_id: &str) -> Option<String> {
        if !self.enabled {
            return None;
        }
        let resolved_id = match collection_id {
            "use_tl_default" => self.tl_default.as_str(),
            "use_asr_default" => self.asr_default.as_str(),
            other => other,
        };
        if resolved_id == "direct" || resolved_id.is_empty() {
            return None;
        }
        let col = self
            .collections
            .iter()
            .find(|c| c.id == resolved_id)
            .or_else(|| self.collections.first())?;
        col.https_proxies
            .lines()
            .chain(col.http_proxies.lines())
            .map(str::trim)
            .find(|l| !l.is_empty())
            .map(ToString::to_string)
    }
}

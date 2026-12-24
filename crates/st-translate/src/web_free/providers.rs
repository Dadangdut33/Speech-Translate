use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct FreeWebProviderInfo {
    pub id: &'static str,
    pub display_name: &'static str,
    pub region: &'static str,
    pub tier: &'static str,
}

/// Complete 39-engine zero-API-key free web translation catalog inspired by `uliontse/translators`.
pub const FREE_WEB_PROVIDERS: &[FreeWebProviderInfo] = &[
    FreeWebProviderInfo {
        id: "google",
        display_name: "Google Translate",
        region: "Global",
        tier: "Primary",
    },
    FreeWebProviderInfo {
        id: "bing",
        display_name: "Microsoft / Bing",
        region: "Global",
        tier: "Primary",
    },
    FreeWebProviderInfo {
        id: "deepl_web",
        display_name: "DeepL Web",
        region: "Global",
        tier: "Primary",
    },
    FreeWebProviderInfo {
        id: "yandex_web",
        display_name: "Yandex Web",
        region: "Global",
        tier: "Primary",
    },
    FreeWebProviderInfo {
        id: "mymemory",
        display_name: "MyMemory",
        region: "Global",
        tier: "Primary",
    },
    FreeWebProviderInfo {
        id: "lingva",
        display_name: "Lingva (Google Mirror)",
        region: "Global",
        tier: "Primary",
    },
    FreeWebProviderInfo {
        id: "simply_translate",
        display_name: "SimplyTranslate",
        region: "Global",
        tier: "Primary",
    },
    FreeWebProviderInfo {
        id: "reverso",
        display_name: "Reverso",
        region: "Global",
        tier: "Primary",
    },
    FreeWebProviderInfo {
        id: "papago",
        display_name: "Naver Papago",
        region: "Asia / KR",
        tier: "Standard",
    },
    FreeWebProviderInfo {
        id: "argos",
        display_name: "Argos / Public Libre",
        region: "Global",
        tier: "Standard",
    },
    FreeWebProviderInfo {
        id: "baidu",
        display_name: "Baidu Translate",
        region: "Asia / CN",
        tier: "Standard",
    },
    FreeWebProviderInfo {
        id: "alibaba",
        display_name: "Alibaba Translate",
        region: "Asia / CN",
        tier: "Standard",
    },
    FreeWebProviderInfo {
        id: "tencent",
        display_name: "Tencent QQ Fanyi",
        region: "Asia / CN",
        tier: "Standard",
    },
    FreeWebProviderInfo {
        id: "qq_transmart",
        display_name: "Tencent TranSmart",
        region: "Asia / CN",
        tier: "Standard",
    },
    FreeWebProviderInfo {
        id: "youdao",
        display_name: "NetEase Youdao",
        region: "Asia / CN",
        tier: "Standard",
    },
    FreeWebProviderInfo {
        id: "sogou",
        display_name: "Sogou Translate",
        region: "Asia / CN",
        tier: "Standard",
    },
    FreeWebProviderInfo {
        id: "caiyun",
        display_name: "Caiyun XiaoYi",
        region: "Asia / CN",
        tier: "Standard",
    },
    FreeWebProviderInfo {
        id: "iciba",
        display_name: "Kingsoft Iciba",
        region: "Asia / CN",
        tier: "Standard",
    },
    FreeWebProviderInfo {
        id: "niutrans",
        display_name: "Niutrans",
        region: "Asia / CN",
        tier: "Standard",
    },
    FreeWebProviderInfo {
        id: "iflytek",
        display_name: "iFlytek Translate",
        region: "Asia / CN",
        tier: "Standard",
    },
    FreeWebProviderInfo {
        id: "volcengine",
        display_name: "VolcEngine Translate",
        region: "Asia / CN",
        tier: "Standard",
    },
    FreeWebProviderInfo {
        id: "hujiang",
        display_name: "Hujiang Translate",
        region: "Asia / CN",
        tier: "Extended",
    },
    FreeWebProviderInfo {
        id: "yeekit",
        display_name: "YeeKit",
        region: "Asia / CN",
        tier: "Extended",
    },
    FreeWebProviderInfo {
        id: "mirai",
        display_name: "Mirai Translate",
        region: "Asia / JP",
        tier: "Extended",
    },
    FreeWebProviderInfo {
        id: "itranslate",
        display_name: "iTranslate Web",
        region: "Global",
        tier: "Extended",
    },
    FreeWebProviderInfo {
        id: "lingvanex",
        display_name: "Lingvanex Web",
        region: "Global",
        tier: "Extended",
    },
    FreeWebProviderInfo {
        id: "modernmt",
        display_name: "ModernMT Web",
        region: "Global",
        tier: "Extended",
    },
    FreeWebProviderInfo {
        id: "systran",
        display_name: "SYSTRAN Web",
        region: "Global",
        tier: "Extended",
    },
    FreeWebProviderInfo {
        id: "tilde",
        display_name: "Tilde MT",
        region: "Europe",
        tier: "Extended",
    },
    FreeWebProviderInfo {
        id: "elia",
        display_name: "Elia Translator",
        region: "Europe",
        tier: "Extended",
    },
    FreeWebProviderInfo {
        id: "apertium",
        display_name: "Apertium Open MT",
        region: "Global",
        tier: "Extended",
    },
    FreeWebProviderInfo {
        id: "translate_com",
        display_name: "Translate.com Web",
        region: "Global",
        tier: "Extended",
    },
    FreeWebProviderInfo {
        id: "translate_me",
        display_name: "TranslateMe",
        region: "Global",
        tier: "Extended",
    },
    FreeWebProviderInfo {
        id: "language_wire",
        display_name: "LanguageWire",
        region: "Europe",
        tier: "Extended",
    },
    FreeWebProviderInfo {
        id: "cloud_translation",
        display_name: "CloudTranslation",
        region: "Global",
        tier: "Extended",
    },
    FreeWebProviderInfo {
        id: "judic",
        display_name: "Judic",
        region: "Global",
        tier: "Extended",
    },
    FreeWebProviderInfo {
        id: "mglip",
        display_name: "Mglip",
        region: "Regional",
        tier: "Extended",
    },
    FreeWebProviderInfo {
        id: "utibet",
        display_name: "Utibet",
        region: "Regional",
        tier: "Extended",
    },
    FreeWebProviderInfo {
        id: "marconv",
        display_name: "Marconv",
        region: "Regional",
        tier: "Extended",
    },
];

pub fn provider_display_name(id: &str) -> String {
    FREE_WEB_PROVIDERS
        .iter()
        .find(|p| p.id.eq_ignore_ascii_case(id))
        .map(|p| p.display_name.to_string())
        .unwrap_or_else(|| id.to_string())
}

use super::languages::effective_languages_for_tts_profile;
use crate::app_view::SpeechTranslateApp;
use crate::dropdown_window::{
    DropdownOption, DropdownPopupWindow, DropdownRequest, popup_anchor_below_click,
};
use crate::fluent::*;
use crate::state::AppState;
use gpui::*;
use st_core::{LanguageEntry, TtsBackendTab, TtsProfile};
use std::sync::Arc;

/// Concrete selectable languages for Voice Preview (excludes `"auto"`).
pub(in crate::pages) fn preview_languages_for_profile(
    s: &AppState,
    tab: TtsBackendTab,
    prof: Option<&TtsProfile>,
) -> Vec<LanguageEntry> {
    effective_languages_for_tts_profile(s, tab, prof)
        .0
        .into_iter()
        .filter(|l| !l.code.eq_ignore_ascii_case("auto"))
        .collect()
}

/// Detect legacy direct field overrides where a caller/test mutated `pocket_model` or
/// `piper_voice_model` without updating `profile.model_id`.
fn has_legacy_settings_lang_override(tab: TtsBackendTab, prof: Option<&TtsProfile>) -> bool {
    let Some(p) = prof else {
        return false;
    };
    match tab {
        TtsBackendTab::Pocket => {
            p.model_id == tab.default_model_id()
                && !p.settings.pocket_model.trim().is_empty()
                && p.settings.pocket_model != "english"
        }
        TtsBackendTab::Piper => {
            p.model_id == tab.default_model_id()
                && !p.settings.piper_voice_model.trim().is_empty()
                && p.settings.piper_voice_model != "en_US-lessac-medium"
        }
        _ => false,
    }
}

/// Active preview language code override:
/// - For single-language profiles/models (e.g. `pocket-tts-ja`, `piper-de-thorsten`, or a
///   1-language manual override), automatically returns that sole language code so the
///   preview preset and synthesis follow it.
/// - For multilingual profiles/models (2+ concrete languages), returns the language selected
///   in the Voice Preview dropdown, or `None` when set to `"auto"`.
pub(in crate::pages) fn effective_preview_lang(
    s: &AppState,
    tab: TtsBackendTab,
    prof: Option<&TtsProfile>,
) -> Option<String> {
    let (all_langs, is_manual) = effective_languages_for_tts_profile(s, tab, prof);
    let langs: Vec<LanguageEntry> = all_langs
        .into_iter()
        .filter(|l| !l.code.eq_ignore_ascii_case("auto"))
        .collect();
    if langs.is_empty() {
        return None;
    }
    if langs.len() == 1 {
        if !is_manual && has_legacy_settings_lang_override(tab, prof) {
            return None;
        }
        return Some(langs[0].code.clone());
    }
    let chosen = s.tts_preview_lang.trim();
    if chosen.is_empty() || chosen.eq_ignore_ascii_case("auto") {
        return None;
    }
    langs
        .iter()
        .find(|l| l.code.eq_ignore_ascii_case(chosen))
        .map(|l| l.code.clone())
}

pub(super) fn preview_sentence(
    tts: &st_core::TtsStudioSettings,
    target: &str,
    lang_override: Option<&str>,
) -> &'static str {
    let language = if let Some(explicit) = lang_override
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.eq_ignore_ascii_case("auto"))
    {
        explicit
    } else {
        match tts.active_engine.as_str() {
            "pocket" => tts.pocket_model.as_str(),
            "piper" => tts.piper_voice_model.as_str(),
            "system" => tts
                .system_voice
                .rsplit_once('(')
                .map_or(target, |(_, locale)| locale),
            "kokoro" if !tts.phonemizer_lang.starts_with("Automatic") => &tts.phonemizer_lang,
            "kokoro" => match tts.default_voice.chars().next() {
                Some('j') => "ja",
                Some('z') => "zh",
                Some('e') => "es",
                Some('f') => "fr",
                Some('h') => "hi",
                Some('i') => "it",
                Some('p') => "pt",
                _ => "en",
            },
            // Multilingual cloud voices and the system default have no fixed locale.
            _ => target,
        }
    };
    let code = language
        .split(['-', '_', ' ', ')'])
        .next()
        .unwrap_or_default()
        .to_ascii_lowercase();
    match code.as_str() {
        "english" | "en" | "eng" => "Hello! This is what my voice sounds like. How are you today?",
        "dutch" | "nl" => "Hallo! Zo klinkt mijn stem. Hoe gaat het vandaag?",
        "french" | "fr" | "fra" => "Bonjour ! Voici un exemple de ma voix. Comment allez-vous ?",
        "german" | "de" => "Hallo! So klingt meine Stimme. Wie geht es Ihnen heute?",
        "italian" | "it" => "Ciao! Questa è la mia voce. Come stai oggi?",
        "portuguese" | "pt" => "Olá! Esta é a minha voz. Como você está hoje?",
        "spanish" | "es" | "spa" => "¡Hola! Así suena mi voz. ¿Cómo estás hoy?",
        "japanese" | "ja" | "jp" => "こんにちは。私の声はこのように聞こえます。いかがですか？",
        "chinese" | "mandarin" | "zh" | "cht" => "你好！这是我的声音。你觉得听起来怎么样？",
        "korean" | "ko" | "kor" => "안녕하세요. 제 목소리는 이렇게 들립니다. 어떠세요?",
        "indonesian" | "id" => "Halo! Begini suara saya. Apa kabar hari ini?",
        "russian" | "ru" => "Здравствуйте! Так звучит мой голос. Как у вас дела?",
        "arabic" | "ar" | "ara" => "مرحبًا! هذا مثال على صوتي. كيف حالك اليوم؟",
        "hindi" | "hi" => "नमस्ते! यह मेरी आवाज़ है। आज आप कैसे हैं?",
        "turkish" | "tr" => "Merhaba! Sesim böyle geliyor. Bugün nasılsınız?",
        "vietnamese" | "vi" => "Xin chào! Đây là giọng của tôi. Hôm nay bạn thế nào?",
        "thai" | "th" => "สวัสดี นี่คือตัวอย่างเสียงของฉัน วันนี้เป็นอย่างไรบ้าง",
        "polish" | "pl" => "Dzień dobry! Tak brzmi mój głos. Jak się masz?",
        "ukrainian" | "uk" => "Вітаю! Так звучить мій голос. Як ваші справи?",
        "swedish" | "sv" => "Hej! Så här låter min röst. Hur mår du idag?",
        "norwegian" | "nb" | "no" | "nn" => {
            "Hei! Slik høres stemmen min ut. Hvordan har du det i dag?"
        }
        "danish" | "da" | "dan" => "Hej! Sådan lyder min stemme. Hvordan har du det i dag?",
        "finnish" | "fi" => "Hei! Tältä ääneni kuulostaa. Mitä sinulle kuuluu?",
        "greek" | "el" => "Γεια σας! Έτσι ακούγεται η φωνή μου. Πώς είστε σήμερα;",
        "czech" | "cs" => "Dobrý den! Takhle zní můj hlas. Jak se dnes máte?",
        "romanian" | "ro" => "Bună! Așa sună vocea mea. Ce faci astăzi?",
        "hungarian" | "hu" => "Szia! Így hangzik a hangom. Hogy vagy ma?",
        "malay" | "ms" => "Hai! Ini contoh suara saya. Apa khabar hari ini?",
        "filipino" | "tagalog" | "fil" | "tl" => {
            "Kumusta! Ganito ang tunog ng boses ko. Kumusta ka ngayon?"
        }
        "cantonese" | "yue" => "你好！呢個係我嘅聲音，你覺得點呀？",
        "bengali" | "bn" => "নমস্কার! এটি আমার কণ্ঠের নমুনা। আজ আপনি কেমন আছেন?",
        "persian" | "farsi" | "fa" => "سلام! این نمونه‌ای از صدای من است. امروز چطورید؟",
        "hebrew" | "he" => "שלום! כך נשמע הקול שלי. מה שלומך היום?",
        "bulgarian" | "bg" | "bul" => "Здравейте! Така звучи гласът ми. Как сте днес?",
        "croatian" | "hr" => "Pozdrav! Ovako zvuči moj glas. Kako ste danas?",
        "slovak" | "sk" => "Dobrý deň! Takto znie môj hlas. Ako sa dnes máte?",
        "tamil" | "ta" => "வணக்கம்! இது என் குரலின் மாதிரி. இன்று எப்படி இருக்கிறீர்கள்?",
        _ => "Hello! This is what my voice sounds like. How are you today?",
    }
}

pub(in crate::pages) fn sync_preview_text(
    app: &mut SpeechTranslateApp,
    tts: &st_core::TtsStudioSettings,
    tab: TtsBackendTab,
    prof: Option<&TtsProfile>,
    cx: &mut Context<SpeechTranslateApp>,
) {
    let (next, force) = {
        let mut s = app.state.lock();
        let force = std::mem::take(&mut s.force_tts_preview_preset_sync);
        let override_lang = effective_preview_lang(&s, tab, prof);
        let spoken = if s.config.s2s.speak_source == st_core::S2sSpeakSource::Original
            && !matches!(s.config.source_language.as_str(), "" | "auto")
        {
            &s.config.source_language
        } else {
            &s.config.target_language
        };
        (
            preview_sentence(tts, spoken, override_lang.as_deref()),
            force,
        )
    };
    if force || next != app.s2s_default_preview {
        let current = app.s2s_test_input.read(cx).value();
        if force || current.is_empty() || current == app.s2s_default_preview {
            app.s2s_test_input
                .update(cx, |input, cx| input.set_value(next, cx));
        }
        app.s2s_default_preview = next;
    }
}

/// Renders the Voice Preview language control:
/// - Single-language model/profile (1 concrete language): renders a compact read-only
///   language pill (`Japanese (JA)`) showing the detected language used for preview presets.
/// - Multilingual model/profile (2+ concrete languages): renders an interactive ComboBox
///   so the user can switch preview language and update the preset text on the fly.
pub(in crate::pages) fn render_voice_preview_lang_picker(
    app: &SpeechTranslateApp,
    t: FluentTheme,
    tab: TtsBackendTab,
    prof: Option<&TtsProfile>,
    cx: &mut Context<SpeechTranslateApp>,
) -> Option<Div> {
    let (langs, active_code) = {
        let s = app.state.lock();
        let list = preview_languages_for_profile(&s, tab, prof);
        if list.is_empty() {
            return None;
        }
        let eff = effective_preview_lang(&s, tab, prof).unwrap_or_else(|| "auto".into());
        (list, eff)
    };

    if langs.len() == 1 {
        let sole = &langs[0];
        let pill_label = format!("{} ({})", sole.name, sole.code.to_uppercase());
        let tip =
            format!("Single-language model — voice preview preset automatically uses {pill_label}");
        return Some(
            div().flex_shrink_0().child(with_fluent_tooltip(
                div()
                    .id("tts-preview-lang-badge")
                    .debug_selector(|| "tts-preview-lang-badge".into())
                    .h(px(30.0))
                    .px(px(10.0))
                    .rounded(px(5.0))
                    .bg(t.bg_control)
                    .border_1()
                    .border_color(t.border_subtle)
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .text_xs()
                    .text_color(t.text_secondary)
                    .child(fluent_icon("globe", 12.0, t.accent))
                    .child(pill_label),
                t,
                tip,
                false,
            )),
        );
    }

    let trigger_label = if active_code == "auto" {
        "Auto language".to_string()
    } else {
        langs
            .iter()
            .find(|l| l.code.eq_ignore_ascii_case(&active_code))
            .map(|l| format!("{} ({})", l.name, l.code.to_uppercase()))
            .unwrap_or_else(|| active_code.to_uppercase())
    };

    let mut opts = Vec::with_capacity(langs.len() + 1);
    opts.push(DropdownOption::with_sub(
        "auto",
        "Auto language",
        "Follow voice / target language",
        active_code == "auto",
    ));
    for entry in &langs {
        opts.push(DropdownOption::with_sub(
            entry.code.clone(),
            entry.name.clone(),
            entry.code.to_uppercase(),
            entry.code.eq_ignore_ascii_case(&active_code),
        ));
    }

    let searchable = opts.len() > 8;
    Some(
        div().flex_shrink_0().w(px(164.0)).child(
            combo_trigger_with_leading(
                t,
                Some(fluent_icon("globe", 12.0, t.accent).into_any_element()),
                trigger_label,
                false,
            )
            .id("tts-preview-lang-cb")
            .debug_selector(|| "tts-preview-lang-cb".into())
            .w_full()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, ev: &MouseDownEvent, win, cx| {
                    cx.stop_propagation();
                    let st = this.state.clone();
                    let st_cb = st.clone();
                    DropdownPopupWindow::open(
                        st,
                        DropdownRequest {
                            screen_origin: popup_anchor_below_click(win, ev.position, 240.0),
                            width: 240.0,
                            max_height: 300.0,
                            searchable,
                            options: opts.clone(),
                            on_select: Arc::new(move |val| {
                                let mut s = st_cb.lock();
                                s.tts_preview_lang = val;
                                s.force_tts_preview_preset_sync = true;
                                s.invalidate_voice_preview();
                                s.notify_ui();
                            }),
                        },
                        cx,
                    );
                }),
            ),
        ),
    )
}

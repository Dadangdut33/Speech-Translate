use crate::app_view::SpeechTranslateApp;
use gpui::*;

pub(super) fn preview_sentence(tts: &st_core::TtsStudioSettings, target: &str) -> &'static str {
    let language = match tts.active_engine.as_str() {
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
            _ => "en",
        },
        // Multilingual cloud voices and the system default have no fixed locale.
        _ => target,
    };
    let code = language
        .split(['-', '_', ' ', ')'])
        .next()
        .unwrap_or_default()
        .to_ascii_lowercase();
    match code.as_str() {
        "dutch" | "nl" => "Hallo! Zo klinkt mijn stem. Hoe gaat het vandaag?",
        "french" | "fr" | "fra" => "Bonjour ! Voici un exemple de ma voix. Comment allez-vous ?",
        "german" | "de" => "Hallo! So klingt meine Stimme. Wie geht es Ihnen heute?",
        "italian" | "it" => "Ciao! Questa è la mia voce. Come stai oggi?",
        "portuguese" | "pt" => "Olá! Esta é a minha voz. Como você está hoje?",
        "spanish" | "es" | "spa" => "¡Hola! Así suena mi voz. ¿Cómo estás hoy?",
        "japanese" | "ja" | "jp" => "こんにちは。私の声はこのように聞こえます。いかがですか？",
        "chinese" | "zh" | "cht" => "你好！这是我的声音。你觉得听起来怎么样？",
        "ko" | "kor" => "안녕하세요. 제 목소리는 이렇게 들립니다. 어떠세요?",
        "id" => "Halo! Begini suara saya. Apa kabar hari ini?",
        "ru" => "Здравствуйте! Так звучит мой голос. Как у вас дела?",
        "ar" | "ara" => "مرحبًا! هذا مثال على صوتي. كيف حالك اليوم؟",
        "hi" => "नमस्ते! यह मेरी आवाज़ है। आज आप कैसे हैं?",
        "tr" => "Merhaba! Sesim böyle geliyor. Bugün nasılsınız?",
        "vi" => "Xin chào! Đây là giọng của tôi. Hôm nay bạn thế nào?",
        "th" => "สวัสดี นี่คือตัวอย่างเสียงของฉัน วันนี้เป็นอย่างไรบ้าง",
        "pl" => "Dzień dobry! Tak brzmi mój głos. Jak się masz?",
        "uk" => "Вітаю! Так звучить мій голос. Як ваші справи?",
        "sv" => "Hej! Så här låter min röst. Hur mår du idag?",
        "nb" | "no" | "nn" => "Hei! Slik høres stemmen min ut. Hvordan har du det i dag?",
        "da" | "dan" => "Hej! Sådan lyder min stemme. Hvordan har du det i dag?",
        "fi" => "Hei! Tältä ääneni kuulostaa. Mitä sinulle kuuluu?",
        "el" => "Γεια σας! Έτσι ακούγεται η φωνή μου. Πώς είστε σήμερα;",
        "cs" => "Dobrý den! Takhle zní můj hlas. Jak se dnes máte?",
        "ro" => "Bună! Așa sună vocea mea. Ce faci astăzi?",
        "hu" => "Szia! Így hangzik a hangom. Hogy vagy ma?",
        "ms" => "Hai! Ini contoh suara saya. Apa khabar hari ini?",
        "fil" | "tl" => "Kumusta! Ganito ang tunog ng boses ko. Kumusta ka ngayon?",
        "yue" => "你好！呢個係我嘅聲音，你覺得點呀？",
        "bn" => "নমস্কার! এটি আমার কণ্ঠের নমুনা। আজ আপনি কেমন আছেন?",
        "fa" => "سلام! این نمونه‌ای از صدای من است. امروز چطورید؟",
        "he" => "שלום! כך נשמע הקול שלי. מה שלומך היום?",
        "bg" | "bul" => "Здравейте! Така звучи гласът ми. Как сте днес?",
        "hr" => "Pozdrav! Ovako zvuči moj glas. Kako ste danas?",
        "sk" => "Dobrý deň! Takto znie môj hlas. Ako sa dnes máte?",
        "ta" => "வணக்கம்! இது என் குரலின் மாதிரி. இன்று எப்படி இருக்கிறீர்கள்?",
        _ => "Hello! This is what my voice sounds like. How are you today?",
    }
}

pub(in crate::pages) fn sync_preview_text(
    app: &mut SpeechTranslateApp,
    tts: &st_core::TtsStudioSettings,
    cx: &mut Context<SpeechTranslateApp>,
) {
    let next = {
        let s = app.state.lock();
        let spoken = if s.config.s2s.speak_source == st_core::S2sSpeakSource::Original
            && !matches!(s.config.source_language.as_str(), "" | "auto")
        {
            &s.config.source_language
        } else {
            &s.config.target_language
        };
        preview_sentence(tts, spoken)
    };
    if next != app.s2s_default_preview {
        let current = app.s2s_test_input.read(cx).value();
        if current.is_empty() || current == app.s2s_default_preview {
            app.s2s_test_input
                .update(cx, |input, cx| input.set_value(next, cx));
        }
        app.s2s_default_preview = next;
    }
}

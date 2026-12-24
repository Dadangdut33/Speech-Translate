use super::controls::fluent_icon;
use super::theme::FluentTheme;
use gpui::*;

/// Crisp 18x12 miniature vector language flag rendered natively in GPUI (zero emojis, crisp on
/// Windows, Linux, and macOS in both Dark and Light themes).
pub fn language_flag_badge(code: &str, t: FluentTheme) -> Div {
    let raw = code.trim().to_lowercase();
    let base = raw.split(['-', '_']).next().unwrap_or(&raw);

    if raw.is_empty() || base == "auto" {
        return div()
            .w(px(18.0))
            .h(px(12.0))
            .flex()
            .items_center()
            .justify_center()
            .child(fluent_icon("globe", 13.0, t.accent));
    }

    let frame = || {
        div()
            .relative()
            .w(px(18.0))
            .h(px(12.0))
            .rounded(px(2.0))
            .overflow_hidden()
            .border_1()
            .border_color(rgba(0xffffff28))
            .flex()
            .flex_shrink_0()
    };
    let h3 = |c1: u32, c2: u32, c3: u32| {
        frame()
            .flex_col()
            .child(div().flex_1().w_full().bg(rgb(c1)))
            .child(div().flex_1().w_full().bg(rgb(c2)))
            .child(div().flex_1().w_full().bg(rgb(c3)))
    };
    let h2 = |c1: u32, c2: u32| {
        frame()
            .flex_col()
            .child(div().flex_1().w_full().bg(rgb(c1)))
            .child(div().flex_1().w_full().bg(rgb(c2)))
    };
    let v3 = |c1: u32, c2: u32, c3: u32| {
        frame()
            .flex_row()
            .child(div().flex_1().h_full().bg(rgb(c1)))
            .child(div().flex_1().h_full().bg(rgb(c2)))
            .child(div().flex_1().h_full().bg(rgb(c3)))
    };
    let nordic = |bg_c: u32, cross_c: u32| {
        frame()
            .bg(rgb(bg_c))
            .child(
                div()
                    .absolute()
                    .top(px(4.5))
                    .left_0()
                    .right_0()
                    .h(px(2.5))
                    .bg(rgb(cross_c)),
            )
            .child(
                div()
                    .absolute()
                    .left(px(5.0))
                    .top_0()
                    .bottom_0()
                    .w(px(2.5))
                    .bg(rgb(cross_c)),
            )
    };

    match raw.as_str() {
        "en-gb" | "en_gb" => frame()
            .bg(rgb(0x012169))
            .child(
                div()
                    .absolute()
                    .top(px(4.0))
                    .left_0()
                    .right_0()
                    .h(px(4.0))
                    .bg(rgb(0xffffff)),
            )
            .child(
                div()
                    .absolute()
                    .left(px(7.0))
                    .top_0()
                    .bottom_0()
                    .w(px(4.0))
                    .bg(rgb(0xffffff)),
            )
            .child(
                div()
                    .absolute()
                    .top(px(4.8))
                    .left_0()
                    .right_0()
                    .h(px(2.4))
                    .bg(rgb(0xc8102e)),
            )
            .child(
                div()
                    .absolute()
                    .left(px(7.8))
                    .top_0()
                    .bottom_0()
                    .w(px(2.4))
                    .bg(rgb(0xc8102e)),
            ),
        "zh-tw" | "zh-hant" => frame().bg(rgb(0xfe0000)).child(
            div()
                .absolute()
                .top_0()
                .left_0()
                .w(px(9.0))
                .h(px(6.0))
                .bg(rgb(0x000095))
                .flex()
                .items_center()
                .justify_center()
                .child(
                    div()
                        .w(px(3.5))
                        .h(px(3.5))
                        .rounded(px(999.0))
                        .bg(rgb(0xffffff)),
                ),
        ),
        "pt-br" => frame()
            .bg(rgb(0x009c3b))
            .items_center()
            .justify_center()
            .child(
                div()
                    .w(px(10.0))
                    .h(px(7.0))
                    .rounded(px(2.0))
                    .bg(rgb(0xffdf00))
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(
                        div()
                            .w(px(4.5))
                            .h(px(4.5))
                            .rounded(px(999.0))
                            .bg(rgb(0x002776)),
                    ),
            ),
        _ => match base {
            // US English
            "en" => frame()
                .flex_col()
                .child(div().flex_1().w_full().bg(rgb(0xb22234)))
                .child(div().flex_1().w_full().bg(rgb(0xffffff)))
                .child(div().flex_1().w_full().bg(rgb(0xb22234)))
                .child(div().flex_1().w_full().bg(rgb(0xffffff)))
                .child(div().flex_1().w_full().bg(rgb(0xb22234)))
                .child(
                    div()
                        .absolute()
                        .top_0()
                        .left_0()
                        .w(px(8.0))
                        .h(px(6.0))
                        .bg(rgb(0x3c3b6e)),
                ),
            // Japan
            "ja" | "jp" => frame()
                .bg(rgb(0xffffff))
                .items_center()
                .justify_center()
                .child(
                    div()
                        .w(px(6.0))
                        .h(px(6.0))
                        .rounded(px(999.0))
                        .bg(rgb(0xbc002d)),
                ),
            // China
            "zh" | "cn" => frame()
                .bg(rgb(0xde2910))
                .child(
                    div()
                        .absolute()
                        .top(px(2.0))
                        .left(px(2.5))
                        .w(px(3.5))
                        .h(px(3.5))
                        .rounded(px(999.0))
                        .bg(rgb(0xffde00)),
                )
                .child(
                    div()
                        .absolute()
                        .top(px(2.0))
                        .left(px(7.0))
                        .w(px(1.5))
                        .h(px(1.5))
                        .rounded(px(999.0))
                        .bg(rgb(0xffde00)),
                )
                .child(
                    div()
                        .absolute()
                        .top(px(4.5))
                        .left(px(7.0))
                        .w(px(1.5))
                        .h(px(1.5))
                        .rounded(px(999.0))
                        .bg(rgb(0xffde00)),
                ),
            // South Korea
            "ko" | "kr" => frame()
                .bg(rgb(0xffffff))
                .items_center()
                .justify_center()
                .child(
                    div()
                        .w(px(6.0))
                        .h(px(6.0))
                        .rounded(px(999.0))
                        .overflow_hidden()
                        .flex()
                        .flex_col()
                        .child(div().flex_1().bg(rgb(0xcd2e3a)))
                        .child(div().flex_1().bg(rgb(0x0047a0))),
                ),
            // Indonesia
            "id" => h2(0xce1126, 0xffffff),
            // Germany
            "de" => h3(0x111111, 0xdd0000, 0xffce00),
            // France
            "fr" => v3(0x0055a4, 0xffffff, 0xef4135),
            // Spain
            "es" => frame()
                .flex_col()
                .child(div().h(px(3.0)).w_full().bg(rgb(0xaa151b)))
                .child(div().flex_1().w_full().bg(rgb(0xf1bf00)))
                .child(div().h(px(3.0)).w_full().bg(rgb(0xaa151b))),
            // Italy
            "it" => v3(0x009246, 0xffffff, 0xce2b37),
            // Russia
            "ru" => h3(0xffffff, 0x0039a6, 0xd52b1e),
            // Portugal
            "pt" => frame()
                .flex_row()
                .child(div().w(px(7.0)).h_full().bg(rgb(0x006600)))
                .child(div().flex_1().h_full().bg(rgb(0xff0000)))
                .child(
                    div()
                        .absolute()
                        .left(px(5.5))
                        .top(px(4.0))
                        .w(px(3.5))
                        .h(px(3.5))
                        .rounded(px(999.0))
                        .bg(rgb(0xffcc00)),
                ),
            // Netherlands
            "nl" => h3(0xae1c28, 0xffffff, 0x21468b),
            // Poland
            "pl" => h2(0xffffff, 0xdc143c),
            // Turkey
            "tr" => frame()
                .bg(rgb(0xe30a17))
                .items_center()
                .justify_center()
                .child(
                    div()
                        .w(px(5.0))
                        .h(px(5.0))
                        .rounded(px(999.0))
                        .bg(rgb(0xffffff)),
                ),
            // Vietnam
            "vi" => frame()
                .bg(rgb(0xda251d))
                .items_center()
                .justify_center()
                .child(
                    div()
                        .w(px(5.0))
                        .h(px(5.0))
                        .rounded(px(1.0))
                        .bg(rgb(0xffff00)),
                ),
            // Thailand
            "th" => frame()
                .flex_col()
                .child(div().h(px(2.0)).w_full().bg(rgb(0xa51931)))
                .child(div().h(px(2.0)).w_full().bg(rgb(0xffffff)))
                .child(div().flex_1().w_full().bg(rgb(0x2d2a4a)))
                .child(div().h(px(2.0)).w_full().bg(rgb(0xffffff)))
                .child(div().h(px(2.0)).w_full().bg(rgb(0xa51931))),
            // Arabic
            "ar" => frame()
                .bg(rgb(0x006c35))
                .items_center()
                .justify_center()
                .child(div().w(px(10.0)).h(px(2.0)).bg(rgb(0xffffff))),
            // Hindi / India
            "hi" | "bn" | "ta" | "te" | "mr" => h3(0xff9933, 0xffffff, 0x138808),
            // Ukraine
            "uk" => h2(0x0057b7, 0xffd700),
            // Nordic
            "sv" => nordic(0x006aa7, 0xfecc00),
            "no" | "nb" | "nn" => nordic(0xba0c2f, 0x00205b),
            "da" => nordic(0xc60c30, 0xffffff),
            "fi" => nordic(0xffffff, 0x003580),
            // Czech / Slovak
            "cs" | "sk" => frame()
                .flex_col()
                .child(div().flex_1().w_full().bg(rgb(0xffffff)))
                .child(div().flex_1().w_full().bg(rgb(0xd7141a)))
                .child(
                    div()
                        .absolute()
                        .top_0()
                        .left_0()
                        .bottom_0()
                        .w(px(7.0))
                        .bg(rgb(0x11457e)),
                ),
            // Greece
            "el" => frame()
                .flex_col()
                .child(div().flex_1().w_full().bg(rgb(0x0d5eaf)))
                .child(div().flex_1().w_full().bg(rgb(0xffffff)))
                .child(div().flex_1().w_full().bg(rgb(0x0d5eaf)))
                .child(div().flex_1().w_full().bg(rgb(0xffffff)))
                .child(
                    div()
                        .absolute()
                        .top_0()
                        .left_0()
                        .w(px(7.0))
                        .h(px(6.0))
                        .bg(rgb(0x0d5eaf)),
                ),
            // Hebrew
            "he" | "iw" => frame()
                .bg(rgb(0xffffff))
                .child(
                    div()
                        .absolute()
                        .top(px(1.5))
                        .left_0()
                        .right_0()
                        .h(px(2.0))
                        .bg(rgb(0x0038b8)),
                )
                .child(
                    div()
                        .absolute()
                        .bottom(px(1.5))
                        .left_0()
                        .right_0()
                        .h(px(2.0))
                        .bg(rgb(0x0038b8)),
                ),
            // Malay / Filipino
            "ms" => frame()
                .flex_col()
                .child(div().flex_1().w_full().bg(rgb(0xcc0001)))
                .child(div().flex_1().w_full().bg(rgb(0xffffff)))
                .child(div().flex_1().w_full().bg(rgb(0xcc0001)))
                .child(
                    div()
                        .absolute()
                        .top_0()
                        .left_0()
                        .w(px(8.0))
                        .h(px(6.0))
                        .bg(rgb(0x010066)),
                ),
            "tl" | "fil" => frame()
                .flex_col()
                .child(div().flex_1().w_full().bg(rgb(0x0038a8)))
                .child(div().flex_1().w_full().bg(rgb(0xce1126)))
                .child(
                    div()
                        .absolute()
                        .top_0()
                        .left_0()
                        .bottom_0()
                        .w(px(6.0))
                        .bg(rgb(0xffffff)),
                ),
            // Central/Eastern Europe
            "ro" => v3(0x002b7f, 0xfcd116, 0xce1126),
            "hu" => h3(0xcd2a3e, 0xffffff, 0x436f4d),
            "bg" => h3(0xffffff, 0x00966e, 0xd62612),
            "fa" => h3(0x239f40, 0xffffff, 0xda0000),
            "ur" => frame()
                .flex_row()
                .child(div().w(px(5.0)).h_full().bg(rgb(0xffffff)))
                .child(div().flex_1().h_full().bg(rgb(0x01411c))),
            "ca" => frame()
                .flex_col()
                .child(div().flex_1().w_full().bg(rgb(0xfcdd09)))
                .child(div().flex_1().w_full().bg(rgb(0xda121a)))
                .child(div().flex_1().w_full().bg(rgb(0xfcdd09)))
                .child(div().flex_1().w_full().bg(rgb(0xda121a))),
            // Clean neutral ISO pill fallback for uncommon languages
            other => {
                let short: String = other.chars().take(2).collect::<String>().to_uppercase();
                frame()
                    .bg(t.bg_control_hover)
                    .items_center()
                    .justify_center()
                    .child(
                        div()
                            .text_size(px(7.5))
                            .font_weight(FontWeight::BOLD)
                            .text_color(t.text_secondary)
                            .child(short),
                    )
            }
        },
    }
}

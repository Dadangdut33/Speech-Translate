use super::controls::fluent_icon;
use super::theme::FluentTheme;
use gpui::*;

/// Visual state for a single step in `setup_flow_banner` (modeled after Screen Translate's `OCRSetupFlowBanner`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SetupStepStatus {
    Done,
    Warning,
    Active,
    Pending,
}

#[derive(Debug, Clone)]
pub struct SetupFlowStep {
    pub number: usize,
    pub title: SharedString,
    pub subtitle: SharedString,
    pub status: SetupStepStatus,
}

/// Horizontal 3-step readiness banner (`Step 1 · Runtime` -> `Step 2 · Models` -> `Ready`).
pub fn setup_flow_banner(t: FluentTheme, steps: Vec<SetupFlowStep>) -> Div {
    let mut row = div()
        .w_full()
        .rounded(px(6.0))
        .bg(t.bg_card)
        .border_1()
        .border_color(t.border_subtle)
        .px(px(12.0))
        .py(px(10.0))
        .flex()
        .items_center()
        .gap(px(10.0));

    let total = steps.len();
    for (idx, step) in steps.into_iter().enumerate() {
        let (badge_bg, badge_fg, badge_txt): (Rgba, Rgba, SharedString) = match step.status {
            SetupStepStatus::Done => (t.success_bg, t.success, "✓".into()),
            SetupStepStatus::Warning => (rgba(0xf59e0b24), t.warning, "!".into()),
            SetupStepStatus::Active => (rgba(0x22d3ee24), t.accent, step.number.to_string().into()),
            SetupStepStatus::Pending => {
                (t.bg_control, t.text_muted, step.number.to_string().into())
            }
        };
        let title_col = match step.status {
            SetupStepStatus::Pending => t.text_secondary,
            _ => t.text_primary,
        };

        row = row.child(
            div()
                .flex_1()
                .min_w(px(0.0))
                .flex()
                .items_center()
                .gap(px(8.0))
                .child(
                    div()
                        .w(px(22.0))
                        .h(px(22.0))
                        .flex_shrink_0()
                        .rounded(px(999.0))
                        .bg(badge_bg)
                        .border_1()
                        .border_color(badge_fg)
                        .flex()
                        .items_center()
                        .justify_center()
                        .text_size(px(11.0))
                        .font_weight(FontWeight::BOLD)
                        .text_color(badge_fg)
                        .child(if step.status == SetupStepStatus::Done {
                            fluent_icon("check", 11.0, badge_fg).into_any_element()
                        } else {
                            div().child(badge_txt).into_any_element()
                        }),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.0))
                        .flex()
                        .flex_col()
                        .child(
                            div()
                                .text_xs()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(title_col)
                                .child(step.title),
                        )
                        .child(
                            div()
                                .text_size(px(10.5))
                                .text_color(t.text_muted)
                                .child(step.subtitle),
                        ),
                ),
        );

        if idx + 1 < total {
            row = row.child(div().flex_shrink_0().child(fluent_icon(
                "chevrons-right",
                13.0,
                t.text_muted,
            )));
        }
    }
    row
}

use crate::fluent::*;
use crate::platform::apply_overlay_window_flags;
use crate::state::{AppState, InfoSeverity, SettingsSection, UiEvent, language_display};
use gpui::prelude::FluentBuilder;
use gpui::*;
use parking_lot::Mutex;
use st_core::{AudioCaptureMode, OverlayMode, OverlayToolbarAction, OverlayToolbarItem};
use std::sync::Arc;
use std::time::Duration;

/// Next-gen customizable floating Subtitle Overlay Window matching Screen Translate's
/// frameless translucent region + customizable multi-row toolbar + right-click context menu.
pub struct SubtitleOverlayWindow {
    state: Arc<Mutex<AppState>>,
    mode: OverlayMode,
    hovered: bool,
    context_menu_pos: Option<Point<Pixels>>,
}

impl SubtitleOverlayWindow {
    pub fn open(state: Arc<Mutex<AppState>>, mode: OverlayMode, cx: &mut App) {
        let (w, h, always_on_top, click_through) = {
            let s = state.lock();
            (
                s.config.overlay.width,
                s.config.overlay.height,
                s.config.overlay.always_on_top,
                s.config.overlay.click_through,
            )
        };

        let bounds = Bounds::centered(None, size(px(w), px(h)), cx);
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            titlebar: None,
            window_background: WindowBackgroundAppearance::Transparent,
            kind: WindowKind::PopUp,
            focus: false,
            show: true,
            is_movable: true,
            ..Default::default()
        };

        let state_clone = Arc::clone(&state);
        cx.open_window(options, move |window, cx| {
            apply_overlay_window_flags(window, always_on_top, click_through);
            cx.new(|cx| {
                cx.spawn(async move |weak, cx| loop {
                    cx.background_executor().timer(Duration::from_millis(140)).await;
                    let ok = weak.update(cx, |_, cx| cx.notify()).is_ok();
                    if !ok {
                        break;
                    }
                })
                .detach();

                SubtitleOverlayWindow {
                    state: state_clone,
                    mode,
                    hovered: false,
                    context_menu_pos: None,
                }
            })
        })
        .detach();
    }

    fn execute_toolbar_action(
        &mut self,
        action: &OverlayToolbarAction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match action {
            OverlayToolbarAction::DragHandle
            | OverlayToolbarAction::FlexibleSpacer
            | OverlayToolbarAction::DividerLine => {}
            OverlayToolbarAction::ModeSwitch => {
                self.mode = match self.mode {
                    OverlayMode::Bilingual => OverlayMode::TranscribeOnly,
                    OverlayMode::TranscribeOnly => OverlayMode::TranslateOnly,
                    OverlayMode::TranslateOnly | OverlayMode::Separate => OverlayMode::Bilingual,
                };
                let mut s = self.state.lock();
                s.config.overlay_mode = self.mode;
                s.save_all();
            }
            OverlayToolbarAction::RecordMic => {
                let mut s = self.state.lock();
                s.config.capture_mode = AudioCaptureMode::Microphone;
                let _ = s.ui_tx.send(UiEvent::RecordToggle);
            }
            OverlayToolbarAction::RecordSpeaker => {
                let mut s = self.state.lock();
                s.config.capture_mode = AudioCaptureMode::SystemLoopback;
                let _ = s.ui_tx.send(UiEvent::RecordToggle);
            }
            OverlayToolbarAction::ToggleTranslate => {
                let mut s = self.state.lock();
                s.config.enable_translate = !s.config.enable_translate;
                s.save_all();
            }
            OverlayToolbarAction::ToggleS2s => {
                let mut s = self.state.lock();
                s.config.s2s.enabled = !s.config.s2s.enabled;
                s.save_all();
            }
            OverlayToolbarAction::ClearSubtitles => {
                self.state.lock().clear_live_subtitles();
            }
            OverlayToolbarAction::CopyOriginal => {
                let txt = self
                    .state
                    .lock()
                    .live_transcript
                    .segments
                    .last()
                    .map(|s| s.text.clone())
                    .unwrap_or_default();
                if !txt.is_empty() {
                    cx.write_to_clipboard(ClipboardItem::new_string(txt));
                }
            }
            OverlayToolbarAction::CopyTranslated => {
                let txt = self
                    .state
                    .lock()
                    .live_transcript
                    .segments
                    .last()
                    .and_then(|s| s.translated_text.clone().or_else(|| Some(s.text.clone())))
                    .unwrap_or_default();
                if !txt.is_empty() {
                    cx.write_to_clipboard(ClipboardItem::new_string(txt));
                }
            }
            OverlayToolbarAction::SourceLanguage => {
                let mut s = self.state.lock();
                let next = match s.config.source_language.as_str() {
                    "auto" => "en",
                    "en" => "ja",
                    "ja" => "id",
                    "id" => "zh",
                    _ => "auto",
                };
                s.config.source_language = next.into();
                s.save_all();
            }
            OverlayToolbarAction::TargetLanguage => {
                let mut s = self.state.lock();
                let next = match s.config.target_language.as_str() {
                    "en" => "ja",
                    "ja" => "id",
                    "id" => "zh",
                    "zh" => "ko",
                    _ => "en",
                };
                s.config.target_language = next.into();
                s.save_all();
            }
            OverlayToolbarAction::SwapLanguages => {
                let mut s = self.state.lock();
                if s.config.source_language != "auto" {
                    let cfg = &mut s.config;
                    std::mem::swap(&mut cfg.source_language, &mut cfg.target_language);
                    s.save_all();
                }
            }
            OverlayToolbarAction::ToggleClickThrough => {
                let mut s = self.state.lock();
                s.config.overlay.click_through = !s.config.overlay.click_through;
                let (top, ct) = (s.config.overlay.always_on_top, s.config.overlay.click_through);
                s.save_all();
                apply_overlay_window_flags(window, top, ct);
            }
            OverlayToolbarAction::TogglePin => {
                let mut s = self.state.lock();
                s.config.overlay.always_on_top = !s.config.overlay.always_on_top;
                let (top, ct) = (s.config.overlay.always_on_top, s.config.overlay.click_through);
                s.save_all();
                apply_overlay_window_flags(window, top, ct);
            }
            OverlayToolbarAction::LockPosition => {
                let mut s = self.state.lock();
                s.config.overlay.lock_position = !s.config.overlay.lock_position;
                s.save_all();
            }
            OverlayToolbarAction::OpenMainWindow => {
                self.state.lock().set_notice(InfoSeverity::Info, "Main window focused.");
            }
            OverlayToolbarAction::OpenSettings => {
                let _ = self
                    .state
                    .lock()
                    .ui_tx
                    .send(UiEvent::OpenSettingsSection(SettingsSection::Overlays));
            }
            OverlayToolbarAction::HideOverlay => {
                window.remove_window();
                return;
            }
            OverlayToolbarAction::RunCustomTask { task_id } => {
                let _ = self
                    .state
                    .lock()
                    .ui_tx
                    .send(UiEvent::RunCustomTask(task_id.clone()));
            }
        }
        cx.notify();
    }

    fn render_toolbar_item(
        &self,
        t: FluentTheme,
        item: &OverlayToolbarItem,
        is_recording: bool,
        capture_mode: AudioCaptureMode,
        src_lang: &str,
        tgt_lang: &str,
        s2s_on: bool,
        always_on_top: bool,
        click_through: bool,
        lock_pos: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        match &item.action {
            OverlayToolbarAction::FlexibleSpacer => div().flex_1().into_any_element(),
            OverlayToolbarAction::DividerLine => {
                div().w(px(1.0)).h(px(18.0)).mx(px(2.0)).bg(t.border_control).into_any_element()
            }
            _ => {
                let active = match &item.action {
                    OverlayToolbarAction::ModeSwitch => true,
                    OverlayToolbarAction::RecordMic => {
                        is_recording && capture_mode == AudioCaptureMode::Microphone
                    }
                    OverlayToolbarAction::RecordSpeaker => {
                        is_recording && capture_mode == AudioCaptureMode::SystemLoopback
                    }
                    OverlayToolbarAction::ToggleS2s => s2s_on,
                    OverlayToolbarAction::TogglePin => always_on_top,
                    OverlayToolbarAction::ToggleClickThrough => click_through,
                    OverlayToolbarAction::LockPosition => lock_pos,
                    _ => false,
                };

                let label_text: String = match &item.action {
                    OverlayToolbarAction::ModeSwitch => match self.mode {
                        OverlayMode::Bilingual => "Bilingual".into(),
                        OverlayMode::TranscribeOnly => "Original".into(),
                        OverlayMode::TranslateOnly => "Translated".into(),
                        OverlayMode::Separate => "Separate".into(),
                    },
                    OverlayToolbarAction::SourceLanguage => language_display(src_lang),
                    OverlayToolbarAction::TargetLanguage => language_display(tgt_lang),
                    _ => item.label.clone(),
                };

                let bg_col = if !item.bg_color_hex.is_empty() {
                    parse_hex_color(&item.bg_color_hex, t.bg_control)
                } else if active {
                    t.accent
                } else {
                    t.bg_control
                };
                let fg_col = if !item.fg_color_hex.is_empty() {
                    parse_hex_color(&item.fg_color_hex, t.text_primary)
                } else if active {
                    t.accent_text
                } else {
                    t.text_primary
                };

                let action = item.action.clone();
                let tip = item.label.clone();
                let btn = div()
                    .id(SharedString::from(format!("ov-tb-{}", item.id)))
                    .h(px(26.0))
                    .px(if item.show_text { px(8.0) } else { px(6.0) })
                    .when(item.expand, |d| d.flex_1())
                    .rounded(px(5.0))
                    .bg(bg_col)
                    .border_1()
                    .border_color(if active { t.accent } else { t.border_control })
                    .flex()
                    .items_center()
                    .justify_center()
                    .gap(px(5.0))
                    .cursor_pointer()
                    .hover(move |s| s.opacity(0.9))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.context_menu_pos = None;
                        this.execute_toolbar_action(&action, window, cx);
                    }))
                    .child(fluent_icon(&item.icon, 13.0, fg_col))
                    .when(item.show_text, |d| {
                        d.child(
                            div()
                                .text_size(px(11.0))
                                .font_weight(if active {
                                    FontWeight::SEMIBOLD
                                } else {
                                    FontWeight::MEDIUM
                                })
                                .text_color(fg_col)
                                .whitespace_nowrap()
                                .child(label_text),
                        )
                    });
                with_fluent_tooltip(btn, t, tip, false).into_any_element()
            }
        }
    }
}

impl Render for SubtitleOverlayWindow {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (
            theme_mode,
            overlay_cfg,
            toolbar_items,
            segments,
            speakers,
            is_recording,
            capture_mode,
            src_lang,
            tgt_lang,
            s2s_on,
        ) = {
            let s = self.state.lock();
            let max_lines = s.config.overlay.max_visible_lines.max(1);
            let total = s.live_transcript.segments.len();
            let slice = s.live_transcript.segments[total.saturating_sub(max_lines)..].to_vec();
            (
                s.config.theme,
                s.config.overlay.clone(),
                s.overlay_toolbar.clone(),
                slice,
                s.live_transcript.speakers.clone(),
                s.is_recording,
                s.config.capture_mode,
                s.config.source_language.clone(),
                s.config.target_language.clone(),
                s.config.s2s.enabled,
            )
        };
        let t = FluentTheme::from_mode(theme_mode);
        apply_overlay_window_flags(window, overlay_cfg.always_on_top, overlay_cfg.click_through);

        let fill_alpha = if self.hovered {
            overlay_cfg.hover_opacity
        } else {
            overlay_cfg.opacity
        }
        .clamp(0.0, 1.0);
        let bg_base = parse_hex_color(&overlay_cfg.background_hex, rgb(0x141414));
        let bg = Rgba { a: fill_alpha, ..bg_base };
        let border_base = parse_hex_color(&overlay_cfg.border_color_hex, t.accent);
        let border_col = Rgba {
            a: overlay_cfg.border_opacity.clamp(0.05, 1.0),
            ..border_base
        };
        let tc_color = parse_hex_color(&overlay_cfg.text_color_hex, rgb(0xffffff));
        let tl_color = parse_hex_color(&overlay_cfg.translated_color_hex, t.accent);

        // Build customizable multi-row toolbar (Rows 1..=4)
        let show_tb = overlay_cfg.show_toolbar
            && (!overlay_cfg.show_controls_on_hover || self.hovered || self.context_menu_pos.is_some());
        let mut tb_rows = div()
            .rounded(px(7.0))
            .bg(rgba(0x1c1c1ef0))
            .border_1()
            .border_color(t.border_control)
            .px(px(6.0))
            .py(px(5.0))
            .flex()
            .flex_col()
            .gap(px(4.0))
            .shadow_md();

        for row_num in 1u8..=4u8 {
            let items_in_row: Vec<&OverlayToolbarItem> = toolbar_items
                .iter()
                .filter(|it| it.enabled && it.row == row_num)
                .collect();
            if items_in_row.is_empty() {
                continue;
            }
            let mut r = div().flex().items_center().gap(px(4.0));
            for it in items_in_row {
                r = r.child(self.render_toolbar_item(
                    t,
                    it,
                    is_recording,
                    capture_mode,
                    &src_lang,
                    &tgt_lang,
                    s2s_on,
                    overlay_cfg.always_on_top,
                    overlay_cfg.click_through,
                    overlay_cfg.lock_position,
                    cx,
                ));
            }
            tb_rows = tb_rows.child(r);
        }

        // Subtitle lines region
        let mut lines = div().flex().flex_col().gap(px(6.0)).flex_1().overflow_hidden();
        if segments.is_empty() {
            lines = lines.child(
                div()
                    .text_sm()
                    .text_color(rgba(0xffffff99))
                    .child("Live subtitles appear here · Right-click anywhere for options"),
            );
        } else {
            for seg in segments {
                let speaker_badge = seg.speaker_id.as_ref().and_then(|sid| {
                    if !overlay_cfg.show_speaker_badges {
                        return None;
                    }
                    let sp = speakers.iter().find(|x| &x.id == sid);
                    let name = sp.map(|x| x.display_name.clone()).unwrap_or_else(|| sid.clone());
                    let color = sp
                        .map(|x| parse_hex_color(&x.color_hex, t.accent))
                        .unwrap_or(t.accent);
                    Some(badge(Rgba { a: 0.25, ..color }, color, name))
                });
                let mut row = div().flex().flex_col().gap(px(2.0));
                if !matches!(self.mode, OverlayMode::TranslateOnly) {
                    let mut tc_line = div().flex().items_center().gap(px(6.0));
                    if let Some(b) = speaker_badge {
                        tc_line = tc_line.child(b);
                    }
                    tc_line = tc_line.child(
                        div()
                            .text_size(px(overlay_cfg.font_size))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(tc_color)
                            .child(seg.text.clone()),
                    );
                    row = row.child(tc_line);
                }
                if !matches!(self.mode, OverlayMode::TranscribeOnly) {
                    if let Some(tl) = seg.translated_text {
                        if !tl.trim().is_empty() {
                            row = row.child(
                                div()
                                    .text_size(px((overlay_cfg.font_size - 1.0).max(12.0)))
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(tl_color)
                                    .child(tl),
                            );
                        }
                    }
                }
                lines = lines.child(row);
            }
        }

        // Right-click context menu matching Screen Translate Image #3
        let ctx_menu = self.context_menu_pos.map(|pos| {
            let menu_row = |id: &'static str,
                            checked: Option<bool>,
                            label: String,
                            on_click: Box<dyn Fn(&ClickEvent, &mut Window, &mut App)>| {
                div()
                    .id(id)
                    .px(px(10.0))
                    .py(px(5.0))
                    .rounded(px(4.0))
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .cursor_pointer()
                    .hover(move |s| s.bg(t.bg_control_hover))
                    .on_click(move |ev, win, app| on_click(ev, win, app))
                    .child(div().w(px(14.0)).when(checked == Some(true), |d| {
                        d.child(fluent_icon("check", 12.0, t.accent))
                    }))
                    .child(div().text_xs().text_color(t.text_primary).child(label))
            };

            deferred(
                div()
                    .absolute()
                    .left(pos.x.min(px(560.0)))
                    .top(pos.y.min(px(20.0)))
                    .w(px(240.0))
                    .rounded(px(7.0))
                    .bg(t.bg_popup)
                    .border_1()
                    .border_color(t.border_control)
                    .shadow_lg()
                    .p(px(4.0))
                    .flex()
                    .flex_col()
                    .gap(px(1.0))
                    .child(menu_row(
                        "ctx-hover-ctrl",
                        Some(overlay_cfg.show_controls_on_hover),
                        "Show Controls on Hover".into(),
                        Box::new(cx.listener(|this, _, _, cx| {
                            let mut s = this.state.lock();
                            s.config.overlay.show_controls_on_hover =
                                !s.config.overlay.show_controls_on_hover;
                            s.save_all();
                            this.context_menu_pos = None;
                            cx.notify();
                        })),
                    ))
                    .child(menu_row(
                        "ctx-clickthrough",
                        Some(overlay_cfg.click_through),
                        "Click-through (pass clicks)".into(),
                        Box::new(cx.listener(|this, _, win, cx| {
                            this.execute_toolbar_action(
                                &OverlayToolbarAction::ToggleClickThrough,
                                win,
                                cx,
                            );
                            this.context_menu_pos = None;
                        })),
                    ))
                    .child(menu_row(
                        "ctx-lock",
                        Some(overlay_cfg.lock_position),
                        "Lock Position & Size".into(),
                        Box::new(cx.listener(|this, _, win, cx| {
                            this.execute_toolbar_action(&OverlayToolbarAction::LockPosition, win, cx);
                            this.context_menu_pos = None;
                        })),
                    ))
                    .child(menu_row(
                        "ctx-pin",
                        Some(overlay_cfg.always_on_top),
                        "Pinned (Frameless)".into(),
                        Box::new(cx.listener(|this, _, win, cx| {
                            this.execute_toolbar_action(&OverlayToolbarAction::TogglePin, win, cx);
                            this.context_menu_pos = None;
                        })),
                    ))
                    .child(div().my(px(3.0)).h(px(1.0)).bg(t.border_subtle))
                    .child(menu_row(
                        "ctx-idle-op",
                        None,
                        format!("Idle Fill Opacity ({:.0}%)  [+15%]", overlay_cfg.opacity * 100.0),
                        Box::new(cx.listener(|this, _, _, cx| {
                            let mut s = this.state.lock();
                            let next = s.config.overlay.opacity + 0.15;
                            s.config.overlay.opacity = if next > 1.0 { 0.0 } else { next };
                            s.save_all();
                            cx.notify();
                        })),
                    ))
                    .child(menu_row(
                        "ctx-border-op",
                        None,
                        format!(
                            "Border Opacity ({:.0}%)  [+20%]",
                            overlay_cfg.border_opacity * 100.0
                        ),
                        Box::new(cx.listener(|this, _, _, cx| {
                            let mut s = this.state.lock();
                            let next = s.config.overlay.border_opacity + 0.20;
                            s.config.overlay.border_opacity = if next > 1.0 { 0.1 } else { next };
                            s.save_all();
                            cx.notify();
                        })),
                    ))
                    .child(div().my(px(3.0)).h(px(1.0)).bg(t.border_subtle))
                    .child(menu_row(
                        "ctx-cust-tb",
                        None,
                        "Customize Toolbar...".into(),
                        Box::new(cx.listener(|this, _, _, cx| {
                            let _ = this
                                .state
                                .lock()
                                .ui_tx
                                .send(UiEvent::OpenSettingsSection(SettingsSection::OverlayToolbar));
                            this.context_menu_pos = None;
                            cx.notify();
                        })),
                    ))
                    .child(menu_row(
                        "ctx-settings",
                        None,
                        "Overlay Settings".into(),
                        Box::new(cx.listener(|this, _, _, cx| {
                            let _ = this
                                .state
                                .lock()
                                .ui_tx
                                .send(UiEvent::OpenSettingsSection(SettingsSection::Overlays));
                            this.context_menu_pos = None;
                            cx.notify();
                        })),
                    ))
                    .child(menu_row(
                        "ctx-close",
                        None,
                        "Close Overlay".into(),
                        Box::new(|_, win, _| win.remove_window()),
                    )),
            )
            .with_priority(20)
        });

        div()
            .id("overlay-root")
            .relative()
            .size_full()
            .flex()
            .flex_col()
            .gap(px(6.0))
            .on_hover(cx.listener(|this, hovered: &bool, _, cx| {
                this.hovered = *hovered;
                cx.notify();
            }))
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(|this, ev: &MouseDownEvent, _, cx| {
                    this.context_menu_pos = Some(ev.position);
                    cx.notify();
                }),
            )
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    if this.context_menu_pos.is_some() {
                        this.context_menu_pos = None;
                        cx.notify();
                    }
                }),
            )
            // Customizable Floating Multi-Row Toolbar
            .when(show_tb, |d| d.child(tb_rows))
            // Translucent Subtitle Frame
            .child(
                div()
                    .flex_1()
                    .rounded(px(8.0))
                    .bg(bg)
                    .border_2()
                    .border_color(border_col)
                    .px(px(16.0))
                    .py(px(12.0))
                    .flex()
                    .flex_col()
                    .child(lines),
            )
            .when_some(ctx_menu, |d, m| d.child(m))
    }
}

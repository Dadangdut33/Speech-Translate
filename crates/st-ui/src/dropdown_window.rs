use crate::fluent::*;
use crate::platform::{apply_overlay_window_flags, get_window_screen_rect_logical};
use crate::state::AppState;
use crate::text_input::FluentTextInput;
use gpui::prelude::FluentBuilder;
use gpui::*;
use parking_lot::Mutex;
use std::sync::Arc;

#[derive(Clone)]
pub struct DropdownOption {
    pub id: String,
    pub label: String,
    pub subtitle: Option<String>,
    pub selected: bool,
}

impl DropdownOption {
    pub fn simple(id: impl Into<String>, label: impl Into<String>, selected: bool) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            subtitle: None,
            selected,
        }
    }

    pub fn with_sub(
        id: impl Into<String>,
        label: impl Into<String>,
        subtitle: impl Into<String>,
        selected: bool,
    ) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            subtitle: Some(subtitle.into()),
            selected,
        }
    }
}

pub struct DropdownRequest {
    pub screen_origin: Point<Pixels>,
    pub width: f32,
    pub max_height: f32,
    pub searchable: bool,
    pub options: Vec<DropdownOption>,
    pub on_select: Arc<dyn Fn(String) + 'static>,
}

/// Computes exact screen-space anchor right below a clicked trigger in a GPUI window.
pub fn popup_anchor_below_click(window: &Window, click_pos: Point<Pixels>, width: f32) -> Point<Pixels> {
    if let Some((wx, wy, _, _)) = get_window_screen_rect_logical(window) {
        let sx = (wx + f32::from(click_pos.x) - width * 0.25).max(8.0);
        let sy = (wy + f32::from(click_pos.y) + 18.0).max(8.0);
        point(px(sx), px(sy))
    } else {
        let wb = window.bounds();
        point(
            (wb.origin.x + click_pos.x - px(width * 0.25)).max(px(8.0)),
            (wb.origin.y + click_pos.y + px(18.0)).max(px(8.0)),
        )
    }
}

/// True separate OS Popup Window for ComboBox dropdowns.
/// Extends freely outside parent windows so menus are NEVER clipped by window edges or scroll areas!
pub struct DropdownPopupWindow {
    state: Arc<Mutex<AppState>>,
    options: Vec<DropdownOption>,
    searchable: bool,
    search_input: Entity<FluentTextInput>,
    on_select: Arc<dyn Fn(String) + 'static>,
    focus_handle: FocusHandle,
    had_focus: bool,
}

impl DropdownPopupWindow {
    pub fn close(state: &Arc<Mutex<AppState>>, cx: &mut App) {
        if let Some(h) = state.lock().dropdown_popup_win.take() {
            let _ = h.update(cx, |_, win, _| win.remove_window());
        }
    }

    pub fn open(state: Arc<Mutex<AppState>>, req: DropdownRequest, cx: &mut App) {
        // Close any existing dropdown popup first
        Self::close(&state, cx);

        let item_count = req.options.len().max(1);
        let search_h = if req.searchable { 42.0 } else { 0.0 };
        let desired_h = (item_count as f32 * 30.0 + search_h + 14.0).clamp(56.0, req.max_height);
        let width = req.width.clamp(160.0, 480.0);

        let bounds = Bounds::new(req.screen_origin, size(px(width), px(desired_h)));
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            titlebar: None,
            window_background: WindowBackgroundAppearance::Transparent,
            kind: WindowKind::PopUp,
            focus: true,
            show: true,
            is_movable: false,
            is_resizable: false,
            ..Default::default()
        };

        let st = Arc::clone(&state);
        let opts = req.options;
        let searchable = req.searchable;
        let on_select = req.on_select;

        cx.open_window(options, move |window, cx| {
            st.lock().dropdown_popup_win = Some(window.window_handle());
            apply_overlay_window_flags(window, true, false);
            window.activate_window();

            cx.new(|cx| {
                let st_drop = Arc::clone(&st);
                cx.on_release(move |_: &mut DropdownPopupWindow, _| {
                    st_drop.lock().dropdown_popup_win = None;
                })
                .detach();

                let search_input =
                    cx.new(|cx| FluentTextInput::new("", "Search...", false, cx));
                let fh = cx.focus_handle();
                if searchable {
                    let sfh = search_input.read(cx).focus_handle(cx);
                    window.focus(&sfh, cx);
                } else {
                    window.focus(&fh, cx);
                }

                // Auto-dismiss when the popup window loses OS activation (user clicked outside!)
                let st_blur = Arc::clone(&st);
                cx.observe_window_activation(window, move |this, win, _cx| {
                    if win.is_window_active() {
                        this.had_focus = true;
                    } else if this.had_focus {
                        st_blur.lock().dropdown_popup_win = None;
                        win.remove_window();
                    }
                })
                .detach();

                DropdownPopupWindow {
                    state: st,
                    options: opts,
                    searchable,
                    search_input,
                    on_select,
                    focus_handle: fh,
                    had_focus: false,
                }
            })
        })
        .detach();
    }
}

impl Render for DropdownPopupWindow {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme_mode = self.state.lock().config.theme;
        let t = FluentTheme::from_mode(theme_mode);
        self.search_input
            .update(cx, |inp, _| inp.set_theme_mode(theme_mode));

        let q = self.search_input.read(cx).value().trim().to_lowercase();
        let filtered: Vec<&DropdownOption> = self
            .options
            .iter()
            .filter(|o| {
                q.is_empty()
                    || o.label.to_lowercase().contains(&q)
                    || o.id.to_lowercase().contains(&q)
                    || o.subtitle
                        .as_deref()
                        .map(|s| s.to_lowercase().contains(&q))
                        .unwrap_or(false)
            })
            .collect();

        let mut list = div().flex().flex_col().gap(px(2.0));
        if filtered.is_empty() {
            list = list.child(
                div()
                    .px(px(10.0))
                    .py(px(10.0))
                    .text_xs()
                    .text_color(t.text_muted)
                    .child("No matching options"),
            );
        } else {
            for (idx, opt) in filtered.iter().enumerate() {
                let id_val = opt.id.clone();
                let is_sel = opt.selected;
                list = list.child(
                    div()
                        .id(SharedString::from(format!("ddwin-opt-{idx}")))
                        .relative()
                        .px(px(10.0))
                        .py(px(6.0))
                        .rounded(px(4.0))
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap(px(8.0))
                        .cursor_pointer()
                        .when(is_sel, |d| d.bg(t.bg_control))
                        .hover(move |s| s.bg(t.bg_control_hover))
                        .on_click(cx.listener(move |this, _, win, _| {
                            (this.on_select)(id_val.clone());
                            let mut s = this.state.lock();
                            s.dropdown_popup_win = None;
                            s.notify_ui();
                            win.remove_window();
                        }))
                        .when(is_sel, |d| {
                            d.child(
                                div()
                                    .absolute()
                                    .left(px(1.0))
                                    .top(px(6.0))
                                    .w(px(3.0))
                                    .h(px(14.0))
                                    .rounded(px(999.0))
                                    .bg(t.accent),
                            )
                        })
                        .child(
                            div()
                                .flex_1()
                                .min_w(px(0.0))
                                .text_xs()
                                .text_color(if is_sel { t.text_primary } else { t.text_secondary })
                                .font_weight(if is_sel {
                                    FontWeight::SEMIBOLD
                                } else {
                                    FontWeight::NORMAL
                                })
                                .child(opt.label.clone()),
                        )
                        .when_some(opt.subtitle.clone(), |d, sub| {
                            d.child(
                                div()
                                    .flex_shrink_0()
                                    .text_size(px(10.5))
                                    .text_color(t.text_muted)
                                    .child(sub),
                            )
                        }),
                );
            }
        }

        div()
            .id("ddwin-root")
            .track_focus(&self.focus_handle)
            .size_full()
            .rounded(px(8.0))
            .bg(t.bg_popup)
            .border_1()
            .border_color(t.border_control)
            .p(px(5.0))
            .flex()
            .flex_col()
            .gap(px(4.0))
            .on_key_down(cx.listener(|this, ev: &KeyDownEvent, win, _| {
                if ev.keystroke.key.eq_ignore_ascii_case("escape") {
                    this.state.lock().dropdown_popup_win = None;
                    win.remove_window();
                }
            }))
            .when(self.searchable, |d| {
                d.child(
                    div()
                        .pb(px(4.0))
                        .border_b_1()
                        .border_color(t.border_subtle)
                        .child(self.search_input.clone()),
                )
            })
            .child(
                div()
                    .id("ddwin-scroll")
                    .flex_1()
                    .min_h(px(0.0))
                    .overflow_y_scroll()
                    .child(list),
            )
    }
}

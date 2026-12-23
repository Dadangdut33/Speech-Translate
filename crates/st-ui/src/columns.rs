//! Shared width state for the settings tables. One column absorbs spare space.
use crate::{app_view::SpeechTranslateApp, fluent::FluentTheme};
use gpui::{prelude::FluentBuilder, *};
use std::collections::HashMap;

pub trait ColumnOwner: Sized + 'static {
    fn table_columns(&mut self) -> &mut Columns;
}
impl ColumnOwner for SpeechTranslateApp {
    fn table_columns(&mut self) -> &mut Columns {
        &mut self.columns
    }
}
type Key = (&'static str, usize);
#[derive(Default)]
pub struct Columns {
    widths: HashMap<Key, f32>,
    drag: Option<Drag>,
}
#[derive(Clone, Copy)]
struct Drag {
    key: Key,
    start: f32,
    width: f32,
    min: f32,
    sign: f32,
}
impl Columns {
    pub fn move_to(&mut self, ev: &MouseMoveEvent) -> bool {
        if ev.pressed_button != Some(MouseButton::Left) {
            self.release();
            return false;
        }
        let Some(d) = self.drag else { return false };
        self.widths.insert(
            d.key,
            (d.width + (f32::from(ev.position.x) - d.start) * d.sign).clamp(d.min, 760.),
        );
        true
    }
    pub fn release(&mut self) {
        self.drag = None;
    }
    pub fn table<const N: usize>(
        &self,
        name: &'static str,
        flex: usize,
        defaults: [(f32, f32); N],
    ) -> Table<N> {
        Table {
            name,
            flex,
            widths: std::array::from_fn(|i| {
                self.widths
                    .get(&(name, i))
                    .copied()
                    .unwrap_or(defaults[i].0)
            }),
            min: defaults.map(|v| v.1),
        }
    }
}
pub struct Table<const N: usize> {
    name: &'static str,
    flex: usize,
    widths: [f32; N],
    min: [f32; N],
}
impl<const N: usize> Table<N> {
    pub fn width(&self, i: usize) -> Pixels {
        px(self.widths[i])
    }
    pub fn cell(&self, i: usize) -> Div {
        if self.flex == i {
            div().flex_1().min_w(px(self.min[i]))
        } else {
            div().w(self.width(i)).flex_shrink_0()
        }
    }
    pub fn header<V: ColumnOwner>(
        &self,
        t: FluentTheme,
        cx: &mut Context<V>,
        titles: [SharedString; N],
    ) -> Vec<Div> {
        let name = self.name;
        titles
            .into_iter()
            .enumerate()
            .map(|(i, title)| {
                self.cell(i)
                    .relative()
                    .child(
                        div()
                            .text_ellipsis()
                            .whitespace_nowrap()
                            .overflow_hidden()
                            .child(title),
                    )
                    .when(i + 1 < N, |d| {
                        // Before the stretch column the divider moves its left cell.
                        // After it the right cell moves and the table stays aligned.
                        let (col, sign) = if i < self.flex { (i, 1.) } else { (i + 1, -1.) };
                        let key = (name, col);
                        let width = self.widths[col];
                        let min = self.min[col];
                        d.child(
                            div()
                                .id((name, i))
                                .debug_selector(move || format!("resize-{name}-{i}").into())
                                .absolute()
                                .right(px(-8.))
                                .top(px(-4.))
                                .bottom(px(-4.))
                                .w(px(8.))
                                .cursor(CursorStyle::ResizeLeftRight)
                                .flex()
                                .justify_center()
                                .hover(move |d| d.bg(t.accent.opacity(0.35)))
                                .child(div().w(px(1.)).h_full().bg(t.border_control))
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(move |this, ev: &MouseDownEvent, _, cx| {
                                        cx.stop_propagation();
                                        if ev.click_count >= 2 {
                                            this.table_columns().release();
                                            this.table_columns().widths.remove(&key);
                                        } else {
                                            this.table_columns().drag = Some(Drag {
                                                key,
                                                start: ev.position.x.into(),
                                                width,
                                                min,
                                                sign,
                                            });
                                        }
                                        cx.notify();
                                    }),
                                ),
                        )
                    })
            })
            .collect()
    }
}

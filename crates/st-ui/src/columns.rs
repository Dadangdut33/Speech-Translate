//! Shared width state and sortable headers for settings tables, built on `gpui-fluent-widgets`.
use crate::app_view::SpeechTranslateApp;
use crate::fluent::FluentTheme;
use gpui::prelude::FluentBuilder;
use gpui::*;
pub use gpui_fluent_widgets::{ColumnOwner, Columns, Table};
use std::cmp::Ordering;

impl ColumnOwner for SpeechTranslateApp {
    fn table_columns(&mut self) -> &mut Columns {
        &mut self.columns
    }
}

/// Apply an ascending/descending flag to a natural comparison result.
pub fn apply_sort_dir(ord: Ordering, asc: bool) -> Ordering {
    if asc { ord } else { ord.reverse() }
}

/// Case-insensitive text comparison with stable tie-breaking.
pub fn cmp_ci(a: &str, b: &str) -> Ordering {
    a.to_lowercase()
        .cmp(&b.to_lowercase())
        .then_with(|| a.cmp(b))
}

/// Build table header cells with click-to-sort cycling (`Asc -> Desc -> Off`) while keeping
/// `gpui_fluent_widgets::Table` column resize dividers intact.
pub fn sortable_header<const N: usize>(
    table: &Table<N>,
    table_id: &'static str,
    t: FluentTheme,
    active_sort: Option<(usize, bool)>,
    cols: [(&str, bool); N],
    reset_page: impl Fn(&mut crate::state::AppState) + Clone + 'static,
    cx: &mut Context<SpeechTranslateApp>,
) -> Vec<AnyElement> {
    let labels: [SharedString; N] = std::array::from_fn(|i| {
        let (title, sortable) = cols[i];
        if !sortable {
            SharedString::from(title.to_string())
        } else if active_sort == Some((i, true)) {
            SharedString::from(format!("{title} ↑"))
        } else if active_sort == Some((i, false)) {
            SharedString::from(format!("{title} ↓"))
        } else {
            SharedString::from(title.to_string())
        }
    });

    table
        .header(t, cx, labels)
        .into_iter()
        .enumerate()
        .map(|(i, cell)| {
            let (_, sortable) = cols[i];
            if !sortable {
                return cell.into_any_element();
            }
            let is_sorted = matches!(active_sort, Some((col, _)) if col == i);
            let reset_cb = reset_page.clone();
            let debug_id = format!("sort-{table_id}-{i}");
            cell.id(SharedString::from(debug_id.clone()))
                .debug_selector(move || debug_id.clone())
                .cursor_pointer()
                .rounded(px(3.0))
                .when(is_sorted, |d| d.text_color(t.accent))
                .hover(move |s| s.text_color(t.text_primary))
                .on_click(cx.listener(move |this, _, _, cx| {
                    let mut s = this.state.lock();
                    let next = match s.table_sorts.get(table_id).copied() {
                        Some((col, true)) if col == i => Some((i, false)),
                        Some((col, false)) if col == i => None,
                        _ => Some((i, true)),
                    };
                    if let Some(val) = next {
                        s.table_sorts.insert(table_id, val);
                    } else {
                        s.table_sorts.remove(table_id);
                    }
                    reset_cb(&mut s);
                    drop(s);
                    cx.notify();
                }))
                .into_any_element()
        })
        .collect()
}

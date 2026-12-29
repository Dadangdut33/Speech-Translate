//! Directional Argos packs, grouped by source language in the shared data table.
use super::*;
use gpui_fluent_widgets::components::data_table::{
    DataColumnKind, DataTableColumn, DataTableEvent, DataTableRow, FluentDataTable, TableDensity,
};

fn create_table(t: FluentTheme, cx: &mut Context<SpeechTranslateApp>) -> Entity<FluentDataTable> {
    let table = cx.new(|cx| {
        let mut table = FluentDataTable::new(
            t,
            vec![
                DataTableColumn::new("source", "From", 220.),
                DataTableColumn::new("target", "To", 220.),
                DataTableColumn::new("status", "Status", 136.).kind(DataColumnKind::Badge),
            ],
            vec![],
            cx,
        );
        table.set_group_by(Some(0), cx);
        table.show_row_actions = false;
        table.expandable = false;
        table.virtualized = false;
        table.page_size = 100;
        table.body_height_px = 360.;
        table.density = TableDensity::Compact;
        table.show_footer = false;
        table
    });
    cx.subscribe(&table, |app, _, event: &DataTableEvent, cx| {
        match event {
            DataTableEvent::SelectionChanged(_) => cx.notify(),
            // The shared bulk toolbar can delete local rows. The pack index is read-only.
            DataTableEvent::RowsDeleted(_) => {
                app.argos_rows.clear();
                app.state.lock().set_notice(
                    InfoSeverity::Info,
                    "The Argos catalog is read-only. No packs were removed.",
                );
                cx.notify();
            }
            _ => {}
        }
    })
    .detach();
    table
}

fn download(app: &SpeechTranslateApp, items: Vec<Pack>) {
    if items.is_empty() {
        return;
    }
    if items.len() == 1 {
        run(app, Action::Download(items));
        return;
    }
    let weak = Arc::downgrade(&app.state);
    app.state.lock().request_confirm(
        format!("Download {} Argos language packs?", items.len()),
        "Installed packs are skipped. Downloading the full catalog can use several gigabytes. You can cancel the queue without losing completed packs.",
        "Download", false,
        move |s| {
            if let Some(state) = weak.upgrade() {
                start(s, state, Action::Download(items.clone()));
            }
        },
    );
}

pub(super) fn render(
    app: &mut SpeechTranslateApp,
    t: FluentTheme,
    ready: bool,
    busy: bool,
    refresh: Stateful<Div>,
    cx: &mut Context<SpeechTranslateApp>,
) -> Div {
    let (installed_only, packs) = {
        let s = app.state.lock();
        (s.argos_installed_only, s.argos_catalog.packs.clone())
    };
    let installed = packs.iter().filter(|p| p.installed).count();
    let rows: Vec<_> = packs
        .iter()
        .filter(|p| !installed_only || p.installed)
        .map(|p| {
            (
                p.id(),
                vec![
                    format!("{} ({})", p.from_name, p.from_code),
                    format!("{} ({})", p.to_name, p.to_code),
                    if p.installed {
                        "Installed"
                    } else {
                        "Available"
                    }
                    .to_owned(),
                ],
            )
        })
        .collect();
    let table = app
        .argos_table
        .get_or_insert_with(|| create_table(t, cx))
        .clone();
    // set_rows clears the selection, filters' page and expansion state.
    if app.argos_rows != rows {
        table.update(cx, |table, cx| {
            table.set_rows(
                rows.iter()
                    .map(|(id, cells)| DataTableRow::new(id.clone(), cells.clone()))
                    .collect(),
                cx,
            )
        });
        app.argos_rows = rows;
    }
    let theme = (t.bg_window, t.accent);
    if app.argos_theme != Some(theme) {
        table.update(cx, |table, cx| table.set_theme(t, cx));
        app.argos_theme = Some(theme);
    }
    let selected = table
        .read(cx)
        .selected_ids()
        .into_iter()
        .collect::<std::collections::HashSet<_>>();
    let pair = packs
        .iter()
        .find(|p| selected.len() == 1 && p.installed && selected.contains(&p.id()))
        .map(Pack::id);
    let total = packs.len();
    let items: Vec<_> = packs
        .into_iter()
        .filter(|p| !p.installed && selected.contains(&p.id()))
        .collect();
    let count = items.len();
    let download_btn = guarded_btn(
        t,
        "argos-download-selected",
        true,
        ActionGuard::check(
            ready && !busy && count > 0,
            "Download the selected missing language packs",
            if busy {
                "Setup in progress"
            } else if !ready {
                "Install the runtime first"
            } else {
                "Select an available language pack"
            },
        ),
        cx.listener(move |this, _, _, cx| {
            download(this, items.clone());
            cx.notify();
        }),
    )
    .debug_selector(|| "argos-download-selected".into())
    .child(fluent_icon("download", 13., t.accent_text))
    .child(format!("Download selected ({count})"));
    let use_btn = guarded_btn(
        t,
        "argos-use-pair",
        false,
        ActionGuard::check(
            ready && !busy && pair.is_some(),
            "Activate Argos with this language pair",
            if busy {
                "Setup in progress"
            } else if !ready {
                "Install the runtime first"
            } else {
                "Select one installed language pair"
            },
        ),
        cx.listener(move |this, _, _, cx| {
            if let Some(id) = &pair {
                select(&mut this.state.lock(), id.clone(), true);
            }
            cx.notify();
        }),
    )
    .debug_selector(|| "argos-use-pair".into())
    .child("Use pair");
    let filter = div()
        .id("argos-installed")
        .debug_selector(|| "argos-installed".into())
        .cursor_pointer()
        .on_click(cx.listener(move |this, _, _, cx| {
            this.state.lock().argos_installed_only = !installed_only;
            cx.notify();
        }))
        .child(fluent_checkbox(t, installed_only, "Installed only"));
    group_box(t).flex().flex_col().gap(px(10.))
        .child(div().flex().items_center().gap(px(10.))
            .child(div().font_weight(FontWeight::SEMIBOLD).child("Language packs"))
            .child(div().text_xs().text_color(t.text_secondary).child(format!("{installed} of {total} installed")))
            .child(div().flex_1()).child(refresh))
        .child(div().flex().flex_wrap().items_center().gap(px(8.))
            .child(filter).child(div().flex_1()).child(use_btn).child(download_btn))
        .child(div().text_xs().text_color(t.text_secondary).child(
            "Click a source language to expand or collapse it. The header checkbox selects all matches across pages. Downloads skip installed packs."))
        .child(div().w_full().debug_selector(|| "argos-pack-table".into()).child(table))
}

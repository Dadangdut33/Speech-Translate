//! Use the same Fluent table primitives as STT. Paginate directions before
//! inserting expandable source headers so each page holds 25 actual packs.
use super::super::local_table as table;
use super::*;
use std::collections::HashSet;

const PAGE_SIZE: usize = 25;

fn rows(
    app: &mut SpeechTranslateApp,
    t: FluentTheme,
    packs: &[Pack],
    selected: &HashSet<String>,
    cx: &mut Context<SpeechTranslateApp>,
) -> Div {
    let (page, grouped, collapsed, sort) = {
        let s = app.state.lock();
        (
            s.argos_page,
            s.argos_group,
            s.argos_collapsed.clone(),
            s.table_sorts.get("argos-packs").copied(),
        )
    };
    let mut sorted = packs.iter().collect::<Vec<_>>();
    sorted.sort_by(|a, b| {
        let (col, asc) = sort.unwrap_or((0, true));
        let order = crate::columns::apply_sort_dir(
            match col {
                0 => a.from_name.cmp(&b.from_name),
                1 => a.to_name.cmp(&b.to_name),
                2 => a.version_key().cmp(&b.version_key()),
                _ => (a.incompatible, a.installed).cmp(&(b.incompatible, b.installed)),
            },
            asc,
        );
        let group = if grouped && col != 0 {
            a.from_name.cmp(&b.from_name)
        } else {
            std::cmp::Ordering::Equal
        };
        group.then(order).then_with(|| a.to_name.cmp(&b.to_name))
    });
    let total = sorted.len();
    let last = total.div_ceil(PAGE_SIZE).saturating_sub(1);
    let page = page.min(last);
    let cols = app.columns.table(
        "argos-packs",
        1,
        [(155., 100.), (0., 95.), (86., 65.), (150., 115.)],
    );
    let ids = packs
        .iter()
        .filter(|p| !p.incompatible)
        .map(Pack::id)
        .collect::<HashSet<_>>();
    let all = !ids.is_empty() && ids.is_subset(selected);
    let check = div()
        .id("argos-all")
        .debug_selector(|| "argos-all".into())
        .cursor_pointer()
        .w(px(24.))
        .child(fluent_checkbox(t, all, ""))
        .on_click(cx.listener(move |this, _, _, cx| {
            let mut s = this.state.lock();
            if all {
                s.argos_selected.clear();
            } else {
                s.argos_selected.clone_from(&ids);
            }
            drop(s);
            cx.notify();
        }));
    let mut out = div()
        .flex()
        .flex_col()
        .debug_selector(|| "argos-pack-table".into())
        .child(
            table::header(t)
                .child(check)
                .children(crate::columns::sortable_header(
                    &cols,
                    "argos-packs",
                    t,
                    sort,
                    [
                        ("From", true),
                        ("To", true),
                        ("Pack", true),
                        ("Status", true),
                    ],
                    |s| s.argos_page = 0,
                    cx,
                )),
        );
    if total == 0 {
        out = out.child(
            table::row(t, false)
                .child("No matching packs. Check the filters or refresh the catalog."),
        );
    }
    let mut previous: Option<&str> = None;
    for p in sorted.iter().skip(page * PAGE_SIZE).take(PAGE_SIZE) {
        let code = p.from_code.as_str();
        let folded = grouped && collapsed.contains(code);
        if grouped && previous != Some(code) {
            previous = Some(code);
            let group = code.to_owned();
            let id = format!("argos-group-{group}");
            let count = sorted
                .iter()
                .filter(|other| other.from_code == group)
                .count();
            out = out.child(
                table::row(t, false)
                    .id(SharedString::from(id.clone()))
                    .debug_selector(move || id.clone())
                    .bg(t.bg_card)
                    .cursor_pointer()
                    .hover(move |s| s.bg(t.bg_control_hover))
                    .child(fluent_icon(
                        if folded {
                            "chevron-right"
                        } else {
                            "chevron-down"
                        },
                        12.,
                        t.accent,
                    ))
                    .child(
                        div()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(format!("{} ({code})", p.from_name)),
                    )
                    .child(badge(t.bg_control, t.text_secondary, count.to_string()))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        let mut s = this.state.lock();
                        if !s.argos_collapsed.remove(&group) {
                            s.argos_collapsed.insert(group.clone());
                        }
                        drop(s);
                        cx.notify();
                    })),
            );
        }
        if folded {
            continue;
        }
        let key = p.id();
        let enabled = !p.incompatible;
        let checked = enabled && selected.contains(&key);
        let version = match &p.installed_version {
            Some(old) if p.downloadable() => format!("{old} → {}", p.package_version),
            _ if p.package_version.is_empty() => "—".to_string(),
            _ => p.package_version.clone(),
        };
        let status = if p.incompatible {
            badge(
                t.warning.opacity(0.14),
                t.warning,
                format!("Targets Argos {}", p.argos_version),
            )
        } else if p.update_available() {
            badge(t.bg_control, t.accent, "Update available")
        } else if p.installed {
            badge(t.success_bg, t.success, "Installed")
        } else if p.installed_version.is_some() {
            badge(t.warning.opacity(0.14), t.warning, "Replace pack")
        } else {
            badge(t.bg_control, t.text_secondary, "Available")
        };
        let id = format!("argos-select-{key}");
        out = out.child(
            table::row(t, false)
                .id(SharedString::from(id.clone()))
                .debug_selector(move || id.clone())
                .when(enabled, |d| d.cursor_pointer())
                .when(checked, |d| d.bg(t.accent.opacity(0.10)))
                .hover(move |s| s.bg(t.bg_control_hover))
                .on_click(cx.listener(move |this, _, _, cx| {
                    if !enabled {
                        return;
                    }
                    let mut s = this.state.lock();
                    if !s.argos_selected.remove(&key) {
                        s.argos_selected.insert(key.clone());
                    }
                    drop(s);
                    cx.notify();
                }))
                .child(
                    div()
                        .w(px(24.))
                        .when(enabled, |d| d.child(fluent_checkbox(t, checked, ""))),
                )
                .child(
                    cols.cell(0)
                        .child(format!("{} ({})", p.from_name, p.from_code)),
                )
                .child(cols.cell(1).child(format!("{} ({})", p.to_name, p.to_code)))
                .child(cols.cell(2).child(version))
                .child(cols.cell(3).child(status)),
        );
    }
    let go = |to: usize| {
        cx.listener(move |this, _, _, cx| {
            this.state.lock().argos_page = to;
            cx.notify();
        })
    };
    out.child(fluent_pagination_bar(
        t,
        "argos",
        page,
        PAGE_SIZE,
        total,
        go(0),
        go(page.saturating_sub(1)),
        go((page + 1).min(last)),
        go(last),
    ))
}

fn download(app: &SpeechTranslateApp, items: Vec<Pack>) {
    if items.is_empty() {
        return;
    }
    if items.len() == 1 && items[0].installed_version.is_none() {
        run(app, Action::Download(items));
        return;
    }
    let weak = Arc::downgrade(&app.state);
    app.state.lock().request_confirm(
        if items.len() == 1 {
            format!("Replace the {} pack?", items[0].label())
        } else {
            format!("Download {} Argos language packs?", items.len())
        },
        if items.len() == 1 {
            "This replaces the installed pack with the selected version for the active Argos runtime."
        } else {
            "Up-to-date packs are skipped. Updates replace installed versions. The full catalog can use several gigabytes. Cancelling keeps completed downloads."
        },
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
    let (installed_only, grouped, mut packs, selected) = {
        let s = app.state.lock();
        (
            s.argos_installed_only,
            s.argos_group,
            s.argos_catalog.packs.clone(),
            s.argos_selected.clone(),
        )
    };
    let total = packs.len();
    let installed = packs.iter().filter(|p| p.installed).count();
    let incompatible = packs.iter().filter(|p| p.incompatible).count();
    let query = app
        .argos_search_input
        .read(cx)
        .value()
        .trim()
        .to_lowercase();
    packs.retain(|p| {
        let text = format!("{} {}", p.id(), p.label()).to_lowercase();
        (!installed_only || p.installed || p.installed_version.is_some())
            && query.split_whitespace().all(|word| text.contains(word))
    });
    let table = rows(app, t, &packs, &selected, cx);
    let pair = packs
        .iter()
        .find(|p| selected.len() == 1 && p.installed && selected.contains(&p.id()))
        .map(Pack::id);
    let items: Vec<_> = packs
        .into_iter()
        .filter(|p| p.downloadable() && selected.contains(&p.id()))
        .collect();
    let count = items.len();
    let verb = if items.iter().any(|p| p.installed_version.is_some()) {
        "Download / update"
    } else {
        "Download selected"
    };
    let download_btn = guarded_btn(
        t,
        "argos-download-selected",
        true,
        ActionGuard::check(
            ready && !busy && count > 0,
            "Download or update the selected language packs",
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
    .child(format!("{verb} ({count})"));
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
            let mut s = this.state.lock();
            s.argos_installed_only = !installed_only;
            s.argos_page = 0;
            s.argos_selected.clear();
            drop(s);
            cx.notify();
        }))
        .child(fluent_checkbox(t, installed_only, "Installed only"));
    let group = div()
        .id("argos-group")
        .cursor_pointer()
        .debug_selector(|| "argos-group".into())
        .on_click(cx.listener(move |this, _, _, cx| {
            let mut s = this.state.lock();
            s.argos_group = !grouped;
            s.argos_page = 0;
            drop(s);
            cx.notify();
        }))
        .child(fluent_checkbox(t, grouped, "Group by source"));
    group_box(t)
        .flex()
        .flex_col()
        .gap(px(10.))
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(10.))
                .child(
                    div()
                        .font_weight(FontWeight::SEMIBOLD)
                        .child("Language packs"),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(t.text_secondary)
                        .child(format!("{installed} of {total} ready")),
                )
                .child(div().flex_1())
                .child(refresh)
                .child(use_btn)
                .child(download_btn),
        )
        .child(
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .gap(px(8.))
                .child(div().flex_1().child(app.argos_search_input.clone()))
                .child(filter)
                .child(group),
        )
        .child(div().text_xs().text_color(t.text_secondary).child(
            if incompatible > 0 {
                format!("Select all skips packs targeting newer versions ({incompatible}). Switching versions keeps installed files.")
            } else {
                "The header checkbox selects all matches across pages. Downloads skip packs that are up to date.".to_string()
            },
        ))
        .child(table)
}

//! Active setup work stays visible independently of terminal scrollback.
use super::{AppState, FluentTheme, Surface, fluent_v_scrollbar};
use crate::pages::runtimes_ui::{fmt_size_mb, install_progress_details};
use gpui::prelude::FluentBuilder;
use gpui::*;
use gpui_fluent_widgets::{
    indeterminate_progress_bar, indeterminate_progress_bar_animated, progress_bar,
};
use st_models::RuntimePackId;

pub(super) struct Job {
    title: String,
    detail: String,
    fraction: Option<f32>,
}

fn runtime_name(id: &str) -> &str {
    if id == st_models::kyutai::INSTALL_ID {
        "Kyutai CUDA"
    } else {
        RuntimePackId::from_str_id(id)
            .map(|pack| pack.display_name())
            .unwrap_or(id)
    }
}

pub(super) fn snapshot(s: &AppState) -> Vec<Job> {
    let mut jobs = Vec::new();
    for (id, progress) in &s.runtime_installs {
        let (phase, detail, fraction) = install_progress_details(progress);
        jobs.push(Job {
            title: format!("{phase} {}", runtime_name(id)),
            detail,
            fraction,
        });
    }
    // Imports and removals can run without a byte counter.
    for id in s
        .runtime_cancels
        .keys()
        .filter(|id| !s.runtime_installs.contains_key(*id))
    {
        jobs.push(Job {
            title: runtime_name(id).to_owned(),
            detail: String::new(),
            fraction: None,
        });
    }
    let model_name = |id: &str| {
        s.registry
            .spec(id)
            .map(|spec| spec.display_name.clone())
            .unwrap_or_else(|| id.to_owned())
    };
    for (id, progress) in &s.active_downloads {
        let total = progress.total_bytes.filter(|n| *n > 0);
        let mut detail = fmt_size_mb(progress.downloaded_bytes);
        if let Some(bytes) = total {
            detail.push_str(&format!(" / {}", fmt_size_mb(bytes)));
        }
        detail.push_str(&format!(" · {}", progress.filename));
        let mut title = format!("Downloading {}", model_name(id));
        if progress.total_files > 1 {
            title.push_str(&format!(
                " [{}/{}]",
                progress.file_index, progress.total_files
            ));
        }
        jobs.push(Job {
            title,
            detail,
            fraction: total.map(|_| progress.fraction()),
        });
    }
    for id in s
        .download_cancels
        .keys()
        .filter(|id| !s.active_downloads.contains_key(*id))
    {
        jobs.push(Job {
            title: format!("Preparing {}", model_name(id)),
            detail: String::new(),
            fraction: None,
        });
    }
    jobs
}

pub(super) fn render(
    t: FluentTheme,
    surface: Surface,
    scroll: &ScrollHandle,
    jobs: Vec<Job>,
) -> Div {
    const ROW_HEIGHT: f32 = 42.;
    // Keep room for log lines even in a short popup with simultaneous installs.
    let visible = jobs.len().min(2);
    let overflow = jobs.len() > visible;
    let mut rows = div()
        .id(surface.id("setup-jobs"))
        .size_full()
        .overflow_y_scroll()
        .track_scroll(scroll)
        .px(px(12.))
        .when(overflow, |d| d.pr(px(20.)));
    for (index, job) in jobs.into_iter().enumerate() {
        let id = surface.id(&format!("setup-progress-{index}"));
        let bar = match job.fraction {
            Some(fraction) => progress_bar(t, fraction, 4., false),
            None if t.motion.enabled && !t.motion.reduce_motion => {
                indeterminate_progress_bar_animated(t, id.clone(), true, 4.)
            }
            None => indeterminate_progress_bar(t, 0.5, 4.),
        };
        let label = job.fraction.map_or_else(
            || "Working…".into(),
            |fraction| format!("{}%", (fraction * 100.).floor() as u32),
        );
        rows = rows.child(
            div()
                .h(px(ROW_HEIGHT))
                .flex()
                .flex_col()
                .justify_center()
                .gap(px(4.))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(10.))
                        .text_xs()
                        .child(
                            div()
                                .max_w(relative(0.55))
                                .truncate()
                                .text_color(t.text_primary)
                                .font_weight(FontWeight::SEMIBOLD)
                                .child(job.title),
                        )
                        .child(
                            div()
                                .flex_1()
                                .min_w(px(0.))
                                .truncate()
                                .text_color(t.text_secondary)
                                .child(job.detail),
                        )
                        .child(
                            div()
                                .flex_shrink_0()
                                .text_color(t.accent)
                                .font_weight(FontWeight::SEMIBOLD)
                                .child(label),
                        ),
                )
                .child(bar.debug_selector(move || id.to_string())),
        );
    }
    div()
        .relative()
        .flex_shrink_0()
        .h(px(ROW_HEIGHT * visible as f32))
        .bg(t.bg_card)
        .child(rows)
        .when(overflow, |d| d.child(fluent_v_scrollbar(t, scroll)))
}

#[cfg(test)]
mod tests {
    use super::install_progress_details;
    use st_models::{RuntimeInstallPhase, RuntimeInstallProgress};

    #[test]
    fn percentage_tracks_only_measurable_runtime_phases() {
        let mut p = RuntimeInstallProgress {
            pack_id: "whisper-cpu".into(),
            filename: "runtime.zip".into(),
            phase: RuntimeInstallPhase::Downloading,
            processed_bytes: 1024,
            total_bytes: Some(4096),
            speed_bps: 1024,
            elapsed_secs: 1,
            eta_secs: Some(3),
        };
        let (phase, detail, fraction) = install_progress_details(&p);
        assert_eq!(phase, "Downloading");
        assert!(detail.contains("ETA 3s") && detail.contains("runtime.zip"));
        assert_eq!(fraction, Some(0.25));
        p.phase = RuntimeInstallPhase::Extracting;
        p.processed_bytes = 3072;
        assert_eq!(install_progress_details(&p).2, Some(0.75));
        p.phase = RuntimeInstallPhase::Verifying;
        assert_eq!(install_progress_details(&p).2, None);
        p.phase = RuntimeInstallPhase::Downloading;
        p.total_bytes = Some(0);
        assert_eq!(install_progress_details(&p).2, None);
        p.total_bytes = None;
        assert_eq!(install_progress_details(&p).2, None);
    }
}

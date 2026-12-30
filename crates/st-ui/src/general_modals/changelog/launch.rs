//! Local release notes are independent of checking GitHub for updates.
use super::{App, AppState, Arc, ChangelogWindow, Context, Mutex, Window};
use crate::{SpeechTranslateApp, VERSION};
use semver::Version;
use st_core::AppConfig;

#[derive(Debug, PartialEq, Eq)]
enum Launch {
    Skip,
    Record,
    Show,
}

fn decide(config: &AppConfig, version: &str) -> Launch {
    let Ok(current) = Version::parse(version) else {
        return Launch::Skip;
    };
    if let Some(saved) = &config.last_changelog_version {
        let Ok(previous) = Version::parse(saved) else {
            return Launch::Record;
        };
        // Keep the high-water mark on rollback. Builds with new metadata
        // but identical release precedence have the same release notes.
        if !current.cmp_precedence(&previous).is_gt() {
            return Launch::Skip;
        }
    }
    // Profiles from before version tracking have no marker. Completed
    // onboarding distinguishes them from a fresh install.
    if config.onboarding_completed && config.show_changelog_after_update {
        Launch::Show
    } else {
        Launch::Record
    }
}

pub(super) fn record(state: &mut AppState) {
    state.config.last_changelog_version = Some(VERSION.to_owned());
    state.mark_save_dirty();
}

impl ChangelogWindow {
    pub fn on_launch(
        state: Arc<Mutex<AppState>>,
        minimized: bool,
        window: &mut Window,
        cx: &mut Context<SpeechTranslateApp>,
    ) {
        {
            let mut s = state.lock();
            match decide(&s.config, VERSION) {
                Launch::Skip => return,
                Launch::Record => return record(&mut s),
                Launch::Show => {}
            }
        }
        if minimized {
            // Leave the upgrade pending on disk until the main window is
            // actually restored, even if this background session exits.
            let mut pending = Some(state);
            cx.observe_window_activation(window, move |_, win, cx| {
                if win.is_window_active()
                    && let Some(state) = pending.take()
                {
                    Self::show_update(state, cx);
                }
            })
            .detach();
        } else {
            Self::show_update(state, cx);
        }
    }

    fn show_update(state: Arc<Mutex<AppState>>, cx: &mut App) {
        cx.defer(move |cx| {
            let action = decide(&state.lock().config, VERSION);
            match action {
                Launch::Skip => {}
                Launch::Record => record(&mut state.lock()),
                Launch::Show => Self::open_now(state, true, cx),
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_new_releases_show_notes() {
        let mut config = AppConfig::default();
        assert_eq!(decide(&config, "2.0.0"), Launch::Record);
        config.onboarding_completed = true;
        config.check_updates_on_start = false;
        assert_eq!(decide(&config, "2.0.0"), Launch::Show);
        config.last_changelog_version = Some("2.0.0".into());
        for version in ["2.0.0", "2.0.0+local", "1.9.9", "2.0.0-rc.1", "invalid"] {
            assert_eq!(decide(&config, version), Launch::Skip);
        }
        assert_eq!(decide(&config, "2.0.1"), Launch::Show);
        config.last_changelog_version = Some("2.1.0-rc.2".into());
        assert_eq!(decide(&config, "2.1.0"), Launch::Show);
        config.show_changelog_after_update = false;
        assert_eq!(decide(&config, "2.1.0"), Launch::Record);
    }

    #[gpui::test]
    fn minimized_launch_waits_for_main_window_activation(cx: &mut gpui::TestAppContext) {
        let dir = std::env::temp_dir().join(format!("st-notes-tray-{}", uuid::Uuid::new_v4()));
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        let state = AppState::init_in_dir(rt.handle().clone(), Some(dir.clone()));
        {
            let mut s = state.lock();
            s.config.onboarding_completed = true;
            s.config.last_changelog_version = Some("0.1.0".into());
        }
        let handle = cx.add_window(|_, cx| SpeechTranslateApp::new_headless(state.clone(), cx));
        cx.run_until_parked();
        gpui::VisualTestContext::from_window(handle.into(), cx).deactivate_window();
        handle
            .update(cx, |_, w, cx| {
                ChangelogWindow::on_launch(state.clone(), true, w, cx)
            })
            .unwrap();
        cx.run_until_parked();
        assert!(state.lock().changelog_win.is_none());
        assert_eq!(
            state.lock().config.last_changelog_version.as_deref(),
            Some("0.1.0")
        );
        handle.update(cx, |_, w, _| w.activate_window()).unwrap();
        cx.run_until_parked();
        assert!(state.lock().changelog_win.is_some());
        assert_eq!(
            state.lock().config.last_changelog_version.as_deref(),
            Some(VERSION)
        );
        state.lock().db.take();
        let _ = std::fs::remove_dir_all(dir);
    }

    #[gpui::test]
    fn upgrade_opens_once_and_persists_after_restart(cx: &mut gpui::TestAppContext) {
        let dir = std::env::temp_dir().join(format!("st-whats-new-{}", uuid::Uuid::new_v4()));
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        let state = AppState::init_in_dir(rt.handle().clone(), Some(dir.clone()));
        {
            let mut s = state.lock();
            s.config.onboarding_completed = true;
            s.config.check_updates_on_start = false;
            s.config.last_changelog_version = Some("0.1.0".into());
        }
        let (_view, _vcx) = cx.add_window_view(|w, cx| {
            ChangelogWindow::on_launch(state.clone(), false, w, cx);
            SpeechTranslateApp::new_headless(state.clone(), cx)
        });
        cx.run_until_parked();
        cx.refresh().unwrap();
        let handle = state.lock().changelog_win.unwrap();
        handle.update(cx, |_, win, _| win.remove_window()).unwrap();
        cx.run_until_parked();
        {
            let mut s = state.lock();
            assert!(s.changelog_win.is_none());
            assert_eq!(s.config.last_changelog_version.as_deref(), Some(VERSION));
            s.flush_dirty_save();
            s.db.take();
        }
        let restored = AppState::init_in_dir(rt.handle().clone(), Some(dir.clone()));
        let (_second, _vcx2) = cx.add_window_view(|w, cx| {
            ChangelogWindow::on_launch(restored.clone(), false, w, cx);
            SpeechTranslateApp::new_headless(restored.clone(), cx)
        });
        cx.run_until_parked();
        assert!(restored.lock().changelog_win.is_none());
        restored.lock().db.take();
        let _ = std::fs::remove_dir_all(dir);
    }
}

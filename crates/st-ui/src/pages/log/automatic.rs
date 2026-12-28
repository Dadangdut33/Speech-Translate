use super::{LogConsole, SpeechTranslateApp, Tab};
use gpui::{Context, Task};
use std::time::Duration;

#[derive(Default)]
pub(super) struct Automatic {
    revision: u64,
    busy: bool,
    pub(super) opened: bool,
    close: Option<Task<()>>,
}

impl LogConsole {
    pub(crate) fn new(revision: u64) -> Self {
        Self {
            automatic: Automatic {
                revision,
                ..Default::default()
            },
            open: false,
            motion: crate::anim::Tween::settled(0.),
            popup: Default::default(),
            page: Default::default(),
        }
    }

    // Taking control of the popup cancels any pending automatic close.
    pub(super) fn keep_open(&mut self) {
        self.automatic.opened = false;
        self.automatic.close = None;
    }

    pub(crate) fn dismiss(&mut self) {
        self.keep_open();
        self.open = false;
    }
}

impl SpeechTranslateApp {
    pub(crate) fn sync_setup_console(&mut self, cfg: &st_core::AppConfig, cx: &mut Context<Self>) {
        let (busy, revision) = {
            let s = self.state.lock();
            (s.setup_in_progress(), s.setup_log_revision)
        };
        let console = &mut self.console;
        let auto = &mut console.automatic;
        // Only open on the leading edge. This also catches operations that
        // finished between frames, without reopening after manual dismissal.
        let changed = revision != auto.revision;
        let started = !auto.busy && (busy || changed);
        auto.busy = busy;
        auto.revision = revision;
        if !cfg.status_bar.show_status_bar {
            console.dismiss();
            return;
        }
        if !cfg.status_bar.auto_show_setup_log {
            if auto.opened {
                console.dismiss();
            }
            return;
        }
        if started && !console.open {
            console.open = true;
            console.popup.tab = Tab::Setup;
            console.popup.last_revision = None;
            auto.opened = true;
        }
        if !auto.opened {
            return;
        }
        if busy || changed {
            auto.close = None;
        }
        if !busy && auto.close.is_none() {
            // Leave the last result readable and let consecutive jobs share a popup.
            auto.close = Some(cx.spawn(async move |weak, cx| {
                cx.background_executor().timer(Duration::from_secs(2)).await;
                let _ = weak.update(cx, |this, cx| {
                    let idle = {
                        let s = this.state.lock();
                        !s.setup_in_progress() && s.setup_log_revision == revision
                    };
                    if idle && this.console.automatic.opened {
                        this.console.dismiss();
                    }
                    cx.notify();
                });
            }));
        }
    }
}

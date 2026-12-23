use st_core::AnimationConfig;
use std::time::Instant;

/// Smooth cubic-ease-out scalar tween for frame-accurate GPUI transitions.
#[derive(Debug, Clone, Copy)]
pub struct Tween {
    from: f32,
    to: f32,
    started: Instant,
    duration_ms: f32,
}

impl Tween {
    pub fn settled(val: f32) -> Self {
        Self {
            from: val,
            to: val,
            started: Instant::now(),
            duration_ms: 0.0,
        }
    }

    pub fn animate_to(&mut self, target: f32, duration_ms: f32) {
        let cur = self.value();
        if (cur - target).abs() < 0.001 || duration_ms <= 0.0 {
            self.from = target;
            self.to = target;
            self.duration_ms = 0.0;
            self.started = Instant::now();
            return;
        }
        self.from = cur;
        self.to = target;
        self.duration_ms = duration_ms;
        self.started = Instant::now();
    }

    pub fn restart(&mut self, from: f32, to: f32, duration_ms: f32) {
        if duration_ms <= 0.0 {
            self.from = to;
            self.to = to;
            self.duration_ms = 0.0;
            self.started = Instant::now();
            return;
        }
        self.from = from;
        self.to = to;
        self.duration_ms = duration_ms;
        self.started = Instant::now();
    }

    pub fn target(&self) -> f32 {
        self.to
    }

    pub fn is_running(&self) -> bool {
        if self.duration_ms <= 0.0 || (self.from - self.to).abs() < 0.001 {
            return false;
        }
        (self.started.elapsed().as_secs_f32() * 1000.0) < self.duration_ms
    }

    pub fn value(&self) -> f32 {
        if self.duration_ms <= 0.0 || (self.from - self.to).abs() < 0.001 {
            return self.to;
        }
        let raw_t =
            ((self.started.elapsed().as_secs_f32() * 1000.0) / self.duration_ms).clamp(0.0, 1.0);
        // Smooth cubic ease-out matching Fluent Design / WinUI 3 deceleration curve
        let eased = 1.0 - (1.0 - raw_t).powi(3);
        self.from + (self.to - self.from) * eased
    }
}

/// Central GPUI animation controller driving rail collapse/expand, sliding active indicators,
/// page fade/slide transitions, and floating popup animations at display refresh rate (0% CPU at rest).
pub struct UiAnimator {
    pub live_drawer: Tween,
    pub main_rail_w: Tween,
    pub settings_sidebar_w: Tween,
    pub main_nav_y: Tween,
    pub page_enter: Tween,
    pub settings_enter: Tween,
    pub popup_enter: Tween,
    pub hub_position: Tween,
    pub tab_enter: Tween,
}

impl Default for UiAnimator {
    fn default() -> Self {
        Self {
            live_drawer: Tween::settled(0.0),
            main_rail_w: Tween::settled(48.0),
            settings_sidebar_w: Tween::settled(196.0),
            main_nav_y: Tween::settled(0.0),
            page_enter: Tween::settled(1.0),
            settings_enter: Tween::settled(1.0),
            popup_enter: Tween::settled(1.0),
            hub_position: Tween::settled(0.0),
            tab_enter: Tween::settled(1.0),
        }
    }
}

impl UiAnimator {
    pub fn any_running(&self) -> bool {
        self.live_drawer.is_running()
            || self.main_rail_w.is_running()
            || self.settings_sidebar_w.is_running()
            || self.main_nav_y.is_running()
            || self.page_enter.is_running()
            || self.settings_enter.is_running()
            || self.popup_enter.is_running()
            || self.hub_position.is_running()
            || self.tab_enter.is_running()
    }

    pub fn set_main_rail_collapsed(&mut self, collapsed: bool, cfg: &AnimationConfig) {
        let target = if collapsed { 48.0 } else { 210.0 };
        let dur = if cfg.sidebar_motion {
            cfg.duration_ms(190.0)
        } else {
            0.0
        };
        self.main_rail_w.animate_to(target, dur);
    }

    pub fn set_settings_sidebar_collapsed(&mut self, collapsed: bool, cfg: &AnimationConfig) {
        let target = if collapsed { 46.0 } else { 196.0 };
        let dur = if cfg.sidebar_motion {
            cfg.duration_ms(180.0)
        } else {
            0.0
        };
        if (self.settings_sidebar_w.target() - target).abs() > 0.5 {
            self.settings_sidebar_w.animate_to(target, dur);
        }
    }

    pub fn trigger_page_switch(&mut self, nav_slot_index: Option<usize>, cfg: &AnimationConfig) {
        if let Some(slot) = nav_slot_index {
            let target_y = slot as f32 * 36.0;
            let dur = if cfg.nav_indicator_slide {
                cfg.duration_ms(185.0)
            } else {
                0.0
            };
            self.main_nav_y.animate_to(target_y, dur);
        }
        let pdur = if cfg.page_transitions {
            cfg.duration_ms(170.0)
        } else {
            0.0
        };
        self.page_enter.restart(0.0, 1.0, pdur);
    }

    pub fn trigger_settings_switch(&mut self, cfg: &AnimationConfig) {
        let dur = if cfg.page_transitions {
            cfg.duration_ms(150.0)
        } else {
            0.0
        };
        self.settings_enter.restart(0.0, 1.0, dur);
    }

    pub fn trigger_popup_open(&mut self, cfg: &AnimationConfig) {
        let dur = if cfg.popup_motion {
            cfg.duration_ms(135.0)
        } else {
            0.0
        };
        self.popup_enter.restart(0.0, 1.0, dur);
    }

    pub fn trigger_tab_switch(&mut self, cfg: &AnimationConfig) {
        let dur = if cfg.nav_indicator_slide || cfg.page_transitions {
            cfg.duration_ms(190.0)
        } else {
            0.0
        };
        self.tab_enter.restart(0.0, 1.0, dur);
    }
}

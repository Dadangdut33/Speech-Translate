pub use gpui_fluent_widgets::Tween;
use st_core::AnimationConfig;
use std::ops::{Deref, DerefMut};

/// Converts `st_core::AnimationConfig` to `gpui_fluent_widgets::AnimationConfig`.
pub fn to_fw_anim_config(cfg: &AnimationConfig) -> gpui_fluent_widgets::AnimationConfig {
    let preset = match cfg.preset {
        st_core::AnimationPreset::Off => gpui_fluent_widgets::AnimationPreset::Off,
        st_core::AnimationPreset::Snappy => gpui_fluent_widgets::AnimationPreset::Snappy,
        st_core::AnimationPreset::Standard => gpui_fluent_widgets::AnimationPreset::Standard,
        st_core::AnimationPreset::Smooth => gpui_fluent_widgets::AnimationPreset::Smooth,
    };
    gpui_fluent_widgets::AnimationConfig {
        enabled: cfg.enabled,
        preset,
        page_transitions: cfg.page_transitions,
        nav_indicator_slide: cfg.nav_indicator_slide,
        sidebar_motion: cfg.sidebar_motion,
        popup_motion: cfg.popup_motion,
        reduce_motion: cfg.reduce_motion
            || !cfg.enabled
            || cfg.preset == st_core::AnimationPreset::Off,
    }
}

/// Thin adapter wrapping `gpui_fluent_widgets::UiAnimator` for `st_core::AnimationConfig`.
#[derive(Default)]
pub struct UiAnimator(pub gpui_fluent_widgets::UiAnimator);

impl Deref for UiAnimator {
    type Target = gpui_fluent_widgets::UiAnimator;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl DerefMut for UiAnimator {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

impl UiAnimator {
    pub fn any_running(&self) -> bool {
        self.0.any_running()
    }

    pub fn set_main_rail_collapsed(&mut self, collapsed: bool, cfg: &AnimationConfig) {
        self.0
            .set_main_rail_collapsed(collapsed, &to_fw_anim_config(cfg));
    }

    pub fn set_settings_sidebar_collapsed(&mut self, collapsed: bool, cfg: &AnimationConfig) {
        self.0
            .set_settings_sidebar_collapsed(collapsed, &to_fw_anim_config(cfg));
    }

    pub fn trigger_page_switch(&mut self, nav_slot_index: Option<usize>, cfg: &AnimationConfig) {
        self.0
            .trigger_page_switch(nav_slot_index, &to_fw_anim_config(cfg));
    }

    pub fn trigger_settings_switch(&mut self, cfg: &AnimationConfig) {
        self.0.trigger_settings_switch(&to_fw_anim_config(cfg));
    }

    pub fn trigger_popup_open(&mut self, cfg: &AnimationConfig) {
        self.0.trigger_popup_open(&to_fw_anim_config(cfg));
    }

    pub fn trigger_tab_switch(&mut self, cfg: &AnimationConfig) {
        self.0.trigger_tab_switch(&to_fw_anim_config(cfg));
    }
}

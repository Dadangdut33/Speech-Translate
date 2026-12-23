pub mod anim;
pub mod app_view;
mod capture_review;
pub mod columns;
mod dictation;
#[cfg(test)]
mod live_controls_test;
mod model_languages;
mod updater;
pub const VERSION: &str = match option_env!("ST_RELEASE_VERSION") {
    Some(version) => version,
    None => env!("CARGO_PKG_VERSION"),
};
pub mod dropdown_window;
pub mod editor_window;
pub mod fluent;
pub mod general_modals;
pub mod history_window;
pub mod icons;
pub mod overlay;
pub mod pages;
pub mod platform;
pub mod quick_control_window;
pub mod repo_activity_window;
pub mod state;
pub mod task_editor_window;
pub mod text_input;

pub use anim::UiAnimator;
pub use app_view::SpeechTranslateApp;
pub use editor_window::SubtitleEditorWindow;
pub use icons::FluentAssets;
pub use overlay::SubtitleOverlayWindow;
pub use state::{AppState, NavPage};
pub use text_input::{FluentTextInput, TextInputEvent};

pub mod anim;
pub mod app_view;
pub mod editor_window;
pub mod fluent;
pub mod icons;
pub mod overlay;
pub mod pages;
pub mod platform;
pub mod state;
pub mod text_input;

pub use anim::UiAnimator;
pub use app_view::SpeechTranslateApp;
pub use editor_window::SubtitleEditorWindow;
pub use icons::FluentAssets;
pub use overlay::SubtitleOverlayWindow;
pub use state::{AppState, NavPage};
pub use text_input::{FluentTextInput, TextInputEvent};

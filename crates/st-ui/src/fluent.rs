//! Fluent Design UI primitive library (PyQt-Fluent-Widgets / Screen Translate style).
//!
//! Organized into focused submodules so controls, theme tokens, scrollbars, sliders,
//! language flags, audio meters, and setup banners stay easy to read and maintain.

mod controls;
mod flags;
mod meters;
mod scrollbar;
mod setup_flow;
mod slider;
mod theme;
mod tooltip;

pub use controls::*;
pub use flags::*;
pub use meters::*;
pub use scrollbar::*;
pub use setup_flow::*;
pub use slider::*;
pub use theme::*;
pub use tooltip::*;

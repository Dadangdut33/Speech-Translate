use gpui::{AssetSource, Result, SharedString};
use std::borrow::Cow;

/// Composite asset source serving app-specific branding (`app/icon.png`) and delegating all
/// monochrome Fluent SVG icons (`icons/*.svg`) to `gpui_fluent_widgets::FluentAssets`.
pub struct FluentAssets;

impl AssetSource for FluentAssets {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        if path == "app/icon.png" {
            return Ok(Some(Cow::Borrowed(include_bytes!(
                "../../../assets/icon.png"
            ))));
        }
        gpui_fluent_widgets::FluentAssets.load(path)
    }

    fn list(&self, path: &str) -> Result<Vec<SharedString>> {
        gpui_fluent_widgets::FluentAssets.list(path)
    }
}

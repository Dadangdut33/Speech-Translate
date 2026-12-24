use gpui::{AssetSource, Result, SharedString};
use std::borrow::Cow;

const GITHUB_ICON_SVG: &str = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><path d="M9 19c-5 1.5-5-2.5-7-3m14 6v-3.87a3.37 3.37 0 0 0-.94-2.61c3.14-.35 6.44-1.54 6.44-7A5.44 5.44 0 0 0 20 4.77 5.07 5.07 0 0 0 19.91 1S18.73.65 16 2.48a13.38 13.38 0 0 0-7 0C6.27.65 5.09 1 5.09 1A5.07 5.07 0 0 0 5 4.77a5.44 5.44 0 0 0-1.5 3.78c0 5.42 3.3 6.61 6.44 7A3.37 3.37 0 0 0 9 18.13V22"/></svg>"#;

/// Composite asset source serving app-specific branding (`app/icon.png` + `icons/github.svg`)
/// and delegating all UI icons (`icons/*.svg`) to `gpui_fluent_widgets::FluentAssets`
/// (backed by `lucide-static-svg`, MIT AND ISC).
pub struct FluentAssets;

impl AssetSource for FluentAssets {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        if path == "app/icon.png" {
            return Ok(Some(Cow::Borrowed(include_bytes!(
                "../../../assets/icon.png"
            ))));
        }
        if path == "icons/github.svg" {
            return Ok(Some(Cow::Borrowed(GITHUB_ICON_SVG.as_bytes())));
        }
        gpui_fluent_widgets::FluentAssets.load(path)
    }

    fn list(&self, path: &str) -> Result<Vec<SharedString>> {
        gpui_fluent_widgets::FluentAssets.list(path)
    }
}

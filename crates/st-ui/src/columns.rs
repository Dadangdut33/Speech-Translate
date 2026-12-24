//! Shared width state for settings tables, re-exported from `gpui-fluent-widgets`.
use crate::app_view::SpeechTranslateApp;
pub use gpui_fluent_widgets::{ColumnOwner, Columns, Table};

impl ColumnOwner for SpeechTranslateApp {
    fn table_columns(&mut self) -> &mut Columns {
        &mut self.columns
    }
}

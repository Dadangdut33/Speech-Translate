use super::{AppState, ICONS, OverlayToolbarItem, ToolbarItemEditorWindow};
use crate::overlay::{OverlaySlot, OverlayToolbarWindow, ToolbarButtons};
use gpui::{AssetSource, TestAppContext, VisualTestContext};
use st_core::OverlayStyleKey;

#[test]
fn toolbar_icons_exist() {
    for icon in ICONS {
        assert!(
            crate::icons::FluentAssets
                .load(&format!("icons/{icon}.svg"))
                .unwrap()
                .is_some(),
            "missing {icon}"
        );
    }
    for item in OverlayToolbarItem::default_toolbar() {
        assert!(ICONS.contains(&item.icon.as_str()));
    }
}

fn click(view: &mut VisualTestContext, selector: &'static str) {
    view.refresh().unwrap();
    let pos = view
        .debug_bounds(selector)
        .unwrap_or_else(|| panic!("missing {selector}"))
        .center();
    view.simulate_click(pos, Default::default());
    view.run_until_parked();
}

#[gpui::test]
fn toolbar_editor_and_live_button_states(cx: &mut TestAppContext) {
    let path = std::env::temp_dir().join(format!("st-toolbar-{}", uuid::Uuid::new_v4()));
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    let state = AppState::init_in_dir(rt.handle().clone(), Some(path.clone()));
    let original = {
        let mut s = state.lock();
        s.config.animations.enabled = false;
        s.config.enable_translate = false;
        s.overlay_toolbar.clone()
    };
    let (_app, view) =
        cx.add_window_view(|_, cx| crate::SpeechTranslateApp::new_headless(state.clone(), cx));
    for save in [false, true] {
        view.update(|_, cx| ToolbarItemEditorWindow::add(state.clone(), cx));
        view.run_until_parked();
        let handle = state.lock().toolbar_editor_win.unwrap();
        let mut editor = VisualTestContext::from_window(handle, view);
        click(&mut editor, "tbe-toggle");
        click(&mut editor, "tbe-icon-cb");
        let popup = state.lock().dropdown_popup_win.unwrap();
        let mut panel = VisualTestContext::from_window(popup, &editor);
        click(&mut panel, "ddwin-opt-0");
        editor.run_until_parked();
        assert_eq!(state.lock().overlay_toolbar, original);
        click(&mut editor, if save { "tbe-save" } else { "tbe-cancel" });
        if !save {
            assert_eq!(state.lock().overlay_toolbar, original);
        }
    }
    let custom = {
        let mut s = state.lock();
        assert_eq!(s.overlay_toolbar.len(), original.len() + 1);
        assert!(s.overlay_toolbar.is_sorted_by_key(|i| i.row));
        let item = s.overlay_toolbar.iter_mut().rfind(|i| i.row == 1).unwrap();
        item.id = "test-custom".into();
        assert_eq!(item.icon, ICONS[0]);
        assert!(item.is_toggle());
        item.clone()
    };
    view.update(|_, cx| {
        OverlayToolbarWindow::open_for_slot(state.clone(), OverlaySlot::Combined, None, cx)
    });
    view.run_until_parked();
    let handle = state.lock().combined_toolbar_win.unwrap();
    let mut toolbar = VisualTestContext::from_window(handle, view);
    for active in [true, false] {
        click(&mut toolbar, "ftb-Combined-tb-translate");
        click(&mut toolbar, "ftb-Combined-test-custom");
        let s = state.lock();
        let buttons = ToolbarButtons::snapshot(&s, OverlayStyleKey::Combined);
        assert_eq!(s.config.enable_translate, active);
        assert_eq!(
            buttons.active(&OverlayToolbarItem::translation_button()),
            active
        );
        assert_eq!(buttons.active(&custom), active);
    }
    let _ = std::fs::remove_dir_all(path);
}

//! Regression tests for Global Hotkey entries, Custom Task pipelines, Proxy collections,
//! and isolated SQLite persistence (mirroring Screen Translate's test_hotkeys_and_ipc.py & test_proxy.py).

use st_core::{
    AppConfig, AppDatabase, CustomTask, CustomTaskStep, HotkeyTaskEntry, ProxyCollection,
    ProxySettings, builtin_hotkey_tasks, resolve_hotkey_task_meta,
};
use std::path::PathBuf;

struct TempDir(PathBuf);
impl TempDir {
    fn new(tag: &str) -> Self {
        let p = std::env::temp_dir().join(format!("st-core-hk-{tag}-{}", uuid::Uuid::new_v4()));
        let _ = std::fs::create_dir_all(&p);
        Self(p)
    }
}
impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
fn hotkey_defaults_and_custom_task_resolution_work() {
    let entries = HotkeyTaskEntry::default_entries();
    assert!(entries.len() >= 6);
    assert!(entries.iter().all(|e| !e.enabled));
    assert!(!st_core::ShortcutConfig::default().enabled);

    // Default auto IPC name vs custom override
    let mut e = entries[0].clone();
    assert_eq!(e.effective_ipc_display(), format!("auto: {}", e.id));
    assert_eq!(e.effective_ipc_cli_name(), e.id);
    e.ipc_name = "ja-mic".into();
    assert_eq!(e.effective_ipc_display(), "ja-mic");
    assert_eq!(e.effective_ipc_cli_name(), "ja-mic");

    // Built-in vs user custom task metadata resolution
    let builtins = builtin_hotkey_tasks();
    assert!(builtins.iter().any(|(id, _, _)| *id == "toggle_mic"));
    assert!(
        builtins
            .iter()
            .any(|(id, _, _)| *id == "toggle_quick_control")
    );

    let custom = CustomTask {
        id: "my-flow".into(),
        name: "Silent Capture".into(),
        icon: "mic".into(),
        steps: vec![
            CustomTaskStep::ClearSubtitles,
            CustomTaskStep::StartMicCapture,
        ],
        ..CustomTask::default()
    };
    let (lbl, ico) = resolve_hotkey_task_meta("custom:my-flow", &[custom]);
    assert_eq!(lbl, "Custom: Silent Capture");
    assert_eq!(ico, "mic");
}

#[test]
fn custom_tasks_are_empty_by_default_and_starter_presets_have_steps() {
    assert!(CustomTask::default_tasks().is_empty());
    let presets = CustomTask::starter_presets();
    assert!(presets.len() >= 2);
    for p in presets {
        assert!(!p.name.is_empty());
        assert!(!p.steps.is_empty());
    }
}

#[test]
fn proxy_collections_resolve_per_target_without_cross_talk() {
    let mut proxy = ProxySettings::default();
    proxy.enabled = true;
    proxy.collections = vec![
        ProxyCollection {
            id: "home".into(),
            name: "Home".into(),
            http_proxies: "http://127.0.0.1:8080\nhttp://127.0.0.1:8081".into(),
            https_proxies: "https://127.0.0.1:8443".into(),
            no_proxy: "localhost\n127.0.0.1\r\n::1".into(),
        },
        ProxyCollection {
            id: "jp_vpn".into(),
            name: "Japan VPN".into(),
            http_proxies: "http://jp-proxy:9000".into(),
            https_proxies: "http://jp-proxy:9000".into(),
            no_proxy: "127.0.0.1".into(),
        },
    ];
    proxy.active_collection_id = "home".into();
    proxy.tl_default = "home".into();
    proxy.tl_web_translators = "jp_vpn".into();
    proxy.tl_deepl = "use_tl_default".into();
    proxy.asr_default = "direct".into();

    // `first_proxy_url` prefers HTTPS proxy when present, then HTTP proxy
    assert_eq!(
        proxy.first_proxy_url("home").as_deref(),
        Some("https://127.0.0.1:8443")
    );
    assert_eq!(
        proxy.first_proxy_url("jp_vpn").as_deref(),
        Some("http://jp-proxy:9000")
    );
    assert_eq!(proxy.first_proxy_url("direct"), None);
}

#[test]
fn hotkeys_and_custom_tasks_roundtrip_through_isolated_sqlite() {
    let tmp = TempDir::new("sqlite");
    let db = AppDatabase::open(&tmp.0.join("speech_translate.db")).expect("open sqlite");

    let mut cfg = AppConfig::default();
    cfg.shortcuts.notify_when_not_ready = false;
    cfg.shortcuts.entries.push(HotkeyTaskEntry::new_default(
        "custom_bind",
        true,
        "custom:flow-1",
        "ctrl+alt+f9",
        "star",
    ));
    db.save_config(&cfg).expect("save config");

    let loaded = db.load_config().expect("load config").expect("some config");
    assert!(!loaded.shortcuts.notify_when_not_ready);
    assert!(
        loaded
            .shortcuts
            .entries
            .iter()
            .any(|e| e.id == "custom_bind" && e.hotkey == "ctrl+alt+f9")
    );

    let custom = CustomTask {
        id: "flow-1".into(),
        name: "My Workflow".into(),
        description: "Test workflow".into(),
        steps: vec![
            CustomTaskStep::ClearSubtitles,
            CustomTaskStep::DelayMs { ms: 250 },
            CustomTaskStep::CopyLatestTranslated,
        ],
        ..CustomTask::default()
    };
    db.save_custom_tasks(&[custom.clone()]).expect("save tasks");
    let loaded_tasks = db.load_or_seed_custom_tasks().expect("load tasks");
    assert_eq!(loaded_tasks.len(), 1);
    assert_eq!(loaded_tasks[0].steps.len(), 3);
    assert_eq!(loaded_tasks[0].name, "My Workflow");
}

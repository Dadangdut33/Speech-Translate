use gpui::*;
use st_ui::{AppState, FluentAssets, SpeechTranslateApp};

fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "info,st_core=debug,st_audio=debug,st_asr=debug".into()),
        )
        .init();

    let tokio_rt = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .thread_name("st-async-worker")
        .build()?;

    let state = AppState::init(tokio_rt.handle().clone());

    gpui_platform::application()
        .with_assets(FluentAssets)
        .run(move |cx: &mut App| {
            let bounds = Bounds::centered(None, size(px(1240.0), px(760.0)), cx);
            let state_for_win = state.clone();
            tracing::info!("Opening main Speech Translate v2 window...");
            cx.spawn(async move |cx| {
                let res = cx.open_window(
                    WindowOptions {
                        window_bounds: Some(WindowBounds::Windowed(bounds)),
                        titlebar: Some(TitlebarOptions {
                            title: Some("Speech Translate v2.0.0".into()),
                            ..Default::default()
                        }),
                        show: true,
                        focus: true,
                        ..Default::default()
                    },
                    move |_window, cx| cx.new(|cx| SpeechTranslateApp::new(state_for_win, cx)),
                );
                match res.await {
                    Ok(_) => tracing::info!("Main window opened successfully."),
                    Err(e) => tracing::error!("Failed to open main window: {e:?}"),
                }
            })
            .detach();
            cx.activate(true);
        });

    Ok(())
}

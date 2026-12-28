use super::*;

pub(super) fn trigger_runtime_install_or_update(
    st: Arc<parking_lot::Mutex<crate::state::AppState>>,
    pack_enum: RuntimePackId,
    title: String,
    dir: PathBuf,
    install_version: Option<String>,
    installed_version: Option<String>,
    installed: bool,
    pinned: bool,
    approx_size_mb: u32,
) {
    let version = install_version.unwrap_or_else(|| "Latest".into());
    let (rt, proxy) = {
        let s = st.lock();
        (
            s.tokio_rt.clone(),
            s.config
                .proxy
                .first_proxy_url(&s.config.proxy.asr_downloads),
        )
    };
    rt.spawn(async move {
        match has_runtime_files(&dir, pack_enum).await {
            Ok(false) => {
                let release = if pinned {
                    format!("version {version}")
                } else {
                    "the latest compatible release".into()
                };
                let size = if approx_size_mb > 0 {
                    format!(" Estimated download size is {approx_size_mb} MB.")
                } else {
                    String::new()
                };
                let state = Arc::downgrade(&st);
                st.lock().request_confirm(
                    format!("Install {title}?"),
                    format!(
                        "Download and install {release} in the managed runtimes folder?{size}"
                    ),
                    "Install",
                    false,
                    move |s| {
                        let Some(state) = state.upgrade() else {
                            return;
                        };
                        let dir = dir.clone();
                        s.tokio_rt.spawn(async move {
                            spawn_runtime_install(state, pack_enum, dir, None, None);
                        });
                    },
                );
                return;
            }
            Err(err) => {
                st.lock().set_notice(
                    InfoSeverity::Error,
                    format!("Cannot inspect the {title} folder. {err}"),
                );
                return;
            }
            Ok(true) => {}
        }
        let releases = if pinned {
            Vec::new()
        } else {
            match st_models::runtimes::runtime_versions(pack_enum, proxy).await {
                Ok(versions) => versions,
                Err(err) => {
                    st.lock().set_notice(
                        InfoSeverity::Warning,
                        format!("Could not check compatible runtime releases: {err}"),
                    );
                    return;
                }
            }
        };
        let latest = releases.first().map(|(tag, _)| tag.clone());
        if !pinned && latest.is_none() {
            st.lock()
                .set_notice(InfoSeverity::Warning, "No compatible release for this platform.");
            return;
        }
        if !pinned && installed && installed_version == latest {
            st.lock()
                .set_notice(InfoSeverity::Success, format!("{title} is up to date."));
            return;
        }
        let update_available = installed
            && installed_version.as_ref().is_some_and(|current| {
                releases
                    .iter()
                    .position(|(tag, _)| tag == current)
                    .is_some_and(|index| index > 0)
            });
        let action = if pinned {
            "Install Version"
        } else if update_available {
            "Update"
        } else {
            "Install"
        };
        let prompt = if pinned {
            "Install Runtime Version?"
        } else if update_available {
            "Update Runtime?"
        } else {
            "Replace Runtime Files?"
        };
        let body = if pinned {
            format!(
                "Download {title} version {version} and replace the managed runtime files?"
            )
        } else if update_available {
            format!(
                "A newer compatible {title} release ({}) is available. Replace the installed runtime?",
                latest.as_deref().unwrap_or_default()
            )
        } else {
            format!(
                "Replace the existing files in the {title} folder with the latest compatible release?"
            )
        };
        let state = Arc::downgrade(&st);
        st.lock().request_confirm(prompt, body, action, false, move |s| {
            let Some(state) = state.upgrade() else {
                return;
            };
            let dir = dir.clone();
            s.tokio_rt.spawn(async move {
                spawn_runtime_install(state, pack_enum, dir, None, None);
            });
        });
    });
}

pub(super) fn import_from_disk(app: &SpeechTranslateApp, pack_enum: RuntimePackId) {
    let st = app.state.clone();
    let rt_d = st.lock().paths.runtimes_dir.clone();
    let pname = pack_enum.display_name();
    std::thread::spawn(move || {
        let dialog = rfd::FileDialog::new().set_title(format!("Import {pname}"));
        let cancel = CancellationToken::new();
        let key = pack_enum.as_str();
        let path = if matches!(pack_enum, RuntimePackId::Speech(_)) {
            dialog.pick_file()
        } else {
            dialog.pick_folder()
        };
        let Some(path) = path else { return };
        {
            let mut s = st.lock();
            if s.runtime_cancels.contains_key(key) {
                return;
            }
            s.runtime_cancels.insert(key.into(), cancel.clone());
            s.push_runtime_log(format!("Importing {pname}..."));
            s.notify_ui();
        }
        let result = if let RuntimePackId::Speech(engine) = pack_enum {
            st_models::runtimes::import_speech_file_with_progress(
                engine,
                &rt_d,
                &path,
                &cancel,
                |progress| {
                    let mut s = st.lock();
                    s.runtime_installs.insert(key.into(), progress);
                    s.notify_ui();
                },
            )
        } else {
            import_runtime_folder(pack_enum, &rt_d, &path)
        };
        let mut s = st.lock();
        s.runtime_installs.remove(key);
        s.runtime_cancels.remove(key);
        match result {
            Ok(marker) => {
                s.refresh_runtime_packs();
                s.push_runtime_log(format!(
                    "Imported {pname} from {} ({}).",
                    rt_d.display(),
                    marker.primary_file
                ));
                s.set_notice(
                    InfoSeverity::Success,
                    format!("Imported {pname} successfully."),
                );
                s.notify_ui();
            }
            Err(_) if cancel.is_cancelled() => {
                s.set_runtime_notice(InfoSeverity::Info, "Runtime import cancelled.");
            }
            Err(e) => {
                s.push_runtime_log(format!("ERROR: Import failed for {pname}: {e}"));
                s.set_notice(InfoSeverity::Error, e);
            }
        }
    });
}

pub fn dismiss(app: &mut SpeechTranslateApp, cx: &mut Context<SpeechTranslateApp>) {
    app.runtime_dialog = None;
    app.runtime_url_input
        .update(cx, |input, cx| input.set_value("", cx));
    let mut s = app.state.lock();
    s.custom_model_modal_open = false;
    s.custom_model_target_tts = None;
    s.editing_custom_model_id = None;
    drop(s);
    cx.notify();
}

pub fn settings_dialog(
    app: &mut SpeechTranslateApp,
    t: FluentTheme,
    cx: &mut Context<SpeechTranslateApp>,
) -> impl IntoElement {
    let content = match app.runtime_dialog {
        None => crate::pages::settings_more::render_custom_model_modal(app, t, cx),
        Some(dialog) => {
            let (pack, build) = match dialog {
                RuntimeDialog::Build(p, d) => (p, Some(d)),
                RuntimeDialog::Import(p) => (p, None),
            };
            let title = if build.is_some() { "Build" } else { "Import" };
            let mut card = div()
                .flex()
                .flex_col()
                .gap_3()
                .text_color(t.text_secondary)
                .text_sm()
                .child(
                    div()
                        .text_lg()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(t.text_primary)
                        .child(format!("{title} {}", pack.display_name())),
                );
            let mut actions = div().flex().items_center().justify_end().gap_2().child(
                fluent_btn(t, false)
                    .id("runtime-cancel")
                    .child("Cancel")
                    .on_click(cx.listener(|this, _, _, cx| dismiss(this, cx))),
            );
            let mut url = None;
            let mut guard = ActionGuard::ready("Compile and replace this runtime");
            if let Some(device) = build {
                let choices = devices(app, pack);
                let mut row = div().flex().items_center().gap_2();
                for opt in &choices {
                    let opt = *opt;
                    row = row.child(
                        fluent_btn(t, opt == device)
                            .id(opt.label())
                            .child(if opt == BuildDevice::Cpu {
                                "CPU".to_owned()
                            } else {
                                format!("GPU · {}", opt.label())
                            })
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.runtime_dialog = Some(RuntimeDialog::Build(pack, opt));
                                cx.notify();
                            })),
                    );
                }
                let tools = "CMake, Git and a C++ compiler";
                let extra = match device {
                    BuildDevice::Cuda => "CUDA Toolkit (nvcc), NVIDIA driver and compatible GPU",
                    BuildDevice::Metal => "Apple Silicon with Xcode and the Metal toolchain",
                    BuildDevice::Vulkan => "Vulkan SDK with glslc and a Vulkan graphics driver",
                    BuildDevice::Cpu => "Runs on the processor without graphics drivers.",
                };
                card=card.child(format!("Source · {}",pack.upstream_repo())).child(row)
                    .child(group_box(t).flex().flex_col().gap_2().child(tools).child(extra)
                    .when(cfg!(windows),|d|d.child("Use the x64 Visual Studio developer environment for native builds.")))
                    .child("Downloads pinned source and dependencies. Allow several GB of free space. A successful build replaces the installed runtime.");
            } else {
                let raw = app.runtime_url_input.read(cx).value().trim().to_string();
                let validation = st_models::runtimes::runtime_archive_url(&raw);
                guard = ActionGuard::check(
                    validation.is_ok(),
                    "Download and import",
                    validation.err().unwrap_or_default(),
                );
                url = Some(raw);
                card=card.child("Download an archive").child(app.runtime_url_input.clone())
                    .child(format!("Use a direct HTTPS link to a ZIP or tar.gz for {} · {}.",std::env::consts::OS,std::env::consts::ARCH))
                    .child(fluent_divider(t)).child(fluent_btn(t,false).id("runtime-from-disk")
                        .child(fluent_icon("folder",14.,t.text_primary))
                        .child(if speech_pack(pack){"Choose executable or ZIP…"}else{"Choose extracted folder…"})
                        .on_click(cx.listener(move |this,_,_,cx|{dismiss(this,cx);import_from_disk(this,pack);})))
                    .child(div().text_color(t.warning).child("Only import trusted binaries. A custom download has no publisher verification and replaces the installed runtime."));
            }
            actions = actions.child(
                guarded_btn(
                    t,
                    "runtime-submit",
                    true,
                    guard,
                    cx.listener(move |this, _, _, cx| {
                        let root = this.state.lock().paths.runtimes_dir.clone();
                        dismiss(this, cx);
                        spawn_runtime_install(this.state.clone(), pack, root, build, url.clone());
                    }),
                )
                .child(if build.is_some() {
                    "Build locally"
                } else {
                    "Import from link"
                }),
            );
            card.child(actions)
        }
    };
    div()
        .id("settings-dialog-shade")
        .absolute()
        .inset_0()
        .occlude()
        .bg(rgba(0x00000088))
        .flex()
        .items_center()
        .justify_center()
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(|this, _, _, cx| {
                cx.stop_propagation();
                dismiss(this, cx);
            }),
        )
        .child(
            div()
                .id("settings-dialog")
                .debug_selector(|| "settings-dialog".into())
                .w(px(620.))
                .max_w(relative(0.94))
                .max_h(relative(0.9))
                .rounded_lg()
                .shadow_lg()
                .bg(t.bg_popup)
                .border_1()
                .border_color(t.border_control)
                .p_4()
                .relative()
                .flex()
                .min_w(px(0.))
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .child(
                    div()
                        .id("settings-dialog-scroll")
                        .flex_1()
                        .min_w(px(0.))
                        .min_h(px(0.))
                        .pr_3()
                        .overflow_y_scroll()
                        .track_scroll(&app.settings_dialog_scroll)
                        .child(content),
                )
                .child(fluent_v_scrollbar(t, &app.settings_dialog_scroll)),
        )
}

pub(super) fn choose_version(
    app: &SpeechTranslateApp,
    pack: RuntimePackId,
    ev: &MouseDownEvent,
    win: &mut Window,
    cx: &mut Context<SpeechTranslateApp>,
) {
    let (rt, proxy, selected) = {
        let s = app.state.lock();
        (
            s.tokio_rt.clone(),
            s.config
                .proxy
                .first_proxy_url(&s.config.proxy.asr_downloads),
            s.runtime_versions.get(pack.as_str()).cloned(),
        )
    };
    let (tx, rx) = tokio::sync::oneshot::channel();
    let loading = DropdownOption::with_sub(
        "",
        "Latest",
        "Checking compatible releases…",
        selected.is_none(),
    );
    rt.spawn(async move {
        let (detail, releases) = match st_models::runtimes::runtime_versions(pack, proxy).await {
            Ok(items) => (
                items
                    .first()
                    .map(|(tag, _)| format!("Newest compatible release · {tag}"))
                    .unwrap_or_else(|| "No compatible release found for this platform".into()),
                items,
            ),
            Err(error) => (error, Vec::new()),
        };
        let mut options = vec![DropdownOption::with_sub(
            "",
            "Latest",
            detail,
            selected.is_none(),
        )];
        for (tag, filename) in releases {
            options.push(DropdownOption::with_sub(
                tag.clone(),
                tag.clone(),
                filename,
                selected.as_ref() == Some(&tag),
            ));
        }
        let _ = tx.send(options);
    });
    let state = app.state.clone();
    DropdownPopupWindow::open_loading(
        state.clone(),
        DropdownRequest {
            screen_origin: popup_anchor_below_click(win, ev.position, 390.0),
            width: 390.0,
            max_height: 360.0,
            searchable: true,
            options: vec![loading],
            on_select: Arc::new(move |value| {
                let mut s = state.lock();
                if value.is_empty() {
                    s.runtime_versions.remove(pack.as_str());
                } else {
                    s.runtime_versions.insert(pack.as_str().into(), value);
                }
                s.notify_ui();
            }),
        },
        rx,
        cx,
    );
}

pub(super) async fn has_runtime_files(
    root: &std::path::Path,
    pack: RuntimePackId,
) -> std::io::Result<bool> {
    match tokio::fs::read_dir(pack_dir(root, pack)).await {
        Ok(mut entries) => Ok(entries.next_entry().await?.is_some()),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(err) => Err(err),
    }
}

pub(crate) fn spawn_runtime_install(
    state: Arc<parking_lot::Mutex<crate::state::AppState>>,
    pack_id: RuntimePackId,
    runtimes_dir: PathBuf,
    build: Option<BuildDevice>,
    custom_url: Option<String>,
) {
    let cancel = CancellationToken::new();
    let (rt, proxy_url, version) = {
        let mut s = state.lock();
        let key = pack_id.as_str().to_string();
        if s.runtime_cancels.contains_key(&key) {
            return;
        }
        s.runtime_cancels.insert(key.clone(), cancel.clone());
        s.runtime_installs.insert(
            key,
            st_models::RuntimeInstallProgress {
                pack_id: pack_id.as_str().into(),
                filename: "resolving release...".into(),
                phase: RuntimeInstallPhase::Preparing,
                processed_bytes: 0,
                total_bytes: None,
                speed_bps: 0,
                elapsed_secs: 0,
                eta_secs: None,
            },
        );
        s.push_runtime_log(format!(
            "Starting install for {}...",
            pack_id.display_name()
        ));
        s.notify_ui();
        let proxy = s
            .config
            .proxy
            .first_proxy_url(&s.config.proxy.asr_downloads);
        (
            s.tokio_rt.clone(),
            proxy,
            s.runtime_versions.get(pack_id.as_str()).cloned(),
        )
    };

    let (tx, mut rx) = mpsc::unbounded_channel();
    let st_ev = state.clone();
    let key_ev = pack_id.as_str().to_string();
    rt.spawn(async move {
        while let Some(ev) = rx.recv().await {
            let terminal = matches!(
                ev,
                RuntimeInstallEvent::Completed(_)
                    | RuntimeInstallEvent::Failed(_)
                    | RuntimeInstallEvent::Cancelled
            );
            let mut s = st_ev.lock();
            match ev {
                RuntimeInstallEvent::Log(line) => s.push_runtime_log(line),
                RuntimeInstallEvent::Progress(prog) => {
                    s.runtime_installs.insert(key_ev.clone(), prog);
                }
                RuntimeInstallEvent::Completed(marker) => {
                    s.runtime_installs.remove(&key_ev);
                    s.runtime_cancels.remove(&key_ev);
                    s.refresh_runtime_packs();
                    let message =
                        format!("Installed {} ({}).", pack_id.display_name(), marker.version);
                    // Prebuilt archive installs already emit a detailed destination line.
                    if build.is_some() || matches!(pack_id, RuntimePackId::Speech(_)) {
                        s.push_runtime_log(message.clone());
                    }
                    s.set_notice(InfoSeverity::Success, message);
                }
                RuntimeInstallEvent::Failed(err) => {
                    s.runtime_installs.remove(&key_ev);
                    s.runtime_cancels.remove(&key_ev);
                    s.push_runtime_log(format!("ERROR: {err}"));
                    s.set_notice(InfoSeverity::Error, err);
                }
                RuntimeInstallEvent::Cancelled => {
                    s.runtime_installs.remove(&key_ev);
                    s.runtime_cancels.remove(&key_ev);
                    s.push_runtime_log(format!(
                        "Cancelled installation of {}.",
                        pack_id.display_name()
                    ));
                    s.set_notice(InfoSeverity::Info, "Runtime installation cancelled.");
                }
            }
            s.notify_ui();
            if terminal {
                break;
            }
        }
    });

    let tx_fail = tx.clone();
    rt.spawn(async move {
        let result = if let Some(device) = build {
            st_models::speech_build::build_and_install(pack_id, device, &runtimes_dir, cancel, tx)
                .await
        } else {
            let pin = if custom_url.is_none() { version } else { None };
            st_models::runtimes::install_runtime_pack_version(
                pack_id,
                runtimes_dir,
                custom_url,
                proxy_url,
                cancel,
                tx,
                pin,
            )
            .await
        };
        if let Err(err) = result {
            if err != "Cancelled" {
                let _ = tx_fail.send(RuntimeInstallEvent::Failed(err));
            } else {
                // Queue cancellation after all progress events so a late update
                // cannot resurrect the cancelled install in Settings.
                let _ = tx_fail.send(RuntimeInstallEvent::Cancelled);
            }
        }
    });
}

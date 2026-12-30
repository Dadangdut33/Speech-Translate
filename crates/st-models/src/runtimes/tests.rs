use super::assets::*;
use super::inspect::*;
use super::install::*;
use super::*;
use st_core::{RuntimeResolutionMode, RustEngine};
use std::path::{Path, PathBuf};
use tokio_util::sync::CancellationToken;
use uuid::Uuid;

fn temp_rt_dir() -> PathBuf {
    let p = std::env::temp_dir().join(format!("st-rt-test-{}", Uuid::new_v4()));
    std::fs::create_dir_all(&p).unwrap();
    p
}

#[test]
fn extraction_progress_tracks_large_files_and_can_cancel_mid_file() {
    use std::cell::RefCell;
    use std::io::Write;
    let root = temp_rt_dir();
    let zip_path = root.join("gpu.zip");
    let mut zip = zip::ZipWriter::new(std::fs::File::create(&zip_path).unwrap());
    zip.start_file(
        "lib/onnxruntime.dll",
        zip::write::SimpleFileOptions::default(),
    )
    .unwrap();
    let payload = vec![42; 1024 * 1024];
    zip.write_all(&payload).unwrap();
    drop(zip.finish().unwrap());
    let progress = RefCell::new(Vec::new());
    let cancel = CancellationToken::new();
    extract_zip_archive(&zip_path, &root.join("ok"), &cancel, &|done, total| {
        assert_eq!(total, payload.len() as u64);
        progress.borrow_mut().push(done);
    })
    .unwrap();
    let updates = progress.into_inner();
    assert_eq!(updates[0], 0);
    assert!(updates.len() > 2);
    assert!(updates.windows(2).all(|pair| pair[0] < pair[1]));
    assert_eq!(updates.last(), Some(&(payload.len() as u64)));
    let partial = root.join("cancel");
    let result = extract_zip_archive(&zip_path, &partial, &cancel, &|done, total| {
        if done > 0 && done < total {
            cancel.cancel();
        }
    });
    assert!(result.is_err());
    assert!(
        partial
            .join("lib/onnxruntime.dll")
            .metadata()
            .unwrap()
            .len()
            < payload.len() as u64
    );
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn sherpa_assets_are_platform_and_cuda_specific() {
    use RuntimePackId::*;
    let assets = [
        "sherpa-onnx-v2.0.4-win-x64-shared-MD-Release-no-tts-lib.tar.bz2",
        "sherpa-onnx-v2.0.4-win-x64-shared-MD-Release-no-tts.tar.bz2",
        "sherpa-onnx-v2.0.4-cuda-13.x-cudnn-9.x-onnxruntime1.28.2-win-x64-cuda.tar.bz2",
        "sherpa-onnx-v2.0.4-cuda-12.x-cudnn-9.x-onnxruntime1.28.2-linux-x64-gpu.tar.bz2",
        "sherpa-onnx-v2.0.4-osx-arm64-shared-no-tts.tar.bz2",
    ]
    .map(|name| GitHubAsset {
        name: name.into(),
        browser_download_url: format!("https://example.com/{name}"),
        size: 1,
        digest: None,
    });
    for (pack, os, arch, i) in [
        (SherpaCpu, "windows", "x86_64", 1),
        (SherpaCuda13, "windows", "x86_64", 2),
        (SherpaCuda12, "linux", "x86_64", 3),
        (SherpaCpu, "macos", "aarch64", 4),
    ] {
        assert_eq!(
            select_release_asset_for_platform(pack, &assets, os, arch)
                .unwrap()
                .0,
            assets[i].name
        );
    }
    for pack in [SherpaCuda12, SherpaDirectMl, SherpaOpenVino] {
        assert!(select_release_asset_for_platform(pack, &assets, "windows", "x86_64").is_none());
    }
}

#[test]
fn tar_extraction_reports_input_bytes() {
    let root = temp_rt_dir();
    let path = root.join("runtime.tgz");
    let encoder = flate2::write::GzEncoder::new(
        std::fs::File::create(&path).unwrap(),
        flate2::Compression::none(),
    );
    let mut tar = tar::Builder::new(encoder);
    let mut header = tar::Header::new_gnu();
    header.set_size(256 * 1024);
    header.set_mode(0o755);
    tar.append_data(&mut header, "lib/file", &vec![0u8; 256 * 1024][..])
        .unwrap();
    tar.into_inner().unwrap().finish().unwrap();
    let total = std::fs::metadata(&path).unwrap().len();
    let updates = std::cell::RefCell::new(Vec::new());
    extract_tar_archive(
        &path,
        &root.join("out"),
        &CancellationToken::new(),
        &|done, size| {
            assert_eq!(size, total);
            updates.borrow_mut().push(done);
        },
    )
    .unwrap();
    let updates = updates.into_inner();
    assert_eq!(updates[0], 0);
    assert!(updates.len() > 2);
    assert_eq!(updates.last(), Some(&total));
    assert_eq!(
        root.join("out/lib/file").metadata().unwrap().len(),
        256 * 1024
    );
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn imported_runtime_zip_preserves_companion_files_and_rejects_wrong_engine() {
    use std::io::Write;
    let root = temp_rt_dir();
    let zip_path = root.join("runtime.zip");
    let mut zip = zip::ZipWriter::new(std::fs::File::create(&zip_path).unwrap());
    let engine = RustEngine::Qwen;
    let name = crate::rust_asr::binary_name(engine);
    for file in [name.as_str(), "LICENSE"] {
        zip.start_file(
            format!("pack/{file}"),
            zip::write::SimpleFileOptions::default(),
        )
        .unwrap();
        zip.write_all(b"fixture").unwrap();
    }
    drop(zip.finish().unwrap());
    assert!(import_speech_file(RustEngine::Trit, &root, &zip_path).is_err());
    let events = std::cell::RefCell::new(Vec::new());
    let marker = import_speech_file_with_progress(
        engine,
        &root,
        &zip_path,
        &CancellationToken::new(),
        |p| events.borrow_mut().push(p),
    )
    .unwrap();
    let events = events.into_inner();
    assert!(
        events
            .iter()
            .all(|p| p.phase == RuntimeInstallPhase::Extracting && p.pack_id == engine.binary())
    );
    assert_eq!(events.first().unwrap().fraction(), 0.);
    assert_eq!(events.last().unwrap().fraction(), 1.);
    assert_eq!(marker.primary_file, name);
    assert!(marker.files.contains(&"LICENSE".to_string()));
    assert!(crate::rust_asr::locate(engine, &root, RuntimeResolutionMode::AppOnly).is_some());
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn custom_runtime_link_validation() {
    assert!(runtime_archive_url("https://host.invalid/files/test.tar.gz?signature=abc").is_ok());
    for url in [
        "file:///test.zip",
        "https://a:b@example.org/test.zip",
        "http://example.org/test.zip",
        "https://example.org/web",
    ] {
        assert!(runtime_archive_url(url).is_err());
    }
}
#[test]
fn public_release_pages_keep_order_and_bind_checksums_to_upstream_assets() {
    let repo = "Hi9841/trit";
    let index = r#"<include-fragment src="https://github.com/Hi9841/trit/releases/expanded_assets/v2">
            <include-fragment src="https://github.com/Hi9841/trit/releases/expanded_assets/../other">
            <include-fragment src="https://github.com/Hi9841/trit/releases/expanded_assets/v1">"#;
    assert_eq!(release_tags(index, repo), ["v2", "v1"]);
    let hash = "a".repeat(64);
    let html = format!(
        r#"<li><a href="/other/trit/releases/download/v1/evil.zip"></a></li>
            <li><a href="/Hi9841/trit/releases/download/v1/trit-v1-x86_64-windows.zip"></a><span>sha256:{hash}</span></li>
            <li><a href="/Hi9841/trit/releases/download/v1/trit-v1-x86_64-linux.tar.gz"></a></li>"#
    );
    let release = page_release(repo, "v1", &html);
    assert_eq!(release.assets.len(), 2);
    let pack = RuntimePackId::Speech(RustEngine::Trit);
    let releases = [page_release(repo, "v2", ""), release];
    assert_eq!(
        compatible_releases(pack, &releases, "windows", "x86_64")[0].0,
        "v1"
    );
    assert!(compatible_releases(pack, &releases, "linux", "x86_64").is_empty());
}

#[test]
fn release_picker_and_installer_agree_on_compatible_versions() {
    let pack = RuntimePackId::Speech(RustEngine::Trit);
    let make = |tag: &str, platform: &str, draft: bool, signed: bool| GitHubRelease {
        tag_name: tag.into(),
        draft,
        assets: vec![GitHubAsset {
            name: format!("trit-{tag}-{platform}.zip"),
            browser_download_url: format!("https://example.invalid/{tag}"),
            digest: signed.then(|| format!("sha256:{}", "0".repeat(64))),
            size: 42,
        }],
    };
    let releases = [
        make("v5", "x86_64-windows", true, true),
        make("v4", "aarch64-windows", false, true),
        make("v3", "x86_64-windows", false, false),
        make("v2", "x86_64-windows", false, true),
        make("v1", "x86_64-windows", false, true),
    ];
    let candidates = compatible_releases(pack, &releases, "windows", "x86_64");
    assert_eq!(candidates.len(), 2);
    assert_eq!(select_version(&candidates, None).unwrap().0, "v2");
    assert_eq!(
        select_version(&candidates, Some("v1")).unwrap().2,
        "https://example.invalid/v1"
    );
    assert!(select_version(&candidates, Some("v3")).is_none());
    for engine in RustEngine::ALL {
        let pack = RuntimePackId::Speech(engine);
        assert!(pack.release_page_url().contains(pack.upstream_repo()));
        assert!(!pack.release_page_url().contains("Speech-Translate"));
    }
}

#[test]
fn speech_pack_lifecycle_and_platform_selection() {
    let root = temp_rt_dir();
    assert!(!RuntimePackId::all().contains(&RuntimePackId::Speech(RustEngine::Kyutai)));
    for engine in [RustEngine::Trit, RustEngine::Qwen] {
        let id = RuntimePackId::Speech(engine);
        assert_eq!(RuntimePackId::from_str_id(id.as_str()), Some(id));
        let name = crate::rust_asr::binary_name(engine);
        let input = root.join(&name);
        std::fs::write(&input, b"test executable").unwrap();
        let mode = RuntimeResolutionMode::AppOnly;
        install_speech_binary(engine, &root, &input, "test", "local").unwrap();
        let info = verify_runtime_pack(id, &root, mode, true, true);
        assert!(info.ready);
        let exe = crate::rust_asr::locate(engine, &root, mode).unwrap();
        assert_eq!(exe, pack_dir(&root, id).join(&name));
        std::fs::write(&input, b"").unwrap();
        assert!(install_speech_binary(engine, &root, &input, "broken", "local").is_err());
        assert_eq!(std::fs::read(&exe).unwrap(), b"test executable");
        uninstall_runtime_pack(id, &root).unwrap();
        assert!(crate::rust_asr::locate(engine, &root, mode).is_none());
    }
    let assets = [
        "trit-v0.27.4-x86_64-windows.zip.sha256",
        "trit-v0.27.4-x86_64-windows.zip",
        "qwen-asr-0.10.4-aarch64-apple-darwin.tar.gz",
    ]
    .map(|name| GitHubAsset {
        name: name.into(),
        browser_download_url: "fixture".into(),
        digest: None,
        size: 3,
    });
    let choose = |e, os, arch| {
        select_release_asset_for_platform(RuntimePackId::Speech(e), &assets, os, arch)
    };
    assert_eq!(
        choose(RustEngine::Trit, "windows", "x86_64").unwrap().0,
        assets[1].name
    );
    assert!(choose(RustEngine::Trit, "windows", "aarch64").is_none());
    assert!(choose(RustEngine::Qwen, "macos", "aarch64").is_some());
    assert!(choose(RustEngine::Qwen, "windows", "x86_64").is_none());
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn managed_onnx_gpu_requires_a_cuda12_build() {
    for (os, platform, ext) in [("windows", "win", "zip"), ("linux", "linux", "tgz")] {
        for suffix in ["gpu_cuda13-1.32.0", "gpu-1.32.0"] {
            let asset = GitHubAsset {
                name: format!("onnxruntime-{platform}-x64-{suffix}.{ext}"),
                digest: None,
                browser_download_url: "https://example.invalid/".into(),
                size: 1,
            };
            assert!(
                select_release_asset_for_platform(RuntimePackId::OnnxGpu, &[asset], os, "x86_64")
                    .is_none()
            );
        }
    }
}

#[test]
#[cfg(all(target_arch = "x86_64", any(windows, target_os = "linux")))]
fn managed_onnx_gpu_detects_incomplete_cuda_and_shares_the_repaired_library() {
    let dir = temp_rt_dir();
    let mode = RuntimeResolutionMode::AppOnly;
    let (library, provider, blas) = if cfg!(windows) {
        (
            "onnxruntime.dll",
            "onnxruntime_providers_cuda.dll",
            "cublasLt64_12.dll",
        )
    } else {
        (
            "libonnxruntime.so",
            "libonnxruntime_providers_cuda.so",
            "libcublasLt.so.12",
        )
    };
    for pack in [RuntimePackId::OnnxCpu, RuntimePackId::OnnxGpu] {
        let marker = RuntimeMarker {
            pack_id: pack.as_str().into(),
            version: "v1.32.0".into(),
            backend: "onnx".into(),
            device: pack.device_label().into(),
            installed_at: "2026-12-19T00:00:00Z".into(),
            source_url:
                "https://github.com/microsoft/onnxruntime/releases/download/v1.32.0/archive.zip"
                    .into(),
            primary_file: library.into(),
            files: vec![library.into()],
            size_bytes: 1,
        };
        let dest = pack_dir(&dir, pack);
        write_marker(&dest, &marker).unwrap();
        std::fs::write(dest.join(library), b"x").unwrap();
    }
    let gpu = pack_dir(&dir, RuntimePackId::OnnxGpu);
    std::fs::write(gpu.join(provider), b"x").unwrap();
    let verify = || verify_runtime_pack(RuntimePackId::OnnxGpu, &dir, mode, false, false);
    assert!(super::onnx_cuda::managed_library(&gpu.join(library)));
    assert!(!verify().ready);
    for name in super::onnx_cuda::PACKAGES.iter().flat_map(|p| p.libraries) {
        std::fs::write(gpu.join(name), b"x").unwrap();
    }
    let cpu_path = || find_managed_onnx_dylib(&dir, mode, false).unwrap().0;
    assert!(verify().ready);
    assert_eq!(cpu_path(), gpu.join(library));
    std::fs::remove_file(gpu.join(blas)).unwrap();
    assert!(
        matches!(verify().state,RuntimePackState::MissingFiles {reason,..} if reason.contains(blas) && reason.contains("Repair"))
    );
    assert_eq!(
        cpu_path(),
        pack_dir(&dir, RuntimePackId::OnnxCpu).join(library)
    );
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn marker_roundtrip_and_missing_file_detection() {
    let dir = temp_rt_dir();
    let packs_empty =
        inspect_runtime_packs_full(&dir, RuntimeResolutionMode::AppOnly, false, false);
    assert_eq!(packs_empty.len(), RuntimePackId::all().len());
    assert!(packs_empty.iter().all(|p| !p.ready));

    // Write a marker referencing a missing executable -> MissingFiles
    let pdir = pack_dir(&dir, RuntimePackId::WhisperCpu);
    let exe_name = if cfg!(target_os = "windows") {
        "whisper-cli.exe"
    } else {
        "whisper-cli"
    };
    let marker = RuntimeMarker {
        pack_id: "whisper-cpu".into(),
        version: "v1.7.5".into(),
        backend: "whisper".into(),
        device: "CPU".into(),
        installed_at: "2026-12-19T00:00:00Z".into(),
        source_url: "https://example.invalid/whisper.zip".into(),
        primary_file: exe_name.into(),
        files: vec![exe_name.into()],
        size_bytes: 1234,
    };
    write_marker(&pdir, &marker).unwrap();
    let miss = verify_runtime_pack(
        RuntimePackId::WhisperCpu,
        &dir,
        RuntimeResolutionMode::AppOnly,
        false,
        false,
    );
    assert!(!miss.ready);
    assert!(matches!(miss.state, RuntimePackState::MissingFiles { .. }));

    // Create primary binary -> Installed & discoverable
    std::fs::write(pdir.join(exe_name), b"dummy").unwrap();
    let ok = verify_runtime_pack(
        RuntimePackId::WhisperCpu,
        &dir,
        RuntimeResolutionMode::AppOnly,
        false,
        false,
    );
    assert!(ok.ready);
    assert_eq!(ok.version.as_deref(), Some("v1.7.5"));
    assert!(find_managed_whisper_cli(&dir, RuntimeResolutionMode::AppOnly, false).is_some());
    assert!(find_managed_whisper_cli(&dir, RuntimeResolutionMode::System, false).is_none());

    // Uninstall cleanly removes folder
    let freed = uninstall_runtime_pack(RuntimePackId::WhisperCpu, &dir).unwrap();
    assert!(freed > 0);
    assert!(!pdir.exists());

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn pocket_runtime_import_and_removal_keep_the_original() {
    let root = temp_rt_dir();
    let source = temp_rt_dir();
    let bin = source.join(format!("pocket-tts{}", std::env::consts::EXE_SUFFIX));
    let pack = RuntimePackId::PocketTts;
    std::fs::write(&bin, b"stub").unwrap();
    import_runtime_folder(pack, &root, &source).unwrap();
    let installed = verify_runtime_pack(pack, &root, RuntimeResolutionMode::AppOnly, true, true);
    assert!(installed.ready);
    assert!(Path::new(installed.primary_file.as_ref().unwrap()).is_file());
    uninstall_runtime_pack(pack, &root).unwrap();
    assert!(bin.is_file());
    assert!(!pack_dir(&root, pack).exists());
    std::fs::remove_dir_all(root).unwrap();
    std::fs::remove_dir_all(source).unwrap();
}

#[test]
fn pocket_runtime_selects_the_upstream_target_triple() {
    let assets = [
        "x86_64-pc-windows-msvc.zip",
        "x86_64-unknown-linux-gnu.tar.gz",
        "aarch64-unknown-linux-gnu.tar.gz",
        "x86_64-apple-darwin.tar.gz",
        "aarch64-apple-darwin.tar.gz",
    ]
    .map(|target| GitHubAsset {
        name: format!("pocket-tts-3.3.0-{target}"),
        size: 10,
        browser_download_url: "https://example.invalid/runtime".into(),
        digest: None,
    });
    let pick =
        |os, arch| select_release_asset_for_platform(RuntimePackId::PocketTts, &assets, os, arch);
    for (i, (os, arch)) in [
        ("windows", "x86_64"),
        ("linux", "x86_64"),
        ("linux", "aarch64"),
        ("macos", "x86_64"),
        ("macos", "aarch64"),
    ]
    .into_iter()
    .enumerate()
    {
        assert_eq!(pick(os, arch).unwrap().0, assets[i].name);
    }
    assert!(pick("windows", "aarch64").is_none());
}

#[test]
fn import_runtime_folder_and_asset_matcher() {
    let dir = temp_rt_dir();
    let src = temp_rt_dir();
    let lib_name = if cfg!(target_os = "windows") {
        "onnxruntime.dll"
    } else if cfg!(target_os = "macos") {
        "libonnxruntime.dylib"
    } else {
        "libonnxruntime.so"
    };
    std::fs::write(src.join(lib_name), b"onnx-stub").unwrap();
    let marker = import_runtime_folder(RuntimePackId::OnnxCpu, &dir, &src).unwrap();
    assert_eq!(marker.version, "local-import");
    let installed = pack_dir(&dir, RuntimePackId::OnnxCpu);
    assert!(import_runtime_folder(RuntimePackId::OnnxCpu, &dir, &installed).is_err());
    assert!(import_runtime_folder(RuntimePackId::OnnxCpu, &dir, &dir).is_err());
    assert_eq!(
        std::fs::read(installed.join(lib_name)).unwrap(),
        b"onnx-stub"
    );
    assert!(find_managed_onnx_dylib(&dir, RuntimeResolutionMode::AppOnly, false).is_some());

    let assets = vec![
        GitHubAsset {
            name: "whisper-bin-x64.zip".into(),
            digest: None,
            browser_download_url: "https://example/w-cpu.zip".into(),
            size: 10,
        },
        GitHubAsset {
            name: "whisper-cublas-12.4.0-bin-x64.zip".into(),
            digest: None,
            browser_download_url: "https://example/w-cuda.zip".into(),
            size: 20,
        },
        GitHubAsset {
            name: "onnxruntime-win-x64-1.20.1.zip".into(),
            digest: None,
            browser_download_url: "https://example/ort-cpu.zip".into(),
            size: 30,
        },
        GitHubAsset {
            name: "onnxruntime-win-x64-gpu-1.20.1.zip".into(),
            digest: None,
            browser_download_url: "https://example/ort-gpu.zip".into(),
            size: 40,
        },
    ];
    assert_eq!(
        select_release_asset_for_platform(RuntimePackId::WhisperCpu, &assets, "windows", "x86_64")
            .map(|x| x.0),
        Some("whisper-bin-x64.zip".into())
    );
    assert_eq!(
        select_release_asset_for_platform(RuntimePackId::WhisperCuda, &assets, "windows", "x86_64")
            .map(|x| x.0),
        Some("whisper-cublas-12.4.0-bin-x64.zip".into())
    );
    assert_eq!(
        select_release_asset_for_platform(RuntimePackId::OnnxCpu, &assets, "windows", "x86_64")
            .map(|x| x.0),
        Some("onnxruntime-win-x64-1.20.1.zip".into())
    );
    assert_eq!(
        select_release_asset_for_platform(RuntimePackId::OnnxGpu, &assets, "windows", "x86_64")
            .map(|x| x.0),
        Some("onnxruntime-win-x64-gpu-1.20.1.zip".into())
    );

    // Verify real upstream naming conventions (v1.9.6 empty tag skipped, b5907 CUDA zip, ORT v1.32.0 gpu_cuda12 zip)
    let real_whisper_rels = vec![
        GitHubRelease {
            tag_name: "v1.9.6".into(),
            draft: false,
            assets: vec![],
        },
        GitHubRelease {
            tag_name: "b5907".into(),
            draft: false,
            assets: vec![
                GitHubAsset {
                    name: "whisper-bin-win-cuda-12.4.0-x64.zip".into(),
                    digest: None,
                    browser_download_url: "https://example/w-b5907-cuda12.zip".into(),
                    size: 700_000_000,
                },
                GitHubAsset {
                    name: "whisper-bin-ubuntu-x64.tar.gz".into(),
                    digest: None,
                    browser_download_url: "https://example/w-b5907-linux.tar.gz".into(),
                    size: 10_000_000,
                },
            ],
        },
    ];
    assert_eq!(
        pick_latest_release_with_asset(
            RuntimePackId::WhisperCuda,
            &real_whisper_rels,
            "windows",
            "x86_64"
        )
        .map(|(tag, name, _, _)| (tag, name)),
        Some(("b5907".into(), "whisper-bin-win-cuda-12.4.0-x64.zip".into()))
    );
    assert_eq!(
        pick_latest_release_with_asset(
            RuntimePackId::WhisperCpu,
            &real_whisper_rels,
            "linux",
            "x86_64"
        )
        .map(|(tag, name, _, _)| (tag, name)),
        Some(("b5907".into(), "whisper-bin-ubuntu-x64.tar.gz".into()))
    );

    let real_ort_rels = vec![
        GitHubRelease {
            tag_name: "plugin-ep-cuda/v0.4.0".into(),
            draft: false,
            assets: vec![GitHubAsset {
                name: "cuda_ep_cuda12_0.4.0_win-x64.zip".into(),
                digest: None,
                browser_download_url: "https://example/ep.zip".into(),
                size: 100,
            }],
        },
        GitHubRelease {
            tag_name: "v1.32.0".into(),
            draft: false,
            assets: vec![
                GitHubAsset {
                    name: "onnxruntime-win-x64-1.32.0.zip".into(),
                    digest: None,
                    browser_download_url: "https://example/ort-132-cpu.zip".into(),
                    size: 92_000_000,
                },
                GitHubAsset {
                    name: "onnxruntime-win-x64-gpu_cuda12-1.32.0.zip".into(),
                    digest: None,
                    browser_download_url: "https://example/ort-132-cuda12.zip".into(),
                    size: 441_000_000,
                },
            ],
        },
    ];
    assert_eq!(
        pick_latest_release_with_asset(RuntimePackId::OnnxGpu, &real_ort_rels, "windows", "x86_64")
            .map(|(tag, name, _, _)| (tag, name)),
        Some((
            "v1.32.0".into(),
            "onnxruntime-win-x64-gpu_cuda12-1.32.0.zip".into()
        ))
    );

    let _ = std::fs::remove_dir_all(&dir);
    let _ = std::fs::remove_dir_all(&src);
}

#[test]
fn espeak_selects_official_windows_package_and_detects_portable_layout() {
    let pack = RuntimePackId::EspeakNg;
    let assets = [GitHubAsset {
        name: "espeak-ng.msi".into(),
        digest: None,
        size: 1024,
        browser_download_url: "https://example.invalid/espeak-ng.msi".into(),
    }];
    assert!(select_release_asset_for_platform(pack, &assets, "windows", "x86_64").is_some());
    assert!(select_release_asset_for_platform(pack, &assets, "linux", "x86_64").is_none());
    assert!(runtime_archive_url(&assets[0].browser_download_url).is_err());
    let root = temp_rt_dir();
    let dir = pack_dir(&root, pack).join("eSpeak NG");
    std::fs::create_dir_all(&dir).unwrap();
    let exe = dir.join(if cfg!(windows) {
        "espeak-ng.exe"
    } else {
        "espeak-ng"
    });
    std::fs::write(&exe, b"fixture").unwrap();
    assert_eq!(
        find_primary_file_in_dir(&pack_dir(&root, pack), pack, 3),
        Some(exe)
    );
    std::fs::remove_dir_all(root).unwrap();
}
